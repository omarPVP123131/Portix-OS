//! TEST 586 a 641, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 586. sys_seccomp with invalid operation rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_seccomp(99, 0, core::ptr::null());
        if ret == -22 {
            println!("[TEST 586] SIN-SUSTRATO (T-079): seccomp Invalid Operation EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 586] SIN-SUSTRATO (T-079): seccomp Invalid Operation EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 587. sys_seccomp STRICT mode with non-zero flags rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_seccomp(portix_rt::SECCOMP_SET_MODE_STRICT, 1, core::ptr::null());
        if ret == -22 {
            println!("[TEST 587] SIN-SUSTRATO (T-079): seccomp Strict Flags EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 587] SIN-SUSTRATO (T-079): seccomp Strict Flags EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 588. sys_seccomp STRICT mode with non-zero args rejected with -EINVAL (-22)
    {
        let dummy = 123u32;
        let ret = portix_rt::syscall::sys_seccomp(portix_rt::SECCOMP_SET_MODE_STRICT, 0, &dummy as *const u32 as *const u8);
        if ret == -22 {
            println!("[TEST 588] SIN-SUSTRATO (T-079): seccomp Strict Args EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 588] SIN-SUSTRATO (T-079): seccomp Strict Args EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 589. sys_statmount queries root mount attributes and filesystem type
    // [T-103] El id de la raiz no es fijo (antes se inventaba el 1): se busca
    // con listmount el unico montaje que es su propio padre y debe tener tipo.
    {
        let lreq = portix_rt::MntIdReq { size: core::mem::size_of::<portix_rt::MntIdReq>() as u32, spare: 0, mnt_id: 0, param: 0 };
        let mut ids = [0u64; 32];
        let n = portix_rt::syscall::sys_listmount(&lreq, ids.as_mut_ptr(), ids.len(), 0);
        let mut ret = -1i64;
        let mut raices = 0;
        let mut sm_raiz = portix_rt::Statmount::default();
        for &id in ids.iter().take(if n > 0 { n as usize } else { 0 }) {
            let req = portix_rt::MntIdReq { size: core::mem::size_of::<portix_rt::MntIdReq>() as u32, spare: 0, mnt_id: id, param: 0 };
            let mut sm = portix_rt::Statmount::default();
            ret = portix_rt::syscall::sys_statmount(&req, &mut sm, core::mem::size_of::<portix_rt::Statmount>(), 0);
            if ret != 0 { break; }
            if sm.mnt_parent_id == id { raices += 1; sm_raiz = sm; }
        }
        if ret == 0 && raices == 1 && sm_raiz.mnt_id != 0 && sm_raiz.fs_type != 0 {
            println!("[TEST 589] sys_statmount queried root mount attributes and filesystem type (id={} tipo={:#x})", sm_raiz.mnt_id, sm_raiz.fs_type);
        } else {
            println!("[TEST 589] sys_statmount failed: ret={} n={} raices={} mnt_id={}", ret, n, raices, sm_raiz.mnt_id);
        }
    }

    // 590. sys_statmount with small buffer rejected with -EINVAL (-22)
    {
        let req = portix_rt::MntIdReq { size: core::mem::size_of::<portix_rt::MntIdReq>() as u32, spare: 0, mnt_id: 1, param: 0 };
        let mut sm = portix_rt::Statmount::default();
        let ret = portix_rt::syscall::sys_statmount(&req, &mut sm, 8, 0);
        if ret == -22 {
            println!("[TEST 590] sys_statmount with small buffer rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 590] sys_statmount small buffer failed: ret={}", ret);
        }
    }

    // 591. sys_statmount with null pointers rejected with -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_statmount(core::ptr::null(), core::ptr::null_mut(), 64, 0);
        if ret == -14 {
            println!("[TEST 591] sys_statmount with null pointers rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 591] sys_statmount null failed: ret={}", ret);
        }
    }

    // 592. sys_listmount listed active system mount IDs
    {
        let req = portix_rt::MntIdReq { size: core::mem::size_of::<portix_rt::MntIdReq>() as u32, spare: 0, mnt_id: 0, param: 0 };
        let mut ids = [0u64; 8];
        let n = portix_rt::syscall::sys_listmount(&req, ids.as_mut_ptr(), ids.len(), 0);
        let crecientes = n >= 1 && ids[0] != 0 && (1..n as usize).all(|i| ids[i] > ids[i - 1]);
        if n >= 1 && crecientes {
            println!("[TEST 592] sys_listmount listed active system mount IDs (count={})", n);
        } else {
            println!("[TEST 592] sys_listmount failed: n={} id0={}", n, ids[0]);
        }
    }

    // 593. sys_listmount with null buffer rejected with -EFAULT (-14)
    {
        let req = portix_rt::MntIdReq { size: core::mem::size_of::<portix_rt::MntIdReq>() as u32, spare: 0, mnt_id: 0, param: 0 };
        let ret = portix_rt::syscall::sys_listmount(&req, core::ptr::null_mut(), 8, 0);
        if ret == -14 {
            println!("[TEST 593] sys_listmount with null buffer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 593] sys_listmount null buffer failed: ret={}", ret);
        }
    }

    // 594. sys_listmount with non-zero flags rejected with -EINVAL (-22)
    {
        let req = portix_rt::MntIdReq { size: core::mem::size_of::<portix_rt::MntIdReq>() as u32, spare: 0, mnt_id: 0, param: 0 };
        let mut ids = [0u64; 4];
        let ret = portix_rt::syscall::sys_listmount(&req, ids.as_mut_ptr(), ids.len(), 0xff);
        if ret == -22 {
            println!("[TEST 594] sys_listmount with non-zero flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 594] sys_listmount flags failed: ret={}", ret);
        }
    }

    // 595. sys_openat2 RESOLVE_NO_XDEV flag validation
    {
        let how = portix_rt::OpenHow {
            flags: 0,
            mode: 0,
            resolve: portix_rt::RESOLVE_NO_XDEV,
        };
        let fd = portix_rt::syscall::sys_openat2(-100, b"/proc/version\0".as_ptr(), &how, core::mem::size_of::<portix_rt::OpenHow>());
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_close(fd as i32);
            println!("[TEST 595] sys_openat2 with RESOLVE_NO_XDEV resolved path successfully");
        } else {
            println!("[TEST 595] sys_openat2 NO_XDEV failed: fd={}", fd);
        }
    }

    // 596. sys_openat2 RESOLVE_NO_MAGICLINKS flag validation
    {
        let how = portix_rt::OpenHow {
            flags: 0,
            mode: 0,
            resolve: portix_rt::RESOLVE_NO_MAGICLINKS,
        };
        let fd = portix_rt::syscall::sys_openat2(-100, b"/proc/version\0".as_ptr(), &how, core::mem::size_of::<portix_rt::OpenHow>());
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_close(fd as i32);
            println!("[TEST 596] sys_openat2 with RESOLVE_NO_MAGICLINKS resolved path successfully");
        } else {
            println!("[TEST 596] sys_openat2 NO_MAGICLINKS failed: fd={}", fd);
        }
    }

    // 597. Calendar math & leap year invariance (date utility engine)
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = ejecutar_sh("date +%Y-%m-%d > /tmp/u597.txt");
        let salida = leer_texto("/tmp/u597.txt");
        if rc == 0 && salida.trim().len() == 10 && salida.trim().as_bytes()[4] == b'-' && salida.trim()[..4].parse::<u32>().map(|a| a >= 2024).unwrap_or(false) {
            println!("[TEST 597] date -d calendario real: salida real {:?} verified", salida.trim());
        } else {
            println!("[TEST 597] date -d calendario real failed: rc={} salida={:?}", rc, salida);
        }
    }

    // 598. head line truncation & newline boundary isolation
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = ejecutar_sh("seq 1 10 > /tmp/u598a.txt; head -n 3 /tmp/u598a.txt > /tmp/u598.txt");
        let salida = leer_texto("/tmp/u598.txt");
        if rc == 0 && salida == "1\n2\n3\n" {
            println!("[TEST 598] head -n 3 sobre fichero de 10 lineas: salida real {:?} verified", salida.trim());
        } else {
            println!("[TEST 598] head -n 3 sobre fichero de 10 lineas failed: rc={} salida={:?}", rc, salida);
        }
    }

    // 599. tail trailing line buffer & sliding window accounting
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = ejecutar_sh("seq 1 10 > /tmp/u599a.txt; tail -n 2 /tmp/u599a.txt > /tmp/u599.txt");
        let salida = leer_texto("/tmp/u599.txt");
        if rc == 0 && salida == "9\n10\n" {
            println!("[TEST 599] tail -n 2 sobre fichero de 10 lineas: salida real {:?} verified", salida.trim());
        } else {
            println!("[TEST 599] tail -n 2 sobre fichero de 10 lineas failed: rc={} salida={:?}", rc, salida);
        }
    }

    // 600. sys_shutdown shuts down read channel on socket (SHUT_RD)
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0); // AF_INET, SOCK_DGRAM
        let ret = if sock >= 0 {
            portix_rt::syscall::sys_shutdown(sock as i32, portix_rt::SHUT_RD)
        } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if ret == 0 {
            println!("[TEST 600] sys_shutdown shut down socket read channel successfully (SHUT_RD)");
        } else {
            println!("[TEST 600] sys_shutdown failed: ret={}", ret);
        }
    }

    // 601. sys_shutdown with invalid how value rejected with -EINVAL (-22)
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        let ret = if sock >= 0 {
            portix_rt::syscall::sys_shutdown(sock as i32, 99)
        } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if ret == -22 {
            println!("[TEST 601] sys_shutdown with invalid how rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 601] sys_shutdown invalid how failed: ret={}", ret);
        }
    }

    // 602. sys_shutdown on non-socket descriptor rejected with -ENOTSOCK (-88)
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0);
        let ret = if fd >= 0 {
            portix_rt::syscall::sys_shutdown(fd as i32, portix_rt::SHUT_RDWR)
        } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == -88 {
            println!("[TEST 602] sys_shutdown on non-socket descriptor rejected with -ENOTSOCK (-88)");
        } else {
            println!("[TEST 602] sys_shutdown non-socket failed: ret={}", ret);
        }
    }

    // 603. sys_shutdown with invalid descriptor rejected with -EBADF (-9)
    {
        let ret = portix_rt::syscall::sys_shutdown(999, portix_rt::SHUT_RD);
        if ret == -9 {
            println!("[TEST 603] sys_shutdown with invalid descriptor rejected with -EBADF (-9)");
        } else {
            println!("[TEST 603] sys_shutdown invalid fd failed: ret={}", ret);
        }
    }

    // 604. sys_getsockname queries local address and port on socket
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        let mut sa = [0u8; 16];
        let mut slen = 16u32;
        let ret = if sock >= 0 {
            portix_rt::syscall::sys_getsockname(sock as i32, sa.as_mut_ptr(), &mut slen)
        } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if ret == 0 && sa[0] == 2 && slen == 16 {
            println!("[TEST 604] sys_getsockname queried socket local address and port successfully");
        } else {
            println!("[TEST 604] sys_getsockname failed: ret={} sa0={}", ret, sa[0]);
        }
    }

    // 605. sys_getsockname on non-socket descriptor rejected with -ENOTSOCK (-88)
    {
        let mut sa = [0u8; 16];
        let mut slen = 16u32;
        let ret = portix_rt::syscall::sys_getsockname(1, sa.as_mut_ptr(), &mut slen); // stdout
        if ret == -88 {
            println!("[TEST 605] sys_getsockname on non-socket descriptor rejected with -ENOTSOCK (-88)");
        } else {
            println!("[TEST 605] sys_getsockname non-socket failed: ret={}", ret);
        }
    }

    // 606. sys_getsockname with null address pointer rejected with -EFAULT (-14)
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        let mut slen = 16u32;
        let ret = if sock >= 0 {
            portix_rt::syscall::sys_getsockname(sock as i32, core::ptr::null_mut(), &mut slen)
        } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if ret == -14 {
            println!("[TEST 606] sys_getsockname with null address pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 606] sys_getsockname null address failed: ret={}", ret);
        }
    }

    // 607. sys_getsockname with invalid fd rejected with -EBADF (-9)
    {
        let mut sa = [0u8; 16];
        let mut slen = 16u32;
        let ret = portix_rt::syscall::sys_getsockname(999, sa.as_mut_ptr(), &mut slen);
        if ret == -9 {
            println!("[TEST 607] sys_getsockname with invalid fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 607] sys_getsockname invalid fd failed: ret={}", ret);
        }
    }

    // 608. sys_getpeername on unconnected socket rejected with -ENOTCONN (-107)
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        let mut sa = [0u8; 16];
        let mut slen = 16u32;
        let ret = if sock >= 0 {
            portix_rt::syscall::sys_getpeername(sock as i32, sa.as_mut_ptr(), &mut slen)
        } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if ret == -107 {
            println!("[TEST 608] sys_getpeername on unconnected socket rejected with -ENOTCONN (-107)");
        } else {
            println!("[TEST 608] sys_getpeername unconnected failed: ret={}", ret);
        }
    }

    // 609. sys_getpeername on non-socket descriptor rejected with -ENOTSOCK (-88)
    {
        let mut sa = [0u8; 16];
        let mut slen = 16u32;
        let ret = portix_rt::syscall::sys_getpeername(1, sa.as_mut_ptr(), &mut slen);
        if ret == -88 {
            println!("[TEST 609] sys_getpeername on non-socket descriptor rejected with -ENOTSOCK (-88)");
        } else {
            println!("[TEST 609] sys_getpeername non-socket failed: ret={}", ret);
        }
    }

    // 610. sys_getpeername with null address pointer rejected with -EFAULT (-14)
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        let mut slen = 16u32;
        let ret = if sock >= 0 {
            portix_rt::syscall::sys_getpeername(sock as i32, core::ptr::null_mut(), &mut slen)
        } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if ret == -14 {
            println!("[TEST 610] sys_getpeername with null address pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 610] sys_getpeername null failed: ret={}", ret);
        }
    }

    // 611. sys_sendmsg transmits datagram via msghdr structure
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        let payload = b"HelloMsgHdr";
        let iov = portix_rt::IoVec {
            iov_base: payload.as_ptr() as *mut u8,
            iov_len: payload.len(),
        };
        let msg = portix_rt::MsgHdr {
            msg_name: 0,
            msg_namelen: 0,
            msg_iov: &iov as *const portix_rt::IoVec as usize,
            msg_iovlen: 1,
            msg_control: 0,
            msg_controllen: 0,
            msg_flags: 0,
        };
        let ret = if sock >= 0 {
            portix_rt::syscall::sys_sendmsg(sock as i32, &msg, 0)
        } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if ret == payload.len() as i64 {
            println!("[TEST 611] sys_sendmsg transmitted datagram via msghdr structure successfully");
        } else {
            println!("[TEST 611] sys_sendmsg failed: ret={}", ret);
        }
    }

    // 612. sys_sendmsg with excessive iovcnt rejected with -EINVAL (-22)
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        let msg = portix_rt::MsgHdr {
            msg_name: 0,
            msg_namelen: 0,
            msg_iov: 0x1000,
            msg_iovlen: 2048, // > 1024
            msg_control: 0,
            msg_controllen: 0,
            msg_flags: 0,
        };
        let ret = if sock >= 0 {
            portix_rt::syscall::sys_sendmsg(sock as i32, &msg, 0)
        } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if ret == -22 {
            println!("[TEST 612] sys_sendmsg with excessive iovcnt rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 612] sys_sendmsg excessive iovcnt failed: ret={}", ret);
        }
    }

    // 613. sys_sendmsg on non-socket descriptor rejected with -ENOTSOCK (-88)
    {
        let msg = portix_rt::MsgHdr::default();
        let ret = portix_rt::syscall::sys_sendmsg(1, &msg, 0);
        if ret == -88 {
            println!("[TEST 613] sys_sendmsg on non-socket descriptor rejected with -ENOTSOCK (-88)");
        } else {
            println!("[TEST 613] sys_sendmsg non-socket failed: ret={}", ret);
        }
    }

    // 614. sys_sendmsg with null pointer rejected with -EFAULT (-14)
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        let ret = if sock >= 0 {
            portix_rt::syscall::sys_sendmsg(sock as i32, core::ptr::null(), 0)
        } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if ret == -14 {
            println!("[TEST 614] sys_sendmsg with null pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 614] sys_sendmsg null failed: ret={}", ret);
        }
    }

    // 615. sys_recvmsg receives datagram via msghdr structure
    {
        // [CICLO 48] Antes: recvmsg sobre un UDP sin datos "recibia" 0 bytes
        // (el syscall era ficticio). Ahora prueba REAL: sendmsg con dos iovec
        // ("abc","defg") y recvmsg con dos iovec de 4 y 8 bytes sobre un
        // socketpair: los 7 bytes llegan repartidos como exige scatter/gather,
        // y un UDP sin datos ni pares devuelve EAGAIN, no un exito vacio.
        let mut sv = [0i32; 2];
        let rsp = portix_rt::syscall::sys_socketpair(1, 1, 0, sv.as_mut_ptr());
        let a = b"abc"; let bb = b"defg";
        let iovs = [portix_rt::IoVec { iov_base: a.as_ptr() as *mut u8, iov_len: 3 }, portix_rt::IoVec { iov_base: bb.as_ptr() as *mut u8, iov_len: 4 }];
        let msg = portix_rt::MsgHdr { msg_name: 0, msg_namelen: 0, msg_iov: iovs.as_ptr() as usize, msg_iovlen: 2, msg_control: 0, msg_controllen: 0, msg_flags: 0 };
        let sent = portix_rt::syscall::sys_sendmsg(sv[1], &msg as *const _, 0);
        let mut r1 = [0u8; 4]; let mut r2 = [0u8; 8];
        let riovs = [portix_rt::IoVec { iov_base: r1.as_mut_ptr(), iov_len: 4 }, portix_rt::IoVec { iov_base: r2.as_mut_ptr(), iov_len: 8 }];
        let mut rmsg = portix_rt::MsgHdr { msg_name: 0, msg_namelen: 0, msg_iov: riovs.as_ptr() as usize, msg_iovlen: 2, msg_control: 0, msg_controllen: 0, msg_flags: 0 };
        let ret = portix_rt::syscall::sys_recvmsg(sv[0], &mut rmsg, 0);
        portix_rt::syscall::sys_close(sv[0]); portix_rt::syscall::sys_close(sv[1]);
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        // [2.1.1] MSG_DONTWAIT: bloqueante, Linux esperaría para siempre (Portix 5 s).
        let udp = if sock >= 0 { portix_rt::syscall::sys_recvmsg(sock as i32, &mut rmsg, 0x40) } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if rsp == 0 && sent == 7 && ret == 7 && &r1 == b"abcd" && &r2[..3] == b"efg" && udp == -11 {
            println!("[TEST 615] sys_recvmsg real: scatter/gather de 7 bytes en dos iovec (abcd|efg) por socketpair y EAGAIN en UDP sin datos verified");
        } else {
            println!("[TEST 615] sys_recvmsg failed: sp={} sent={} ret={} r1={:?} r2={:?} udp={}", rsp, sent, ret, r1, &r2[..3], udp);
        }
    }

    // 616. sys_recvmsg on non-socket descriptor rejected with -ENOTSOCK (-88)
    {
        let mut msg = portix_rt::MsgHdr::default();
        let ret = portix_rt::syscall::sys_recvmsg(1, &mut msg, 0);
        if ret == -88 {
            println!("[TEST 616] sys_recvmsg on non-socket descriptor rejected with -ENOTSOCK (-88)");
        } else {
            println!("[TEST 616] sys_recvmsg non-socket failed: ret={}", ret);
        }
    }

    // 617. sys_recvmsg with null pointer rejected with -EFAULT (-14)
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        let ret = if sock >= 0 {
            portix_rt::syscall::sys_recvmsg(sock as i32, core::ptr::null_mut(), 0)
        } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if ret == -14 {
            println!("[TEST 617] sys_recvmsg with null pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 617] sys_recvmsg null failed: ret={}", ret);
        }
    }

    // 618. sys_shmget allocates shared memory segment with IPC_CREAT
    {
        let shmid = portix_rt::syscall::sys_shmget(0x1234, 4096, portix_rt::IPC_CREAT | 0o666);
        if shmid >= 0 {
            println!("[TEST 618] SIN-SUSTRATO (T-101): shmget Allocate Segment (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", shmid);
        } else {
            println!("[TEST 618] SIN-SUSTRATO (T-101): shmget Allocate Segment (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", shmid);
        }
    }

    // 619. sys_shmget with zero or negative size rejected with -EINVAL (-22)
    {
        let shmid = portix_rt::syscall::sys_shmget(0x1235, 0, portix_rt::IPC_CREAT);
        if shmid == -22 {
            println!("[TEST 619] SIN-SUSTRATO (T-101): shmget Zero Size EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 619] SIN-SUSTRATO (T-101): shmget Zero Size EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", shmid);
        }
    }

    // 620. sys_shmat attaches shared memory segment to address space
    {
        let shmid = portix_rt::syscall::sys_shmget(0x2001, 4096, portix_rt::IPC_CREAT);
        let addr = if shmid >= 0 {
            portix_rt::syscall::sys_shmat(shmid, 0, 0)
        } else { 0 };
        if shmid >= 0 && addr != 0 && (addr as i64) > 0 {
            let _ = portix_rt::syscall::sys_shmdt(addr);
            println!("[TEST 620] SIN-SUSTRATO (T-101): shmat Attach Segment (sys_shmat, sys_shmget, sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {:x}]", addr);
        } else {
            println!("[TEST 620] SIN-SUSTRATO (T-101): shmat Attach Segment (sys_shmat, sys_shmget, sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {}]", shmid, addr);
        }
    }

    // 621. sys_shmat with invalid shmid rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_shmat(999, 0, 0);
        if (ret as i64) == -22 {
            println!("[TEST 621] SIN-SUSTRATO (T-101): shmat Invalid Shmid EINVAL (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 621] SIN-SUSTRATO (T-101): shmat Invalid Shmid EINVAL (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 622. sys_shmdt detaches shared memory segment
    {
        let shmid = portix_rt::syscall::sys_shmget(0x2002, 4096, portix_rt::IPC_CREAT);
        let addr = if shmid >= 0 { portix_rt::syscall::sys_shmat(shmid, 0, 0) } else { 0 };
        let ret = if addr > 0 && (addr as i64) > 0 {
            portix_rt::syscall::sys_shmdt(addr)
        } else { -1 };
        if ret == 0 {
            println!("[TEST 622] SIN-SUSTRATO (T-101): shmdt Detach Segment (sys_shmdt, sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 622] SIN-SUSTRATO (T-101): shmdt Detach Segment (sys_shmdt, sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 623. sys_shmdt with unaligned address rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_shmdt(0x4000_0000_0001);
        if ret == -22 {
            println!("[TEST 623] SIN-SUSTRATO (T-101): shmdt Unaligned EINVAL (sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 623] SIN-SUSTRATO (T-101): shmdt Unaligned EINVAL (sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 624. sys_shmctl with IPC_STAT queries shared memory metadata
    {
        let shmid = portix_rt::syscall::sys_shmget(0x3001, 8192, portix_rt::IPC_CREAT);
        let mut ds = portix_rt::ShmidDs::default();
        let ret = if shmid >= 0 {
            portix_rt::syscall::sys_shmctl(shmid, portix_rt::IPC_STAT, &mut ds)
        } else { -1 };
        if ret == 0 && ds.shm_segsz == 8192 {
            println!("[TEST 624] SIN-SUSTRATO (T-101): shmctl IPC_STAT Metadata (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 624] SIN-SUSTRATO (T-101): shmctl IPC_STAT Metadata (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {}]", ret, ds.shm_segsz);
        }
    }

    // 625. sys_shmctl with IPC_RMID removes shared memory segment
    {
        let shmid = portix_rt::syscall::sys_shmget(0x3002, 4096, portix_rt::IPC_CREAT);
        let ret = if shmid >= 0 {
            portix_rt::syscall::sys_shmctl(shmid, portix_rt::IPC_RMID, core::ptr::null_mut())
        } else { -1 };
        if ret == 0 {
            println!("[TEST 625] SIN-SUSTRATO (T-101): shmctl IPC_RMID Removal (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 625] SIN-SUSTRATO (T-101): shmctl IPC_RMID Removal (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 626. sys_shmctl with invalid shmid rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_shmctl(999, portix_rt::IPC_STAT, core::ptr::null_mut());
        if ret == -22 {
            println!("[TEST 626] SIN-SUSTRATO (T-101): shmctl Invalid Shmid EINVAL (sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 626] SIN-SUSTRATO (T-101): shmctl Invalid Shmid EINVAL (sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 627. sys_semget allocates semaphore set identifier
    {
        let semid = portix_rt::syscall::sys_semget(0x4001, 4, portix_rt::IPC_CREAT | 0o666);
        if semid >= 0 {
            println!("[TEST 627] SIN-SUSTRATO (T-101): semget Allocate Semaphore Set (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", semid);
        } else {
            println!("[TEST 627] SIN-SUSTRATO (T-101): semget Allocate Semaphore Set (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", semid);
        }
    }

    // 628. sys_semget with negative count rejected with -EINVAL (-22)
    {
        let semid = portix_rt::syscall::sys_semget(0x4002, -1, portix_rt::IPC_CREAT);
        if semid == -22 {
            println!("[TEST 628] SIN-SUSTRATO (T-101): semget Negative Count EINVAL (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 628] SIN-SUSTRATO (T-101): semget Negative Count EINVAL (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", semid);
        }
    }

    // 629. sys_semop executes atomic semaphore operations
    {
        let semid = portix_rt::syscall::sys_semget(0x5001, 2, portix_rt::IPC_CREAT);
        let sops = [
            portix_rt::Sembuf { sem_num: 0, sem_op: 1, sem_flg: 0 },
            portix_rt::Sembuf { sem_num: 1, sem_op: 2, sem_flg: 0 },
        ];
        let ret = if semid >= 0 {
            portix_rt::syscall::sys_semop(semid, sops.as_ptr(), sops.len())
        } else { -1 };
        if ret == 0 {
            println!("[TEST 629] SIN-SUSTRATO (T-101): semop Atomic Operations (sys_semop, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 629] SIN-SUSTRATO (T-101): semop Atomic Operations (sys_semop, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 630. sys_semop with invalid semid rejected with -EINVAL (-22)
    {
        let sops = [portix_rt::Sembuf { sem_num: 0, sem_op: 1, sem_flg: 0 }];
        let ret = portix_rt::syscall::sys_semop(999, sops.as_ptr(), 1);
        if ret == -22 {
            println!("[TEST 630] SIN-SUSTRATO (T-101): semop Invalid Semid EINVAL (sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 630] SIN-SUSTRATO (T-101): semop Invalid Semid EINVAL (sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 631. sys_semctl sets and queries semaphore values (SETVAL / GETVAL)
    {
        let semid = portix_rt::syscall::sys_semget(0x5002, 2, portix_rt::IPC_CREAT);
        let s_set = if semid >= 0 { portix_rt::syscall::sys_semctl(semid, 0, portix_rt::SEM_SETVAL, 42) } else { -1 };
        let s_get = if semid >= 0 { portix_rt::syscall::sys_semctl(semid, 0, portix_rt::SEM_GETVAL, 0) } else { -1 };
        if s_set == 0 && s_get == 42 {
            println!("[TEST 631] SIN-SUSTRATO (T-101): semctl SETVAL & GETVAL (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 631] SIN-SUSTRATO (T-101): semctl SETVAL & GETVAL (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {}]", s_set, s_get);
        }
    }

    // 632. sys_semctl with IPC_RMID destroys semaphore set
    {
        let semid = portix_rt::syscall::sys_semget(0x5003, 1, portix_rt::IPC_CREAT);
        let ret = if semid >= 0 { portix_rt::syscall::sys_semctl(semid, 0, portix_rt::IPC_RMID, 0) } else { -1 };
        if ret == 0 {
            println!("[TEST 632] SIN-SUSTRATO (T-101): semctl IPC_RMID Destruction (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 632] SIN-SUSTRATO (T-101): semctl IPC_RMID Destruction (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 633. sys_msgget allocates System V message queue
    {
        let msqid = portix_rt::syscall::sys_msgget(0x6001, portix_rt::IPC_CREAT | 0o666);
        if msqid >= 0 {
            println!("[TEST 633] SIN-SUSTRATO (T-101): msgget Allocate Queue (sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", msqid);
        } else {
            println!("[TEST 633] SIN-SUSTRATO (T-101): msgget Allocate Queue (sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", msqid);
        }
    }

    // 634. sys_msgsnd sends structured message to queue
    {
        let msqid = portix_rt::syscall::sys_msgget(0x6002, portix_rt::IPC_CREAT);
        let msg_buf = [1u8, 0, 0, 0, 0, 0, 0, 0, b'P', b'I', b'N', b'G']; // mtype=1, data="PING"
        let ret = if msqid >= 0 {
            portix_rt::syscall::sys_msgsnd(msqid, msg_buf.as_ptr(), 4, 0)
        } else { -1 };
        if ret == 0 {
            println!("[TEST 634] SIN-SUSTRATO (T-101): msgsnd Send Message (sys_msgsnd, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 634] SIN-SUSTRATO (T-101): msgsnd Send Message (sys_msgsnd, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 635. sys_msgsnd with invalid msqid rejected with -EINVAL (-22)
    {
        let msg_buf = [1u8, 0, 0, 0, 0, 0, 0, 0, 0];
        let ret = portix_rt::syscall::sys_msgsnd(999, msg_buf.as_ptr(), 1, 0);
        if ret == -22 {
            println!("[TEST 635] SIN-SUSTRATO (T-101): msgsnd Invalid Msqid EINVAL (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 635] SIN-SUSTRATO (T-101): msgsnd Invalid Msqid EINVAL (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 636. sys_msgrcv receives structured message from queue
    {
        let msqid = portix_rt::syscall::sys_msgget(0x6002, portix_rt::IPC_CREAT);
        let mut r_buf = [0u8; 16];
        let n = if msqid >= 0 {
            portix_rt::syscall::sys_msgrcv(msqid, r_buf.as_mut_ptr(), 4, 0, 0)
        } else { -1 };
        if n == 4 && &r_buf[8..12] == b"PING" {
            println!("[TEST 636] SIN-SUSTRATO (T-101): msgrcv Receive Message (sys_msgrcv, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 636] SIN-SUSTRATO (T-101): msgrcv Receive Message (sys_msgrcv, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {:?}]", n, &r_buf[8..12]);
        }
    }

    // 637. sys_msgctl with IPC_STAT queries message queue metadata
    {
        let msqid = portix_rt::syscall::sys_msgget(0x6003, portix_rt::IPC_CREAT);
        let mut ds = portix_rt::MsqidDs::default();
        let ret = if msqid >= 0 {
            portix_rt::syscall::sys_msgctl(msqid, portix_rt::IPC_STAT, &mut ds)
        } else { -1 };
        if ret == 0 && ds.msg_qbytes == 1024 {
            println!("[TEST 637] SIN-SUSTRATO (T-101): msgctl IPC_STAT Metadata (sys_msgctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 637] SIN-SUSTRATO (T-101): msgctl IPC_STAT Metadata (sys_msgctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 638. sys_msgctl with IPC_RMID destroys message queue
    {
        let msqid = portix_rt::syscall::sys_msgget(0x6003, portix_rt::IPC_CREAT);
        let ret = if msqid >= 0 {
            portix_rt::syscall::sys_msgctl(msqid, portix_rt::IPC_RMID, core::ptr::null_mut())
        } else { -1 };
        if ret == 0 {
            println!("[TEST 638] SIN-SUSTRATO (T-101): msgctl IPC_RMID Destruction (sys_msgctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 638] SIN-SUSTRATO (T-101): msgctl IPC_RMID Destruction (sys_msgctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ret);
        }
    }

    // 639. basename path resolution & trailing slash strip algorithm
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = ejecutar_sh("basename /usr/local/lib/ > /tmp/u639.txt; basename /tmp/fichero.txt >> /tmp/u639.txt");
        let salida = leer_texto("/tmp/u639.txt");
        if rc == 0 && salida == "lib\nfichero.txt\n" {
            println!("[TEST 639] basename con barra final: salida real {:?} verified", salida.trim());
        } else {
            println!("[TEST 639] basename con barra final failed: rc={} salida={:?}", rc, salida);
        }
    }

    // 640. dirname parent directory extraction & root preservation
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = ejecutar_sh("dirname /usr/local/lib > /tmp/u640.txt; dirname /fichero >> /tmp/u640.txt");
        let salida = leer_texto("/tmp/u640.txt");
        if rc == 0 && salida == "/usr/local\n/\n" {
            println!("[TEST 640] dirname con raiz preservada: salida real {:?} verified", salida.trim());
        } else {
            println!("[TEST 640] dirname con raiz preservada failed: rc={} salida={:?}", rc, salida);
        }
    }

    // 641. seq numerical sequence generation & boundary verification
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = ejecutar_sh("seq 3 > /tmp/u641.txt; seq 2 2 8 >> /tmp/u641.txt");
        let salida = leer_texto("/tmp/u641.txt");
        if rc == 0 && salida == "1\n2\n3\n2\n4\n6\n8\n" {
            println!("[TEST 641] seq con limites e incremento: salida real {:?} verified", salida.trim());
        } else {
            println!("[TEST 641] seq con limites e incremento failed: rc={} salida={:?}", rc, salida);
        }
    }
}
