//! Envoltorios de las llamadas Linux de IPC, temporizadores, colas, xattr, ptrace y montajes.
//!
//! Separado de `syscall.rs` sin cambios en el código (T-267).

use super::*;

pub fn sys_shmget(key: i32, size: usize, shmflg: i32) -> i32 {
    unsafe { syscall!(SYS_SHMGET, key as u64, size as u64, shmflg as u64) as i32 }
}

pub fn sys_shmat(shmid: i32, shmaddr: usize, shmflg: i32) -> usize {
    unsafe { syscall!(SYS_SHMAT, shmid as u64, shmaddr as u64, shmflg as u64) as usize }
}

pub fn sys_shmdt(shmaddr: usize) -> i32 {
    unsafe { syscall!(SYS_SHMDT, shmaddr as u64) as i32 }
}

pub fn sys_shmctl(shmid: i32, cmd: i32, buf: *mut ShmidDs) -> i32 {
    unsafe { syscall!(SYS_SHMCTL, shmid as u64, cmd as u64, buf as u64) as i32 }
}

pub fn sys_semget(key: i32, nsems: i32, semflg: i32) -> i32 {
    unsafe { syscall!(SYS_SEMGET, key as u64, nsems as u64, semflg as u64) as i32 }
}

pub fn sys_semop(semid: i32, sops: *const Sembuf, nsops: usize) -> i32 {
    unsafe { syscall!(SYS_SEMOP, semid as u64, sops as u64, nsops as u64) as i32 }
}

pub fn sys_semctl(semid: i32, semnum: i32, cmd: i32, arg: usize) -> i32 {
    unsafe { syscall!(SYS_SEMCTL, semid as u64, semnum as u64, cmd as u64, arg as u64) as i32 }
}

pub fn sys_msgget(key: i32, msgflg: i32) -> i32 {
    unsafe { syscall!(SYS_MSGGET, key as u64, msgflg as u64) as i32 }
}

pub fn sys_msgsnd(msqid: i32, msgp: *const u8, msgsz: usize, msgflg: i32) -> i32 {
    unsafe { syscall!(SYS_MSGSND, msqid as u64, msgp as u64, msgsz as u64, msgflg as u64) as i32 }
}

pub fn sys_msgrcv(msqid: i32, msgp: *mut u8, msgsz: usize, msgtyp: i64, msgflg: i32) -> i64 {
    unsafe { syscall!(SYS_MSGRCV, msqid as u64, msgp as u64, msgsz as u64, msgtyp as u64, msgflg as u64) as i64 }
}

pub fn sys_msgctl(msqid: i32, cmd: i32, buf: *mut MsqidDs) -> i32 {
    unsafe { syscall!(SYS_MSGCTL, msqid as u64, cmd as u64, buf as u64) as i32 }
}

pub fn sys_timer_create(clockid: i32, sevp: *const u8, timerid: *mut i32) -> i32 {
    unsafe { syscall!(SYS_TIMER_CREATE, clockid as u64, sevp as u64, timerid as u64) as i32 }
}

pub fn sys_timer_settime(timerid: i32, flags: i32, new_value: *const ITimerSpec, old_value: *mut ITimerSpec) -> i32 {
    unsafe { syscall!(SYS_TIMER_SETTIME, timerid as u64, flags as u64, new_value as u64, old_value as u64) as i32 }
}

pub fn sys_timer_gettime(timerid: i32, curr_value: *mut ITimerSpec) -> i32 {
    unsafe { syscall!(SYS_TIMER_GETTIME, timerid as u64, curr_value as u64) as i32 }
}

pub fn sys_timer_getoverrun(timerid: i32) -> i32 {
    unsafe { syscall!(SYS_TIMER_GETOVERRUN, timerid as u64) as i32 }
}

pub fn sys_timer_delete(timerid: i32) -> i32 {
    unsafe { syscall!(SYS_TIMER_DELETE, timerid as u64) as i32 }
}



pub fn sys_futex_waitv(waiters: *const FutexWaitv, nr_futexes: u32, flags: u32, timeout: *const Timespec, clockid: i32) -> i32 {
    unsafe { syscall!(SYS_FUTEX_WAITV, waiters as u64, nr_futexes as u64, flags as u64, timeout as u64, clockid as u64) as i32 }
}

pub fn sys_mlock2(start: usize, len: usize, flags: i32) -> i32 {
    unsafe { syscall!(SYS_MLOCK2, start as u64, len as u64, flags as u64) as i32 }
}

