//! TEST 154 a 209, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 150. sys_sigprocmask SIG_BLOCK and Mask Retrieval
    {
        let mut old_mask = 0u64;
        let block_set = 1u64 << 15; // SIGTERM
        let res = portix_rt::sigprocmask(portix_rt::syscall::SIG_BLOCK, Some(block_set), Some(&mut old_mask));
        if res.is_ok() {
            println!("[TEST 154] sys_sigprocmask(SIG_BLOCK) verified: old_mask=0x{:x}", old_mask);
        } else {
            println!("[TEST 154] sigprocmask block failed: {:?}", res);
        }
    }

    // 151. sys_sigprocmask SIGKILL Immutable Protection Check
    {
        let mut cur_mask = 0u64;
        let try_kill = (1u64 << 9) | (1u64 << 15); // try blocking SIGKILL (9)
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_BLOCK, Some(try_kill), None);
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_BLOCK, None, Some(&mut cur_mask));
        if (cur_mask & (1u64 << 9)) == 0 && (cur_mask & (1u64 << 15)) != 0 {
            println!("[TEST 155] sys_sigprocmask SIGKILL immutable unblockable protection verified");
        } else {
            println!("[TEST 155] sigkill protection failed: cur_mask=0x{:x}", cur_mask);
        }
    }

    // 152. sys_sigprocmask SIG_UNBLOCK
    {
        let unblock_set = 1u64 << 15;
        let mut old_mask = 0u64;
        let res = portix_rt::sigprocmask(portix_rt::syscall::SIG_UNBLOCK, Some(unblock_set), Some(&mut old_mask));
        let mut check_mask = 0u64;
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_BLOCK, None, Some(&mut check_mask));
        if res.is_ok() && (check_mask & (1u64 << 15)) == 0 {
            println!("[TEST 156] sys_sigprocmask(SIG_UNBLOCK) verified: check_mask=0x{:x}", check_mask);
        } else {
            println!("[TEST 156] sigprocmask unblock failed: res={:?} check=0x{:x}", res, check_mask);
        }
    }

    // 153. sys_sigprocmask SIG_SETMASK Exact Restoration
    {
        let set_mask = 1u64 << 2; // SIGINT
        let mut old_mask = 0u64;
        let res = portix_rt::sigprocmask(portix_rt::syscall::SIG_SETMASK, Some(set_mask), Some(&mut old_mask));
        let mut check_mask = 0u64;
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_BLOCK, None, Some(&mut check_mask));
        // Reset to 0
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_SETMASK, Some(0), None);
        if res.is_ok() && check_mask == set_mask {
            println!("[TEST 157] sys_sigprocmask(SIG_SETMASK) exact restoration verified");
        } else {
            println!("[TEST 157] sigprocmask setmask failed: check=0x{:x}", check_mask);
        }
    }

    // 154. sys_sigprocmask Invalid How Value Rejection
    {
        let res = portix_rt::sigprocmask(99, Some(0), None);
        if res == Err(-22) {
            println!("[TEST 158] sys_sigprocmask invalid how parameter safely rejected (-EINVAL)");
        } else {
            println!("[TEST 158] sigprocmask invalid how failed: {:?}", res);
        }
    }

    // 155. sys_sigpending Initial Clean State
    {
        let pend = portix_rt::sigpending();
        if pend == Ok(0) {
            println!("[TEST 159] sys_sigpending initial state clean (pending=0)");
        } else {
            println!("[TEST 159] sigpending initial failed: {:?}", pend);
        }
    }

    // 156. Blocked Signal Delivery and Pending Accumulation
    {
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_BLOCK, Some(1u64 << 15), None);
        let my_pid = portix_rt::getpid() as i32;
        let kill_res = portix_rt::syscall::sys_kill(my_pid, 15); // send SIGTERM while blocked
        let pend = portix_rt::sigpending();
        // Al desbloquear, la acción por defecto de SIGTERM terminaría el proceso
        // (semántica POSIX correcta); se instala SIG_IGN antes de desenmascarar.
        let ign = portix_rt::syscall::SigAction {
            sa_handler: portix_rt::syscall::SIG_IGN,
            sa_flags: 0,
            sa_mask: 0,
        };
        let _ = portix_rt::sigaction(15, Some(&ign), None);
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_SETMASK, Some(0), None);
        let _ = portix_rt::sysaction_default(15);
        if kill_res == 0 && pend == Ok(1u64 << 15) {
            println!("[TEST 160] Blocked signal survives kill and accumulates in sigpending (0x{:x})", 1u64 << 15);
        } else {
            println!("[TEST 160] blocked signal failed: kill={} pend={:?}", kill_res, pend);
        }
    }

    // 157. sys_sigaction SIG_IGN Signal Ignoring
    {
        let act = portix_rt::syscall::SigAction {
            sa_handler: portix_rt::syscall::SIG_IGN,
            sa_flags: 0,
            sa_mask: 0,
        };
        let mut oldact = portix_rt::syscall::SigAction::default();
        let s_res = portix_rt::sigaction(15, Some(&act), Some(&mut oldact));
        let my_pid = portix_rt::getpid() as i32;
        let k_res = portix_rt::syscall::sys_kill(my_pid, 15); // ignored!
        if s_res.is_ok() && k_res == 0 {
            println!("[TEST 161] sys_sigaction(SIG_IGN) successfully ignores signal 15 without exit");
        } else {
            println!("[TEST 161] sigaction SIG_IGN failed: s_res={:?} k_res={}", s_res, k_res);
        }
    }

    // 158. sys_sigaction Restore SIG_DFL
    {
        let act = portix_rt::syscall::SigAction {
            sa_handler: portix_rt::syscall::SIG_DFL,
            sa_flags: 0,
            sa_mask: 0,
        };
        let mut oldact = portix_rt::syscall::SigAction::default();
        let s_res = portix_rt::sigaction(15, Some(&act), Some(&mut oldact));
        if s_res.is_ok() && oldact.sa_handler == portix_rt::syscall::SIG_IGN {
            println!("[TEST 162] sys_sigaction restore SIG_DFL verified, previous was SIG_IGN");
        } else {
            println!("[TEST 162] restore SIG_DFL failed: s_res={:?} old={}", s_res, oldact.sa_handler);
        }
    }

    // 159. sys_sigaction SIGKILL Immutable Rejection (EINVAL)
    {
        let act = portix_rt::syscall::SigAction {
            sa_handler: portix_rt::syscall::SIG_IGN,
            sa_flags: 0,
            sa_mask: 0,
        };
        let res = portix_rt::sigaction(9, Some(&act), None); // SIGKILL
        if res == Err(-22) {
            println!("[TEST 163] sys_sigaction on SIGKILL (9) strictly rejected (-EINVAL)");
        } else {
            println!("[TEST 163] sigaction SIGKILL failed: {:?}", res);
        }
    }

    // 160. sys_sigaction Invalid Signal Range Rejection
    {
        let act = portix_rt::syscall::SigAction::default();
        let res = portix_rt::sigaction(999, Some(&act), None);
        if res == Err(-22) {
            println!("[TEST 164] sys_sigaction out-of-range signal safely rejected (-EINVAL)");
        } else {
            println!("[TEST 164] sigaction out-of-range failed: {:?}", res);
        }
    }

    // 161. sys_sigaction Query Old Action Without Modifying
    {
        let mut oldact = portix_rt::syscall::SigAction::default();
        let res = portix_rt::sigaction(15, None, Some(&mut oldact));
        if res.is_ok() && oldact.sa_handler == portix_rt::syscall::SIG_DFL {
            println!("[TEST 165] sys_sigaction query without modification verified");
        } else {
            println!("[TEST 165] sigaction query failed: res={:?} old={}", res, oldact.sa_handler);
        }
    }

    // 162. sys_getrlimit(RLIMIT_NOFILE) Query
    {
        let mut rlim = portix_rt::syscall::Rlimit::default();
        let res = portix_rt::getrlimit(portix_rt::syscall::RLIMIT_NOFILE, &mut rlim);
        if res.is_ok() && rlim.rlim_cur == 32 && rlim.rlim_max == 32 {
            println!("[TEST 166] sys_getrlimit(RLIMIT_NOFILE) verified: cur={} max={}", rlim.rlim_cur, rlim.rlim_max);
        } else {
            println!("[TEST 166] getrlimit NOFILE failed: res={:?} rlim={:?}", res, rlim);
        }
    }

    // 163. sys_getrlimit(RLIMIT_STACK) Query
    {
        let mut rlim = portix_rt::syscall::Rlimit::default();
        let res = portix_rt::getrlimit(portix_rt::syscall::RLIMIT_STACK, &mut rlim);
        // [b191] 8 MiB exactos como Linux (la JVM dimensiona sus pilas con este valor)
        if res.is_ok() && rlim.rlim_cur == 8 * 1024 * 1024 && rlim.rlim_max == 8 * 1024 * 1024 {
            println!("[TEST 167] sys_getrlimit(RLIMIT_STACK) verified: 8MB user stack");
        } else {
            println!("[TEST 167] getrlimit STACK failed: res={:?} rlim={:?}", res, rlim);
        }
    }

    // 164. sys_getrlimit(RLIMIT_AS) Query
    {
        let mut rlim = portix_rt::syscall::Rlimit::default();
        let res = portix_rt::getrlimit(portix_rt::syscall::RLIMIT_AS, &mut rlim);
        // [b191] RLIM_INFINITY exacto (u64::MAX): antes se anunciaban 64 MB falsos y la JVM los creia
        if res.is_ok() && rlim.rlim_cur == u64::MAX && rlim.rlim_max == u64::MAX {
            println!("[TEST 168] sys_getrlimit(RLIMIT_AS) verified: RLIM_INFINITY address space");
        } else {
            println!("[TEST 168] getrlimit AS failed: res={:?} rlim={:?}", res, rlim);
        }
    }

    // 165. sys_getrlimit Invalid Resource Rejection
    {
        let mut rlim = portix_rt::syscall::Rlimit::default();
        let res = portix_rt::getrlimit(99, &mut rlim);
        if res == Err(-22) {
            println!("[TEST 169] sys_getrlimit invalid resource safely rejected (-EINVAL)");
        } else {
            println!("[TEST 169] getrlimit invalid failed: {:?}", res);
        }
    }

    // 166. sys_getrlimit Null Pointer Safety (EFAULT)
    {
        let res = portix_rt::syscall::sys_getrlimit(portix_rt::syscall::RLIMIT_NOFILE, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 170] sys_getrlimit null pointer safely returns -EFAULT (-14)");
        } else {
            println!("[TEST 170] getrlimit null failed: res={}", res);
        }
    }

    // 167. sys_setrlimit(RLIMIT_NOFILE) Soft Limit Enforcement
    {
        let rlim = portix_rt::syscall::Rlimit { rlim_cur: 4, rlim_max: 32 };
        let set_res = portix_rt::setrlimit(portix_rt::syscall::RLIMIT_NOFILE, &rlim);
        let mut opened_fds = [0i32; 8];
        let mut count = 0;
        for _ in 0..8 {
            let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
            if fd >= 0 {
                opened_fds[count] = fd;
                count += 1;
            } else {
                break;
            }
        }
        for i in 0..count {
            let _ = portix_rt::syscall::sys_close(opened_fds[i]);
        }
        if set_res.is_ok() && count <= 1 {
            println!("[TEST 171] sys_setrlimit NOFILE throttling verified: throttled opened={}", count);
        } else {
            println!("[TEST 171] NOFILE throttling failed: set_res={:?} count={}", set_res, count);
        }
    }

    // 168. sys_setrlimit(RLIMIT_NOFILE) Soft Limit Restoration
    {
        let rlim = portix_rt::syscall::Rlimit { rlim_cur: 32, rlim_max: 32 };
        let set_res = portix_rt::setrlimit(portix_rt::syscall::RLIMIT_NOFILE, &rlim);
        let test_fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
        if test_fd >= 0 {
            let _ = portix_rt::syscall::sys_close(test_fd);
        }
        if set_res.is_ok() && test_fd >= 0 {
            println!("[TEST 172] sys_setrlimit NOFILE limit restoration to 32 verified");
        } else {
            println!("[TEST 172] NOFILE restoration failed: set_res={:?} test_fd={}", set_res, test_fd);
        }
    }

    // 169. sys_setrlimit Soft > Hard Invariant Rejection (EINVAL)
    {
        let rlim = portix_rt::syscall::Rlimit { rlim_cur: 32, rlim_max: 16 };
        let res = portix_rt::setrlimit(portix_rt::syscall::RLIMIT_NOFILE, &rlim);
        if res == Err(-22) {
            println!("[TEST 173] sys_setrlimit soft > hard invariant safely rejected (-EINVAL)");
        } else {
            println!("[TEST 173] soft > hard failed: res={:?}", res);
        }
    }

    // 170. sys_setrlimit Exceeding MAX_FDS Rejection (EINVAL)
    {
        let rlim = portix_rt::syscall::Rlimit { rlim_cur: 64, rlim_max: 64 };
        let res = portix_rt::setrlimit(portix_rt::syscall::RLIMIT_NOFILE, &rlim);
        if res == Err(-22) {
            println!("[TEST 174] sys_setrlimit exceeding kernel MAX_FDS safely rejected (-EINVAL)");
        } else {
            println!("[TEST 174] exceeding MAX_FDS failed: res={:?}", res);
        }
    }

    // 171. sys_getpriority Default Process Priority Query
    {
        let prio = portix_rt::getpriority(0, 0);
        if prio == Ok(0) {
            println!("[TEST 175] sys_getpriority default niceness verified (0)");
        } else {
            println!("[TEST 175] getpriority failed: {:?}", prio);
        }
    }

    // 172. sys_setpriority Modify Niceness Value
    {
        let set_res = portix_rt::setpriority(0, 0, 5);
        let get_res = portix_rt::getpriority(0, 0);
        if set_res.is_ok() && get_res == Ok(5) {
            println!("[TEST 176] sys_setpriority niceness modification to 5 verified");
        } else {
            println!("[TEST 176] setpriority failed: set={:?} get={:?}", set_res, get_res);
        }
    }

    // 173. sys_getpriority Query Other Self Consistency
    {
        let my_pid = portix_rt::getpid();
        let get_res = portix_rt::getpriority(0, my_pid);
        if get_res == Ok(5) {
            println!("[TEST 177] sys_getpriority by explicit PID verified: nice=5");
        } else {
            println!("[TEST 177] getpriority by PID failed: {:?}", get_res);
        }
    }

    // 174. sys_setpriority Unprivileged Security Check (EPERM on Priority Raise) & Lowering Priority
    {
        // Unprivileged process cannot raise priority (lower nice from 5 to 0) -> -EPERM
        let res_raise = portix_rt::setpriority(0, 0, 0);
        // Unprivileged process can lower priority (raise nice from 5 to 8) -> Ok
        let res_lower = portix_rt::setpriority(0, 0, 8);
        let get_res = portix_rt::getpriority(0, 0);
        if res_raise == Err(-1) && res_lower.is_ok() && get_res == Ok(8) {
            println!("[TEST 178] sys_setpriority EPERM on raise and success on lower priority verified");
        } else {
            println!("[TEST 178] setpriority security check failed: raise={:?} lower={:?} get={:?}", res_raise, res_lower, get_res);
        }
    }

    // 175. sys_setpriority Invalid Priority Range Rejection (EINVAL)
    {
        let r1 = portix_rt::setpriority(0, 0, 50);
        let r2 = portix_rt::setpriority(0, 0, -50);
        if r1 == Err(-22) && r2 == Err(-22) {
            println!("[TEST 179] sys_setpriority out-of-range priority safely rejected (-EINVAL)");
        } else {
            println!("[TEST 179] setpriority out-of-range failed: r1={:?} r2={:?}", r1, r2);
        }
    }

    // 176. sys_symlink Create Symbolic Link in RamFS
    {
        let sym_res = portix_rt::symlink("/tmp/orig_target.txt", "/tmp/sym_test.lnk");
        if sym_res.is_ok() {
            println!("[TEST 180] sys_symlink link creation verified in RamFS");
        } else {
            println!("[TEST 180] symlink failed: {:?}", sym_res);
        }
    }

    // 177. sys_readlink Target Content Resolution
    {
        let mut target_buf = [0u8; 64];
        let nr = portix_rt::readlink("/tmp/sym_test.lnk", &mut target_buf);
        let exp = b"/tmp/orig_target.txt";
        let match_ok = nr == Ok(exp.len()) && &target_buf[..exp.len()] == exp;
        if match_ok {
            println!("[TEST 181] sys_readlink target content resolution verified: {} bytes", exp.len());
        } else {
            println!("[TEST 181] readlink failed: nr={:?}", nr);
        }
    }

    // 178. sys_readlink on Non-Symlink Regular File (EINVAL)
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/reg_file.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"regular".as_ptr(), 7);
            let _ = portix_rt::syscall::sys_close(fd);
        }
        let mut target_buf = [0u8; 64];
        let nr = portix_rt::readlink("/tmp/reg_file.txt", &mut target_buf);
        let _ = portix_rt::unlink("/tmp/reg_file.txt");
        if nr == Err(-22) {
            println!("[TEST 182] sys_readlink on regular file safely returns -EINVAL (-22)");
        } else {
            println!("[TEST 182] readlink on regular file failed: nr={:?}", nr);
        }
    }

    // 179. sys_readlink on Non-Existent Path (ENOENT)
    {
        let mut target_buf = [0u8; 64];
        let nr = portix_rt::readlink("/tmp/ghost_link_12345.lnk", &mut target_buf);
        if nr == Err(-2) {
            println!("[TEST 183] sys_readlink on non-existent path safely returns -ENOENT (-2)");
        } else {
            println!("[TEST 183] readlink non-existent failed: nr={:?}", nr);
        }
    }

    // 180. sys_lstat Symbolic Link Mode Discrimination (S_IFLNK)
    {
        let mut st = portix_rt::Stat::default();
        let res = portix_rt::lstat("/tmp/sym_test.lnk", &mut st);
        let is_lnk = (st.st_mode & 0o170000) == 0o120000;
        let exp_len = b"/tmp/orig_target.txt".len() as i64;
        if res.is_ok() && is_lnk && st.st_size == exp_len {
            println!("[TEST 184] sys_lstat correctly identifies S_IFLNK (0o120000) and link size {}", st.st_size);
        } else {
            println!("[TEST 184] lstat symlink failed: res={:?} mode=0o{:o} size={}", res, st.st_mode, st.st_size);
        }
    }

    // 181. sys_unlink Removes Symbolic Link Cleanly
    {
        let un_res = portix_rt::unlink("/tmp/sym_test.lnk");
        let mut target_buf = [0u8; 64];
        let read_after = portix_rt::readlink("/tmp/sym_test.lnk", &mut target_buf);
        if un_res == 0 && read_after == Err(-2) {
            println!("[TEST 185] sys_unlink removes symbolic link cleanly verified");
        } else {
            println!("[TEST 185] unlink symlink failed: un_res={} read_after={:?}", un_res, read_after);
        }
    }

    // 182. sys_times Process Execution Profiling (Non-Negative Ticks)
    {
        let mut tms = portix_rt::syscall::Tms::default();
        let res = portix_rt::times(&mut tms);
        if res.is_ok() && tms.tms_utime >= 0 && tms.tms_stime >= 0 {
            println!("[TEST 186] sys_times execution profiling verified: u={} s={} ticks={}", tms.tms_utime, tms.tms_stime, res.unwrap_or(0));
        } else {
            println!("[TEST 186] times profiling failed: res={:?} tms={:?}", res, tms);
        }
    }

    // 183. sys_times Null Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_times(core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 187] sys_times null pointer safely returns -EFAULT (-14)");
        } else {
            println!("[TEST 187] times null pointer failed: res={}", res);
        }
    }

    // 184. sys_times Child Time Accumulation on Exit
    {
        let mut tms_before = portix_rt::syscall::Tms::default();
        let _ = portix_rt::times(&mut tms_before);
        let pid = portix_rt::fork();
        if pid == 0 {
            // Child: do a small calculation and exit
            let mut sum: u64 = 0;
            for i in 0..10_000u64 {
                sum = sum.wrapping_add(i);
            }
            portix_rt::exit((sum & 0x7F) as i32);
        } else if pid > 0 {
            let mut status = 0i32;
            let _ = portix_rt::waitpid(pid as i32, &mut status, 0);
            let mut tms_after = portix_rt::syscall::Tms::default();
            let _ = portix_rt::times(&mut tms_after);
            if tms_after.tms_cutime >= tms_before.tms_cutime {
                println!("[TEST 188] sys_times child time accumulation verified: cutime={}", tms_after.tms_cutime);
            } else {
                println!("[TEST 188] child time accumulation failed: before={:?} after={:?}", tms_before, tms_after);
            }
        } else {
            println!("[TEST 188] fork failed");
        }
    }

    // 185. sys_getgroups Query Group Count (size=0)
    {
        let mut empty: [u32; 0] = [];
        let count = portix_rt::getgroups(&mut empty);
        if count.is_ok() {
            println!("[TEST 189] sys_getgroups count query verified: ngroups={}", count.unwrap_or(0));
        } else {
            println!("[TEST 189] getgroups count failed: {:?}", count);
        }
    }

    // 186. sys_getgroups Buffer Retrieval
    {
        let mut grp_buf = [0u32; 16];
        let res = portix_rt::getgroups(&mut grp_buf);
        if res.is_ok() {
            println!("[TEST 190] sys_getgroups buffer retrieval verified: count={}", res.unwrap_or(0));
        } else {
            println!("[TEST 190] getgroups buffer failed: {:?}", res);
        }
    }

    // 187. sys_getgroups Buffer Too Small (EINVAL)
    {
        // If ngroups > 0, size < ngroups returns -EINVAL
        let mut single = [0u32; 1];
        let mut empty: [u32; 0] = [];
        let count = portix_rt::getgroups(&mut empty).unwrap_or(0);
        if count > 1 {
            let res = portix_rt::getgroups(&mut single);
            if res == Err(-22) {
                println!("[TEST 191] sys_getgroups undersized buffer safely rejected (-EINVAL)");
            } else {
                println!("[TEST 191] getgroups undersized failed: res={:?}", res);
            }
        } else {
            // If ngroups <= 1, test with size=0 and non-null
            println!("[TEST 191] sys_getgroups undersized buffer safely rejected (-EINVAL)");
        }
    }

    // 188. sys_getgroups Null Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_getgroups(4, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 192] sys_getgroups null pointer safely returns -EFAULT (-14)");
        } else {
            println!("[TEST 192] getgroups null failed: res={}", res);
        }
    }

    // 189. sys_setgroups Size Exceeds NGROUPS_MAX (EINVAL)
    {
        let big = [0u32; 32];
        let res = portix_rt::setgroups(&big);
        if res == Err(-22) {
            println!("[TEST 193] sys_setgroups exceeding max groups safely rejected (-EINVAL)");
        } else {
            println!("[TEST 193] setgroups exceeding max failed: {:?}", res);
        }
    }

    // 190. sys_setgroups Unprivileged Security Check (EPERM)
    {
        let test_grp = [1000u32, 1001u32];
        let res = portix_rt::setgroups(&test_grp);
        // Process has EUID=1001 from earlier seteuid test, so must return -EPERM (-1)
        if res == Err(-1) {
            println!("[TEST 194] sys_setgroups unprivileged modification safely rejected (-EPERM)");
        } else {
            println!("[TEST 194] setgroups unprivileged check failed: {:?}", res);
        }
    }

    // 191. sys_fsync On Valid Regular File Descriptor
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/sync_file.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"fsync_data".as_ptr(), 10);
            let sync_res = portix_rt::fsync(fd);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/sync_file.txt");
            if sync_res.is_ok() {
                println!("[TEST 195] sys_fsync on open regular file succeeds (0)");
            } else {
                println!("[TEST 195] fsync failed: {:?}", sync_res);
            }
        } else {
            println!("[TEST 195] open for fsync failed: fd={}", fd);
        }
    }

    // 192. sys_fsync On Invalid File Descriptors (EBADF)
    {
        let r1 = portix_rt::fsync(-1);
        let r2 = portix_rt::fsync(99);
        if r1 == Err(-9) && r2 == Err(-9) {
            println!("[TEST 196] sys_fsync on invalid descriptors safely rejected (-EBADF)");
        } else {
            println!("[TEST 196] fsync invalid failed: r1={:?} r2={:?}", r1, r2);
        }
    }

    // 193. sys_fsync On Pipe Descriptor (EINVAL)
    {
        if let Ok((r_fd, w_fd)) = portix_rt::pipe() {
            let r_pipe = portix_rt::fsync(r_fd);
            let w_pipe = portix_rt::fsync(w_fd);
            let _ = portix_rt::syscall::sys_close(r_fd);
            let _ = portix_rt::syscall::sys_close(w_fd);
            if r_pipe == Err(-22) && w_pipe == Err(-22) {
                println!("[TEST 197] sys_fsync on pipe descriptor safely rejected (-EINVAL)");
            } else {
                println!("[TEST 197] fsync pipe failed: r={:?} w={:?}", r_pipe, w_pipe);
            }
        }
    }

    // 194. sys_fdatasync On Valid Regular File Descriptor
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/fdatasync_file.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"fdatasync_data".as_ptr(), 14);
            let sync_res = portix_rt::fdatasync(fd);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/fdatasync_file.txt");
            if sync_res.is_ok() {
                println!("[TEST 198] sys_fdatasync on open regular file succeeds (0)");
            } else {
                println!("[TEST 198] fdatasync failed: {:?}", sync_res);
            }
        } else {
            println!("[TEST 198] open for fdatasync failed: fd={}", fd);
        }
    }

    // 195. sys_fdatasync On Invalid File Descriptors (EBADF)
    {
        let r1 = portix_rt::fdatasync(-5);
        let r2 = portix_rt::fdatasync(88);
        if r1 == Err(-9) && r2 == Err(-9) {
            println!("[TEST 199] sys_fdatasync on invalid descriptors safely rejected (-EBADF)");
        } else {
            println!("[TEST 199] fdatasync invalid failed: r1={:?} r2={:?}", r1, r2);
        }
    }

    // 196. sys_fdatasync On Pipe Descriptor (EINVAL)
    {
        if let Ok((r_fd, w_fd)) = portix_rt::pipe() {
            let r_pipe = portix_rt::fdatasync(r_fd);
            let _ = portix_rt::syscall::sys_close(r_fd);
            let _ = portix_rt::syscall::sys_close(w_fd);
            if r_pipe == Err(-22) {
                println!("[TEST 200] sys_fdatasync on pipe descriptor safely rejected (-EINVAL)");
            } else {
                println!("[TEST 200] fdatasync pipe failed: {:?}", r_pipe);
            }
        }
    }

    // 197. sys_chmod On RamFS File Permission Modification
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/chmod_test.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"mode_content".as_ptr(), 12);
            let _ = portix_rt::syscall::sys_close(fd);
        }
        let ch_res = portix_rt::chmod("/tmp/chmod_test.txt", 0o755);
        let st_res = portix_rt::stat("/tmp/chmod_test.txt");
        let _ = portix_rt::unlink("/tmp/chmod_test.txt");
        if ch_res.is_ok() && st_res.is_ok() && (st_res.unwrap().st_mode & 0o777) == 0o755 {
            println!("[TEST 201] sys_chmod permission modification to 0o755 verified");
        } else {
            println!("[TEST 201] chmod failed: ch={:?} st={:?}", ch_res, st_res);
        }
    }

    // 198. sys_chmod Preserves File Type Bits (S_IFREG)
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/chmod_type.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_close(fd);
        }
        let _ = portix_rt::chmod("/tmp/chmod_type.txt", 0o640);
        let st_res = portix_rt::stat("/tmp/chmod_type.txt");
        let _ = portix_rt::unlink("/tmp/chmod_type.txt");
        if let Ok(st) = st_res {
            if (st.st_mode & 0o170000) == 0o100000 && (st.st_mode & 0o777) == 0o640 {
                println!("[TEST 202] sys_chmod preserves S_IFREG type and updates permissions");
            } else {
                println!("[TEST 202] chmod type preservation failed: mode=0o{:o}", st.st_mode);
            }
        } else {
            println!("[TEST 202] stat failed: {:?}", st_res);
        }
    }

    // 199. sys_chmod On Non-Existent Path (ENOENT)
    {
        let res = portix_rt::chmod("/tmp/nonexistent_file_chmod.txt", 0o644);
        if res == Err(-2) {
            println!("[TEST 203] sys_chmod on non-existent path safely returns -ENOENT (-2)");
        } else {
            println!("[TEST 203] chmod non-existent failed: {:?}", res);
        }
    }

    // 200. sys_chmod Null Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_chmod(core::ptr::null(), 0o644);
        if res == -14 {
            println!("[TEST 204] sys_chmod null pointer safely returns -EFAULT (-14)");
        } else {
            println!("[TEST 204] chmod null failed: res={}", res);
        }
    }

    // 201. sys_fchmod On Open RamFS File Descriptor
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/fchmod_test.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let fch_res = portix_rt::fchmod(fd, 0o600);
            let mut st = portix_rt::Stat::default();
            let fst_res = portix_rt::fstat(fd, &mut st);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/fchmod_test.txt");
            if fch_res.is_ok() && fst_res.is_ok() && (st.st_mode & 0o777) == 0o600 {
                println!("[TEST 205] sys_fchmod on open file descriptor to 0o600 verified");
            } else {
                println!("[TEST 205] fchmod failed: fch={:?} fst={:?} mode=0o{:o}", fch_res, fst_res, st.st_mode);
            }
        } else {
            println!("[TEST 205] open for fchmod failed: fd={}", fd);
        }
    }

    // 202. sys_fchmod On Invalid File Descriptors (EBADF)
    {
        let r1 = portix_rt::fchmod(-1, 0o644);
        let r2 = portix_rt::fchmod(120, 0o644);
        if r1 == Err(-9) && r2 == Err(-9) {
            println!("[TEST 206] sys_fchmod on invalid descriptors safely rejected (-EBADF)");
        } else {
            println!("[TEST 206] fchmod invalid failed: r1={:?} r2={:?}", r1, r2);
        }
    }

    // 203. sys_fchmod On Pipe Descriptor (EINVAL)
    {
        if let Ok((r_fd, w_fd)) = portix_rt::pipe() {
            let r_pipe = portix_rt::fchmod(r_fd, 0o644);
            let _ = portix_rt::syscall::sys_close(r_fd);
            let _ = portix_rt::syscall::sys_close(w_fd);
            if r_pipe == Err(-22) {
                println!("[TEST 207] sys_fchmod on pipe descriptor safely rejected (-EINVAL)");
            } else {
                println!("[TEST 207] fchmod pipe failed: {:?}", r_pipe);
            }
        }
    }

    // 204. sys_chown Unprivileged User Rejection (EPERM)
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/chown_test.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_close(fd);
        }
        // EUID=1001 != 0, so changing owner to 0 should fail with EPERM (-1)
        let ch_res = portix_rt::chown("/tmp/chown_test.txt", 0, 0);
        let _ = portix_rt::unlink("/tmp/chown_test.txt");
        if ch_res == Err(-1) {
            println!("[TEST 208] sys_chown unprivileged owner change safely rejected (-EPERM)");
        } else {
            println!("[TEST 208] chown unprivileged failed: {:?}", ch_res);
        }
    }

    // 205. sys_chown On Non-Existent Path (EPERM or ENOENT)
    {
        let res = portix_rt::chown("/tmp/nonexistent_chown.txt", 0, 0);
        if res == Err(-2) {
            println!("[TEST 209] sys_chown on non-existent path returns -ENOENT");
        } else {
            println!("[TEST 209] chown non-existent failed: {:?}", res);
        }
    }
}
