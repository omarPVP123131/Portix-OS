//! [2.2.0, limpieza 2c] Cerrojos de ficheros reales: `fcntl` (F_GETLK,
//! F_SETLK, F_SETLKW) y `flock`.
//!
//! Antes eran una maqueta: una tabla de 32 entradas cuya clave era el NÚMERO de
//! fd (dos procesos con el fd 3 sobre ficheros distintos chocaban y dos fds del
//! mismo fichero no se veían), sin rangos, F_SETLKW no esperaba, nada se
//! soltaba al cerrar ni al salir, y `flock` devolvía 0 sin bloquear nada.
//!
//! Ahora, como Linux:
//! - La clave es el fichero: (st_dev, st_ino).
//! - Cerrojos POSIX (`fcntl`): por rango y por proceso (tgid). Los del propio
//!   proceso nunca chocan: se sustituyen, parten y fusionan. Se sueltan TODOS
//!   los del proceso sobre un fichero al cerrar CUALQUIER fd de ese fichero, y
//!   al salir. F_SETLKW duerme hasta que se puede (-EINTR con una señal) y
//!   detecta el interbloqueo entre procesos (-EDEADLK).
//! - `flock`: por descripción de fichero abierto (`FsFileInfo::ofd`), que
//!   comparten `dup` y `fork`; se suelta con LOCK_UN o al cerrar el ÚLTIMO fd
//!   que la referencia. Es independiente de los cerrojos POSIX.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
// Documentado en T-224.
#![deny(clippy::undocumented_unsafe_blocks)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use super::Flock;
use crate::arch::Spinlock;
use crate::process::{self, FdEntry, FdType};

pub const MAX_LOCKS: usize = 128;
const MAX_WAITS: usize = 32;
/// Fin de rango «hasta el final del fichero» (l_len = 0).
const END: u64 = u64::MAX;

const F_RDLCK: i16 = 0;
const F_WRLCK: i16 = 1;
const F_UNLCK: i16 = 2;

const EBADF: i32 = -9;
const EAGAIN: i32 = -11;
const EFAULT: i32 = -14;
const EINVAL: i32 = -22;
const EDEADLK: i32 = -35;
const ENOLCK: i32 = -37;
const EOVERFLOW: i32 = -75;
const EINTR: i32 = -4;

#[derive(Clone, Copy)]
struct Lock {
    dev: u64,
    ino: u64,
    /// Rango [start, end); `end == END` llega hasta el final.
    start: u64,
    end: u64,
    write_side: bool,
    /// `flock` (true) o POSIX (false): no interactúan entre sí.
    flock: bool,
    /// POSIX: tgid del proceso. flock: descripción abierta (o clave sintética).
    owner: u64,
    /// l_pid que verá F_GETLK.
    pid: u32,
    /// POSIX: descripción por la que se tomó (para soltarlo si el fichero ya
    /// no se puede resolver al cerrar, p. ej. borrado mientras estaba abierto).
    ofd: u32,
    /// flock: fds que comparten la descripción; a 0 se suelta.
    refs: u32,
}

static TABLE: Spinlock<[Option<Lock>; MAX_LOCKS]> = Spinlock::new([None; MAX_LOCKS]);
/// [2.2.0] ¿Puede haber alguna entrada en `TABLE`? Se pone a true (con la
/// tabla tomada) al crear un cerrojo y se recalcula al soltarlos. Así `close`,
/// `dup` y la salida no recorren las 128 entradas (~8 KiB, hasta tres veces
/// por `close`) cuando nadie usa cerrojos, que es lo normal.
static ANY_LOCKS: AtomicBool = AtomicBool::new(false);

/// [2.2.0] ¿Hay algún cerrojo POSIX o flock vivo? (`close` sin el cerrojo
/// grande sólo si no: soltar uno puede despertar a quien espera).
pub fn has_locks() -> bool { ANY_LOCKS.load(Ordering::SeqCst) }