pub fn sys_ioprio_get(which: i32, who: i32) -> i32 {
    unsafe { syscall!(SYS_IOPRIO_GET, which as u64, who as u64) as i32 }
}

pub fn sys_ioprio_set(which: i32, who: i32, ioprio: i32) -> i32 {
    unsafe { syscall!(SYS_IOPRIO_SET, which as u64, who as u64, ioprio as u64) as i32 }
}

pub fn sys_sched_rr_get_interval(pid: i32, interval: *mut Timespec) -> i32 {
    unsafe { syscall!(SYS_SCHED_RR_GET_INTERVAL, pid as u64, interval as u64) as i32 }
}

pub fn sys_get_robust_list(pid: i32, head_ptr: *mut usize, len_ptr: *mut usize) -> i32 {
    unsafe { syscall!(SYS_GET_ROBUST_LIST, pid as u64, head_ptr as u64, len_ptr as u64) as i32 }
}

pub fn sys_set_robust_list(head_ptr: usize, len: usize) -> i32 {
    unsafe { syscall!(SYS_SET_ROBUST_LIST, head_ptr as u64, len as u64) as i32 }
}

pub fn sys_restart_syscall() -> i32 {
    unsafe { syscall!(SYS_RESTART_SYSCALL) as i32 }
}

pub fn sys_kexec_load(entry: usize, nr_segments: usize, segments: *const u8, flags: usize) -> i32 {
    unsafe { syscall!(SYS_KEXEC_LOAD, entry as u64, nr_segments as u64, segments as u64, flags as u64) as i32 }
}

pub fn sys_kexec_file_load(kernel_fd: i32, initrd_fd: i32, cmdline_len: usize, cmdline: *const u8, flags: usize) -> i32 {
    unsafe { syscall!(SYS_KEXEC_FILE_LOAD, kernel_fd as u64, initrd_fd as u64, cmdline_len as u64, cmdline as u64, flags as u64) as i32 }
}

pub fn sys_pkey_mprotect(start: usize, len: usize, prot: i32, pkey: i32) -> i32 {
    unsafe { syscall!(SYS_PKEY_MPROTECT, start as u64, len as u64, prot as u64, pkey as u64) as i32 }
}

pub fn sys_pkey_alloc(flags: u32, access_rights: u32) -> i32 {
    unsafe { syscall!(SYS_PKEY_ALLOC, flags as u64, access_rights as u64) as i32 }
}

pub fn sys_pkey_free(pkey: i32) -> i32 {
    unsafe { syscall!(SYS_PKEY_FREE, pkey as u64) as i32 }
}

pub fn sys_rseq(rseq: *mut Rseq, rseq_len: u32, flags: i32, sig: u32) -> i32 {
    unsafe { syscall!(SYS_RSEQ, rseq as u64, rseq_len as u64, flags as u64, sig as u64) as i32 }
}

pub fn sys_io_uring_setup(entries: u32, params: *mut IoUringParams) -> i32 {
    unsafe { syscall!(SYS_IO_URING_SETUP, entries as u64, params as u64) as i32 }
}

pub fn sys_io_uring_enter(fd: i32, to_submit: u32, min_complete: u32, flags: u32, sig: *const u8) -> i32 {
    unsafe { syscall!(SYS_IO_URING_ENTER, fd as u64, to_submit as u64, min_complete as u64, flags as u64, sig as u64) as i32 }
}

pub fn sys_io_uring_register(fd: i32, opcode: u32, arg: *const u8, nr_args: u32) -> i32 {
    unsafe { syscall!(SYS_IO_URING_REGISTER, fd as u64, opcode as u64, arg as u64, nr_args as u64) as i32 }
}

pub fn sys_preadv2(fd: i32, iov: *const IoVec, iovcnt: i32, offset: i64, flags: i32) -> i64 {
    unsafe { syscall!(SYS_PREADV2, fd as u64, iov as u64, iovcnt as u64, offset as u64, flags as u64) as i64 }
}

pub fn sys_pwritev2(fd: i32, iov: *const IoVec, iovcnt: i32, offset: i64, flags: i32) -> i64 {
    unsafe { syscall!(SYS_PWRITEV2, fd as u64, iov as u64, iovcnt as u64, offset as u64, flags as u64) as i64 }
}

pub fn sys_setdomainname(name: *const u8, len: usize) -> i32 {
    unsafe { syscall!(SYS_SETDOMAINNAME, name as u64, len as u64) as i32 }
}

pub fn sys_swapon(path: *const u8, flags: i32) -> i32 {
    unsafe { syscall!(SYS_SWAPON, path as u64, flags as u64) as i32 }
}

