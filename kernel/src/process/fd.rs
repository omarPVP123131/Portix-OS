//! Tabla de descriptores de fichero.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

// ── FD helpers ───────────────────────────────────────────────────────────

pub fn fd_clone_entry(entry: &FdEntry) -> FdEntry {
    match entry.fd_type {
        FdType::FsFile(info) => crate::syscall::cerrojos::retener_ofd(info.ofd),
        FdType::PipeRead(id) => {
            let mut ptab = PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get_mut(id as usize) {
                p.readers += 1;
            }
        }
        FdType::PipeWrite(id) => {
            let mut ptab = PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get_mut(id as usize) {
                p.writers += 1;
            }
        }
        FdType::Socket(sock_id) => {
            crate::net::socket::socket_retain(sock_id);
        }
        FdType::SocketPairEnd { read_pipe, write_pipe } => {
            let mut ptab = PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get_mut(read_pipe as usize) {
                p.readers += 1;
            }
            if let Some(p) = ptab.pipes.get_mut(write_pipe as usize) {
                p.writers += 1;
            }
        }
        FdType::Device(info) if info.dev_type == DeviceType::Drm => {
            crate::drivers::gpu::drm_device::retener_archivo(info.pos);
        }
        FdType::EventFd(id) => {
            eventfd_retain(id);
        }
        FdType::Epoll(id) => {
            epoll_retain(id);
        }
        FdType::TimerFd(id) => {
            timerfd_retain(id);
        }
        FdType::SignalFd(id) => {
            signalfd_retain(id);
        }
        FdType::PtyMaster(id) | FdType::PtySlave(id) => {
            pty_retain(id);
        }
        FdType::Mq(id) => {
            mq_retain(id);
        }
        FdType::Fanotify(id) => {
            fanotify_retain(id);
        }
        FdType::Inotify(id) => {
            inotify_retain(id);
        }
        _ => {}
    }
    *entry
}

pub fn fd_alloc(proc: &mut Process, entry: FdEntry) -> Option<usize> {
    let limit = (proc.rlimit_nofile as usize).min(MAX_FDS);
    // [2.2.0] En un intento sin el cerrojo grande (ver `bkl::marcar_fds`).
    let intento = crate::arch::bkl::intento_activo();
    if intento && !crate::arch::bkl::marcar_fds(proc.pid) { return None; }
    let fds = tabla_fds(proc);
    let mut r = None;
    for i in 0..limit {
        if fds[i].is_none() {
            fds[i] = Some(entry);
            r = Some(i);
            break;
        }
    }
    if intento { crate::arch::bkl::desmarcar_fds(); }
    r
}

pub fn fd_alloc_at(proc: &mut Process, fd: usize, entry: FdEntry) -> Option<usize> {
    if fd >= MAX_FDS { return None; }
    tabla_fds(proc)[fd] = Some(entry);
    Some(fd)
}

/// [2.2.0] Trae a la copia del fd la posición compartida de su descripción
/// (`cerrojos::posicion`): así todo el que lee `info.pos` ve la de `dup`/`fork`.
fn refrescar_posicion(e: &mut Option<FdEntry>) {
    if let Some(FdEntry { fd_type: FdType::FsFile(ref mut i), .. }) = e {
        if let Some(p) = crate::syscall::cerrojos::posicion(i.ofd) { i.pos = p; }
    }
}

pub fn fd_get(proc: &Process, fd: usize) -> Option<&FdEntry> {
    if fd >= MAX_FDS { return None; }
    let t = tabla_fds(proc);
    refrescar_posicion(&mut t[fd]);
    t[fd].as_ref()
}

pub fn clone_fd_from_pid(target_pid: u64, target_fd: usize) -> Option<FdEntry> {
    if target_fd >= MAX_FDS { return None; }
    // Un hilo usa la tabla de su líder: se espera a cualquier intento.
    crate::arch::bkl::leer_fds_ajenas(u64::MAX, || clone_fd_from_pid_interno(target_pid, target_fd))
}

