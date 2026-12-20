//! Sockets: crear, `bind`, `connect`, `listen`, `accept`, pares, opciones y nombres.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_socket(domain: i32, sock_type: i32, protocol: i32) -> i64 {
    // [CICLO 50 / auditoria] errno discriminante: dominio desconocido -> EAFNOSUPPORT,
    // tipo desconocido -> EINVAL, tabla llena -> ENFILE, sin fd libre -> EMFILE.
    if domain != 1 && domain != 2 && domain != 10 { return -97; } // -EAFNOSUPPORT
    if sock_type != 1 && sock_type != 2 && sock_type != 5 { return -22; } // -EINVAL
    match crate::net::socket::socket_create(domain, sock_type, protocol) {
        Some(sock_id) => {
            let fd_entry = FdEntry::new(FdType::Socket(sock_id));
            if let Some(proc) = process::current_process() {
                if let Some(fd) = process::fd_alloc(proc, fd_entry) {
                    if serial::trace_enabled() {
                        { let _line = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[SYS] SOCKET created fd=");
                            serial::write_usize(fd);
                            serial::write_str("\n");
                        }
                    }
                    return fd as i64;
                }
            }
            crate::net::socket::socket_close(sock_id);
            -24 // -EMFILE
        }
        None => -23, // -ENFILE
    }
}


// [CICLO 47-c] Lee `sun_path` de un sockaddr_un de usuario (family AF_UNIX=1).
fn read_sockaddr_un(addr_ptr: usize, addrlen: u32) -> Option<alloc::vec::Vec<u8>> {
    if addrlen < 3 || addrlen as usize > 110 { return None; }
    let mut raw = [0u8; 110];
    let n = addrlen as usize;
    if paging::copy_from_user(&mut raw[..n], addr_ptr, n).is_err() { return None; }
    if u16::from_ne_bytes([raw[0], raw[1]]) != 1 { return None; }
    let mut end = 2;
    while end < n && raw[end] != 0 { end += 1; }
    if end == 2 { return None; }
    Some(raw[2..end].to_vec())
}

/// [T-223] `sun_path` de usuario resuelta contra el cwd (y la raíz propia),
/// como la busca Linux: bind y connect con la misma ruta, relativa o absoluta,
/// dan con el mismo socket. Antes se usaba la ruta tal cual.
fn unix_path(raw: &[u8], buf: &mut [u8; 256]) -> Option<usize> {
    let raw = core::str::from_utf8(raw).ok()?;
    Some(resolve_with_cwd(raw, buf))
}

/// [T-223] Lo que Linux mira antes de crear el nodo de un bind AF_UNIX y en su
/// orden (`filename_create` y `may_create`): búsqueda en cada directorio del
/// camino (EACCES), un padre que exista (ENOENT) y sea un directorio
/// (ENOTDIR), la ruta libre (EADDRINUSE con cualquier fichero, también un
/// enlace roto, antes que los permisos), sistema de solo lectura (EROFS) y
/// escritura y búsqueda en el padre (EACCES).
fn may_bind_unix(path: &str) -> i32 {
    let c = Credential::for_files();
    let r = may_walk_path(&c, path);
    if r != 0 { return r; }
    match stat_path_internal(parent_of(path)) {
        Ok(st) if !es_dir_st(&st) => return -20, // -ENOTDIR
        Ok(_) => {}
        Err(e) if es_reintento(e) => return -11,
        Err(_) => return -2, // -ENOENT
    }
    match lstat_path_internal(path) {
        Ok(_) => return -98, // -EADDRINUSE
        Err(e) if es_reintento(e) => return -11,
        Err(_) => {}
    }
    if is_read_only(path) || vfs::con_fs(path, |_| ()).is_none() { return -30; } // -EROFS
    may_write_parent(&c, path)
}