pub fn sys_swapoff(path: *const u8) -> i32 {
    unsafe { syscall!(SYS_SWAPOFF, path as u64) as i32 }
}

pub fn sys_ioperm(from: usize, num: usize, turn_on: i32) -> i32 {
    unsafe { syscall!(SYS_IOPERM, from as u64, num as u64, turn_on as u64) as i32 }
}

pub fn sys_iopl(level: i32) -> i32 {
    unsafe { syscall!(SYS_IOPL, level as u64) as i32 }
}

pub fn sys_userfaultfd(flags: i32) -> i32 {
    unsafe { syscall!(SYS_USERFAULTFD, flags as u64) as i32 }
}

pub fn sys_mq_open(name: *const u8, oflag: i32, mode: u32, attr: *const MqAttr) -> i32 {
    unsafe { syscall!(SYS_MQ_OPEN, name as u64, oflag as u64, mode as u64, attr as u64) as i32 }
}

pub fn sys_mq_unlink(name: *const u8) -> i32 {
    unsafe { syscall!(SYS_MQ_UNLINK, name as u64) as i32 }
}

pub fn sys_mq_timedsend(mqdes: i32, msg_ptr: *const u8, msg_len: usize, msg_prio: u32, abs_timeout: *const Timespec) -> i32 {
    unsafe { syscall!(SYS_MQ_TIMEDSEND, mqdes as u64, msg_ptr as u64, msg_len as u64, msg_prio as u64, abs_timeout as u64) as i32 }
}

pub fn sys_mq_timedreceive(mqdes: i32, msg_ptr: *mut u8, msg_len: usize, msg_prio: *mut u32, abs_timeout: *const Timespec) -> i32 {
    unsafe { syscall!(SYS_MQ_TIMEDRECEIVE, mqdes as u64, msg_ptr as u64, msg_len as u64, msg_prio as u64, abs_timeout as u64) as i32 }
}

pub fn sys_mq_notify(mqdes: i32, sevp: *const u8) -> i32 {
    unsafe { syscall!(SYS_MQ_NOTIFY, mqdes as u64, sevp as u64) as i32 }
}

pub fn sys_mq_getsetattr(mqdes: i32, newattr: *const MqAttr, oldattr: *mut MqAttr) -> i32 {
    unsafe { syscall!(SYS_MQ_GETSETATTR, mqdes as u64, newattr as u64, oldattr as u64) as i32 }
}

pub fn sys_set_thread_area(u_info: *mut UserDesc) -> i32 {
    unsafe { syscall!(SYS_SET_THREAD_AREA, u_info as u64) as i32 }
}

pub fn sys_get_thread_area(u_info: *mut UserDesc) -> i32 {
    unsafe { syscall!(SYS_GET_THREAD_AREA, u_info as u64) as i32 }
}

pub fn sys_set_tid_address(tidptr: *mut i32) -> i32 {
    unsafe { syscall!(SYS_SET_TID_ADDRESS, tidptr as u64) as i32 }
}

pub fn sys_fanotify_init(flags: u32, event_f_flags: u32) -> i32 {
    unsafe { syscall!(SYS_FANOTIFY_INIT, flags as u64, event_f_flags as u64) as i32 }
}

pub fn sys_fanotify_mark(fanotify_fd: i32, flags: u32, mask: u64, dfd: i32, pathname: *const u8) -> i32 {
    unsafe { syscall!(SYS_FANOTIFY_MARK, fanotify_fd as u64, flags as u64, mask, dfd as u64, pathname as u64) as i32 }
}

pub fn sys_name_to_handle_at(dfd: i32, name: *const u8, handle: *mut FileHandle, mnt_id: *mut i32, flags: i32) -> i32 {
    unsafe { syscall!(SYS_NAME_TO_HANDLE_AT, dfd as u64, name as u64, handle as u64, mnt_id as u64, flags as u64) as i32 }
}

pub fn sys_open_by_handle_at(mountdirfd: i32, handle: *const FileHandle, flags: i32) -> i32 {
    unsafe { syscall!(SYS_OPEN_BY_HANDLE_AT, mountdirfd as u64, handle as u64, flags as u64) as i32 }
}

pub fn sys_finit_module(fd: i32, uargs: *const u8, flags: i32) -> i32 {
    unsafe { syscall!(SYS_FINIT_MODULE, fd as u64, uargs as u64, flags as u64) as i32 }
}

