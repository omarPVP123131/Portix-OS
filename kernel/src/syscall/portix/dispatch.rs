//! Despachador nativo de Portix: `syscall_dispatch`, su núcleo y el tope de las esperas bloqueantes.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

/// [Señales] Núcleo del despachador nativo de llamadas al sistema.
/// La entrega de señales pendientes se realiza en el envoltorio público
/// `syscall_dispatch` una vez conocido el resultado del syscall.
/// [T-025 E3d] Tope de seguridad de las esperas bloqueantes (tuberías, sockets,
/// eventfd, inotify) en ticks de 10 ms. Era 10 s: con dos CPUs, un `execve` de
/// cc1 (38 MB cargados bajo el cerrojo grande) retrasaba al escritor más de
/// 10 s y el lector (`grep` de un `gcc -v … | grep | head`) devolvía un EOF
/// falso → `head` salía → cc1 moría por SIGPIPE. POSIX no tiene tope: se deja
/// uno de 10 min sólo como red contra un cuelgue total, no como semántica.
pub(in crate::syscall) const BLOCKING_CAP_TICKS: u64 = 60_000;

fn syscall_dispatch_core(
    num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64,
    current_rsp: u64,
) -> SyscallResult {
    match num {
        SYS_EXIT   => sys_exit(a1 as usize),
        SYS_EXIT_GROUP => sys_exit_group(a1 as usize), // [T-058] sin cruzar a la puerta de Linux
        // [T-283] Sin cruzar a la puerta de Linux: las mismas funciones que su 56, 61 y 60.
        SYS_CLONE  => SyscallResult(sys_clone(a1, a2 as usize, a3 as usize, a4 as usize, a5 as usize, current_rsp) as u64, 0),
        SYS_WAIT4  => {
            let (res, sw) = sys_wait4(a1 as i64, a2 as usize, a3 as u32, a4 as usize, current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(SYS_WAIT4, sw) } else { SyscallResult(res as u64, sw) }
        }
        SYS_EXIT_THREAD => sys_exit_thread(a1 as usize, current_rsp),
        SYS_WRITE  => SyscallResult(sys_write(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_GETPID => SyscallResult(sys_getpid(), 0),
        SYS_YIELD  => SyscallResult(0, sys_yield_switch(current_rsp)),
        SYS_SLEEP  => SyscallResult(0, sys_sleep_switch(a1, current_rsp)),
        SYS_READ   => {
            let (res, sw) = sys_read_reiniciable(a1 as i32, a2 as usize, a3 as usize, current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(SYS_READ, sw) } else { SyscallResult(res as u64, sw) }
        }
        SYS_OPEN   => SyscallResult(sys_open(a1 as usize, a2 as u32, a3 as u32) as u64, 0),
        SYS_CLOSE  => SyscallResult(sys_close(a1 as i32) as u64, 0),
        SYS_BRK    => SyscallResult(sys_brk(a1 as usize) as u64, 0),
        SYS_MMAP   => { let a6 = saved_r9_from_rsp(current_rsp); SyscallResult(sys_mmap(a1 as usize, a2 as usize, a3 as u32, a4 as u32, a5 as i32, a6 as i64) as u64, 0) },
        SYS_GETDIRENTS => SyscallResult(sys_getdents(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        SYS_EXECVE => sys_execve(a1 as usize, a2 as usize, a3 as usize, current_rsp),
        SYS_DUP2   => SyscallResult(sys_dup2(a1 as i32, a2 as i32) as u64, 0),
        SYS_UPTIME => SyscallResult(sys_uptime(), 0),
        SYS_SEND   => SyscallResult(sys_send(a1, a2, a3, a4) as u64, 0),
        SYS_RECV   => {
            let (res, sw) = sys_recv(a1 as usize, a2 as usize, a3 as u32, current_rsp);
            // [T-190] Reinicio transparente al despertar, como SYS_WAITPID.
            if res == SYSCALL_RESTART { SyscallResult(SYS_RECV, sw) } else { SyscallResult(res as u64, sw) }
        }
        SYS_REG_IRQ => SyscallResult(sys_reg_irq(a1, a2) as u64, 0),
        // [T-057, RFC-0004] Retirada: leía el disco en crudo saltándose los permisos.
        // `/dev/sda` (0660) hace lo mismo con permisos. El número queda reservado.
        SYS_BLOCK_READ => SyscallResult(-38i64 as u64, 0), // -ENOSYS
        SYS_IOPORT     => SyscallResult(sys_ioport(a1 as u16, a2 as u8) as u64, 0),
        SYS_IOREAD     => SyscallResult(sys_ioread(a1 as u16) as u64, 0),
        SYS_IOWRITE    => SyscallResult(sys_iowrite(a1 as u16, a2 as u8) as u64, 0),
        SYS_MMAP_DEVICE => SyscallResult(sys_mmap_device(a1 as usize, a2 as usize) as u64, 0),
        // [T-139, RFC-0004] La concesión explícita: root administra, los
        // drivers de Ring 3 (T-008) son los concedidos.
        SYS_GRANT_DEVICE  => SyscallResult(sys_grant_device(a1, a2 as u8, a3, a4) as u64, 0),
        SYS_REVOKE_DEVICE => SyscallResult(sys_revoke_device(a1, a2 as u8, a3, a4) as u64, 0),
        // [T-008 cierre] Acuse del driver de red Ring 3 tras mapear el MMIO.
        SYS_NET_DRIVER_UP => SyscallResult(sys_net_driver_up() as u64, 0),
        // [T-145] Reemplazo en caliente del driver de red (ruta del candidato).
        SYS_NET_DRIVER_REPLACE => SyscallResult(sys_net_driver_replace(a1 as usize) as u64, 0),
        SYS_FORK    => SyscallResult(sys_fork(current_rsp) as u64, 0),
        SYS_WAITPID => {
            let (res, sw) = sys_waitpid(a1 as i64, a2 as usize, a3 as u32, current_rsp);
            // [FRENTE C-4] Reinicio transparente: RAX vuelve a ser el numero de
            // syscall y RIP ya apunta de nuevo a `int 0x80`/`syscall`.
            if res == SYSCALL_RESTART { SyscallResult(SYS_WAITPID, sw) } else { SyscallResult(res as u64, sw) }
        }
        SYS_LSEEK   => SyscallResult(sys_lseek(a1 as i32, a2 as i64, a3 as i32) as u64, 0),
        SYS_STAT    => SyscallResult(sys_stat(a1 as usize, a2 as usize) as u64, 0),
        SYS_FSTAT   => SyscallResult(sys_fstat(a1 as i32, a2 as usize) as u64, 0),
        SYS_KILL    => SyscallResult(sys_kill(a1, a2 as i32) as u64, 0),
        SYS_GETCWD  => SyscallResult(sys_getcwd(a1 as usize, a2 as usize) as u64, 0),
        SYS_CHDIR   => SyscallResult(sys_chdir(a1 as usize) as u64, 0),
        SYS_UNLINK  => SyscallResult(sys_unlink(a1 as usize) as u64, 0),
        SYS_PIPE    => SyscallResult(sys_pipe(a1 as usize) as u64, 0),
        SYS_TIME    => SyscallResult(sys_time(a1 as usize) as u64, 0),
        SYS_MKDIR   => SyscallResult(sys_mkdir(a1 as usize, a2 as u32) as u64, 0),
        SYS_SOCKET  => SyscallResult(sys_socket(a1 as i32, a2 as i32, a3 as i32) as u64, 0),
        SYS_BIND    => SyscallResult(sys_bind(a1 as i32, a2 as usize, a3 as u32) as u64, 0),
        // [IPv6 REAL] addrlen/addrlen_ptr reales en r9 (antes 16 fijo / 0): sockaddr_in6 ocupa 28 bytes
        SYS_SENDTO  => { let a6 = saved_r9_from_rsp(current_rsp); SyscallResult(sys_sendto(a1 as i32, a2 as usize, a3 as usize, a4 as i32, a5 as usize, if a6 == 0 { 16 } else { a6 as u32 }) as u64, 0) },
        SYS_RECVFROM => { let a6 = saved_r9_from_rsp(current_rsp); SyscallResult(sys_recvfrom(a1 as i32, a2 as usize, a3 as usize, a4 as i32, a5 as usize, a6 as usize) as u64, 0) },
        SYS_INIT_MODULE   => SyscallResult(sys_init_module(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        SYS_DELETE_MODULE => SyscallResult(sys_delete_module(a1 as usize, a2 as u32) as u64, 0),
        SYS_QUERY_MODULE  => SyscallResult(sys_query_module(a1 as usize, a2 as usize) as u64, 0),
        SYS_GET_MOUSE     => SyscallResult(sys_get_mouse(a1 as usize) as u64, 0),
        SYS_POLL_KEY      => SyscallResult(sys_poll_key() as u64, 0),
        SYS_GETUID        => SyscallResult(crate::process::current_uid() as u64, 0),
        SYS_SETUID        => SyscallResult(if crate::process::set_current_uid(a1 as u32) { 0 } else { u64::MAX }, 0),
        SYS_GETGID        => SyscallResult(crate::process::current_gid() as u64, 0),
        SYS_SETGID        => SyscallResult(if crate::process::set_current_gid(a1 as u32) { 0 } else { u64::MAX }, 0),
        SYS_MUNMAP        => SyscallResult(sys_munmap(a1 as usize, a2 as usize) as u64, 0),
        SYS_DUP           => SyscallResult(sys_dup(a1 as i32) as u64, 0),
        SYS_FCNTL         => SyscallResult(sys_fcntl(a1 as i32, a2 as i32, a3 as usize) as u64, 0),
        SYS_GETPPID       => SyscallResult(sys_getppid(), 0),
        SYS_UNAME         => SyscallResult(sys_uname(a1 as usize) as u64, 0),
        SYS_FTRUNCATE     => SyscallResult(sys_ftruncate(a1 as i32, a2 as i64) as u64, 0),
        SYS_TRUNCATE      => SyscallResult(sys_truncate(a1 as usize, a2 as i64) as u64, 0),
        SYS_GETEUID       => SyscallResult(crate::process::current_euid() as u64, 0),
        SYS_GETEGID       => SyscallResult(crate::process::current_egid() as u64, 0),
        SYS_RMDIR         => SyscallResult(sys_rmdir(a1 as usize) as u64, 0),
        SYS_ACCESS        => SyscallResult(sys_access(a1 as usize, a2 as i32) as u64, 0),
        SYS_RENAME        => SyscallResult(sys_rename(a1 as usize, a2 as usize) as u64, 0),
        SYS_SETEUID       => SyscallResult(if crate::process::set_current_euid(a1 as u32) { 0 } else { u64::MAX }, 0),
        SYS_SETEGID       => SyscallResult(if crate::process::set_current_egid(a1 as u32) { 0 } else { u64::MAX }, 0),
        SYS_PIPE2         => SyscallResult(sys_pipe2(a1 as usize, a2 as i32) as u64, 0),
        SYS_NANOSLEEP     => {
            let (res, sw) = sys_nanosleep(a1 as usize, a2 as usize, current_rsp);
            SyscallResult(res as u64, sw)
        }
        SYS_GETPGRP       => SyscallResult(crate::process::current_pgid(), 0),
        SYS_SETPGID       => SyscallResult(match crate::process::set_pgid(a1, a2) { Ok(()) => 0, Err(e) => e as u64 }, 0),
        SYS_GETPGID       => SyscallResult(match crate::process::get_pgid(a1) { Some(pgid) => pgid, None => (-3i64) as u64 }, 0),
        SYS_SETSID        => SyscallResult(match crate::process::setsid() { Ok(sid) => sid, Err(e) => e as u64 }, 0),
        SYS_GETSID        => SyscallResult(match crate::process::getsid(a1) { Some(sid) => sid, None => (-3i64) as u64 }, 0),
        SYS_UMASK         => SyscallResult(crate::process::set_current_umask(a1 as u32) as u64, 0),
        SYS_POLL          => SyscallResult(sys_poll(a1 as usize, a2 as usize, a3 as i32) as u64, 0),
        SYS_CLOCK_GETTIME => SyscallResult(sys_clock_gettime(a1 as i32, a2 as usize) as u64, 0),
        SYS_CLOCK_GETRES  => SyscallResult(sys_clock_getres(a1 as i32, a2 as usize) as u64, 0),
        SYS_STATVFS       => SyscallResult(sys_statvfs(a1 as usize, a2 as usize) as u64, 0),
        SYS_SIGACTION   => SyscallResult(sys_sigaction(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_SIGPROCMASK => SyscallResult(sys_sigprocmask(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_SIGPENDING  => SyscallResult(sys_sigpending(a1 as usize) as u64, 0),
        SYS_GETRLIMIT   => SyscallResult(sys_getrlimit(a1 as i32, a2 as usize) as u64, 0),
        SYS_SETRLIMIT   => SyscallResult(sys_setrlimit(a1 as i32, a2 as usize) as u64, 0),
        SYS_GETPRIORITY => SyscallResult(match crate::process::getpriority(a1 as i32, a2) { Ok(p) => (p as i64) as u64, Err(e) => e as u64 }, 0),
        SYS_SETPRIORITY => SyscallResult(match crate::process::setpriority(a1 as i32, a2, a3 as i32) { Ok(()) => 0, Err(e) => e as u64 }, 0),
        SYS_READLINK    => SyscallResult(sys_readlink(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        SYS_SYMLINK     => SyscallResult(sys_symlink(a1 as usize, a2 as usize) as u64, 0),
        SYS_LSTAT       => SyscallResult(sys_lstat(a1 as usize, a2 as usize) as u64, 0),
        SYS_TIMES       => SyscallResult(sys_times(a1 as usize) as u64, 0),
        SYS_GETGROUPS   => SyscallResult(sys_getgroups(a1 as usize, a2 as usize) as u64, 0),
        SYS_SETGROUPS   => SyscallResult(sys_setgroups(a1 as usize, a2 as usize) as u64, 0),
        SYS_FSYNC       => SyscallResult(sys_fsync(a1 as i32) as u64, 0),
        SYS_FDATASYNC   => SyscallResult(sys_fdatasync(a1 as i32) as u64, 0),
        SYS_CHMOD       => SyscallResult(sys_chmod(a1 as usize, a2 as u32) as u64, 0),
        SYS_FCHMOD      => SyscallResult(sys_fchmod(a1 as i32, a2 as u32) as u64, 0),
        SYS_CHOWN       => SyscallResult(sys_chown(a1 as usize, a2 as u32, a3 as u32) as u64, 0),
        SYS_FCHOWN      => SyscallResult(sys_fchown(a1 as i32, a2 as u32, a3 as u32) as u64, 0),
        SYS_PAUSE       => {
            let (res, sw) = sys_pause(current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(SYS_PAUSE, sw) } else { SyscallResult(res as u64, sw) }
        }
        SYS_ALARM       => SyscallResult(process::alarm(a1 as u32) as u64, 0),
        SYS_SCHED_YIELD => SyscallResult(0, sys_sched_yield(current_rsp)),
        SYS_GETRESUID   => SyscallResult(sys_getresuid(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        SYS_SETRESUID   => SyscallResult(sys_setresuid(a1 as u32, a2 as u32, a3 as u32) as u64, 0),
        SYS_GETRESGID   => SyscallResult(sys_getresgid(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        SYS_SETRESGID   => SyscallResult(sys_setresgid(a1 as u32, a2 as u32, a3 as u32) as u64, 0),
        SYS_LINK        => SyscallResult(sys_link(a1 as usize, a2 as usize) as u64, 0),
        SYS_READV       => {
            let (n, new_rsp) = sys_readv(a1 as i32, a2 as usize, a3 as i32, current_rsp);
            SyscallResult(n as u64, new_rsp)
        }
        SYS_WRITEV      => SyscallResult(sys_writev(a1 as i32, a2 as usize, a3 as i32) as u64, 0),
        SYS_PREAD64     => SyscallResult(sys_pread64(a1 as i32, a2 as usize, a3 as usize, a4 as i64) as u64, 0),
        SYS_PWRITE64    => SyscallResult(sys_pwrite64(a1 as i32, a2 as usize, a3 as usize, a4 as i64) as u64, 0),
        SYS_MPROTECT    => SyscallResult(sys_mprotect(a1 as usize, a2 as usize, a3 as i32) as u64, 0),
        SYS_SOCKETPAIR  => SyscallResult(sys_socketpair(a1 as i32, a2 as i32, a3 as i32, a4 as usize) as u64, 0),
        SYS_GETTID                 => SyscallResult(sys_gettid(), 0),
        SYS_SCHED_GETPARAM         => SyscallResult(sys_sched_getparam(a1, a2 as usize) as u64, 0),
        SYS_SCHED_SETPARAM         => SyscallResult(sys_sched_setparam(a1, a2 as usize) as u64, 0),
        SYS_SCHED_GETSCHEDULER     => SyscallResult(sys_sched_getscheduler(a1) as u64, 0),
        SYS_SCHED_SETSCHEDULER     => SyscallResult(sys_sched_setscheduler(a1, a2 as i32, a3 as usize) as u64, 0),
        SYS_PRCTL                  => SyscallResult(sys_prctl(a1 as i32, a2, a3, a4, a5) as u64, 0),
        SYS_SYNC                   => SyscallResult(sys_sync() as u64, 0),
        SYS_FSTATVFS               => SyscallResult(sys_fstatvfs(a1 as i32, a2 as usize) as u64, 0),
        SYS_EVENTFD2               => SyscallResult(sys_eventfd2(a1 as u32, a2 as i32) as u64, 0),
        SYS_DUP3                   => SyscallResult(sys_dup3(a1 as i32, a2 as i32, a3 as i32) as u64, 0),
        SYS_TGKILL                 => SyscallResult(sys_tgkill(a1 as i32, a2 as i32, a3 as i32) as u64, 0),
        SYS_SCHED_GET_PRIORITY_MAX => SyscallResult(sys_sched_get_priority_max(a1 as i32) as u64, 0),
        SYS_SCHED_GET_PRIORITY_MIN => SyscallResult(sys_sched_get_priority_min(a1 as i32) as u64, 0),
        SYS_FUTEX                  => {
            let (res, sw) = sys_futex(a1 as usize, a2 as i32, a3 as u32, a4 as usize, a5 as usize, saved_r9_from_rsp(current_rsp) as u32, current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(SYS_FUTEX, sw) } else { SyscallResult(res as u64, sw) }
        }
        SYS_EPOLL_CREATE1          => SyscallResult(sys_epoll_create1(a1 as i32) as u64, 0),
        SYS_EPOLL_CTL              => SyscallResult(sys_epoll_ctl(a1 as i32, a2 as i32, a3 as i32, a4 as usize) as u64, 0),
        SYS_EPOLL_WAIT             => SyscallResult(sys_epoll_wait(a1 as i32, a2 as usize, a3 as i32, a4 as i32) as u64, 0),
        SYS_SYSINFO                => SyscallResult(sys_sysinfo(a1 as usize) as u64, 0),
        SYS_GETRANDOM              => SyscallResult(sys_getrandom(a1 as usize, a2 as usize, a3 as u32) as u64, 0),
        SYS_OPENAT                 => SyscallResult(sys_openat(a1 as i32, a2 as usize, a3 as u32, a4 as u32) as u64, 0),
        SYS_MKDIRAT                => SyscallResult(sys_mkdirat(a1 as i32, a2 as usize, a3 as u32) as u64, 0),
        SYS_UNLINKAT               => SyscallResult(sys_unlinkat(a1 as i32, a2 as usize, a3 as i32) as u64, 0),
        SYS_READLINKAT             => SyscallResult(sys_readlinkat(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        SYS_FSTATAT                => SyscallResult(sys_fstatat(a1 as i32, a2 as usize, a3 as usize, a4 as i32) as u64, 0),
        SYS_IOCTL                  => SyscallResult(sys_ioctl(a1 as i32, a2, a3 as usize) as u64, 0),
        SYS_MEMFD_CREATE           => SyscallResult(sys_memfd_create(a1 as usize, a2 as u32) as u64, 0),
        SYS_SETSOCKOPT             => SyscallResult(sys_setsockopt(a1 as i32, a2 as i32, a3 as i32, a4 as usize, a5 as u32) as u64, 0),
        SYS_GETSOCKOPT             => SyscallResult(sys_getsockopt(a1 as i32, a2 as i32, a3 as i32, a4 as usize, a5 as usize) as u64, 0),
        SYS_SETHOSTNAME            => SyscallResult(sys_sethostname(a1 as usize, a2 as usize) as u64, 0),
        SYS_GETHOSTNAME            => SyscallResult(sys_gethostname(a1 as usize, a2 as usize) as u64, 0),
        SYS_GETTIMEOFDAY           => SyscallResult(sys_gettimeofday(a1 as usize, a2 as usize) as u64, 0),
        SYS_GETITIMER              => SyscallResult(sys_getitimer(a1 as i32, a2 as usize) as u64, 0),
        SYS_SETITIMER              => SyscallResult(sys_setitimer(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_MKNOD                  => SyscallResult(sys_mknod(a1 as usize, a2 as u32, a3) as u64, 0),
        SYS_FCHDIR                 => SyscallResult(sys_fchdir(a1 as i32) as u64, 0),
        SYS_SYMLINKAT              => SyscallResult(sys_symlinkat(a1 as usize, a2 as i32, a3 as usize) as u64, 0),
        // [ABI] Nativas declaradas en numbers.rs que caian en el brazo por defecto
        // y devolvian ENOSYS: reutilizan la implementacion *at con dirfd=AT_FDCWD
        // (rutas relativas al cwd del proceso, igual que symlink(2)/readlink(2)).
        SYS_SYMLINK_FULL           => SyscallResult(sys_symlinkat(a1 as usize, -100, a2 as usize) as u64, 0),
        SYS_READLINK_FULL          => SyscallResult(sys_readlink(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        SYS_LINKAT                 => SyscallResult(sys_linkat(a1 as i32, a2 as usize, a3 as i32, a4 as usize, a5 as i32) as u64, 0),
        SYS_RENAMEAT               => SyscallResult(sys_renameat(a1 as i32, a2 as usize, a3 as i32, a4 as usize) as u64, 0),
        SYS_FCHMODAT               => SyscallResult(sys_fchmodat(a1 as i32, a2 as usize, a3 as u32, a4 as i32) as u64, 0),
        SYS_FCHOWNAT               => SyscallResult(sys_fchownat(a1 as i32, a2 as usize, a3 as u32, a4 as u32, a5 as i32) as u64, 0),
        SYS_FACCESSAT              => SyscallResult(sys_faccessat(a1 as i32, a2 as usize, a3 as i32, a4 as i32) as u64, 0),
        SYS_UTIMENSAT              => SyscallResult(sys_utimensat(a1 as i32, a2 as usize, a3 as usize, a4 as i32) as u64, 0),
        SYS_GETRUSAGE              => SyscallResult(sys_getrusage(a1 as i32, a2 as usize) as u64, 0),
        SYS_PRLIMIT64              => SyscallResult(sys_prlimit64(a1 as i32, a2 as i32, a3 as usize, a4 as usize) as u64, 0),
        SYS_CLOCK_NANOSLEEP        => {
            let (res, sw) = sys_clock_nanosleep(a1 as i32, a2 as i32, a3 as usize, a4 as usize, current_rsp);
            SyscallResult(res as u64, sw)
        }
        SYS_TIMERFD_CREATE         => SyscallResult(sys_timerfd_create(a1 as i32, a2 as i32) as u64, 0),
        SYS_TIMERFD_SETTIME        => SyscallResult(sys_timerfd_settime(a1 as i32, a2 as i32, a3 as usize, a4 as usize) as u64, 0),
        SYS_TIMERFD_GETTIME        => SyscallResult(sys_timerfd_gettime(a1 as i32, a2 as usize) as u64, 0),
        SYS_SIGNALFD4              => SyscallResult(sys_signalfd4(a1 as i32, a2 as usize, a3 as usize, a4 as i32) as u64, 0),
        SYS_POSIX_OPENPT           => SyscallResult(sys_posix_openpt(a1 as i32) as u64, 0),
        SYS_PTSNAME_R              => SyscallResult(sys_ptsname_r(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_FADVISE64              => SyscallResult(sys_fadvise64(a1 as i32, a2 as i64, a3 as i64, a4 as i32) as u64, 0),
        SYS_FALLOCATE              => SyscallResult(sys_fallocate(a1 as i32, a2 as i32, a3 as i64, a4 as i64) as u64, 0),
        SYS_MEMBARRIER             => SyscallResult(sys_membarrier(a1 as i32, a2 as u32, a3 as i32) as u64, 0),
        SYS_COPY_FILE_RANGE        => SyscallResult(sys_copy_file_range(a1 as i32, a2 as usize, a3 as i32, a4 as usize, a5 as usize) as u64, 0),
        SYS_SPLICE                 => SyscallResult(sys_splice(a1 as i32, a2 as usize, a3 as i32, a4 as usize, a5 as usize) as u64, 0),
        SYS_TEE                    => SyscallResult(sys_tee(a1 as i32, a2 as i32, a3 as usize, a4 as u32) as u64, 0),
        SYS_SYNCFS                 => SyscallResult(sys_syncfs(a1 as i32) as u64, 0),
        SYS_STATX                  => SyscallResult(sys_statx(a1 as i32, a2 as usize, a3 as i32, a4 as u32, a5 as usize) as u64, 0),
        SYS_CLOSE_RANGE            => SyscallResult(sys_close_range(a1 as u32, a2 as u32, a3 as u32) as u64, 0),
        SYS_PIDFD_OPEN             => SyscallResult(sys_pidfd_open(a1 as i32, a2 as u32) as u64, 0),
        SYS_PIDFD_SEND_SIGNAL      => SyscallResult(sys_pidfd_send_signal(a1 as i32, a2 as i32, a3 as usize, a4 as u32) as u64, 0),
        SYS_GETCPU                 => SyscallResult(sys_getcpu(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        SYS_MREMAP                 => SyscallResult(sys_mremap(a1 as usize, a2 as usize, a3 as usize, a4 as i32, a5 as usize) as u64, 0),
        SYS_PPOLL                  => SyscallResult(sys_ppoll_with_mask(a1 as usize, a2 as usize, a3 as usize, a4 as usize, false, 0) as u64, 0),
        SYS_FSTATFS                => SyscallResult(sys_fstatfs(a1 as i32, a2 as usize) as u64, 0),
        SYS_READAHEAD              => SyscallResult(sys_readahead(a1 as i32, a2 as i64, a3 as usize) as u64, 0),
        SYS_EPOLL_PWAIT            => SyscallResult(sys_epoll_pwait(a1 as i32, a2 as usize, a3 as i32, a4 as i32, a5 as usize) as u64, 0),
        SYS_PREADV                 => SyscallResult(sys_preadv(a1 as i32, a2 as usize, a3 as i32, a4 as i64) as u64, 0),
        SYS_PWRITEV                => SyscallResult(sys_pwritev(a1 as i32, a2 as usize, a3 as i32, a4 as i64) as u64, 0),
        SYS_FACCESSAT2             => SyscallResult(sys_faccessat2(a1 as i32, a2 as usize, a3 as i32, a4 as i32) as u64, 0),
        SYS_MSYNC                  => SyscallResult(sys_msync(a1 as usize, a2 as usize, a3 as i32) as u64, 0),
        SYS_MINCORE                => SyscallResult(sys_mincore(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        SYS_MADVISE                => SyscallResult(sys_madvise(a1 as usize, a2 as usize, a3 as i32) as u64, 0),
        SYS_MLOCK                  => SyscallResult(sys_mlock(a1 as usize, a2 as usize) as u64, 0),
        SYS_MUNLOCK                => SyscallResult(sys_munlock(a1 as usize, a2 as usize) as u64, 0),
        SYS_MLOCKALL               => SyscallResult(sys_mlockall(a1 as i32) as u64, 0),
        SYS_MUNLOCKALL             => SyscallResult(sys_munlockall() as u64, 0),
        SYS_RENAMEAT2              => SyscallResult(sys_renameat2(a1 as i32, a2 as usize, a3 as i32, a4 as usize, a5 as u32) as u64, 0),
        SYS_MEMFD_SECRET           => SyscallResult(sys_memfd_secret(a1 as u32) as u64, 0),
        SYS_EPOLL_PWAIT2           => SyscallResult(sys_epoll_pwait2(a1 as i32, a2 as usize, a3 as i32, a4 as usize, a5 as usize) as u64, 0),
        SYS_PROCESS_MADVISE        => SyscallResult(sys_process_madvise(a1 as i32, a2 as usize, a3 as usize, a4 as i32, a5 as u32) as u64, 0),
        SYS_SCHED_YIELD_POSIX      => SyscallResult(0, sys_yield_switch(current_rsp)),
        SYS_SETTIMEOFDAY           => SyscallResult(sys_settimeofday(a1 as usize, a2 as usize) as u64, 0),
        SYS_SYNC_FILE_RANGE        => SyscallResult(sys_sync_file_range(a1 as i32, a2 as i64, a3 as i64, a4 as u32) as u64, 0),
        SYS_VMSPLICE               => SyscallResult(sys_vmsplice(a1 as i32, a2 as usize, a3 as usize, a4 as u32) as u64, 0),
        SYS_KCMP                   => SyscallResult(sys_kcmp(a1 as i64, a2 as i64, a3 as i32, a4, a5) as u64, 0),
        SYS_PERSONALITY            => SyscallResult(sys_personality(a1) as u64, 0),
        SYS_PIVOT_ROOT             => SyscallResult((-38i64) as u64, 0), // [T-103] -ENOSYS: sin espacios de nombres de montaje (antes 0 sin efecto)
        SYS_LOOKUP_DCOOKIE         => SyscallResult((-38i64) as u64, 0), // [T-103] -ENOSYS: obsoleta, Linux 6.8 también la retiró (antes siempre -ENOENT)
        SYS_GETRANDOM2             => SyscallResult(sys_getrandom(a1 as usize, a2 as usize, a3 as u32) as u64, 0),
        SYS_SCHED_SETAFFINITY      => SyscallResult(sys_sched_setaffinity(a1 as i64, a2 as usize, a3 as usize) as u64, 0),
        SYS_SCHED_GETAFFINITY      => SyscallResult(sys_sched_getaffinity(a1 as i64, a2 as usize, a3 as usize) as u64, 0),
        SYS_CLOCK_SETTIME          => SyscallResult(sys_clock_settime(a1 as i32, a2 as usize) as u64, 0),
        SYS_GETDENTS64             => SyscallResult(sys_getdents64(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_PIDFD_GETFD            => SyscallResult(sys_pidfd_getfd(a1 as i32, a2 as i32, a3 as u32) as u64, 0),
        SYS_OPENAT2                => SyscallResult(sys_openat2(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        SYS_PROCESS_MRELEASE       => SyscallResult(sys_process_mrelease(a1 as i32, a2 as u32) as u64, 0),
        SYS_SET_MEMPOLICY          => SyscallResult(sys_set_mempolicy(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_GET_MEMPOLICY          => SyscallResult(sys_get_mempolicy(a1 as usize, a2 as usize, a3 as usize, a4 as usize, a5 as u32) as u64, 0),
        SYS_MOVE_MOUNT             => SyscallResult((-38i64) as u64, 0), // [T-103] -ENOSYS: sin espacios de nombres de montaje (antes 0 sin efecto)
        SYS_CAPGET                 => SyscallResult(sys_capget(a1 as usize, a2 as usize) as u64, 0),
        SYS_CAPSET                 => SyscallResult((-38i64) as u64, 0), // [T-103] -ENOSYS: las concesiones llegan con la API propia, RFC-0004/0009 (antes 0 sin efecto)
        SYS_SCHED_GETATTR          => SyscallResult(sys_sched_getattr(a1 as i32, a2 as usize, a3 as u32, a4 as u32) as u64, 0),
        SYS_SCHED_SETATTR          => SyscallResult(sys_sched_setattr(a1 as i32, a2 as usize, a3 as u32) as u64, 0),
        SYS_STATMOUNT              => SyscallResult(sys_statmount(a1 as usize, a2 as usize, a3 as usize, a4 as u64) as u64, 0),
        SYS_LISTMOUNT              => SyscallResult(sys_listmount(a1 as usize, a2 as usize, a3 as usize, a4 as u64) as u64, 0),
        SYS_SHUTDOWN               => SyscallResult(sys_shutdown(a1 as i32, a2 as i32) as u64, 0),
        SYS_GETSOCKNAME            => SyscallResult(sys_getsockname(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_GETPEERNAME            => SyscallResult(sys_getpeername(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_SENDMSG                => SyscallResult(sys_sendmsg(a1 as i32, a2 as usize, a3 as i32) as u64, 0),
        SYS_RECVMSG                => SyscallResult(sys_recvmsg(a1 as i32, a2 as usize, a3 as i32) as u64, 0),
        SYS_TIMER_CREATE           => SyscallResult(sys_timer_create(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_TIMER_SETTIME          => SyscallResult(sys_timer_settime(a1 as i32, a2 as i32, a3 as usize, a4 as usize) as u64, 0),
        SYS_TIMER_GETTIME          => SyscallResult(sys_timer_gettime(a1 as i32, a2 as usize) as u64, 0),
        SYS_TIMER_GETOVERRUN       => SyscallResult(sys_timer_getoverrun(a1 as i32) as u64, 0),
        SYS_TIMER_DELETE           => SyscallResult(sys_timer_delete(a1 as i32) as u64, 0),
        SYS_FUTEX_WAITV            => {
            let (res, sw) = sys_futex_waitv(a1 as usize, a2 as u32, a3 as u32, a4 as usize, a5 as i32, current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(SYS_FUTEX_WAITV, sw) } else { SyscallResult(res as u64, sw) }
        }
        SYS_MLOCK2                 => SyscallResult(sys_mlock2(a1 as usize, a2 as usize, a3 as i32) as u64, 0),
        SYS_IOPRIO_GET             => SyscallResult(sys_ioprio_get(a1 as i32, a2 as i32) as u64, 0),
        SYS_IOPRIO_SET             => SyscallResult(sys_ioprio_set(a1 as i32, a2 as i32, a3 as i32) as u64, 0),
        SYS_SCHED_RR_GET_INTERVAL  => SyscallResult(sys_sched_rr_get_interval(a1 as i32, a2 as usize) as u64, 0),
        SYS_GET_ROBUST_LIST        => SyscallResult(sys_get_robust_list(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_SET_ROBUST_LIST        => SyscallResult(sys_set_robust_list(a1 as usize, a2 as usize) as u64, 0),
        SYS_RESTART_SYSCALL        => { let (r, sw) = sys_restart_syscall(current_rsp); SyscallResult(r as u64, sw) }
        SYS_PREADV2                => SyscallResult(sys_preadv2(a1 as i32, a2 as usize, a3 as i32, a4 as i64, a5 as i32) as u64, 0),
        SYS_PWRITEV2               => SyscallResult(sys_pwritev2(a1 as i32, a2 as usize, a3 as i32, a4 as i64, a5 as i32) as u64, 0),
        SYS_MQ_OPEN                => SyscallResult(sys_mq_open(a1 as usize, a2 as i32, a3 as u32, a4 as usize) as u64, 0),
        SYS_MQ_UNLINK              => SyscallResult(sys_mq_unlink(a1 as usize) as u64, 0),
        SYS_MQ_TIMEDSEND           => SyscallResult(sys_mq_timedsend(a1 as i32, a2 as usize, a3 as usize, a4 as u32, a5 as usize) as u64, 0),
        SYS_MQ_TIMEDRECEIVE        => SyscallResult(sys_mq_timedreceive(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize) as u64, 0),
        SYS_MQ_NOTIFY              => SyscallResult(sys_mq_notify(a1 as i32, a2 as usize) as u64, 0),
        SYS_MQ_GETSETATTR          => SyscallResult(sys_mq_getsetattr(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_SET_THREAD_AREA        => SyscallResult((-38i64) as u64, 0), // [T-103] -ENOSYS: sin modo de 32 bits; el TLS es arch_prctl (antes, un descriptor global compartido)
        SYS_GET_THREAD_AREA        => SyscallResult((-38i64) as u64, 0), // [T-103] -ENOSYS: ver SYS_SET_THREAD_AREA
        SYS_SET_TID_ADDRESS        => SyscallResult(sys_set_tid_address(a1 as usize) as u64, 0),
        SYS_FINIT_MODULE           => SyscallResult(sys_finit_module(a1 as i32, a2 as usize, a3 as i32) as u64, 0),
        // [2.2.0] syslog(2)/klogctl sobre el anillo del nucleo (antes -ENOSYS; ver syslog.rs).
        SYS_SYSLOG                 => SyscallResult(syslog::sys_syslog(a1 as i32, a2 as usize, a3 as i32) as u64, 0),
        // [2.2.0] Claves de protección como Linux sin PKU (antes -ENOSYS; ver pkeys.rs).
        SYS_PKEY_MPROTECT          => SyscallResult(pkeys::sys_pkey_mprotect(a1 as usize, a2 as usize, a3 as i32, a4 as i32) as u64, 0),
        SYS_PKEY_ALLOC             => SyscallResult(pkeys::sys_pkey_alloc(a1, a2) as u64, 0),
        SYS_PKEY_FREE              => SyscallResult(pkeys::sys_pkey_free(a1 as i32) as u64, 0),
        // [2.2.0] chroot real: raíz por proceso (antes -ENOSYS; ver raiz.rs).
        SYS_CHROOT                 => SyscallResult(root::sys_chroot(a1 as usize) as u64, 0),
        SYS_SENDFILE               => SyscallResult(sys_sendfile(a1 as i32, a2 as i32, a3 as usize, a4 as usize) as u64, 0),
        SYS_CONNECT                => SyscallResult(sys_connect(a1 as i32, a2 as usize, a3 as u32) as u64, 0),
        SYS_LISTEN                 => SyscallResult(sys_listen(a1 as i32, a2 as i32) as u64, 0),
        SYS_ACCEPT                 => SyscallResult(sys_accept(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_ACCEPT4                => SyscallResult(sys_accept4(a1 as i32, a2 as usize, a3 as usize, a4 as i32) as u64, 0),
        SYS_INOTIFY_INIT           => SyscallResult(sys_inotify_init() as u64, 0),
        SYS_INOTIFY_INIT1          => SyscallResult(sys_inotify_init1(a1 as i32) as u64, 0),
        SYS_INOTIFY_ADD_WATCH      => SyscallResult(sys_inotify_add_watch(a1 as i32, a2 as usize, a3 as u32) as u64, 0),
        SYS_INOTIFY_RM_WATCH       => SyscallResult(sys_inotify_rm_watch(a1 as i32, a2 as i32) as u64, 0),
        SYS_SETXATTR               => SyscallResult(sys_setxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize, a5 as i32) as u64, 0),
        SYS_GETXATTR               => SyscallResult(sys_getxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        SYS_LISTXATTR              => SyscallResult(sys_listxattr(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        SYS_REMOVEXATTR            => SyscallResult(sys_removexattr(a1 as usize, a2 as usize) as u64, 0),
        SYS_FSETXATTR              => SyscallResult(sys_fsetxattr(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as i32) as u64, 0),
        SYS_FGETXATTR              => SyscallResult(sys_fgetxattr(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        SYS_LSETXATTR              => SyscallResult(sys_lsetxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize, a5 as i32) as u64, 0),
        SYS_LGETXATTR              => SyscallResult(sys_lgetxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        SYS_LLISTXATTR             => SyscallResult(sys_llistxattr(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        SYS_LREMOVEXATTR           => SyscallResult(sys_lremovexattr(a1 as usize, a2 as usize) as u64, 0),
        SYS_FLISTXATTR             => SyscallResult(sys_flistxattr(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        SYS_FREMOVEXATTR           => SyscallResult(sys_fremovexattr(a1 as i32, a2 as usize) as u64, 0),
        SYS_MKNODAT                => SyscallResult(sys_mknodat(a1 as i32, a2 as usize, a3 as u32, a4 as u64) as u64, 0),
        SYS_SELECT                 => SyscallResult(sys_select(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize) as u64, 0),
        SYS_PSELECT6               => SyscallResult(sys_pselect6(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize, saved_r9_from_rsp(current_rsp) as usize, false) as u64, 0),
        SYS_MIGRATE_PAGES          => SyscallResult(sys_migrate_pages(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        SYS_MOVE_PAGES             => {
            let a6 = saved_r9_from_rsp(current_rsp);
            SyscallResult(sys_move_pages(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize, a6 as i32) as u64, 0)
        },
        SYS_EXECVEAT               => sys_execveat(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as i32, current_rsp),
        SYS_SET_MEMPOLICY_HOME_NODE => SyscallResult(sys_set_mempolicy_home_node(a1 as usize, a2 as usize, a3, a4) as u64, 0),
        SYS_CACHESTAT              => SyscallResult(sys_cachestat(a1 as i32, a2 as usize, a3 as usize, a4 as u32) as u64, 0),
        SYS_RT_SIGRETURN           => sys_rt_sigreturn(a1 as usize, current_rsp),
        SYS_FB_INFO                => SyscallResult(sys_fb_info(a1 as usize) as u64, 0),
        SYS_SIGALTSTACK            => SyscallResult(sys_sigaltstack(a1 as usize, a2 as usize) as u64, 0),
        SYS_RT_SIGSUSPEND          => {
            let (res, sw) = sys_rt_sigsuspend(a1 as usize, a2 as usize, current_rsp, false);
            if res == SYSCALL_RESTART { SyscallResult(SYS_RT_SIGSUSPEND, sw) } else { SyscallResult(res as u64, sw) }
        }
        SYS_RT_SIGPENDING          => SyscallResult(sys_rt_sigpending(a1 as usize, a2 as usize) as u64, 0),
        SYS_RT_SIGQUEUEINFO        => SyscallResult(sys_rt_sigqueueinfo(a1 as i32, a2 as i32, a3 as usize) as u64, 0),
        SYS_RT_SIGTIMEDWAIT        => SyscallResult(sys_rt_sigtimedwait(a1 as usize, a2 as usize, a3 as usize, a4 as usize, false) as u64, 0),
        SYS_ARCH_PRCTL             => SyscallResult(sys_arch_prctl(a1 as i32, a2 as usize) as u64, 0),
        SYS_FLOCK                  => SyscallResult(sys_flock(a1 as i32, a2 as i32) as u64, 0),
        SYS_LCHOWN                 => SyscallResult(sys_lchown(a1 as usize, a2 as u32, a3 as u32) as u64, 0),
        SYS_UTIMES                 => SyscallResult(sys_utimes(a1 as usize, a2 as usize) as u64, 0),
        SYS_GETDOMAINNAME          => SyscallResult(sys_getdomainname(a1 as usize, a2 as usize) as u64, 0),
        SYS_EVENTFD                => SyscallResult(sys_eventfd(a1 as u32) as u64, 0),
        SYS_RT_TGSIGQUEUEINFO      => SyscallResult(sys_rt_tgsigqueueinfo(a1 as i32, a2 as i32, a3 as i32, a4 as usize) as u64, 0),
        SYS_RECVMMSG               => SyscallResult(sys_recvmmsg(a1 as i32, a2 as usize, a3 as u32, a4 as u32, a5 as usize) as u64, 0),
        SYS_PROCESS_VM_READV       => SyscallResult(sys_process_vm_readv(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize, saved_r9_from_rsp(current_rsp) as u64) as u64, 0),
        SYS_PROCESS_VM_WRITEV      => SyscallResult(sys_process_vm_writev(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize, saved_r9_from_rsp(current_rsp) as u64) as u64, 0),
        SYS_USTAT                  => SyscallResult((-38i64) as u64, 0), // [T-103] -ENOSYS: obsoleta, se usa statfs (antes inventaba bloques libres)
        SYS_SETFSUID               => SyscallResult(sys_setfsuid(a1 as u32) as u64, 0),
        SYS_SETFSGID               => SyscallResult(sys_setfsgid(a1 as u32) as u64, 0),
        SYS_PTRACE                 => SyscallResult(sys_ptrace(a1 as i64, a2 as i64, a3 as usize, a4 as usize) as u64, 0),
        SYS_MOUNT                  => SyscallResult(sys_mount(a1 as usize, a2 as usize, a3 as usize, a4 as u64, a5 as usize) as u64, 0),
        SYS_UMOUNT2                => SyscallResult(sys_umount2(a1 as usize, a2 as i32) as u64, 0),
        num if num >= crate::lkm::ksyms::DYNAMIC_SYSCALL_BASE => {
            if let Some(res) = crate::lkm::ksyms::dispatch_dynamic_syscall(num, a1, a2, a3, a4, a5) {
                SyscallResult(res as u64, 0)
            } else {
                SyscallResult((-38i64) as u64, 0)
            }
        }
        // [2.2.0, limpieza 2c] IPC System V (shm*/sem*/msg*, semtimedop): era una maqueta
        // (shmat devolvia una direccion sin mapear, semop no bloqueaba, msgrcv ignoraba
        // msgtyp); -ENOSYS como Linux sin CONFIG_SYSVIPC hasta implementarla de verdad.
        // [2.2.0, limpieza 2c] 45 syscalls nativas sin implementar caen aqui: antes validaban los argumentos
        // y FINGIAN exito (seccomp/landlock/chroot/unshare sin aislar nada, io_uring y
        // perf/bpf/userfaultfd con un descriptor de /dev/null, open_by_handle_at abriendo
        // siempre /etc/hostname, ioperm/iopl sin mapa de puertos...). Ahora -ENOSYS, como
        // Linux con lo que no tiene: glibc y musl lo esperan y caen a su alternativa.
        // Los que faltan: T-103 en docs/plan/TICKETS.md (antes PENDIENTES, etapa 2c).
        _          => SyscallResult((-38i64) as u64, 0),
    }
}

#[no_mangle]
pub extern "C" fn syscall_dispatch(
    num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64,
    current_rsp: u64,
) -> SyscallResult {
    // [T-058, RFC-0012 §3] Frontera: un proceso de Linux por la puerta nativa.
    if !abi_gate::check(abi_gate::ABI_PORTIX, num) { return SyscallResult(-38i64 as u64, 0); }
    record_syscall(num | 0x8000_0000, 1); // bit 31: ABI nativa
    // [T-026] Ventana con IF=0: al soltarse se cierra y se publica en /proc/smp.
    let _if0_window = crate::time::pit::If0Window::open_if_if0(num, 0, a1, a2, a3);
    // [T-025 E3d] Cerrojo grande del núcleo durante toda la syscall (se suelta
    // en los puntos de espera; ver `arch::bkl`).
    let _cgn = crate::arch::bkl::Guard::acquire();
    // [Trazador] Trazador de llamadas al sistema con marcas de tiempo TSC.
    let tsc_start = crate::system::devsuite::trace_enter();
    let rebobinado = mark_rewind_entry(current_rsp); // [T-211]
    let res = syscall_dispatch_core(num, a1, a2, a3, a4, a5, current_rsp);
    mark_rewind_exit(rebobinado, current_rsp, res.1);
    crate::system::devsuite::trace_exit(tsc_start, num, a1, res.0 as i64, true);
    // Sólo se despachan señales si el proceso continúa en el mismo frame
    // (new_rsp == 0) y el syscall no reemplaza el contexto de Ring 3.
    if res.1 == 0 && !syscall_has_no_user_return(num) {
        let _ = crate::process::signals::deliver_pending(current_rsp, Some(res.0));
        // [CONTROL DE TRABAJOS] Si la señal detuvo al proceso no puede volver a
        // Ring 3: se cede la CPU y, si no hay nadie más listo, se espera en
        // `hlt` hasta que SIGCONT/SIGKILL lo saque de `Stopped`.
        if crate::process::current_is_stopped() {
            let next = park_stopped_current();
            if next != 0 { return SyscallResult(res.0, next); }
        }
        // [2.2.0] Punto seguro: si un tick dentro de esta syscall agotó la
        // rodaja, se cede aquí la CPU (el resultado ya va en el frame saliente).
        // [2.2.0] Volcado diferido de ext2 vencido (barato si no hay nada).
        crate::drivers::storage::vfs::flush_if_due();
        // [2.2.0] Fuera de su máscara de afinidad: deja esta CPU ya.
        let sw = crate::process::scheduler::migrate_if_outside_mask(current_rsp, saved_cs_from_rsp(current_rsp), res.0 as u64);
        if sw != 0 { record_syscall(num, 2); return SyscallResult(res.0, sw); }
        let sw = crate::process::yield_if_slice_spent(current_rsp, saved_cs_from_rsp(current_rsp));
        if sw != 0 { record_syscall(num, 2); return SyscallResult(res.0, sw); }
    }
    record_syscall(num, 2);
    res
}
