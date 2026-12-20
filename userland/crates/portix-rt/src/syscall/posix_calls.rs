//! Envoltorios de las llamadas POSIX y Linux de ficheros, tiempo, planificación y memoria.
//!
//! Separado de `syscall.rs` sin cambios en el código (T-267).

use super::*;

pub fn sys_pread64(fd: i32, buf: *mut u8, count: usize, offset: i64) -> i64 {
    unsafe { syscall!(SYS_PREAD64, fd as u64, buf as u64, count as u64, offset as u64) as i64 }
}

pub fn sys_pwrite64(fd: i32, buf: *const u8, count: usize, offset: i64) -> i64 {
    unsafe { syscall!(SYS_PWRITE64, fd as u64, buf as u64, count as u64, offset as u64) as i64 }
}

pub fn sys_mprotect(addr: *mut u8, len: usize, prot: i32) -> i64 {
    unsafe { syscall!(SYS_MPROTECT, addr as u64, len as u64, prot as u64) as i64 }
}

pub fn sys_socketpair(domain: i32, sock_type: i32, protocol: i32, sv: *mut i32) -> i64 {
    unsafe { syscall!(SYS_SOCKETPAIR, domain as u64, sock_type as u64, protocol as u64, sv as u64) as i64 }
}

pub fn sys_gettid() -> u64 {
    unsafe { syscall!(SYS_GETTID) }
}

pub fn sys_sched_getparam(pid: u64, param: *mut SchedParam) -> i64 {
    unsafe { syscall!(SYS_SCHED_GETPARAM, pid, param as u64) as i64 }
}

pub fn sys_sched_setparam(pid: u64, param: *const SchedParam) -> i64 {
    unsafe { syscall!(SYS_SCHED_SETPARAM, pid, param as u64) as i64 }
}

pub fn sys_sched_getscheduler(pid: u64) -> i64 {
    unsafe { syscall!(SYS_SCHED_GETSCHEDULER, pid) as i64 }
}

pub fn sys_sched_setscheduler(pid: u64, policy: i32, param: *const SchedParam) -> i64 {
    unsafe { syscall!(SYS_SCHED_SETSCHEDULER, pid, policy as u64, param as u64) as i64 }
}

pub fn sys_prctl(option: i32, arg2: u64, arg3: u64, arg4: u64, arg5: u64) -> i64 {
    unsafe { syscall!(SYS_PRCTL, option as u64, arg2, arg3, arg4, arg5) as i64 }
}

pub fn sys_sync() -> i64 {
    unsafe { syscall!(SYS_SYNC) as i64 }
}

pub fn sys_fstatvfs(fd: i32, buf: *mut Statvfs) -> i64 {
    unsafe { syscall!(SYS_FSTATVFS, fd as u64, buf as u64) as i64 }
}

pub fn sys_eventfd2(initval: u32, flags: i32) -> i32 {
    unsafe { syscall!(SYS_EVENTFD2, initval as u64, flags as u64) as i32 }
}

pub fn sys_dup3(oldfd: i32, newfd: i32, flags: i32) -> i64 {
    unsafe { syscall!(SYS_DUP3, oldfd as u64, newfd as u64, flags as u64) as i64 }
}

pub fn sys_tgkill(tgid: i32, tid: i32, sig: i32) -> i64 {
    unsafe { syscall!(SYS_TGKILL, tgid as u64, tid as u64, sig as u64) as i64 }
}

pub fn sys_sched_get_priority_max(policy: i32) -> i64 {
    unsafe { syscall!(SYS_SCHED_GET_PRIORITY_MAX, policy as u64) as i64 }
}

pub fn sys_sched_get_priority_min(policy: i32) -> i64 {
    unsafe { syscall!(SYS_SCHED_GET_PRIORITY_MIN, policy as u64) as i64 }
}

