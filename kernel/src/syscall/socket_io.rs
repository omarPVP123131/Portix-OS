//! Envío y recepción por sockets: `sendto`, `recvfrom`, `sendmsg`, `recvmsg` y `recvmmsg`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

/// [T-241] Tope de lo que una llamada de socket copia al núcleo de una vez.
/// En flujo (TCP, AF_UNIX) el resto es una cuenta corta, como en Linux; en
/// recepción, una lectura corta.
const SOCKET_IO_MAX: usize = 64 * 1024;
/// [T-241] Carga útil máxima de un datagrama UDP sobre IPv4 (65535 − 8 − 20).
const UDP_MAX_PAYLOAD: usize = 65_507;

/// [T-241] Longitud que se copia al enviar por el socket `sock_id`: un datagrama
/// que no cabe en uno solo es EMSGSIZE (no se trocea en silencio); en flujo se
/// acota a SOCKET_IO_MAX.
pub(super) fn socket_send_len(sock_id: usize, len: usize) -> Result<usize, i64> {
    if crate::net::socket::socket_is_dgram(sock_id) && len > UDP_MAX_PAYLOAD {
        return Err(-90); // -EMSGSIZE
    }
    Ok(len.min(SOCKET_IO_MAX))
}

/// [T-241] Como `socket_send_len`, a partir del descriptor; lo que no es un
/// socket de red (extremo de `socketpair`, fd inválido) solo se acota.
fn bounded_send_len_for_fd(fd: i32, len: usize) -> Result<usize, i64> {
    let sock_id = process::current_process()
        .and_then(|proc| process::fd_get(proc, fd as usize))
        .and_then(|entry| match entry.fd_type { FdType::Socket(id) => Some(id), _ => None });
    match sock_id {
        Some(id) => socket_send_len(id, len),
        None => Ok(len.min(SOCKET_IO_MAX)),
    }
}

/// [T-241] Trozo de ceros que `fallocate` escribe cada vez (estático: ni
/// montón ni pila del núcleo).
static ZERO_CHUNK: [u8; 16 * 1024] = [0; 16 * 1024];

/// [T-241] Extiende `path` con ceros de `from` a `to`, por trozos de ZERO_CHUNK.
/// Si el sistema de ficheros se llena (o el fichero pasa del tope del ramfs),
/// -ENOSPC, como un tmpfs lleno; lo ya escrito se queda.
pub(super) fn append_zeroes(path: &str, from: usize, to: usize) -> i64 {
    let mut pos = from;
    while pos < to {
        let chunk = (to - pos).min(ZERO_CHUNK.len());
        match vfs::escribir_fs(path, pos as u64, &ZERO_CHUNK[..chunk]) {
            Ok(written) if written > 0 => pos += written,
            _ => return -28, // -ENOSPC
        }
    }
    0
}