pub fn sys_remap_file_pages(start: usize, size: usize, prot: u32, pgoff: usize, flags: u32) -> i32 {
    unsafe { syscall!(SYS_REMAP_FILE_PAGES, start as u64, size as u64, prot as u64, pgoff as u64, flags as u64) as i32 }
}

pub fn sys_sendfile(out_fd: i32, in_fd: i32, offset: *mut usize, count: usize) -> i64 {
    unsafe { syscall!(SYS_SENDFILE, out_fd as u64, in_fd as u64, offset as u64, count as u64) as i64 }
}

pub fn sys_connect(sockfd: i32, addr: *const u8, addrlen: u32) -> i32 {
    unsafe { syscall!(SYS_CONNECT, sockfd as u64, addr as u64, addrlen as u64) as i32 }
}

pub fn sys_listen(sockfd: i32, backlog: i32) -> i32 {
    unsafe { syscall!(SYS_LISTEN, sockfd as u64, backlog as u64) as i32 }
}

pub fn sys_accept(sockfd: i32, addr: *mut u8, addrlen: *mut u32) -> i32 {
    unsafe { syscall!(SYS_ACCEPT, sockfd as u64, addr as u64, addrlen as u64) as i32 }
}

pub fn sys_accept4(sockfd: i32, addr: *mut u8, addrlen: *mut u32, flags: i32) -> i32 {
    unsafe { syscall!(SYS_ACCEPT4, sockfd as u64, addr as u64, addrlen as u64, flags as u64) as i32 }
}

pub fn sys_inotify_init() -> i32 {
    unsafe { syscall!(SYS_INOTIFY_INIT) as i32 }
}

pub fn sys_inotify_init1(flags: i32) -> i32 {
    unsafe { syscall!(SYS_INOTIFY_INIT1, flags as u64) as i32 }
}

pub fn sys_inotify_add_watch(fd: i32, pathname: *const u8, mask: u32) -> i32 {
    unsafe { syscall!(SYS_INOTIFY_ADD_WATCH, fd as u64, pathname as u64, mask as u64) as i32 }
}

pub fn sys_inotify_rm_watch(fd: i32, wd: i32) -> i32 {
    unsafe { syscall!(SYS_INOTIFY_RM_WATCH, fd as u64, wd as u64) as i32 }
}

pub fn sys_setxattr(path: *const u8, name: *const u8, val: *const u8, size: usize, flags: i32) -> i32 {
    unsafe { syscall!(SYS_SETXATTR, path as u64, name as u64, val as u64, size as u64, flags as u64) as i32 }
}

pub fn sys_getxattr(path: *const u8, name: *const u8, val: *mut u8, size: usize) -> i64 {
    unsafe { syscall!(SYS_GETXATTR, path as u64, name as u64, val as u64, size as u64) as i64 }
}

pub fn sys_listxattr(path: *const u8, list: *mut u8, size: usize) -> i64 {
    unsafe { syscall!(SYS_LISTXATTR, path as u64, list as u64, size as u64) as i64 }
}

pub fn sys_removexattr(path: *const u8, name: *const u8) -> i32 {
    unsafe { syscall!(SYS_REMOVEXATTR, path as u64, name as u64) as i32 }
}

pub fn sys_fsetxattr(fd: i32, name: *const u8, val: *const u8, size: usize, flags: i32) -> i32 {
    unsafe { syscall!(SYS_FSETXATTR, fd as u64, name as u64, val as u64, size as u64, flags as u64) as i32 }
}

pub fn sys_fgetxattr(fd: i32, name: *const u8, val: *mut u8, size: usize) -> i64 {
    unsafe { syscall!(SYS_FGETXATTR, fd as u64, name as u64, val as u64, size as u64) as i64 }
}

pub fn sys_flistxattr(fd: i32, list: *mut u8, size: usize) -> i64 {
    unsafe { syscall!(SYS_FLISTXATTR, fd as u64, list as u64, size as u64) as i64 }
}

pub fn sys_fremovexattr(fd: i32, name: *const u8) -> i32 {
    unsafe { syscall!(SYS_FREMOVEXATTR, fd as u64, name as u64) as i32 }
}

pub fn sys_lsetxattr(path: *const u8, name: *const u8, val: *const u8, size: usize, flags: i32) -> i32 {
    unsafe { syscall!(SYS_LSETXATTR, path as u64, name as u64, val as u64, size as u64, flags as u64) as i32 }
}

pub fn sys_lgetxattr(path: *const u8, name: *const u8, val: *mut u8, size: usize) -> i64 {
    unsafe { syscall!(SYS_LGETXATTR, path as u64, name as u64, val as u64, size as u64) as i64 }
}