pub fn sys_futex(uaddr: *mut u32, op: i32, val: u32, timeout: *const Timespec, uaddr2: *mut u32, _val3: u32) -> i64 {
    unsafe { syscall!(SYS_FUTEX, uaddr as u64, op as u64, val as u64, timeout as u64, uaddr2 as u64) as i64 }
}

pub fn sys_epoll_create1(flags: i32) -> i64 {
    unsafe { syscall!(SYS_EPOLL_CREATE1, flags as u64) as i64 }
}

pub fn sys_epoll_ctl(epfd: i32, op: i32, fd: i32, event: *const EpollEvent) -> i64 {
    unsafe { syscall!(SYS_EPOLL_CTL, epfd as u64, op as u64, fd as u64, event as u64) as i64 }
}

pub fn sys_epoll_wait(epfd: i32, events: *mut EpollEvent, maxevents: i32, timeout: i32) -> i64 {
    unsafe { syscall!(SYS_EPOLL_WAIT, epfd as u64, events as u64, maxevents as u64, timeout as u64) as i64 }
}

pub fn sys_sysinfo(info: *mut SysInfo) -> i64 {
    unsafe { syscall!(SYS_SYSINFO, info as u64) as i64 }
}

pub fn sys_getrandom(buf: *mut u8, buflen: usize, flags: u32) -> i64 {
    unsafe { syscall!(SYS_GETRANDOM, buf as u64, buflen as u64, flags as u64) as i64 }
}

pub fn sys_openat(dirfd: i32, path: *const u8, flags: u32) -> i64 {
    unsafe { syscall!(SYS_OPENAT, dirfd as u64, path as u64, flags as u64, 0o666u64) as i64 }
}

pub fn sys_mkdirat(dirfd: i32, path: *const u8) -> i32 {
    unsafe { syscall!(SYS_MKDIRAT, dirfd as u64, path as u64, 0o777u64) as i32 }
}

pub fn sys_unlinkat(dirfd: i32, path: *const u8, flags: i32) -> i32 {
    unsafe { syscall!(SYS_UNLINKAT, dirfd as u64, path as u64, flags as u64) as i32 }
}

pub fn sys_readlinkat(dirfd: i32, path: *const u8, buf: *mut u8, bufsiz: usize) -> i64 {
    unsafe { syscall!(SYS_READLINKAT, dirfd as u64, path as u64, buf as u64, bufsiz as u64) as i64 }
}

pub fn sys_fstatat(dirfd: i32, path: *const u8, stat_buf: *mut crate::fs::Stat, flags: i32) -> i32 {
    unsafe { syscall!(SYS_FSTATAT, dirfd as u64, path as u64, stat_buf as u64, flags as u64) as i32 }
}

pub fn sys_ioctl(fd: i32, request: u64, arg: usize) -> i64 {
    unsafe { syscall!(SYS_IOCTL, fd as u64, request, arg as u64) as i64 }
}

pub fn sys_memfd_create(name: *const u8, flags: u32) -> i64 {
    unsafe { syscall!(SYS_MEMFD_CREATE, name as u64, flags as u64) as i64 }
}

pub fn sys_setsockopt(fd: i32, level: i32, optname: i32, optval: *const u8, optlen: u32) -> i64 {
    unsafe { syscall!(SYS_SETSOCKOPT, fd as u64, level as u64, optname as u64, optval as u64, optlen as u64) as i64 }
}

pub fn sys_getsockopt(fd: i32, level: i32, optname: i32, optval: *mut u8, optlen: *mut u32) -> i64 {
    unsafe { syscall!(SYS_GETSOCKOPT, fd as u64, level as u64, optname as u64, optval as u64, optlen as u64) as i64 }
}

pub fn sys_sethostname(name: *const u8, len: usize) -> i64 {
    unsafe { syscall!(SYS_SETHOSTNAME, name as u64, len as u64) as i64 }
}