pub(super) fn sys_sendto(
    fd: i32,
    buf_ptr: usize,
    len: usize,
    flags: i32,
    dest_addr_ptr: usize,
    addrlen: u32,
) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    // [T-043] POSIX: sendto de longitud 0 es una operación válida (incluso con
    // búfer NULL) y devuelve 0. Antes devolvía -14 (-EFAULT).
    if len == 0 {
        return 0;
    }
    if !verify_user_buffer(buf_ptr, len) {
        return -14;
    }
    // [T-241] Antes se reservaba `len` entero, lo que pidiera el usuario: el
    // fuzzer de T-225 tiró el núcleo con 2 GiB. Ahora la copia se acota.
    let len = match bounded_send_len_for_fd(fd, len) { Ok(n) => n, Err(e) => return e };
    let mut payload = alloc::vec![0u8; len];
    if paging::copy_from_user(&mut payload, buf_ptr, len).is_err() {
        return -14;
    }

    let mut dst_ip = crate::net::IpAddr::V4([10, 0, 2, 2]);
    let mut dst_port = 80u16;

    if dest_addr_ptr != 0 && addrlen >= 8 {
        let mut saddr = [0u8; 28];
        let to_copy = (addrlen as usize).min(28);
        if paging::copy_from_user(&mut saddr[..to_copy], dest_addr_ptr, to_copy).is_ok() {
            let family = u16::from_le_bytes([saddr[0], saddr[1]]);
            dst_port = u16::from_be_bytes([saddr[2], saddr[3]]);
            if family == 10 && to_copy >= 24 {
                // [IPv6 REAL] sockaddr_in6: dirección en [8..24]
                let mut a = [0u8; 16]; a.copy_from_slice(&saddr[8..24]);
                dst_ip = crate::net::IpAddr::V6(crate::net::ipv6::Ipv6Addr(a));
            } else {
                dst_ip = crate::net::IpAddr::V4([saddr[4], saddr[5], saddr[6], saddr[7]]);
            }
        }
    }

    if let Some(proc) = process::current_process() {
        if let Some(entry) = process::fd_get(proc, fd as usize) {
            // [D-BUS] sendto() sobre un extremo AF_UNIX ya aceptado: caia en el
            // `-1` final (ni siquiera EINVAL) y libdbus lo tomaba por un fallo
            // sin traza. Se escribe en la tuberia del par, que es lo que es.
            if let FdType::SocketPairEnd { write_pipe, .. } = entry.fd_type {
                // [T-043] Misma semántica que sys_write (PipeWrite) y que Linux
                // send(2): cuenta por byte real (un parcial nunca se pierde),
                // SIGPIPE+EPIPE sin lectores salvo MSG_NOSIGNAL (0x4000),
                // O_NONBLOCK/MSG_DONTWAIT (0x40) con cuenta corta o -EAGAIN, y
                // espera de espacio interrumpible por señales. Antes: flags
                // ignorados, cuenta por trozo de 128 (parciales perdidos) y
                // espera muda de hasta 10 minutos.
                let sin_sigpipe = (flags & 0x4000) != 0; // MSG_NOSIGNAL
                if !process::pipe_has_readers(write_pipe) {
                    if !sin_sigpipe {
                        crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                        crate::process::signals::note_sigpipe();
                    }
                    return -32; // -EPIPE
                }
                let no_bloqueante = (flags & 0x40) != 0 || process::fd_no_bloqueante(&entry);
                let mut escrito = 0usize;
                let mut kbuf = [0u8; 128];
                while escrito < payload.len() {
                    let trozo = (payload.len() - escrito).min(128);
                    kbuf[..trozo].copy_from_slice(&payload[escrito..escrito + trozo]);
                    for i in 0..trozo {
                        if !process::pipe_write_byte(write_pipe, kbuf[i]) {
                            if !process::pipe_has_readers(write_pipe) {
                                if !sin_sigpipe {
                                    crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                    crate::process::signals::note_sigpipe();
                                }
                                return if escrito > 0 { escrito as i64 } else { -32 };
                            }
                            if no_bloqueante {
                                return if escrito == 0 { -11 } else { escrito as i64 };
                            }
                            let tope = crate::time::pit::ticks().wrapping_add(TOPE_BLOQUEO_TICKS);
                            while !process::pipe_has_space(write_pipe)
                                && process::pipe_has_readers(write_pipe)
                                && crate::time::pit::ticks() < tope
                                && !crate::process::signals::signal_interrupts() {
                                crate::process::scheduler::wait_hlt_preemptible();
                            }
                            if !process::pipe_has_readers(write_pipe) {
                                if !sin_sigpipe {
                                    crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                    crate::process::signals::note_sigpipe();
                                }
                                return if escrito > 0 { escrito as i64 } else { -32 };
                            }
                            if !process::pipe_write_byte(write_pipe, kbuf[i]) {
                                // Sin espacio: cuenta corta si ya hubo escritura.
                                return if escrito == 0 { -4 } else { escrito as i64 };
                            }
                        }
                        escrito += 1;
                    }
                }
                return escrito as i64;
            }
            if let FdType::Socket(sock_id) = entry.fd_type {
                if dest_addr_ptr == 0 {
                    return match crate::net::socket::socket_write(sock_id, &payload) {
                        Ok(sent) => sent as i64,
                        Err(e) => e as i64,
                    };
                } else {
                    match crate::net::socket::socket_sendto(sock_id, &payload, dst_ip, dst_port) {
                        Ok(sent) => return sent as i64,
                        // [2.1.1] Sin tarjeta: ENETUNREACH (como Linux sin ruta),
                        // no EINVAL, para que el programa pueda explicarlo.
                        Err(e) if e == crate::drivers::net::nic::ERR_SIN_NIC => return -101,
                        Err(_) => return -22,
                    }
                }
            }
        }
    }
    -1
}

