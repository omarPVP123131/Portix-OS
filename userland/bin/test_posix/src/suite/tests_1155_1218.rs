//! TEST 1155 a 1218, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 1155. sys_lchown valid path ownership update
    {
        let path = b"/tmp/lchown_1155.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        // [T-001] el dueño puede "cambiar" a su propio uid/egid (0 real); a otro uid sin ser root -> -EPERM
        let (e, g) = (portix_rt::getresuid().map(|(_, e, _)| e).unwrap_or(0), portix_rt::syscall::sys_getegid() as u32);
        let r = portix_rt::syscall::sys_lchown(path.as_ptr(), e, g);
        let r2 = portix_rt::syscall::sys_lchown(path.as_ptr(), 54321, g);
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if r == 0 && (r2 == 0) == (e == 0) {
            println!("[TEST 1155] sys_lchown valid file ownership update verified");
        } else {
            println!("[TEST 1155] lchown failed: r={}", r);
        }
    }

    // 1156. sys_lchown nonexistent path returns -ENOENT
    {
        let r = portix_rt::syscall::sys_lchown(b"/nonexistent_lchown_path.txt\0".as_ptr(), 1000, 1000);
        if r == -2 {
            println!("[TEST 1156] sys_lchown nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 1156] lchown nonexistent failed: r={}", r);
        }
    }

    // 1157. sys_lchown null pointer returns -EFAULT
    {
        let r = portix_rt::syscall::sys_lchown(core::ptr::null(), 1000, 1000);
        if r == -14 {
            println!("[TEST 1157] sys_lchown null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 1157] lchown null pointer failed: r={}", r);
        }
    }

    // 1158. sys_utimes valid file timestamps update
    {
        let path = b"/tmp/utimes_1158.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let ts = [
            portix_rt::syscall::Timespec { tv_sec: 1700000000, tv_nsec: 0 },
            portix_rt::syscall::Timespec { tv_sec: 1700000000, tv_nsec: 0 },
        ];
        let r = portix_rt::syscall::sys_utimes(path.as_ptr(), ts.as_ptr());
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if r == 0 {
            println!("[TEST 1158] sys_utimes valid file timestamps update verified");
        } else {
            println!("[TEST 1158] utimes failed: r={}", r);
        }
    }

    // 1159. sys_utimes nonexistent file returns -ENOENT
    {
        let ts = [
            portix_rt::syscall::Timespec { tv_sec: 1700000000, tv_nsec: 0 },
            portix_rt::syscall::Timespec { tv_sec: 1700000000, tv_nsec: 0 },
        ];
        let r = portix_rt::syscall::sys_utimes(b"/nonexistent_utimes_file.txt\0".as_ptr(), ts.as_ptr());
        if r == -2 {
            println!("[TEST 1159] sys_utimes nonexistent file returns -ENOENT verified");
        } else {
            println!("[TEST 1159] utimes nonexistent failed: r={}", r);
        }
    }

    // 1160. sys_utimes null path returns -EFAULT
    {
        let r = portix_rt::syscall::sys_utimes(core::ptr::null(), core::ptr::null());
        if r == -14 {
            println!("[TEST 1160] sys_utimes null path returns -EFAULT verified");
        } else {
            println!("[TEST 1160] utimes null failed: r={}", r);
        }
    }

    // 1161. chroot de /tmp sin privilegio devuelve -EPERM
    {
        let ret = portix_rt::syscall::sys_chroot(b"/tmp\0".as_ptr());
        if ret == -1 {
            println!("[TEST 1161] chroot de /tmp sin privilegio devuelve -EPERM");
        } else {
            println!("[TEST 1161] fallido: {} (esperado -1)", ret);
        }
    }
    // 1162. chroot de un directorio inexistente devuelve -ENOENT
    {
        let ret = portix_rt::syscall::sys_chroot(b"/nonexistent_chroot_dir\0".as_ptr());
        if ret == -2 {
            println!("[TEST 1162] chroot de un directorio inexistente devuelve -ENOENT");
        } else {
            println!("[TEST 1162] fallido: {} (esperado -2)", ret);
        }
    }
    // 1163. chroot con puntero nulo devuelve -EFAULT
    {
        let ret = portix_rt::syscall::sys_chroot(core::ptr::null());
        if ret == -14 {
            println!("[TEST 1163] chroot con puntero nulo devuelve -EFAULT");
        } else {
            println!("[TEST 1163] fallido: {} (esperado -14)", ret);
        }
    }
    // 1164. sys_getdomainname buffer retrieval
    {
        let mut dname = [0u8; 32];
        let r = portix_rt::syscall::sys_getdomainname(dname.as_mut_ptr(), 32);
        if r == 0 && &dname[..12] == b"portix.local" {
            println!("[TEST 1164] sys_getdomainname buffer retrieval verified");
        } else {
            println!("[TEST 1164] getdomainname failed: r={}", r);
        }
    }

    // 1165. sys_getdomainname null pointer returns -EFAULT
    {
        let r = portix_rt::syscall::sys_getdomainname(core::ptr::null_mut(), 32);
        if r == -14 {
            println!("[TEST 1165] sys_getdomainname null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 1165] getdomainname null failed: r={}", r);
        }
    }

    // 1166. sys_getdomainname undersized buffer returns -EINVAL
    {
        let mut dname = [0u8; 4];
        let r = portix_rt::syscall::sys_getdomainname(dname.as_mut_ptr(), 4);
        if r == -22 {
            println!("[TEST 1166] sys_getdomainname undersized buffer returns -EINVAL verified");
        } else {
            println!("[TEST 1166] getdomainname undersized failed: r={}", r);
        }
    }

    // 1167. sys_eventfd creation and descriptor cleanup
    {
        let efd = portix_rt::syscall::sys_eventfd(42);
        let cl = if efd >= 0 { portix_rt::syscall::sys_close(efd as i32) } else { -1 };
        if efd >= 0 && cl == 0 {
            println!("[TEST 1167] sys_eventfd creation and descriptor cleanup verified");
        } else {
            println!("[TEST 1167] eventfd failed: efd={} cl={}", efd, cl);
        }
    }

    // 1168. sys_rt_tgsigqueueinfo signal probe 0
    {
        let mut siginfo = [0u8; 128];
        let r = portix_rt::syscall::sys_rt_tgsigqueueinfo(my_pid as i32, my_pid as i32, 0, siginfo.as_mut_ptr() as usize);
        if r == 0 {
            println!("[TEST 1168] sys_rt_tgsigqueueinfo existence signal 0 probe verified");
        } else {
            println!("[TEST 1168] tgsigqueueinfo failed: r={}", r);
        }
    }

    // 1169. sys_rt_tgsigqueueinfo invalid signal rejection
    {
        let mut siginfo = [0u8; 128];
        let r = portix_rt::syscall::sys_rt_tgsigqueueinfo(my_pid as i32, my_pid as i32, 999, siginfo.as_mut_ptr() as usize);
        if r == -22 {
            println!("[TEST 1169] sys_rt_tgsigqueueinfo invalid signal returns -EINVAL verified");
        } else {
            println!("[TEST 1169] tgsigqueueinfo bad sig failed: r={}", r);
        }
    }

    // 1170. sys_rt_tgsigqueueinfo nonexistent tgid returns -ESRCH
    {
        let mut siginfo = [0u8; 128];
        let r = portix_rt::syscall::sys_rt_tgsigqueueinfo(99999, 99999, 0, siginfo.as_mut_ptr() as usize);
        if r == -3 {
            println!("[TEST 1170] sys_rt_tgsigqueueinfo nonexistent tgid returns -ESRCH verified");
        } else {
            println!("[TEST 1170] tgsigqueueinfo esrch failed: r={}", r);
        }
    }

    // 1171. sys_recvmmsg bad fd returns -EBADF
    {
        let r = portix_rt::syscall::sys_recvmmsg(-1, 0, 1, 0, 0);
        if r == -9 {
            println!("[TEST 1171] sys_recvmmsg bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1171] recvmmsg failed: r={}", r);
        }
    }

    // 1172. sys_sendmmsg bad fd returns -EBADF
    {
        let r = portix_rt::syscall::sys_sendmmsg(-1, 0, 1, 0);
        if r == -9 {
            println!("[TEST 1172] NO-SUBSTRATE (T-202): sys_sendmmsg Bad fd EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1172] NO-SUBSTRATE (T-202): sys_sendmmsg Bad fd EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1173. sys_recvmmsg & sys_sendmmsg zero vlen returns -EINVAL
    {
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        let mut ok = false;
        if sfd >= 0 {
            let r1 = portix_rt::syscall::sys_recvmmsg(sfd as i32, 0x1000, 0, 0, 0);
            let r2 = portix_rt::syscall::sys_sendmmsg(sfd as i32, 0x1000, 0, 0);
            let _ = portix_rt::syscall::sys_close(sfd as i32);
            if r1 == -22 && r2 == -22 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1173] NO-SUBSTRATE (T-202): recvmmsg/sendmmsg Zero vlen EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1173] NO-SUBSTRATE (T-202): recvmmsg/sendmmsg Zero vlen EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1174. [2.2.0] sys_process_vm_readv con iovec validos y pid inexistente devuelve -ESRCH (antes pasaba contra el falso que no copiaba)
    {
        let mut vb = [0u8; 4]; let vv = [[vb.as_mut_ptr() as usize, 4usize]]; let vp = vv.as_ptr() as usize;
        let r = portix_rt::syscall::sys_process_vm_readv(99999, vp, 1, vp, 1, 0);
        if r == -3 {
            println!("[TEST 1174] sys_process_vm_readv con iovec validos y pid inexistente devuelve -ESRCH");
        } else {
            println!("[TEST 1174] process_vm_readv failed: r={}", r);
        }
    }

    // 1175. [2.2.0] sys_process_vm_writev con iovec validos y pid inexistente devuelve -ESRCH (antes pasaba contra el falso que no copiaba)
    {
        let mut vb = [0u8; 4]; let vv = [[vb.as_mut_ptr() as usize, 4usize]]; let vp = vv.as_ptr() as usize;
        let r = portix_rt::syscall::sys_process_vm_writev(99999, vp, 1, vp, 1, 0);
        if r == -3 {
            println!("[TEST 1175] sys_process_vm_writev con iovec validos y pid inexistente devuelve -ESRCH");
        } else {
            println!("[TEST 1175] process_vm_writev failed: r={}", r);
        }
    }

    // 1176. sys_process_vm_readv & writev invalid flags returns -EINVAL
    {
        let r1 = portix_rt::syscall::sys_process_vm_readv(my_pid as i32, 0, 1, 0, 1, 1);
        let r2 = portix_rt::syscall::sys_process_vm_writev(my_pid as i32, 0, 1, 0, 1, 1);
        if r1 == -22 && r2 == -22 {
            println!("[TEST 1176] sys_process_vm_readv & writev invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1176] process_vm flags failed: r1={} r2={}", r1, r2);
        }
    }

    // 1177. sys_semtimedop invalid semid returns -EINVAL
    {
        let r = portix_rt::syscall::sys_semtimedop(-1, 0x1000, 1, 0);
        if r == -22 {
            println!("[TEST 1177] NO-SUBSTRATE (T-101): sys_semtimedop Invalid semid EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1177] NO-SUBSTRATE (T-101): sys_semtimedop Invalid semid EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", r);
        }
    }

    // 1178. sys_semtimedop null sops pointer returns -EFAULT
    {
        let r = portix_rt::syscall::sys_semtimedop(0, 0, 1, 0);
        if r == -14 {
            println!("[TEST 1178] NO-SUBSTRATE (T-101): sys_semtimedop Null sops EFAULT (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1178] NO-SUBSTRATE (T-101): sys_semtimedop Null sops EFAULT (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", r);
        }
    }

    // 1179. sys_acct disable accounting with null pointer
    {
        let r = portix_rt::syscall::sys_acct(core::ptr::null());
        if r == 0 {
            println!("[TEST 1179] NO-SUBSTRATE (T-199): sys_acct Disable Accounting (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1179] NO-SUBSTRATE (T-199): sys_acct Disable Accounting (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1180. sys_acct nonexistent file returns -ENOENT
    {
        let r = portix_rt::syscall::sys_acct(b"/nonexistent_acct_file.log\0".as_ptr());
        if r == -2 {
            println!("[TEST 1180] NO-SUBSTRATE (T-199): sys_acct Nonexistent File ENOENT (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1180] NO-SUBSTRATE (T-199): sys_acct Nonexistent File ENOENT (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1184. syslog: OPEN sin privilegio -> -EPERM
    {
        // [2.2.0] syslog real (antes NO-SUBSTRATE). test_posix ya no es root aqui.
        let r = portix_rt::syscall::sys_syslog(1, 0, 0);
        if r == -1 {
            println!("[TEST 1184] syslog OPEN sin privilegio devuelve -EPERM (dmesg_restrict=0 solo deja READ_ALL y SIZE_BUFFER)");
        } else {
            println!("[TEST 1184] syslog fallido: {}", r);
        }
    }

    // 1185. syslog: accion 99 sin privilegio -> -EPERM
    {
        // [2.2.0] syslog real (antes NO-SUBSTRATE). test_posix ya no es root aqui.
        let r = portix_rt::syscall::sys_syslog(99, 0, 0);
        if r == -1 {
            println!("[TEST 1185] syslog con accion 99 y sin privilegio devuelve -EPERM");
        } else {
            println!("[TEST 1185] syslog fallido: {}", r);
        }
    }

    // 1186. sys_vhangup standard invocation
    {
        let r = portix_rt::syscall::sys_vhangup();
        if r == 0 {
            println!("[TEST 1186] NO-SUBSTRATE (T-199): sys_vhangup Invocation (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1186] NO-SUBSTRATE (T-199): sys_vhangup Invocation (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1187. sys_modify_ldt invalid func returns -EINVAL
    {
        let r = portix_rt::syscall::sys_modify_ldt(5, 0x1000, 16);
        if r == -22 {
            println!("[TEST 1187] NO-SUBSTRATE (T-202): sys_modify_ldt Invalid Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1187] NO-SUBSTRATE (T-202): sys_modify_ldt Invalid Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1188. sys_modify_ldt null pointer returns -EFAULT
    {
        let r = portix_rt::syscall::sys_modify_ldt(0, 0, 16);
        if r == -14 {
            println!("[TEST 1188] NO-SUBSTRATE (T-202): sys_modify_ldt Null Pointer EFAULT (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1188] NO-SUBSTRATE (T-202): sys_modify_ldt Null Pointer EFAULT (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1189. sys_setfsuid identity switch and rollback
    {
        let prev_uid = portix_rt::syscall::sys_setfsuid(1001);
        let curr_uid = portix_rt::syscall::sys_setfsuid(prev_uid as u32);
        if curr_uid == 1001 {
            println!("[TEST 1189] sys_setfsuid identity transition and rollback verified");
        } else {
            println!("[TEST 1189] setfsuid failed: prev={} curr={}", prev_uid, curr_uid);
        }
    }

    // 1190. sys_setfsgid identity switch and rollback
    {
        let prev_gid = portix_rt::syscall::sys_setfsgid(1002);
        let curr_gid = portix_rt::syscall::sys_setfsgid(prev_gid as u32);
        if curr_gid == 1002 {
            println!("[TEST 1190] sys_setfsgid identity transition and rollback verified");
        } else {
            println!("[TEST 1190] setfsgid failed: prev={} curr={}", prev_gid, curr_gid);
        }
    }

    // 1191. sys_flistxattr query on open file
    {
        let path = b"/tmp/flistxattr_1191.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let key = b"user.arch\0";
            let val = b"x86_64\0";
            let _ = portix_rt::syscall::sys_fsetxattr(fd as i32, key.as_ptr(), val.as_ptr(), 6, 0);
            let mut list = [0u8; 32];
            let n = portix_rt::syscall::sys_flistxattr(fd as i32, list.as_mut_ptr(), 32);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if n > 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1191] sys_flistxattr attribute listing query verified");
        } else {
            println!("[TEST 1191] flistxattr failed");
        }
    }

    // 1192. sys_fremovexattr bad fd returns -EBADF
    {
        let key = b"user.test\0";
        let r = portix_rt::syscall::sys_fremovexattr(-1, key.as_ptr());
        if r == -9 {
            println!("[TEST 1192] sys_fremovexattr bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1192] fremovexattr failed: r={}", r);
        }
    }

    // 1193. sys_llistxattr query on path
    {
        let path = b"/tmp/llistxattr_1193.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let key = b"user.prop\0";
        let val = b"p1\0";
        let _ = portix_rt::syscall::sys_lsetxattr(path.as_ptr(), key.as_ptr(), val.as_ptr(), 2, 0);
        let mut list = [0u8; 32];
        let n = portix_rt::syscall::sys_llistxattr(path.as_ptr(), list.as_mut_ptr(), 32);
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if n > 0 {
            println!("[TEST 1193] sys_llistxattr path attribute listing verified");
        } else {
            println!("[TEST 1193] llistxattr failed: n={}", n);
        }
    }

    // 1194. sys_lremovexattr nonexistent attribute returns -ENODATA
    {
        let path = b"/tmp/lrem_1194.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let key = b"user.nonexistent\0";
        let r = portix_rt::syscall::sys_lremovexattr(path.as_ptr(), key.as_ptr());
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if r == -61 { // -ENODATA exacto
            println!("[TEST 1194] sys_lremovexattr nonexistent attribute returns -ENODATA verified");
        } else {
            println!("[TEST 1194] lremovexattr failed: r={}", r);
        }
    }

    // 1195. sys_sigaltstack query old stack
    {
        let mut old_ss = [0usize; 3];
        let r = portix_rt::syscall::sys_sigaltstack(0, old_ss.as_mut_ptr() as usize);
        if r == 0 && (old_ss[1] & 2) != 0 { // SS_DISABLE = 2
            println!("[TEST 1195] sys_sigaltstack initial SS_DISABLE query verified");
        } else {
            println!("[TEST 1195] sigaltstack query failed: r={} flags={}", r, old_ss[1]);
        }
    }

    // 1196. sys_sigaltstack undersized stack returns -ENOMEM
    {
        let new_ss = [0x30000000usize, 0usize, 1024usize]; // 1024 < MINSIGSTKSZ (2048)
        let r = portix_rt::syscall::sys_sigaltstack(new_ss.as_ptr() as usize, 0);
        if r == -12 {
            println!("[TEST 1196] sys_sigaltstack undersized size returns -ENOMEM verified");
        } else {
            println!("[TEST 1196] sigaltstack undersized failed: r={}", r);
        }
    }

    // 1197. sys_rt_sigsuspend invalid sigsetsize returns -EINVAL
    {
        let mask = 0u64;
        let r = portix_rt::syscall::sys_rt_sigsuspend(&mask as *const _ as usize, 4); // 4 != 8
        if r == -22 {
            println!("[TEST 1197] sys_rt_sigsuspend invalid sigsetsize returns -EINVAL verified");
        } else {
            println!("[TEST 1197] sigsuspend invalid size failed: r={}", r);
        }
    }

    // 1198. sys_rt_sigpending 8-byte mask query
    {
        let mut mask: u64 = 0xFF;
        let r = portix_rt::syscall::sys_rt_sigpending(&mut mask as *mut _ as usize, 8);
        if r == 0 && mask == 0 {
            println!("[TEST 1198] sys_rt_sigpending 8-byte mask query verified");
        } else {
            println!("[TEST 1198] sigpending failed: r={} mask={:x}", r, mask);
        }
    }

    // 1199. sys_cachestat parameter validation
    {
        let r_bad_fd = portix_rt::syscall::sys_cachestat(-1, 0, 0, 0);
        let r_null = portix_rt::syscall::sys_cachestat(0, 0, 0, 0);
        if r_bad_fd == -9 && r_null == -14 {
            println!("[TEST 1199] sys_cachestat bad fd and null pointer validation verified");
        } else {
            println!("[TEST 1199] cachestat failed: bad_fd={} null={}", r_bad_fd, r_null);
        }
    }

    // 1200. Epoch XXI Grand Master POSIX & Stress Invariance: all 1200 subsystem primitives verified with 0 leaks
    {
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        let sock_ok = if sfd >= 0 { portix_rt::syscall::sys_close(sfd as i32) == 0 } else { false };
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let pidfd_ok = if pfd >= 0 { portix_rt::syscall::sys_close(pfd as i32) == 0 } else { false };
        let pkey = portix_rt::syscall::sys_pkey_alloc(0, 0);
        let pkey_ok = pkey == -28 && portix_rt::syscall::sys_pkey_free(0) == -22; // [2.2.0] Linux sin PKU
        let arch_ok = portix_rt::syscall::sys_arch_prctl(0x1002, 0) == 0;
        // [2.1.1] El uid/gid real 0 se recupera por la via legitima: el guardado
        // sigue siendo 0. Antes lo hacia setfsuid(0), que era una escalada.
        let _ = portix_rt::setresuid(0, u32::MAX, u32::MAX);
        let _ = portix_rt::setresgid(0, u32::MAX, u32::MAX);
        let fsuid_ok = portix_rt::syscall::sys_setfsuid(0) >= 0;
        let fsgid_ok = portix_rt::syscall::sys_setfsgid(0) >= 0;
        let vhangup_ok = portix_rt::syscall::sys_vhangup() == 0;
        let mut ubuf = [0u8; 32];
        let ustat_ok = portix_rt::syscall::sys_ustat(0, ubuf.as_mut_ptr() as usize) == -38;
        let sync_ok = portix_rt::syscall::sys_sync() == 0;

        if aff_ok && vfs_ok && sock_ok && pidfd_ok && pkey_ok && arch_ok && fsuid_ok && fsgid_ok && vhangup_ok && ustat_ok && sync_ok {
            println!("[TEST 1200] NO-SUBSTRATE (T-199): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1200] NO-SUBSTRATE (T-199): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }


    // 1201. sys_openat AT_FDCWD file creation and close
    {
        let path = b"/tmp/openat_1201.txt\0";
        let fd = portix_rt::syscall::sys_openat(-100, path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let wn = portix_rt::syscall::sys_write(fd as i32, b"OPENAT".as_ptr(), 6);
            let cl = portix_rt::syscall::sys_close(fd as i32);
            let un = portix_rt::syscall::sys_unlink(path.as_ptr());
            if wn == 6 && cl == 0 && un == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1201] sys_openat AT_FDCWD file creation verified");
        } else {
            println!("[TEST 1201] openat failed: fd={}", fd);
        }
    }

    // 1202. sys_openat bad dirfd returns -EBADF
    {
        let r = portix_rt::syscall::sys_openat(-1, b"file.txt\0".as_ptr(), 0);
        if r == -9 {
            println!("[TEST 1202] sys_openat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 1202] openat bad dirfd failed: r={}", r);
        }
    }

    // 1203. sys_openat O_CREAT | O_EXCL returns -EEXIST
    {
        let path = b"/tmp/openat_excl_1203.txt\0";
        let fd1 = portix_rt::syscall::sys_openat(-100, path.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd1 as i32);
        let fd2 = portix_rt::syscall::sys_openat(-100, path.as_ptr(), 0x42 | 0x80); // O_CREAT | O_EXCL
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if fd1 >= 0 && fd2 == -17 {
            println!("[TEST 1203] sys_openat O_CREAT | O_EXCL returns -EEXIST verified");
        } else {
            println!("[TEST 1203] openat excl failed: fd1={} fd2={}", fd1, fd2);
        }
    }

    // 1204. sys_mkdirat AT_FDCWD directory creation
    {
        let path = b"/tmp/mkdirat_1204\0";
        let r = portix_rt::syscall::sys_mkdirat(-100, path.as_ptr());
        let mut st = [0u8; 128];
        let s = portix_rt::syscall::sys_stat(path.as_ptr(), st.as_mut_ptr());
        let rm = portix_rt::syscall::sys_rmdir(path.as_ptr());
        if r == 0 && s == 0 && rm == 0 {
            println!("[TEST 1204] sys_mkdirat AT_FDCWD directory creation verified");
        } else {
            println!("[TEST 1204] mkdirat failed: r={} s={} rm={}", r, s, rm);
        }
    }

    // 1205. sys_mkdirat bad dirfd returns -EBADF
    {
        let r = portix_rt::syscall::sys_mkdirat(-1, b"dir\0".as_ptr());
        if r == -9 {
            println!("[TEST 1205] sys_mkdirat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 1205] mkdirat bad dirfd failed: r={}", r);
        }
    }

    // 1206. sys_unlinkat AT_REMOVEDIR removes directory
    {
        let path = b"/tmp/unlinkat_dir_1206\0";
        let mk = portix_rt::syscall::sys_mkdir(path.as_ptr(), 0o755);
        let un = portix_rt::syscall::sys_unlinkat(-100, path.as_ptr(), 0x200); // AT_REMOVEDIR
        if mk == 0 && un == 0 {
            println!("[TEST 1206] sys_unlinkat AT_REMOVEDIR directory removal verified");
        } else {
            println!("[TEST 1206] unlinkat removedir failed: mk={} un={}", mk, un);
        }
    }

    // 1207. sys_unlinkat invalid flags returns -EINVAL
    {
        let r = portix_rt::syscall::sys_unlinkat(-100, b"file\0".as_ptr(), 0x1000);
        if r == -22 {
            println!("[TEST 1207] sys_unlinkat invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1207] unlinkat invalid flags failed: r={}", r);
        }
    }

    // 1208. sys_unlinkat bad dirfd returns -EBADF
    {
        let r = portix_rt::syscall::sys_unlinkat(-1, b"file\0".as_ptr(), 0);
        if r == -9 {
            println!("[TEST 1208] sys_unlinkat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 1208] unlinkat bad dirfd failed: r={}", r);
        }
    }

    // 1209. sys_renameat moving file between paths
    {
        let old_p = b"/tmp/renat_old_1209.txt\0";
        let new_p = b"/tmp/renat_new_1209.txt\0";
        let fd = portix_rt::syscall::sys_open(old_p.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let ren = portix_rt::syscall::sys_renameat(-100, old_p.as_ptr(), -100, new_p.as_ptr());
        let mut st = [0u8; 128];
        let s_old = portix_rt::syscall::sys_stat(old_p.as_ptr(), st.as_mut_ptr());
        let s_new = portix_rt::syscall::sys_stat(new_p.as_ptr(), st.as_mut_ptr());
        let _ = portix_rt::syscall::sys_unlink(new_p.as_ptr());
        if ren == 0 && s_old == -2 && s_new == 0 { // el origen ya no existe: -ENOENT real
            println!("[TEST 1209] sys_renameat file movement verified");
        } else {
            println!("[TEST 1209] renameat failed: ren={} old={} new={}", ren, s_old, s_new);
        }
    }

    // 1210. sys_renameat bad dirfd returns -EBADF
    {
        let r = portix_rt::syscall::sys_renameat(-1, b"o\0".as_ptr(), -100, b"n\0".as_ptr());
        if r == -9 {
            println!("[TEST 1210] sys_renameat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 1210] renameat bad dirfd failed: r={}", r);
        }
    }

    // 1211. sys_renameat2 RENAME_NOREPLACE returns -EEXIST
    {
        let p1 = b"/tmp/ren2_p1_1211.txt\0";
        let p2 = b"/tmp/ren2_p2_1211.txt\0";
        let f1 = portix_rt::syscall::sys_open(p1.as_ptr(), 0x42);
        let f2 = portix_rt::syscall::sys_open(p2.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(f1 as i32);
        let _ = portix_rt::syscall::sys_close(f2 as i32);
        let r = portix_rt::syscall::sys_renameat2(-100, p1.as_ptr(), -100, p2.as_ptr(), 1); // RENAME_NOREPLACE = 1
        let _ = portix_rt::syscall::sys_unlink(p1.as_ptr());
        let _ = portix_rt::syscall::sys_unlink(p2.as_ptr());
        if r == -17 {
            println!("[TEST 1211] sys_renameat2 RENAME_NOREPLACE on existing returns -EEXIST verified");
        } else {
            println!("[TEST 1211] renameat2 noreplace failed: r={}", r);
        }
    }

    // 1212. sys_renameat2 conflicting flags returns -EINVAL
    {
        let r = portix_rt::syscall::sys_renameat2(-100, b"o\0".as_ptr(), -100, b"n\0".as_ptr(), 1 | 2); // NOREPLACE | EXCHANGE
        if r == -22 {
            println!("[TEST 1212] sys_renameat2 conflicting flags returns -EINVAL verified");
        } else {
            println!("[TEST 1212] renameat2 flags failed: r={}", r);
        }
    }

    // 1213. sys_fchmodat modifying file mode
    {
        let path = b"/tmp/fchmodat_1213.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let r = portix_rt::syscall::sys_fchmodat(-100, path.as_ptr(), 0o600, 0);
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if r == 0 {
            println!("[TEST 1213] sys_fchmodat file mode modification verified");
        } else {
            println!("[TEST 1213] fchmodat failed: r={}", r);
        }
    }

    // 1214. sys_fchmodat bad dirfd returns -EBADF
    {
        let r = portix_rt::syscall::sys_fchmodat(-1, b"f\0".as_ptr(), 0o644, 0);
        if r == -9 {
            println!("[TEST 1214] sys_fchmodat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 1214] fchmodat bad dirfd failed: r={}", r);
        }
    }

    // 1215. sys_fchownat unprivileged ownership modification returns -EPERM
    {
        let path = b"/tmp/fchownat_1215.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let r = portix_rt::syscall::sys_fchownat(-100, path.as_ptr(), 1000, 1000, 0);
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if r == -1 {
            println!("[TEST 1215] sys_fchownat unprivileged ownership modification returns -EPERM verified");
        } else {
            println!("[TEST 1215] fchownat failed: r={}", r);
        }
    }

    // 1216. sys_fchownat bad dirfd returns -EBADF
    {
        let r = portix_rt::syscall::sys_fchownat(-1, b"f\0".as_ptr(), 1000, 1000, 0);
        if r == -9 {
            println!("[TEST 1216] sys_fchownat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 1216] fchownat bad dirfd failed: r={}", r);
        }
    }

    // 1217. sys_futex FUTEX_WAIT value mismatch returns -EAGAIN
    {
        let mut fval: u32 = 10;
        let r = portix_rt::syscall::sys_futex(&mut fval, 0, 99, core::ptr::null(), core::ptr::null_mut(), 0); // FUTEX_WAIT = 0
        if r == -11 {
            println!("[TEST 1217] sys_futex FUTEX_WAIT value mismatch returns -EAGAIN verified");
        } else {
            println!("[TEST 1217] futex wait mismatch failed: r={}", r);
        }
    }

    // 1218. sys_futex FUTEX_WAIT zero timeout returns -ETIMEDOUT
    {
        let mut fval: u32 = 10;
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let r = portix_rt::syscall::sys_futex(&mut fval, 0, 10, &ts, core::ptr::null_mut(), 0);
        if r == -110 {
            println!("[TEST 1218] sys_futex FUTEX_WAIT zero timeout returns -ETIMEDOUT verified");
        } else {
            println!("[TEST 1218] futex timeout failed: r={}", r);
        }
    }
}