pub fn sys_gethostname(buf: *mut u8, len: usize) -> i64 {
    unsafe { syscall!(SYS_GETHOSTNAME, buf as u64, len as u64) as i64 }
}

pub fn sys_gettimeofday(tv: *mut TimeVal, tz: *mut TimeZone) -> i64 {
    unsafe { syscall!(SYS_GETTIMEOFDAY, tv as u64, tz as u64) as i64 }
}

pub fn sys_getitimer(which: i32, curr_value: *mut ITimerVal) -> i64 {
    unsafe { syscall!(SYS_GETITIMER, which as u64, curr_value as u64) as i64 }
}

pub fn sys_setitimer(which: i32, new_value: *const ITimerVal, old_value: *mut ITimerVal) -> i64 {
    unsafe { syscall!(SYS_SETITIMER, which as u64, new_value as u64, old_value as u64) as i64 }
}

pub fn sys_mknod(path: *const u8, mode: u32, dev: u64) -> i64 {
    unsafe { syscall!(SYS_MKNOD, path as u64, mode as u64, dev) as i64 }
}

pub fn sys_fchdir(dirfd: i32) -> i64 {
    unsafe { syscall!(SYS_FCHDIR, dirfd as u64) as i64 }
}

pub fn sys_symlinkat(target: *const u8, newdirfd: i32, linkpath: *const u8) -> i64 {
    unsafe { syscall!(SYS_SYMLINKAT, target as u64, newdirfd as u64, linkpath as u64) as i64 }
}

pub fn sys_linkat(olddirfd: i32, oldpath: *const u8, newdirfd: i32, newpath: *const u8, flags: i32) -> i64 {
    unsafe { syscall!(SYS_LINKAT, olddirfd as u64, oldpath as u64, newdirfd as u64, newpath as u64, flags as u64) as i64 }
}

pub fn sys_renameat(olddirfd: i32, oldpath: *const u8, newdirfd: i32, newpath: *const u8) -> i64 {
    unsafe { syscall!(SYS_RENAMEAT, olddirfd as u64, oldpath as u64, newdirfd as u64, newpath as u64) as i64 }
}

pub fn sys_fchmodat(dirfd: i32, path: *const u8, mode: u32, flags: i32) -> i64 {
    unsafe { syscall!(SYS_FCHMODAT, dirfd as u64, path as u64, mode as u64, flags as u64) as i64 }
}

pub fn sys_fchownat(dirfd: i32, path: *const u8, owner: u32, group: u32, flags: i32) -> i64 {
    unsafe { syscall!(SYS_FCHOWNAT, dirfd as u64, path as u64, owner as u64, group as u64, flags as u64) as i64 }
}

pub fn sys_faccessat(dirfd: i32, path: *const u8, mode: i32, flags: i32) -> i64 {
    unsafe { syscall!(SYS_FACCESSAT, dirfd as u64, path as u64, mode as u64, flags as u64) as i64 }
}

pub fn sys_utimensat(dirfd: i32, path: *const u8, times: *const TimeVal, flags: i32) -> i64 {
    unsafe { syscall!(SYS_UTIMENSAT, dirfd as u64, path as u64, times as u64, flags as u64) as i64 }
}

pub fn sys_getrusage(who: i32, usage: *mut RUsage) -> i64 {
    unsafe { syscall!(SYS_GETRUSAGE, who as u64, usage as u64) as i64 }
}

pub fn sys_prlimit64(pid: i32, resource: i32, new_limit: *const RLimit64, old_limit: *mut RLimit64) -> i64 {
    unsafe { syscall!(SYS_PRLIMIT64, pid as u64, resource as u64, new_limit as u64, old_limit as u64) as i64 }
}

pub fn sys_clock_nanosleep(clock_id: i32, flags: i32, req: *const Timespec, rem: *mut Timespec) -> i64 {
    unsafe { syscall!(SYS_CLOCK_NANOSLEEP, clock_id as u64, flags as u64, req as u64, rem as u64) as i64 }
}

