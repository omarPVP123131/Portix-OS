//! Avisos del sistema de ficheros: fanotify e inotify.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

// ── Fanotify ──────────────────────────────────────────────────────────────
pub const MAX_FANOTIFY_INSTANCES: usize = 8;
pub const MAX_FANOTIFY_MARKS: usize = 16;

#[derive(Copy, Clone)]
pub struct FanotifyMark {
    pub in_use: bool,
    pub mask: u64,
    pub path: [u8; 64],
    pub path_len: usize,
}

#[derive(Copy, Clone)]
pub struct FanotifyInstance {
    pub in_use: bool,
    pub ref_count: usize,
    pub flags: u32,
    pub event_f_flags: u32,
    pub marks: [FanotifyMark; MAX_FANOTIFY_MARKS],
}

impl FanotifyInstance {
    pub const fn empty() -> Self {
        Self {
            in_use: false,
            ref_count: 0,
            flags: 0,
            event_f_flags: 0,
            marks: [FanotifyMark { in_use: false, mask: 0, path: [0u8; 64], path_len: 0 }; MAX_FANOTIFY_MARKS],
        }
    }
}

pub struct FanotifyTable {
    pub instances: [FanotifyInstance; MAX_FANOTIFY_INSTANCES],
}

pub static FANOTIFY_TABLE: Spinlock<FanotifyTable> = Spinlock::new(FanotifyTable {
    instances: [FanotifyInstance::empty(); MAX_FANOTIFY_INSTANCES],
});

pub fn fanotify_retain(id: u32) {
    let mut table = FANOTIFY_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            inst.ref_count += 1;
        }
    }
}

pub fn fanotify_close(id: u32) {
    let mut table = FANOTIFY_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            if inst.ref_count > 1 {
                inst.ref_count -= 1;
            } else {
                inst.in_use = false;
                inst.ref_count = 0;
            }
        }
    }
}

// ── Inotify Subsystem ──────────────────────────────────────────────────────

pub const MAX_INOTIFY_INSTANCES: usize = 16;
pub const MAX_INOTIFY_WATCHES: usize = 32;

#[derive(Copy, Clone)]
pub struct InotifyWatch {
    pub in_use: bool,
    pub wd: i32,
    pub mask: u32,
    pub path: [u8; 64],
    pub path_len: usize,
}

/// [CICLO 48] Evento inotify encolado (formato `struct inotify_event` al leer).
#[derive(Copy, Clone)]
pub struct InotifyEvento {
    pub wd: i32,
    pub mask: u32,
    pub cookie: u32,
    pub name: [u8; 64],
    pub name_len: u8,
}

pub const MAX_INOTIFY_EVENTOS: usize = 16;
pub const IN_MODIFY: u32 = 0x2;
pub const IN_CLOSE_WRITE: u32 = 0x8;
pub const IN_CREATE: u32 = 0x100;
pub const IN_DELETE: u32 = 0x200;
pub const IN_DELETE_SELF: u32 = 0x400;
pub const IN_Q_OVERFLOW: u32 = 0x4000;
pub const IN_IGNORED: u32 = 0x8000;
pub const IN_ISDIR: u32 = 0x4000_0000;

#[derive(Copy, Clone)]
pub struct InotifyInstance {
    pub in_use: bool,
    pub ref_count: usize,
    pub flags: i32,
    pub next_wd: i32,
    pub watches: [InotifyWatch; MAX_INOTIFY_WATCHES],
    pub eventos: [InotifyEvento; MAX_INOTIFY_EVENTOS],
    pub n_eventos: usize,
}

impl InotifyInstance {
    pub const fn empty() -> Self {
        Self {
            in_use: false,
            ref_count: 0,
            flags: 0,
            next_wd: 1,
            watches: [InotifyWatch { in_use: false, wd: 0, mask: 0, path: [0u8; 64], path_len: 0 }; MAX_INOTIFY_WATCHES],
            eventos: [InotifyEvento { wd: 0, mask: 0, cookie: 0, name: [0u8; 64], name_len: 0 }; MAX_INOTIFY_EVENTOS],
            n_eventos: 0,
        }
    }
}

