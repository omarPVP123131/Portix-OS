//! TEST 2209 a 2282, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 2209. sys_signalfd4 valid allocation
    let mut sig_fd = -1i64;
    {
        let mask = 0u64;
        let res = portix_rt::syscall::sys_signalfd4(-1, &mask, 8, 0);
        if res >= 3 {
            sig_fd = res;
            println!("[TEST 2209] sys_signalfd4 valid allocation verified");
        } else {
            println!("[TEST 2209] sys_signalfd4 allocation failed: {}", res);
        }
    }

    // 2210. sys_signalfd4 bad sizemask returns -EINVAL
    {
        let mask = 0u64;
        let res = portix_rt::syscall::sys_signalfd4(-1, &mask, 16, 0);
        if res == -22 {
            println!("[TEST 2210] sys_signalfd4 bad sizemask returns -EINVAL verified");
        } else {
            println!("[TEST 2210] sys_signalfd4 bad sizemask failed: {}", res);
        }
    }

    // 2211. sys_signalfd4 bad flags returns -EINVAL
    {
        let mask = 0u64;
        let res = portix_rt::syscall::sys_signalfd4(-1, &mask, 8, 0xFF);
        if res == -22 {
            println!("[TEST 2211] sys_signalfd4 bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2211] sys_signalfd4 bad flags failed: {}", res);
        }
    }

    // 2212. sys_signalfd4 null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_signalfd4(-1, core::ptr::null(), 8, 0);
        if res == -14 {
            println!("[TEST 2212] sys_signalfd4 null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2212] sys_signalfd4 null pointer failed: {}", res);
        }
    }

    // 2213. sys_close signalfd cleanup
    {
        let res = portix_rt::syscall::sys_close(sig_fd as i32);
        if res == 0 {
            println!("[TEST 2213] sys_close signalfd cleanup verified");
        } else {
            println!("[TEST 2213] sys_close signalfd failed: {}", res);
        }
    }

    // 2214. sys_pidfd_open self pid valid allocation
    let self_pid = portix_rt::syscall::sys_getpid();
    let mut my_pfd = -1i64;
    {
        let res = portix_rt::syscall::sys_pidfd_open(self_pid as i32, 0);
        if res >= 3 {
            my_pfd = res;
            println!("[TEST 2214] sys_pidfd_open self pid valid allocation verified");
        } else {
            println!("[TEST 2214] sys_pidfd_open failed: {}", res);
        }
    }

    // 2215. sys_pidfd_open negative pid returns -EINVAL
    {
        let res = portix_rt::syscall::sys_pidfd_open(-1, 0);
        if res == -22 {
            println!("[TEST 2215] sys_pidfd_open negative pid returns -EINVAL verified");
        } else {
            println!("[TEST 2215] sys_pidfd_open negative pid failed: {}", res);
        }
    }

    // 2216. sys_pidfd_open non-existent pid returns -ESRCH
    {
        let res = portix_rt::syscall::sys_pidfd_open(99999, 0);
        if res == -3 {
            println!("[TEST 2216] sys_pidfd_open non-existent pid returns -ESRCH verified");
        } else {
            println!("[TEST 2216] sys_pidfd_open non-existent pid failed: {}", res);
        }
    }

    // 2217. sys_pidfd_open bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_pidfd_open(self_pid as i32, 0xFF);
        if res == -22 {
            println!("[TEST 2217] sys_pidfd_open bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2217] sys_pidfd_open bad flags failed: {}", res);
        }
    }

    // 2218. sys_pidfd_send_signal probe signal 0
    {
        let res = portix_rt::syscall::sys_pidfd_send_signal(my_pfd as i32, 0, core::ptr::null(), 0);
        if res == 0 {
            println!("[TEST 2218] sys_pidfd_send_signal probe signal 0 verified");
        } else {
            println!("[TEST 2218] sys_pidfd_send_signal probe 0 failed: {}", res);
        }
    }

    // 2219. sys_pidfd_send_signal bad signal returns -EINVAL
    {
        let res = portix_rt::syscall::sys_pidfd_send_signal(my_pfd as i32, 999, core::ptr::null(), 0);
        if res == -22 {
            println!("[TEST 2219] sys_pidfd_send_signal bad signal returns -EINVAL verified");
        } else {
            println!("[TEST 2219] sys_pidfd_send_signal bad signal failed: {}", res);
        }
    }

    // 2220. sys_pidfd_send_signal bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_pidfd_send_signal(my_pfd as i32, 0, core::ptr::null(), 1);
        if res == -22 {
            println!("[TEST 2220] sys_pidfd_send_signal bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2220] sys_pidfd_send_signal bad flags failed: {}", res);
        }
    }

    // 2221. sys_pidfd_send_signal bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_pidfd_send_signal(-1, 0, core::ptr::null(), 0);
        if res == -9 {
            println!("[TEST 2221] sys_pidfd_send_signal bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2221] sys_pidfd_send_signal bad fd failed: {}", res);
        }
    }

    // 2222. sys_pidfd_getfd bad target fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_pidfd_getfd(my_pfd as i32, -1, 0);
        if res == -9 {
            println!("[TEST 2222] sys_pidfd_getfd bad target fd returns -EBADF verified");
        } else {
            println!("[TEST 2222] sys_pidfd_getfd bad target fd failed: {}", res);
        }
    }

    // 2223. sys_pidfd_getfd bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_pidfd_getfd(my_pfd as i32, 1, 1);
        if res == -22 {
            println!("[TEST 2223] sys_pidfd_getfd bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2223] sys_pidfd_getfd bad flags failed: {}", res);
        }
    }

    // 2224. sys_close pidfd cleanup
    {
        let res = portix_rt::syscall::sys_close(my_pfd as i32);
        if res == 0 {
            println!("[TEST 2224] sys_close pidfd cleanup verified");
        } else {
            println!("[TEST 2224] sys_close pidfd failed: {}", res);
        }
    }

    // 2225. sys_eventfd2 valid nonblocking allocation
    let mut efd = -1i32;
    {
        let res = portix_rt::syscall::sys_eventfd2(0, 0x0800); // EFD_NONBLOCK
        if res >= 3 {
            efd = res;
            println!("[TEST 2225] sys_eventfd2 valid nonblocking allocation verified");
        } else {
            println!("[TEST 2225] sys_eventfd2 allocation failed: {}", res);
        }
    }

    // 2226. sys_eventfd2 bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_eventfd2(0, 0x1000);
        if res == -22 {
            println!("[TEST 2226] sys_eventfd2 bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2226] sys_eventfd2 bad flags failed: {}", res);
        }
    }

    // 2227. sys_eventfd2 8-byte write and read
    {
        let val: u64 = 42;
        let w = portix_rt::syscall::sys_write(efd, &val as *const u64 as *const u8, 8);
        let mut out_val = 0u64;
        let r = portix_rt::syscall::sys_read(efd, &mut out_val as *mut u64 as *mut u8, 8);
        if w == 8 && r == 8 && out_val == 42 {
            println!("[TEST 2227] sys_eventfd2 write and read verified");
        } else {
            println!("[TEST 2227] sys_eventfd2 write/read failed: w={} r={} val={}", w, r, out_val);
        }
    }

    // 2228. sys_close eventfd cleanup
    {
        let res = portix_rt::syscall::sys_close(efd);
        if res == 0 {
            println!("[TEST 2228] sys_close eventfd cleanup verified");
        } else {
            println!("[TEST 2228] sys_close eventfd failed: {}", res);
        }
    }

    // 2229. sys_memfd_create valid allocation
    let mut mfd = -1i64;
    {
        let name = b"posix_memfd ";
        let res = portix_rt::syscall::sys_memfd_create(name.as_ptr(), 0);
        if res >= 3 {
            mfd = res;
            println!("[TEST 2229] sys_memfd_create valid allocation verified");
        } else {
            println!("[TEST 2229] sys_memfd_create allocation failed: {}", res);
        }
    }

    // 2230. sys_memfd_create bad flags returns -EINVAL
    {
        let name = b"posix_memfd ";
        let res = portix_rt::syscall::sys_memfd_create(name.as_ptr(), 0xFF);
        if res == -22 {
            println!("[TEST 2230] sys_memfd_create bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2230] sys_memfd_create bad flags failed: {}", res);
        }
    }

    // 2231. sys_memfd_create null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_memfd_create(core::ptr::null(), 0);
        if res == -14 {
            println!("[TEST 2231] sys_memfd_create null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2231] sys_memfd_create null pointer failed: {}", res);
        }
    }

    // 2232. sys_memfd write seek and readback
    {
        let msg = b"MEMFD_DATA_PAYLOAD";
        let w = portix_rt::syscall::sys_write(mfd as i32, msg.as_ptr(), msg.len());
        let _ = portix_rt::syscall::sys_lseek(mfd as i32, 0, 0); // SEEK_SET
        let mut r_buf = [0u8; 32];
        let r = portix_rt::syscall::sys_read(mfd as i32, r_buf.as_mut_ptr(), r_buf.len());
        if w == msg.len() as i64 && r == msg.len() as i64 && &r_buf[..msg.len()] == msg {
            println!("[TEST 2232] sys_memfd write seek and readback verified");
        } else {
            println!("[TEST 2232] sys_memfd payload failed: w={} r={}", w, r);
        }
    }

    // 2233. sys_close memfd cleanup
    {
        let res = portix_rt::syscall::sys_close(mfd as i32);
        if res == 0 {
            println!("[TEST 2233] sys_close memfd cleanup verified");
        } else {
            println!("[TEST 2233] sys_close memfd failed: {}", res);
        }
    }

    // 2234. sys_inotify_init1 valid allocation
    let mut ifd = -1i32;
    {
        let res = portix_rt::syscall::sys_inotify_init1(0x800); // IN_NONBLOCK
        if res >= 3 {
            ifd = res;
            println!("[TEST 2234] sys_inotify_init1 valid allocation verified");
        } else {
            println!("[TEST 2234] sys_inotify_init1 allocation failed: {}", res);
        }
    }

    // 2235. sys_inotify_init1 bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_inotify_init1(0x1000);
        if res == -22 {
            println!("[TEST 2235] sys_inotify_init1 bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2235] sys_inotify_init1 bad flags failed: {}", res);
        }
    }

    // 2236. sys_inotify_add_watch on /etc/passwd
    let mut wd = -1i32;
    {
        let path = b"/etc/passwd ";
        let res = portix_rt::syscall::sys_inotify_add_watch(ifd, path.as_ptr(), 1);
        if res == 1 {
            wd = res;
            println!("[TEST 2236] sys_inotify_add_watch on /etc/passwd verified");
        } else {
            println!("[TEST 2236] sys_inotify_add_watch failed: {}", res);
        }
    }

    // 2237. sys_inotify_add_watch bad fd returns -EBADF
    {
        let path = b"/etc/passwd ";
        let res = portix_rt::syscall::sys_inotify_add_watch(-1, path.as_ptr(), 1);
        if res == -9 {
            println!("[TEST 2237] sys_inotify_add_watch bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2237] sys_inotify_add_watch bad fd failed: {}", res);
        }
    }

    // 2238. sys_inotify_add_watch zero mask returns -EINVAL
    {
        let path = b"/etc/passwd ";
        let res = portix_rt::syscall::sys_inotify_add_watch(ifd, path.as_ptr(), 0);
        if res == -22 {
            println!("[TEST 2238] sys_inotify_add_watch zero mask returns -EINVAL verified");
        } else {
            println!("[TEST 2238] sys_inotify_add_watch zero mask failed: {}", res);
        }
    }

    // 2239. sys_inotify_rm_watch valid cleanup
    {
        let res = portix_rt::syscall::sys_inotify_rm_watch(ifd, wd);
        if res == 0 {
            println!("[TEST 2239] sys_inotify_rm_watch valid cleanup verified");
        } else {
            println!("[TEST 2239] sys_inotify_rm_watch failed: {}", res);
        }
    }

    // 2240. sys_inotify_rm_watch bad wd returns -EINVAL
    {
        let res = portix_rt::syscall::sys_inotify_rm_watch(ifd, 999);
        if res == -22 {
            println!("[TEST 2240] sys_inotify_rm_watch bad wd returns -EINVAL verified");
        } else {
            println!("[TEST 2240] sys_inotify_rm_watch bad wd failed: {}", res);
        }
    }

    // 2241. sys_close inotify cleanup
    {
        let res = portix_rt::syscall::sys_close(ifd);
        if res == 0 {
            println!("[TEST 2241] sys_close inotify cleanup verified");
        } else {
            println!("[TEST 2241] sys_close inotify failed: {}", res);
        }
    }

    // 2242. sys_mq_open without leading slash returns -EINVAL
    {
        let name = b"invalid_mq_name ";
        let res = portix_rt::syscall::sys_mq_open(name.as_ptr(), 0, 0, core::ptr::null());
        if res == -22 {
            println!("[TEST 2242] sys_mq_open without leading slash returns -EINVAL verified");
        } else {
            println!("[TEST 2242] sys_mq_open without slash failed: {}", res);
        }
    }

    // 2243. sys_mq_open null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_mq_open(core::ptr::null(), 0, 0, core::ptr::null());
        if res == -14 {
            println!("[TEST 2243] sys_mq_open null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2243] sys_mq_open null pointer failed: {}", res);
        }
    }

    // 2244. sys_mq_unlink non-existent returns -ENOENT
    {
        let name = b"/nonexistent_posix_mq ";
        let res = portix_rt::syscall::sys_mq_unlink(name.as_ptr());
        if res == -2 {
            println!("[TEST 2244] sys_mq_unlink non-existent returns -ENOENT verified");
        } else {
            println!("[TEST 2244] sys_mq_unlink non-existent failed: {}", res);
        }
    }

    // 2245. sys_kcmp self stdout comparison returns 0
    {
        let res = portix_rt::syscall::sys_kcmp(self_pid as i64, self_pid as i64, 0, 1, 1);
        if res == 0 {
            println!("[TEST 2245] sys_kcmp self stdout comparison returns 0 verified");
        } else {
            println!("[TEST 2245] sys_kcmp self stdout comparison failed: {}", res);
        }
    }

    // 2246. sys_kcmp bad ktype returns -EINVAL
    {
        let res = portix_rt::syscall::sys_kcmp(self_pid as i64, self_pid as i64, 99, 1, 1);
        if res == -22 {
            println!("[TEST 2246] sys_kcmp bad ktype returns -EINVAL verified");
        } else {
            println!("[TEST 2246] sys_kcmp bad ktype failed: {}", res);
        }
    }

    // 2247. sys_kcmp non-existent pid returns -ESRCH
    {
        let res = portix_rt::syscall::sys_kcmp(99999, self_pid as i64, 0, 1, 1);
        if res == -3 {
            println!("[TEST 2247] sys_kcmp non-existent pid returns -ESRCH verified");
        } else {
            println!("[TEST 2247] sys_kcmp non-existent pid failed: {}", res);
        }
    }

    // 2249. sys_personality query persona returns 0 (PER_LINUX)
    {
        let res = portix_rt::syscall::sys_personality(0xFFFF_FFFF);
        if res == 0 {
            println!("[TEST 2249] sys_personality query persona returns 0 verified");
        } else {
            println!("[TEST 2249] sys_personality query failed: {}", res);
        }
    }

    // =========================================================================
    // EPOCH XLIII: Alarms, Itimers, Relative VFS & Kernel Modules (Tests 2251-2300)
    // =========================================================================

    // 2251. sys_alarm query initial remaining returns 0
    {
        let res = portix_rt::syscall::sys_alarm(0);
        if res == 0 {
            println!("[TEST 2251] sys_alarm query initial remaining returns 0 verified");
        } else {
            println!("[TEST 2251] sys_alarm initial failed: {}", res);
        }
    }

    // 2252. sys_alarm set 10 seconds returns 0
    {
        let res = portix_rt::syscall::sys_alarm(10);
        if res == 0 {
            println!("[TEST 2252] sys_alarm set 10 seconds returns 0 verified");
        } else {
            println!("[TEST 2252] sys_alarm set 10 failed: {}", res);
        }
    }

    // 2253. sys_alarm cancel and retrieve remaining > 0
    {
        let res = portix_rt::syscall::sys_alarm(0);
        if res > 0 && res <= 10 {
            println!("[TEST 2253] sys_alarm cancel and retrieve remaining verified");
        } else {
            println!("[TEST 2253] sys_alarm cancel failed: {}", res);
        }
    }

    // 2254. sys_getitimer ITIMER_REAL query
    {
        let mut it = portix_rt::syscall::ITimerVal::default();
        let res = portix_rt::syscall::sys_getitimer(0, &mut it);
        if res == 0 {
            println!("[TEST 2254] sys_getitimer ITIMER_REAL query verified");
        } else {
            println!("[TEST 2254] sys_getitimer REAL failed: {}", res);
        }
    }

    // 2255. sys_getitimer ITIMER_VIRTUAL query
    {
        let mut it = portix_rt::syscall::ITimerVal::default();
        let res = portix_rt::syscall::sys_getitimer(1, &mut it);
        if res == 0 {
            println!("[TEST 2255] sys_getitimer ITIMER_VIRTUAL query verified");
        } else {
            println!("[TEST 2255] sys_getitimer VIRTUAL failed: {}", res);
        }
    }

    // 2256. sys_getitimer ITIMER_PROF query
    {
        let mut it = portix_rt::syscall::ITimerVal::default();
        let res = portix_rt::syscall::sys_getitimer(2, &mut it);
        if res == 0 {
            println!("[TEST 2256] sys_getitimer ITIMER_PROF query verified");
        } else {
            println!("[TEST 2256] sys_getitimer PROF failed: {}", res);
        }
    }

    // 2257. sys_getitimer bad which returns -EINVAL
    {
        let mut it = portix_rt::syscall::ITimerVal::default();
        let res = portix_rt::syscall::sys_getitimer(99, &mut it);
        if res == -22 {
            println!("[TEST 2257] sys_getitimer bad which returns -EINVAL verified");
        } else {
            println!("[TEST 2257] sys_getitimer bad which failed: {}", res);
        }
    }

    // 2258. sys_getitimer null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_getitimer(0, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2258] sys_getitimer null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2258] sys_getitimer null pointer failed: {}", res);
        }
    }

    // 2259. sys_setitimer valid allocation and cancel
    {
        let new_it = portix_rt::syscall::ITimerVal::default();
        let mut old_it = portix_rt::syscall::ITimerVal::default();
        let res = portix_rt::syscall::sys_setitimer(0, &new_it, &mut old_it);
        if res == 0 {
            println!("[TEST 2259] sys_setitimer valid allocation and cancel verified");
        } else {
            println!("[TEST 2259] sys_setitimer valid failed: {}", res);
        }
    }

    // 2260. sys_setitimer bad which returns -EINVAL
    {
        let new_it = portix_rt::syscall::ITimerVal::default();
        let mut old_it = portix_rt::syscall::ITimerVal::default();
        let res = portix_rt::syscall::sys_setitimer(99, &new_it, &mut old_it);
        if res == -22 {
            println!("[TEST 2260] sys_setitimer bad which returns -EINVAL verified");
        } else {
            println!("[TEST 2260] sys_setitimer bad which failed: {}", res);
        }
    }

    // 2261. sys_setitimer with NULL new_value disarms (Linux treats it as zero) and returns the old value
    {
        let mut armado = portix_rt::syscall::ITimerVal::default();
        armado.it_value.tv_sec = 30;
        let a = portix_rt::syscall::sys_setitimer(0, &armado, core::ptr::null_mut());
        let mut old_it = portix_rt::syscall::ITimerVal::default();
        let res = portix_rt::syscall::sys_setitimer(0, core::ptr::null(), &mut old_it);
        let mut ahora = portix_rt::syscall::ITimerVal::default();
        let g = portix_rt::syscall::sys_getitimer(0, &mut ahora);
        if a == 0 && res == 0 && old_it.it_value.tv_sec >= 29 && g == 0 && ahora.it_value.tv_sec == 0 && ahora.it_value.tv_usec == 0 {
            println!("[TEST 2261] sys_setitimer NULL new_value disarms and returns the old value verified");
        } else {
            println!("[TEST 2261] sys_setitimer null pointer failed: a={} res={} old={} g={} ahora={}", a, res, old_it.it_value.tv_sec, g, ahora.it_value.tv_sec);
        }
    }

    // 2267. sys_fstatat AT_FDCWD on /etc/passwd
    {
        let mut st = portix_rt::fs::Stat::default();
        let path = b"/etc/passwd ";
        let res = portix_rt::syscall::sys_fstatat(-100, path.as_ptr(), &mut st, 0);
        if res == 0 && st.st_size > 0 {
            println!("[TEST 2267] sys_fstatat AT_FDCWD on /etc/passwd verified");
        } else {
            println!("[TEST 2267] sys_fstatat passwd failed: res={} size={}", res, st.st_size);
        }
    }

    // 2268. sys_fstatat non-existent returns -ENOENT
    {
        let mut st = portix_rt::fs::Stat::default();
        let path = b"/nonexistent_file ";
        let res = portix_rt::syscall::sys_fstatat(-100, path.as_ptr(), &mut st, 0);
        if res == -2 { // -ENOENT real
            println!("[TEST 2268] sys_fstatat non-existent returns error verified");
        } else {
            println!("[TEST 2268] sys_fstatat nonexistent failed: {}", res);
        }
    }

    // 2269. sys_fstatat bad dirfd returns -EBADF
    {
        let mut st = portix_rt::fs::Stat::default();
        let path = b"/etc/passwd ";
        let res = portix_rt::syscall::sys_fstatat(50, path.as_ptr(), &mut st, 0);
        if res == -9 {
            println!("[TEST 2269] sys_fstatat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 2269] sys_fstatat bad dirfd failed: {}", res);
        }
    }

    // 2270. sys_fstatat bad flags returns -EINVAL
    {
        let mut st = portix_rt::fs::Stat::default();
        let path = b"/etc/passwd ";
        let res = portix_rt::syscall::sys_fstatat(-100, path.as_ptr(), &mut st, 0xFF);
        if res == -22 {
            println!("[TEST 2270] sys_fstatat bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2270] sys_fstatat bad flags failed: {}", res);
        }
    }

    // 2271. sys_linkat bad olddirfd returns -EBADF
    {
        let old = b"/etc/passwd ";
        let new = b"/tmp/x ";
        let res = portix_rt::syscall::sys_linkat(50, old.as_ptr(), -100, new.as_ptr(), 0);
        if res == -9 {
            println!("[TEST 2271] sys_linkat bad olddirfd returns -EBADF verified");
        } else {
            println!("[TEST 2271] sys_linkat bad olddirfd failed: {}", res);
        }
    }

    // 2272. sys_linkat bad newdirfd returns -EBADF
    {
        let old = b"/etc/passwd ";
        let new = b"/tmp/x ";
        let res = portix_rt::syscall::sys_linkat(-100, old.as_ptr(), 50, new.as_ptr(), 0);
        if res == -9 {
            println!("[TEST 2272] sys_linkat bad newdirfd returns -EBADF verified");
        } else {
            println!("[TEST 2272] sys_linkat bad newdirfd failed: {}", res);
        }
    }

    // 2273. sys_linkat non-existent paths returns -ENOENT
    {
        let old = b"/nonexistent1 ";
        let new = b"/nonexistent2 ";
        let res = portix_rt::syscall::sys_linkat(-100, old.as_ptr(), -100, new.as_ptr(), 0);
        if res == -2 { // -ENOENT
            println!("[TEST 2273] sys_linkat non-existent paths returns error verified");
        } else {
            println!("[TEST 2273] sys_linkat nonexistent failed: {}", res);
        }
    }

    // 2274. sys_linkat bad flags returns -EINVAL
    {
        let old = b"/etc/passwd ";
        let new = b"/tmp/x ";
        let res = portix_rt::syscall::sys_linkat(-100, old.as_ptr(), -100, new.as_ptr(), 0xFF);
        if res == -22 {
            println!("[TEST 2274] sys_linkat bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2274] sys_linkat bad flags failed: {}", res);
        }
    }

    // 2275. sys_utimensat valid /etc/passwd
    {
        let path = b"/etc/passwd ";
        let res = portix_rt::syscall::sys_utimensat(-100, path.as_ptr(), core::ptr::null(), 0);
        if res == 0 {
            println!("[TEST 2275] sys_utimensat valid /etc/passwd verified");
        } else {
            println!("[TEST 2275] sys_utimensat valid failed: {}", res);
        }
    }

    // 2276. sys_utimensat non-existent returns -ENOENT
    {
        let path = b"/nonexistent_path ";
        let res = portix_rt::syscall::sys_utimensat(-100, path.as_ptr(), core::ptr::null(), 0);
        if res == -2 {
            println!("[TEST 2276] sys_utimensat non-existent returns -ENOENT verified");
        } else {
            println!("[TEST 2276] sys_utimensat nonexistent failed: {}", res);
        }
    }

    // 2277. sys_utimensat bad dirfd returns -EBADF
    {
        let path = b"/etc/passwd ";
        let res = portix_rt::syscall::sys_utimensat(50, path.as_ptr(), core::ptr::null(), 0);
        if res == -9 {
            println!("[TEST 2277] sys_utimensat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 2277] sys_utimensat bad dirfd failed: {}", res);
        }
    }

    // 2278. sys_utimensat bad flags returns -EINVAL
    {
        let path = b"/etc/passwd ";
        let res = portix_rt::syscall::sys_utimensat(-100, path.as_ptr(), core::ptr::null(), 0xFF);
        if res == -22 {
            println!("[TEST 2278] sys_utimensat bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2278] sys_utimensat bad flags failed: {}", res);
        }
    }

    // 2279. sys_readv zero iovcnt returns 0
    {
        let mut buf = [0u8; 8];
        let mut iov = portix_rt::syscall::IoVec {
            iov_base: buf.as_mut_ptr(),
            iov_len: 8,
        };
        let res = portix_rt::syscall::sys_readv(1, &mut iov, 0);
        if res == 0 {
            println!("[TEST 2279] sys_readv zero iovcnt returns 0 verified");
        } else {
            println!("[TEST 2279] sys_readv zero iovcnt failed: {}", res);
        }
    }

    // 2280. sys_readv bad fd returns -EBADF
    {
        let mut buf = [0u8; 8];
        let mut iov = portix_rt::syscall::IoVec {
            iov_base: buf.as_mut_ptr(),
            iov_len: 8,
        };
        let res = portix_rt::syscall::sys_readv(-1, &mut iov, 1);
        if res == -9 { // -EBADF
            println!("[TEST 2280] sys_readv bad fd returns error verified");
        } else {
            println!("[TEST 2280] sys_readv bad fd failed: {}", res);
        }
    }

    // 2281. sys_readv negative iovcnt returns -EINVAL
    {
        let mut buf = [0u8; 8];
        let mut iov = portix_rt::syscall::IoVec {
            iov_base: buf.as_mut_ptr(),
            iov_len: 8,
        };
        let res = portix_rt::syscall::sys_readv(1, &mut iov, -1);
        if res == -22 {
            println!("[TEST 2281] sys_readv negative iovcnt returns -EINVAL verified");
        } else {
            println!("[TEST 2281] sys_readv negative iovcnt failed: {}", res);
        }
    }

    // 2282. sys_readv excessive iovcnt returns -EINVAL
    {
        let mut buf = [0u8; 8];
        let mut iov = portix_rt::syscall::IoVec {
            iov_base: buf.as_mut_ptr(),
            iov_len: 8,
        };
        let res = portix_rt::syscall::sys_readv(1, &mut iov, 2000);
        if res == -22 {
            println!("[TEST 2282] sys_readv excessive iovcnt returns -EINVAL verified");
        } else {
            println!("[TEST 2282] sys_readv excessive iovcnt failed: {}", res);
        }
    }
}