pub fn sys_timerfd_create(clockid: i32, flags: i32) -> i64 {
    unsafe { syscall!(SYS_TIMERFD_CREATE, clockid as u64, flags as u64) as i64 }
}

pub fn sys_timerfd_settime(fd: i32, flags: i32, new_value: *const ITimerSpec, old_value: *mut ITimerSpec) -> i64 {
    unsafe { syscall!(SYS_TIMERFD_SETTIME, fd as u64, flags as u64, new_value as u64, old_value as u64) as i64 }
}

pub fn sys_timerfd_gettime(fd: i32, curr_value: *mut ITimerSpec) -> i64 {
    unsafe { syscall!(SYS_TIMERFD_GETTIME, fd as u64, curr_value as u64) as i64 }
}

pub fn sys_signalfd4(fd: i32, mask: *const u64, sizemask: usize, flags: i32) -> i64 {
    unsafe { syscall!(SYS_SIGNALFD4, fd as u64, mask as u64, sizemask as u64, flags as u64) as i64 }
}

pub fn sys_posix_openpt(flags: i32) -> i64 {
    unsafe { syscall!(SYS_POSIX_OPENPT, flags as u64) as i64 }
}

pub fn sys_ptsname_r(fd: i32, buf: *mut u8, buflen: usize) -> i64 {
    unsafe { syscall!(SYS_PTSNAME_R, fd as u64, buf as u64, buflen as u64) as i64 }
}

pub fn sys_fadvise64(fd: i32, offset: i64, len: i64, advice: i32) -> i64 {
    unsafe { syscall!(SYS_FADVISE64, fd as u64, offset as u64, len as u64, advice as u64) as i64 }
}

pub fn sys_fallocate(fd: i32, mode: i32, offset: i64, len: i64) -> i64 {
    unsafe { syscall!(SYS_FALLOCATE, fd as u64, mode as u64, offset as u64, len as u64) as i64 }
}

pub fn sys_membarrier(cmd: i32, flags: u32, cpu_id: i32) -> i64 {
    unsafe { syscall!(SYS_MEMBARRIER, cmd as u64, flags as u64, cpu_id as u64) as i64 }
}

pub fn sys_copy_file_range(fd_in: i32, off_in: *mut i64, fd_out: i32, off_out: *mut i64, len: usize) -> i64 {
    unsafe { syscall!(SYS_COPY_FILE_RANGE, fd_in as u64, off_in as u64, fd_out as u64, off_out as u64, len as u64) as i64 }
}

pub fn sys_splice(fd_in: i32, off_in: *mut i64, fd_out: i32, off_out: *mut i64, len: usize) -> i64 {
    unsafe { syscall!(SYS_SPLICE, fd_in as u64, off_in as u64, fd_out as u64, off_out as u64, len as u64) as i64 }
}

pub fn sys_tee(fd_in: i32, fd_out: i32, len: usize, flags: u32) -> i64 {
    unsafe { syscall!(SYS_TEE, fd_in as u64, fd_out as u64, len as u64, flags as u64) as i64 }
}

pub fn sys_syncfs(fd: i32) -> i64 {
    unsafe { syscall!(SYS_SYNCFS, fd as u64) as i64 }
}

pub fn sys_statx(dirfd: i32, pathname: *const u8, flags: i32, mask: u32, statxbuf: *mut Statx) -> i64 {
    unsafe { syscall!(SYS_STATX, dirfd as u64, pathname as u64, flags as u64, mask as u64, statxbuf as u64) as i64 }
}

pub fn sys_close_range(first: u32, last: u32, flags: u32) -> i64 {
    unsafe { syscall!(SYS_CLOSE_RANGE, first as u64, last as u64, flags as u64) as i64 }
}

pub fn sys_pidfd_open(pid: i32, flags: u32) -> i64 {
    unsafe { syscall!(SYS_PIDFD_OPEN, pid as u64, flags as u64) as i64 }
}