pub fn sys_llistxattr(path: *const u8, list: *mut u8, size: usize) -> i64 {
    unsafe { syscall!(SYS_LLISTXATTR, path as u64, list as u64, size as u64) as i64 }
}

pub fn sys_lremovexattr(path: *const u8, name: *const u8) -> i32 {
    unsafe { syscall!(SYS_LREMOVEXATTR, path as u64, name as u64) as i32 }
}

pub fn sys_mknodat(dfd: i32, filename: *const u8, mode: u32, dev: u64) -> i32 {
    unsafe { syscall!(SYS_MKNODAT, dfd as u64, filename as u64, mode as u64, dev) as i32 }
}

pub fn sys_futimesat(dfd: i32, filename: *const u8, times: *const u8) -> i32 {
    unsafe { syscall!(SYS_FUTIMESAT, dfd as u64, filename as u64, times as u64) as i32 }
}

pub fn sys_select(nfds: i32, readfds: usize, writefds: usize, exceptfds: usize, timeout: usize) -> i32 {
    unsafe { syscall!(SYS_SELECT, nfds as u64, readfds as u64, writefds as u64, exceptfds as u64, timeout as u64) as i32 }
}

pub fn sys_pselect6(nfds: i32, readfds: usize, writefds: usize, exceptfds: usize, timeout: usize, sigmask: usize) -> i32 {
    unsafe { syscall!(SYS_PSELECT6, nfds as u64, readfds as u64, writefds as u64, exceptfds as u64, timeout as u64, sigmask as u64) as i32 }
}

pub fn sys_adjtimex(buf: *mut u8) -> i32 {
    unsafe { syscall!(SYS_ADJTIMEX, buf as u64) as i32 }
}

pub fn sys_clock_adjtime(clk_id: i32, buf: *mut u8) -> i32 {
    unsafe { syscall!(SYS_CLOCK_ADJTIME, clk_id as u64, buf as u64) as i32 }
}

pub fn sys_migrate_pages(pid: i32, maxnode: usize, old_nodes: *const u8, new_nodes: *const u8) -> i64 {
    unsafe { syscall!(SYS_MIGRATE_PAGES, pid as u64, maxnode as u64, old_nodes as u64, new_nodes as u64) as i64 }
}

pub fn sys_move_pages(pid: i32, count: usize, pages: *const usize, nodes: *const i32, status: *mut i32, flags: i32) -> i64 {
    unsafe { syscall!(SYS_MOVE_PAGES, pid as u64, count as u64, pages as u64, nodes as u64, status as u64, flags as u64) as i64 }
}

pub fn sys_quotactl_fd(fd: i32, cmd: u32, id: i32, addr: usize) -> i32 {
    unsafe { syscall!(SYS_QUOTACTL_FD, fd as u64, cmd as u64, id as u64, addr as u64) as i32 }
}

pub fn sys_execveat(dirfd: i32, pathname: *const u8, argv: *const *const u8, envp: *const *const u8, flags: i32) -> i32 {
    unsafe { syscall!(SYS_EXECVEAT, dirfd as u64, pathname as u64, argv as u64, envp as u64, flags as u64) as i32 }
}

pub fn sys_perf_event_open(attr: usize, pid: i32, cpu: i32, group_fd: i32, flags: u64) -> i64 {
    unsafe { syscall!(SYS_PERF_EVENT_OPEN, attr as u64, pid as u64, cpu as u64, group_fd as u64, flags) as i64 }
}

pub fn sys_bpf(cmd: i32, uattr: usize, size: u32) -> i64 {
    unsafe { syscall!(SYS_BPF, cmd as u64, uattr as u64, size as u64) as i64 }
}

pub fn sys_mount_setattr(dfd: i32, path: *const u8, flags: u32, uattr: usize, usize_val: usize) -> i32 {
    unsafe { syscall!(SYS_MOUNT_SETATTR, dfd as u64, path as u64, flags as u64, uattr as u64, usize_val as u64) as i32 }
}

pub fn sys_set_mempolicy_home_node(start: usize, len: usize, home_node: u64, flags: u64) -> i32 {
    unsafe { syscall!(SYS_SET_MEMPOLICY_HOME_NODE, start as u64, len as u64, home_node, flags) as i32 }
}

pub fn sys_cachestat(fd: i32, cstat_range: usize, cstat: usize, flags: u32) -> i32 {
    unsafe { syscall!(SYS_CACHESTAT, fd as u64, cstat_range as u64, cstat as u64, flags as u64) as i32 }
}