pub(super) fn sys_bind(fd: i32, addr_ptr: usize, addrlen: u32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    // [T-104] Como Linux, el descriptor se mira antes que la dirección: cerrado → -EBADF,
    // abierto pero sin ser un socket (una tubería, un fichero) → -ENOTSOCK (antes, -1).
    match process::current_process().and_then(|p| process::fd_get(p, fd as usize).map(|e| e.fd_type)) {
        None => return -9,
        Some(FdType::Socket(_)) | Some(FdType::SocketPairEnd { .. }) => {}
        Some(_) => return -88,
    }
    // [CICLO 47-c] AF_UNIX con nombre
    if let Some(proc) = process::current_process() {
        if let Some(entry) = process::fd_get(proc, fd as usize) {
            if let FdType::Socket(sock_id) = entry.fd_type {
                if crate::net::socket::socket_domain(sock_id) == 1 {
                    if !verify_user_buffer(addr_ptr, addrlen as usize) { return -14; }
                    let Some(raw) = read_sockaddr_un(addr_ptr, addrlen) else { return -22; };
                    let mut buf = [0u8; 256];
                    let Some(n) = unix_path(&raw, &mut buf) else { return -22; };
                    let path = core::str::from_utf8(&buf[..n]).unwrap_or("");
                    let r = may_bind_unix(path);
                    if r != 0 { return r as i64; }
                    let mode = 0o777 & !process::current_umask();
                    return match crate::net::socket::unix_bind(sock_id, path.as_bytes(), mode) { Ok(()) => 0, Err(e) => e as i64 };
                }
            }
        }
    }
    if addrlen < 8 { return -22; } // -EINVAL
    if !verify_user_buffer(addr_ptr, addrlen as usize) {
        return -14; // -EFAULT
    }
    let mut saddr = [0u8; 16];
    let to_copy = (addrlen as usize).min(16);
    if paging::copy_from_user(&mut saddr[..to_copy], addr_ptr, to_copy).is_err() {
        return -14;
    }
    let port = u16::from_be_bytes([saddr[2], saddr[3]]);
    // [T-163, RFC-0025] Como Linux (CAP_NET_BIND_SERVICE, ip_unprivileged_port_start
    // = 1024): un puerto entre 1 y 1023 es de root; sin él, EACCES.
    if port != 0 && port < 1024 && process::current_euid() != 0 {
        return -13; // -EACCES
    }

    if let Some(proc) = process::current_process() {
        if let Some(entry) = process::fd_get(proc, fd as usize) {
            if let FdType::Socket(sock_id) = entry.fd_type {
                // [T-188] Puerto ocupado: EADDRINUSE (antes -1, y antes aún, 0).
                if let Err(e) = crate::net::socket::socket_bind(sock_id, port) { return e as i64; }
                {
                    if serial::trace_enabled() {
                        { let _line = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[SYS] SOCKET fd=");
                            serial::write_usize(fd as usize);
                            serial::write_str(" bound to port ");
                            serial::write_usize(port as usize);
                            serial::write_str("\n");
                        }
                    }
                    return 0;
                }
            }
        }
    }
    -1
}