pub fn sys_pidfd_send_signal(pidfd: i32, sig: i32, info: *const usize, flags: u32) -> i64 {
    unsafe { syscall!(SYS_PIDFD_SEND_SIGNAL, pidfd as u64, sig as u64, info as u64, flags as u64) as i64 }
}

pub fn sys_getcpu(cpu: *mut u32, node: *mut u32, tcache: *mut usize) -> i64 {
    unsafe { syscall!(SYS_GETCPU, cpu as u64, node as u64, tcache as u64) as i64 }
}

pub fn sys_mremap(old_address: usize, old_size: usize, new_size: usize, flags: i32, new_address: usize) -> i64 {
    unsafe { syscall!(SYS_MREMAP, old_address as u64, old_size as u64, new_size as u64, flags as u64, new_address as u64) as i64 }
}

pub fn sys_ppoll(fds: *mut PollFd, nfds: usize, tmo_p: *const Timespec, sigmask: *const u64) -> i64 {
    unsafe { syscall!(SYS_PPOLL, fds as u64, nfds as u64, tmo_p as u64, sigmask as u64) as i64 }
}

pub fn sys_fstatfs(fd: i32, buf: *mut Statvfs) -> i64 {
    unsafe { syscall!(SYS_FSTATFS, fd as u64, buf as u64) as i64 }
}

pub fn sys_readahead(fd: i32, offset: i64, count: usize) -> i64 {
    unsafe { syscall!(SYS_READAHEAD, fd as u64, offset as u64, count as u64) as i64 }
}

pub fn sys_epoll_pwait(epfd: i32, events: *mut EpollEvent, maxevents: i32, timeout: i32, sigmask: *const u64) -> i64 {
    unsafe { syscall!(SYS_EPOLL_PWAIT, epfd as u64, events as u64, maxevents as u64, timeout as u64, sigmask as u64) as i64 }
}

pub fn sys_preadv(fd: i32, iov: *const IoVec, iovcnt: i32, offset: i64) -> i64 {
    unsafe { syscall!(SYS_PREADV, fd as u64, iov as u64, iovcnt as u64, offset as u64) as i64 }
}

pub fn sys_pwritev(fd: i32, iov: *const IoVec, iovcnt: i32, offset: i64) -> i64 {
    unsafe { syscall!(SYS_PWRITEV, fd as u64, iov as u64, iovcnt as u64, offset as u64) as i64 }
}

pub fn sys_faccessat2(dirfd: i32, pathname: *const u8, mode: i32, flags: i32) -> i32 {
    unsafe { syscall!(SYS_FACCESSAT2, dirfd as u64, pathname as u64, mode as u64, flags as u64) as i32 }
}

pub fn sys_msync(addr: usize, len: usize, flags: i32) -> i64 {
    unsafe { syscall!(SYS_MSYNC, addr as u64, len as u64, flags as u64) as i64 }
}

pub fn sys_mincore(addr: usize, len: usize, vec: *mut u8) -> i64 {
    unsafe { syscall!(SYS_MINCORE, addr as u64, len as u64, vec as u64) as i64 }
}

pub fn sys_madvise(addr: usize, len: usize, advice: i32) -> i64 {
    unsafe { syscall!(SYS_MADVISE, addr as u64, len as u64, advice as u64) as i64 }
}

pub fn sys_mlock(addr: usize, len: usize) -> i64 {
    unsafe { syscall!(SYS_MLOCK, addr as u64, len as u64) as i64 }
}

pub fn sys_munlock(addr: usize, len: usize) -> i64 {
    unsafe { syscall!(SYS_MUNLOCK, addr as u64, len as u64) as i64 }
}

pub fn sys_mlockall(flags: i32) -> i64 {
    unsafe { syscall!(SYS_MLOCKALL, flags as u64) as i64 }
}