pub(super) fn sys_recvfrom(
    fd: i32,
    buf_ptr: usize,
    len: usize,
    flags: i32,
    src_addr_ptr: usize,
    addrlen_ptr: usize,
) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; } // -EBADF
    if len > 0 && !verify_user_buffer(buf_ptr, len) {
        return -14; // -EFAULT
    }

    if let Some(proc) = process::current_process() {
        if let Some(entry) = process::fd_get(proc, fd as usize) {
            // [D-BUS / AF_UNIX] GIO/GDBus lee respuestas AUTH y mensajes sobre
            // sockets AF_UNIX mediante recv()/recvfrom() (syscall 45), simétrico
            // a sendto() (syscall 44). Antes caía al -9 (-EBADF) final.
            if let FdType::SocketPairEnd { .. } = entry.fd_type {
                if src_addr_ptr != 0 && addrlen_ptr != 0 {
                    let _ = paging::copy_to_user(addrlen_ptr, &0u32.to_le_bytes());
                }
                if len == 0 { return 0; }
                let (r, _) = sys_read_impl(fd, buf_ptr, len, 0, (flags & 0x40) != 0, false);
                return r;
            }
            if len == 0 {
                return -14;
            }
            if let FdType::Socket(sock_id) = entry.fd_type {
                crate::net::poll();

                // [T-241] Lectura corta antes que reservar lo que pida el usuario;
                // ningún datagrama ni trozo de TCP pasa de SOCKET_IO_MAX.
                let mut kbuf = alloc::vec![0u8; len.min(SOCKET_IO_MAX)];
                // [IPv6] Para UDP se espera aquí (hasta 5 s) con `socket_recvfrom`, que
                // conserva la dirección de origen (IPv4 o IPv6) del datagrama; antes la
                // espera caía en `socket_read` y el origen se perdía (sockaddr a ceros).
                let mut primero = crate::net::socket::socket_recvfrom(sock_id, &mut kbuf);
                if primero.is_none() && (flags & 0x40) == 0 && crate::net::socket::socket_is_dgram(sock_id) {
                    let inicio = crate::time::pit::ticks();
                    while primero.is_none() {
                        let e = crate::net::socket::socket_take_error(sock_id);
                        if e != 0 { return e as i64; }
                        if crate::time::pit::ticks().wrapping_sub(inicio) > 500 { return -11; }
                        crate::process::scheduler::wait_hlt_preemptible();
                        crate::net::poll();
                        primero = crate::net::socket::socket_recvfrom(sock_id, &mut kbuf);
                    }
                }
                if let Some((n, src_ip, src_port)) = primero {
                    if paging::copy_to_user(buf_ptr, &kbuf[..n]).is_err() {
                        return -14;
                    }
                    if src_addr_ptr != 0 && addrlen_ptr != 0 {
                        match src_ip {
                            crate::net::IpAddr::V4(a4) => {
                                let mut saddr = [0u8; 16];
                                saddr[0] = 2; // AF_INET lo
                                saddr[1] = 0; // AF_INET hi
                                saddr[2] = (src_port >> 8) as u8;
                                saddr[3] = (src_port & 0xFF) as u8;
                                saddr[4..8].copy_from_slice(&a4);
                                let _ = paging::copy_to_user(src_addr_ptr, &saddr);
                                let sixteen = 16u32;
                                let _ = paging::copy_to_user(addrlen_ptr, &sixteen.to_le_bytes());
                            }
                            crate::net::IpAddr::V6(a6) => {
                                // [IPv6 REAL] sockaddr_in6 sólo si el usuario reservó 28 bytes
                                let mut cap = [0u8; 4];
                                let _ = paging::copy_from_user(&mut cap, addrlen_ptr, 4);
                                if u32::from_le_bytes(cap) >= 28 {
                                    let mut saddr = [0u8; 28];
                                    saddr[0] = 10; saddr[2] = (src_port >> 8) as u8; saddr[3] = (src_port & 0xFF) as u8;
                                    saddr[8..24].copy_from_slice(&a6.0);
                                    let _ = paging::copy_to_user(src_addr_ptr, &saddr);
                                    let _ = paging::copy_to_user(addrlen_ptr, &28u32.to_le_bytes());
                                }
                            }
                        }
                    }
                    return n as i64;
                }

                if (flags & 0x40) != 0 {
                    return -11; // -EAGAIN
                }

                // [FRENTE B] Lectura TCP bloqueante real: se procesa la red
                // hasta que haya datos, llegue el FIN (EOF = 0) o venza el
                // plazo de 5 s (-EAGAIN). Con MSG_DONTWAIT se devuelve al instante.
                let inicio = crate::time::pit::ticks();
                let mut resultado = crate::net::socket::socket_read(sock_id, &mut kbuf);
                while let Err(-11) = resultado {
                    // [IPv6] ICMPv6 destino inalcanzable → error inmediato (no 5 s de espera)
                    let e = crate::net::socket::socket_take_error(sock_id);
                    if e != 0 { return e as i64; }
                    if crate::time::pit::ticks().wrapping_sub(inicio) > 500 { break; }
                    crate::process::scheduler::wait_hlt_preemptible();
                    crate::net::poll();
                    resultado = crate::net::socket::socket_read(sock_id, &mut kbuf);
                }
                match resultado {
                    Ok(n) => {
                        if paging::copy_to_user(buf_ptr, &kbuf[..n]).is_err() {
                            return -14;
                        }
                        if src_addr_ptr != 0 && addrlen_ptr != 0 {
                            let (src_ip, src_port) = crate::net::socket::socket_get_peer(sock_id).unwrap_or(([0,0,0,0], 0));
                            let mut saddr = [0u8; 16];
                            saddr[0] = 2; // AF_INET lo
                            saddr[1] = 0; // AF_INET hi
                            saddr[2] = (src_port >> 8) as u8;
                            saddr[3] = (src_port & 0xFF) as u8;
                            saddr[4..8].copy_from_slice(&src_ip);
                            let _ = paging::copy_to_user(src_addr_ptr, &saddr);
                            let sixteen = 16u32;
                            let _ = paging::copy_to_user(addrlen_ptr, &sixteen.to_le_bytes());
                        }
                        return n as i64;
                    }
                    Err(e) => {
                        if (flags & 0x40) != 0 {
                            return -11; // -EAGAIN
                        }
                        return e as i64;
                    }
                }
            }
        }
    }
    -9
}