pub(super) fn sys_socketpair(domain: i32, sock_type: i32, _protocol: i32, sv_ptr: usize) -> i32 {
    if domain != 1 {
        return -97; // -EAFNOSUPPORT
    }
    if (sock_type & 0xF) != 1 && (sock_type & 0xF) != 2 {
        return -22; // -EINVAL
    }
    if sv_ptr == 0 || !verify_user_buffer(sv_ptr, 8) {
        return -14; // -EFAULT
    }
    let pipe_a = match process::pipe_alloc() {
        Some(id) => id,
        None => return -24, // -EMFILE
    };
    let pipe_b = match process::pipe_alloc() {
        Some(id) => id,
        None => {
            process::pipe_close_reader(pipe_a);
            process::pipe_close_writer(pipe_a);
            return -24; // -EMFILE
        }
    };
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let cloexec = (sock_type & 0x80000) != 0;
    let no_bloqueante = (sock_type & 0x800) != 0; // SOCK_NONBLOCK
    let fd_flags = if cloexec { 1 } else { 0 };

    let mut entry0 = process::FdEntry::new(process::FdType::SocketPairEnd {
        read_pipe: pipe_a,
        write_pipe: pipe_b,
    });
    entry0.flags = fd_flags;
    process::fd_set_nonblocking(&mut entry0, no_bloqueante);
    let fd0 = match process::fd_alloc(proc, entry0) {
        Some(f) => f,
        None => {
            process::pipe_close_reader(pipe_a);
            process::pipe_close_writer(pipe_a);
            process::pipe_close_reader(pipe_b);
            process::pipe_close_writer(pipe_b);
            return -24;
        }
    };

    let mut entry1 = process::FdEntry::new(process::FdType::SocketPairEnd {
        read_pipe: pipe_b,
        write_pipe: pipe_a,
    });
    entry1.flags = fd_flags;
    process::fd_set_nonblocking(&mut entry1, no_bloqueante);
    let fd1 = match process::fd_alloc(proc, entry1) {
        Some(f) => f,
        None => {
            process::fd_close(proc, fd0);
            process::pipe_close_reader(pipe_b);
            process::pipe_close_writer(pipe_b);
            return -24;
        }
    };

    let fds: [i32; 2] = [fd0 as i32, fd1 as i32];
    let fds_bytes = crate::mem::plain::as_bytes(&fds);
    if paging::copy_to_user(sv_ptr, fds_bytes).is_err() {
        process::fd_close(proc, fd0);
        process::fd_close(proc, fd1);
        return -14;
    }

    {
        serial::write_str("[SP] pid=");
        serial::write_usize(process::current_pid() as usize);
        serial::write_str(" fds=[");
        serial::write_usize(fd0);
        serial::write_str(", ");
        serial::write_usize(fd1);
        serial::write_str("]\n");
    }

    0
}

pub(super) fn sys_setsockopt(fd: i32, level: i32, optname: i32, optval: usize, optlen: u32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match &entry.fd_type {
        process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } => {}
        _ => return -88, // -ENOTSOCK
    }
    if level != SOL_SOCKET {
        return -92; // -ENOPROTOOPT
    }
    if optlen == 0 || !verify_user_buffer(optval, optlen as usize) {
        return -14; // -EFAULT
    }
    // [D-BUS] SO_PASSCRED se guarda de verdad en el socket: dbus-daemon lo
    // activa para autenticar por credenciales (EXTERNAL). Aceptarlo con un
    // "0" sin efecto dejaria el handshake a medias y sin sintoma visible.
    if optname == SO_PASSCRED {
        let mut v = [0u8; 4];
        if paging::copy_from_user(&mut v, optval, 4).is_err() {
            return -14;
        }
        let active = i32::from_ne_bytes(v) != 0;
        if let process::FdType::Socket(id) = entry.fd_type {
            crate::net::socket::set_passcred(id, active);
            return 0;
        }
        // [D-BUS] El extremo ACEPTADO tambien puede recibir SO_PASSCRED (libdbus
        // lo pone en el socket de la conexion, no solo en el listener). Sin
        // anotarlo aqui, recvmsg no adjuntaba SCM_CREDENTIALS y el handshake
        // EXTERNAL del daemon se quedaba esperando: medido como "conecta y no
        // recibe respuesta" y, en GTK, como cliente que arranca y no conecta.
        if let process::FdType::SocketPairEnd { read_pipe, write_pipe } = entry.fd_type {
            if active { crate::net::socket::marcar_passcred(read_pipe, write_pipe); }
            return 0;
        }
        return 0;
    }
    // [T-188] SO_REUSEADDR se guarda: lo mira bind para dejar compartir el puerto.
    if optname == SO_REUSEADDR {
        let mut v = [0u8; 4];
        if optlen < 4 || paging::copy_from_user(&mut v, optval, 4).is_err() {
            return if optlen < 4 { -22 } else { -14 };
        }
        if let process::FdType::Socket(id) = entry.fd_type {
            crate::net::socket::set_reuseaddr(id, i32::from_ne_bytes(v) != 0);
        }
        return 0;
    }
    match optname {
        SO_KEEPALIVE | SO_BROADCAST | SO_DEBUG | SO_DONTROUTE | SO_SNDBUF | SO_RCVBUF => 0,
        _ => -22, // -EINVAL
    }
}