pub fn sys_sigaltstack(uss: usize, uoss: usize) -> i32 {
    unsafe { syscall!(SYS_SIGALTSTACK, uss as u64, uoss as u64) as i32 }
}

pub fn sys_rt_sigsuspend(unewset: usize, sigsetsize: usize) -> i32 {
    unsafe { syscall!(SYS_RT_SIGSUSPEND, unewset as u64, sigsetsize as u64) as i32 }
}

pub fn sys_rt_sigpending(uset: usize, sigsetsize: usize) -> i32 {
    unsafe { syscall!(SYS_RT_SIGPENDING, uset as u64, sigsetsize as u64) as i32 }
}

pub fn sys_rt_sigqueueinfo(pid: i32, sig: i32, uinfo: usize) -> i32 {
    unsafe { syscall!(SYS_RT_SIGQUEUEINFO, pid as u64, sig as u64, uinfo as u64) as i32 }
}

pub fn sys_rt_sigtimedwait(uthese: usize, uinfo: usize, uts: usize, sigsetsize: usize) -> i32 {
    unsafe { syscall!(SYS_RT_SIGTIMEDWAIT, uthese as u64, uinfo as u64, uts as u64, sigsetsize as u64) as i32 }
}

pub fn sys_arch_prctl(code: i32, addr: usize) -> i32 {
    unsafe { syscall!(SYS_ARCH_PRCTL, code as u64, addr as u64) as i32 }
}

pub fn sys_flock(fd: i32, operation: i32) -> i32 {
    unsafe { syscall!(SYS_FLOCK, fd as u64, operation as u64) as i32 }
}

pub fn sys_lchown(path: *const u8, owner: u32, group: u32) -> i32 {
    unsafe { syscall!(SYS_LCHOWN, path as u64, owner as u64, group as u64) as i32 }
}

pub fn sys_utimes(path: *const u8, times: *const Timespec) -> i32 {
    unsafe { syscall!(SYS_UTIMES, path as u64, times as u64) as i32 }
}

pub fn sys_chroot(path: *const u8) -> i32 {
    unsafe { syscall!(SYS_CHROOT, path as u64) as i32 }
}

pub fn sys_getdomainname(name: *mut u8, len: usize) -> i32 {
    unsafe { syscall!(SYS_GETDOMAINNAME, name as u64, len as u64) as i32 }
}

pub fn sys_eventfd(initval: u32) -> i64 {
    unsafe { syscall!(SYS_EVENTFD, initval as u64) as i64 }
}

pub fn sys_rt_tgsigqueueinfo(tgid: i32, tid: i32, sig: i32, uinfo: usize) -> i32 {
    unsafe { syscall!(SYS_RT_TGSIGQUEUEINFO, tgid as u64, tid as u64, sig as u64, uinfo as u64) as i32 }
}

pub fn sys_recvmmsg(sockfd: i32, msgvec: usize, vlen: u32, flags: u32, timeout: usize) -> i32 {
    unsafe { syscall!(SYS_RECVMMSG, sockfd as u64, msgvec as u64, vlen as u64, flags as u64, timeout as u64) as i32 }
}

pub fn sys_sendmmsg(sockfd: i32, msgvec: usize, vlen: u32, flags: u32) -> i32 {
    unsafe { syscall!(SYS_SENDMMSG, sockfd as u64, msgvec as u64, vlen as u64, flags as u64) as i32 }
}

pub fn sys_process_vm_readv(pid: i32, lvec: usize, liovcnt: usize, rvec: usize, riovcnt: usize, flags: u64) -> i64 {
    unsafe { syscall!(SYS_PROCESS_VM_READV, pid as u64, lvec as u64, liovcnt as u64, rvec as u64, riovcnt as u64, flags) as i64 }
}

pub fn sys_process_vm_writev(pid: i32, lvec: usize, liovcnt: usize, rvec: usize, riovcnt: usize, flags: u64) -> i64 {
    unsafe { syscall!(SYS_PROCESS_VM_WRITEV, pid as u64, lvec as u64, liovcnt as u64, rvec as u64, riovcnt as u64, flags) as i64 }
}

pub fn sys_semtimedop(semid: i32, sops: usize, nsops: usize, timeout: usize) -> i32 {
    unsafe { syscall!(SYS_SEMTIMEDOP, semid as u64, sops as u64, nsops as u64, timeout as u64) as i32 }
}

pub fn sys_acct(filename: *const u8) -> i32 {
    unsafe { syscall!(SYS_ACCT, filename as u64) as i32 }
}