fn clone_fd_from_pid_interno(target_pid: u64, target_fd: usize) -> Option<FdEntry> {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == target_pid && proc.state != ProcessState::Dead {
                let entry = tabla_fds(proc).get(target_fd)?.as_ref()?;
                return Some(fd_clone_entry(entry));
            }
        }
    }
    None
}

/// [T-090] ¿Quién usa algo bajo `punto`? El primer proceso vivo con un
/// descriptor abierto en una ruta de ese árbol o con su directorio de trabajo
/// dentro: (pid, qué). Lo usa `umount2` para negarse con EBUSY y decir quién
/// lo retiene (Linux sólo da EBUSY; hay que buscarlo con `fuser -m`).
pub fn quien_usa_ruta(punto: &str) -> Option<(u64, alloc::string::String)> {
    let dentro = |r: &[u8]| -> bool {
        let p = punto.as_bytes();
        if p == b"/" { return r.first() == Some(&b'/'); }
        r.len() >= p.len() && &r[..p.len()] == p && (r.len() == p.len() || r[p.len()] == b'/')
    };
    crate::arch::bkl::leer_fds_ajenas(u64::MAX, || {
        let ptab = PROCESS_TABLE.lock();
        for p in &ptab.processes {
            let proc = unsafe { &*p.as_ptr() };
            if matches!(proc.state, ProcessState::Dead | ProcessState::Zombie) { continue; }
            let cwd = &proc.cwd[..proc.cwd_len.min(proc.cwd.len())];
            if dentro(cwd) {
                return Some((proc.pid, alloc::format!("su directorio de trabajo es {}",
                    core::str::from_utf8(cwd).unwrap_or("?"))));
            }
            for (fd, e) in tabla_fds(proc).iter().enumerate() {
                if let Some(FdEntry { fd_type: FdType::FsFile(info), .. }) = e {
                    let ruta = &info.path[..info.path_len.min(info.path.len())];
                    if dentro(ruta) {
                        return Some((proc.pid, alloc::format!("tiene abierto {} en el fd {}",
                            core::str::from_utf8(ruta).unwrap_or("?"), fd)));
                    }
                }
            }
        }
        None
    })
}

pub fn fd_get_mut(proc: &mut Process, fd: usize) -> Option<&mut FdEntry> {
    if fd >= MAX_FDS { return None; }
    let t = tabla_fds(proc);
    refrescar_posicion(&mut t[fd]);
    t[fd].as_mut()
}

/// Estado O_NONBLOCK de la descripción abierta. Se comparte para cada
/// extremo de pipe anónima y AF_UNIX (dup, fork y SCM_RIGHTS). La FIFO
/// nombrada y los demás tipos conservan por ahora el flag por entrada.
pub fn fd_no_bloqueante(entry: &FdEntry) -> bool {
    let tabla = PIPE_TABLE.lock();
    match entry.fd_type {
        FdType::SocketPairEnd { read_pipe, write_pipe } if read_pipe != write_pipe => {
            return tabla.pipes.get(read_pipe as usize)
                .map(|p| p.in_use && p.socket_no_bloqueante).unwrap_or(false);
        }
        FdType::PipeRead(id) => {
            if let Some(p) = tabla.pipes.get(id as usize) {
                if p.in_use && p.pipe_anonima { return p.pipe_lectura_no_bloqueante; }
            }
        }
        FdType::PipeWrite(id) => {
            if let Some(p) = tabla.pipes.get(id as usize) {
                if p.in_use && p.pipe_anonima { return p.pipe_escritura_no_bloqueante; }
            }
        }
        _ => {}
    }
    (entry.flags & 0x800) != 0
}