/// Recalcula `ANY_LOCKS` con la tabla tomada.
fn refresh_any_locks(t: &[Option<Lock>; MAX_LOCKS]) {
    ANY_LOCKS.store(t.iter().any(|s| s.is_some()), Ordering::Relaxed);
}
/// Esperas de F_SETLKW en curso: (dueño que espera, dueño que lo retiene).
static WAITS: Spinlock<[(u64, u64); MAX_WAITS]> = Spinlock::new([(0, 0); MAX_WAITS]);
static NEXT_OFD: AtomicU32 = AtomicU32::new(1);

/// [2.2.0] Posición compartida de cada descripción abierta: `ofd → (posición,
/// referencias)`. Antes cada fd llevaba su copia de la posición, así que tras
/// `dup` o `fork` un `read`/`write`/`lseek` en uno no movía al otro (POSIX y
/// Linux comparten la posición): `{ /bin/echo a; echo b; } > f` dejaba sólo
/// «b» porque el shell escribía otra vez desde 0. `NO_POS` = aún nadie la
/// movió: vale la copia del fd (la que puso `open`, p. ej. con O_APPEND).
static POSITIONS: Spinlock<alloc::collections::BTreeMap<u32, (u64, u32)>> =
    Spinlock::new(alloc::collections::BTreeMap::new());
const NO_POS: u64 = u64::MAX;

/// Identificador nuevo de descripción de fichero abierto (cada `open`).
pub fn new_ofd() -> u32 {
    let ofd = NEXT_OFD.fetch_add(1, Ordering::Relaxed);
    POSITIONS.lock().insert(ofd, (NO_POS, 1));
    ofd
}

/// [2.2.0] Posición compartida de la descripción `ofd`, si alguien la movió.
pub fn position(ofd: u32) -> Option<u64> {
    if ofd == 0 { return None; }
    match POSITIONS.lock().get(&ofd) { Some(&(p, _)) if p != NO_POS => Some(p), _ => None }
}

/// [2.2.0] Guarda la posición nueva de la descripción `ofd` (la ven todos sus fds).
pub fn save_position(ofd: u32, pos: u64) {
    if ofd == 0 || pos == NO_POS { return; }
    let mut t = POSITIONS.lock();
    match t.get_mut(&ofd) {
        Some(e) => e.0 = pos,
        // Red de seguridad: una referencia que se soltó de más no debe perder la posición.
        None => { t.insert(ofd, (pos, 1)); }
    }
}

fn overlap(a0: u64, a1: u64, b0: u64, b1: u64) -> bool {
    a0 < b1 && b0 < a1
}