// [CICLO 48] Descriptores en transito por SCM_RIGHTS: cola FIFO por tuberia
// de destino (la de lectura del receptor). Cada entrada ya lleva su
// referencia tomada (fd_clone_entry); si nadie la recoge se libera.
static SCM_COLA: Spinlock<alloc::vec::Vec<(u32, u64, process::FdEntry)>> = Spinlock::new(alloc::vec::Vec::new());
const SCM_MAX_FDS: usize = 16;

fn leer_msghdr(msg_ptr: usize) -> Result<MsgHdr, i64> {
    let hdr_size = core::mem::size_of::<MsgHdr>();
    if msg_ptr == 0 || !verify_user_buffer(msg_ptr, hdr_size) { return Err(-14); }
    let mut hdr_bytes = [0u8; core::mem::size_of::<MsgHdr>()];
    let len = hdr_bytes.len();
    if paging::copy_from_user(&mut hdr_bytes, msg_ptr, len).is_err() { return Err(-14); }
    let Some(hdr) = crate::mem::plain::read_from::<MsgHdr>(&hdr_bytes) else { return Err(-14) };
    if hdr.msg_iovlen > 1024 { return Err(-22); }
    if hdr.msg_iovlen > 0 && (hdr.msg_iov == 0 || !verify_user_buffer(hdr.msg_iov, hdr.msg_iovlen * 16)) { return Err(-14); }
    Ok(hdr)
}