pub fn sys_ustat(dev: u32, ubuf: usize) -> i32 {
    unsafe { syscall!(SYS_USTAT, dev as u64, ubuf as u64) as i32 }
}

pub fn sys_syslog(action_type: i32, bufp: usize, len: i32) -> i32 {
    unsafe { syscall!(SYS_SYSLOG, action_type as u64, bufp as u64, len as u64) as i32 }
}

pub fn sys_vhangup() -> i32 {
    unsafe { syscall!(SYS_VHANGUP) as i32 }
}

pub fn sys_modify_ldt(func: i32, ptr: usize, bytecount: usize) -> i32 {
    unsafe { syscall!(SYS_MODIFY_LDT, func as u64, ptr as u64, bytecount as u64) as i32 }
}

pub fn sys_setfsuid(fsuid: u32) -> i32 {
    unsafe { syscall!(SYS_SETFSUID, fsuid as u64) as i32 }
}

pub fn sys_setfsgid(fsgid: u32) -> i32 {
    unsafe { syscall!(SYS_SETFSGID, fsgid as u64) as i32 }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct UserRegs {
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub rbp: u64,
    pub rbx: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9:  u64,
    pub r8:  u64,
    pub rax: u64,
    pub rcx: u64,
    pub rdx: u64,
    pub rsi: u64,
    pub rdi: u64,
    pub orig_rax: u64,
    pub rip: u64,
    pub cs:  u64,
    pub eflags: u64,
    pub rsp: u64,
    pub ss:  u64,
    pub fs_base: u64,
    pub gs_base: u64,
    pub ds:  u64,
    pub es:  u64,
    pub fs:  u64,
    pub gs:  u64,
}

pub const PTRACE_TRACEME: i64 = 0;
pub const PTRACE_PEEKTEXT: i64 = 1;
pub const PTRACE_PEEKDATA: i64 = 2;
pub const PTRACE_POKETEXT: i64 = 4;
pub const PTRACE_POKEDATA: i64 = 5;
pub const PTRACE_CONT: i64 = 7;
pub const PTRACE_KILL: i64 = 8;
pub const PTRACE_SINGLESTEP: i64 = 9;
pub const PTRACE_GETREGS: i64 = 12;
pub const PTRACE_SETREGS: i64 = 13;
pub const PTRACE_ATTACH: i64 = 16;
pub const PTRACE_DETACH: i64 = 17;
// [CICLO v6.x] Extensiones de Portix: vigilancia por hardware (DR0-DR3).
// `data` para SETWATCHPOINT = código de longitud DR7 | (código de acceso << 8)
pub const PTRACE_SETWATCHPOINT: i64 = 0x50;
pub const PTRACE_CLEARWATCHPOINTS: i64 = 0x51;
pub const PTRACE_GETWATCHPOINTS: i64 = 0x52;
// [CICLO v6.x] Breakpoints condicionales: la condición se evalúa en el KERNEL
// al disparar el trap y, si no se cumple, el objetivo reanuda sin despertar al
// trazador (semántica de `break ... if`).
pub const PTRACE_SETBPCOND: i64 = 0x53;
pub const PTRACE_GETBPCOND: i64 = 0x54;
pub const PTRACE_CLEARBPCOND: i64 = 0x55;
pub const PTRACE_SETBPCIGNORE: i64 = 0x56;
pub const PTRACE_SETBPCOND2: i64 = 0x57;
pub const PTRACE_SETBPCONDN: i64 = 0x58;
/// [FRENTE C] Última parada por #DB: DR6, ranura que disparó, dirección vigilada,
/// código de longitud y RIP (40 bytes, ver `TrapInfo`).
pub const PTRACE_GETTRAPINFO: i64 = 0x59;

/// Información de la última parada por #DB publicada por `PTRACE_GETTRAPINFO`.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct TrapInfo {
    pub dr6: u64,
    /// 0-3 = ranura DRn que disparó; 0xFF = no fue un punto de vigilancia.
    pub slot: u64,
    pub watch_addr: u64,
    pub len_code: u64,
    pub rip: u64,
}

/// Reparte el intervalo [addr, addr+len) en trozos alineados de 8/4/2/1 bytes,
/// que es lo único que el hardware x86-64 sabe vigilar (DR7.LENn exige que la
/// dirección esté alineada a la longitud). Devuelve `None` si hacen falta más
/// de `max_slots` ranuras.
pub fn split_watch_range(addr: u64, len: u64, max_slots: usize) -> Option<alloc::vec::Vec<(u64, u64)>> {
    let mut out = alloc::vec::Vec::new();
    let (mut a, end) = (addr, addr.checked_add(len)?);
    while a < end {
        let remaining = end - a;
        let mut tam = 8u64;
        while tam > 1 && (a % tam != 0 || tam > remaining) { tam /= 2; }
        out.push((a, tam));
        if out.len() > max_slots { return None; }
        a += tam;
    }
    Some(out)
}

