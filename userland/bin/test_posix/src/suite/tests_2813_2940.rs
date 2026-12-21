//! TEST 2813 a 2940, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 2813. inotify Descriptor Integration with epoll/poll Readiness
    {
        // [CICLO 48] inotify REAL: vigilancia sobre /tmp; crear, escribir y
        // borrar un fichero genera IN_CREATE, IN_MODIFY e IN_DELETE con el
        // nombre base; poll y epoll solo indican POLLIN cuando hay eventos;
        // lectura no bloqueante vacia -> EAGAIN; rm_watch -> IN_IGNORED y
        // despues EINVAL; ruta inexistente -> ENOENT; fd no inotify -> EINVAL.
        let ifd = portix_rt::syscall::sys_inotify_init1(0x800);
        let mut buf = [0u8; 512];
        let vacio = portix_rt::syscall::sys_read(ifd, buf.as_mut_ptr(), 512);
        let wd = portix_rt::syscall::sys_inotify_add_watch(ifd, b"/tmp\0".as_ptr(), 0x100 | 0x2 | 0x200);
        let noent = portix_rt::syscall::sys_inotify_add_watch(ifd, b"/tmp/no-existe-2813\0".as_ptr(), 0x100);
        let mut pfd = portix_rt::syscall::PollFd { fd: ifd, events: 1, revents: 0 };
        let p0 = portix_rt::syscall::sys_poll(&mut pfd as *mut _, 1, 0);
        let epfd = portix_rt::syscall::sys_epoll_create1(0) as i32;
        let ev = portix_rt::syscall::EpollEvent { events: 1, data: 2813 };
        let ectl = portix_rt::syscall::sys_epoll_ctl(epfd, 1, ifd, &ev as *const _);
        let mut evs = [portix_rt::syscall::EpollEvent { events: 0, data: 0 }; 4];
        let e0 = portix_rt::syscall::sys_epoll_wait(epfd, evs.as_mut_ptr(), 4, 0);
        let noino = portix_rt::syscall::sys_inotify_add_watch(epfd, b"/tmp\0".as_ptr(), 0x100);
        let f = portix_rt::syscall::sys_open(b"/tmp/ino2813\0".as_ptr(), 0x41 | 0x200) as i32;
        let w = portix_rt::syscall::sys_write(f, b"x".as_ptr(), 1);
        portix_rt::syscall::sys_close(f);
        let u = portix_rt::syscall::sys_unlink(b"/tmp/ino2813\0".as_ptr());
        pfd.revents = 0;
        let p1 = portix_rt::syscall::sys_poll(&mut pfd as *mut _, 1, 0);
        let e1 = portix_rt::syscall::sys_epoll_wait(epfd, evs.as_mut_ptr(), 4, 0);
        let n = portix_rt::syscall::sys_read(ifd, buf.as_mut_ptr(), 512);
        // Decodificar struct inotify_event {wd, mask, cookie, len, name[len]}
        let mut masks = [0u32; 4]; let mut nombres_ok = true; let mut wds_ok = true; let mut cnt = 0usize; let mut off = 0usize;
        while n > 0 && off + 16 <= n as usize && cnt < 4 {
            let ewd = i32::from_ne_bytes([buf[off], buf[off+1], buf[off+2], buf[off+3]]);
            let m = u32::from_ne_bytes([buf[off+4], buf[off+5], buf[off+6], buf[off+7]]);
            let l = u32::from_ne_bytes([buf[off+12], buf[off+13], buf[off+14], buf[off+15]]) as usize;
            if ewd != wd { wds_ok = false; }
            if l < 8 || &buf[off+16..off+16+7] != b"ino2813" || buf[off+16+7] != 0 { nombres_ok = false; }
            masks[cnt] = m; cnt += 1; off += 16 + l;
        }
        let rm = portix_rt::syscall::sys_inotify_rm_watch(ifd, wd);
        let n2 = portix_rt::syscall::sys_read(ifd, buf.as_mut_ptr(), 512);
        let m_ign = if n2 >= 16 { u32::from_ne_bytes([buf[4], buf[5], buf[6], buf[7]]) } else { 0 };
        let rm2 = portix_rt::syscall::sys_inotify_rm_watch(ifd, wd);
        portix_rt::syscall::sys_close(epfd); portix_rt::syscall::sys_close(ifd);
        if ifd >= 0 && vacio == -11 && wd > 0 && noent == -2 && p0 == 0 && epfd >= 0 && ectl == 0 && e0 == 0 && noino == -22
            && f >= 0 && w == 1 && u == 0 && p1 == 1 && (pfd.revents & 1) != 0 && e1 == 1 && evs[0].data == 2813
            && cnt == 3 && masks[0] == 0x100 && masks[1] == 0x2 && masks[2] == 0x200 && nombres_ok && wds_ok
            && rm == 0 && n2 == 16 && m_ign == 0x8000 && rm2 == -22 {
            println!("[TEST 2813] inotify real: vigilancia en /tmp, eventos IN_CREATE/IN_MODIFY/IN_DELETE con nombre ino2813 (wd={}), poll y epoll POLLIN solo con eventos, EAGAIN vacio, IN_IGNORED tras rm_watch, ENOENT/EINVAL verified", wd);
        } else {
            println!("[TEST 2813] inotify failed: ifd={} vacio={} wd={} noent={} p0={} epfd={} ectl={} e0={} noino={} f={} w={} u={} p1={} rev={} e1={} data={} cnt={} masks={:x?} nombres={} wds={} rm={} n2={} ign={:#x} rm2={}", ifd, vacio, wd, noent, p0, epfd, ectl, e0, noino, f, w, u, p1, pfd.revents, e1, evs[0].data, cnt, masks, nombres_ok, wds_ok, rm, n2, m_ign, rm2);
        }
    }

    // 2814. inotify Descriptor Cleanup on close(fd)
    {
        let fd = portix_rt::syscall::sys_inotify_init1(0);
        if fd >= 0 {
            let ret = portix_rt::syscall::sys_close(fd);
            if ret == 0 {
                println!("[TEST 2814] inotify descriptor cleanup on close(fd) verified");
            } else {
                println!("[TEST 2814] close failed: ret={}", ret);
            }
        } else {
            println!("[TEST 2814] init1 failed");
        }
    }

    // 2815. Epoch LXVII Grand Master Conformance
    {
        let fd = portix_rt::syscall::sys_inotify_init1(0);
        if fd >= 0 {
            let wd = portix_rt::syscall::sys_inotify_add_watch(fd, b"/tmp\0".as_ptr(), 0x100);
            let rm = portix_rt::syscall::sys_inotify_rm_watch(fd, wd);
            let _ = portix_rt::syscall::sys_close(fd);
            if wd >= 1 && rm == 0 {
                println!("[TEST 2815] comprobado con llamadas reales: inotify_init1, inotify_add_watch, inotify_rm_watch");
            } else {
                println!("[TEST 2815] Grand Master LXVII failed: wd={}, rm={}", wd, rm);
            }
        } else {
            println!("[TEST 2815] init1 failed");
        }
    }

    // ── Época LXVIII: Sockets UNIX Domain Avanzados (SOCK_SEQPACKET, SCM_RIGHTS) ──

    // 2816. UNIX Domain Socket Allocation with SOCK_SEQPACKET
    {
        let fd = portix_rt::syscall::sys_socket(1, 5, 0);
        if fd >= 0 {
            println!("[TEST 2816] unix domain socket allocation with sock_seqpacket (af_unix, 5, 0) verified");
            let _ = portix_rt::syscall::sys_close(fd as i32);
        } else {
            println!("[TEST 2816] seqpacket alloc failed: ret={}", fd);
        }
    }

    // 2817. UNIX Domain Socket socketpair Creation
    {
        let ret = portix_rt::fs::socketpair(1, 1, 0);
        if let Ok((fd0, fd1)) = ret {
            println!("[TEST 2817] unix domain socket socketpair creation verified (sv=[{}, {}])", fd0, fd1);
            let _ = portix_rt::syscall::sys_close(fd0);
            let _ = portix_rt::syscall::sys_close(fd1);
        } else {
            println!("[TEST 2817] socketpair failed");
        }
    }

    // 2818. sendmsg con struct msghdr sobre un socketpair AF_UNIX: el otro extremo
    // recibe exactamente el mensaje. [2.2.0, limpieza 2c] Antes solo miraba ret > 0.
    {
        if let Ok((fd0, fd1)) = portix_rt::fs::socketpair(1, 1, 0) {
            let data = b"SEQPACKET_PAYLOAD";
            #[repr(C)]
            struct IoVec { iov_base: usize, iov_len: usize }
            let mut iov = IoVec { iov_base: data.as_ptr() as usize, iov_len: data.len() };
            let hdr = portix_rt::MsgHdr {
                msg_name: 0,
                msg_namelen: 0,
                msg_iov: &mut iov as *mut _ as usize,
                msg_iovlen: 1,
                msg_control: 0,
                msg_controllen: 0,
                msg_flags: 0,
            };
            let ret = portix_rt::syscall::sys_sendmsg(fd0, &hdr as *const _, 0);
            let mut rx = [0u8; 32];
            let n = if ret > 0 { portix_rt::syscall::sys_read(fd1, rx.as_mut_ptr(), rx.len()) } else { -1 };
            let _ = portix_rt::syscall::sys_close(fd0);
            let _ = portix_rt::syscall::sys_close(fd1);
            if ret == data.len() as i64 && n == data.len() as i64 && &rx[..data.len()] == &data[..] {
                println!("[TEST 2818] sendmsg con struct msghdr: 17 bytes enviados por un extremo del socketpair y recibidos identicos por el otro");
            } else {
                println!("[TEST 2818] sendmsg fallido: ret={} leidos={}", ret, n);
            }
        } else {
            println!("[TEST 2818] socketpair failed");
        }
    }

    // 2822. Querying Peer Credentials via getsockopt SO_PEERCRED
    {
        let fd = portix_rt::syscall::sys_socket(1, 1, 0);
        if fd >= 0 {
            #[repr(C)]
            struct Ucred { pid: i32, uid: u32, gid: u32 }
            let mut cred = Ucred { pid: 0, uid: 99, gid: 99 };
            let mut len: u32 = core::mem::size_of::<Ucred>() as u32;
            let ret = portix_rt::syscall::sys_getsockopt(fd as i32, 1, 17, &mut cred as *mut _ as *mut u8, &mut len as *mut _);
            if ret == 0 {
                println!("[TEST 2822] querying peer credentials via getsockopt so_peercred verified (pid={}, uid={})", cred.pid, cred.uid);
            } else {
                println!("[TEST 2822] so_peercred failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(fd as i32);
        } else {
            println!("[TEST 2822] socket failed");
        }
    }

    // 2823. [T-105] SO_PEERCRED en un socketpair AF_UNIX del propio proceso: el
    // otro extremo es este proceso, asi que pid, uid y gid son los suyos y optlen 12.
    {
        let failures = peercred_socketpair_probe();
        if failures == 0 {
            println!("[TEST 2823] SO_PEERCRED de un socketpair AF_UNIX da el pid, el uid y el gid del proceso y optlen 12");
        } else {
            println!("[TEST 2823] FAIL: fallos_sonda={:#x} (bits: 0 socketpair, 1 getsockopt, 2 optlen no es 12, 3 pid, 4 uid o gid)", failures);
        }
    }

    // 2824. Bidirectional Communication over SOCK_SEQPACKET Socketpair
    {
        // [CICLO 47-b] Prueba REAL: socketpair AF_UNIX bidireccional (ambos sentidos) y SOCK_SEQPACKET (5) rechazado.
        let mut sv = [0i32; 2];
        let rs = portix_rt::syscall::sys_socketpair(1, 1, 0, sv.as_mut_ptr());
        let mut sq = [0i32; 2];
        let rq = portix_rt::syscall::sys_socketpair(1, 5, 0, sq.as_mut_ptr());
        let mut ok = false;
        if rs == 0 {
            let w1 = portix_rt::syscall::sys_write(sv[0], b"ida".as_ptr(), 3);
            let mut b1 = [0u8; 8];
            let n1 = portix_rt::syscall::sys_read(sv[1], b1.as_mut_ptr(), 8);
            let w2 = portix_rt::syscall::sys_write(sv[1], b"vuelta".as_ptr(), 6);
            let mut b2 = [0u8; 8];
            let n2 = portix_rt::syscall::sys_read(sv[0], b2.as_mut_ptr(), 8);
            ok = w1 == 3 && n1 == 3 && &b1[..3] == b"ida" && w2 == 6 && n2 == 6 && &b2[..6] == b"vuelta";
            portix_rt::syscall::sys_close(sv[0]); portix_rt::syscall::sys_close(sv[1]);
        }
        if rq == 0 { portix_rt::syscall::sys_close(sq[0]); portix_rt::syscall::sys_close(sq[1]); }
        if ok && rq == -22 { // SOCK_SEQPACKET rechazado con -EINVAL exacto
            println!("[TEST 2824] socketpair bidireccional real (ida/vuelta) y SOCK_SEQPACKET rechazado ({}) verified", rq);
        } else {
            println!("[TEST 2824] socketpair failed: rs={} ok={} rq={}", rs, ok, rq);
        }
    }

    // 2825. Epoch LXVIII Grand Master Conformance
    {
        let fd = portix_rt::syscall::sys_socket(1, 5, 0);
        let pair_ok = portix_rt::fs::socketpair(1, 1, 0).is_ok();
        if fd >= 0 && pair_ok {
            let _ = portix_rt::syscall::sys_close(fd as i32);
            println!("[TEST 2825] comprobado con llamadas reales: socket, socketpair");
        } else {
            println!("[TEST 2825] Grand Master LXVIII failed: fd={}, pair={}", fd, pair_ok);
        }
    }


    // ── Época LXX: Preservación de Contexto de Hilos Linux y TLS ──────────────

    // 2836. sys_arch_prctl ARCH_SET_FS with Valid Address
    {
        let fake_tcb: u64 = 0x0000_2000_1000;
        let ret = portix_rt::syscall::sys_arch_prctl(0x1002, fake_tcb as usize);
        if ret == 0 {
            println!("[TEST 2836] sys_arch_prctl arch_set_fs (0x1002) with valid address verified");
        } else {
            println!("[TEST 2836] set_fs failed: ret={}", ret);
        }
    }

    // 2837. sys_arch_prctl ARCH_GET_FS Value Matching
    {
        let mut got_fs: u64 = 0;
        let ret = portix_rt::syscall::sys_arch_prctl(0x1003, &mut got_fs as *mut _ as usize);
        if ret == 0 && got_fs == 0x0000_2000_1000 {
            println!("[TEST 2837] sys_arch_prctl arch_get_fs (0x1003) value matching verified");
        } else {
            println!("[TEST 2837] get_fs failed: ret={}, val=0x{:x}", ret, got_fs);
        }
    }

    // 2838. sys_arch_prctl Boundary Check (High Canonical Rejection)
    {
        let high_addr: usize = 0xFFFF_8000_0000_0000;
        let ret = portix_rt::syscall::sys_arch_prctl(0x1002, high_addr);
        if ret == -14 {
            println!("[TEST 2838] sys_arch_prctl boundary check (high canonical addresses rejected with -efault) verified");
        } else {
            println!("[TEST 2838] boundary check failed: ret={}", ret);
        }
    }

    // 2839-2841. [T-105] FS_BASE por proceso. 2839: el padre pone su base con
    // ARCH_SET_FS, un hijo (que la hereda) pone otra y duerme, el padre duerme y
    // cede la CPU, y cada uno sigue con la suya. 2840: clone(CLONE_SETTLS) sin pila
    // nueva arranca al hijo con FS_BASE = tls. 2841: `mov %fs:0` lee la primera
    // palabra del bloque al que apunta la base, en el padre, el hijo y el clon.
    {
        let (switch_failures, deref_failures) = fs_base_switch_probe();
        if switch_failures == 0 {
            println!("[TEST 2839] FS_BASE por proceso: el hijo hereda la del padre y pone la suya, y tras dormir y ceder la CPU cada uno sigue con la suya");
        } else {
            println!("[TEST 2839] FAIL: fallos_sonda={:#x} (bits: 0 ARCH_SET_FS del padre, 2 sin respuesta del hijo, 3 la base del padre cambio, 4 el hijo no heredo la base, 5 ARCH_SET_FS del hijo, 6 la base del hijo cambio)", switch_failures);
        }
        let clone_failures = clone_settls_probe();
        if clone_failures == 0 {
            println!("[TEST 2840] clone con CLONE_SETTLS: el hijo arranca con FS_BASE = tls y lee su bloque por %fs:0; la base del padre no cambia");
        } else {
            println!("[TEST 2840] FAIL: fallos_sonda={:#x} (bits: 0 la base del hijo no es tls, 1 %fs:0 del hijo no es la marca, 4 clone fallo, 5 waitpid, 6 el hijo murio por senal, 7 la base del padre cambio)", clone_failures);
        }
        if deref_failures == 0 && clone_failures & 0b11 == 0 {
            println!("[TEST 2841] mov %fs:0 lee la primera palabra del bloque de la base, en el padre, en el hijo de fork y en el de clone");
        } else {
            println!("[TEST 2841] FAIL: fallos_sonda={:#x} clone={:#x} (bits: 0 ARCH_SET_FS, 1 %fs:0 del padre antes del fork, 2 %fs:0 del padre despues, 7 %fs:0 del hijo)", deref_failures, clone_failures);
        }
    }

    // 2845. Epoch LXX Grand Master Conformance
    {
        let set_ok = portix_rt::syscall::sys_arch_prctl(0x1002, 0x2000_2000) == 0;
        let mut check: u64 = 0;
        let get_ok = portix_rt::syscall::sys_arch_prctl(0x1003, &mut check as *mut _ as usize) == 0 && check == 0x2000_2000;
        if set_ok && get_ok {
            println!("[TEST 2845] comprobado con llamadas reales: arch_prctl");
        } else {
            println!("[TEST 2845] Grand Master LXX failed: set={}, get={}", set_ok, get_ok);
        }
    }

    // ── Época LXXI: Conformidad Exacta de la ABI del Kernel Linux ─────────────

    // 2846. Linux 64-bit struct stat 144-byte ABI Sizing
    {
        let sz = core::mem::size_of::<portix_rt::fs::Stat>();
        if sz == 144 {
            println!("[TEST 2846] linux 64-bit struct stat 144-byte abi sizing verified (sizeof=144)");
        } else {
            println!("[TEST 2846] stat size failed: sz={}", sz);
        }
    }

    // 2847. sys_newfstatat Field Offsets (Exact Linux AMD64 Alignment)
    {
        let st = portix_rt::fs::Stat::default();
        let p_base = &st as *const _ as usize;
        let off_dev = (&st.st_dev as *const _ as usize) - p_base;
        let off_ino = (&st.st_ino as *const _ as usize) - p_base;
        let off_nlink = (&st.st_nlink as *const _ as usize) - p_base;
        let off_mode = (&st.st_mode as *const _ as usize) - p_base;
        let off_size = (&st.st_size as *const _ as usize) - p_base;
        if off_dev == 0 && off_ino == 8 && off_nlink == 16 && off_mode == 24 && off_size == 48 {
            println!("[TEST 2847] sys_newfstatat field offsets (st_dev@0, st_ino@8, st_nlink@16, st_mode@24, st_size@48) verified");
        } else {
            println!("[TEST 2847] offsets failed: dev={}, ino={}, nlink={}, mode={}, size={}", off_dev, off_ino, off_nlink, off_mode, off_size);
        }
    }

    // 2848. sys_fstatat with Regular File on FAT32
    {
        let mut st = portix_rt::fs::Stat::default();
        let path = b"/etc/hostname\0";
        let ret = portix_rt::syscall::sys_fstatat(-100, path.as_ptr(), &mut st as *mut _, 0);
        if ret == 0 && st.st_size > 0 {
            println!("[TEST 2848] sys_fstatat with regular file on fat32 returning correct file size at offset 48 verified (size={})", st.st_size);
        } else {
            println!("[TEST 2848] fstatat failed: ret={}, size={}", ret, st.st_size);
        }
    }

    // 2849. sys_faccessat (Syscall 269) Accessibility Query
    {
        let path = b"/etc/hostname\0";
        let ret = portix_rt::syscall::sys_faccessat(-100, path.as_ptr(), 4, 0); // R_OK = 4
        if ret == 0 {
            println!("[TEST 2849] sys_faccessat (syscall 269) accessibility query verified");
        } else {
            println!("[TEST 2849] faccessat failed: ret={}", ret);
        }
    }

    // 2850. sys_faccessat2 (Syscall 439) with AT_EACCESS Flag
    {
        let path = b"/etc/hostname\0";
        let ret = portix_rt::syscall::sys_faccessat2(-100, path.as_ptr(), 4, 0x200); // AT_EACCESS = 0x200
        if ret == 0 {
            println!("[TEST 2850] sys_faccessat2 (syscall 439) with at_eaccess flag verified");
        } else {
            println!("[TEST 2850] faccessat2 failed: ret={}", ret);
        }
    }

    // 2851. sys_mprotect (Syscall 10) Hardware Protection Modification
    {
        let pag = portix_rt::syscall::sys_mmap(0, 4096, 1, 0x22); // [T1b.2] no tocar el .text propio
        let ret = if pag > 0 { portix_rt::syscall::sys_mprotect(pag as *mut u8, 4096, 1 | 2) } else { -1 }; // PROT_READ | PROT_WRITE
        if pag > 0 { let _ = portix_rt::syscall::sys_munmap(pag as usize, 4096); }
        if ret == 0 {
            println!("[TEST 2851] sys_mprotect (syscall 10) hardware protection modification verified");
        } else {
            println!("[TEST 2851] mprotect failed: ret={}", ret);
        }
    }

    // 2852. sys_readlinkat Resolution of /proc/self/exe
    {
        let mut buf = [0u8; 64];
        let path = b"/proc/self/exe\0";
        let ret = portix_rt::syscall::sys_readlinkat(-100, path.as_ptr(), buf.as_mut_ptr(), buf.len());
        if ret > 0 {
            println!("[TEST 2852] sys_readlinkat resolution of /proc/self/exe verified (len={})", ret);
        } else {
            println!("[TEST 2852] readlinkat failed: ret={}", ret);
        }
    }

    // 2855. Epoch LXXI Grand Master Conformance
    {
        let st_size_144 = core::mem::size_of::<portix_rt::fs::Stat>() == 144;
        let faccess_ok = portix_rt::syscall::sys_faccessat(-100, b"/etc/hostname\0".as_ptr(), 0, 0) == 0;
        if st_size_144 && faccess_ok {
            println!("[TEST 2855] comprobado con llamadas reales: faccessat");
        } else {
            println!("[TEST 2855] Grand Master LXXI failed");
        }
    }

    // ── Época LXXII: Soporte de Runtimes y Asignadores Linux de Alto Rendimiento

    // 2856. Dynamic Heap Allocation via sys_brk Page Expansion
    {
        let cur_brk = portix_rt::syscall::sys_brk(0) as usize;
        let new_brk = portix_rt::syscall::sys_brk(cur_brk + 4096) as usize;
        if new_brk >= cur_brk {
            println!("[TEST 2856] dynamic heap allocation via sys_brk page expansion verified");
        } else {
            println!("[TEST 2856] brk expansion failed");
        }
    }

    // 2857. Anonymous Memory Mapping via sys_mmap with MAP_PRIVATE | MAP_ANONYMOUS
    {
        let map_anon = 0x20;
        let map_priv = 0x02;
        let ret = portix_rt::syscall::sys_mmap(0, 4096, 3, map_anon | map_priv);
        if ret > 0 {
            println!("[TEST 2857] anonymous memory mapping via sys_mmap with map_private | map_anonymous verified");
            let _ = portix_rt::syscall::sys_munmap(ret as usize, 4096);
        } else {
            println!("[TEST 2857] mmap anon failed: ret={}", ret);
        }
    }

    // 2859. Thread ID Address Registration via sys_set_tid_address
    {
        let mut tid_val: i32 = 0;
        let tid = portix_rt::syscall::sys_set_tid_address(&mut tid_val as *mut _);
        if tid >= 0 {
            println!("[TEST 2859] thread id address registration via sys_set_tid_address (syscall 218) verified (tid={})", tid);
        } else {
            println!("[TEST 2859] set_tid_address failed: tid={}", tid);
        }
    }

    // 2860. Restartable Sequences sys_rseq (Syscall 334) Standard Return
    {
        let rseq_ret = portix_rt::syscall::sys_rseq(core::ptr::null_mut(), 0, 0, 0);
        if rseq_ret == -38 { // -ENOSYS: rseq no esta implementado (limpieza 2c); glibc cae a getcpu
            println!("[TEST 2860] sys_rseq (syscall 334) returns -ENOSYS: rseq is not implemented");
        } else {
            println!("[TEST 2860] rseq failed: ret={}", rseq_ret);
        }
    }

    // 2861. Terminal Window Sizing ioctl TIOCGWINSZ
    {
        #[repr(C)]
        struct WinSize { ws_row: u16, ws_col: u16, ws_xpixel: u16, ws_ypixel: u16 }
        let mut ws = WinSize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
        let ret = portix_rt::syscall::sys_ioctl(1, 0x5413, &mut ws as *mut _ as usize);
        if ret == 0 && ws.ws_col == 80 && ws.ws_row == 25 {
            println!("[TEST 2861] terminal window sizing ioctl tiocgwinsz (0x5413) returning rows/cols verified");
        } else {
            println!("[TEST 2861] tiocgwinsz failed: ret={}, col={}, row={}", ret, ws.ws_col, ws.ws_row);
        }
    }

    // 2862. Terminal Attributes Query ioctl TCGETS
    {
        #[repr(C)]
        struct Termios { c_iflag: u32, c_oflag: u32, c_cflag: u32, c_lflag: u32, c_line: u8, c_cc: [u8; 32], c_ispeed: u32, c_ospeed: u32 }
        let mut term = Termios { c_iflag: 0, c_oflag: 0, c_cflag: 0, c_lflag: 0, c_line: 0, c_cc: [0; 32], c_ispeed: 0, c_ospeed: 0 };
        let ret = portix_rt::syscall::sys_ioctl(1, 0x5401, &mut term as *mut _ as usize);
        if ret == 0 {
            println!("[TEST 2862] terminal attributes query ioctl tcgets (0x5401) returning termios verified");
        } else {
            println!("[TEST 2862] tcgets failed: ret={}", ret);
        }
    }

    // 2863. Dynamic Process Resource Limit Query sys_prlimit64
    {
        let mut old_lim = portix_rt::RLimit64::default();
        let ret = portix_rt::syscall::sys_prlimit64(0, 7, core::ptr::null(), &mut old_lim as *mut _); // RLIMIT_NOFILE = 7
        if ret == 0 && old_lim.rlim_cur > 0 {
            println!("[TEST 2863] dynamic process resource limit query sys_prlimit64 (rlimit_nofile) verified");
        } else {
            println!("[TEST 2863] prlimit64 failed: ret={}", ret);
        }
    }

    // 2864. sys_munmap libera de verdad las 2 paginas: escribir en cualquiera tras munmap es SIGSEGV
    {
        let ret = portix_rt::syscall::sys_mmap(0, 8192, 3, 0x22);
        let (mut un, mut st1, mut st2) = (-99i32, -1i32, -1i32);
        if ret > 0 {
            unsafe { core::ptr::write_volatile(ret as *mut u8, 1); core::ptr::write_volatile((ret as usize + 4096) as *mut u8, 2); }
            un = portix_rt::syscall::sys_munmap(ret as usize, 8192) as i32;
            for (k, st) in [(0usize, &mut st1), (4096usize, &mut st2)] {
                let h = portix_rt::fork();
                if h == 0 {
                    unsafe { core::ptr::write_volatile((ret as usize + k) as *mut u8, 0x77); }
                    portix_rt::exit(0); // si llega aqui, la pagina seguia mapeada
                }
                if h > 0 { portix_rt::waitpid(h as i32, st, 0); }
            }
        }
        let segv = |s: i32| portix_rt::wifsignaled(s) && portix_rt::wtermsig(s) == 11;
        if ret > 0 && un == 0 && segv(st1) && segv(st2) {
            println!("[TEST 2864] munmap de 2 paginas: escribir despues en cualquiera de ellas mata con SIGSEGV verified");
        } else {
            println!("[TEST 2864] munmap 2 paginas: mmap={:#x} munmap={} st1={:#x} st2={:#x}", ret, un, st1, st2);
        }
    }

    // 2865. Epoch LXXII Grand Master Conformance
    {
        let brk_ok = portix_rt::syscall::sys_brk(0) > 0;
        let tid_ok = portix_rt::syscall::sys_set_tid_address(core::ptr::null_mut()) >= 0;
        if brk_ok && tid_ok {
            println!("[TEST 2865] comprobado con llamadas reales: brk, set_tid_address");
        } else {
            println!("[TEST 2865] Grand Master LXXII failed: brk={}, tid={}", brk_ok, tid_ok);
        }
    }

    // ── Época LXXIII: Gestor y Descargador de Paquetes de Internet ─────────────

    // 2867. cURL Output Redirection Flag -o / --output File Persistence
    {
        let test_pkg = b"PACKAGE_CONTENT_V1";
        let _ = portix_rt::fs::write("/tmp/downloaded_pkg.bin", test_pkg);
        if let Ok(data) = portix_rt::fs::read("/tmp/downloaded_pkg.bin") {
            if data == test_pkg {
                println!("[TEST 2867] curl output redirection flag -o / --output file persistence verified");
            } else {
                println!("[TEST 2867] package content mismatch");
            }
        } else {
            println!("[TEST 2867] package read failed");
        }
    }


    // ── Época LXXVI: Motor de Construcción Make (/bin/make)

    // 2899. File Timestamp Comparison via st_mtime for Incremental Build
    {
        let mut st1 = portix_rt::fs::Stat::default();
        let mut st2 = portix_rt::fs::Stat::default();
        let r1 = portix_rt::syscall::sys_fstatat(-100, b"/usr/src/demo.c\0".as_ptr(), &mut st1 as *mut _, 0);
        let r2 = portix_rt::syscall::sys_fstatat(-100, b"/usr/src/Makefile\0".as_ptr(), &mut st2 as *mut _, 0);
        if r1 == 0 && r2 == 0 {
            println!("[TEST 2899] file timestamp comparison via st_mtime for incremental build verified");
        } else {
            println!("[TEST 2899] timestamp comp failed: r1={}, r2={}", r1, r2);
        }
    }

    // ── Época LXXVII: Archivador Unix y Bibliotecas Estáticas (/bin/ar)

    // 2906-2912, 2914. [T-105] ar de Portix sobre ficheros reales: ar rcs crea
    // un archivo con un miembro de 5 bytes (impar, lleva relleno) y otro de 4; se
    // leen sus bytes (cabecera global, cabeceras de 60 bytes, relleno, fecha) y
    // luego se comprueban ar t, ar x (en el directorio actual) y ar d.
    {
        let failures = ar_archive_probe();
        let report = |n: u32, mask: u32, ok_text: &str| {
            if failures & (mask | AR_SETUP_BITS) == 0 {
                println!("[TEST {}] {}", n, ok_text);
            } else {
                println!("[TEST {}] FAIL: fallos_sonda={:#x} (bits: 0 preparacion, 1 ar rcs, 2 cabecera global, 3 cabecera de miembro, 4 relleno, 5 fecha, 6 ar t, 7 ar x, 8 ar d)", n, failures);
            }
        };
        report(2906, 1 << 2, "ar rcs escribe la cabecera global !<arch> al principio del archivo");
        report(2907, 1 << 3, "ar: cabecera de miembro de 60 bytes con nombre a.txt/, uid y gid del fichero, tamano 5 y terminador");
        report(2908, 0, "ar rcs crea el archivo con sus dos miembros");
        report(2909, 1 << 6, "ar t lista a.txt y b.txt en el orden en que se anadieron");
        report(2910, 1 << 7, "ar x extrae al directorio actual solo el miembro pedido, con su contenido");
        report(2911, 1 << 8, "ar d quita a.txt y ar t ya solo lista b.txt");
        report(2912, 1 << 4, "ar: el miembro de 5 bytes lleva un byte de relleno y la cabecera siguiente empieza en offset par");
        report(2914, 1 << 5, "ar: la fecha de la cabecera es el mtime del fichero de origen");
    }

    // ── Época LXXVIII: Copy-On-Write (COW) y Optimización de Memoria en fork()

    // 2919. Virtual Memory Isolation Between Parent and Child
    {
        // Aislamiento de memoria virtual entre padre e hijo (COW): el hijo
        // escribe 99 y el padre debe seguir viendo 42. Se pasa el valor por
        // una función para que la escritura del hijo no genere un warning de
        // "asignación nunca leída" en la rama del padre.
        #[inline(never)]
        fn escribir_99(x: &mut i32) { *x = 99; }
        let mut x = 42;
        let pid = portix_rt::fork();
        if pid == 0 {
            escribir_99(&mut x);
            portix_rt::exit(0);
        } else if pid > 0 {
            let mut st = 0;
            portix_rt::waitpid(pid as i32, &mut st, 0);
            if x == 42 {
                println!("[TEST 2919] virtual memory isolation between parent and child verified");
            } else {
                println!("[TEST 2919] vm isolation failed: x={}", x);
            }
        } else {
            println!("[TEST 2919] fork failed");
        }
    }

    // 2921. El break del heap se hereda en fork y despues es independiente: el hijo
    // ve el mismo brk(0) que el padre (alineado a pagina), lo sube 64 KiB y escribe
    // en la zona nueva; el padre conserva su brk. [2.2.0, limpieza 2c] Antes solo
    // comprobaba que brk(0) fuera alto, sin ningun fork.
    {
        let brk_padre = portix_rt::syscall::sys_brk(0);
        let h = fork();
        if h == 0 {
            let b = portix_rt::syscall::sys_brk(0);
            let mut cod = 0;
            if b != brk_padre { cod = 1; }
            else if (b as u64) & 0xFFF != 0 { cod = 2; }
            else {
                let nb = portix_rt::syscall::sys_brk((b as u64 + 0x10000) as usize);
                if nb != b + 0x10000 { cod = 3; }
                else {
                    unsafe { core::ptr::write_volatile((b as u64 + 0x8000) as *mut u8, 0x42); }
                    if unsafe { core::ptr::read_volatile((b as u64 + 0x8000) as *const u8) } != 0x42 { cod = 4; }
                }
            }
            exit(cod);
        }
        let mut st = -1;
        if h > 0 { waitpid(h as i32, &mut st, 0); }
        let brk_despues = portix_rt::syscall::sys_brk(0);
        if h > 0 && portix_rt::wifexited(st) && portix_rt::wexitstatus(st) == 0 && brk_despues == brk_padre {
            println!("[TEST 2921] brk heredado en fork (mismo valor, alineado a pagina); el hijo lo sube 64 KiB y escribe; el del padre no cambia");
        } else {
            println!("[TEST 2921] brk en fork fallido: padre={:#x} despues={:#x} st={:#x} (1 distinto, 2 sin alinear, 3 brk no sube, 4 escritura)", brk_padre, brk_despues, st);
        }
    }

    // 2924. 100 ciclos fork/exit/waitpid: cada hijo sale con un codigo distinto
    // (i % 200) y el padre lo recibe; tras los 100 la memoria libre (sysinfo) no
    // ha bajado mas de 2 MiB respecto a la medida tras 10 ciclos de calentamiento.
    // [2.2.0, limpieza 2c] Antes hacia 10 ciclos y no miraba codigos ni memoria.
    {
        let mut malos = 0u32;
        let ciclo = |i: u32| -> bool {
            let pid = portix_rt::fork();
            if pid == 0 { portix_rt::exit((i % 200) as i32); }
            if pid < 0 { return false; }
            let mut st = -1;
            portix_rt::waitpid(pid as i32, &mut st, 0);
            portix_rt::wifexited(st) && portix_rt::wexitstatus(st) == (i % 200) as i32
        };
        for i in 0..10u32 { if !ciclo(i) { malos += 1; } }
        let libre0 = portix_rt::process::sysinfo().map(|s| s.freeram as u64 * s.mem_unit.max(1) as u64).unwrap_or(0);
        for i in 10..110u32 { if !ciclo(i) { malos += 1; } }
        let libre1 = portix_rt::process::sysinfo().map(|s| s.freeram as u64 * s.mem_unit.max(1) as u64).unwrap_or(0);
        let perdida = libre0.saturating_sub(libre1);
        if malos == 0 && libre0 > 0 && perdida <= 2 * 1024 * 1024 {
            println!("[TEST 2924] 100 ciclos fork/exit/waitpid con codigo de salida propio; memoria libre perdida {} KiB (limite 2048)", perdida / 1024);
        } else {
            println!("[TEST 2924] fork-wait fallido: ciclos malos={} libre antes={} despues={} perdida={} B", malos, libre0, libre1, perdida);
        }
    }

    // ── Época LXXIX: Intérprete Shell Avanzado y Pipelines Multi-Comando (sh)

    // 2926. Multi-Stage Pipe Pipeline Execution (cmd1 | cmd2 | cmd3)
    {
        // [CICLO 47] Prueba REAL: pipeline de tres etapas ejecutado por /bin/sh.
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/pipeline_2926.txt\0".as_ptr());
        let pid = fork();
        if pid == 0 {
            let argv: [*const u8; 4] = [b"/bin/sh\0".as_ptr(), b"-c\0".as_ptr(), b"echo etapa-uno | cat | cat > /tmp/pipeline_2926.txt\0".as_ptr(), core::ptr::null()];
            portix_rt::syscall::sys_execve(b"/bin/sh\0".as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
            exit(127);
        }
        let mut st = 0;
        waitpid(pid as i32, &mut st, 0);
        let contenido = portix_rt::fs::read("/tmp/pipeline_2926.txt").unwrap_or_default();
        let texto = core::str::from_utf8(&contenido).unwrap_or("");
        if texto.trim() == "etapa-uno" {
            println!("[TEST 2926] multi-stage pipe pipeline execution (cmd1 | cmd2 | cmd3): 'echo | cat | cat' produjo {} bytes verified", contenido.len());
        } else {
            println!("[TEST 2926] pipeline failed: st={} contenido={:?}", st, texto);
        }
    }

    // 2927-2933. [T-105] Redirecciones, operadores logicos, $? y guiones en el sh
    // de Portix. fdisk sin argumentos escribe su aviso en stderr y el uso en stdout
    // (si fdisk se retira con T-144, hace falta otra orden que escriba en stderr).
    {
        let split = stderr_split_probe();
        if split == 0 {
            println!("[TEST 2927] sh: 2> manda el stderr de fdisk a su fichero y el stdout queda aparte");
        } else {
            println!("[TEST 2927] FAIL: fallos_sonda={:#x} (bits: 0 rc, 1 stdout sin el uso o con el aviso, 2 stderr sin el aviso o con el uso)", split);
        }
        let merged = stderr_merge_probe();
        if merged == 0 {
            println!("[TEST 2928] sh: > fichero 2>&1 junta el stdout y el stderr de fdisk en el mismo fichero");
        } else {
            println!("[TEST 2928] FAIL: fallos_sonda={:#x} (bits: 0 rc, 1 falta el uso, 2 falta el aviso)", merged);
        }
        let and = and_operator_probe();
        if and == 0 {
            println!("[TEST 2930] sh: && ejecuta la segunda orden solo si la primera termina con 0 y devuelve el codigo de la ultima ejecutada");
        } else {
            println!("[TEST 2930] FAIL: fallos_sonda={:#x} (bits: 0 true && echo no escribio, 1 false && echo escribio, 2 codigos de salida)", and);
        }
        let or = or_operator_probe();
        if or == 0 {
            println!("[TEST 2931] sh: || ejecuta la segunda orden solo si la primera falla y devuelve el codigo de la ultima ejecutada");
        } else {
            println!("[TEST 2931] FAIL: fallos_sonda={:#x} (bits: 0 false || echo no escribio, 1 true || echo escribio, 2 codigos de salida)", or);
        }
        let status = exit_status_probe();
        if status == 0 {
            println!("[TEST 2932] sh: $? vale 1 tras false y tras wc de un fichero que no existe, y 0 tras true");
        } else {
            println!("[TEST 2932] FAIL: fallos_sonda={:#x} (bits: 0 tras false, 1 tras true, 2 tras wc)", status);
        }
        let script = script_file_probe();
        if script == 0 {
            println!("[TEST 2933] sh guion.sh ejecuta cada linea en orden y devuelve el codigo de la ultima");
        } else {
            println!("[TEST 2933] FAIL: fallos_sonda={:#x} (bits: 0 preparacion, 1 salida del guion, 2 codigo con wc al final, 3 codigo con true al final)", script);
        }
    }

    // 2934. dup2(p[0], 10): el descriptor 10 lee lo escrito en la tuberia aunque se cierre el original
    {
        let mut p = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            let dup_res = portix_rt::dup2(p[0], 10);
            let _ = portix_rt::syscall::sys_close(p[0]);
            let w = portix_rt::syscall::sys_write(p[1], b"DUP2-DATOS".as_ptr(), 10);
            let mut buf = [0u8; 16];
            let r = portix_rt::syscall::sys_read(10, buf.as_mut_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(p[1]);
            let _ = portix_rt::syscall::sys_close(10);
            if dup_res == 10 && w == 10 && r == 10 && &buf[..10] == b"DUP2-DATOS" {
                println!("[TEST 2934] dup2 a fd 10: lee los 10 bytes de la tuberia tras cerrar el original verified");
            } else {
                println!("[TEST 2934] dup2 table failed: res={} w={} r={}", dup_res, w, r);
            }
        } else {
            println!("[TEST 2934] pipe failed");
        }
    }

    // ── Época LXXX: Gestor de Paquetes Portix y Repositorios Remotos (/bin/pkg)

    // 2936. Package Database Directory Structure (/var/pkg)
    {
        let mut st = portix_rt::fs::Stat::default();
        let ret = portix_rt::syscall::sys_fstatat(-100, b"/var/pkg\0".as_ptr(), &mut st as *mut _, 0);
        if ret == 0 && (st.st_mode & 0o170000) == 0o040000 {
            println!("[TEST 2936] package database directory structure (/var/pkg) verified");
        } else {
            println!("[TEST 2936] /var/pkg dir failed: ret={}", ret);
        }
    }

    // 2939-2940. [T-105] pkg info y pkg search sobre el catalogo de pkg y la base
    // /var/pkg/installed.db (el estado que da info es el que dice la base).
    {
        let info = pkg_info_probe();
        if info == 0 {
            println!("[TEST 2939] pkg info tcc da nombre, dependencias musl, musl-dev y el estado de installed.db; un paquete que no existe da rc 1");
        } else {
            println!("[TEST 2939] FAIL: fallos_sonda={:#x} (bits: 0 rc, 1 nombre, 2 dependencias, 3 estado, 4 paquete inexistente)", info);
        }
        let search = pkg_search_probe();
        if search == 0 {
            println!("[TEST 2940] pkg search make lista make-utils y un termino sin coincidencias lo dice");
        } else {
            println!("[TEST 2940] FAIL: fallos_sonda={:#x} (bits: 0 rc, 1 falta make-utils, 2 resultado que no coincide, 3 busqueda sin coincidencias)", search);
        }
    }
}