pub(super) fn sys_getsockopt(fd: i32, level: i32, optname: i32, optval: usize, optlen_ptr: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match &entry.fd_type {
        process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } => {}
        _ => return -88, // -ENOTSOCK
    }
    if level != SOL_SOCKET {
        return -92; // -ENOPROTOOPT
    }
    if !verify_user_buffer(optlen_ptr, 4) {
        return -14; // -EFAULT
    }
    let mut len_bytes = [0u8; 4];
    if paging::copy_from_user(&mut len_bytes, optlen_ptr, 4).is_err() {
        return -14;
    }
    let optlen = u32::from_ne_bytes(len_bytes) as usize;
    if optlen < 4 || !verify_user_buffer(optval, 4) {
        return -14; // -EFAULT
    }

    if optname == 17 { // SO_PEERCRED
        if optlen < 12 || !verify_user_buffer(optval, 12) {
            return -14;
        }
        crate::mem::plain::plain_struct! { #[repr(C)] #[derive(Clone, Copy)] struct Ucred { pid: i32, uid: u32, gid: u32 } }
        let cred = Ucred {
            pid: proc.pid as i32,
            uid: proc.uid,
            gid: proc.gid,
        };
        let cred_bytes = crate::mem::plain::as_bytes(&cred);
        if paging::copy_to_user(optval, cred_bytes).is_err() {
            return -14;
        }
        let out_len: u32 = 12;
        let _ = paging::copy_to_user(optlen_ptr, &out_len.to_ne_bytes());
        return 0;
    }

    let val: i32 = match optname {
        SO_TYPE => 1, // SOCK_STREAM
        SO_ERROR => 0,
        SO_REUSEADDR => match entry.fd_type { // [T-188] lo guardado (antes, 1 siempre)
            process::FdType::Socket(id) => crate::net::socket::get_reuseaddr(id) as i32,
            _ => 0,
        },
        SO_SNDBUF | SO_RCVBUF => 65536,
        SO_KEEPALIVE => 0,
        SO_PASSCRED => match entry.fd_type {
            process::FdType::Socket(id) => crate::net::socket::get_passcred(id) as i32,
            process::FdType::SocketPairEnd { read_pipe, write_pipe } =>
                crate::net::socket::passcred_de_par(read_pipe, write_pipe) as i32,
            _ => 0,
        },
        _ => return -22, // -EINVAL
    };

    if paging::copy_to_user(optval, &val.to_ne_bytes()).is_err() {
        return -14;
    }
    let out_len: u32 = 4;
    let _ = paging::copy_to_user(optlen_ptr, &out_len.to_ne_bytes());
    0
}

// ── Sockets & System V IPC Subsystems (Syscalls 225-240) ────────────────────

pub(super) fn sys_shutdown(sockfd: i32, how: i32) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if how < 0 || how > 2 {
        return -22; // -EINVAL
    }
    let cur_proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(cur_proc, sockfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match entry.fd_type {
        FdType::Socket(id) => match crate::net::socket::socket_shutdown(id, how) {
            Ok(()) => 0,
            Err(e) => e,
        },
        FdType::SocketPairEnd { .. } => 0,
        _ => -88, // -ENOTSOCK
    }
}

pub(super) fn sys_getsockname(sockfd: i32, addr_ptr: usize, addrlen_ptr: usize) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9;
    }
    if addr_ptr == 0 || addrlen_ptr == 0 {
        return -14;
    }
    if !verify_user_buffer(addrlen_ptr, 4) {
        return -14;
    }
    let mut ulen_bytes = [0u8; 4];
    if paging::copy_from_user(&mut ulen_bytes, addrlen_ptr, 4).is_err() {
        return -14;
    }
    let ulen = u32::from_ne_bytes(ulen_bytes) as usize;
    if ulen < 16 {
        return -22;
    }
    if !verify_user_buffer(addr_ptr, 16) {
        return -14;
    }

    let cur_proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(cur_proc, sockfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match entry.fd_type {
        FdType::Socket(id) => {
            let port = crate::net::socket::socket_get_local(id).unwrap_or(0);
            let mut sa = [0u8; 16];
            sa[0] = 2; sa[1] = 0; // AF_INET
            sa[2..4].copy_from_slice(&port.to_be_bytes());
            let _ = paging::copy_to_user(addr_ptr, &sa);
            let out_len: u32 = 16;
            let _ = paging::copy_to_user(addrlen_ptr, &out_len.to_ne_bytes());
            0
        }
        FdType::SocketPairEnd { .. } => {
            let mut sa = [0u8; 16];
            sa[0] = 1; sa[1] = 0; // AF_UNIX
            let _ = paging::copy_to_user(addr_ptr, &sa);
            let out_len: u32 = 16;
            let _ = paging::copy_to_user(addrlen_ptr, &out_len.to_ne_bytes());
            0
        }
        _ => -88, // -ENOTSOCK
    }
}