pub fn sys_munlockall() -> i64 {
    unsafe { syscall!(SYS_MUNLOCKALL) as i64 }
}

pub fn sys_renameat2(olddirfd: i32, oldpath: *const u8, newdirfd: i32, newpath: *const u8, flags: u32) -> i32 {
    unsafe { syscall!(SYS_RENAMEAT2, olddirfd as u64, oldpath as u64, newdirfd as u64, newpath as u64, flags as u64) as i32 }
}

pub fn sys_memfd_secret(flags: u32) -> i64 {
    unsafe { syscall!(SYS_MEMFD_SECRET, flags as u64) as i64 }
}

pub fn sys_epoll_pwait2(epfd: i32, events: *mut EpollEvent, maxevents: i32, tmo_ts: *const Timespec, sigmask: *const u64) -> i64 {
    unsafe { syscall!(SYS_EPOLL_PWAIT2, epfd as u64, events as u64, maxevents as u64, tmo_ts as u64, sigmask as u64) as i64 }
}

pub fn sys_process_madvise(pidfd: i32, iov: *const IoVec, vlen: usize, advice: i32, flags: u32) -> i64 {
    unsafe { syscall!(SYS_PROCESS_MADVISE, pidfd as u64, iov as u64, vlen as u64, advice as u64, flags as u64) as i64 }
}

pub fn sys_sched_yield_posix() -> i64 {
    unsafe { syscall!(SYS_SCHED_YIELD_POSIX) as i64 }
}

pub fn sys_settimeofday(tv: *const TimeVal, tz: *const TimeZone) -> i32 {
    unsafe { syscall!(SYS_SETTIMEOFDAY, tv as u64, tz as u64) as i32 }
}

pub fn sys_sync_file_range(fd: i32, offset: i64, nbytes: i64, flags: u32) -> i32 {
    unsafe { syscall!(SYS_SYNC_FILE_RANGE, fd as u64, offset as u64, nbytes as u64, flags as u64) as i32 }
}

pub fn sys_vmsplice(fd: i32, iov: *const IoVec, nr_segs: usize, flags: u32) -> i64 {
    unsafe { syscall!(SYS_VMSPLICE, fd as u64, iov as u64, nr_segs as u64, flags as u64) as i64 }
}

pub fn sys_kcmp(pid1: i64, pid2: i64, ktype: i32, idx1: u64, idx2: u64) -> i32 {
    unsafe { syscall!(SYS_KCMP, pid1 as u64, pid2 as u64, ktype as u64, idx1, idx2) as i32 }
}

pub fn sys_personality(personality: u64) -> i32 {
    unsafe { syscall!(SYS_PERSONALITY, personality) as i32 }
}

pub fn sys_setns(fd: i32, nstype: i32) -> i32 {
    unsafe { syscall!(SYS_SETNS, fd as u64, nstype as u64) as i32 }
}

pub fn sys_unshare(flags: i32) -> i32 {
    unsafe { syscall!(SYS_UNSHARE, flags as u64) as i32 }
}

pub fn sys_pivot_root(new_root: *const u8, put_old: *const u8) -> i32 {
    unsafe { syscall!(SYS_PIVOT_ROOT, new_root as u64, put_old as u64) as i32 }
}

pub fn sys_lookup_dcookie(cookie: u64, buf: *mut u8, len: usize) -> i32 {
    unsafe { syscall!(SYS_LOOKUP_DCOOKIE, cookie, buf as u64, len as u64) as i32 }
}

pub fn sys_getrandom2(buf: *mut u8, count: usize, flags: u32) -> i64 {
    unsafe { syscall!(SYS_GETRANDOM2, buf as u64, count as u64, flags as u64) as i64 }
}

pub fn sys_sched_setaffinity(pid: i64, cpusetsize: usize, mask: *const u64) -> i32 {
    unsafe { syscall!(SYS_SCHED_SETAFFINITY, pid as u64, cpusetsize as u64, mask as u64) as i32 }
}