/// Reserva una instancia inotify (inotify_init1). `flags` conserva IN_NONBLOCK.
pub fn inotify_alloc(flags: i32) -> Option<u32> {
    let mut table = INOTIFY_TABLE.lock();
    for (i, inst) in table.instances.iter_mut().enumerate() {
        if !inst.in_use {
            *inst = InotifyInstance::empty();
            inst.in_use = true;
            inst.ref_count = 1;
            inst.flags = flags;
            return Some(i as u32);
        }
    }
    None
}

/// Anade (o actualiza) una vigilancia sobre `path`. Devuelve el wd o -ENOSPC.
pub fn inotify_add_watch(id: u32, path: &str, mask: u32) -> i32 {
    let mut table = INOTIFY_TABLE.lock();
    let inst = match table.instances.get_mut(id as usize) { Some(i) if i.in_use => i, _ => return -9 };
    let limpio = path.trim_end_matches('/');
    let b = limpio.as_bytes();
    if b.len() > 64 { return -36; } // -ENAMETOOLONG
    if let Some(w) = inst.watches.iter_mut().find(|w| w.in_use && &w.path[..w.path_len] == b) {
        w.mask = if (mask & 0x2000_0000) != 0 { w.mask | mask } else { mask }; // IN_MASK_ADD
        return w.wd;
    }
    let wd = inst.next_wd;
    for w in inst.watches.iter_mut() {
        if !w.in_use {
            w.in_use = true; w.wd = wd; w.mask = mask;
            w.path = [0u8; 64]; w.path[..b.len()].copy_from_slice(b); w.path_len = b.len();
            inst.next_wd += 1;
            return wd;
        }
    }
    -28 // -ENOSPC
}

fn inotify_push(inst: &mut InotifyInstance, wd: i32, mask: u32, name: &[u8]) {
    if inst.n_eventos >= MAX_INOTIFY_EVENTOS {
        // Cola llena: el ultimo hueco pasa a IN_Q_OVERFLOW (como Linux).
        let ult = &mut inst.eventos[MAX_INOTIFY_EVENTOS - 1];
        ult.wd = -1; ult.mask = IN_Q_OVERFLOW; ult.name_len = 0;
        return;
    }
    let e = &mut inst.eventos[inst.n_eventos];
    e.wd = wd; e.mask = mask; e.cookie = 0;
    let n = name.len().min(63);
    e.name = [0u8; 64]; e.name[..n].copy_from_slice(&name[..n]); e.name_len = n as u8;
    inst.n_eventos += 1;
}

/// Retira una vigilancia; encola IN_IGNORED. -EINVAL si el wd no existe.
pub fn inotify_rm_watch(id: u32, wd: i32) -> i32 {
    let mut table = INOTIFY_TABLE.lock();
    let inst = match table.instances.get_mut(id as usize) { Some(i) if i.in_use => i, _ => return -9 };
    match inst.watches.iter().position(|w| w.in_use && w.wd == wd) {
        Some(pos) => { inst.watches[pos].in_use = false; inotify_push(inst, wd, IN_IGNORED, &[]); 0 }
        None => -22,
    }
}