pub(super) fn sys_getpeername(sockfd: i32, addr_ptr: usize, addrlen_ptr: usize) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9;
    }
    if addr_ptr == 0 || addrlen_ptr == 0 {
        return -14;
    }
    if !verify_user_buffer(addrlen_ptr, 4) {
        return -14;
    }
    let mut ulen_bytes = [0u8; 4];
    if paging::copy_from_user(&mut ulen_bytes, addrlen_ptr, 4).is_err() {
        return -14;
    }
    let ulen = u32::from_ne_bytes(ulen_bytes) as usize;
    if ulen < 16 {
        return -22;
    }
    if !verify_user_buffer(addr_ptr, 16) {
        return -14;
    }

    let cur_proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(cur_proc, sockfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match entry.fd_type {
        FdType::Socket(id) => match crate::net::socket::socket_get_peer(id) {
            Some((ip, port)) => {
                let mut sa = [0u8; 16];
                sa[0] = 2; sa[1] = 0; // AF_INET
                sa[2..4].copy_from_slice(&port.to_be_bytes());
                sa[4..8].copy_from_slice(&ip);
                let _ = paging::copy_to_user(addr_ptr, &sa);
                let out_len: u32 = 16;
                let _ = paging::copy_to_user(addrlen_ptr, &out_len.to_ne_bytes());
                0
            }
            None => -107, // -ENOTCONN
        },
        FdType::SocketPairEnd { .. } => {
            let mut sa = [0u8; 16];
            sa[0] = 1; sa[1] = 0; // AF_UNIX
            let _ = paging::copy_to_user(addr_ptr, &sa);
            let out_len: u32 = 16;
            let _ = paging::copy_to_user(addrlen_ptr, &out_len.to_ne_bytes());
            0
        }
        _ => -88, // -ENOTSOCK
    }
}