pub(super) fn sys_sendmsg(sockfd: i32, msg_ptr: usize, _flags: i32) -> i64 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS { return -9; }
    let hdr = match leer_msghdr(msg_ptr) { Ok(h) => h, Err(e) => return e };
    let cur_proc = match process::current_process() { Some(p) => p, None => return -9 };
    let entry = match process::fd_get(cur_proc, sockfd as usize) { Some(e) => *e, None => return -9 };
    let destino = match entry.fd_type {
        FdType::SocketPairEnd { write_pipe, .. } => Some(write_pipe),
        FdType::Socket(_) => None,
        _ => return -88, // -ENOTSOCK
    };
    // 1) Datos auxiliares: SCM_RIGHTS duplica los descriptores AHORA (el
    //    emisor puede cerrarlos despues sin que el receptor los pierda).
    let mut clonados: alloc::vec::Vec<process::FdEntry> = alloc::vec::Vec::new();
    if hdr.msg_control != 0 && hdr.msg_controllen >= 16 {
        if !verify_user_buffer(hdr.msg_control, hdr.msg_controllen) { return -14; }
        let mut off = 0usize;
        while off + 16 <= hdr.msg_controllen {
            let mut ch = [0u8; 16];
            if paging::copy_from_user(&mut ch, hdr.msg_control + off, 16).is_err() { return -14; }
            let cmsg_len = u64::from_ne_bytes([ch[0],ch[1],ch[2],ch[3],ch[4],ch[5],ch[6],ch[7]]) as usize;
            let level = i32::from_ne_bytes([ch[8],ch[9],ch[10],ch[11]]);
            let tipo = i32::from_ne_bytes([ch[12],ch[13],ch[14],ch[15]]);
            if cmsg_len < 16 || off + cmsg_len > hdr.msg_controllen { return -22; }
            // [D-BUS] SCM_CREDENTIALS en el envio: libdbus manda sus
            // credenciales en el primer mensaje de la autenticacion EXTERNAL y
            // da por fallido el handshake si el kernel responde EPERM. El
            // emisor no elige identidad: se ignora el contenido y vale la del
            // proceso que escribe (igual que Linux).
            if level == 1 && tipo == 2 {
                // [D-BUS] Avanzar al siguiente cmsg: sin `off +=` un cmsg de
                // credenciales (como envia GIO/GDBus en GTK4) dejaba a sendmsg
                // en bucle infinito reteniendo el cerrojo del nucleo.
                off += (cmsg_len + 7) & !7;
                continue;
            }
            if level == 1 && tipo == 1 { // SOL_SOCKET / SCM_RIGHTS
                if destino.is_none() { return -22; }
                let n = (cmsg_len - 16) / 4;
                if n + clonados.len() > SCM_MAX_FDS { return -90; } // -EMSGSIZE
                for i in 0..n {
                    let mut fb = [0u8; 4];
                    if paging::copy_from_user(&mut fb, hdr.msg_control + off + 16 + i * 4, 4).is_err() { return -14; }
                    let fd = i32::from_ne_bytes(fb);
                    if fd < 0 || fd as usize >= process::MAX_FDS { for c in clonados { process::fd_entry_release(c); } return -9; }
                    match process::fd_get(cur_proc, fd as usize) {
                        Some(e) => { let mut c = process::fd_clone_entry(e); c.flags &= !1; clonados.push(c); }
                        None => { for c in clonados { process::fd_entry_release(c); } return -9; }
                    }
                }
            }
            off += (cmsg_len + 7) & !7;
        }
    }
    // 2) Datos: cada iovec se escribe por la ruta normal del descriptor.
    let mut total = 0i64;
    for i in 0..hdr.msg_iovlen {
        let mut iov_bytes = [0u8; 16];
        if paging::copy_from_user(&mut iov_bytes, hdr.msg_iov + i * 16, 16).is_err() { break; }
        let Some(iov) = crate::mem::plain::read_from::<IoVec>(&iov_bytes) else { break };
        if iov.iov_len == 0 { continue; }
        let r = sys_write(sockfd, iov.iov_base, iov.iov_len);
        if r < 0 { if total == 0 { for c in clonados { process::fd_entry_release(c); } return r; } break; }
        total += r;
        if (r as usize) < iov.iov_len { break; }
    }
    if let Some(p) = destino {
        // Anclados al desplazamiento del primer byte de ESTE mensaje.
        let ancla = process::pipe_totals(p).0 - total as u64;
        let mut cola = SCM_COLA.lock();
        for c in clonados { cola.push((p, ancla, c)); }
    }
    total
}