pub fn sys_sched_getaffinity(pid: i64, cpusetsize: usize, mask: *mut u64) -> i32 {
    unsafe { syscall!(SYS_SCHED_GETAFFINITY, pid as u64, cpusetsize as u64, mask as u64) as i32 }
}

pub fn sys_clock_settime(clock_id: i32, tp: *const Timespec) -> i32 {
    unsafe { syscall!(SYS_CLOCK_SETTIME, clock_id as u64, tp as u64) as i32 }
}

pub fn sys_getdents64(fd: i32, buf: *mut u8, count: usize) -> i64 {
    unsafe { syscall!(SYS_GETDENTS64, fd as u64, buf as u64, count as u64) as i64 }
}

pub fn sys_pidfd_getfd(pidfd: i32, target_fd: i32, flags: u32) -> i32 {
    unsafe { syscall!(SYS_PIDFD_GETFD, pidfd as u64, target_fd as u64, flags as u64) as i32 }
}

pub fn sys_openat2(dirfd: i32, path: *const u8, how: *const OpenHow, size: usize) -> i64 {
    unsafe { syscall!(SYS_OPENAT2, dirfd as u64, path as u64, how as u64, size as u64) as i64 }
}

pub fn sys_process_mrelease(pidfd: i32, flags: u32) -> i32 {
    unsafe { syscall!(SYS_PROCESS_MRELEASE, pidfd as u64, flags as u64) as i32 }
}

pub fn sys_set_mempolicy(mode: i32, nmask: *const u64, maxnode: usize) -> i32 {
    unsafe { syscall!(SYS_SET_MEMPOLICY, mode as u64, nmask as u64, maxnode as u64) as i32 }
}

pub fn sys_get_mempolicy(mode: *mut i32, nmask: *mut u64, maxnode: usize, addr: usize, flags: u32) -> i32 {
    unsafe { syscall!(SYS_GET_MEMPOLICY, mode as u64, nmask as u64, maxnode as u64, addr as u64, flags as u64) as i32 }
}

pub fn sys_io_pgetevents(ctx_id: usize, min_nr: i64, nr: i64, events: usize, timeout: usize) -> i64 {
    unsafe { syscall!(SYS_IO_PGETEVENTS, ctx_id as u64, min_nr as u64, nr as u64, events as u64, timeout as u64) as i64 }
}

pub fn sys_fsmount(fs_fd: i32, flags: u32, attr_flags: u32) -> i32 {
    unsafe { syscall!(SYS_FSMOUNT, fs_fd as u64, flags as u64, attr_flags as u64) as i32 }
}

pub fn sys_move_mount(from_dirfd: i32, from_path: *const u8, to_dirfd: i32, to_path: *const u8, flags: u32) -> i32 {
    unsafe { syscall!(SYS_MOVE_MOUNT, from_dirfd as u64, from_path as u64, to_dirfd as u64, to_path as u64, flags as u64) as i32 }
}

pub fn sys_capget(hdr: *mut CapUserHeader, data: *mut CapUserData) -> i32 {
    unsafe { syscall!(SYS_CAPGET, hdr as u64, data as u64) as i32 }
}

pub fn sys_capset(hdr: *const CapUserHeader, data: *const CapUserData) -> i32 {
    unsafe { syscall!(SYS_CAPSET, hdr as u64, data as u64) as i32 }
}

pub fn sys_sched_getattr(pid: i32, attr: *mut SchedAttr, size: u32, flags: u32) -> i32 {
    unsafe { syscall!(SYS_SCHED_GETATTR, pid as u64, attr as u64, size as u64, flags as u64) as i32 }
}

pub fn sys_sched_setattr(pid: i32, attr: *const SchedAttr, flags: u32) -> i32 {
    unsafe { syscall!(SYS_SCHED_SETATTR, pid as u64, attr as u64, flags as u64) as i32 }
}