pub(super) fn sys_connect(sockfd: i32, addr_ptr: usize, addrlen: u32) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, sockfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    if addr_ptr == 0 || !verify_user_buffer(addr_ptr, addrlen as usize) {
        return -14; // -EFAULT
    }
    // [CICLO 47-c] AF_UNIX con nombre: la conexion se materializa como un par
    // de tuberias y el descriptor pasa a ser un extremo `SocketPairEnd`.
    if let process::FdType::Socket(id) = entry.fd_type {
        if crate::net::socket::socket_domain(id) == 1 {
            let raw = match read_sockaddr_un(addr_ptr, addrlen) { Some(r) => r, None => return -22 };
            // [T-223] La misma ruta resuelta que guardó bind.
            let mut buf = [0u8; 256];
            let Some(n) = unix_path(&raw, &mut buf) else { return -22 };
            // [T-112] Como Linux, connect va al nodo de la ruta: sin nodo (borrado) no hay a quién
            // conectar, aunque el socket viejo siga escuchando. Antes la tabla mandaba por nombre y
            // un cliente que conectaba tras borrar la ruta caía en el escritorio parado.
            match lstat_path_internal(core::str::from_utf8(&buf[..n]).unwrap_or("")) {
                Ok(_) => {}
                Err(e) if es_reintento(e) => return -11,
                Err(_) => return -2, // -ENOENT
            }
            let (rd, wr) = match crate::net::socket::unix_connect(&buf[..n]) { Ok(x) => x, Err(e) => return e };
            let flags = entry.flags;
            process::fd_close(proc, sockfd as usize);
            let mut new_value = process::FdEntry::new(process::FdType::SocketPairEnd { read_pipe: rd, write_pipe: wr });
            new_value.flags = flags;
            process::fd_set_nonblocking(&mut new_value, (flags & 0x800) != 0);
            let _ = process::fd_alloc_at(proc, sockfd as usize, new_value);
            return 0;
        }
    }
    if addrlen < 16 {
        return -22; // -EINVAL
    }
    let mut saddr = [0u8; 16];
    if paging::copy_from_user(&mut saddr, addr_ptr, 16).is_err() {
        return -14; // -EFAULT
    }
    let family = (saddr[0] as u16) | ((saddr[1] as u16) << 8);
    let port = ((saddr[2] as u16) << 8) | (saddr[3] as u16);
    // [IPv6 REAL] AF_INET (2): sockaddr_in; AF_INET6 (10): sockaddr_in6 (28 bytes, dirección en [8..24])
    let ip = match family {
        2 => crate::net::IpAddr::V4([saddr[4], saddr[5], saddr[6], saddr[7]]),
        10 => {
            if addrlen < 28 { return -22; }
            let mut s6 = [0u8; 28];
            if paging::copy_from_user(&mut s6, addr_ptr, 28).is_err() { return -14; }
            let mut a = [0u8; 16]; a.copy_from_slice(&s6[8..24]);
            crate::net::IpAddr::V6(crate::net::ipv6::Ipv6Addr(a))
        }
        _ => return -97, // -EAFNOSUPPORT
    };

    // [2.1.1] Sin tarjeta de red sólo hay bucle local: ENETUNREACH.
    let local = match ip {
        crate::net::IpAddr::V4(a) => a[0] == 127,
        crate::net::IpAddr::V6(a) => a.0 == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    };
    if !local && !crate::drivers::net::nic::is_active() {
        return -101;
    }
    match entry.fd_type {
        process::FdType::Socket(id) => {
            match crate::net::socket::socket_connect(id, ip, port) {
                Ok(()) => {
                    // [FRENTE B] Handshake TCP real: esperar el SYN-ACK del
                    // servidor (hasta 3 s) antes de declarar la conexion.
                    match crate::net::socket::socket_tcp_conn(id) {
                        Some(t_id) => match crate::net::tcp::tcp_wait_established(t_id, 300) {
                            Ok(()) => 0,
                            Err(e) => {
                                crate::drivers::serial::write_str("[TCP] connect sin SYN-ACK: plazo vencido / rechazada\n");
                                e
                            }
                        },
                        None => 0, // UDP: no hay handshake
                    }
                }
                Err(e) => e,
            }
        }
        _ => -88, // -ENOTSOCK
    }
}

pub(super) fn sys_listen(sockfd: i32, backlog: i32) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, sockfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match entry.fd_type {
        process::FdType::Socket(id) if crate::net::socket::socket_domain(id) == 1 => {
            match crate::net::socket::unix_listen(id, backlog) { Ok(()) => 0, Err(e) => e }
        }
        process::FdType::Socket(id) => {
            match crate::net::socket::socket_listen(id, backlog) {
                Ok(()) => 0,
                Err(e) => e,
            }
        }
        _ => -88, // -ENOTSOCK
    }
}

pub(super) fn sys_accept(sockfd: i32, addr_ptr: usize, addrlen_ptr: usize) -> i32 {
    sys_accept4(sockfd, addr_ptr, addrlen_ptr, 0)
}

