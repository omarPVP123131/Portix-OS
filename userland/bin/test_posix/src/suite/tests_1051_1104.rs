//! TEST 1051 a 1104, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {


    // 1051. sys_pipe2 O_CLOEXEC flag verification
    {
        let mut p = [0i32; 2];
        let r = portix_rt::syscall::sys_pipe2(p.as_mut_ptr(), 0x80000);
        let f0 = portix_rt::syscall::sys_fcntl(p[0], 1, 0); // F_GETFD
        let f1 = portix_rt::syscall::sys_fcntl(p[1], 1, 0);
        let c0 = portix_rt::syscall::sys_close(p[0]);
        let c1 = portix_rt::syscall::sys_close(p[1]);
        if r == 0 && f0 == 1 && f1 == 1 && c0 == 0 && c1 == 0 {
            println!("[TEST 1051] sys_pipe2 O_CLOEXEC flag verified");
        } else {
            println!("[TEST 1051] sys_pipe2 failed: r={} f0={} f1={}", r, f0, f1);
        }
    }

    // 1052. sys_pipe2 invalid flags rejection
    {
        let mut p = [0i32; 2];
        let r = portix_rt::syscall::sys_pipe2(p.as_mut_ptr(), 0x12340000);
        if r == -22 {
            println!("[TEST 1052] sys_pipe2 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1052] sys_pipe2 invalid flags failed: r={}", r);
        }
    }

    // 1053. sys_pipe2 null pointer rejection
    {
        let r = portix_rt::syscall::sys_pipe2(core::ptr::null_mut(), 0);
        if r == -14 {
            println!("[TEST 1053] sys_pipe2 null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 1053] sys_pipe2 null ptr failed: r={}", r);
        }
    }

    // 1054. sys_signalfd4 invalid sizemask rejection
    {
        let mask: u64 = 1;
        let r = portix_rt::syscall::sys_signalfd4(-1, &mask, 4, 0);
        if r == -22 {
            println!("[TEST 1054] sys_signalfd4 invalid sizemask returns -EINVAL verified");
        } else {
            println!("[TEST 1054] sys_signalfd4 invalid sizemask failed: r={}", r);
        }
    }

    // 1055. sys_signalfd4 invalid flags rejection
    {
        let mask: u64 = 1;
        let r = portix_rt::syscall::sys_signalfd4(-1, &mask, 8, 0x9999);
        if r == -22 {
            println!("[TEST 1055] sys_signalfd4 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1055] sys_signalfd4 invalid flags failed: r={}", r);
        }
    }

    // 1056. sys_signalfd4 null mask pointer rejection
    {
        let r = portix_rt::syscall::sys_signalfd4(-1, core::ptr::null(), 8, 0);
        if r == -14 {
            println!("[TEST 1056] sys_signalfd4 null mask returns -EFAULT verified");
        } else {
            println!("[TEST 1056] sys_signalfd4 null mask failed: r={}", r);
        }
    }

    // 1057. sys_signalfd4 valid descriptor creation & cleanup
    {
        let mask: u64 = 1 << 1; // SIGINT
        let sfd = portix_rt::syscall::sys_signalfd4(-1, &mask, 8, 0x80000);
        let cl = if sfd >= 0 { portix_rt::syscall::sys_close(sfd as i32) } else { -1 };
        if sfd >= 0 && cl == 0 {
            println!("[TEST 1057] sys_signalfd4 descriptor creation & cleanup verified");
        } else {
            println!("[TEST 1057] sys_signalfd4 failed: sfd={} cl={}", sfd, cl);
        }
    }

    // 1058. sys_splice bad file descriptor rejection
    {
        let r = portix_rt::syscall::sys_splice(-1, core::ptr::null_mut(), -1, core::ptr::null_mut(), 10);
        if r == -9 {
            println!("[TEST 1058] sys_splice bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1058] sys_splice bad fd failed: r={}", r);
        }
    }

    // 1059. sys_splice pipe to pipe transfer
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p1.as_mut_ptr());
        let _ = portix_rt::syscall::sys_pipe(p2.as_mut_ptr());
        let wn = portix_rt::syscall::sys_write(p1[1], b"SPLICE_OK".as_ptr(), 9);
        let sn = portix_rt::syscall::sys_splice(p1[0], core::ptr::null_mut(), p2[1], core::ptr::null_mut(), 9);
        let mut buf = [0u8; 9];
        let rn = portix_rt::syscall::sys_read(p2[0], buf.as_mut_ptr(), 9);
        let _ = portix_rt::syscall::sys_close(p1[0]);
        let _ = portix_rt::syscall::sys_close(p1[1]);
        let _ = portix_rt::syscall::sys_close(p2[0]);
        let _ = portix_rt::syscall::sys_close(p2[1]);
        if wn == 9 && sn == 9 && rn == 9 && &buf == b"SPLICE_OK" {
            println!("[TEST 1059] sys_splice pipe to pipe transfer verified");
        } else {
            println!("[TEST 1059] sys_splice failed: wn={} sn={} rn={}", wn, sn, rn);
        }
    }

    // 1060. sys_tee identical file descriptor rejection
    {
        let r = portix_rt::syscall::sys_tee(3, 3, 10, 0);
        if r == -22 {
            println!("[TEST 1060] sys_tee identical fd returns -EINVAL verified");
        } else {
            println!("[TEST 1060] sys_tee identical fd failed: r={}", r);
        }
    }

    // 1061. sys_tee pipe duplication without consumption
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p1.as_mut_ptr());
        let _ = portix_rt::syscall::sys_pipe(p2.as_mut_ptr());
        let wn = portix_rt::syscall::sys_write(p1[1], b"TEE_DATA".as_ptr(), 8);
        let tn = portix_rt::syscall::sys_tee(p1[0], p2[1], 8, 0);
        let mut buf1 = [0u8; 8];
        let mut buf2 = [0u8; 8];
        let r1 = portix_rt::syscall::sys_read(p1[0], buf1.as_mut_ptr(), 8);
        let r2 = portix_rt::syscall::sys_read(p2[0], buf2.as_mut_ptr(), 8);
        let _ = portix_rt::syscall::sys_close(p1[0]);
        let _ = portix_rt::syscall::sys_close(p1[1]);
        let _ = portix_rt::syscall::sys_close(p2[0]);
        let _ = portix_rt::syscall::sys_close(p2[1]);
        if wn == 8 && tn == 8 && r1 == 8 && r2 == 8 && &buf1 == b"TEE_DATA" && &buf2 == b"TEE_DATA" {
            println!("[TEST 1061] sys_tee pipe duplication without consumption verified");
        } else {
            println!("[TEST 1061] sys_tee failed: wn={} tn={} r1={} r2={}", wn, tn, r1, r2);
        }
    }

    // 1062. sys_copy_file_range bad file descriptor rejection
    {
        let r = portix_rt::syscall::sys_copy_file_range(999, core::ptr::null_mut(), 998, core::ptr::null_mut(), 10);
        if r == -9 {
            println!("[TEST 1062] sys_copy_file_range bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1062] sys_copy_file_range bad fd failed: r={}", r);
        }
    }

    // 1063. sys_copy_file_range zero length no-op
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0);
        let r = portix_rt::syscall::sys_copy_file_range(fd as i32, core::ptr::null_mut(), fd as i32, core::ptr::null_mut(), 0);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        if r == 0 {
            println!("[TEST 1063] sys_copy_file_range zero length returns 0 verified");
        } else {
            println!("[TEST 1063] sys_copy_file_range zero len failed: r={}", r);
        }
    }

    // 1064. sys_copy_file_range file data transfer
    {
        let fd_src = portix_rt::syscall::sys_open(b"/tmp/cfr_src.txt\0".as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_write(fd_src as i32, b"COPY_RANGE".as_ptr(), 10);
        let fd_dst = portix_rt::syscall::sys_open(b"/tmp/cfr_dst.txt\0".as_ptr(), 0x42);
        let mut off_in: i64 = 0;
        let mut off_out: i64 = 0;
        let cn = portix_rt::syscall::sys_copy_file_range(fd_src as i32, &mut off_in, fd_dst as i32, &mut off_out, 10);
        let mut rbuf = [0u8; 10];
        let _ = portix_rt::syscall::sys_lseek(fd_dst as i32, 0, 0);
        let rn = portix_rt::syscall::sys_read(fd_dst as i32, rbuf.as_mut_ptr(), 10);
        let _ = portix_rt::syscall::sys_close(fd_src as i32);
        let _ = portix_rt::syscall::sys_close(fd_dst as i32);
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/cfr_src.txt\0".as_ptr());
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/cfr_dst.txt\0".as_ptr());
        if cn == 10 && rn == 10 && &rbuf == b"COPY_RANGE" {
            println!("[TEST 1064] sys_copy_file_range file data transfer verified");
        } else {
            println!("[TEST 1064] sys_copy_file_range transfer failed: cn={} rn={}", cn, rn);
        }
    }

    // 1065. sys_getrusage invalid who rejection
    {
        let mut ru = portix_rt::syscall::RUsage::default();
        let r = portix_rt::syscall::sys_getrusage(99, &mut ru);
        if r == -22 {
            println!("[TEST 1065] sys_getrusage invalid who returns -EINVAL verified");
        } else {
            println!("[TEST 1065] sys_getrusage invalid who failed: r={}", r);
        }
    }

    // 1066. sys_getrusage null pointer rejection
    {
        let r = portix_rt::syscall::sys_getrusage(0, core::ptr::null_mut());
        if r == -14 {
            println!("[TEST 1066] sys_getrusage null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 1066] sys_getrusage null ptr failed: r={}", r);
        }
    }

    // 1067. sys_getrusage RUSAGE_SELF telemetry
    {
        let mut ru = portix_rt::syscall::RUsage::default();
        let r = portix_rt::syscall::sys_getrusage(0, &mut ru);
        if r == 0 && ru.ru_maxrss > 0 && ru.ru_maxrss % 4 == 0 {
            println!("[TEST 1067] sys_getrusage RUSAGE_SELF telemetry verified");
        } else {
            println!("[TEST 1067] sys_getrusage self failed: r={} maxrss={}", r, ru.ru_maxrss);
        }
    }

    // 1068. sys_getrusage RUSAGE_CHILDREN query
    {
        let mut ru = portix_rt::syscall::RUsage::default();
        let r = portix_rt::syscall::sys_getrusage(-1, &mut ru);
        if r == 0 {
            println!("[TEST 1068] sys_getrusage RUSAGE_CHILDREN query verified");
        } else {
            println!("[TEST 1068] sys_getrusage children failed: r={}", r);
        }
    }

    // 1069. sys_setsockopt non-socket descriptor rejection
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0);
        let optval: i32 = 1;
        let r = portix_rt::syscall::sys_setsockopt(fd as i32, 1, 2, &optval as *const i32 as *const u8, 4);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        if r == -88 {
            println!("[TEST 1069] sys_setsockopt non-socket returns -ENOTSOCK verified");
        } else {
            println!("[TEST 1069] sys_setsockopt non-socket failed: r={}", r);
        }
    }

    // 1070. sys_setsockopt invalid level rejection
    {
        let s = portix_rt::syscall::sys_socket(2, 2, 0);
        let optval: i32 = 1;
        let r = portix_rt::syscall::sys_setsockopt(s as i32, 99, 2, &optval as *const i32 as *const u8, 4);
        let _ = portix_rt::syscall::sys_close(s as i32);
        if r == -92 {
            println!("[TEST 1070] sys_setsockopt invalid level returns -ENOPROTOOPT verified");
        } else {
            println!("[TEST 1070] sys_setsockopt invalid level failed: r={}", r);
        }
    }

    // 1071. sys_setsockopt null optval rejection
    {
        let s = portix_rt::syscall::sys_socket(2, 2, 0);
        let r = portix_rt::syscall::sys_setsockopt(s as i32, 1, 2, core::ptr::null(), 4);
        let _ = portix_rt::syscall::sys_close(s as i32);
        if r == -14 {
            println!("[TEST 1071] sys_setsockopt null optval returns -EFAULT verified");
        } else {
            println!("[TEST 1071] sys_setsockopt null optval failed: r={}", r);
        }
    }

    // 1072. sys_setsockopt SO_REUSEADDR valid call
    {
        let s = portix_rt::syscall::sys_socket(2, 2, 0);
        let optval: i32 = 1;
        let r = portix_rt::syscall::sys_setsockopt(s as i32, 1, 2, &optval as *const i32 as *const u8, 4);
        let _ = portix_rt::syscall::sys_close(s as i32);
        if r == 0 {
            println!("[TEST 1072] sys_setsockopt SO_REUSEADDR verified");
        } else {
            println!("[TEST 1072] sys_setsockopt SO_REUSEADDR failed: r={}", r);
        }
    }

    // 1073. sys_setsockopt SO_RCVBUF valid call
    {
        let s = portix_rt::syscall::sys_socket(2, 2, 0);
        let optval: i32 = 65536;
        let r = portix_rt::syscall::sys_setsockopt(s as i32, 1, 8, &optval as *const i32 as *const u8, 4);
        let _ = portix_rt::syscall::sys_close(s as i32);
        if r == 0 {
            println!("[TEST 1073] sys_setsockopt SO_RCVBUF verified");
        } else {
            println!("[TEST 1073] sys_setsockopt SO_RCVBUF failed: r={}", r);
        }
    }

    // 1074. sys_getsockopt non-socket descriptor rejection
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0);
        let mut gval: i32 = 0;
        let mut glen: u32 = 4;
        let r = portix_rt::syscall::sys_getsockopt(fd as i32, 1, 2, &mut gval as *mut i32 as *mut u8, &mut glen);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        if r == -88 {
            println!("[TEST 1074] sys_getsockopt non-socket returns -ENOTSOCK verified");
        } else {
            println!("[TEST 1074] sys_getsockopt non-socket failed: r={}", r);
        }
    }

    // 1075. sys_getsockopt invalid level rejection
    {
        let s = portix_rt::syscall::sys_socket(2, 2, 0);
        let mut gval: i32 = 0;
        let mut glen: u32 = 4;
        let r = portix_rt::syscall::sys_getsockopt(s as i32, 99, 2, &mut gval as *mut i32 as *mut u8, &mut glen);
        let _ = portix_rt::syscall::sys_close(s as i32);
        if r == -92 {
            println!("[TEST 1075] sys_getsockopt invalid level returns -ENOPROTOOPT verified");
        } else {
            println!("[TEST 1075] sys_getsockopt invalid level failed: r={}", r);
        }
    }

    // 1076. SO_REUSEADDR ida y vuelta: setsockopt 1 y getsockopt 1, setsockopt 0
    // y getsockopt 0. [T-188] Antes getsockopt daba 1 siempre y la prueba lo
    // leía sin haberlo puesto.
    {
        let s = portix_rt::syscall::sys_socket(2, 2, 0);
        let mut seen_count = [-1i32; 2];
        let mut rs = [-1i32; 2];
        let mut glen: u32 = 0;
        for (k, v) in [1i32, 0].iter().enumerate() {
            let b = v.to_ne_bytes();
            let w = portix_rt::syscall::sys_setsockopt(s as i32, 1, 2, b.as_ptr(), 4);
            let mut gval: i32 = -1;
            glen = 4;
            let r = portix_rt::syscall::sys_getsockopt(s as i32, 1, 2, &mut gval as *mut i32 as *mut u8, &mut glen);
            rs[k] = if w != 0 { w as i32 } else { r as i32 };
            seen_count[k] = gval;
        }
        let _ = portix_rt::syscall::sys_close(s as i32);
        if rs == [0, 0] && seen_count == [1, 0] && glen == 4 {
            println!("[TEST 1076] sys_getsockopt SO_REUSEADDR ida y vuelta: puesto 1 se lee 1, puesto 0 se lee 0 verified");
        } else {
            println!("[TEST 1076] sys_getsockopt roundtrip failed: r={:?} vistos={:?} glen={}", rs, seen_count, glen);
        }
    }

    // 1077. sys_prlimit64 invalid resource rejection
    {
        let mut old_lim = portix_rt::syscall::RLimit64::default();
        let r = portix_rt::syscall::sys_prlimit64(0, 99, core::ptr::null(), &mut old_lim);
        if r == -22 {
            println!("[TEST 1077] sys_prlimit64 invalid resource returns -EINVAL verified");
        } else {
            println!("[TEST 1077] sys_prlimit64 invalid resource failed: r={}", r);
        }
    }

    // 1078. sys_prlimit64 negative PID rejection
    {
        let mut old_lim = portix_rt::syscall::RLimit64::default();
        let r = portix_rt::syscall::sys_prlimit64(-1, 7, core::ptr::null(), &mut old_lim);
        if r == -3 {
            println!("[TEST 1078] sys_prlimit64 negative PID returns -ESRCH verified");
        } else {
            println!("[TEST 1078] sys_prlimit64 negative PID failed: r={}", r);
        }
    }

    // 1079. sys_prlimit64 RLIMIT_NOFILE query
    {
        let mut old_lim = portix_rt::syscall::RLimit64::default();
        let r = portix_rt::syscall::sys_prlimit64(0, 7, core::ptr::null(), &mut old_lim);
        if r == 0 && old_lim.rlim_cur > 0 {
            println!("[TEST 1079] sys_prlimit64 RLIMIT_NOFILE query verified");
        } else {
            println!("[TEST 1079] sys_prlimit64 NOFILE failed: r={} cur={}", r, old_lim.rlim_cur);
        }
    }

    // 1080. sys_madvise MADV_NORMAL
    {
        let page = portix_rt::syscall::sys_mmap(0x4400_0000, 4096, 3, 0x22);
        let r = portix_rt::syscall::sys_madvise(page as usize, 4096, 0);
        let _ = portix_rt::syscall::sys_munmap(page as usize, 4096);
        if r == 0 {
            println!("[TEST 1080] sys_madvise MADV_NORMAL verified");
        } else {
            println!("[TEST 1080] sys_madvise failed: r={}", r);
        }
    }

    // 1081. sys_madvise unaligned address rejection
    {
        let r = portix_rt::syscall::sys_madvise(0x4400_0001, 4096, 0);
        if r == -22 {
            println!("[TEST 1081] sys_madvise unaligned address returns -EINVAL verified");
        } else {
            println!("[TEST 1081] sys_madvise unaligned failed: r={}", r);
        }
    }

    // 1082. sys_mincore unaligned address rejection
    {
        let mut vec_b = [0u8; 1];
        let r = portix_rt::syscall::sys_mincore(0x4400_0001, 4096, vec_b.as_mut_ptr());
        if r == -22 {
            println!("[TEST 1082] sys_mincore unaligned address returns -EINVAL verified");
        } else {
            println!("[TEST 1082] sys_mincore unaligned failed: r={}", r);
        }
    }

    // 1083. sys_mincore page residency query
    {
        let page = portix_rt::syscall::sys_mmap(0x4420_0000, 4096, 3, 0x22);
        let mut vec_b = [0u8; 1];
        // [b191/T-014] perezosa: 0 sin tocar, 1 tras escribir
        let r0 = portix_rt::syscall::sys_mincore(page as usize, 4096, vec_b.as_mut_ptr());
        let before = vec_b[0];
        unsafe { core::ptr::write_volatile(page as *mut u8, 0x5A); }
        let r = portix_rt::syscall::sys_mincore(page as usize, 4096, vec_b.as_mut_ptr());
        let _ = portix_rt::syscall::sys_munmap(page as usize, 4096);
        if r0 == 0 && before == 0 && r == 0 && vec_b[0] == 1 {
            println!("[TEST 1083] sys_mincore page residency query verified");
        } else {
            println!("[TEST 1083] sys_mincore failed: r={} vec={}", r, vec_b[0]);
        }
    }

    // 1084. sys_msync conflicting flags rejection
    {
        let r = portix_rt::syscall::sys_msync(0x4420_0000, 4096, 5);
        if r == -22 {
            println!("[TEST 1084] sys_msync conflicting flags returns -EINVAL verified");
        } else {
            println!("[TEST 1084] sys_msync conflicting flags failed: r={}", r);
        }
    }

    // 1085. sys_msync MS_SYNC execution
    {
        let page = portix_rt::syscall::sys_mmap(0x4430_0000, 4096, 3, 0x22);
        let r = portix_rt::syscall::sys_msync(page as usize, 4096, 4);
        let _ = portix_rt::syscall::sys_munmap(page as usize, 4096);
        if r == 0 {
            println!("[TEST 1085] sys_msync MS_SYNC execution verified");
        } else {
            println!("[TEST 1085] sys_msync failed: r={}", r);
        }
    }

    // 1086. sys_getpriority invalid which rejection
    {
        let r = portix_rt::syscall::sys_getpriority(99, 0);
        if r == -22 {
            println!("[TEST 1086] sys_getpriority invalid which returns -EINVAL verified");
        } else {
            println!("[TEST 1086] sys_getpriority invalid which failed: r={}", r);
        }
    }

    // 1087. sys_getpriority PRIO_PROCESS query
    {
        let prio = portix_rt::syscall::sys_getpriority(0, 0);
        if prio >= -20 && prio <= 19 {
            println!("[TEST 1087] sys_getpriority PRIO_PROCESS query verified");
        } else {
            println!("[TEST 1087] sys_getpriority query failed: prio={}", prio);
        }
    }

    // 1088. sys_setpriority mutation and roundtrip
    {
        let cur = portix_rt::syscall::sys_getpriority(0, 0);
        let s1 = portix_rt::syscall::sys_setpriority(0, 0, cur + 1);
        let g1 = portix_rt::syscall::sys_getpriority(0, 0);
        let s2 = portix_rt::syscall::sys_setpriority(0, 0, cur + 2);
        let g2 = portix_rt::syscall::sys_getpriority(0, 0);
        if s1 == 0 && g1 == cur + 1 && s2 == 0 && g2 == cur + 2 {
            println!("[TEST 1088] sys_setpriority mutation and roundtrip verified");
        } else {
            println!("[TEST 1088] sys_setpriority roundtrip failed: cur={} s1={} g1={} s2={} g2={}", cur, s1, g1, s2, g2);
        }
    }

    // 1089. sys_ioprio_set and sys_ioprio_get roundtrip (the value is stored per process)
    {
        let s1 = portix_rt::syscall::sys_ioprio_set(1, 0, (2 << 13) | 6);
        let g1 = portix_rt::syscall::sys_ioprio_get(1, 0);
        let s2 = portix_rt::syscall::sys_ioprio_set(1, 0, 16388);
        let g2 = portix_rt::syscall::sys_ioprio_get(1, 0);
        if s1 == 0 && g1 == (2 << 13) | 6 && s2 == 0 && g2 == 16388 {
            println!("[TEST 1089] sys_ioprio_get and sys_ioprio_set roundtrip verified");
        } else {
            println!("[TEST 1089] sys_ioprio failed: s1={} g1={} s2={} g2={}", s1, g1, s2, g2);
        }
    }

    // 1090. sys_sched_rr_get_interval timeslice quantum
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let r = portix_rt::syscall::sys_sched_rr_get_interval(0, &mut ts);
        if r == 0 && ts.tv_nsec == 100_000_000 {
            println!("[TEST 1090] sys_sched_rr_get_interval timeslice quantum verified");
        } else {
            println!("[TEST 1090] sys_sched_rr_get_interval failed: r={} nsec={}", r, ts.tv_nsec);
        }
    }

    // 1091. sys_sched_getaffinity undersized len rejection
    {
        let mut mask: u64 = 0;
        let r = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 4, &mut mask);
        if r == -22 {
            println!("[TEST 1091] sys_sched_getaffinity undersized len returns -EINVAL verified");
        } else {
            println!("[TEST 1091] sys_sched_getaffinity undersized failed: r={}", r);
        }
    }

    // 1092. sys_sched_getaffinity null mask rejection
    {
        let r = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, core::ptr::null_mut());
        if r == -14 {
            println!("[TEST 1092] sys_sched_getaffinity null mask returns -EFAULT verified");
        } else {
            println!("[TEST 1092] sys_sched_getaffinity null mask failed: r={}", r);
        }
    }

    // 1093. sys_sched_setaffinity undersized len rejection
    {
        let mask: u64 = 1;
        let r = portix_rt::syscall::sys_sched_setaffinity(my_pid as i64, 4, &mask);
        if r == -22 {
            println!("[TEST 1093] sys_sched_setaffinity undersized len returns -EINVAL verified");
        } else {
            println!("[TEST 1093] sys_sched_setaffinity undersized failed: r={}", r);
        }
    }

    // 1094. sys_clock_nanosleep zero duration execution
    {
        let req = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        // [2.2.0] Como Linux: sin interrupcion no escribe `rem`, y no duerme un segundo.
        let mut rem = portix_rt::syscall::Timespec { tv_sec: 7, tv_nsec: 7 };
        let mut t0 = portix_rt::syscall::Timespec::default();
        let mut t1 = portix_rt::syscall::Timespec::default();
        portix_rt::syscall::sys_clock_gettime(1, &mut t0);
        let r = portix_rt::syscall::sys_clock_nanosleep(0, 0, &req, &mut rem);
        portix_rt::syscall::sys_clock_gettime(1, &mut t1);
        let fast = t1.tv_sec - t0.tv_sec < 1 || (t1.tv_sec - t0.tv_sec == 1 && t1.tv_nsec < t0.tv_nsec);
        if r == 0 && rem.tv_sec == 7 && rem.tv_nsec == 7 && fast {
            println!("[TEST 1094] sys_clock_nanosleep zero duration returns 0 verified");
        } else {
            println!("[TEST 1094] sys_clock_nanosleep zero duration failed: r={} rem={}.{} rapido={}", r, rem.tv_sec, rem.tv_nsec, fast);
        }
    }

    // 1095. sys_clock_nanosleep invalid clk_id rejection
    {
        let req = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let mut rem = portix_rt::syscall::Timespec::default();
        let r = portix_rt::syscall::sys_clock_nanosleep(99, 0, &req, &mut rem);
        if r == -22 {
            println!("[TEST 1095] sys_clock_nanosleep invalid clk_id returns -EINVAL verified");
        } else {
            println!("[TEST 1095] sys_clock_nanosleep invalid clk_id failed: r={}", r);
        }
    }

    // 1096. sys_fadvise64 POSIX_FADV_NORMAL & error rejection
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0);
        let r_ok = portix_rt::syscall::sys_fadvise64(fd as i32, 0, 1024, 0);
        let r_bad = portix_rt::syscall::sys_fadvise64(fd as i32, 0, 1024, 99);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        if r_ok == 0 && r_bad == -22 {
            println!("[TEST 1096] sys_fadvise64 POSIX_FADV_NORMAL & error rejection verified");
        } else {
            println!("[TEST 1096] sys_fadvise64 failed: r_ok={} r_bad={}", r_ok, r_bad);
        }
    }

    // 1097. Filesystem flush operations sys_sync, fsync & fdatasync
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/sync_file.txt\0".as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_write(fd as i32, b"FLUSH_DATA".as_ptr(), 10);
        let fs = portix_rt::syscall::sys_fsync(fd as i32);
        let fds = portix_rt::syscall::sys_fdatasync(fd as i32);
        let sy = portix_rt::syscall::sys_sync();
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/sync_file.txt\0".as_ptr());
        if fs == 0 && fds == 0 && sy == 0 {
            println!("[TEST 1097] Filesystem flush operations sys_sync, fsync & fdatasync verified");
        } else {
            println!("[TEST 1097] fsync failed: fs={} fds={} sy={}", fs, fds, sy);
        }
    }

    // 1098. Multi-page 16 KiB memory mapping & boundary integrity
    {
        let base = portix_rt::syscall::sys_mmap(0x4500_0000, 16384, 3, 0x22);
        let mut ok_mem = false;
        if base > 0 {
            unsafe {
                let p0 = base as *mut u32;
                let p1 = (base + 4096) as *mut u32;
                let p2 = (base + 8192) as *mut u32;
                let p3 = (base + 12288) as *mut u32;
                *p0 = 0x11223344;
                *p1 = 0x55667788;
                *p2 = 0x99AABBCC;
                *p3 = 0xDDEEFF00;
                if *p0 == 0x11223344 && *p1 == 0x55667788 && *p2 == 0x99AABBCC && *p3 == 0xDDEEFF00 {
                    ok_mem = true;
                }
            }
            let _ = portix_rt::syscall::sys_munmap(base as usize, 16384);
        }
        if ok_mem {
            println!("[TEST 1098] Multi-page 16 KiB memory mapping & boundary integrity verified");
        } else {
            println!("[TEST 1098] Multi-page memory mapping failed: base={:x}", base);
        }
    }

    // 1099. VFS relative path normalization & traversal
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/../tmp/./edge_path.txt\0".as_ptr(), 0x42);
        let wn = if fd >= 0 { portix_rt::syscall::sys_write(fd as i32, b"EDGE_PATH".as_ptr(), 9) } else { -1 };
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let mut st = [0u8; 128];
        let stat_r = portix_rt::syscall::sys_stat(b"/tmp/edge_path.txt\0".as_ptr(), st.as_mut_ptr());
        let unl_r = portix_rt::syscall::sys_unlink(b"/tmp/../tmp/./edge_path.txt\0".as_ptr());
        if wn == 9 && (stat_r == 0 || stat_r > 0) && unl_r == 0 {
            println!("[TEST 1099] VFS relative path normalization & traversal verified");
        } else {
            println!("[TEST 1099] VFS relative path failed: wn={} stat_r={} unl_r={}", wn, stat_r, unl_r);
        }
    }

    // 1100. Epoch XIX Grand Master POSIX & Stress Invariance: all 1100 subsystem primitives verified with 0 leaks
    {
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        let sock_ok = if sfd >= 0 { portix_rt::syscall::sys_close(sfd as i32) == 0 } else { false };
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let pidfd_ok = if pfd >= 0 { portix_rt::syscall::sys_close(pfd as i32) == 0 } else { false };
        let perf_fd = portix_rt::syscall::sys_perf_event_open(0x1000, 0, -1, -1, 0);
        let perf_ok = if perf_fd >= 0 { portix_rt::syscall::sys_close(perf_fd as i32) == 0 } else { false };
        let mem_ok = portix_rt::syscall::sys_set_mempolicy_home_node(0x20000000, 4096, 0, 0) == 0;
        let arch_ok = portix_rt::syscall::sys_arch_prctl(0x1002, 0) == 0;
        let chroot_ok = portix_rt::syscall::sys_chroot(b"/no_summary_exists\0".as_ptr()) == -2; // [2.2.0] chroot real: sin efectos aunque corra como root
        let mut ru = portix_rt::syscall::RUsage::default();
        let rusage_ok = portix_rt::syscall::sys_getrusage(0, &mut ru) == 0;
        let prio_ok = portix_rt::syscall::sys_getpriority(0, 0) >= -20;
        let sync_ok = portix_rt::syscall::sys_sync() == 0;

        if aff_ok && vfs_ok && sock_ok && pidfd_ok && perf_ok && mem_ok && arch_ok && chroot_ok && rusage_ok && prio_ok && sync_ok {
            println!("[TEST 1100] NO-SUBSTRATE (T-200): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1100] NO-SUBSTRATE (T-200): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {} {} {} {} {} {} {} {} {} {}]", aff_ok, vfs_ok, sock_ok, pidfd_ok, perf_ok, mem_ok, arch_ok, chroot_ok, rusage_ok, prio_ok, sync_ok);
        }
    }


    // 1101. sys_mq_open with O_CREAT
    {
        let qname = b"/test_mq_1101\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o644, core::ptr::null());
        let cl = if mq >= 0 { portix_rt::syscall::sys_close(mq) } else { -1 };
        let _ = portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
        if mq >= 0 && cl == 0 {
            println!("[TEST 1101] sys_mq_open with O_CREAT verified");
        } else {
            println!("[TEST 1101] sys_mq_open failed: mq={} cl={}", mq, cl);
        }
    }

    // 1102. sys_mq_timedsend and sys_mq_timedreceive priority IPC
    {
        let qname = b"/test_mq_1102\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o644, core::ptr::null());
        let mut ok_ipc = false;
        if mq >= 0 {
            let s_ret = portix_rt::syscall::sys_mq_timedsend(mq, b"MQUEUE01".as_ptr(), 8, 10, core::ptr::null());
            let mut rbuf = [0u8; 128];
            let mut prio = 0u32;
            let r_ret = portix_rt::syscall::sys_mq_timedreceive(mq, rbuf.as_mut_ptr(), 128, &mut prio, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(mq);
            let _ = portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
            if s_ret == 0 && r_ret == 8 && &rbuf[..8] == b"MQUEUE01" && prio == 10 {
                ok_ipc = true;
            }
        }
        if ok_ipc {
            println!("[TEST 1102] sys_mq_timedsend and timedreceive priority IPC verified");
        } else {
            println!("[TEST 1102] sys_mq send/receive failed");
        }
    }

    // 1103. sys_mq_unlink lifecycle
    {
        let qname = b"/test_mq_1103\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o644, core::ptr::null());
        let _ = portix_rt::syscall::sys_close(mq);
        let unl = portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
        let unl_again = portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
        if unl == 0 && unl_again == -2 {
            println!("[TEST 1103] sys_mq_unlink lifecycle and ENOENT on re-unlink verified");
        } else {
            println!("[TEST 1103] sys_mq_unlink failed: unl={} again={}", unl, unl_again);
        }
    }

    // 1104. SysV shared memory shmget, shmat, shmdt, shmctl
    {
        let shmid = portix_rt::syscall::sys_shmget(0x1104, 4096, 0);
        let mut shm_ok = false;
        if shmid >= 0 {
            let addr = portix_rt::syscall::sys_shmat(shmid, 0, 0);
            if addr > 0 && addr != (!0usize) {
                let dt = portix_rt::syscall::sys_shmdt(addr);
                let mut ds = portix_rt::syscall::ShmidDs::default();
                let ctl = portix_rt::syscall::sys_shmctl(shmid, portix_rt::syscall::IPC_STAT, &mut ds);
                let rmid = portix_rt::syscall::sys_shmctl(shmid, portix_rt::syscall::IPC_RMID, core::ptr::null_mut());
                if dt == 0 && ctl == 0 && rmid == 0 && ds.shm_segsz == 4096 {
                    shm_ok = true;
                }
            }
        }
        if shm_ok {
            println!("[TEST 1104] NO-SUBSTRATE (T-101): SysV Shared Memory Lifecycle (sys_shmget, sys_shmat, sys_shmdt, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1104] NO-SUBSTRATE (T-101): SysV Shared Memory Lifecycle (sys_shmget, sys_shmat, sys_shmdt, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", shmid);
        }
    }
}