/// Cambia sólo O_NONBLOCK; FD_CLOEXEC y los demás bits son independientes.
pub fn fd_fijar_no_bloqueante(entry: &mut FdEntry, activar: bool) {
    if activar { entry.flags |= 0x800; } else { entry.flags &= !0x800; }
    match &mut entry.fd_type {
        FdType::SocketPairEnd { read_pipe, write_pipe } if read_pipe != write_pipe => {
            let mut tabla = PIPE_TABLE.lock();
            if let Some(p) = tabla.pipes.get_mut(*read_pipe as usize) {
                if p.in_use { p.socket_no_bloqueante = activar; }
            }
        }
        FdType::PipeRead(id) => {
            let mut tabla = PIPE_TABLE.lock();
            if let Some(p) = tabla.pipes.get_mut(*id as usize) {
                if p.in_use && p.pipe_anonima { p.pipe_lectura_no_bloqueante = activar; }
            }
        }
        FdType::PipeWrite(id) => {
            let mut tabla = PIPE_TABLE.lock();
            if let Some(p) = tabla.pipes.get_mut(*id as usize) {
                if p.in_use && p.pipe_anonima { p.pipe_escritura_no_bloqueante = activar; }
            }
        }
        FdType::FsFile(info) => {
            if activar { info.flags |= 0x800; } else { info.flags &= !0x800; }
        }
        _ => {}
    }
}

pub fn fd_close(proc: &mut Process, fd: usize) {
    if fd < MAX_FDS {
        let intento = crate::arch::bkl::intento_activo();
        if intento && !crate::arch::bkl::marcar_fds(proc.pid) { return; }
        let quitada = tabla_fds(proc)[fd].take();
        if intento { crate::arch::bkl::desmarcar_fds(); }
        if let Some(entry) = quitada {
            // [2.2.0] cerrar cualquier fd de un fichero suelta los cerrojos POSIX del proceso.
            let tgid = if proc.es_hilo { proc.tgid } else { proc.pid };
            crate::syscall::cerrojos::al_cerrar(tgid, fd, &entry);
            fd_entry_release(entry);
        }
    }
}

/// [CICLO 48] Libera las referencias de una entrada de descriptor que ya no
/// pertenece a ninguna tabla (p. ej. un fd recibido por SCM_RIGHTS que el
/// receptor no recoge).
pub fn fd_entry_release(entry: FdEntry) {
    match entry.fd_type {
        FdType::FsFile(info) => crate::syscall::cerrojos::soltar_ofd(info.ofd),
        FdType::PipeRead(id) => pipe_close_reader(id),
        FdType::PipeWrite(id) => pipe_close_writer(id),
        FdType::Socket(sock_id) => crate::net::socket::socket_close(sock_id),
        FdType::SocketPairEnd { read_pipe, write_pipe } => {
            pipe_close_reader(read_pipe);
            pipe_close_writer(write_pipe);
        }
        FdType::Device(info) if info.dev_type == DeviceType::Drm => {
            crate::drivers::gpu::drm_device::cerrar_archivo(info.pos);
        }
        FdType::EventFd(id) => {
            eventfd_close(id);
        }
        FdType::Epoll(id) => {
            epoll_close(id);
        }
        FdType::TimerFd(id) => {
            timerfd_close(id);
        }
        FdType::SignalFd(id) => {
            signalfd_close(id);
        }
        FdType::PtyMaster(id) | FdType::PtySlave(id) => {
            pty_close(id);
        }
        FdType::Mq(id) => {
            mq_close(id);
        }
        FdType::Fanotify(id) => {
            fanotify_close(id);
        }
        FdType::Inotify(id) => {
            inotify_close(id);
        }
        _ => {}
    }
}

/// [2.2.0] Descriptores (de todos los procesos) que comparten la descripción
/// abierta `ofd`: referencias iniciales de un `flock`. Los hilos usan la tabla
/// del líder, así que sólo se recorren líderes.
pub fn contar_ofd(ofd: u32) -> u32 {
    crate::arch::bkl::leer_fds_ajenas(u64::MAX, || contar_ofd_interno(ofd))
}

fn contar_ofd_interno(ofd: u32) -> u32 {
    let guard = PROCESS_TABLE.lock();
    let mut n = 0u32;
    for p in guard.processes.iter() {
        unsafe {
            let q = p.as_ptr();
            if (*q).state == ProcessState::Dead || (*q).es_hilo { continue; }
            for e in (*q).fds.iter().flatten() {
                if let FdType::FsFile(ref i) = e.fd_type {
                    if i.ofd == ofd { n += 1; }
                }
            }
        }
    }
    n
}