pub(super) fn sys_accept4(sockfd: i32, addr_ptr: usize, addrlen_ptr: usize, flags: i32) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, sockfd as usize) {
        Some(e) => *e,
        None => return -9,
    };
    // [CICLO 47-c] AF_UNIX con nombre: el nuevo descriptor es un extremo de par de tuberias.
    if let process::FdType::Socket(id) = entry.fd_type {
        if crate::net::socket::socket_domain(id) == 1 {
            if !crate::net::socket::socket_is_listening(id) { return -22; }
            if (flags & !(0x80000 | 0x800)) != 0 { return -22; }
            let is_nonblock = (flags & 0x800) != 0 || (entry.flags & 0x800) != 0;
            let (rd, wr) = match crate::net::socket::unix_accept(id, !is_nonblock) { Ok(x) => x, Err(e) => return e };
            // El extremo aceptado hereda SO_PASSCRED del listener: se anota
            // sobre sus tuberias (sin cambiar el tipo del descriptor, que el
            // protocolo Wayland ya certificado usa como SocketPairEnd).
            if crate::net::socket::passcred_de_listener(id) {
                crate::net::socket::marcar_passcred(rd, wr);
            }
            let mut new_value = process::FdEntry::new(process::FdType::SocketPairEnd { read_pipe: rd, write_pipe: wr });
            if (flags & 0x80000) != 0 { new_value.flags |= 1; }
            process::fd_set_nonblocking(&mut new_value, (flags & 0x800) != 0);
            if addr_ptr != 0 && addrlen_ptr != 0 {
                let fam: [u8; 2] = 1u16.to_ne_bytes();
                let _ = paging::copy_to_user(addr_ptr, &fam);
                let _ = paging::copy_to_user(addrlen_ptr, &2u32.to_ne_bytes());
            }
            return match process::fd_alloc(proc, new_value) { Some(fd) => fd as i32, None => -24 };
        }
    }
    let new_sock_id = match entry.fd_type {
        process::FdType::Socket(id) => {
            if !crate::net::socket::socket_is_listening(id) {
                return -22; // -EINVAL
            }
            if (flags & !(0x80000 | 0x800)) != 0 {
                return -22; // -EINVAL
            }
            let is_nonblock = (flags & 0x800) != 0 || (entry.flags & 0x800) != 0;
            match if is_nonblock { crate::net::socket::socket_accept_nowait(id) } else { crate::net::socket::socket_accept(id) } {
                Ok(new_id) => new_id,
                Err(e) => return e,
            }
        }
        _ => return -88, // -ENOTSOCK
    };

    if (flags & !(0x80000 | 0x800)) != 0 {
        crate::net::socket::socket_close(new_sock_id);
        return -22; // -EINVAL
    }

    if addr_ptr != 0 && addrlen_ptr != 0 {
        // [CIERRE RED] Dirección real del par aceptado.
        let (rip, rport) = crate::net::socket::socket_get_peer_addr(new_sock_id).unwrap_or((crate::net::IpAddr::UNSPECIFIED4, 0));
        let mut cap = [0u8; 4]; let _ = paging::copy_from_user(&mut cap, addrlen_ptr, 4);
        let cap = u32::from_ne_bytes(cap) as usize;
        match rip {
            crate::net::IpAddr::V4(a4) => {
                let bytes = [2u8, 0, (rport >> 8) as u8, (rport & 0xff) as u8, a4[0], a4[1], a4[2], a4[3], 0, 0, 0, 0, 0, 0, 0, 0];
                let _ = paging::copy_to_user(addr_ptr, &bytes[..cap.min(16)]);
                let _ = paging::copy_to_user(addrlen_ptr, &16u32.to_ne_bytes());
            }
            crate::net::IpAddr::V6(a6) => {
                // [IPv6 REAL] sockaddr_in6; como Linux, se copia lo que quepa y addrlen informa del tamaño real (28)
                let mut bytes = [0u8; 28];
                bytes[0] = 10; bytes[2] = (rport >> 8) as u8; bytes[3] = (rport & 0xff) as u8;
                bytes[8..24].copy_from_slice(&a6.0);
                let _ = paging::copy_to_user(addr_ptr, &bytes[..cap.min(28)]);
                let _ = paging::copy_to_user(addrlen_ptr, &28u32.to_ne_bytes());
            }
        }
    }

    let mut fd_entry = process::FdEntry::new(process::FdType::Socket(new_sock_id));
    if (flags & 0x800) != 0 {
        fd_entry.flags |= 0x800; // O_NONBLOCK
    }
    match process::fd_alloc(proc, fd_entry) {
        Some(fd) => fd as i32,
        None => {
            crate::net::socket::socket_close(new_sock_id);
            -24 // -EMFILE
        }
    }
}