/// Registros direccionables por una condición (mismo orden que el kernel).
pub const CREG_RAX: u32 = 0;
pub const CREG_RBX: u32 = 1;
pub const CREG_RCX: u32 = 2;
pub const CREG_RDX: u32 = 3;
pub const CREG_RSI: u32 = 4;
pub const CREG_RDI: u32 = 5;
pub const CREG_RBP: u32 = 6;
pub const CREG_RSP: u32 = 7;
pub const CREG_R8: u32 = 8;
pub const CREG_R9: u32 = 9;
pub const CREG_R10: u32 = 10;
pub const CREG_R11: u32 = 11;
pub const CREG_R12: u32 = 12;
pub const CREG_R13: u32 = 13;
pub const CREG_R14: u32 = 14;
pub const CREG_R15: u32 = 15;
pub const CREG_RIP: u32 = 16;
pub const CREG_RFLAGS: u32 = 17;
/// Pseudo-registro: la dirección que disparó el trap (para rangos sobre lo vigilado).
pub const CREG_ADDR: u32 = 18;

pub const COP_EQ: u32 = 0;
pub const COP_NE: u32 = 1;
pub const COP_LT: u32 = 2;
pub const COP_LE: u32 = 3;
pub const COP_GT: u32 = 4;
pub const COP_GE: u32 = 5;

/// Especificación de una condición de parada (16 bytes, layout del kernel).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BpCond {
    pub reg: u32,
    pub op: u32,
    pub value: u64,
}

/// Forma heredada de dos cláusulas unidas por Y lógico (40 bytes): es el layout
/// que viaja en `PTRACE_SETBPCOND2` (`--rangetest` del depurador). El kernel lo
/// envuelve sobre el lenguaje general de cuatro cláusulas en dos grupos.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BpCond2 {
    pub n: u32,
    pub _pad: u32,
    pub reg: u32,
    pub op: u32,
    pub value: u64,
    pub reg2: u32,
    pub op2: u32,
    pub value2: u64,
}

/// Cláusula de una condición: comparación `reg op value`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CondClause {
    pub reg: u32,
    pub op: u32,
    pub value: u64,
}

/// Especificación general del lenguaje de condiciones (72 bytes): hasta cuatro
/// cláusulas repartidas en dos grupos; Y dentro de un grupo, O entre grupos.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BpCondN {
    pub n: u32,
    pub g2: u32,
    pub clauses: [CondClause; 4],
}

/// Estado observado de una condición (80 bytes, layout idéntico al del kernel):
/// contadores del kernel, forma de la condición y sus cuatro cláusulas.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BpCondStat {
    pub hits: u32,
    pub skips: u32,
    pub ignore: u32,
    pub n: u8,
    pub g2: u8,
    pub _pad: [u8; 2],
    pub clauses: [CondClause; 4],
}

pub const fn dr7_len_code(len: u64) -> u64 {
    match len { 1 => 0, 2 => 1, 4 => 3, _ => 2 }
}
/// Código DR7 de acceso: 1 = escritura, 3 = lectura/escritura
pub const DR7_RW_EXEC: u64 = 0;
pub const DR7_RW_WRITE: u64 = 1;
pub const DR7_RW_RW: u64 = 3;

/// Empaqueta la configuración de PTRACE_SETWATCHPOINT: código de longitud en el
/// byte bajo y código de acceso en el siguiente (formato que consume el kernel).
pub const fn watch_cfg(len: u64, rw: u64) -> usize {
    (dr7_len_code(len) | (rw << 8)) as usize
}

pub fn sys_ptrace(request: i64, pid: i64, addr: usize, data: usize) -> i64 {
    unsafe { syscall!(SYS_PTRACE, request as u64, pid as u64, addr as u64, data as u64) as i64 }
}

pub fn sys_mount(dev_name: *const u8, dir_name: *const u8, fstype: *const u8, flags: u64, data: usize) -> i32 {
    unsafe { syscall!(SYS_MOUNT, dev_name as u64, dir_name as u64, fstype as u64, flags, data as u64) as i32 }
}

pub fn sys_umount2(target: *const u8, flags: i32) -> i32 {
    unsafe { syscall!(SYS_UMOUNT2, target as u64, flags as u64) as i32 }
}