pub fn sys_fsopen(fsname: *const u8, flags: u32) -> i32 {
    unsafe { syscall!(SYS_FSOPEN, fsname as u64, flags as u64) as i32 }
}

pub fn sys_fspick(dfd: i32, path: *const u8, flags: u32) -> i32 {
    unsafe { syscall!(SYS_FSPICK, dfd as u64, path as u64, flags as u64) as i32 }
}

pub fn sys_fsconfig(fs_fd: i32, cmd: u32, key: *const u8, value: *const u8, aux: i32) -> i32 {
    unsafe { syscall!(SYS_FSCONFIG, fs_fd as u64, cmd as u64, key as u64, value as u64, aux as u64) as i32 }
}

pub fn sys_quotactl(cmd: i32, special: *const u8, id: i32, addr: *mut u8) -> i32 {
    unsafe { syscall!(SYS_QUOTACTL, cmd as u64, special as u64, id as u64, addr as u64) as i32 }
}

pub fn sys_landlock_create_ruleset(attr: *const LandlockRulesetAttr, size: usize, flags: u32) -> i32 {
    unsafe { syscall!(SYS_LANDLOCK_CREATE_RULESET, attr as u64, size as u64, flags as u64) as i32 }
}

pub fn sys_landlock_add_rule(ruleset_fd: i32, rule_type: u32, rule_attr: *const u8, flags: u32) -> i32 {
    unsafe { syscall!(SYS_LANDLOCK_ADD_RULE, ruleset_fd as u64, rule_type as u64, rule_attr as u64, flags as u64) as i32 }
}

pub fn sys_landlock_restrict_self(ruleset_fd: i32, flags: u32) -> i32 {
    unsafe { syscall!(SYS_LANDLOCK_RESTRICT_SELF, ruleset_fd as u64, flags as u64) as i32 }
}

pub fn sys_seccomp(operation: u32, flags: u32, args: *const u8) -> i32 {
    unsafe { syscall!(SYS_SECCOMP, operation as u64, flags as u64, args as u64) as i32 }
}

pub fn sys_statmount(req: *const MntIdReq, buf: *mut Statmount, bufsize: usize, flags: u64) -> i64 {
    unsafe { syscall!(SYS_STATMOUNT, req as u64, buf as u64, bufsize as u64, flags) as i64 }
}

pub fn sys_listmount(req: *const MntIdReq, mnt_ids: *mut u64, nr_mnt_ids: usize, flags: u64) -> i64 {
    unsafe { syscall!(SYS_LISTMOUNT, req as u64, mnt_ids as u64, nr_mnt_ids as u64, flags) as i64 }
}

pub fn sys_shutdown(sockfd: i32, how: i32) -> i32 {
    unsafe { syscall!(SYS_SHUTDOWN, sockfd as u64, how as u64) as i32 }
}

pub fn sys_getsockname(sockfd: i32, addr: *mut u8, addrlen: *mut u32) -> i32 {
    unsafe { syscall!(SYS_GETSOCKNAME, sockfd as u64, addr as u64, addrlen as u64) as i32 }
}

pub fn sys_getpeername(sockfd: i32, addr: *mut u8, addrlen: *mut u32) -> i32 {
    unsafe { syscall!(SYS_GETPEERNAME, sockfd as u64, addr as u64, addrlen as u64) as i32 }
}

pub fn sys_sendmsg(sockfd: i32, msg: *const MsgHdr, flags: i32) -> i64 {
    unsafe { syscall!(SYS_SENDMSG, sockfd as u64, msg as u64, flags as u64) as i64 }
}

pub fn sys_recvmsg(sockfd: i32, msg: *mut MsgHdr, flags: i32) -> i64 {
    unsafe { syscall!(SYS_RECVMSG, sockfd as u64, msg as u64, flags as u64) as i64 }
}