/// Punto de enganche del VFS: `path` acaba de sufrir `mask` (IN_CREATE,
/// IN_MODIFY, IN_DELETE...). Se notifica a las vigilancias del propio nodo
/// (sin nombre) y a las de su directorio padre (con el nombre base).
pub fn inotify_notify(path: &str, mask: u32) {
    let limpio = path.trim_end_matches('/');
    let (padre, base) = match limpio.rfind('/') {
        Some(0) => ("/", &limpio[1..]),
        Some(i) => (&limpio[..i], &limpio[i + 1..]),
        None => return,
    };
    let mut table = INOTIFY_TABLE.lock();
    for inst in table.instances.iter_mut() {
        if !inst.in_use { continue; }
        let mut pendientes: [(i32, u32, bool); MAX_INOTIFY_WATCHES] = [(0, 0, false); MAX_INOTIFY_WATCHES];
        let mut n = 0;
        for w in inst.watches.iter() {
            if !w.in_use { continue; }
            let wp = &w.path[..w.path_len];
            if wp == limpio.as_bytes() {
                let m = if (mask & IN_DELETE) != 0 { IN_DELETE_SELF } else { mask };
                if (m & w.mask) != 0 { pendientes[n] = (w.wd, m, false); n += 1; }
            } else if wp == padre.as_bytes() && (mask & w.mask) != 0 {
                pendientes[n] = (w.wd, mask, true); n += 1;
            }
        }
        for i in 0..n {
            let (wd, m, con_nombre) = pendientes[i];
            inotify_push(inst, wd, m, if con_nombre { base.as_bytes() } else { &[] });
        }
    }
}

pub fn inotify_has_events(id: u32) -> bool {
    let table = INOTIFY_TABLE.lock();
    table.instances.get(id as usize).map(|i| i.in_use && i.n_eventos > 0).unwrap_or(false)
}

pub fn inotify_flags(id: u32) -> i32 {
    let table = INOTIFY_TABLE.lock();
    table.instances.get(id as usize).map(|i| i.flags).unwrap_or(0)
}

/// Serializa eventos en `out` con el formato de `struct inotify_event`
/// (wd, mask, cookie, len, name[len] con NUL y relleno a multiplo de 16).
/// Devuelve los bytes escritos; -EINVAL si no cabe ni el primer evento.
pub fn inotify_read(id: u32, out: &mut [u8]) -> i64 {
    let mut table = INOTIFY_TABLE.lock();
    let inst = match table.instances.get_mut(id as usize) { Some(i) if i.in_use => i, _ => return -9 };
    let mut off = 0usize;
    let mut consumidos = 0usize;
    while consumidos < inst.n_eventos {
        let e = inst.eventos[consumidos];
        let len = if e.name_len == 0 { 0 } else { ((e.name_len as usize + 1) + 15) & !15 };
        if off + 16 + len > out.len() {
            if consumidos == 0 { return -22; }
            break;
        }
        out[off..off + 4].copy_from_slice(&e.wd.to_ne_bytes());
        out[off + 4..off + 8].copy_from_slice(&e.mask.to_ne_bytes());
        out[off + 8..off + 12].copy_from_slice(&e.cookie.to_ne_bytes());
        out[off + 12..off + 16].copy_from_slice(&(len as u32).to_ne_bytes());
        for b in out[off + 16..off + 16 + len].iter_mut() { *b = 0; }
        out[off + 16..off + 16 + e.name_len as usize].copy_from_slice(&e.name[..e.name_len as usize]);
        off += 16 + len;
        consumidos += 1;
    }
    let restantes = inst.n_eventos - consumidos;
    for i in 0..restantes { inst.eventos[i] = inst.eventos[i + consumidos]; }
    inst.n_eventos = restantes;
    off as i64
}

pub struct InotifyTable {
    pub instances: [InotifyInstance; MAX_INOTIFY_INSTANCES],
}

pub static INOTIFY_TABLE: Spinlock<InotifyTable> = Spinlock::new(InotifyTable {
    instances: [InotifyInstance::empty(); MAX_INOTIFY_INSTANCES],
});

pub fn inotify_retain(id: u32) {
    let mut table = INOTIFY_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            inst.ref_count += 1;
        }
    }
}

pub fn inotify_close(id: u32) {
    let mut table = INOTIFY_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            if inst.ref_count > 1 {
                inst.ref_count -= 1;
            } else {
                inst.in_use = false;
                inst.ref_count = 0;
            }
        }
    }
}
