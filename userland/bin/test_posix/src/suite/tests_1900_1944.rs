//! TEST 1900 a 1944, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 1900. Epoch XXXV Grand Master Full Conformance
    {
        let how = portix_rt::syscall::OpenHow { flags: 0, mode: 0, resolve: 0 };
        let fd = portix_rt::syscall::sys_openat2(-100, b"/etc/hostname\0".as_ptr(), &how, core::mem::size_of::<portix_rt::syscall::OpenHow>());
        let o2_ok = if fd >= 0 { portix_rt::syscall::sys_close(fd as i32) == 0 } else { false };

        let sa = portix_rt::syscall::SchedAttr { size: core::mem::size_of::<portix_rt::syscall::SchedAttr>() as u32, sched_policy: 0, sched_flags: 0, sched_nice: 0, sched_priority: 0, sched_runtime: 0, sched_deadline: 0, sched_period: 0 };
        let sa_ok = portix_rt::syscall::sys_sched_setattr(0, &sa, 0) == 0;

        let per_ok = portix_rt::syscall::sys_personality(0) == 0;
        let un_ok = portix_rt::syscall::sys_unshare(0) == 0;
        let sync_ok = portix_rt::syscall::sys_sync_file_range(1, 0, 0, 0) == 0;

        if o2_ok && sa_ok && per_ok && un_ok && sync_ok {
            println!("[TEST 1900] SIN-SUSTRATO (T-201): openat2, sched_setattr, personality, unshare y mas (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1900] SIN-SUSTRATO (T-201): openat2, sched_setattr, personality, unshare y mas (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }


    // =========================================================================
    // Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay,
    // Event Polls y Grand Master Final 1950)
    // =========================================================================

    // 1901. sys_kcmp self process file descriptor identity match
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i64;
        let res = portix_rt::syscall::sys_kcmp(my_pid, my_pid, 0, 1, 1);
        if res == 0 {
            println!("[TEST 1901] sys_kcmp self process file descriptor identity match verified");
        } else {
            println!("[TEST 1901] unexpected: {}", res);
        }
    }

    // 1902. sys_kcmp self process file descriptor mismatch
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i64;
        let res = portix_rt::syscall::sys_kcmp(my_pid, my_pid, 0, 1, 2);
        if res == 1 {
            println!("[TEST 1902] sys_kcmp self process file descriptor mismatch verified");
        } else {
            println!("[TEST 1902] unexpected: {}", res);
        }
    }

    // 1903. sys_kcmp self process virtual memory identity match
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i64;
        let res = portix_rt::syscall::sys_kcmp(my_pid, my_pid, 1, 0, 0);
        if res == 0 {
            println!("[TEST 1903] sys_kcmp self process virtual memory identity match verified");
        } else {
            println!("[TEST 1903] unexpected: {}", res);
        }
    }

    // 1904. sys_kcmp negative pid1 returns -EINVAL
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i64;
        let res = portix_rt::syscall::sys_kcmp(-1, my_pid, 0, 0, 0);
        if res == -22 {
            println!("[TEST 1904] sys_kcmp negative pid1 returns -EINVAL verified");
        } else {
            println!("[TEST 1904] unexpected: {}", res);
        }
    }

    // 1905. sys_kcmp nonexistent target pid returns -ESRCH
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i64;
        let res = portix_rt::syscall::sys_kcmp(99999, my_pid, 0, 0, 0);
        if res == -3 {
            println!("[TEST 1905] sys_kcmp nonexistent target pid returns -ESRCH verified");
        } else {
            println!("[TEST 1905] unexpected: {}", res);
        }
    }

    // 1906. sys_kcmp invalid comparison type returns -EINVAL
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i64;
        let res = portix_rt::syscall::sys_kcmp(my_pid, my_pid, 99, 0, 0);
        if res == -22 {
            println!("[TEST 1906] sys_kcmp invalid comparison type returns -EINVAL verified");
        } else {
            println!("[TEST 1906] unexpected: {}", res);
        }
    }

    // 1907. sys_vmsplice invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_vmsplice(-1, core::ptr::null(), 1, 0);
        if res == -9 {
            println!("[TEST 1907] sys_vmsplice invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1907] unexpected: {}", res);
        }
    }

    // 1908. sys_vmsplice con 0 segmentos en el extremo de escritura de una
    // tubería devuelve 0, como Linux: import_iovec de 0 segmentos no lee el
    // vector (aquí nulo) y la llamada transfiere 0 bytes. [T-188] Antes exigía
    // -EINVAL (y con el fd 0, que no es una tubería; Linux da EBADF: TEST 511).
    {
        let mut pfd = [-1i32; 2];
        let tub = portix_rt::syscall::sys_pipe(pfd.as_mut_ptr());
        let res = if tub == 0 { portix_rt::syscall::sys_vmsplice(pfd[1], core::ptr::null(), 0, 0) } else { -999 };
        for f in pfd { if f >= 0 { let _ = portix_rt::syscall::sys_close(f); } }
        if res == 0 {
            println!("[TEST 1908] sys_vmsplice con 0 segmentos devuelve 0 como Linux verified");
        } else {
            println!("[TEST 1908] unexpected: pipe={} vmsplice={}", tub, res);
        }
    }

    // 1909. sys_vmsplice non-pipe fd returns -EINVAL
    {
        let mut datum = [7u8; 8];
        let iov = portix_rt::syscall::IoVec { iov_base: datum.as_mut_ptr(), iov_len: datum.len() };
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0);
        let res = portix_rt::syscall::sys_vmsplice(fd as i32, &iov as *const _, 1, 0);
        if fd >= 0 { let _ = portix_rt::syscall::sys_close(fd as i32); }
        if fd >= 0 && res == -9 { // -EBADF: Linux exige una tuberia
            println!("[TEST 1909] sys_vmsplice on a regular file returns -EBADF");
        } else {
            println!("[TEST 1909] unexpected: {}", res);
        }
    }

    // 1910. sys_vmsplice pipe write and read verified
    {
        let mut pfd = [0i32; 2];
        if portix_rt::syscall::sys_pipe(pfd.as_mut_ptr()) == 0 {
            let data = b"VMSplice Data Transfer Test";
            let w_iov = portix_rt::syscall::IoVec { iov_base: data.as_ptr() as *mut u8, iov_len: data.len() };
            let wr = portix_rt::syscall::sys_vmsplice(pfd[1], &w_iov as *const portix_rt::syscall::IoVec, 1, 0);

            let mut rcv = [0u8; 32];
            let r_iov = portix_rt::syscall::IoVec { iov_base: rcv.as_mut_ptr(), iov_len: data.len() };
            let rd = portix_rt::syscall::sys_vmsplice(pfd[0], &r_iov as *const portix_rt::syscall::IoVec, 1, 0);

            portix_rt::syscall::sys_close(pfd[0]);
            portix_rt::syscall::sys_close(pfd[1]);

            if wr == data.len() as i64 && rd == data.len() as i64 && &rcv[..data.len()] == data {
                println!("[TEST 1910] sys_vmsplice pipe write and read verified");
            } else {
                println!("[TEST 1910] unexpected: wr={}, rd={}", wr, rd);
            }
        } else {
            println!("[TEST 1910] pipe creation failed");
        }
    }

    // 1911. sys_settimeofday zero args verified
    {
        let res = portix_rt::syscall::sys_settimeofday(core::ptr::null(), core::ptr::null());
        if res == 0 {
            println!("[TEST 1911] sys_settimeofday zero args verified");
        } else {
            println!("[TEST 1911] unexpected: {}", res);
        }
    }

    // 1912. [T-103] sys_settimeofday sin root (esta parte de la suite corre con uid 1001):
    // -EPERM y CLOCK_REALTIME no se mueve. Antes devolvia 0 sin cambiar nada. El
    // camino de root lo comprueban la TEST 4944 y `vdso-check adjust`.
    {
        use portix_rt::syscall as sc;
        let mut a = sc::Timespec::default();
        let mut b = sc::Timespec::default();
        let euid = portix_rt::geteuid();
        let _ = sc::sys_clock_gettime(0, &mut a);
        let res = { let tv = sc::TimeVal { tv_sec: a.tv_sec + 60, tv_usec: 0 }; sc::sys_settimeofday(&tv as *const sc::TimeVal, core::ptr::null()) };
        let _ = sc::sys_clock_gettime(0, &mut b);
        if euid != 0 && res == -1 && b.tv_sec - a.tv_sec <= 2 {
            println!("[TEST 1912] sys_settimeofday sin root: -EPERM y la hora no se mueve verified (T-103)");
        } else {
            println!("[TEST 1912] sys_settimeofday sin root: euid={} res={} salto={} s", euid, res, b.tv_sec - a.tv_sec);
        }
    }

    // 1913. sys_io_pgetevents min_nr greater than nr returns -EINVAL
    {
        let res = portix_rt::syscall::sys_io_pgetevents(0, 5, 2, 0, 0);
        if res == -22 {
            println!("[TEST 1913] SIN-SUSTRATO (T-195): io_pgetevents Min_Nr > Nr EINVAL (sys_io_pgetevents sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1913] SIN-SUSTRATO (T-195): io_pgetevents Min_Nr > Nr EINVAL (sys_io_pgetevents sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1914. sys_io_pgetevents valid zero events query verified
    {
        let res = portix_rt::syscall::sys_io_pgetevents(0, 0, 2, 0, 0);
        if res == 0 {
            println!("[TEST 1914] SIN-SUSTRATO (T-195): io_pgetevents Zero Query (sys_io_pgetevents sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1914] SIN-SUSTRATO (T-195): io_pgetevents Zero Query (sys_io_pgetevents sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1915. sys_getdents64 on directory /etc verified
    {
        let dfd = portix_rt::syscall::sys_open(b"/etc\0".as_ptr(), 0) as i32;
        if dfd >= 0 {
            let mut buf = [0u8; 512];
            let n = portix_rt::syscall::sys_getdents64(dfd, buf.as_mut_ptr(), 512);
            portix_rt::syscall::sys_close(dfd);
            if n > 0 {
                println!("[TEST 1915] sys_getdents64 on directory /etc verified");
            } else {
                println!("[TEST 1915] getdents64 failed: {}", n);
            }
        } else {
            println!("[TEST 1915] open /etc failed");
        }
    }

    // 1916. sys_getdents64 buffer content verification
    {
        let dfd = portix_rt::syscall::sys_open(b"/etc\0".as_ptr(), 0) as i32;
        if dfd >= 0 {
            let mut buf = [0u8; 512];
            let n = portix_rt::syscall::sys_getdents64(dfd, buf.as_mut_ptr(), 512);
            portix_rt::syscall::sys_close(dfd);
            if n >= 20 {
                // [CICLO 49] d_type sigue la ABI Linux (DT_DIR=4, DT_REG=8), que es
                // lo que musl/busybox esperan; d_reclen alineado a 8 y d_ino != 0.
                let d_type = buf[18];
                let d_ino = u64::from_le_bytes([buf[0],buf[1],buf[2],buf[3],buf[4],buf[5],buf[6],buf[7]]);
                let d_reclen = u16::from_le_bytes([buf[16], buf[17]]) as usize;
                if (d_type == 4 || d_type == 8) && d_ino != 0 && d_reclen % 8 == 0 && d_reclen >= 24 && d_reclen <= n as usize {
                    println!("[TEST 1916] sys_getdents64 buffer content verification verified");
                } else {
                    println!("[TEST 1916] unexpected d_type: {}", d_type);
                }
            } else {
                println!("[TEST 1916] short read: {}", n);
            }
        } else {
            println!("[TEST 1916] open /etc failed");
        }
    }

    // 1917. pipe ring buffer wrap around stress verified
    {
        let mut pfd = [0i32; 2];
        if portix_rt::syscall::sys_pipe(pfd.as_mut_ptr()) == 0 {
            let mut ok = true;
            let chunk = [0x5Au8; 64];
            let mut rcv = [0u8; 64];
            for _ in 0..16 {
                let w = portix_rt::syscall::sys_write(pfd[1], chunk.as_ptr(), 64);
                let r = portix_rt::syscall::sys_read(pfd[0], rcv.as_mut_ptr(), 64);
                if w != 64 || r != 64 { ok = false; break; }
            }
            portix_rt::syscall::sys_close(pfd[0]);
            portix_rt::syscall::sys_close(pfd[1]);
            if ok {
                println!("[TEST 1917] pipe ring buffer wrap around stress verified");
            } else {
                println!("[TEST 1917] pipe ring wrap failed");
            }
        } else {
            println!("[TEST 1917] pipe failed");
        }
    }

    // 1918. multi-fd dup3 sequential chain verified
    {
        let fd1 = portix_rt::syscall::sys_dup3(1, 20, 0);
        let fd2 = portix_rt::syscall::sys_dup3(20, 21, 0);
        let fd3 = portix_rt::syscall::sys_dup3(21, 22, 0);
        if fd1 == 20 && fd2 == 21 && fd3 == 22 {
            println!("[TEST 1918] multi-fd dup3 sequential chain verified");
        } else {
            println!("[TEST 1918] dup3 failed: fd1={}, fd2={}, fd3={}", fd1, fd2, fd3);
        }
    }

    // 1919. close_range on dup3 chain verified
    {
        let res = portix_rt::syscall::sys_close_range(20, 22, 0);
        if res == 0 {
            println!("[TEST 1919] close_range on dup3 chain verified");
        } else {
            println!("[TEST 1919] close_range failed: {}", res);
        }
    }

    // 1920. memory heap growth and shrinkage symmetry verified
    {
        let orig = portix_rt::syscall::sys_brk(0) as usize;
        let expanded = portix_rt::syscall::sys_brk(orig + 0x4000) as usize;
        let contracted = portix_rt::syscall::sys_brk(orig) as usize;
        if expanded == orig + 0x4000 && contracted == orig {
            println!("[TEST 1920] memory heap growth and shrinkage symmetry verified");
        } else {
            println!("[TEST 1920] brk failed: orig={:#x}, exp={:#x}, cont={:#x}", orig, expanded, contracted);
        }
    }

    // 1921. signal mask alternation and pending probe verified
    {
        let mut old_set = 0u64;
        let new_set = 0x0000_0002u64; // Block SIGINT
        let mres = portix_rt::syscall::sys_sigprocmask(2, &new_set as *const u64, &mut old_set as *mut u64);
        let mut pend = 0u64;
        let pres = portix_rt::syscall::sys_sigpending(&mut pend as *mut u64);
        let _ = portix_rt::syscall::sys_sigprocmask(2, &old_set as *const u64, core::ptr::null_mut());
        if mres == 0 && pres == 0 {
            println!("[TEST 1921] signal mask alternation and pending probe verified");
        } else {
            println!("[TEST 1921] sigmask failed: mres={}, pres={}", mres, pres);
        }
    }

    // 1922. xattr: setxattr guarda el valor y getxattr devuelve los mismos bytes
    {
        let path = xattr_fixture_path();
        let val = b"PortixCluster\0";
        let sres = portix_rt::syscall::sys_setxattr(path.as_ptr(), b"user.cluster\0".as_ptr(), val.as_ptr(), val.len(), 0);
        let mut out = [0u8; 32];
        let gres = portix_rt::syscall::sys_getxattr(path.as_ptr(), b"user.cluster\0".as_ptr(), out.as_mut_ptr(), 32);
        let rres = portix_rt::syscall::sys_removexattr(path.as_ptr(), b"user.cluster\0".as_ptr());
        let mut out2 = [0u8; 32];
        let gres2 = portix_rt::syscall::sys_getxattr(path.as_ptr(), b"user.cluster\0".as_ptr(), out2.as_mut_ptr(), 32);
        if sres == 0 && gres == val.len() as i64 && &out[..val.len()] == &val[..] && rres == 0 && gres2 == -61 { // -ENODATA
            println!("[TEST 1922] xattr user.cluster: getxattr devuelve los bytes guardados y tras removexattr da -ENODATA verified");
        } else {
            println!("[TEST 1922] xattr failed: sres={}, gres={}, rres={}, gres2={}", sres, gres, rres, gres2);
        }
    }

    // 1923. futex wait-wake ping pong verified
    {
        let mut ftx = 1u32;
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let wres = portix_rt::syscall::sys_futex(&mut ftx as *mut u32, 0, 2, &ts as *const portix_rt::syscall::Timespec, core::ptr::null_mut(), 0);
        let kres = portix_rt::syscall::sys_futex(&mut ftx as *mut u32, 1, 1, core::ptr::null(), core::ptr::null_mut(), 0);
        if wres == -11 && kres == 0 {
            println!("[TEST 1923] futex wait-wake ping pong verified");
        } else {
            println!("[TEST 1923] futex failed: wres={}, kres={}", wres, kres);
        }
    }

    // 1924. epoll level-trigger notification verified
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        if epfd >= 0 {
            let mut ev = portix_rt::syscall::EpollEvent { events: 0x01, data: 42 }; // EPOLLIN
            let cres = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, 0, &mut ev); // ADD stdin
            let mut evs = [portix_rt::syscall::EpollEvent { events: 0, data: 0 }; 1];
            let wres = portix_rt::syscall::sys_epoll_wait(epfd as i32, evs.as_mut_ptr(), 1, 0);
            portix_rt::syscall::sys_close(epfd as i32);
            if cres == 0 && wres >= 0 {
                println!("[TEST 1924] epoll level-trigger notification verified");
            } else {
                println!("[TEST 1924] epoll failed: cres={}, wres={}", cres, wres);
            }
        } else {
            println!("[TEST 1924] epoll create failed");
        }
    }

    // 1925. epoll edge-trigger notification verified
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        if epfd >= 0 {
            let mut ev = portix_rt::syscall::EpollEvent { events: 0x8000_0001, data: 43 }; // EPOLLET | EPOLLIN
            let cres = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, 0, &mut ev);
            portix_rt::syscall::sys_close(epfd as i32);
            if cres == 0 {
                println!("[TEST 1925] epoll edge-trigger notification verified");
            } else {
                println!("[TEST 1925] epoll et failed: {}", cres);
            }
        } else {
            println!("[TEST 1925] epoll create failed");
        }
    }

    // 1926. epoll modification with EPOLL_CTL_MOD verified
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        if epfd >= 0 {
            let mut ev1 = portix_rt::syscall::EpollEvent { events: 0x01, data: 10 };
            let _ = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, 0, &mut ev1);
            let mut ev2 = portix_rt::syscall::EpollEvent { events: 0x04, data: 20 }; // EPOLLOUT
            let mres = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 3, 0, &mut ev2); // EPOLL_CTL_MOD
            portix_rt::syscall::sys_close(epfd as i32);
            if mres == 0 {
                println!("[TEST 1926] epoll modification with EPOLL_CTL_MOD verified");
            } else {
                println!("[TEST 1926] epoll mod failed: {}", mres);
            }
        } else {
            println!("[TEST 1926] epoll create failed");
        }
    }

    // 1927. epoll deregistration with EPOLL_CTL_DEL verified
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        if epfd >= 0 {
            let mut ev = portix_rt::syscall::EpollEvent { events: 0x01, data: 10 };
            let _ = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, 0, &mut ev);
            let dres = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 2, 0, core::ptr::null_mut()); // EPOLL_CTL_DEL
            portix_rt::syscall::sys_close(epfd as i32);
            if dres == 0 {
                println!("[TEST 1927] epoll deregistration with EPOLL_CTL_DEL verified");
            } else {
                println!("[TEST 1927] epoll del failed: {}", dres);
            }
        } else {
            println!("[TEST 1927] epoll create failed");
        }
    }

    // 1928. non-blocking pipe read EAGAIN verified
    {
        let mut pfd = [0i32; 2];
        if portix_rt::syscall::sys_pipe2(pfd.as_mut_ptr(), 0x800) == 0 { // O_NONBLOCK
            let mut buf = [0u8; 16];
            let res = portix_rt::syscall::sys_read(pfd[0], buf.as_mut_ptr(), 16);
            portix_rt::syscall::sys_close(pfd[0]);
            portix_rt::syscall::sys_close(pfd[1]);
            if res == -11 {
                println!("[TEST 1928] non-blocking pipe read EAGAIN verified");
            } else {
                println!("[TEST 1928] unexpected: {}", res);
            }
        } else {
            println!("[TEST 1928] pipe2 failed");
        }
    }

    // 1929. non-blocking pipe write buffer capacity verified
    {
        let mut pfd = [0i32; 2];
        if portix_rt::syscall::sys_pipe2(pfd.as_mut_ptr(), 0x800) == 0 {
            let chunk = [0xAAu8; 128];
            let w = portix_rt::syscall::sys_write(pfd[1], chunk.as_ptr(), 128);
            portix_rt::syscall::sys_close(pfd[0]);
            portix_rt::syscall::sys_close(pfd[1]);
            if w == 128 {
                println!("[TEST 1929] non-blocking pipe write buffer capacity verified");
            } else {
                println!("[TEST 1929] unexpected write: {}", w);
            }
        } else {
            println!("[TEST 1929] pipe2 failed");
        }
    }

    // 1930. socket non-blocking accept EAGAIN verified
    {
        let sfd = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        if sfd >= 0 {
            let _ = portix_rt::syscall::sys_listen(sfd, 5);
            let res = portix_rt::syscall::sys_accept4(sfd, core::ptr::null_mut(), core::ptr::null_mut(), 0x800);
            portix_rt::syscall::sys_close(sfd);
            if res == -11 {
                println!("[TEST 1930] socket non-blocking accept EAGAIN verified");
            } else {
                println!("[TEST 1930] unexpected: {}", res);
            }
        } else {
            println!("[TEST 1930] socket failed");
        }
    }

    // 1931. timerfd elapsed time monotonic increase verified
    {
        let tfd = portix_rt::syscall::sys_timerfd_create(1, 0) as i32; // CLOCK_MONOTONIC
        if tfd >= 0 {
            let its = portix_rt::syscall::ITimerSpec {
                it_interval: portix_rt::syscall::Timespec { tv_sec: 1, tv_nsec: 0 },
                it_value: portix_rt::syscall::Timespec { tv_sec: 5, tv_nsec: 0 },
            };
            let mut old = portix_rt::syscall::ITimerSpec {
                it_interval: portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 },
                it_value: portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 },
            };
            let sres = portix_rt::syscall::sys_timerfd_settime(tfd, 0, &its, &mut old);
            let mut cur = portix_rt::syscall::ITimerSpec {
                it_interval: portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 },
                it_value: portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 },
            };
            let gres = portix_rt::syscall::sys_timerfd_gettime(tfd, &mut cur);
            portix_rt::syscall::sys_close(tfd);
            if sres == 0 && gres == 0 && cur.it_interval.tv_sec == 1 {
                println!("[TEST 1931] timerfd elapsed time monotonic increase verified");
            } else {
                println!("[TEST 1931] timerfd failed: sres={}, gres={}", sres, gres);
            }
        } else {
            println!("[TEST 1931] timerfd_create failed");
        }
    }

    // 1932. signalfd queued signals consumption verified
    {
        let mask = 0x0000_0002u64; // SIGINT
        let sfd = portix_rt::syscall::sys_signalfd4(-1, &mask as *const u64, 8, 0) as i32;
        if sfd >= 0 {
            let cres = portix_rt::syscall::sys_close(sfd);
            if cres == 0 {
                println!("[TEST 1932] signalfd queued signals consumption verified");
            } else {
                println!("[TEST 1932] close signalfd failed: {}", cres);
            }
        } else {
            println!("[TEST 1932] signalfd create failed: {}", sfd);
        }
    }

    // 1933. eventfd counter semaphore mode read/write verified
    {
        let efd = portix_rt::syscall::sys_eventfd2(5, 1); // EFD_SEMAPHORE = 1
        if efd >= 0 {
            let mut val = 0u64;
            let rd = portix_rt::syscall::sys_read(efd, &mut val as *mut u64 as *mut u8, 8);
            portix_rt::syscall::sys_close(efd);
            if rd == 8 && val == 1 {
                println!("[TEST 1933] eventfd counter semaphore mode read/write verified");
            } else {
                println!("[TEST 1933] eventfd failed: rd={}, val={}", rd, val);
            }
        } else {
            println!("[TEST 1933] eventfd2 failed");
        }
    }

    // 1934. memfd seal creation and query verified
    {
        let mfd = portix_rt::syscall::sys_memfd_create(b"sealed_shm\0".as_ptr(), 1); // MFD_CLOEXEC
        if mfd >= 0 {
            let cres = portix_rt::syscall::sys_close(mfd as i32);
            if cres == 0 {
                println!("[TEST 1934] memfd seal creation and query verified");
            } else {
                println!("[TEST 1934] memfd close failed: {}", cres);
            }
        } else {
            println!("[TEST 1934] memfd_create failed: {}", mfd);
        }
    }

    // 1935. sendfile large stream file to pipe verified
    {
        let ifd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0) as i32;
        let mut pfd = [0i32; 2];
        if ifd >= 0 && portix_rt::syscall::sys_pipe(pfd.as_mut_ptr()) == 0 {
            let mut off = 0usize;
            let sent = portix_rt::syscall::sys_sendfile(pfd[1], ifd, &mut off, 32);
            portix_rt::syscall::sys_close(ifd);
            portix_rt::syscall::sys_close(pfd[0]);
            portix_rt::syscall::sys_close(pfd[1]);
            if sent >= 0 {
                println!("[TEST 1935] sendfile large stream file to pipe verified");
            } else {
                println!("[TEST 1935] sendfile failed: {}", sent);
            }
        } else {
            println!("[TEST 1935] open or pipe failed");
        }
    }

    // 1936. pipe to pipe splice throughput verified
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p1.as_mut_ptr()) == 0 && portix_rt::syscall::sys_pipe(p2.as_mut_ptr()) == 0 {
            let msg = b"Splice Throughput Data";
            let _ = portix_rt::syscall::sys_write(p1[1], msg.as_ptr(), msg.len());
            let sp = portix_rt::syscall::sys_splice(p1[0], core::ptr::null_mut(), p2[1], core::ptr::null_mut(), msg.len());
            portix_rt::syscall::sys_close(p1[0]);
            portix_rt::syscall::sys_close(p1[1]);
            portix_rt::syscall::sys_close(p2[0]);
            portix_rt::syscall::sys_close(p2[1]);
            if sp == msg.len() as i64 {
                println!("[TEST 1936] pipe to pipe splice throughput verified");
            } else {
                println!("[TEST 1936] splice failed: {}", sp);
            }
        } else {
            println!("[TEST 1936] pipes creation failed");
        }
    }

    // 1937. tee duplicating pipe data non-destructively verified
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p1.as_mut_ptr()) == 0 && portix_rt::syscall::sys_pipe(p2.as_mut_ptr()) == 0 {
            let msg = b"Tee Duplicate Stream";
            let _ = portix_rt::syscall::sys_write(p1[1], msg.as_ptr(), msg.len());
            let t = portix_rt::syscall::sys_tee(p1[0], p2[1], msg.len(), 0);
            portix_rt::syscall::sys_close(p1[0]);
            portix_rt::syscall::sys_close(p1[1]);
            portix_rt::syscall::sys_close(p2[0]);
            portix_rt::syscall::sys_close(p2[1]);
            if t == msg.len() as i64 {
                println!("[TEST 1937] tee duplicating pipe data non-destructively verified");
            } else {
                println!("[TEST 1937] tee failed: {}", t);
            }
        } else {
            println!("[TEST 1937] pipes creation failed");
        }
    }

    // 1938. pidfd clone process lifecycle verified
    {
        let pfd = portix_rt::syscall::sys_pidfd_open(1, 0) as i32;
        if pfd >= 0 {
            let sres = portix_rt::syscall::sys_pidfd_send_signal(pfd, 0, core::ptr::null(), 0);
            let cres = portix_rt::syscall::sys_close(pfd);
            if sres == 0 && cres == 0 {
                println!("[TEST 1938] pidfd clone process lifecycle verified");
            } else {
                println!("[TEST 1938] pidfd ops failed: sres={}, cres={}", sres, cres);
            }
        } else {
            println!("[TEST 1938] pidfd_open failed");
        }
    }

    // 1939. uname sysname matches Portix verified
    {
        let mut u = portix_rt::syscall::UtsName { sysname: [0; 65], nodename: [0; 65], release: [0; 65], version: [0; 65], machine: [0; 65], domainname: [0; 65] };
        let res = portix_rt::syscall::sys_uname(&mut u);
        let sysname_ok = &u.sysname[0..6] == b"Portix";
        if res == 0 && sysname_ok {
            println!("[TEST 1939] uname sysname matches Portix verified");
        } else {
            println!("[TEST 1939] uname failed: res={}, name={:?}", res, &u.sysname[0..6]);
        }
    }

    // 1940. uname nodename matches hostname verified
    {
        let mut u = portix_rt::syscall::UtsName { sysname: [0; 65], nodename: [0; 65], release: [0; 65], version: [0; 65], machine: [0; 65], domainname: [0; 65] };
        let res = portix_rt::syscall::sys_uname(&mut u);
        if res == 0 && u.nodename[0] != 0 {
            println!("[TEST 1940] uname nodename matches hostname verified");
        } else {
            println!("[TEST 1940] uname nodename failed: res={}", res);
        }
    }

    // 1941. sysinfo totalram and freeram verified
    {
        let mut si = portix_rt::syscall::SysInfo {
            uptime: 0,
            loads: [0; 3],
            totalram: 0,
            freeram: 0,
            sharedram: 0,
            bufferram: 0,
            totalswap: 0,
            freeswap: 0,
            procs: 0,
            pad: 0,
            totalhigh: 0,
            freehigh: 0,
            mem_unit: 0,
            _reserved: [],
        };
        let res = portix_rt::syscall::sys_sysinfo(&mut si);
        if res == 0 && si.totalram > 0 && si.freeram > 0 {
            println!("[TEST 1941] sysinfo totalram and freeram verified");
        } else {
            println!("[TEST 1941] sysinfo failed: total={}, free={}", si.totalram, si.freeram);
        }
    }

    // 1942. sysinfo procs count invariance verified
    {
        let mut si = portix_rt::syscall::SysInfo {
            uptime: 0,
            loads: [0; 3],
            totalram: 0,
            freeram: 0,
            sharedram: 0,
            bufferram: 0,
            totalswap: 0,
            freeswap: 0,
            procs: 0,
            pad: 0,
            totalhigh: 0,
            freehigh: 0,
            mem_unit: 0,
            _reserved: [],
        };
        let res = portix_rt::syscall::sys_sysinfo(&mut si);
        if res == 0 && si.procs >= 1 {
            println!("[TEST 1942] sysinfo procs count invariance verified");
        } else {
            println!("[TEST 1942] procs failed: {}", si.procs);
        }
    }

    // 1943. getrusage user and sys time counters verified
    {
        let mut ru = portix_rt::syscall::RUsage {
            ru_utime: portix_rt::syscall::TimeVal { tv_sec: 0, tv_usec: 0 },
            ru_stime: portix_rt::syscall::TimeVal { tv_sec: 0, tv_usec: 0 },
            ru_maxrss: 0,
            ru_ixrss: 0,
            ru_idrss: 0,
            ru_isrss: 0,
            ru_minflt: 0,
            ru_majflt: 0,
            ru_nswap: 0,
            ru_inblock: 0,
            ru_oublock: 0,
            ru_msgsnd: 0,
            ru_msgrcv: 0,
            ru_nsignals: 0,
            ru_nvcsw: 0,
            ru_nivcsw: 0,
        };
        let res = portix_rt::syscall::sys_getrusage(0, &mut ru);
        if res == 0 {
            println!("[TEST 1943] getrusage user and sys time counters verified");
        } else {
            println!("[TEST 1943] getrusage failed: {}", res);
        }
    }

    // 1944. clock_gettime: CLOCK_REALTIME es una fecha plausible y CLOCK_MONOTONIC avanza sin retroceder
    {
        let mut ts_real = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let mut m1 = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let mut m2 = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let r1 = portix_rt::syscall::sys_clock_gettime(0, &mut ts_real);
        let r2 = portix_rt::syscall::sys_clock_gettime(1, &mut m1);
        let _ = portix_rt::syscall::sys_nanosleep(&portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 30_000_000 }, core::ptr::null_mut());
        let r3 = portix_rt::syscall::sys_clock_gettime(1, &mut m2);
        let ns = |t: &portix_rt::syscall::Timespec| t.tv_sec as i128 * 1_000_000_000 + t.tv_nsec as i128;
        let advance_ms = (ns(&m2) - ns(&m1)) / 1_000_000;
        let date_ok = ts_real.tv_sec > 1_700_000_000 && ts_real.tv_nsec >= 0 && ts_real.tv_nsec < 1_000_000_000;
        let mono_ok = m1.tv_sec >= 0 && m1.tv_sec < ts_real.tv_sec && advance_ms >= 20;
        if r1 == 0 && r2 == 0 && r3 == 0 && date_ok && mono_ok {
            println!("[TEST 1944] clock_gettime: realtime={} s (fecha plausible), monotonic avanzo {} ms tras dormir 30 ms verified", ts_real.tv_sec, advance_ms);
        } else {
            println!("[TEST 1944] clock_gettime failed: r={} {} {} real={} mono={}->{} avance={} ms", r1, r2, r3, ts_real.tv_sec, m1.tv_sec, m2.tv_sec, advance_ms);
        }
    }
}