pub(super) fn sys_recvmsg(sockfd: i32, msg_ptr: usize, _flags: i32) -> i64 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS { return -9; }
    let hdr = match leer_msghdr(msg_ptr) { Ok(h) => h, Err(e) => return e };
    let cur_proc = match process::current_process() { Some(p) => p, None => return -9 };
    let entry = match process::fd_get(cur_proc, sockfd as usize) { Some(e) => *e, None => return -9 };
    let origen = match entry.fd_type {
        FdType::SocketPairEnd { read_pipe, .. } => Some(read_pipe),
        FdType::Socket(_) => None,
        _ => return -88,
    };
    // 1) Datos por la ruta normal de lectura (bloqueante segun el descriptor).
    let desde = origen.map(|p| process::pipe_totals(p).1).unwrap_or(0);
    let mut total = 0i64;
    for i in 0..hdr.msg_iovlen {
        let mut iov_bytes = [0u8; 16];
        if paging::copy_from_user(&mut iov_bytes, hdr.msg_iov + i * 16, 16).is_err() { break; }
        let Some(iov) = crate::mem::plain::read_from::<IoVec>(&iov_bytes) else { break };
        if iov.iov_len == 0 { continue; }
        let (r, _) = sys_read_impl(sockfd, iov.iov_base, iov.iov_len, 0, (_flags & 0x40) != 0, false);
        if r < 0 {
            if total == 0 { return r; } break;
        }
        total += r;
        if (r as usize) < iov.iov_len { break; }
    }
    // 2) Descriptores pendientes para esta tuberia -> nuevos fds del receptor.
    let mut msg_flags: i32 = 0;
    let mut controllen_usado = 0usize;
    if let Some(p) = origen {
        let recibidos: alloc::vec::Vec<process::FdEntry> = {
            let mut cola = SCM_COLA.lock();
            let mut v = alloc::vec::Vec::new();
            let mut i = 0;
            // Solo los fds anclados dentro del tramo [desde, hasta) leido ahora.
            let hasta = desde + total as u64;
            while i < cola.len() {
                let (pp, ancla, _) = cola[i];
                if pp == p && ancla >= desde && (ancla < hasta || hasta == desde) { v.push(cola.remove(i).2); } else { i += 1; }
            }
            v
        };
        // [D-BUS] Con SO_PASSCRED el receptor espera SCM_CREDENTIALS junto a los
        // datos (total > 0); si tambien viajan descriptores (SCM_RIGHTS), se
        // encadenan ambos mensajes auxiliares en msg_control (CMSG_NXTHDR).
        if total > 0 {
            let passcred = match process::fd_get(cur_proc, sockfd as usize) {
                Some(e) => match e.fd_type {
                    process::FdType::Socket(id) => crate::net::socket::get_passcred(id),
                    process::FdType::SocketPairEnd { read_pipe, write_pipe } =>
                        crate::net::socket::passcred_de_par(read_pipe, write_pipe),
                    _ => false,
                },
                None => false,
            };
            if passcred && hdr.msg_control != 0 && hdr.msg_controllen >= 28
                && verify_user_buffer(hdr.msg_control, hdr.msg_controllen) {
                crate::mem::plain::plain_struct! { #[repr(C)] #[derive(Clone, Copy)] struct Ucred { pid: i32, uid: u32, gid: u32 } }
                let mut ch = [0u8; 28];
                ch[0..8].copy_from_slice(&28u64.to_ne_bytes());          // cmsg_len
                ch[8..12].copy_from_slice(&1i32.to_ne_bytes());          // SOL_SOCKET
                ch[12..16].copy_from_slice(&2i32.to_ne_bytes());         // SCM_CREDENTIALS
                let (c_pid, c_uid, c_gid) = match process::current_process() {
                    Some(p) => (p.pid as i32, p.uid, p.gid),
                    None => (0, 0, 0),
                };
                let cred = Ucred { pid: c_pid, uid: c_uid, gid: c_gid };
                let cb = crate::mem::plain::as_bytes(&cred);
                ch[16..28].copy_from_slice(cb);
                if paging::copy_to_user(hdr.msg_control, &ch).is_err() { return -14; }
                controllen_usado = 32usize.min(hdr.msg_controllen);
            }
        }
        if !recibidos.is_empty() {
            let base_ctrl = hdr.msg_control + controllen_usado;
            let disp_ctrl = hdr.msg_controllen.saturating_sub(controllen_usado);
            let cabe = hdr.msg_control != 0 && disp_ctrl >= 20 && verify_user_buffer(base_ctrl, disp_ctrl);
            let max_fds = if cabe { ((disp_ctrl - 16) / 4).min(recibidos.len()) } else { 0 };
            if max_fds < recibidos.len() { msg_flags |= 0x8; } // MSG_CTRUNC
            let cloexec = (_flags & 0x4000_0000) != 0; // MSG_CMSG_CLOEXEC
            let mut nuevos: alloc::vec::Vec<i32> = alloc::vec::Vec::new();
            for (idx, e) in recibidos.into_iter().enumerate() {
                if idx < max_fds {
                    let mut e2 = e; if cloexec { e2.flags |= 1; }
                    match process::fd_alloc(cur_proc, e2) {
                        Some(fd) => nuevos.push(fd as i32),
                        None => { process::fd_entry_release(e2); msg_flags |= 0x8; }
                    }
                } else {
                    process::fd_entry_release(e);
                }
            }
            if cabe && !nuevos.is_empty() {
                let cmsg_len = (16 + nuevos.len() * 4) as u64;
                let mut ch = [0u8; 16];
                ch[0..8].copy_from_slice(&cmsg_len.to_ne_bytes());
                ch[8..12].copy_from_slice(&1i32.to_ne_bytes());
                ch[12..16].copy_from_slice(&1i32.to_ne_bytes());
                if paging::copy_to_user(base_ctrl, &ch).is_err() { return -14; }
                for (i, fd) in nuevos.iter().enumerate() {
                    if paging::copy_to_user(base_ctrl + 16 + i * 4, &fd.to_ne_bytes()).is_err() { return -14; }
                }
                controllen_usado += (((cmsg_len as usize) + 7) & !7).min(disp_ctrl);
            }
        }
    }
    // 3) Actualizar msg_controllen y msg_flags en el msghdr del usuario.
    let off_controllen = 40; let off_flags = 48;
    let _ = paging::copy_to_user(msg_ptr + off_controllen, &(controllen_usado as u64).to_ne_bytes());
    let _ = paging::copy_to_user(msg_ptr + off_flags, &msg_flags.to_ne_bytes());
    total
}

pub(super) fn sys_recvmmsg(sockfd: i32, msgvec_ptr: usize, vlen: u32, flags: u32, timeout_ptr: usize) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, sockfd as usize).is_none() {
        return -9; // -EBADF
    }
    if (flags & !0x4000) != 0 {
        return -22; // -EINVAL
    }
    if vlen == 0 || vlen > 1024 {
        return -22; // -EINVAL
    }
    if msgvec_ptr == 0 || !verify_user_buffer(msgvec_ptr, vlen as usize * 32) {
        return -14; // -EFAULT
    }
    if timeout_ptr != 0 {
        if !verify_user_buffer(timeout_ptr, 16) {
            return -14; // -EFAULT
        }
        let mut ts_buf = [0u8; 16];
        if paging::copy_from_user(&mut ts_buf, timeout_ptr, 16).is_err() {
            return -14;
        }
        let tv_nsec = i64::from_ne_bytes(ts_buf[8..16].try_into().unwrap_or_default());
        if tv_nsec < 0 || tv_nsec >= 1_000_000_000 {
            return -22; // -EINVAL
        }
    }
    0
}
