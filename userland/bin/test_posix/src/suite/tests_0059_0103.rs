//! TEST 59 a 103, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 55. Open Directory with Write/Create Intent Rejection (EISDIR)
    {
        let res = portix_rt::syscall::sys_open(b"/tmp\0".as_ptr(), 0x0041); // O_WRONLY | O_CREAT
        if res < 0 {
            println!("[TEST 59] Directory open for write safely rejected: res={}", res);
        } else {
            let _ = portix_rt::syscall::sys_close(res as i32);
            println!("[TEST 59] Directory open for write failed: unexpectedly returned fd {}", res);
        }
    }

    // 56. Open Non-Existent RamFS File in O_RDONLY (ENOENT)
    {
        let res = portix_rt::syscall::sys_open(b"/tmp/never_exist_posix_99.txt\0".as_ptr(), 0);
        let mut st = [0u8; 128];
        let st_res = portix_rt::syscall::sys_stat(b"/tmp/never_exist_posix_99.txt\0".as_ptr(), st.as_mut_ptr());
        if res == -2 && st_res == -2 { // -ENOENT exacto
            println!("[TEST 60] O_RDONLY non-existent file cleanly rejected with ENOENT: res={} stat={}", res, st_res);
        } else {
            if res >= 0 { let _ = portix_rt::syscall::sys_close(res as i32); }
            println!("[TEST 60] O_RDONLY non-existent file failed: res={} stat={}", res, st_res);
        }
    }

    // 57. sys_unlink on Directory Rejection (EISDIR)
    {
        let res = portix_rt::syscall::sys_unlink(b"/tmp\0".as_ptr());
        if res < 0 {
            println!("[TEST 61] sys_unlink on directory safely rejected: res={}", res);
        } else {
            println!("[TEST 61] sys_unlink on directory failed: returned {}", res);
        }
    }

    // 58. Full O_APPEND Sequential Append Verification
    {
        let path = b"/tmp/test_append_seq.txt\0";
        let fd1 = portix_rt::syscall::sys_open(path.as_ptr(), 0x0241) as i32; // O_CREAT | O_WRONLY | O_TRUNC
        if fd1 >= 0 {
            let _ = portix_rt::syscall::sys_write(fd1, b"PART1;".as_ptr(), 6);
            let _ = portix_rt::syscall::sys_close(fd1);
            let fd2 = portix_rt::syscall::sys_open(path.as_ptr(), 0x0401) as i32; // O_WRONLY | O_APPEND
            if fd2 >= 0 {
                let _ = portix_rt::syscall::sys_write(fd2, b"PART2;".as_ptr(), 6);
                let _ = portix_rt::syscall::sys_close(fd2);
                let fd3 = portix_rt::syscall::sys_open(path.as_ptr(), 0) as i32; // O_RDONLY
                if fd3 >= 0 {
                    let mut read_buf = [0u8; 32];
                    let n = portix_rt::syscall::sys_read(fd3, read_buf.as_mut_ptr(), 32);
                    let _ = portix_rt::syscall::sys_close(fd3);
                    let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
                    if n == 12 && &read_buf[..12] == b"PART1;PART2;" {
                        println!("[TEST 62] O_APPEND sequential write verified: 'PART1;PART2;' 12 bytes");
                    } else {
                        println!("[TEST 62] O_APPEND sequential write failed: n={}", n);
                    }
                } else {
                    println!("[TEST 62] open fd3 failed");
                }
            } else {
                println!("[TEST 62] open fd2 failed");
            }
        } else {
            println!("[TEST 62] open fd1 failed");
        }
    }

    // 59. sys_read on Invalid / Closed Descriptors (EBADF)
    {
        let mut buf = [0u8; 16];
        let r1 = portix_rt::syscall::sys_read(-1, buf.as_mut_ptr(), 16);
        let r2 = portix_rt::syscall::sys_read(99, buf.as_mut_ptr(), 16);
        if r1 < 0 && r2 < 0 {
            println!("[TEST 63] sys_read on invalid/closed FD safely rejected: r1={} r2={}", r1, r2);
        } else {
            println!("[TEST 63] sys_read invalid FD failed: r1={} r2={}", r1, r2);
        }
    }

    // 60. sys_write on Invalid / Closed Descriptors (EBADF)
    {
        let buf = [0x55u8; 16];
        let w1 = portix_rt::syscall::sys_write(-1, buf.as_ptr(), 16);
        let w2 = portix_rt::syscall::sys_write(99, buf.as_ptr(), 16);
        if w1 < 0 && w2 < 0 {
            println!("[TEST 64] sys_write on invalid/closed FD safely rejected: w1={} w2={}", w1, w2);
        } else {
            println!("[TEST 64] sys_write invalid FD failed: w1={} w2={}", w1, w2);
        }
    }

    // 61. Multi-Segment Pipe Buffering and Stream Drain
    {
        let mut p = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            let chunk_a = [b'X'; 32];
            let chunk_b = [b'Y'; 32];
            let w_a = portix_rt::syscall::sys_write(p[1], chunk_a.as_ptr(), 32);
            let w_b = portix_rt::syscall::sys_write(p[1], chunk_b.as_ptr(), 32);
            let mut r_buf = [0u8; 64];
            let r_a = portix_rt::syscall::sys_read(p[0], r_buf.as_mut_ptr(), 32);
            let r_b = portix_rt::syscall::sys_read(p[0], r_buf[32..].as_mut_ptr(), 32);
            let _ = portix_rt::syscall::sys_close(p[0]);
            let _ = portix_rt::syscall::sys_close(p[1]);
            let match_a = &r_buf[..32] == &chunk_a[..];
            let match_b = &r_buf[32..64] == &chunk_b[..];
            if w_a == 32 && w_b == 32 && r_a == 32 && r_b == 32 && match_a && match_b {
                println!("[TEST 65] Pipe multi-segment buffering and stream drain verified: 64 bytes");
            } else {
                println!("[TEST 65] Pipe multi-segment failed: w_a={} w_b={} r_a={} r_b={}", w_a, w_b, r_a, r_b);
            }
        } else {
            println!("[TEST 65] sys_pipe failed");
        }
    }

    // 62. Userland Heap Expansion via sys_brk and Memory Integrity
    {
        let cur_brk = portix_rt::syscall::sys_brk(0) as usize;
        let expand_target = cur_brk + 4096;
        let new_brk = portix_rt::syscall::sys_brk(expand_target) as usize;
        if new_brk >= expand_target {
            unsafe {
                let test_ptr = cur_brk as *mut u64;
                core::ptr::write_volatile(test_ptr, 0xCAFE_BABE_DEAD_BEEFu64);
                let read_val = core::ptr::read_volatile(test_ptr);
                let shrink_brk = portix_rt::syscall::sys_brk(cur_brk) as usize;
                if read_val == 0xCAFE_BABE_DEAD_BEEFu64 && shrink_brk == cur_brk {
                    println!("[TEST 66] sys_brk page mapping expansion and memory integrity verified");
                } else {
                    println!("[TEST 66] sys_brk test failed: read_val={:#x} shrink={:#x}", read_val, shrink_brk);
                }
            }
        } else {
            println!("[TEST 66] sys_brk expand failed: cur={:#x} new={:#x}", cur_brk, new_brk);
        }
    }

    // 63. sys_dup File Descriptor Duplication Semantics
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let dup_fd = portix_rt::syscall::sys_dup(fd) as i32;
            if dup_fd >= 0 && dup_fd != fd {
                let _ = portix_rt::syscall::sys_close(fd);
                let _ = portix_rt::syscall::sys_close(dup_fd);
                println!("[TEST 67] sys_dup descriptor duplication verified: fd {} -> dup_fd {}", fd, dup_fd);
            } else {
                let _ = portix_rt::syscall::sys_close(fd);
                println!("[TEST 67] sys_dup failed: fd={} dup_fd={}", fd, dup_fd);
            }
        } else {
            println!("[TEST 67] open /dev/null failed");
        }
    }

    // 64. sys_dup Error on Invalid Descriptors (EBADF)
    {
        let r1 = portix_rt::syscall::sys_dup(-1);
        let r2 = portix_rt::syscall::sys_dup(99);
        if r1 == -9 && r2 == -9 { // -EBADF
            println!("[TEST 68] sys_dup EBADF error handling verified: -1 and 99 rejected");
        } else {
            println!("[TEST 68] sys_dup EBADF failed: r1={} r2={}", r1, r2);
        }
    }

    // 65. sys_mmap Anonymous Memory Allocation & Write/Read Integrity
    {
        let mmap_addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22) as usize;
        if mmap_addr >= 0x3000_0000_0000 {
            unsafe {
                let ptr = mmap_addr as *mut u64;
                core::ptr::write_volatile(ptr, 0x1234_5678_9ABC_DEF0u64);
                let val = core::ptr::read_volatile(ptr);
                if val == 0x1234_5678_9ABC_DEF0u64 {
                    println!("[TEST 69] sys_mmap anonymous memory page allocated and verified: addr={:#x}", mmap_addr);
                } else {
                    println!("[TEST 69] sys_mmap memory read mismatch: val={:#x}", val);
                }
            }
        } else {
            println!("[TEST 69] sys_mmap failed: addr={:#x}", mmap_addr);
        }
    }

    // 66. sys_munmap Memory Page Deallocation
    {
        let mmap_addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22) as usize;
        if mmap_addr >= 0x3000_0000_0000 {
            let unmap_res = portix_rt::syscall::sys_munmap(mmap_addr, 4096);
            if unmap_res == 0 {
                println!("[TEST 70] sys_munmap deallocation verified: addr={:#x}", mmap_addr);
            } else {
                println!("[TEST 70] sys_munmap failed: res={}", unmap_res);
            }
        } else {
            println!("[TEST 70] sys_mmap failed");
        }
    }

    // 67. sys_munmap Error on Invalid/Unaligned Parameters (EINVAL)
    {
        let r1 = portix_rt::syscall::sys_munmap(0, 4096);
        let r2 = portix_rt::syscall::sys_munmap(0x3000_0000_0123, 4096); // Unaligned
        let r3 = portix_rt::syscall::sys_munmap(0x3000_0000_0000, 0); // Zero length
        if r1 == -22 && r2 == -22 && r3 == -22 { // -EINVAL en los tres
            println!("[TEST 71] sys_munmap invalid parameter rejection verified: r1={} r2={} r3={}", r1, r2, r3);
        } else {
            println!("[TEST 71] sys_munmap invalid parameter failed: r1={} r2={} r3={}", r1, r2, r3);
        }
    }

    // 68. Multiple sys_mmap Non-Overlapping Consecutive Pages
    {
        let a1 = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22) as usize;
        let a2 = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22) as usize;
        if a1 >= 0x3000_0000_0000 && a2 == a1 + 4096 {
            let _ = portix_rt::syscall::sys_munmap(a1, 4096);
            let _ = portix_rt::syscall::sys_munmap(a2, 4096);
            println!("[TEST 72] Consecutive sys_mmap non-overlapping pages verified: a1={:#x} a2={:#x}", a1, a2);
        } else {
            println!("[TEST 72] Consecutive sys_mmap failed: a1={:#x} a2={:#x}", a1, a2);
        }
    }

    // 69. sys_kill(pid, 0) on Non-Existent Process (ESRCH)
    {
        let res = portix_rt::syscall::sys_kill(99999, 0);
        if res < 0 {
            println!("[TEST 73] kill(99999, 0) non-existent PID correctly returns -1 (ESRCH)");
        } else {
            println!("[TEST 73] kill(99999, 0) failed: returned {}", res);
        }
    }

    // 70. sys_kill Invalid Signal Rejection (EINVAL)
    {
        let my_pid = portix_rt::getpid() as i32;
        let r1 = portix_rt::syscall::sys_kill(my_pid, -1);
        let r2 = portix_rt::syscall::sys_kill(my_pid, 999);
        if r1 < 0 && r2 < 0 {
            println!("[TEST 74] sys_kill invalid signal numbers safely rejected: r1={} r2={}", r1, r2);
        } else {
            println!("[TEST 74] sys_kill invalid signal failed: r1={} r2={}", r1, r2);
        }
    }

    // 71. Bidirectional Parent-Child Inter-Process Communication
    {
        let mut p_p2c = [0i32; 2];
        let mut p_c2p = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p_p2c.as_mut_ptr()) == 0 && portix_rt::syscall::sys_pipe(p_c2p.as_mut_ptr()) == 0 {
            let pid = portix_rt::fork();
            if pid == 0 {
                // Child: closes unused endpoints
                let _ = portix_rt::syscall::sys_close(p_p2c[1]);
                let _ = portix_rt::syscall::sys_close(p_c2p[0]);
                let mut buf = [0u8; 16];
                let _ = portix_rt::syscall::sys_read(p_p2c[0], buf.as_mut_ptr(), 16);
                let _ = portix_rt::syscall::sys_write(p_c2p[1], b"PONG_RESPONSE_OK\0".as_ptr(), 16);
                let _ = portix_rt::syscall::sys_close(p_p2c[0]);
                let _ = portix_rt::syscall::sys_close(p_c2p[1]);
                portix_rt::exit(0);
            } else if pid > 0 {
                // Parent: closes unused endpoints
                let _ = portix_rt::syscall::sys_close(p_p2c[0]);
                let _ = portix_rt::syscall::sys_close(p_c2p[1]);
                let _ = portix_rt::syscall::sys_write(p_p2c[1], b"PING_REQUEST_GO!\0".as_ptr(), 16);
                let _ = portix_rt::syscall::sys_close(p_p2c[1]);
                let mut status = 0i32;
                let _ = portix_rt::waitpid(pid as i32, &mut status, 0);
                let mut reply = [0u8; 16];
                let n = portix_rt::syscall::sys_read(p_c2p[0], reply.as_mut_ptr(), 16);
                let _ = portix_rt::syscall::sys_close(p_c2p[0]);
                if n == 16 && &reply[..16] == b"PONG_RESPONSE_OK" {
                    println!("[TEST 75] Bidirectional parent-child IPC pipe verified: PING/PONG intact");
                } else {
                    println!("[TEST 75] Bidirectional IPC failed: n={} reply='{:?}'", n, &reply[..n.max(0) as usize]);
                }
            } else {
                println!("[TEST 75] fork failed");
            }
        } else {
            println!("[TEST 75] sys_pipe failed");
        }
    }

    // 72. sys_getppid Parent Process ID Syscall
    {
        let parent_pid = portix_rt::getpid();
        let child_pid = portix_rt::fork();
        if child_pid == 0 {
            let ppid = portix_rt::getppid();
            if ppid == parent_pid {
                portix_rt::exit(76);
            } else {
                portix_rt::exit(1);
            }
        } else if child_pid > 0 {
            let mut status = 0i32;
            let waited = portix_rt::waitpid(child_pid as i32, &mut status, 0);
            if waited == child_pid && portix_rt::wexitstatus(status) == 76 {
                println!("[TEST 76] sys_getppid parent process ID verified: child saw ppid={}", parent_pid);
            } else {
                println!("[TEST 76] sys_getppid failed: waited={} status={}", waited, status);
            }
        } else {
            println!("[TEST 76] fork failed");
        }
    }

    // 73. sys_uname System Identification Query
    {
        let mut uts = portix_rt::syscall::UtsName::default();
        let ret = portix_rt::uname(&mut uts);
        if ret == 0 {
            let sysname_ok = &uts.sysname[..6] == b"Portix";
            let machine_ok = &uts.machine[..6] == b"x86_64";
            if sysname_ok && machine_ok {
                println!("[TEST 77] sys_uname system identification verified: Portix x86_64");
            } else {
                println!("[TEST 77] sys_uname content mismatch");
            }
        } else {
            println!("[TEST 77] sys_uname failed: ret={}", ret);
        }
    }

    // 74. sys_uname EFAULT on Null/Invalid Pointer
    {
        let ret = portix_rt::syscall::sys_uname(core::ptr::null_mut());
        if ret < 0 {
            println!("[TEST 78] sys_uname null pointer safely rejected with EFAULT");
        } else {
            println!("[TEST 78] sys_uname null pointer failed: ret={}", ret);
        }
    }

    // 75. sys_fcntl(F_GETFD) Default Flags
    {
        let res = portix_rt::fcntl(1, portix_rt::F_GETFD, 0);
        if let Ok(flags) = res {
            if flags == 0 {
                println!("[TEST 79] sys_fcntl F_GETFD verified: stdout flags={}", flags);
            } else {
                println!("[TEST 79] sys_fcntl F_GETFD unexpected flags: {}", flags);
            }
        } else {
            println!("[TEST 79] sys_fcntl F_GETFD failed");
        }
    }

    // 76. sys_fcntl(F_SETFD, FD_CLOEXEC) Flag Modification
    {
        let mut p_fds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p_fds.as_mut_ptr()) == 0 {
            let rfd = p_fds[0];
            let set_res = portix_rt::fcntl(rfd, portix_rt::F_SETFD, portix_rt::FD_CLOEXEC as usize);
            let get_res = portix_rt::fcntl(rfd, portix_rt::F_GETFD, 0);
            let _ = portix_rt::syscall::sys_close(p_fds[0]);
            let _ = portix_rt::syscall::sys_close(p_fds[1]);
            if set_res == Ok(0) && get_res == Ok(1) {
                println!("[TEST 80] sys_fcntl F_SETFD FD_CLOEXEC flag set and read back verified");
            } else {
                println!("[TEST 80] sys_fcntl F_SETFD failed: set={:?} get={:?}", set_res, get_res);
            }
        } else {
            println!("[TEST 80] sys_pipe failed");
        }
    }

    // 77. sys_fcntl(F_DUPFD, min_fd) Slot Allocation
    {
        let mut p_fds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p_fds.as_mut_ptr()) == 0 {
            let rfd = p_fds[0];
            let dup_res = portix_rt::fcntl(rfd, portix_rt::F_DUPFD, 10);
            if let Ok(new_fd) = dup_res {
                if new_fd >= 10 {
                    let _ = portix_rt::syscall::sys_close(new_fd as i32);
                    let _ = portix_rt::syscall::sys_close(p_fds[0]);
                    let _ = portix_rt::syscall::sys_close(p_fds[1]);
                    println!("[TEST 81] sys_fcntl F_DUPFD allocated slot >= 10 verified: newfd={}", new_fd);
                } else {
                    let _ = portix_rt::syscall::sys_close(new_fd as i32);
                    let _ = portix_rt::syscall::sys_close(p_fds[0]);
                    let _ = portix_rt::syscall::sys_close(p_fds[1]);
                    println!("[TEST 81] sys_fcntl F_DUPFD slot too low: {}", new_fd);
                }
            } else {
                let _ = portix_rt::syscall::sys_close(p_fds[0]);
                let _ = portix_rt::syscall::sys_close(p_fds[1]);
                println!("[TEST 81] sys_fcntl F_DUPFD failed: {:?}", dup_res);
            }
        } else {
            println!("[TEST 81] sys_pipe failed");
        }
    }

    // 78. sys_fcntl(F_DUPFD, invalid) Out-of-Range Rejection
    {
        let ret = portix_rt::fcntl(1, portix_rt::F_DUPFD, 9999);
        if ret.is_err() {
            println!("[TEST 82] sys_fcntl F_DUPFD out-of-range min_fd safely rejected (EINVAL)");
        } else {
            println!("[TEST 82] sys_fcntl F_DUPFD out-of-range accepted: {:?}", ret);
        }
    }

    // 79. sys_fcntl EBADF on Closed/Invalid FD
    {
        let r1 = portix_rt::fcntl(-1, portix_rt::F_GETFD, 0);
        let r2 = portix_rt::fcntl(99, portix_rt::F_GETFD, 0);
        if r1 == Err(-9) && r2 == Err(-9) {
            println!("[TEST 83] sys_fcntl invalid fd safely rejected with EBADF (-1 and 99)");
        } else {
            println!("[TEST 83] sys_fcntl invalid fd failed: r1={:?} r2={:?}", r1, r2);
        }
    }

    // 80. sys_fcntl EINVAL on Unknown Command
    {
        let ret = portix_rt::fcntl(1, 9999, 0);
        if ret == Err(-22) {
            println!("[TEST 84] sys_fcntl unknown command safely rejected with EINVAL");
        } else {
            println!("[TEST 84] sys_fcntl unknown command accepted: {:?}", ret);
        }
    }

    // 81. sys_write EBADF on Read-Only FD (PipeRead)
    {
        let mut p_fds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p_fds.as_mut_ptr()) == 0 {
            let rfd = p_fds[0];
            let ret = portix_rt::syscall::sys_write(rfd, b"TEST".as_ptr(), 4);
            let _ = portix_rt::syscall::sys_close(p_fds[0]);
            let _ = portix_rt::syscall::sys_close(p_fds[1]);
            if ret == -9 { // -EBADF exacto
                println!("[TEST 85] sys_write on read-only PipeRead safely rejected with EBADF");
            } else {
                println!("[TEST 85] sys_write on PipeRead incorrectly succeeded: {}", ret);
            }
        } else {
            println!("[TEST 85] sys_pipe failed");
        }
    }

    // 82. sys_read EBADF on Write-Only FD (PipeWrite)
    {
        let mut p_fds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p_fds.as_mut_ptr()) == 0 {
            let wfd = p_fds[1];
            let mut buf = [0u8; 4];
            let ret = portix_rt::syscall::sys_read(wfd, buf.as_mut_ptr(), 4);
            let _ = portix_rt::syscall::sys_close(p_fds[0]);
            let _ = portix_rt::syscall::sys_close(p_fds[1]);
            if ret == -9 { // -EBADF exacto
                println!("[TEST 86] sys_read on write-only PipeWrite safely rejected with EBADF");
            } else {
                println!("[TEST 86] sys_read on PipeWrite incorrectly succeeded: {}", ret);
            }
        } else {
            println!("[TEST 86] sys_pipe failed");
        }
    }

    // 83. Duplicated Pipe Refcounting Integrity Across Dup & Close
    {
        let mut p_fds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p_fds.as_mut_ptr()) == 0 {
            let rfd = p_fds[0];
            let wfd = p_fds[1];
            let dup_rfd = portix_rt::syscall::sys_dup(rfd) as i32;
            if dup_rfd >= 0 {
                // Close original reader — duplicated reader MUST still work!
                let _ = portix_rt::syscall::sys_close(rfd);
                let nw = portix_rt::syscall::sys_write(wfd, b"REFCOUNT_OK\0".as_ptr(), 12);
                let mut buf = [0u8; 12];
                let nr = portix_rt::syscall::sys_read(dup_rfd, buf.as_mut_ptr(), 12);
                let _ = portix_rt::syscall::sys_close(dup_rfd);
                let _ = portix_rt::syscall::sys_close(wfd);
                if nw == 12 && nr == 12 && &buf[..11] == b"REFCOUNT_OK" {
                    println!("[TEST 87] Duplicated pipe refcounting integrity across close verified");
                } else {
                    println!("[TEST 87] Duplicated pipe refcount failed: nw={} nr={} buf={:?}", nw, nr, &buf[..11]);
                }
            } else {
                let _ = portix_rt::syscall::sys_close(rfd);
                let _ = portix_rt::syscall::sys_close(wfd);
                println!("[TEST 87] sys_dup failed");
            }
        } else {
            println!("[TEST 87] sys_pipe failed");
        }
    }

    // 84. sys_socket Creation & Domain/Type Validation
    {
        let sock_fd = portix_rt::syscall::sys_socket(2, 2, 0); // AF_INET, SOCK_DGRAM
        let bad_dom = portix_rt::syscall::sys_socket(999, 2, 0);
        let bad_typ = portix_rt::syscall::sys_socket(2, 999, 0);
        if sock_fd >= 0 && bad_dom == -97 && bad_typ == -22 { // -EAFNOSUPPORT / -EINVAL
            let _ = portix_rt::syscall::sys_close(sock_fd as i32);
            println!("[TEST 88] sys_socket creation and invalid domain/type parameter rejection verified");
        } else {
            if sock_fd >= 0 { let _ = portix_rt::syscall::sys_close(sock_fd as i32); }
            println!("[TEST 88] sys_socket failed: sock_fd={} bad_dom={} bad_typ={}", sock_fd, bad_dom, bad_typ);
        }
    }

    // 85. sys_bind on Socket & fstat S_IFSOCK Verification
    {
        let sock_fd = portix_rt::syscall::sys_socket(2, 2, 0);
        if sock_fd >= 0 {
            let mut saddr = [0u8; 16];
            saddr[0] = 2; // AF_INET
            saddr[2] = (8080 >> 8) as u8;
            saddr[3] = (8080 & 0xFF) as u8;
            let bind_res = portix_rt::syscall::sys_bind(sock_fd as i32, saddr.as_ptr(), 16);
            let mut st = [0u8; 144];
            let fstat_res = portix_rt::syscall::sys_fstat(sock_fd as i32, st.as_mut_ptr());
            let _ = portix_rt::syscall::sys_close(sock_fd as i32);
            let mode = u32::from_le_bytes([st[24], st[25], st[26], st[27]]);
            let is_sock = (mode & 0o170000) == 0o140000;
            if bind_res == 0 && fstat_res == 0 && is_sock {
                println!("[TEST 89] sys_bind on socket and fstat S_IFSOCK verified: port 8080 mode={:#o}", mode);
            } else {
                println!("[TEST 89] sys_bind failed: bind={} fstat={} mode={:#o}", bind_res, fstat_res, mode);
            }
        } else {
            println!("[TEST 89] sys_socket failed");
        }
    }

    // 86. sys_bind on Non-Socket FD Rejection (ENOTSOCK)
    {
        let mut p_fds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p_fds.as_mut_ptr()) == 0 {
            let mut saddr = [0u8; 16];
            saddr[0] = 2;
            let ret = portix_rt::syscall::sys_bind(p_fds[0], saddr.as_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(p_fds[0]);
            let _ = portix_rt::syscall::sys_close(p_fds[1]);
            if ret == -88 { // -ENOTSOCK exacto
                println!("[TEST 90] sys_bind on non-socket fd safely rejected with ENOTSOCK");
            } else {
                println!("[TEST 90] sys_bind on non-socket fd incorrectly succeeded: {}", ret);
            }
        } else {
            println!("[TEST 90] sys_pipe failed");
        }
    }

    // 87. sys_geteuid and sys_getegid Effective Identity Invariance
    {
        let uid = portix_rt::getuid();
        let gid = portix_rt::getgid();
        let euid = portix_rt::geteuid();
        let egid = portix_rt::getegid();
        if euid == uid && egid == gid {
            println!("[TEST 91] sys_geteuid and sys_getegid match real IDs: uid={} euid={} gid={} egid={}", uid, euid, gid, egid);
        } else {
            println!("[TEST 91] geteuid/getegid mismatch: uid={} euid={} gid={} egid={}", uid, euid, gid, egid);
        }
    }

    // 88. sys_ftruncate File Shrinkage
    {
        let path = b"/tmp/posix_ftrunc.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x0042) as i32; // O_RDWR | O_CREAT
        if fd >= 0 {
            let initial_data = [0x5Au8; 32];
            let _ = portix_rt::syscall::sys_write(fd, initial_data.as_ptr(), 32);
            let trunc_res = portix_rt::ftruncate(fd, 10);
            let mut st = portix_rt::Stat::default();
            let _ = portix_rt::fstat(fd, &mut st);
            let sz = st.st_size;
            let _ = portix_rt::syscall::sys_close(fd);
            if trunc_res == Ok(0) && sz == 10 {
                println!("[TEST 92] sys_ftruncate downward shrinkage verified: 32 -> 10 bytes");
            } else {
                println!("[TEST 92] sys_ftruncate failed: res={:?} sz={}", trunc_res, sz);
            }
        } else {
            println!("[TEST 92] open failed: fd={}", fd);
        }
    }

    // 89. sys_ftruncate File Extension with Zero Padding
    {
        let path = b"/tmp/posix_ftrunc.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let trunc_res = portix_rt::ftruncate(fd, 20);
            let mut st = portix_rt::Stat::default();
            let _ = portix_rt::fstat(fd, &mut st);
            let sz = st.st_size;
            let _ = portix_rt::syscall::sys_lseek(fd, 10, 0); // SEEK_SET to offset 10
            let mut buf = [0xFFu8; 10];
            let nr = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), 10);
            let _ = portix_rt::syscall::sys_close(fd);
            let all_zeros = buf.iter().all(|&b| b == 0);
            if trunc_res == Ok(0) && sz == 20 && nr == 10 && all_zeros {
                println!("[TEST 93] sys_ftruncate upward extension with zero padding verified: sz=20 pad=zeros");
            } else {
                println!("[TEST 93] sys_ftruncate extend failed: res={:?} sz={} nr={} zeros={}", trunc_res, sz, nr, all_zeros);
            }
        } else {
            println!("[TEST 93] open failed");
        }
    }

    // 90. sys_ftruncate Negative Length Rejection (EINVAL)
    {
        let path = b"/tmp/posix_ftrunc.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0) as i32;
        if fd >= 0 {
            let ret = portix_rt::ftruncate(fd, -1);
            let _ = portix_rt::syscall::sys_close(fd);
            if ret.is_err() {
                println!("[TEST 94] sys_ftruncate negative length safely rejected (EINVAL)");
            } else {
                println!("[TEST 94] sys_ftruncate negative length incorrectly succeeded: {:?}", ret);
            }
        } else {
            println!("[TEST 94] open failed");
        }
    }

    // 91. sys_ftruncate on Pipe Rejection (EINVAL)
    {
        let mut p_fds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p_fds.as_mut_ptr()) == 0 {
            let ret = portix_rt::ftruncate(p_fds[0], 10);
            let _ = portix_rt::syscall::sys_close(p_fds[0]);
            let _ = portix_rt::syscall::sys_close(p_fds[1]);
            if ret.is_err() {
                println!("[TEST 95] sys_ftruncate on pipe safely rejected (EINVAL)");
            } else {
                println!("[TEST 95] sys_ftruncate on pipe incorrectly succeeded: {:?}", ret);
            }
        } else {
            println!("[TEST 95] sys_pipe failed");
        }
    }

    // 92. sys_truncate Path-Based Truncation
    {
        let ret = portix_rt::truncate("/tmp/posix_ftrunc.txt", 5);
        let st_res = portix_rt::stat("/tmp/posix_ftrunc.txt");
        if let Ok(st) = st_res {
            if ret == Ok(0) && st.st_size == 5 {
                println!("[TEST 96] sys_truncate by path verified: size=5");
            } else {
                println!("[TEST 96] sys_truncate failed: ret={:?} sz={}", ret, st.st_size);
            }
        } else {
            println!("[TEST 96] stat failed");
        }
    }

    // 93. sys_truncate Non-Existent Path (ENOENT)
    {
        let ret = portix_rt::truncate("/tmp/posix_never_file_888.txt", 10);
        if ret.is_err() {
            println!("[TEST 97] sys_truncate non-existent path safely rejected (ENOENT)");
        } else {
            println!("[TEST 97] sys_truncate non-existent path unexpectedly succeeded: {:?}", ret);
        }
    }

    // 94. sys_rmdir Empty Directory Deletion Lifecycle
    {
        let dpath = "/tmp/posix_rmdir_test";
        let mk_res = portix_rt::mkdir(dpath, 0o777);
        let st1 = portix_rt::stat(dpath);
        let rm_res = portix_rt::rmdir(dpath);
        let st2 = portix_rt::stat(dpath);
        if mk_res == 0 && st1.is_ok() && rm_res == Ok(0) && st2.is_err() {
            println!("[TEST 98] sys_rmdir empty directory creation and removal lifecycle verified");
        } else {
            println!("[TEST 98] sys_rmdir failed: mk={} st1={:?} rm={:?} st2={:?}", mk_res, st1.is_ok(), rm_res, st2.is_ok());
        }
    }

    // 95. sys_rmdir Non-Empty Directory Rejection Safety (ENOTEMPTY)
    {
        let dpath = "/tmp/posix_rmdir_busy";
        let subfile = b"/tmp/posix_rmdir_busy/data.bin\0";
        let _ = portix_rt::mkdir(dpath, 0o777);
        let fd = portix_rt::syscall::sys_open(subfile.as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"DATA".as_ptr(), 4);
            let _ = portix_rt::syscall::sys_close(fd);
        }
        let rm_busy = portix_rt::rmdir(dpath);
        let _ = portix_rt::unlink("/tmp/posix_rmdir_busy/data.bin");
        let rm_clean = portix_rt::rmdir(dpath);
        if rm_busy.is_err() && rm_clean == Ok(0) {
            println!("[TEST 99] sys_rmdir non-empty directory rejection and cleanup verified");
        } else {
            println!("[TEST 99] sys_rmdir non-empty test failed: busy={:?} clean={:?}", rm_busy, rm_clean);
        }
    }

    // 96. isatty Terminal/CharDev Discrimination
    {
        let tty0 = portix_rt::isatty(0); // stdin -> char device
        let tty1 = portix_rt::isatty(1); // stdout -> char device
        let mut p_fds = [0i32; 2];
        let mut pipe_is_tty = true;
        if portix_rt::syscall::sys_pipe(p_fds.as_mut_ptr()) == 0 {
            pipe_is_tty = portix_rt::isatty(p_fds[0]);
            let _ = portix_rt::syscall::sys_close(p_fds[0]);
            let _ = portix_rt::syscall::sys_close(p_fds[1]);
        }
        let invalid_is_tty = portix_rt::isatty(999);
        if tty0 && tty1 && !pipe_is_tty && !invalid_is_tty {
            println!("[TEST 100] isatty terminal device discrimination verified: stdin/stdout=tty pipe/invalid=non-tty");
        } else {
            println!("[TEST 100] isatty failed: t0={} t1={} pipe={} inv={}", tty0, tty1, pipe_is_tty, invalid_is_tty);
        }
    }

    // 97. sys_access / access(F_OK) on Existing System Paths
    {
        let a_root = portix_rt::access("/", portix_rt::F_OK);
        let a_tmp = portix_rt::access("/tmp", portix_rt::F_OK);
        let a_host = portix_rt::access("/etc/hostname", portix_rt::F_OK);
        if a_root.is_ok() && a_tmp.is_ok() && a_host.is_ok() {
            println!("[TEST 101] sys_access F_OK verified on system paths: /, /tmp, /etc/hostname");
        } else {
            println!("[TEST 101] sys_access failed: root={:?} tmp={:?} host={:?}", a_root, a_tmp, a_host);
        }
    }

    // 98. sys_access Non-Existent Path (ENOENT)
    {
        let a_ghost = portix_rt::access("/nonexistent_posix_path_12345", portix_rt::F_OK);
        if a_ghost.is_err() {
            println!("[TEST 102] sys_access non-existent path safely rejected (ENOENT)");
        } else {
            println!("[TEST 102] sys_access non-existent path unexpectedly succeeded: {:?}", a_ghost);
        }
    }

    // 99. sys_access Invalid Mode Parameter (EINVAL)
    {
        let path = b"/etc/hostname\0";
        let ret = portix_rt::syscall::sys_access(path.as_ptr(), 0x00FF);
        if ret == -22 {
            println!("[TEST 103] sys_access invalid mode bits safely rejected (EINVAL)");
        } else {
            println!("[TEST 103] sys_access invalid mode returned: {}", ret);
        }
    }
}