fn hash_path(r: &[u8]) -> u64 {
    // FNV-1a: sólo para ficheros cuyo stat falla (no debería pasar con un fd abierto).
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in r {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Fichero al que apunta una entrada de descriptor: (dispositivo, inodo).
/// Los descriptores que no son ficheros del VFS reciben una clave por objeto
/// (la consola, cada dispositivo, cada tubería…), así `flock` sobre una tty
/// o una tubería también excluye como en Linux.
fn key(e: &FdEntry) -> (u64, u64) {
    const ESP: u64 = u64::MAX - 16;
    match e.fd_type {
        FdType::FsFile(ref i) => {
            let r = &i.path[..i.path_len.min(i.path.len())];
            match core::str::from_utf8(r).ok().map(super::stat_path_internal) {
                Some(Ok(st)) => (st.st_dev, st.st_ino),
                _ => (u64::MAX, hash_path(r)),
            }
        }
        FdType::Stdin | FdType::Stdout | FdType::Stderr => (ESP, 0),
        FdType::Device(d) => (ESP + 1, match d.dev_type {
            // [T-090] Cada nodo de bloque, el suyo (mayor·256+menor por encima de las clases sin dato).
            crate::process::DeviceType::Block(c) => 0x1_0000 + c as u64,
            crate::process::DeviceType::Kbd => 0,
            crate::process::DeviceType::Null => 2,
            crate::process::DeviceType::Zero => 3,
            crate::process::DeviceType::Urandom => 4,
            crate::process::DeviceType::Dsp => 5,
            crate::process::DeviceType::Drm => 6,
            crate::process::DeviceType::Tty => 7,
            crate::process::DeviceType::Recovery => 8,
        }),
        FdType::PipeRead(id) | FdType::PipeWrite(id) => (ESP + 2, id as u64),
        FdType::PtyMaster(id) | FdType::PtySlave(id) => (ESP + 3, id as u64),
        FdType::Socket(id) => (ESP + 4, id as u64),
        FdType::SocketPairEnd { read_pipe, .. } => (ESP + 5, read_pipe as u64),
        _ => (ESP + 6, 0),
    }
}

fn ofd_of(e: &FdEntry) -> u32 {
    match e.fd_type {
        FdType::FsFile(ref i) => i.ofd,
        _ => 0,
    }
}

/// Dueño de un `flock`: la descripción abierta; sin ella (fds que no son del
/// VFS), el par (proceso, fd).
fn flock_owner(e: &FdEntry, tgid: u64, fd: usize) -> u64 {
    match ofd_of(e) {
        0 => (1u64 << 63) | (tgid << 16) | (fd as u64 & 0xffff),
        o => o as u64,
    }
}

fn tgid_actual(p: &process::Process) -> u64 {
    if p.is_thread { p.tgid } else { p.pid }
}

// ── POSIX (fcntl) ────────────────────────────────────────────────────────

/// Primer cerrojo de OTRO dueño que impide el pedido.
fn conflict(t: &[Option<Lock>], flock: bool, dev: u64, ino: u64, owner: u64, ini: u64, end: u64, esc: bool) -> Option<Lock> {
    t.iter().flatten().copied().find(|c| {
        c.flock == flock && c.dev == dev && c.ino == ino && c.owner != owner
            && overlap(c.start, c.end, ini, end) && (esc || c.write_side)
    })
}

/// Pone (`tipo = Some(escritura)`) o quita (`None`) el rango del dueño,
/// partiendo y fusionando sus cerrojos. Transaccional: -ENOLCK sin tocar nada.
#[allow(clippy::too_many_arguments)]
fn apply_posix(t: &mut [Option<Lock>; MAX_LOCKS], dev: u64, ino: u64, owner: u64, pid: u32, ofd: u32,
                 ini: u64, end: u64, kind: Option<bool>) -> Result<(), i32> {
    let mut res: alloc::vec::Vec<Lock> = alloc::vec::Vec::new();
    let mut own_ones = 0usize;
    for c in t.iter().flatten() {
        if c.flock || c.dev != dev || c.ino != ino || c.owner != owner { continue; }
        own_ones += 1;
        if !overlap(c.start, c.end, ini, end) {
            res.push(*c);
            continue;
        }
        if c.start < ini { res.push(Lock { end: ini, ..*c }); }
        if c.end > end { res.push(Lock { start: end, ..*c }); }
    }
    if let Some(esc) = kind {
        res.push(Lock { dev, ino, start: ini, end, write_side: esc, flock: false, owner, pid, ofd, refs: 0 });
    }
    // Fusionar los contiguos o solapados del mismo tipo.
    res.sort_unstable_by_key(|c| c.start);
    let mut fus: alloc::vec::Vec<Lock> = alloc::vec::Vec::with_capacity(res.len());
    for c in res {
        if let Some(u) = fus.last_mut() {
            if u.write_side == c.write_side && u.end >= c.start {
                if c.end > u.end { u.end = c.end; }
                continue;
            }
        }
        fus.push(c);
    }
    let free_count = t.iter().filter(|c| c.is_none()).count() + own_ones;
    if fus.len() > free_count { return Err(ENOLCK); }
    for s in t.iter_mut() {
        if let Some(c) = s {
            if !c.flock && c.dev == dev && c.ino == ino && c.owner == owner { *s = None; }
        }
    }
    let mut it = fus.into_iter();
    for s in t.iter_mut() {
        if s.is_none() {
            match it.next() { Some(c) => { *s = Some(c); ANY_LOCKS.store(true, Ordering::Relaxed); } None => break }
        }
    }
    Ok(())
}

fn range(fl: &Flock, pos: u64, tam: u64) -> Result<(u64, u64), i32> {
    let base: i64 = match fl.l_whence {
        0 => 0,
        1 => pos as i64,
        2 => tam as i64,
        _ => return Err(EINVAL),
    };
    let ini = base.checked_add(fl.l_start).ok_or(EOVERFLOW)?;
    if ini < 0 { return Err(EINVAL); }
    if fl.l_len > 0 {
        let f = ini.checked_add(fl.l_len).ok_or(EOVERFLOW)?;
        Ok((ini as u64, f as u64))
    } else if fl.l_len == 0 {
        Ok((ini as u64, END))
    } else {
        let i2 = ini + fl.l_len;
        if i2 < 0 { return Err(EINVAL); }
        Ok((i2 as u64, ini as u64))
    }
}

fn wait_remove(owner: u64) {
    for e in WAITS.lock().iter_mut() {
        if e.0 == owner { *e = (0, 0); }
    }
}

/// ¿Esperar a `otro` cerraría un ciclo que vuelve a `dueno`?
fn interbloqueo(owner: u64, other: u64) -> bool {
    let esp = WAITS.lock();
    let mut w = other;
    for _ in 0..MAX_WAITS {
        match esp.iter().find(|e| e.0 == w && e.0 != 0) {
            Some(&(_, x)) => {
                if x == owner { return true; }
                w = x;
            }
            None => return false,
        }
    }
    false
}

fn wait_add(owner: u64, other: u64) {
    let mut esp = WAITS.lock();
    if let Some(e) = esp.iter_mut().find(|e| e.0 == owner) { e.1 = other; return; }
    if let Some(e) = esp.iter_mut().find(|e| e.0 == 0) { *e = (owner, other); }
}

/// `fcntl(fd, F_GETLK | F_SETLK | F_SETLKW, struct flock *)`.
pub fn fcntl_lock(fd: i32, cmd: i32, arg: usize) -> i64 {
    let tam_fl = core::mem::size_of::<Flock>();
    if arg == 0 || !super::verify_user_buffer(arg, tam_fl) { return EFAULT as i64; }
    let mut fl = Flock::default();
    let b = crate::mem::plain::as_bytes_mut(&mut fl);
    if crate::mem::paging::copy_from_user(b, arg, tam_fl).is_err() { return EFAULT as i64; }
    let (entry, owner) = {
        let p = match process::current_process() { Some(p) => p, None => return EBADF as i64 };
        match process::fd_get(p, fd as usize) {
            Some(e) => (*e, tgid_actual(p)),
            None => return EBADF as i64,
        }
    };
    if fl.l_type != F_RDLCK && fl.l_type != F_WRLCK && fl.l_type != F_UNLCK { return EINVAL as i64; }
    let (pos, flags) = match entry.fd_type {
        FdType::FsFile(ref i) => (i.pos, i.flags),
        _ => (0, 2),
    };
    let tam = if fl.l_whence == 2 {
        match entry.fd_type {
            FdType::FsFile(ref i) => core::str::from_utf8(&i.path[..i.path_len])
                .ok().and_then(|r| super::stat_path_internal(r).ok()).map(|s| s.st_size.max(0) as u64).unwrap_or(i.size),
            _ => 0,
        }
    } else { 0 };
    let (ini, end) = match range(&fl, pos, tam) { Ok(r) => r, Err(e) => return e as i64 };
    let (dev, ino) = key(&entry);
    let ofd = ofd_of(&entry);

    if cmd == 5 {
        // F_GETLK: ¿qué impediría este cerrojo?
        if fl.l_type == F_UNLCK { return EINVAL as i64; }
        let c = conflict(&*TABLE.lock(), false, dev, ino, owner, ini, end, fl.l_type == F_WRLCK);
        match c {
            Some(c) => {
                fl.l_type = if c.write_side { F_WRLCK } else { F_RDLCK };
                fl.l_whence = 0;
                fl.l_start = c.start as i64;
                fl.l_len = if c.end == END { 0 } else { (c.end - c.start) as i64 };
                fl.l_pid = c.pid as i32;
            }
            None => fl.l_type = F_UNLCK,
        }
        let o = crate::mem::plain::as_bytes(&fl);
        if crate::mem::paging::copy_to_user(arg, o).is_err() { return EFAULT as i64; }
        return 0;
    }

    // F_SETLK / F_SETLKW: el modo de apertura debe permitirlo (O_ACCMODE).
    let acc = flags & 3;
    if (fl.l_type == F_RDLCK && acc == 1) || (fl.l_type == F_WRLCK && acc == 0) { return EBADF as i64; }
    let kind = match fl.l_type { F_UNLCK => None, t => Some(t == F_WRLCK) };
    loop {
        let other = {
            let mut t = TABLE.lock();
            let c = match kind {
                Some(esc) => conflict(&*t, false, dev, ino, owner, ini, end, esc),
                None => None,
            };
            match c {
                None => {
                    let r = apply_posix(&mut t, dev, ino, owner, owner as u32, ofd, ini, end, kind);
                    drop(t);
                    wait_remove(owner);
                    return match r { Ok(()) => 0, Err(e) => e as i64 };
                }
                Some(c) => c.owner,
            }
        };
        if cmd != 7 { return EAGAIN as i64; }
        if interbloqueo(owner, other) { wait_remove(owner); return EDEADLK as i64; }
        wait_add(owner, other);
        if process::signals::signal_interrupts() { wait_remove(owner); return EINTR as i64; }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

// ── flock ────────────────────────────────────────────────────────────────

/// `flock(fd, operation)`.
pub fn flock(fd: i32, operation: i32) -> i32 {
    const LOCK_SH: i32 = 1;
    const LOCK_EX: i32 = 2;
    const LOCK_NB: i32 = 4;
    const LOCK_UN: i32 = 8;
    let (entry, tgid) = {
        let p = match process::current_process() { Some(p) => p, None => return EBADF };
        if fd < 0 { return EBADF; }
        match process::fd_get(p, fd as usize) {
            Some(e) => (*e, tgid_actual(p)),
            None => return EBADF,
        }
    };
    let op = operation & !LOCK_NB;
    if op != LOCK_SH && op != LOCK_EX && op != LOCK_UN { return EINVAL; }
    let (dev, ino) = key(&entry);
    let owner = flock_owner(&entry, tgid, fd as usize);
    let ofd = ofd_of(&entry);
    if op == LOCK_UN {
        for s in TABLE.lock().iter_mut() {
            if let Some(c) = s { if c.flock && c.owner == owner { *s = None; } }
        }
        return 0;
    }
    let esc = op == LOCK_EX;
    // Referencias de la descripción, contadas fuera del cerrojo de la tabla
    // (orden de cerrojos: el fork toma la tabla de procesos y luego ésta).
    let refs = if ofd != 0 { process::count_ofd(ofd).max(1) } else { 1 };
    loop {
        {
            let mut t = TABLE.lock();
            if conflict(&*t, true, dev, ino, owner, 0, END, esc).is_none() {
                if let Some(c) = t.iter_mut().flatten().find(|c| c.flock && c.owner == owner) {
                    c.write_side = esc; // conversión SH <-> EX
                    return 0;
                }
                return match t.iter_mut().find(|s| s.is_none()) {
                    Some(s) => {
                        *s = Some(Lock { dev, ino, start: 0, end: END, write_side: esc, flock: true, owner, pid: tgid as u32, ofd, refs });
                        ANY_LOCKS.store(true, Ordering::Relaxed);
                        0
                    }
                    None => ENOLCK,
                };
            }
        }
        if operation & LOCK_NB != 0 { return EAGAIN; } // EWOULDBLOCK
        if process::signals::signal_interrupts() { return EINTR; }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

// ── Ganchos del ciclo de vida de los descriptores ────────────────────────

/// `dup`/`fork`/SCM_RIGHTS: otra referencia a la descripción.
pub fn retain_ofd(ofd: u32) {
    if ofd == 0 { return; }
    if let Some(e) = POSITIONS.lock().get_mut(&ofd) { e.1 = e.1.saturating_add(1); }
    if !ANY_LOCKS.load(Ordering::Relaxed) { return; }
    for c in TABLE.lock().iter_mut().flatten() {
        if c.flock && c.owner == ofd as u64 { c.refs = c.refs.saturating_add(1); }
    }
}

/// Una referencia menos a la descripción: con la última se suelta su `flock`.
pub fn release_ofd(ofd: u32) {
    if ofd == 0 { return; }
    {
        let mut t = POSITIONS.lock();
        let last_ref = match t.get_mut(&ofd) { Some(e) => { e.1 = e.1.saturating_sub(1); e.1 == 0 } None => false };
        if last_ref {
            t.remove(&ofd);
            // [T-073] Con la última referencia también se olvida la identidad
            // de la descripción (el cerrojo de POSITIONS no se retiene: OFDS
            // es otro).
            crate::fs::open_file::release(ofd);
        }
    }
    if !ANY_LOCKS.load(Ordering::Relaxed) { return; }
    let mut t = TABLE.lock();
    for s in t.iter_mut() {
        if let Some(c) = s {
            if c.flock && c.owner == ofd as u64 {
                c.refs = c.refs.saturating_sub(1);
                if c.refs == 0 { *s = None; }
            }
        }
    }
    refresh_any_locks(&t);
}

/// `close` del fd `fd` del proceso `tgid`: suelta TODOS sus cerrojos POSIX
/// sobre ese fichero (POSIX) y el `flock` sintético de un fd que no es del VFS.
pub fn on_close(tgid: u64, fd: usize, e: &FdEntry) {
    if !ANY_LOCKS.load(Ordering::Relaxed) { return; }
    let ofd = ofd_of(e);
    let synthetic = if ofd == 0 { Some(flock_owner(e, tgid, fd)) } else { None };
    let has = {
        let mut t = TABLE.lock();
        if let Some(k) = synthetic {
            for s in t.iter_mut() {
                if let Some(c) = s { if c.flock && c.owner == k { *s = None; } }
            }
        }
        let r = t.iter().flatten().any(|c| !c.flock && c.owner == tgid);
        refresh_any_locks(&t);
        r
    };
    if !has { return; }
    let (dev, ino) = key(e); // stat fuera del cerrojo
    let mut t = TABLE.lock();
    for s in t.iter_mut() {
        if let Some(c) = s {
            if !c.flock && c.owner == tgid && ((c.dev == dev && c.ino == ino) || (ofd != 0 && c.ofd == ofd)) {
                *s = None;
            }
        }
    }
    refresh_any_locks(&t);
}

/// Salida del proceso: nada suyo sobrevive (red de seguridad tras cerrar los fds).
pub fn release_owner(tgid: u64) {
    if ANY_LOCKS.load(Ordering::Relaxed) {
        let mut t = TABLE.lock();
        for s in t.iter_mut() {
            if let Some(c) = s {
                let sint = c.flock && (c.owner >> 63) == 1 && ((c.owner >> 16) & 0x7fff_ffff_ffff) == tgid;
                if (!c.flock && c.owner == tgid) || sint { *s = None; }
            }
        }
        refresh_any_locks(&t);
    }
    wait_remove(tgid);
}
