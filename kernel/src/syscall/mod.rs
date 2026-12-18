// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
// Documentado en T-224.
#![deny(clippy::undocumented_unsafe_blocks)]

// Disposable-image hook: inject a retirement timeout, never in production.
#[cfg(portix_tlb_fault_test)]
static T033_RETIRE_TIMEOUT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

extern crate alloc;
use crate::drivers::serial;
use crate::drivers::storage::vfs;
use crate::mem::paging::{self, PAGE_SIZE};
use crate::process::{self, FdEntry, FdType};
use crate::drivers::input::keyboard::{KeyboardState, Key};
use crate::arch::Spinlock;
use crate::arch::isr_handlers::{pop_ring3_scancode, set_stdin_blocked, clear_stdin_blocked};

fn alloc_page() -> Option<usize> {
    // [Fase B.4] brk/mmap: asignador de marcos físicos (alias alto), no montículo.
    paging::asignar_marco_usuario()
}

fn verify_user_buffer(buf: usize, len: usize) -> bool {
    // [CICLO 50 / T1c] `read(fd, NULL, 0)` / `write(fd, NULL, 0)` son válidos en
    // Linux (devuelven 0 sin tocar el puntero): tcc/musl los emiten. Sólo se
    // valida el puntero cuando hay bytes que transferir.
    if len == 0 { return true; }
    if buf < 0x1000 { return false; }
    if buf >= crate::process::USER_STACK_TOP { return false; }
    match buf.checked_add(len) {
        Some(e) => e <= crate::process::USER_STACK_TOP,
        None => false,
    }
}

fn verify_user_string(ptr: usize, max_len: usize) -> bool {
    if ptr < 0x1000 { return false; }
    if ptr >= crate::process::USER_STACK_TOP { return false; }
    if max_len == 0 { return false; }
    // [CICLO 49 / T1] Sólo se exige que el PRIMER byte sea de usuario: la
    // longitud real la decide el NUL (copy_cstr_from_user valida cada página).
    true
}


pub mod numbers;
pub mod types;
pub mod futex;
pub mod cerrojos;
pub mod sueno;
pub mod numa;
pub mod robusta;
pub mod syslog;
pub mod pkeys;
pub mod raiz;
pub mod vm_remoto;
pub mod acceso_proceso;
pub mod montaje;

pub use numbers::*;
pub use types::*;


/// [Señales] Núcleo del despachador nativo de llamadas al sistema.
/// La entrega de señales pendientes se realiza en el envoltorio público
/// `syscall_dispatch` una vez conocido el resultado del syscall.
/// [T-025 E3d] Tope de seguridad de las esperas bloqueantes (tuberías, sockets,
/// eventfd, inotify) en ticks de 10 ms. Era 10 s: con dos CPUs, un `execve` de
/// cc1 (38 MB cargados bajo el cerrojo grande) retrasaba al escritor más de
/// 10 s y el lector (`grep` de un `gcc -v … | grep | head`) devolvía un EOF
/// falso → `head` salía → cc1 moría por SIGPIPE. POSIX no tiene tope: se deja
/// uno de 10 min sólo como red contra un cuelgue total, no como semántica.
const TOPE_BLOQUEO_TICKS: u64 = 60_000;

fn syscall_dispatch_core(
    num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64,
    current_rsp: u64,
) -> SyscallResult {
    match num {
        SYS_EXIT   => sys_exit(a1 as usize),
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
        SYS_PPOLL                  => SyscallResult(sys_ppoll_con_mascara(a1 as usize, a2 as usize, a3 as usize, a4 as usize, false, 0) as u64, 0),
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
        SYS_CHROOT                 => SyscallResult(raiz::sys_chroot(a1 as usize) as u64, 0),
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

// ─────────────────────────────────────────────────────────────────────────────
//  [Señales] Entrega de señales en el retorno de syscall
// ─────────────────────────────────────────────────────────────────────────────
/// Syscalls que no regresan al contexto de usuario invocado (el frame de
/// Ring 3 desaparece), por lo que no admiten entrega de señales en el retorno.
fn syscall_has_no_user_return(num: u64) -> bool {
    num == SYS_EXIT || num == SYS_EXECVE || num == SYS_EXECVEAT
}

/// [T-025 E3d] Última syscall por CPU (número | fase<<32; fase 1 = dentro, 2 = salió),
/// para el volcado de diagnóstico `^]` (`process::volcado_smp`).
/// [2.2.0] Una línea de caché por CPU: se escribe dos veces por syscall y,
/// en un array plano, la de la CPU 0 y la de la 1 compartían línea.
#[repr(align(64))]
struct UltimaSyscall(core::sync::atomic::AtomicU64);
static ULTIMA_SYSCALL: [UltimaSyscall; crate::arch::percpu::MAX_CPUS] =
    [const { UltimaSyscall(core::sync::atomic::AtomicU64::new(0)) }; crate::arch::percpu::MAX_CPUS];
#[inline]
fn anotar_syscall(num: u64, fase: u64) {
    let i = crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1);
    ULTIMA_SYSCALL[i].0.store((num & 0xFFFF_FFFF) | (fase << 32), core::sync::atomic::Ordering::Relaxed);
}
pub fn ultima_syscall(cpu: usize) -> (u32, u32) {
    let v = ULTIMA_SYSCALL[cpu.min(crate::arch::percpu::MAX_CPUS - 1)].0.load(core::sync::atomic::Ordering::Relaxed);
    (v as u32, (v >> 32) as u32)
}

#[no_mangle]
pub extern "C" fn syscall_dispatch(
    num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64,
    current_rsp: u64,
) -> SyscallResult {
    anotar_syscall(num | 0x8000_0000, 1); // bit 31: ABI nativa
    // [T-026] Ventana con IF=0: al soltarse se cierra y se publica en /proc/smp.
    let _ventana_if0 = crate::time::pit::VentanaIf0::abrir_si_if0(num, 0, a1, a2, a3);
    // [T-025 E3d] Cerrojo grande del núcleo durante toda la syscall (se suelta
    // en los puntos de espera; ver `arch::bkl`).
    let _cgn = crate::arch::bkl::Guard::tomar();
    // [Trazador] Trazador de llamadas al sistema con marcas de tiempo TSC.
    let tsc_start = crate::system::devsuite::trace_enter();
    let rebobinado = marca_rebobinado_entrada(current_rsp); // [T-211]
    let res = syscall_dispatch_core(num, a1, a2, a3, a4, a5, current_rsp);
    marca_rebobinado_salida(rebobinado, current_rsp, res.1);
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
        crate::drivers::storage::vfs::volcar_si_vencido();
        // [2.2.0] Fuera de su máscara de afinidad: deja esta CPU ya.
        let sw = crate::process::scheduler::migrar_si_fuera_de_mascara(current_rsp, saved_cs_from_rsp(current_rsp), res.0 as u64);
        if sw != 0 { anotar_syscall(num, 2); return SyscallResult(res.0, sw); }
        let sw = crate::process::ceder_si_rodaja_agotada(current_rsp, saved_cs_from_rsp(current_rsp));
        if sw != 0 { anotar_syscall(num, 2); return SyscallResult(res.0, sw); }
    }
    anotar_syscall(num, 2);
    res
}

/// [CONTROL DE TRABAJOS] El proceso en curso quedó detenido al salir de una
/// syscall: no puede volver a Ring 3. Cede la CPU (devuelve el `kernel_rsp` del
/// siguiente, sin retomar el cerrojo grande) o, si no hay nadie listo, espera en
/// `hlt` hasta que SIGCONT/SIGKILL lo saque de `Stopped` y devuelve 0.
/// [T-224] Antes el mismo bucle estaba copiado en la ABI nativa y en la Linux.
fn park_stopped_current() -> u64 {
    let d_cgn = crate::arch::bkl::soltar_todo(); // [E3d] no retener el cerrojo detenido
    loop {
        let next = crate::process::switch_away();
        if next != 0 { return next; }
        // SAFETY: ring 0 con IF=0 y sin cerrojos (`soltar_todo`): se espera una
        // interrupción y se vuelve con IF=0, como estaba.
        unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); }
        if !crate::process::current_is_stopped() { break; }
    }
    crate::arch::bkl::retomar(d_cgn);
    // [2.2.0] Reanudado sin cambio de contexto: DR del trazador.
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de
    // esta CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`).
    unsafe {
        let cur = crate::process::current_raw();
        if !cur.is_null() {
            (*cur).state = crate::process::ProcessState::Running;
            crate::arch::debug_regs::apply_for(&*cur);
        }
    }
    0
}

/// El proceso en curso sigue en esta CPU tras una espera (o tras decidir no
/// esperar): vuelve a `Running` y deja de estar en una espera interrumpible.
/// [T-224] Antes eran siete copias de la misma escritura con su `unsafe`.
fn resume_current_running() {
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de
    // esta CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`).
    unsafe {
        let cur = crate::process::current_raw();
        if !cur.is_null() {
            (*cur).state = crate::process::ProcessState::Running;
            (*cur).espera_interrumpible = crate::process::ESPERA_NO;
        }
    }
}

/// El proceso en curso da por agotada su rodaja (cede la CPU en el próximo
/// punto de planificación). [T-224] Antes, tres copias con su `unsafe`.
fn exhaust_current_slice() {
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de
    // esta CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`).
    unsafe {
        let cur = crate::process::current_raw();
        if !cur.is_null() { (*cur).ticks_used = crate::process::TIME_SLICE; }
    }
}

/// Abandona la syscall por la salida del proceso en curso (`process_exit_trampoline`:
/// recoge el código de `exit_code`, lo deja Zombie y cambia de proceso). No vuelve.
/// [T-224] Antes, tres copias de `unsafe { ring3_exit_trampoline() }`.
fn exit_via_trampoline() -> ! {
    // SAFETY: `ring3_exit_trampoline` (arch/isr.asm) alinea la pila y llama a
    // `process_exit_trampoline`, que no vuelve; no lee nada de quien llama. Los
    // llamadores ya dejaron `exit_code` y cerraron lo que les toca.
    unsafe { ring3_exit_trampoline(); }
    unreachable!()
}

/// Barrido del despertador (`wake_blocked`) desde una espera activa con `hlt`.
/// [T-224] Antes, cuatro copias con su `unsafe`.
fn wake_sleepers() {
    // SAFETY: `wake_blocked` no pide nada a quien llama: toma la tabla con `try_lock`
    // (si está ocupada se salta el barrido) y solo cambia ranuras bajo esa guarda.
    unsafe { process::wake_blocked(); }
}

/// [T-211] Proceso y RIP del marco al entrar en la syscall.
#[inline(always)]
fn marca_rebobinado_entrada(current_rsp: u64) -> (*mut crate::process::Process, u64) {
    if current_rsp < 0x1000 { return (core::ptr::null_mut(), 0); }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa el
    // despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
    // `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    // `current_rsp >= 0x1000` se comprueba arriba.
    let rip = unsafe { core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_RIP) as *const u64) };
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se devuelve tal cual y
    // `marca_rebobinado_salida` lo comprueba.
    let cur = unsafe { crate::process::current_raw() };
    clear_eintr_restart(cur);
    (cur, rip)
}

/// [T-254] La syscall rebobinada se está repitiendo (o el proceso hace otra):
/// la marca de `esperar_senal` ya no describe su marco.
#[inline(always)]
fn clear_eintr_restart(cur: *mut crate::process::Process) {
    if cur.is_null() { return; }
    // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
    // CPU (ver `current_raw`); sólo este proceso, mientras corre, escribe este campo.
    unsafe { (*cur).eintr_restart_rip = 0; }
}

/// [T-211] Si la syscall cede la CPU (`new_rsp != 0`), anota en el proceso que
/// la llamó si dejó el RIP rebobinado a la instrucción de syscall: al volver se
/// repetirá y será ella la que vea la señal y decida `EINTR` o reinicio, así
/// que `reanudar_en_usuario` no debe entregar nada en ese marco (salvo
/// SIGKILL). Se escribe antes de que el stub cambie de pila: el proceso aún no
/// puede correr en otra CPU (`diferir_liberacion`).
#[inline(always)]
fn marca_rebobinado_salida((cur, rip0): (*mut crate::process::Process, u64), current_rsp: u64, new_rsp: u64) {
    if new_rsp == 0 || cur.is_null() || current_rsp < 0x1000 { return; }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa el
    // despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
    // `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    // `current_rsp >= 0x1000` se comprueba arriba.
    let rip = unsafe { core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_RIP) as *const u64) };
    // SAFETY: `cur` viene de `marca_rebobinado_entrada` de esta misma syscall, no es null
    // (comprobado arriba) y es la ranura del proceso en curso de esta CPU (ver `current_raw`).
    unsafe { (*cur).sys_rebobinada = rip == rip0.wrapping_sub(2); }
}

// ── Linux ABI x86_64 Compatibility Layer (Syscall Translation) ──────────

/// [Señales] Núcleo del traductor de ABI Linux x86_64.
fn linux_syscall_dispatch_core(
    num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64,
    current_rsp: u64,
) -> SyscallResult {
    // [T-004] Traza de syscalls Linux (nr y args) para procesos cuyo nombre
    // empieza por el prefijo indicado: diagnóstico de arranques que rompen
    // (así se encontraron TCGETS de 60 B, RDX≠0 y time(2)). Desactivada por
    // defecto: activar cambiando STRACE_PREFIJO a Some("/usr/bin/...").
    const STRACE_PREFIJO: Option<&str> = None;
    let mut trazar = false;
    if let Some(prefijo) = STRACE_PREFIJO {
        if let Some(p) = process::current_process() {
            if p.name_str().starts_with(prefijo) {
                trazar = true;
                serial::write_str("[STRACE] nr="); serial::write_usize(num as usize);
                serial::write_str(" a1="); serial::write_hex(a1 as usize);
                serial::write_str(" a2="); serial::write_hex(a2 as usize);
                serial::write_str(" a3="); serial::write_hex(a3 as usize);
                serial::write_str("\n");
            }
        }
    }
    // [2.2.0] Sonda de coste 0x5F0D: prólogo y epílogo completos, cuerpo vacío.
    if num == 0x5F0D { return SyscallResult(0, 0); }
    // [2.2.0] Sonda 0x5F0F: coste de un CPUID en el núcleo (a1 = 1: con el XCR0 de antes).
    if num == 0x5F0F { return SyscallResult(crate::arch::fpu::sonda_cpuid(a1 == 1), 0); }
    let resultado = linux_syscall_match(num, a1, a2, a3, a4, a5, current_rsp);
    if trazar {
        // [b190] También el valor devuelto (así se ve QUÉ syscall falla, no solo cuál se llamó).
        serial::write_str("[STRACE]   -> "); serial::write_hex(resultado.0 as usize); serial::write_str("\n");
    }
    resultado
}

#[inline(always)]
fn linux_syscall_match(
    num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64,
    current_rsp: u64,
) -> SyscallResult {
    match num {
        0 => { // sys_read(fd, buf, count)
            let (res, sw) = sys_read_reiniciable(a1 as i32, a2 as usize, a3 as usize, current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(0, sw) } else { SyscallResult(res as u64, sw) }
        }
        1 => { // sys_write(fd, buf, count)
            SyscallResult(sys_write(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        2 => { // sys_open(filename, flags, mode)
            SyscallResult(sys_open(a1 as usize, a2 as u32, a3 as u32) as u64, 0)
        }
        3 => { // sys_close(fd)
            SyscallResult(sys_close(a1 as i32) as u64, 0)
        }
        4 => { // sys_stat(filename, statbuf)
            SyscallResult(sys_stat(a1 as usize, a2 as usize) as u64, 0)
        }
        5 => { // sys_fstat(fd, statbuf)
            SyscallResult(sys_fstat(a1 as i32, a2 as usize) as u64, 0)
        }
        6 => { // [CICLO 49 / T1] sys_lstat(path, statbuf): lo usa `ls -l` de busybox (musl)
            SyscallResult(sys_lstat(a1 as usize, a2 as usize) as u64, 0)
        }
        103 => { // [2.2.0] syslog(type, buf, len): `dmesg` de busybox/util-linux (klogctl)
            SyscallResult(syslog::sys_syslog(a1 as i32, a2 as usize, a3 as i32) as u64, 0)
        }
        329 => { // [2.2.0] pkey_mprotect(addr, len, prot, pkey): sin PKU, sólo -1/0 (pkeys.rs)
            SyscallResult(pkeys::sys_pkey_mprotect(a1 as usize, a2 as usize, a3 as i32, a4 as i32) as u64, 0)
        }
        330 => { // [2.2.0] pkey_alloc(flags, access_rights): -ENOSPC sin PKU
            SyscallResult(pkeys::sys_pkey_alloc(a1, a2) as u64, 0)
        }
        310 => { // [2.2.0] process_vm_readv(pid, lvec, liovcnt, rvec, riovcnt, flags): copia real (vm_remoto.rs)
            SyscallResult(vm_remoto::process_vm_rw(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize, saved_r9_from_rsp(current_rsp), false) as u64, 0)
        }
        311 => { // [2.2.0] process_vm_writev
            SyscallResult(vm_remoto::process_vm_rw(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize, saved_r9_from_rsp(current_rsp), true) as u64, 0)
        }
        161 => { // [2.2.0] chroot(path): raíz por proceso (raiz.rs)
            SyscallResult(raiz::sys_chroot(a1 as usize) as u64, 0)
        }
        331 => { // [2.2.0] pkey_free(pkey)
            SyscallResult(pkeys::sys_pkey_free(a1 as i32) as u64, 0)
        }
        332 => { // [CICLO 49 / T1] sys_statx(dirfd, path, flags, mask, buf)
            SyscallResult(sys_statx(a1 as i32, a2 as usize, a3 as i32, a4 as u32, a5 as usize) as u64, 0)
        }
        7 => { // sys_poll(fds, nfds, timeout)
            SyscallResult(sys_poll(a1 as usize, a2 as usize, a3 as i32) as u64, 0)
        }
        8 => { // sys_lseek(fd, offset, whence)
            SyscallResult(sys_lseek(a1 as i32, a2 as i64, a3 as i32) as u64, 0)
        }
        9 => { // sys_mmap(addr, len, prot, flags, fd, offset)
            // [CICLO 50 / T1b] el 6.º argumento (offset de fichero) viaja en r9.
            let a6 = saved_r9_from_rsp(current_rsp);
            SyscallResult(sys_mmap(a1 as usize, a2 as usize, a3 as u32, a4 as u32, a5 as i32, a6 as i64) as u64, 0)
        }
        10 => { // sys_mprotect
            SyscallResult(sys_mprotect(a1 as usize, a2 as usize, a3 as i32) as u64, 0)
        }
        11 => { // sys_munmap(addr, len)
            SyscallResult(sys_munmap(a1 as usize, a2 as usize) as u64, 0)
        }
        12 => { // sys_brk(brk)
            SyscallResult(sys_brk(a1 as usize) as u64, 0)
        }
        13 => { // Linux rt_sigaction: handler, flags, restorer, mask (32 B)
            SyscallResult(sys_linux_rt_sigaction(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0)
        }
        14 => { // Linux rt_sigprocmask: sigset_t del kernel tiene 8 bytes
            SyscallResult(sys_linux_rt_sigprocmask(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0)
        }
        15 => { // Linux rt_sigreturn no recibe argumentos; usa RSP de usuario
            sys_rt_sigreturn(0, current_rsp)
        }
        16 => { // sys_ioctl
            SyscallResult(sys_ioctl(a1 as i32, a2 as u64, a3 as usize) as u64, 0)
        }
        23 => { // Linux select: timeval y fd_sets mutables
            SyscallResult(sys_select(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize) as u64, 0)
        }
        17 => { // sys_pread64
            SyscallResult(sys_pread64(a1 as i32, a2 as usize, a3 as usize, a4 as i64) as u64, 0)
        }
        18 => { // sys_pwrite64
            SyscallResult(sys_pwrite64(a1 as i32, a2 as usize, a3 as usize, a4 as i64) as u64, 0)
        }
        19 => { // sys_readv(fd, iov, iovcnt) [T-003] musl fread() grande (gas) lo usa
            let (n, new_rsp) = sys_readv(a1 as i32, a2 as usize, a3 as i32, current_rsp);
            SyscallResult(n as u64, new_rsp)
        }
        20 => { // sys_writev(fd, iov, iovcnt)
            SyscallResult(sys_writev(a1 as i32, a2 as usize, a3 as i32) as u64, 0)
        }
        95 => { // sys_umask(mask) [T-003] gcc al crear temporales
            SyscallResult(crate::process::set_current_umask(a1 as u32) as u64, 0)
        }
        201 => { // sys_time(tloc) [T-004] glibc sin vDSO: time(NULL)
            let seg = crate::time::rtc::now_epoch() as u64; // RTC CMOS real
            if a1 != 0 {
                if !verify_user_buffer(a1 as usize, 8) { return SyscallResult((-14i64) as u64, 0); }
                if paging::copy_to_user(a1 as usize, &seg.to_le_bytes()).is_err() { return SyscallResult((-14i64) as u64, 0); }
            }
            SyscallResult(seg, 0)
        }
        98 => { // sys_getrusage(who, usage) [T-003] gcc/collect2 lo piden al terminar
            SyscallResult(sys_getrusage(a1 as i32, a2 as usize) as u64, 0)
        }
        21 => { // sys_access(filename, mode)
            SyscallResult(sys_access(a1 as usize, a2 as i32) as u64, 0)
        }
        26 => { // sys_msync(addr, len, flags)
            SyscallResult(sys_msync(a1 as usize, a2 as usize, a3 as i32) as u64, 0)
        }
        22 => { // sys_pipe(fildes)
            SyscallResult(sys_pipe(a1 as usize) as u64, 0)
        }
        24 => { // sys_sched_yield
            SyscallResult(0, sys_yield_switch(current_rsp))
        }
        39 => { // sys_getpid
            SyscallResult(sys_getpid(), 0)
        }
        41 => { // sys_socket
            SyscallResult(sys_socket(a1 as i32, a2 as i32, a3 as i32) as u64, 0)
        }
        42 => { // sys_connect
            SyscallResult(sys_connect(a1 as i32, a2 as usize, a3 as u32) as u64, 0)
        }
        43 => { // sys_accept
            SyscallResult(sys_accept(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        44 => { // sys_sendto
            SyscallResult(sys_sendto(a1 as i32, a2 as usize, a3 as usize, a4 as i32, a5 as usize, 16) as u64, 0)
        }
        45 => { // sys_recvfrom
            SyscallResult(sys_recvfrom(a1 as i32, a2 as usize, a3 as usize, a4 as i32, a5 as usize, 0) as u64, 0)
        }
        46 => { // [T-006] sys_sendmsg: mensajes Wayland y SCM_RIGHTS
            SyscallResult(sys_sendmsg(a1 as i32, a2 as usize, a3 as i32) as u64, 0)
        }
        47 => { // [T-006] sys_recvmsg: eventos Wayland y descriptores recibidos
            SyscallResult(sys_recvmsg(a1 as i32, a2 as usize, a3 as i32) as u64, 0)
        }
        49 => { // sys_bind
            SyscallResult(sys_bind(a1 as i32, a2 as usize, a3 as u32) as u64, 0)
        }
        50 => { // sys_listen
            SyscallResult(sys_listen(a1 as i32, a2 as i32) as u64, 0)
        }
        52 => { // [T-004] sys_getpeername: bash lo llama sobre stdin para saber si es un socket
            SyscallResult(sys_getpeername(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        54 => { // [b191] sys_setsockopt: la JVM (suite 71) lo pedía y recibía ENOSYS; misma firma que la nativa
            SyscallResult(sys_setsockopt(a1 as i32, a2 as i32, a3 as i32, a4 as usize, a5 as u32) as u64, 0)
        }
        55 => { // [b191] sys_getsockopt
            SyscallResult(sys_getsockopt(a1 as i32, a2 as i32, a3 as i32, a4 as usize, a5 as usize) as u64, 0)
        }
        53 => { // [T-038] sys_socketpair(domain, type, protocol, sv): la capa Linux NO la tenía
                // (sólo existía con el número 105 del dialecto nativo), así que cualquier binario
                // de distro recibía ENOSYS. Devuelve 0 y dos descriptores en sv[0], sv[1].
            SyscallResult(sys_socketpair(a1 as i32, a2 as i32, a3 as i32, a4 as usize) as u64, 0)
        }
        111 => { // [T-004] sys_getpgrp: bash (control de trabajos) = getpgid(0)
            SyscallResult(match crate::process::get_pgid(0) { Some(pgid) => pgid, None => (-3i64) as u64 }, 0)
        }
        51 => { // sys_getsockname
            SyscallResult(sys_getsockname(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        56 => { // sys_clone
            SyscallResult(sys_clone(a1, a2 as usize, a3 as usize, a4 as usize, a5 as usize, current_rsp) as u64, 0)
        }
        57 => { // sys_fork
            SyscallResult(sys_fork(current_rsp) as u64, 0)
        }
        59 => { // sys_execve
            sys_execve(a1 as usize, a2 as usize, a3 as usize, current_rsp)
        }
        60 => { // sys_exit: termina SOLO el hilo llamador (T-005)
            sys_exit_hilo(a1 as usize, current_rsp)
        }
        231 => { // sys_exit_group: termina todos los hilos del proceso
            sys_exit_group(a1 as usize)
        }
        61 => { // sys_wait4(pid, status, options, rusage)
            let (res, sw) = sys_wait4(a1 as i64, a2 as usize, a3 as u32, a4 as usize, current_rsp);
            // [FRENTE C-4] Reinicio transparente (semantica ERESTARTSYS de Linux).
            if res == SYSCALL_RESTART { SyscallResult(61, sw) } else { SyscallResult(res as u64, sw) }
        }
        234 => { // [T-005] sys_tgkill(tgid, tid, sig): tid debe pertenecer al grupo tgid
            let ok = match process::process_by_pid(a2) { Some(t) => t.tgid == a1 || t.pid == a1, None => false };
            if !ok { SyscallResult((-3i64) as u64, 0) } else { SyscallResult(sys_kill(a2, a3 as i32) as u64, 0) }
        }
        200 => { // [T-004] sys_tkill(tid, sig)
            SyscallResult(sys_kill(a1, a2 as i32) as u64, 0)
        }
        221 => { // [T-004] sys_fadvise64(fd, offset, len, advice): consejo de caché; coreutils sort/cat lo emiten
            if a1 as i32 >= 0 && process::current_process().and_then(|p| process::fd_get(p, a1 as usize)).is_some() { SyscallResult(0, 0) } else { SyscallResult((-9i64) as u64, 0) }
        }
        62 => { // sys_kill
            SyscallResult(sys_kill(a1, a2 as i32) as u64, 0)
        }
        63 => { // sys_uname
            SyscallResult(sys_uname(a1 as usize) as u64, 0)
        }
        72 => { // sys_fcntl
            SyscallResult(sys_fcntl(a1 as i32, a2 as i32, a3 as usize) as u64, 0)
        }
        79 => { // sys_getcwd
            SyscallResult(sys_getcwd(a1 as usize, a2 as usize) as u64, 0)
        }
        81 => { // [T-004] sys_fchdir: find(1) de findutils lo usa para descender
            SyscallResult(sys_fchdir(a1 as i32) as u64, 0)
        }
        137 => { // [T-004] sys_statfs(path, buf): struct statfs de 120 B con datos reales del FS
            SyscallResult(sys_statfs_linux(a1 as usize, a2 as usize) as u64, 0)
        }
        138 => { // [T-004] sys_fstatfs(fd, buf)
            SyscallResult(sys_fstatfs_linux(a1 as i32, a2 as usize) as u64, 0)
        }
        80 => { // sys_chdir
            SyscallResult(sys_chdir(a1 as usize) as u64, 0)
        }
        83 => { // sys_mkdir
            SyscallResult(sys_mkdir(a1 as usize, a2 as u32) as u64, 0)
        }
        84 => { // sys_rmdir
            SyscallResult(sys_rmdir(a1 as usize) as u64, 0)
        }
        87 => { // sys_unlink
            SyscallResult(sys_unlink(a1 as usize) as u64, 0)
        }
        280 => { // [CICLO 49 / T1] sys_utimensat(dirfd, path, times, flags): `touch` de busybox
            SyscallResult(sys_utimensat(a1 as i32, a2 as usize, a3 as usize, a4 as i32) as u64, 0)
        }
        88 => { // sys_symlink
            SyscallResult(sys_symlink(a1 as usize, a2 as usize) as u64, 0)
        }
        89 => { // sys_readlink
            SyscallResult(sys_readlink(a1 as usize, a2 as usize, a3 as usize) as u64, 0)
        }
        96 => { // sys_gettimeofday
            SyscallResult(sys_gettimeofday(a1 as usize, a2 as usize) as u64, 0)
        }
        99 => { // sys_sysinfo
            SyscallResult(sys_sysinfo(a1 as usize) as u64, 0)
        }
        101 => { // sys_ptrace
            SyscallResult(sys_ptrace(a1 as i64, a2 as i64, a3 as usize, a4 as usize) as u64, 0)
        }
        102 => { // sys_getuid
            SyscallResult(crate::process::current_uid() as u64, 0)
        }
        104 => { // sys_getgid
            SyscallResult(crate::process::current_gid() as u64, 0)
        }
        107 => { // sys_geteuid
            SyscallResult(crate::process::current_euid() as u64, 0)
        }
        108 => { // sys_getegid
            SyscallResult(crate::process::current_egid() as u64, 0)
        }
        110 => { // sys_getppid
            SyscallResult(sys_getppid(), 0)
        }
        127 => { // Linux rt_sigpending(set, sigsetsize)
            SyscallResult(sys_linux_rt_sigpending(a1 as usize, a2 as usize) as u64, 0)
        }
        128 => { // Linux rt_sigtimedwait(set, info, timeout, sigsetsize)
            SyscallResult(sys_rt_sigtimedwait(a1 as usize, a2 as usize, a3 as usize, a4 as usize, true) as u64, 0)
        }
        130 => { // sys_rt_sigsuspend(mask, sigsetsize)
            let (res, sw) = sys_rt_sigsuspend(a1 as usize, a2 as usize, current_rsp, true);
            if res == SYSCALL_RESTART { SyscallResult(130, sw) } else { SyscallResult(res as u64, sw) }
        }
        131 => { // sys_sigaltstack
            SyscallResult(sys_sigaltstack(a1 as usize, a2 as usize) as u64, 0)
        }
        157 => { // sys_prctl
            SyscallResult(sys_prctl(a1 as i32, a2 as u64, a3 as u64, a4 as u64, a5 as u64) as u64, 0)
        }
        158 => { // sys_arch_prctl
            SyscallResult(sys_arch_prctl(a1 as i32, a2 as usize) as u64, 0)
        }
        165 => { // sys_mount
            SyscallResult(sys_mount(a1 as usize, a2 as usize, a3 as usize, a4 as u64, a5 as usize) as u64, 0)
        }
        166 => { // sys_umount2
            SyscallResult(sys_umount2(a1 as usize, a2 as i32) as u64, 0)
        }
        186 => { // sys_gettid: el tid propio (distinto por hilo desde T-005)
            SyscallResult(sys_gettid(), 0)
        }
        27 => { // sys_mincore(addr, len, vec): SDL2/glibc lo consultan; existia
                // como syscall nativo pero sin entrada en el traductor Linux.
            SyscallResult(sys_mincore(a1 as usize, a2 as usize, a3 as usize) as u64, 0)
        }
        28 => { // sys_madvise(addr, len, advice): glibc lo emite al liberar pilas de hilos
            SyscallResult(sys_madvise(a1 as usize, a2 as usize, a3 as i32) as u64, 0)
        }
        25 => { // sys_mremap(old, old_size, new_size, flags, new_addr) [b190]: realloc() de glibc
                // sobre trozos mmap-eados (CPython al crecer listas/dicts grandes) pasa por aqui.
            SyscallResult(sys_mremap(a1 as usize, a2 as usize, a3 as usize, a4 as i32, a5 as usize) as u64, 0)
        }
        36 => { // sys_getitimer(which, curr) [b190]
            SyscallResult(sys_getitimer(a1 as i32, a2 as usize) as u64, 0)
        }
        37 => { // sys_alarm(seconds) [b190]
            SyscallResult(process::alarm(a1 as u32) as u64, 0)
        }
        38 => { // sys_setitimer(which, new, old) [b190]: signal.setitimer de CPython (solo it_value;
                // it_interval no se rearma: limite anotado en TICKETS)
            SyscallResult(sys_setitimer(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        436 => { // sys_close_range(first, last, flags) [b190]: posix_spawn de glibc 2.41 (closefrom)
                 // lo usa en el hijo; sin el, subprocess de CPython muere con rc=127.
            SyscallResult(sys_close_range(a1 as u32, a2 as u32, a3 as u32) as u64, 0)
        }
        35 => { // sys_nanosleep(req, rem) [b190]: lo usa el codigo sin libc (nasm) y libcs antiguas;
                // glibc moderna pasa por clock_nanosleep (230). Equivale a CLOCK_MONOTONIC relativo.
            let (res, sw) = sys_clock_nanosleep(1, 0, a1 as usize, a2 as usize, current_rsp);
            SyscallResult(res as u64, sw)
        }
        219 => { // [2.2.0] restart_syscall: reanuda la espera de un bloque de reinicio; sin él, -EINTR
            let (r, sw) = sys_restart_syscall(current_rsp);
            SyscallResult(r as u64, sw)
        }
        230 => { // sys_clock_nanosleep(clock, flags, req, rem): nanosleep() de glibc pasa por aquí
            let (res, sw) = sys_clock_nanosleep(a1 as i32, a2 as i32, a3 as usize, a4 as usize, current_rsp);
            SyscallResult(res as u64, sw)
        }
        202 => { // sys_futex(uaddr, op, val, timeout, uaddr2, val3) — val3 viaja en r9
            let (res, sw) = sys_futex(a1 as usize, a2 as i32, a3 as u32, a4 as usize, a5 as usize, saved_r9_from_rsp(current_rsp) as u32, current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(202, sw) } else { SyscallResult(res as u64, sw) }
        }
        203 => { // sys_sched_setaffinity
            SyscallResult(sys_sched_setaffinity(a1 as i64, a2 as usize, a3 as usize) as u64, 0)
        }
        204 => { // sys_sched_getaffinity
            SyscallResult(sys_sched_getaffinity(a1 as i64, a2 as usize, a3 as usize) as u64, 0)
        }
        217 => { // sys_getdents64
            SyscallResult(sys_getdents64(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        218 => { // sys_set_tid_address
            SyscallResult(sys_set_tid_address(a1 as usize) as u64, 0)
        }
        164 => { // [T-103] settimeofday(tv, tz): real, solo root
            SyscallResult(sys_settimeofday(a1 as usize, a2 as usize) as u64, 0)
        }
        227 => { // [T-103] clock_settime(clockid, tp): real, solo root
            SyscallResult(sys_clock_settime(a1 as i32, a2 as usize) as u64, 0)
        }
        228 => { // sys_clock_gettime
            SyscallResult(sys_clock_gettime(a1 as i32, a2 as usize) as u64, 0)
        }
        229 => { // sys_clock_getres [b191]: el JVM la usa para decidir si hay reloj monotónico
            // utilizable. [2.2.0] La misma tabla que la ABI nativa (antes: 1 ns para
            // cualquier id ≥ 0, aunque el reloj avanzara a saltos de 10 ms o no
            // existiera). Los relojes de CPU de un pid/hilo (ids negativos) van por
            // ticks: 10 ms.
            if (a1 as i32) >= 0 {
                return SyscallResult(sys_clock_getres(a1 as i32, a2 as usize) as i64 as u64, 0);
            }
            if a2 != 0 {
                let ts = [0u64, 10_000_000u64];
                let bytes = crate::mem::plain::as_bytes(&ts);
                if paging::copy_to_user(a2 as usize, bytes).is_err() { return SyscallResult((-14i64) as u64, 0); }
            }
            SyscallResult(0, 0)
        }
        309 => { // sys_getcpu [b191]; sin esto glibc cae al vsyscall 0xFFFFFFFFFF600800 (#PF). [T-017] núcleo real.
            let cpu = crate::arch::percpu::indice_actual() as u32;
            if a1 != 0 && paging::copy_to_user(a1 as usize, &cpu.to_ne_bytes()).is_err() { return SyscallResult((-14i64) as u64, 0); }
            if a2 != 0 && paging::copy_to_user(a2 as usize, &0u32.to_ne_bytes()).is_err() { return SyscallResult((-14i64) as u64, 0); }
            SyscallResult(0, 0)
        }
        257 => { // sys_openat
            SyscallResult(sys_openat(a1 as i32, a2 as usize, a3 as u32, a4 as u32) as u64, 0)
        }
        262 => { // sys_newfstatat
            SyscallResult(sys_fstatat(a1 as i32, a2 as usize, a3 as usize, a4 as i32) as u64, 0)
        }
        452 => { // [2.1.0] fchmodat2 (Linux 6.6): glibc >= 2.39 lo prueba primero en fchmodat con flags
            SyscallResult(sys_fchmodat2(a1 as i32, a2 as usize, a3 as u32, a4 as i32) as i64 as u64, 0)
        }
        267 => { // sys_readlinkat
            SyscallResult(sys_readlinkat(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0)
        }
        269 => { // sys_faccessat: TRES argumentos en Linux (flags sólo en faccessat2, 439)
            SyscallResult(sys_faccessat(a1 as i32, a2 as usize, a3 as i32, 0) as u64, 0)
        }
        270 => { // Linux pselect6: el sexto argumento es el par {sigset*, size}
            SyscallResult(sys_pselect6(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize,
                saved_r9_from_rsp(current_rsp) as usize, true) as u64, 0)
        }
        271 => { // [T-006] sys_ppoll: bucle de eventos de GLib/GTK4
            SyscallResult(sys_linux_ppoll(a1 as usize, a2 as usize, a3 as usize,
                                          a4 as usize, a5 as usize) as u64, 0)
        }
        73 => { // sys_flock [b191]: misma rutina nativa (valida fd y operación)
            SyscallResult(sys_flock(a1 as i32, a2 as i32) as u64, 0)
        }
        273 => { // sys_set_robust_list
            SyscallResult(sys_set_robust_list(a1 as usize, a2 as usize) as u64, 0)
        }
        274 => { // sys_get_robust_list
            SyscallResult(sys_get_robust_list(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        112 => { // [T-006] setsid: forkpty/login_tty de weston-terminal
            SyscallResult(match crate::process::setsid() { Ok(sid) => sid, Err(e) => e as u64 }, 0)
        }
        117 => { // sys_setresuid
            SyscallResult(sys_setresuid(a1 as u32, a2 as u32, a3 as u32) as u64, 0)
        }
        118 => { // sys_getresuid: GLib comprueba credenciales al inicializar
            SyscallResult(sys_getresuid(a1 as usize, a2 as usize, a3 as usize) as u64, 0)
        }
        119 => { // sys_setresgid
            SyscallResult(sys_setresgid(a1 as u32, a2 as u32, a3 as u32) as u64, 0)
        }
        120 => { // sys_getresgid
            SyscallResult(sys_getresgid(a1 as usize, a2 as usize, a3 as usize) as u64, 0)
        }
        122 => { // [2.1.1] setfsuid: devuelve siempre el fsuid anterior (nunca -errno)
            SyscallResult(process::setfsuid(a1 as u32) as u64, 0)
        }
        123 => { // [2.1.1] setfsgid
            SyscallResult(process::setfsgid(a1 as u32) as u64, 0)
        }
        109 => { // [HITO2] setpgid: los hijos de posix_spawn (ninja) lo exigen
            SyscallResult(match process::set_pgid(a1 as u64, a2 as u64) {
                Ok(()) => 0u64, Err(e) => e as u64,
            }, 0)
        }
        121 => { // [HITO2] getpgid
            SyscallResult(match process::get_pgid(a1 as u64) {
                Some(v) => v, None => -3i64 as u64,
            }, 0)
        }
        124 => { // [HITO2] getsid
            SyscallResult(match process::getsid(a1 as u64) {
                Some(v) => v, None => -3i64 as u64,
            }, 0)
        }
        213 => { // [HITO2] epoll_create (glibc lo mapea a create1 con flags=0)
            SyscallResult(sys_epoll_create1(0) as u64, 0)
        }
        281 => { // [HITO2] epoll_pwait (a5 = sigmask, ignorada como en wait)
            SyscallResult(sys_linux_epoll_wait(a1 as i32, a2 as usize, a3 as i32, a4 as i32) as u64, 0)
        }
        425 => { SyscallResult(-38i64 as u64, 0) } // [HITO2] io_uring_setup: ENOSYS explicito
        426 => { SyscallResult(-38i64 as u64, 0) } // [HITO2] io_uring_enter: ENOSYS explicito
        427 => { SyscallResult(-38i64 as u64, 0) } // [HITO2] io_uring_register: ENOSYS explicito
        232 => { // [T-006] epoll_wait: adaptador del evento Linux empaquetado
            SyscallResult(sys_linux_epoll_wait(a1 as i32, a2 as usize, a3 as i32, a4 as i32) as u64, 0)
        }
        233 => { // [T-006] epoll_ctl
            SyscallResult(sys_linux_epoll_ctl(a1 as i32, a2 as i32, a3 as i32, a4 as usize) as u64, 0)
        }
        283 => { // [T-006] timerfd_create: cursores/temporizadores de clientes Wayland
            SyscallResult(sys_timerfd_create(a1 as i32, a2 as i32) as u64, 0)
        }
        285 => { // [T-006] sys_fallocate: posix_fallocate del pool wl_shm
            SyscallResult(sys_fallocate(a1 as i32, a2 as i32, a3 as i64, a4 as i64) as u64, 0)
        }
        286 => { // [T-006] timerfd_settime
            SyscallResult(sys_timerfd_settime(a1 as i32, a2 as i32, a3 as usize, a4 as usize) as u64, 0)
        }
        287 => { // [T-006] timerfd_gettime
            SyscallResult(sys_timerfd_gettime(a1 as i32, a2 as usize) as u64, 0)
        }
        288 => { // sys_accept4
            SyscallResult(sys_accept4(a1 as i32, a2 as usize, a3 as usize, a4 as i32) as u64, 0)
        }
        290 => { // sys_eventfd2
            SyscallResult(sys_eventfd2(a1 as u32, a2 as i32) as u64, 0)
        }
        291 => { // sys_epoll_create1
            SyscallResult(sys_epoll_create1(a1 as i32) as u64, 0)
        }
        32 => { // [CICLO 49 / T1] sys_dup: faltaba en el traductor (ash lo usa en cada tuberia)
            SyscallResult(sys_dup(a1 as i32) as u64, 0)
        }
        34 => { // sys_pause [T-001/FIFO]: faltaba en el traductor
            let (res, sw) = sys_pause(current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(34, sw) } else { SyscallResult(res as u64, sw) }
        }
        33 => { // [CICLO 49 / T1] sys_dup2: idem (redirecciones `>`, `|`)
            SyscallResult(sys_dup2(a1 as i32, a2 as i32) as u64, 0)
        }
        // [T-001] Syscalls de ficheros de la ABI Linux que faltaban en la tabla
        // (devolvian ENOSYS a busybox/musl): se traducen a las nativas, que ya
        // operan por el contrato sobre ext2/ramfs.
        74 => SyscallResult(sys_fsync(a1 as i32) as u64, 0),
        75 => SyscallResult(sys_fdatasync(a1 as i32) as u64, 0),
        76 => SyscallResult(sys_truncate(a1 as usize, a2 as i64) as u64, 0),
        77 => SyscallResult(sys_ftruncate(a1 as i32, a2 as i64) as u64, 0),
        82 => SyscallResult(sys_rename(a1 as usize, a2 as usize) as i64 as u64, 0),
        85 => SyscallResult(sys_open(a1 as usize, 0o1101, a2 as u32) as u64, 0), // creat(2) = open(O_CREAT|O_WRONLY|O_TRUNC, mode)
        86 => SyscallResult(sys_link(a1 as usize, a2 as usize) as u64, 0),
        90 => SyscallResult(sys_chmod(a1 as usize, a2 as u32) as u64, 0),
        91 => SyscallResult(sys_fchmod(a1 as i32, a2 as u32) as u64, 0),
        92 => SyscallResult(sys_chown(a1 as usize, a2 as u32, a3 as u32) as u64, 0),
        93 => SyscallResult(sys_fchown(a1 as i32, a2 as u32, a3 as u32) as u64, 0),
        94 => SyscallResult(sys_lchown(a1 as usize, a2 as u32, a3 as u32) as i64 as u64, 0),
        133 => SyscallResult(sys_mknod(a1 as usize, a2 as u32, a3) as u64, 0),
        162 => SyscallResult(sys_sync() as u64, 0),
        258 => SyscallResult(sys_mkdirat(a1 as i32, a2 as usize, a3 as u32) as i64 as u64, 0),
        259 => SyscallResult(sys_mknodat(a1 as i32, a2 as usize, a3 as u32, a4) as i64 as u64, 0),
        260 => SyscallResult(sys_fchownat(a1 as i32, a2 as usize, a3 as u32, a4 as u32, a5 as i32) as i64 as u64, 0),
        263 => SyscallResult(sys_unlinkat(a1 as i32, a2 as usize, a3 as i32) as i64 as u64, 0),
        264 => SyscallResult(sys_renameat(a1 as i32, a2 as usize, a3 as i32, a4 as usize) as i64 as u64, 0),
        265 => SyscallResult(sys_linkat(a1 as i32, a2 as usize, a3 as i32, a4 as usize, a5 as i32) as i64 as u64, 0),
        266 => SyscallResult(sys_symlinkat(a1 as usize, a2 as i32, a3 as usize) as i64 as u64, 0),
        // [2.1.0] fchmodat de Linux tiene TRES argumentos (los flags llegaron con
        // fchmodat2, nr 452): leer r10 como flags daba EINVAL con basura en r10
        // y GNU chmod fallaba («changing permissions of ...: Invalid argument»).
        268 => SyscallResult(sys_fchmodat(a1 as i32, a2 as usize, a3 as u32, 0) as i64 as u64, 0),
        // [2.1.0] xattr con numeración Linux (188-199). Los manejadores existían
        // sólo en la tabla nativa (SYS_*XATTR 295-306): `ls -l` de coreutils
        // recibía ENOSYS en lgetxattr/llistxattr por cada fichero listado.
        188 => SyscallResult(sys_setxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize, a5 as i32) as i64 as u64, 0),
        189 => SyscallResult(sys_lsetxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize, a5 as i32) as i64 as u64, 0),
        190 => SyscallResult(sys_fsetxattr(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as i32) as i64 as u64, 0),
        191 => SyscallResult(sys_getxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        192 => SyscallResult(sys_lgetxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        193 => SyscallResult(sys_fgetxattr(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        194 => SyscallResult(sys_listxattr(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        195 => SyscallResult(sys_llistxattr(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        196 => SyscallResult(sys_flistxattr(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        197 => SyscallResult(sys_removexattr(a1 as usize, a2 as usize) as i64 as u64, 0),
        198 => SyscallResult(sys_lremovexattr(a1 as usize, a2 as usize) as i64 as u64, 0),
        199 => SyscallResult(sys_fremovexattr(a1 as i32, a2 as usize) as i64 as u64, 0),
        306 => SyscallResult(sys_syncfs(a1 as i32) as u64, 0),
        292 => { // sys_dup3
            SyscallResult(sys_dup3(a1 as i32, a2 as i32, a3 as i32) as u64, 0)
        }
        293 => { // sys_pipe2
            SyscallResult(sys_pipe2(a1 as usize, a2 as i32) as u64, 0)
        }
        302 => { // sys_prlimit64
            SyscallResult(sys_prlimit64(a1 as i32, a2 as i32, a3 as usize, a4 as usize) as u64, 0)
        }
        318 => { // sys_getrandom
            SyscallResult(sys_getrandom(a1 as usize, a2 as usize, a3 as u32) as u64, 0)
        }
        319 => { // [T-006] sys_memfd_create: objeto anónimo para wl_shm
            SyscallResult(sys_memfd_create(a1 as usize, a2 as u32) as u64, 0)
        }
        334 => { // [2.2.0, limpieza 2c] rseq: antes devolvia 0 sin registrar nada; glibc
            // trata -ENOSYS como un nucleo sin rseq (sched_getcpu cae a getcpu).
            SyscallResult((-38i64) as u64, 0)
        }
        435 => { // sys_clone3
            SyscallResult(sys_clone3(a1 as usize, a2 as usize, current_rsp) as u64, 0)
        }
        439 => { // sys_faccessat2
            SyscallResult(sys_faccessat2(a1 as i32, a2 as usize, a3 as i32, a4 as i32) as u64, 0)
        }
        #[cfg(portix_tlb_fault_test)]
        491 => SyscallResult(process::exec_test_dispatch_arm(true) as u64, 0),
        #[cfg(portix_tlb_fault_test)]
        492 => SyscallResult(process::exec_test_dispatch_held(), 0),
        #[cfg(portix_tlb_fault_test)]
        493 => SyscallResult(process::exec_test_dispatch_arm(false) as u64, 0),
        #[cfg(portix_tlb_fault_test)]
        495 => SyscallResult(process::exec_test_propiedad_ocupada() as u64, 0),
        #[cfg(portix_tlb_fault_test)]
        496 => SyscallResult(process::exec_test_retener_propiedad() as u64, 0),
        #[cfg(portix_tlb_fault_test)]
        497 => {
            process::exec_test_sin_acuse();
            SyscallResult(0, 0)
        }
        #[cfg(portix_tlb_fault_test)]
        498 => {
            T033_RETIRE_TIMEOUT.store(true, core::sync::atomic::Ordering::SeqCst);
            SyscallResult(0, 0)
        }
        #[cfg(portix_tlb_fault_test)]
        499 => { // Sólo en imagen desechable: hacer fallar el próximo TLB shootdown.
            crate::arch::smp::tlb_test_fallar_siguiente();
            SyscallResult(0, 0)
        }
        #[cfg(portix_tlb_fault_test)]
        500 => { // Disposable-image negative probe: current context has no handoff.
            let pid = crate::arch::percpu::pid_actual();
            assert!(pid != 0, "negative exit-contract probe requires a running process");
            serial::write_str("[T033-EXIT-CONTRACT-TRIGGER] pid=");
            serial::write_usize(pid as usize);
            serial::write_str(" own_cpu=1 handoff=0\n");
            process::process_exit(pid, 0);
            serial::write_str("[T033-EXIT-CONTRACT-FAIL] process_exit returned\n");
            SyscallResult(0, 0)
        }
        _ => {
            // [FRENTE C-5] Número Linux SIN traducción explícita. Antes se
            // delegaba al despachador nativo con el MISMO número, pero las
            // tablas no coinciden (Linux 0=read vs Portix 0=exit, Linux
            // 23=select vs Portix 23=waitpid...): un binario Linux podía
            // ejecutar un syscall arbitrario de Portix. Ahora se contabiliza
            // (contador + mapa de bits, visible en /proc/abi y `abicoverage`)
            // y se devuelve -ENOSYS (38), que es lo que glibc/musl esperan.
            crate::system::devsuite::note_linux_fallback(num);
            { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                serial::write_str("[ABI] syscall Linux sin traduccion nr=");
                serial::write_usize(num as usize);
                serial::write_str(" -> ENOSYS\n");
            }
            SyscallResult((-38i64) as u64, 0)
        }
    }
}

/// [Señales] Envoltorio del traductor Linux: entrega señales pendientes al
/// regresar a Ring 3 (equivalente al `prepare_exit_to_usermode` de Linux).
#[no_mangle]
pub extern "C" fn linux_syscall_dispatch(
    num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64,
    current_rsp: u64,
) -> SyscallResult {
    // [2.2.0] Sonda de coste 0x5F0C (portix-bench syscall): llega a Rust y
    // vuelve sin prólogo ni epílogo.
    if num == 0x5F0C { return SyscallResult(0, 0); }
    if let Some(r) = try_bkl_free_syscall(num, a1, a2, a3, a4, a5, current_rsp) { return r; }
    // [2.2.0] Reparto del tramo "vida": sólo con /proc/sys/portix/perfil_vida.
    let vida = perfil_exec::vida_activa();
    let t_vida0 = if vida { perfil_exec::tsc() } else { 0 };
    // [Trazador] Trazador de llamadas al sistema (ABI Linux x86_64).
    anotar_syscall(num, 1);
    // [T-026] Ventana con IF=0 (ABI Linux). Se cierra al salir de la función.
    // [2.2.0] Sin mirar RFLAGS (`pushfq` es microcódigo): sólo se llega aquí
    // desde `syscall_entry`, y SYSCALL siempre entra con IF=0 (FMASK).
    let _ventana_if0 = crate::time::pit::VentanaIf0::abrir_args(num, 1, a1, a2, a3);
    let t_bkl0 = if vida { perfil_exec::tsc() } else { 0 };
    let _cgn = crate::arch::bkl::Guard::tomar(); // [T-025 E3d]
    let t_bkl = if vida { perfil_exec::tsc().wrapping_sub(t_bkl0) } else { 0 };
    crate::system::devsuite::note_linux_call();
    // [HITO2-DEFECTO10] Últimos syscalls del proceso (diagnóstico temporal).
    // [2.2.0] Sin el cerrojo de la tabla: son campos del propio proceso.
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
    // que nadie más mueve ni libera mientras corre (ver `current_raw`).
    // Solo se tocan campos de diagnóstico del propio proceso.
    unsafe {
        let p = crate::process::current_raw();
        if !p.is_null() {
            (*p).ultimo_nr3 = (*p).ultimo_nr2;
            (*p).ultimo_nr2 = (*p).ultimo_nr;
            (*p).ultimo_nr = num as u32;
        }
    }
    let tsc_start = crate::system::devsuite::trace_enter();
    if matches!(num, 60 | 231) { perfil_exec::entrar_salida(crate::arch::percpu::pid_actual()); }
    let rebobinado = marca_rebobinado_entrada(current_rsp); // [T-211]
    let res = linux_syscall_dispatch_core(num, a1, a2, a3, a4, a5, current_rsp);
    marca_rebobinado_salida(rebobinado, current_rsp, res.1);
    finish_linux_syscall(num, a1, a2, a3, res, current_rsp, (vida, t_vida0, t_bkl), tsc_start)
}

/// [2.2.0] /proc/sys/portix/bkl_free: las syscalls de `is_bkl_free` y los
/// fallos de página anónimos de un proceso sin hilos
/// (`paging::materializar_anonima_rapida`) corren sin el cerrojo grande del
/// núcleo. Con dos CPU, dos procesos que llaman a `getppid` o llenan memoria
/// se turnaban el cerrojo en cada llamada o página.
pub static BKL_FREE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(true);

/// [2.2.0] Syscalls Linux que no necesitan el cerrojo grande: sólo leen
/// campos del propio proceso (que no se libera mientras corre) o relojes sin
/// estado compartido, y se protegen solas si tocan algo más (la tabla de
/// procesos tiene su propio cerrojo; un fallo de página al copiar al usuario
/// toma el cerrojo grande en su manejador). Quedan fuera los relojes que leen
/// el RTC (puertos del CMOS compartidos) y todo lo que bloquea o planifica.
#[inline]
fn is_bkl_free(num: u64, a1: u64) -> bool {
    match num {
        // getpid, getuid, getgid, geteuid, getegid, getppid, gettid, getcpu
        39 | 102 | 104 | 107 | 108 | 110 | 186 | 309 => true,
        // clock_gettime / clock_getres de los relojes monotónicos (TSC + tick)
        228 | 229 => matches!(a1 as i32, 1 | 4 | 7),
        _ => false,
    }
}

/// [2.2.0] `stat`, `lstat`, `newfstatat` y `statx` relativos al cwd (sin
/// dirfd: `DIRFD_BASE` es global) se intentan sin el cerrojo grande; lo que
/// tendría que esperar aborta el intento y la syscall se repite con él (ver
/// `bkl::intento_activo`). Con dos CPU, `stat` escalaba ×0,87: las dos se
/// turnaban el cerrojo en cada llamada.
/// [2.2.0] También `open`/`openat` de sólo lectura (sin crear ni truncar),
/// `read` (sólo de ficheros del VFS; lo demás aborta) y `close` (sólo de
/// ficheros del VFS sin cerrojos POSIX vivos): un `open` abortado no reserva
/// el fd, un `read` abortado no mueve la posición, un `close` abortado no
/// quita la entrada.
#[inline]
fn is_stat_attempt(num: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> bool {
    let fdcwd = a1 as i32 == AT_FDCWD;
    // O_NOCTTY, O_NONBLOCK, O_LARGEFILE, O_DIRECTORY, O_NOFOLLOW, O_NOATIME, O_CLOEXEC.
    const OPEN_LECTURA: u32 = 0x100 | 0x800 | 0x8000 | 0x10000 | 0x20000 | 0x40000 | 0x80000;
    match num {
        0 | 3 => !serial::trace_enabled(),
        2 => (a2 as u32 & !OPEN_LECTURA) == 0 && !serial::trace_enabled(),
        257 => fdcwd && (a3 as u32 & !OPEN_LECTURA) == 0 && !serial::trace_enabled(),
        4 | 6 => true,
        // AT_SYMLINK_NOFOLLOW y AT_NO_AUTOMOUNT (0x800); AT_EMPTY_PATH no (fstat).
        262 => fdcwd && (a4 as i32 & !(AT_SYMLINK_NOFOLLOW | 0x800)) == 0,
        332 => fdcwd && (a3 as i32 & !(AT_SYMLINK_NOFOLLOW | 0x800)) == 0,
        _ => false,
    }
}

/// [2.2.0] ¿Hay algo que hacer al volver a Ring 3 que pida el cerrojo
/// grande? (señal entregable, retiro por exec, proceso detenido, rodaja
/// agotada, fuera de su máscara de afinidad o volcado de ext2 vencido). Si
/// no, una syscall de `is_bkl_free` vuelve sin tomarlo. Lecturas sueltas:
/// lo que otra CPU marque un instante después se ve en la siguiente vuelta,
/// igual que si hubiera llegado justo después de esta comprobación.
#[inline]
fn return_work_pending() -> bool {
    if crate::drivers::storage::vfs::volcado_vencido() { return true; }
    if crate::arch::percpu::actual().replanificar.load(core::sync::atomic::Ordering::Relaxed) { return true; }
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
    // que nadie más mueve ni libera mientras corre (ver `current_raw`). Solo se leen campos.
    unsafe {
        let cur = crate::process::current_raw();
        if cur.is_null() { return true; }
        if (*cur).state != crate::process::ProcessState::Running { return true; }
        let pending = core::ptr::read_volatile(core::ptr::addr_of!((*cur).sig_pending));
        let blocked = core::ptr::read_volatile(core::ptr::addr_of!((*cur).sig_blocked));
        if pending & !blocked & !1u64 != 0 { return true; }
        if crate::process::scheduler::fuera_de_su_mascara(cur) { return true; }
        let estricto = crate::process::scheduler::current_estricto();
        if estricto.is_null() || core::ptr::read_volatile(core::ptr::addr_of!((*estricto).exec_retirando)) { return true; }
    }
    false
}

/// [2.2.0] Camino sin el cerrojo grande (ver `is_bkl_free`). Sin trazador de
/// syscalls ni perfil de la vida (los dos los anota el camino normal).
#[inline]
fn try_bkl_free_syscall(num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, current_rsp: u64) -> Option<SyscallResult> {
    let intento = !is_bkl_free(num, a1) && is_stat_attempt(num, a1, a2, a3, a4);
    if !(intento || is_bkl_free(num, a1))
        || !BKL_FREE.load(core::sync::atomic::Ordering::Relaxed)
        || crate::system::devsuite::TRACE_ENABLED.load(core::sync::atomic::Ordering::Relaxed)
        || perfil_exec::vida_activa()
    {
        return None;
    }
    let _ventana_if0 = crate::time::pit::VentanaIf0::abrir_args(num, 1, a1, a2, a3);
    let res = if intento {
        // Proceso sin hilos: nadie más puede desmapear sus búferes mientras la
        // syscall los copia con IF=0 (un `munmap` de otro hilo esperaría el
        // acuse de TLB de esta CPU mientras ella escribe en el marco viejo).
        // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
        // que nadie más mueve ni libera mientras corre (ver `current_raw`). Solo se leen campos.
        let solo = unsafe {
            let cur = crate::process::current_raw();
            !cur.is_null() && !(*cur).es_hilo && (*cur).cr3_compartido != (*cur).cr3
        };
        if !solo { return None; }
        crate::arch::bkl::iniciar_intento();
        let r = linux_syscall_match(num, a1, a2, a3, a4, a5, current_rsp);
        // Abortado: se descarta y se repite entera por el camino normal.
        if !crate::arch::bkl::terminar_intento() { return None; }
        Some(r)
    } else {
        None
    };
    anotar_syscall(num, 1);
    crate::system::devsuite::note_linux_call();
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
    // que nadie más mueve ni libera mientras corre (ver `current_raw`).
    // Solo se tocan campos de diagnóstico del propio proceso.
    unsafe {
        let p = crate::process::current_raw();
        if !p.is_null() {
            (*p).ultimo_nr3 = (*p).ultimo_nr2;
            (*p).ultimo_nr2 = (*p).ultimo_nr;
            (*p).ultimo_nr = num as u32;
        }
    }
    let res = match res { Some(r) => r, None => linux_syscall_match(num, a1, a2, a3, 0, 0, current_rsp) };
    if !return_work_pending() {
        anotar_syscall(num, 2);
        return Some(res);
    }
    // Hay trabajo al volver: el mismo epílogo que el camino normal, con el cerrojo.
    let _cgn = crate::arch::bkl::Guard::tomar();
    Some(finish_linux_syscall(num, a1, a2, a3, res, current_rsp, (false, 0, 0), (0, 0)))
}

/// Epílogo de una syscall Linux: traza, señales, trabajos detenidos, volcado
/// diferido, afinidad y rodaja, con el cerrojo grande tomado.
fn finish_linux_syscall(
    num: u64, a1: u64, a2: u64, a3: u64, res: SyscallResult, current_rsp: u64,
    (vida, t_vida0, t_bkl): (bool, u64, u64), tsc_start: (u64, u64),
) -> SyscallResult {
    crate::system::devsuite::trace_exit(tsc_start, num, a1, res.0 as i64, false);
    // ABI Linux x86_64: 59 execve, 60 exit, 231 exit_group, 322 execveat
    let no_return = matches!(num, 59 | 60 | 231 | 322);
    if vida && !no_return {
        perfil_exec::syscall_en_vida(crate::arch::percpu::pid_actual(), num,
                                     perfil_exec::tsc().wrapping_sub(t_vida0), t_bkl);
    }
    if res.1 == 0 && !no_return {
        let _ = crate::process::signals::deliver_pending(current_rsp, Some(res.0));
        // [CONTROL DE TRABAJOS] Mismo tratamiento de `Stopped` que en la ABI
        // nativa: un binario Linux detenido por SIGTSTP no vuelve a Ring 3.
        if crate::process::current_is_stopped() {
            let next = park_stopped_current();
            if next != 0 { return SyscallResult(res.0, next); }
        }
        // [2.2.0] Punto seguro: si un tick dentro de esta syscall agotó la
        // rodaja, se cede aquí la CPU (el resultado ya va en el frame saliente).
        // [2.2.0] Volcado diferido de ext2 vencido (barato si no hay nada).
        crate::drivers::storage::vfs::volcar_si_vencido();
        // [2.2.0] Fuera de su máscara de afinidad: deja esta CPU ya.
        let sw = crate::process::scheduler::migrar_si_fuera_de_mascara(current_rsp, saved_cs_from_rsp(current_rsp), res.0 as u64);
        if sw != 0 { anotar_syscall(num, 2); return SyscallResult(res.0, sw); }
        let sw = crate::process::ceder_si_rodaja_agotada(current_rsp, saved_cs_from_rsp(current_rsp));
        if sw != 0 { anotar_syscall(num, 2); return SyscallResult(res.0, sw); }
    }
    anotar_syscall(num, 2);
    // [HITO2-DEFECTO8] Traza temporal: cualquier -EAGAIN que salga del núcleo
    // por la ABI Linux, con pid, número de syscall y argumentos.
    if res.0 as i64 == -11 {
        serial::write_str("[EAGAIN] nr=");
        serial::write_usize(num as usize);
        serial::write_str(" pid=");
        serial::write_usize(crate::process::current_pid() as usize);
        serial::write_str(" a1=");
        serial::write_hex(a1 as usize);
        serial::write_str(" a2=");
        serial::write_hex(a2 as usize);
        serial::write_str(" a3=");
        serial::write_hex(a3 as usize);
        serial::write_str("\n");
    }
    if res.0 as i64 == -14 {
        // [E3d] diagnóstico: EFAULT con PID, CPU y número de syscall Linux
        serial::write_str("[EFAULT] nr=");
        serial::write_usize(num as usize);
        serial::write_str(" pid=");
        serial::write_usize(crate::process::current_pid() as usize);
        serial::write_str(" cpu=");
        serial::write_usize(crate::arch::percpu::indice_actual());
        serial::write_str(" a1=");
        serial::write_hex(a1 as usize);
        serial::write_str(" a2=");
        serial::write_hex(a2 as usize);
        serial::write_str("\n");
    }
    res
}

// ── SYS_EXIT ─────────────────────────────────────────────────────────────

fn sys_exit(status: usize) -> ! {
    { let _linea = serial::process_line_block(); serial::write_str("[R3] SYS_EXIT called\n"); }
    if let Some(proc) = process::current_process() {
        proc.exit_code = status as i32;
        // [H2-DIAG] Miga de pan: en qué fd del bucle de cierre se atasca el
        // exit-deadlock (ninja tras el link de Qt6). Rare-path: sólo al morir.
        let pid_dbg = proc.pid;
        for i in 0..process::MAX_FDS {
            let hay = process::tabla_fds(proc)[i].is_some();
            // [2.1.1] Miga de diagnóstico sólo con trazas activas (T-023): son
            // ~35 KB por pasada de test_posix y, con KVM, una salida por byte.
            if hay && serial::trace_enabled() {
                serial::write_str("[EXIT-FD] pid=");
                serial::write_usize(pid_dbg as usize);
                serial::write_str(" fd=");
                serial::write_usize(i);
                serial::write_str(" tipo=");
                match process::tabla_fds(proc)[i].as_ref().map(|e| &e.fd_type) {
                    Some(process::FdType::PipeRead(_)) => serial::write_str("pipeR"),
                    Some(process::FdType::PipeWrite(_)) => serial::write_str("pipeW"),
                    Some(process::FdType::Socket(_)) => serial::write_str("sock"),
                    Some(process::FdType::SocketPairEnd { .. }) => serial::write_str("sockpair"),
                    Some(process::FdType::Device(_)) => serial::write_str("dev"),
                    Some(process::FdType::EventFd(_)) => serial::write_str("eventfd"),
                    Some(process::FdType::Epoll(_)) => serial::write_str("epoll"),
                    Some(process::FdType::TimerFd(_)) => serial::write_str("timerfd"),
                    Some(process::FdType::SignalFd(_)) => serial::write_str("signalfd"),
                    Some(process::FdType::PtyMaster(_)) => serial::write_str("ptyM"),
                    Some(process::FdType::PtySlave(_)) => serial::write_str("ptyS"),
                    Some(process::FdType::Mq(_)) => serial::write_str("mq"),
                    Some(process::FdType::Fanotify(_)) => serial::write_str("fanotify"),
                    Some(process::FdType::Inotify(_)) => serial::write_str("inotify"),
                    Some(_) => serial::write_str("otro"),
                    None => {}
                }
                serial::write_str("\n");
            }
            process::fd_close(proc, i);
        }
        cerrojos::soltar_dueno(if proc.es_hilo { proc.tgid } else { proc.pid });
        if serial::trace_enabled() {
            serial::write_str("[EXIT-FD] bucle de cierre completado pid=");
            serial::write_usize(pid_dbg as usize);
            serial::write_str("\n");
        }
    }
    exit_via_trampoline()
}

/// [T-005] `CLONE_CHILD_CLEARTID`/`set_tid_address`: al morir un hilo el núcleo
/// escribe 0 en `clear_child_tid` y despierta un esperador de ese futex. Es
/// exactamente lo que espera `pthread_join` (musl: `__wait(&t->tid)`;
/// glibc: `futex(&pd->tid)`). Se hace con el espacio de direcciones aún vivo.
fn limpiar_tid_y_despertar(proc: &mut process::Process) {
    // [2.2.0] Como `mm_release` de Linux: primero la lista robusta, después el tid.
    robusta::al_morir(proc);
    let dir = proc.clear_child_tid as usize;
    proc.clear_child_tid = 0;
    if dir != 0 && (dir % 4) == 0 && verify_user_buffer(dir, 4) {
        let _ = paging::copy_to_user(dir, &0u32.to_le_bytes());
        // Como `mm_release`: despertar compartido (vale también si el tid vive
        // en memoria compartida con otro proceso).
        let (kc, ku) = futex::clave(proc.cr3, dir, false);
        let n = futex::despertar(kc, ku, 1, !0);
        { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("[T-005] hilo tid=");
            serial::write_usize(proc.pid as usize);
            serial::write_str(" termina: *tid=0 y futex despertado (");
            serial::write_usize(n as usize);
            serial::write_str(")\n");
        }
    }
    futex::retirar(proc.pid);
}

/// [T-005] `exit(2)`: termina sólo el hilo llamador. En un proceso sin hilos
/// equivale a `exit_group`. Si lo llama el líder con hilos vivos, el líder
/// queda dormido (`lider_salio`) y el proceso acaba con el último hilo.
fn sys_exit_hilo(status: usize, _current_rsp: u64) -> SyscallResult {
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se comprueba contra null antes de usarlo.
    let cur = unsafe { process::current_raw() };
    if cur.is_null() { sys_exit(status); }
    // SAFETY: `cur` no es null (si lo fuera, `sys_exit` de arriba no vuelve) y es la ranura
    // del proceso en curso de esta CPU (ver `current_raw`).
    let (es_hilo, pid, tgid) = unsafe { ((*cur).es_hilo, (*cur).pid, (*cur).tgid) };
    if !es_hilo {
        let vivos = process::tiene_hilos_vivos(pid);
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[T-005] exit(2) del lider pid=");
            serial::write_usize(pid as usize);
            serial::write_str(if vivos { " con hilos vivos\n" } else { " sin hilos vivos\n" });
        }
        if !vivos { sys_exit(status); }
        // Líder con hilos vivos: se duerme para siempre; el último hilo lo cierra.
        // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
        // campos.
        // `&mut *cur` es exclusivo: ningún otro camino guarda referencias a la ranura en curso.
        unsafe {
            limpiar_tid_y_despertar(&mut *cur);
            (*cur).exit_code = status as i32;
            (*cur).lider_salio = true;
            (*cur).espera_interrumpible = crate::process::ESPERA_NO; // [T-190] espera interna: ninguna señal la toca
            (*cur).state = process::ProcessState::Blocked;
            (*cur).sleep_until = 0;
        }
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[T-005] lider pid=");
            serial::write_usize(pid as usize);
            serial::write_str(" salio con hilos vivos: espera al ultimo\n");
        }
        // No guardar el frame de la syscall para reanudarlo directamente en
        // Ring 3: el líder YA salió y jamás debe ejecutar la instrucción que
        // sigue a exit(2). La espera es expropiable en Ring 0; si otro proceso
        // se ejecuta, el líder reanuda aquí y termina desde su propio contexto.
        loop {
            process::wait_hlt_preemptible();
            crate::net::poll();
            wake_sleepers();
            // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
            // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
            // campos.
            // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
            // vuelta); es el mismo trato que da `poner_listo`.
            let (sigkill, code) = unsafe { ((*cur).sig_pending & (1u64 << process::signals::SIGKILL as u64) != 0, (*cur).exit_code) };
            if sigkill {
                // La misma resolución que en la entrega normal distingue el
                // cierre interno del SIGKILL externo y mata el grupo si toca.
                let code = process::signals::preparar_terminacion_por_senal(process::signals::SIGKILL, pid);
                sys_exit(code as usize);
            }
            if !process::tiene_hilos_vivos(pid) {
                // El último hilo salió: terminar en el núcleo, no en Ring 3.
                sys_exit(code as usize);
            }
        }
    }
    // Hilo secundario.
    let ultimo = process::hilos_del_grupo(tgid, pid) == 0;
    // SAFETY: `cur` no es null (`sys_exit` arriba no vuelve) y es la ranura del hilo en curso
    // de esta CPU (ver `current_raw`); `&mut *cur` es exclusivo mientras corre.
    unsafe { limpiar_tid_y_despertar(&mut *cur); }
    { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
        serial::write_str("[T-005] exit del hilo tid=");
        serial::write_usize(pid as usize);
        serial::write_str(" (tgid ");
        serial::write_usize(tgid as usize);
        serial::write_str(")\n");
    }
    if ultimo {
        let code = process::with_process(tgid, |l| if l.lider_salio { Some(l.exit_code) } else { None }).flatten();
        if let Some(code) = code { process::solicitar_cierre_lider(tgid, code, 0); }
    }
    exit_via_trampoline()
}

/// [T-005] `exit_group(2)`: mata a todos los demás hilos del grupo y termina.
fn sys_exit_group(status: usize) -> ! {
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se comprueba contra null antes de usarlo.
    let cur = unsafe { process::current_raw() };
    if !cur.is_null() {
        // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
        // campos.
        let (pid, tgid, es_hilo) = unsafe { ((*cur).pid, (*cur).tgid, (*cur).es_hilo) };
        let grupo = if es_hilo { tgid } else { pid };
        let mut tids = [0u64; 64];
        let n = process::tids_del_grupo(grupo, pid, &mut tids);
        for &t in tids.iter().take(n) {
            // [2.2.0] Un hilo que no está en CPU muere sin volver a ejecutarse:
            // su lista robusta se recorre aquí (mismo espacio de direcciones).
            robusta::al_morir_hilo(t);
            process::terminar_hilo_del_grupo(t, status as i32); // [E3d]
        }
        if n > 0 {
            { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                serial::write_str("[T-005] exit_group: ");
                serial::write_usize(n);
                serial::write_str(" hilos terminados junto al llamador\n");
            }
        }
        if es_hilo {
            // El llamador es un hilo secundario: el proceso termina con su código.
            // SAFETY: `cur` no es null (dentro del `if`) y es la ranura del hilo en curso de esta
            // CPU (ver `current_raw`); `&mut *cur` es exclusivo mientras corre.
            unsafe { limpiar_tid_y_despertar(&mut *cur); }
            // Preserve normal exit status; leader performs its own handoff.
            process::solicitar_cierre_lider(tgid, status as i32, 0);
            exit_via_trampoline()
        }
    }
    sys_exit(status)
}

// ── SYS_WRITE ────────────────────────────────────────────────────────────

fn sys_write(fd: i32, buf: usize, count: usize) -> i64 {
    if count == 0 { return 0; }
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    if !verify_user_buffer(buf, count) {
        serial::write_str("[SYSCALL] sys_write: invalid user buffer\n");
        return -14;
    }
    // [T-037] `verify_user_buffer` sólo comprueba el RANGO: un búfer desmapeado o
    // bajo PROT_NONE dentro del rango de usuario lo atravesaba, y la ruta de
    // tubería devolvía una cuenta corta (0 o 128) en vez de EFAULT porque copiaba
    // por trozos y cortaba al primero que fallaba. Linux publica de forma atómica
    // toda escritura <= PIPE_BUF (4096): o entra completa o el write falla con
    // EFAULT sin dejar nada en el receptor. Se valida el rango COMPLETO antes de
    // escribir sólo en ese caso; las escrituras mayores conservan la cuenta corta.
    const PIPE_BUF_LINUX: usize = 4096;
    if count <= PIPE_BUF_LINUX && !crate::mem::paging::is_user_range_safe(buf, count) {
        serial::write_str("[SYSCALL] sys_write: rango de usuario no accesible (EFAULT)\n");
        return -14;
    }
    // Check if this is a device or pipe FD first
    if let Some(proc) = process::current_process() {
        if let Some(entry) = process::fd_get(proc, fd as usize) {
            match entry.fd_type {
                process::FdType::Stdin | process::FdType::PipeRead(_) => {
                    if serial::trace_enabled() {
                        serial::write_str("[SYS] WRITE: read-only fd (EBADF)\n");
                    }
                    return -9;
                }
                process::FdType::Device(ref info) => {
                    let info_clone = *info;
                    return sys_write_device(fd, buf, count, &info_clone);
                }
                process::FdType::PipeWrite(pipe_id) => {
                    if count == 0 { return 0; }
                    // [Señales] POSIX: escritura en tubería sin lectores ->
                    // SIGPIPE al escritor y error EPIPE.
                    if !process::pipe_has_readers(pipe_id) {
                        serial::write_str("[PIPE-SIGPIPE] escritura sin lectores pid=");
                        serial::write_usize(process::current_pid() as usize);
                        serial::write_str(" flags=");
                        serial::write_hex(entry.flags as usize);
                        serial::write_str("\n");
                        crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                        crate::process::signals::note_sigpipe();
                        serial::write_str("[SIG] SIGPIPE: escritura en tuberia sin lectores (EPIPE)\n");
                        return -32; // -EPIPE
                    }
                    let mut kbuf = [0u8; 512];
                    let mut total = 0usize;
                    let no_bloqueante = process::fd_no_bloqueante(entry);
                    while total < count {
                        let to_read = (count - total).min(kbuf.len());
                        if paging::copy_from_user(&mut kbuf[..to_read], buf + total, to_read).is_err() {
                            break;
                        }
                        let mut hecho = 0usize;
                        while hecho < to_read {
                            let n = process::pipe_write_bytes(pipe_id, &kbuf[hecho..to_read]);
                            if n > 0 {
                                hecho += n;
                                total += n;
                                continue;
                            }
                            if !process::pipe_has_readers(pipe_id) {
                                crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                crate::process::signals::note_sigpipe();
                                return if total > 0 { total as i64 } else { -32 };
                            }
                            // Llena: el lector tiene que enterarse de lo ya escrito.
                            process::pipe_despertar_lectores(pipe_id);
                            // [T-004] POSIX: write() sobre una tubería LLENA con lectores
                            // vivos BLOQUEA hasta que el lector consuma (antes devolvía
                            // EAGAIN/cuenta corta y `head -c 100000 /dev/zero | wc -c`
                            // daba 4096 = PIPE_BUF_SIZE). Red de seguridad: 10 min.
                            if no_bloqueante {
                                // [HITO2-DEFECTO8] Traza temporal: escritura no bloqueante sin sitio.
                                serial::write_str("[PIPE-EAGAIN] write no bloqueante pid=");
                                serial::write_usize(process::current_pid() as usize);
                                serial::write_str(" flags=");
                                serial::write_hex(entry.flags as usize);
                                serial::write_str(" lectores=");
                                serial::write_usize(if process::pipe_has_readers(pipe_id) { 1 } else { 0 });
                                serial::write_str("\n");
                                return if total == 0 { -11 } else { total as i64 };
                            }
                            let tope = crate::time::pit::ticks().wrapping_add(TOPE_BLOQUEO_TICKS);
                            while !process::pipe_has_space(pipe_id)
                                && process::pipe_has_readers(pipe_id)
                                && crate::time::pit::ticks() < tope
                                && !crate::process::signals::senal_interrumpe()
                            {
                                crate::process::scheduler::wait_hlt_preemptible();
                            }
                            if !process::pipe_has_readers(pipe_id) {
                                crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                crate::process::signals::note_sigpipe();
                                return if total > 0 { total as i64 } else { -32 }; // EPIPE
                            }
                            if !process::pipe_has_space(pipe_id) {
                                return if total == 0 { -4 } else { total as i64 }; // EINTR / cuenta corta
                            }
                        }
                    }
                    // [2.2.0] Datos nuevos: despertar al lector dormido ahora, no en el tick.
                    process::pipe_despertar_lectores(pipe_id);
                    return total as i64;
                }
                process::FdType::FsFile(info) => {
                    return match sys_write_ramfs(fd, buf, count, info) {
                        Ok(n) => n,
                        // [L3c] errno exacto del sistema de ficheros (EROFS en /boot,
                        // ENOSPC, EFBIG...); -EIO solo si no hubo errno.
                        Err(e) => if e > 0 { -(e as i64) } else { -5 },
                    };
                }
                process::FdType::Socket(sock_id) => {
                    // [T-241] Copia acotada: ver `socket_send_len`.
                    let count = match socket_send_len(sock_id, count) { Ok(n) => n, Err(e) => return e };
                    let mut kbuf = alloc::vec![0u8; count];
                    if paging::copy_from_user(&mut kbuf, buf, count).is_err() {
                        return -14;
                    }
                    return match crate::net::socket::socket_write(sock_id, &kbuf) {
                        Ok(n) => n as i64,
                        Err(e) => e as i64,
                    };
                }
                process::FdType::SocketPairEnd { write_pipe, .. } => {
                    if count == 0 { return 0; }
                    // [DBUS-TRAZA] que bytes cruzan cuando trace_enabled() está activo.
                    if count > 0 && serial::trace_enabled() {
                        let mut m = [0u8; 24];
                        let n = count.min(24);
                        if paging::copy_from_user(&mut m[..n], buf, n).is_ok() {
                            let mut t = alloc::string::String::from("[DBUS-TX] '");
                            for b in m[..n].iter() {
                                if *b >= 0x20 && *b < 0x7f { t.push(*b as char); } else { t.push('.'); }
                            }
                            t.push_str("'\n");
                            crate::drivers::serial::write_str(&t);
                        }
                    }
                    let mut kbuf = [0u8; 128];
                    let mut total = 0;
                    // [HITO2-DEFECTO8] Igual que la tubería anónima: una escritura
                    // BLOQUEANTE sobre el par lleno espera a que el lector consuma.
                    // Antes devolvía -EAGAIN sin mirar O_NONBLOCK, y ahí moría el
                    // `c++ -dM -E` de AUTOMOC: CMake conecta el stdio de sus hijos
                    // con socketpair(), no con pipe(), y el escritor recibía EAGAIN
                    // aunque nunca pidió no bloquear («Resource temporarily
                    // unavailable» al escribir su salida).
                    let no_bloqueante = process::fd_no_bloqueante(entry);
                    while total < count {
                        let to_read = (count - total).min(128);
                        if paging::copy_from_user(&mut kbuf[..to_read], buf + total, to_read).is_err() {
                            break;
                        }
                        for i in 0..to_read {
                            if !process::pipe_write_byte(write_pipe, kbuf[i]) {
                                // Una tubería sin lectores no tiene espacio escribible;
                                // comprobar EPIPE antes de EAGAIN incluso en modo no bloqueante.
                                if !process::pipe_has_readers(write_pipe) {
                                    crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                    crate::process::signals::note_sigpipe();
                                    return if total > 0 { total as i64 } else { -32 }; // EPIPE
                                }
                                if no_bloqueante {
                                    return if total == 0 { -11 } else { total as i64 };
                                }
                                let tope = crate::time::pit::ticks().wrapping_add(TOPE_BLOQUEO_TICKS);
                                while !process::pipe_has_space(write_pipe)
                                    && process::pipe_has_readers(write_pipe)
                                    && crate::time::pit::ticks() < tope
                                    && !crate::process::signals::senal_interrumpe()
                                {
                                    crate::process::scheduler::wait_hlt_preemptible();
                                }
                                if !process::pipe_has_readers(write_pipe) {
                                    crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                    crate::process::signals::note_sigpipe();
                                    return if total > 0 { total as i64 } else { -32 }; // EPIPE
                                }
                                if !process::pipe_write_byte(write_pipe, kbuf[i]) {
                                    return if total == 0 { -4 } else { total as i64 }; // EINTR
                                }
                            }
                            total += 1;
                        }
                    }
                    return total as i64;
                }
                process::FdType::EventFd(id) => {
                    if count < 8 { return -22; }
                    let mut kbuf = [0u8; 8];
                    if paging::copy_from_user(&mut kbuf, buf, 8).is_err() {
                        return -14;
                    }
                    let add_val = u64::from_ne_bytes(kbuf);
                    if add_val == u64::MAX {
                        return -22;
                    }
                    let mut table = process::EVENTFD_TABLE.lock();
                    let ef = match table.fds.get_mut(id as usize) {
                        Some(e) if e.in_use => e,
                        _ => return -9,
                    };
                    if u64::MAX - 1 - ef.val < add_val {
                        if (ef.flags & 0x0800) != 0 {
                            return -11;
                        }
                        return -22;
                    }
                    ef.val += add_val;
                    return 8;
                }
                process::FdType::Epoll(_) | process::FdType::TimerFd(_) | process::FdType::SignalFd(_) => {
                    return -22;
                }
                process::FdType::PtyMaster(id) => {
                    let ptab = process::PTY_TABLE.lock();
                    let slave_pipe = ptab.ptys.get(id as usize).map(|p| p.slave_pipe);
                    drop(ptab);
                    match slave_pipe {
                        Some(_pipe_id) => {
                            let mut kbuf = [0u8; 128];
                            let mut total = 0;
                            while total < count {
                                let to_read = (count - total).min(128);
                                if paging::copy_from_user(&mut kbuf[..to_read], buf + total, to_read).is_err() {
                                    break;
                                }
                                for i in 0..to_read {
                                    // Disciplina termios del PTY (ISIG/ICANON/ECHO/ICRNL);
                                    // el estado por defecto reproduce el VINTR histórico.
                                    if !process::pty_entrada_disiplina(id, kbuf[i]) {
                                        return if total == 0 { -11 } else { total as i64 };
                                    }
                                    total += 1;
                                }
                            }
                            return total as i64;
                        }
                        None => return -9,
                    }
                }
                process::FdType::PtySlave(id) => {
                    let ptab = process::PTY_TABLE.lock();
                    let master_pipe = ptab.ptys.get(id as usize).map(|p| p.master_pipe);
                    drop(ptab);
                    match master_pipe {
                        Some(pipe_id) => {
                            let mut kbuf = [0u8; 128];
                            let mut total = 0;
                            while total < count {
                                let to_read = (count - total).min(128);
                                if paging::copy_from_user(&mut kbuf[..to_read], buf + total, to_read).is_err() {
                                    break;
                                }
                                for i in 0..to_read {
                                    if !process::pipe_write_byte(pipe_id, kbuf[i]) {
                                        return if total == 0 { -11 } else { total as i64 };
                                    }
                                    total += 1;
                                }
                            }
                            return total as i64;
                        }
                        None => return -9,
                    }
                }
                process::FdType::ProcFile(info) => {
                    // [Trazador] Los nodos de control de la suite de desarrollo
                    // (/proc/syscalls, /proc/profiler) admiten escritura.
                    // [T-163, RFC-0025] Como Linux: sin abrirlo para escribir,
                    // EBADF (antes bkl_free se abría de solo lectura y se escribía).
                    if !info.escritura { return -9; } // -EBADF
                    let node = crate::drivers::storage::procfs::node_name(info.file_type);
                    let mut kbuf = [0u8; 32];
                    let to_copy = count.min(kbuf.len());
                    if paging::copy_from_user(&mut kbuf[..to_copy], buf, to_copy).is_err() {
                        return -14; // -EFAULT
                    }
                    let res = crate::system::devsuite::control_write(node, &kbuf[..to_copy]);
                    let _ = info;
                    return res;
                }
                _ => {}
            }
        }
    }
    // [TERM-R3] Un duplicado de stdout/stderr (bash guarda los suyos con
    // F_DUPFD >= 10) escribe en el mismo terminal que el original.
    let es_salida_consola = fd == 1 || fd == 2 || process::current_process()
        .and_then(|p| process::fd_get(p, fd as usize))
        .map(|e| matches!(e.fd_type, process::FdType::Stdout | process::FdType::Stderr))
        .unwrap_or(false);
    if !es_salida_consola {
        return -9;
    }
    let mut total_copied: usize = 0;
    let mut kbuf = [0u8; 256];
    while total_copied < count {
        let to_copy = (count - total_copied).min(256);
        match paging::copy_from_user(&mut kbuf[..to_copy], buf + total_copied, to_copy) {
            Ok(copied) => {
                if copied == 0 { break; }
                serial::write_bytes_usuario(&kbuf[..copied]);
                // [TERM-R3] Terminal real del escritorio (framebuffer) si hay sesión.
                crate::ui::terminal_r3::escribir(&kbuf[..copied]);
                total_copied += copied;
            }
            Err(()) => {
                if total_copied > 0 { return total_copied as i64; }
                return -14;
            }
        }
    }
    total_copied as i64
}

// Simple ring buffer for /dev/kbd — keyboard driver writes, shell reads
const KBD_BUF_SIZE: usize = 256;

struct KbdBuffer {
    data: [u8; KBD_BUF_SIZE],
    head: usize,
    tail: usize,
}

static KBD_BUFFER: Spinlock<KbdBuffer> = Spinlock::new(KbdBuffer {
    data: [0u8; KBD_BUF_SIZE],
    head: 0,
    tail: 0,
});

fn kbd_buf_write(data: &[u8]) {
    let mut buf = KBD_BUFFER.lock();
    for &b in data {
        let next = (buf.head + 1) % KBD_BUF_SIZE;
        if next != buf.tail {
            let h = buf.head;
            buf.data[h] = b;
            buf.head = next;
        }
    }
}

fn kbd_buf_read() -> Option<u8> {
    let mut buf = KBD_BUFFER.lock();
    if buf.tail != buf.head {
        let b = buf.data[buf.tail];
        buf.tail = (buf.tail + 1) % KBD_BUF_SIZE;
        Some(b)
    } else {
        None
    }
}

fn sys_write_device(_fd: i32, buf: usize, count: usize, info: &process::DeviceInfo) -> i64 {
    match info.dev_type {
        process::DeviceType::Null | process::DeviceType::Zero | process::DeviceType::Urandom => count as i64,
        process::DeviceType::Kbd => {
            // Keyboard driver writing scancodes
            let mut kbuf = [0u8; 64];
            let to_copy = count.min(64);
            if paging::copy_from_user(&mut kbuf[..to_copy], buf, to_copy).is_err() {
                return -14;
            }
            kbd_buf_write(&kbuf[..to_copy]);
            serial::write_str("[DEV] /dev/kbd write ");
            serial::write_usize(to_copy);
            serial::write_str(" bytes\n");
            to_copy as i64
        }
        process::DeviceType::Bloque(_) => {
            // [T-090] Los nodos de bloque se leen; escribir en crudo bajo un
            // sistema montado lo corrompería, y aún no se distingue.
            serial::write_str("[DEV] write not supported on block nodes\n");
            -1
        }
        process::DeviceType::Dsp => {
            crate::drivers::audio::audio_write(buf, count)
        }
        process::DeviceType::Tty => {
            // /dev/tty: la salida va al mismo destino que stdout (consola/serie).
            let mut kbuf = [0u8; 256];
            let mut total = 0usize;
            while total < count {
                let to_copy = (count - total).min(256);
                match paging::copy_from_user(&mut kbuf[..to_copy], buf + total, to_copy) {
                    Ok(copied) => {
                        if copied == 0 { break; }
                        serial::write_bytes_usuario(&kbuf[..copied]);
                        crate::ui::terminal_r3::escribir(&kbuf[..copied]);
                        total += copied;
                    }
                    Err(()) => {
                        if total > 0 { return total as i64; }
                        return -14;
                    }
                }
            }
            total as i64
        }
        process::DeviceType::Drm => -22,
    }
}

// ── SYS_GETPID ───────────────────────────────────────────────────────────

fn sys_getpid() -> u64 {
    // [T-005] todos los hilos de un proceso ven el mismo pid (el tgid)
    process::current_process().map(|p| if p.es_hilo { p.tgid } else { p.pid }).unwrap_or(0)
}

// ── Scheduler helpers ────────────────────────────────────────────────────

fn saved_r9_from_rsp(current_rsp: u64) -> u64 {
    if current_rsp < 0x1000 { return 0; }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo
    // pasa el despachador de syscalls o `isr.asm`): KERNEL_FRAME_SIZE bytes vivos mientras dura
    // la llamada, y `FRAME_R9` cae dentro. `read_unaligned`: el stub no promete alineamiento.
    unsafe { core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_R9) as *const u64) }
}

/// CS guardado en el marco de la syscall (256 B de XMM + 15 GPR + RIP = +384).
/// [T-224] Sin marco (`current_rsp` < 0x1000, llamadas internas) da 0, un CS de
/// ring 0: antes leía de la dirección `current_rsp + 384` igualmente.
fn saved_cs_from_rsp(current_rsp: u64) -> u64 {
    if current_rsp < 0x1000 { return 0; }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo
    // pasa el despachador de syscalls o `isr.asm`): KERNEL_FRAME_SIZE bytes vivos mientras dura
    // la llamada, y `FRAME_CS` cae dentro. `read_unaligned`: el stub no promete alineamiento.
    unsafe { core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_CS) as *const u64) }
}

fn sys_yield_switch(current_rsp: u64) -> u64 {
    exhaust_current_slice();
    let cs = saved_cs_from_rsp(current_rsp);
    process::schedule_desde_syscall(current_rsp, cs)
}

// [B / T-015] Contabilidad de los sueños, para poder afirmar o desmentir
// «el proceso se despertó antes de tiempo» sin depender de la consola.
// `cortos` = el bucle terminó con el plazo aún sin vencer y sin señal que lo
// justifique: eso es un retorno temprano de verdad, y es la forma que tendría
// un `nanosleep` que no duerme lo pedido.
pub static SUENOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static SUENOS_CORTOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static SUENOS_CON_SENAL: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static SUENOS_CON_CAMBIO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static SUENO_PEOR_DEFICIT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static SUENO_AVISO: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

fn sys_sleep_switch(ticks: u64, current_rsp: u64) -> u64 {
    {
        use core::sync::atomic::Ordering as O;
        SUENOS.fetch_add(1, O::Relaxed);
    }
    serial::write_str("[R3] SYS_SLEEP ");
    serial::write_usize(ticks as usize);
    serial::write_str(" ticks\n");
    let now = crate::time::pit::ticks();
    let target = now.wrapping_add(ticks);
    if let Some(proc) = process::current_process() {
        proc.sleep_until = target;
        proc.state = process::ProcessState::Blocked;
    }
    exhaust_current_slice();
    let cs = saved_cs_from_rsp(current_rsp);
    let new_rsp = process::schedule_desde_syscall(current_rsp, cs);
    if new_rsp == 0 {
        // [2.2.0] Nadie más puede correr: el proceso espera aquí con `hlt` en vez
        // de ceder la CPU. Para `ctxt` de /proc/stat es lo mismo que en Linux
        // pasar a la tarea ociosa y volver: dos cambios de contexto.
        let mut espero = false;
        while crate::time::pit::ticks() < target {
            espero = true;
            // [CONTROL DE TRABAJOS] señal pendiente (^C/^Z/kill) → el sueño termina ya.
            // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
            // que nadie más mueve ni libera mientras corre (ver `current_raw`). Solo se leen campos.
            unsafe {
                let cur = process::current_raw();
                // Sólo una señal NO bloqueada corta el sueño (POSIX): antes cualquier
                // pendiente lo cortaba, p. ej. la de un temporizador con la señal bloqueada.
                if !cur.is_null() && (((*cur).sig_pending & !(*cur).sig_blocked) != 0 || (*cur).sleep_until == 0) { break; }
            }
            // [RED EN REPOSO] Si nadie más corre, la pila de red sigue viva: se
            // acusan datos, corren los RTO y la ventana anunciada refleja el búfer
            // real aunque el único proceso esté dormido (antes los paquetes se
            // quedaban en el anillo del e1000 hasta la siguiente llamada de red).
            crate::net::poll();
            // [T-025 E3d] Soltar el cerrojo grande mientras se duerme: antes un
            // hilo dormido en un AP retenía el CGN 200 ms y su lider, en el BSP,
            // no podia ni hacer `exit` (T-005 "pthread_exit en main" con SMP).
            process::wait_hlt_preemptible();
        }
        if espero {
            process::carga::cambio_de_contexto();
            process::carga::cambio_de_contexto();
            process::contar_salida_de_cpu(true); // y uno voluntario del que duerme
        }
        // [B / T-015] ¿Salió antes de tiempo? Se mira el reloj, no la intención.
        let fin = crate::time::pit::ticks();
        // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
        // que nadie más mueve ni libera mientras corre (ver `current_raw`). Solo se leen campos.
        let con_senal = unsafe {
            let cur = process::current_raw();
            !cur.is_null() && ((*cur).sig_pending & !(*cur).sig_blocked) != 0
        };
        if fin < target && !con_senal {
            use core::sync::atomic::Ordering as O;
            let deficit = target - fin;
            SUENOS_CORTOS.fetch_add(1, O::Relaxed);
            if deficit > SUENO_PEOR_DEFICIT.load(O::Relaxed) { SUENO_PEOR_DEFICIT.store(deficit, O::Relaxed); }
            if SUENO_AVISO.fetch_add(1, O::Relaxed) < 20 {
                serial::write_str("[SUENO-CORTO] pid=");
                serial::write_usize(process::current_pid() as usize);
                serial::write_str(" pedido=");
                serial::write_usize(ticks as usize);
                serial::write_str(" faltaron=");
                serial::write_usize(deficit as usize);
                serial::write_str(" ticks\n");
            }
        } else if con_senal {
            use core::sync::atomic::Ordering as O;
            SUENOS_CON_SENAL.fetch_add(1, O::Relaxed);
        }
        // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
        // que nadie más mueve ni libera mientras corre (ver `current_raw`).
        unsafe {
            let cur = process::current_raw();
            if !cur.is_null() {
                (*cur).state = process::ProcessState::Running;
                (*cur).sleep_until = 0;
            }
        }
        return 0;
    }
    {
        use core::sync::atomic::Ordering as O;
        SUENOS_CON_CAMBIO.fetch_add(1, O::Relaxed);
    }
    new_rsp
}

// ── SYS_READ ─────────────────────────────────────────────────────────────

fn sys_read(fd: i32, buf: usize, count: usize, current_rsp: u64) -> (i64, u64) {
    sys_read_impl(fd, buf, count, current_rsp, false, false)
}

/// [2.2.0] `read` llamado directamente por el proceso (no desde `readv` ni
/// `recvmsg`): puede bloquearse cediendo la CPU y reiniciarse al despertar.
fn sys_read_reiniciable(fd: i32, buf: usize, count: usize, current_rsp: u64) -> (i64, u64) {
    sys_read_impl(fd, buf, count, current_rsp, false, true)
}

enum EsperaTuberia { Seguir, Intr, Conmutar(u64) }

/// ¿Puede rebobinarse el `syscall`/`int 0x80` de este marco? Sólo comprueba,
/// no toca nada: hay que saberlo ANTES de ceder la CPU, porque después ya no
/// cabe devolver un valor (un 0 sería un EOF falso).
fn syscall_rebobinable(current_rsp: u64) -> bool {
    use crate::process::signals::FRAME_RIP;
    if current_rsp == 0 { return false; }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa el
    // despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
    // `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    // `current_rsp != 0` se comprueba arriba.
    let rip = unsafe { core::ptr::read_unaligned((current_rsp as usize + FRAME_RIP) as *const u64) } as usize;
    if rip < 2 || !verify_user_buffer(rip - 2, 2) { return false; }
    let mut op = [0u8; 2];
    if paging::copy_from_user(&mut op, rip - 2, 2).is_err() { return false; }
    op == [0xCD, 0x80] || op == [0x0F, 0x05]
}

/// [2.2.0] Espera de un `read` sobre una tubería vacía con escritores vivos.
/// Antes el lector daba vueltas con `wait_hlt_preemptible` y sólo volvía a
/// mirar en el siguiente tick: cada ida y vuelta entre dos procesos costaba
/// 10 ms (la línea base lo midió igual con TCG y con KVM). Ahora:
/// 1. si puede reiniciarse, se inscribe en la tubería, queda `Blocked` y
///    cede la CPU; el `write` del otro extremo lo pone `Ready` y la llamada se
///    repite entera al volver (`SYSCALL_RESTART`);
/// 2. si no hay a quién ceder la CPU (o no puede reiniciarse), espera en
///    `hlt` inscrito por CPU y el escritor le manda una IPI.
/// `sleep_until` = siguiente tick es la red: un escritor que no despierte
/// (splice, tee…) deja la misma espera de antes, nunca una más larga. Sólo
/// interrumpe una señal entregable no ignorada (T-005b).
fn esperar_datos_tuberia(tuberia: u32, current_rsp: u64, reiniciable: bool) -> EsperaTuberia {
    let quieta = || !process::pipe_has_data(tuberia) && process::pipe_has_writers(tuberia);
    if !quieta() { return EsperaTuberia::Seguir; }
    if crate::process::signals::senal_interrumpe() { return EsperaTuberia::Intr; }
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se comprueba contra null antes de usarlo.
    let cur = unsafe { process::current_raw() };
    let yo = process::current_pid();
    if reiniciable && !cur.is_null() && syscall_rebobinable(current_rsp)
        && process::pipe_inscribir_lector(tuberia, yo, None)
    {
        // SAFETY: `cur` no es null (lo comprueba el `if`) y es la ranura del proceso en curso de esta
        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
        // campos.
        unsafe {
            (*cur).state = process::ProcessState::Blocked;
            (*cur).sleep_until = crate::time::pit::ticks() + 1;
        }
        // Despertar perdido: el `write` pudo llegar entre la inscripción y el
        // `Blocked` (cuando `poner_listo` aún nos veía `Running`). Se mira de
        // nuevo ya bloqueados; los datos se escriben antes de despertar.
        if quieta() && !crate::process::signals::senal_interrumpe() {
            let cs = saved_cs_from_rsp(current_rsp);
            let new_rsp = process::schedule_desde_syscall(current_rsp, cs);
            if new_rsp != 0 {
                use crate::process::signals::FRAME_RIP;
                let rip_ptr = (current_rsp as usize + FRAME_RIP) as *mut u64;
                // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa el
                // despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
                // `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
                // `syscall_rebobinable` vio un RIP >= 2 detrás de una syscall, así que `- 2` no desborda.
                unsafe { core::ptr::write_unaligned(rip_ptr, core::ptr::read_unaligned(rip_ptr) - 2); }
                return EsperaTuberia::Conmutar(new_rsp);
            }
        }
        // SAFETY: `cur` no es null (lo comprueba el `if`) y es la ranura del proceso en curso de esta
        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
        // campos.
        unsafe {
            (*cur).state = process::ProcessState::Running;
            (*cur).sleep_until = 0;
        }
        process::pipe_retirar_lector(tuberia, yo, None);
    }
    // [2.2.0] Antes de dormir se sondea un rato (una vez por espera): con el
    // otro extremo en otra CPU, el dato suele llegar en unos µs y se ahorran
    // el `hlt` y la IPI (ver `pipe_poll_before_sleep`).
    let mut polled = false;
    loop {
        if !quieta() { return EsperaTuberia::Seguir; }
        if crate::process::signals::senal_interrumpe() { return EsperaTuberia::Intr; }
        if !polled {
            polled = true;
            if process::pipe_poll_before_sleep(&quieta) { continue; }
        }
        let cpu = crate::arch::percpu::indice_actual();
        if !process::pipe_inscribir_lector(tuberia, yo, Some(cpu)) { continue; }
        crate::process::scheduler::wait_hlt_preemptible();
        process::pipe_retirar_lector(tuberia, yo, Some(cpu));
    }
}

// `force_nonblock` es el MSG_DONTWAIT de recvmsg: pertenece a una operación,
// no al estado O_NONBLOCK compartido del descriptor.
fn sys_read_impl(fd: i32, buf: usize, count: usize, current_rsp: u64, force_nonblock: bool, reiniciable: bool) -> (i64, u64) {
    if fd < 0 || fd as usize >= process::MAX_FDS { return (-9, 0); }
    if !verify_user_buffer(buf, count) {
        serial::write_str("[SYSCALL] sys_read: invalid user buffer buf=");
        serial::write_hex(buf);
        serial::write_str(" count=");
        serial::write_usize(count);
        serial::write_str("\n");
        return (-14, 0);
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return (-3, 0),
    };
    let entry = match process::fd_get(&proc, fd as usize) {
        Some(e) => e.clone(),
        None => return (-9, 0),
    };
    // [2.2.0] Sin el cerrojo grande sólo ficheros del VFS (`es_intento`).
    if crate::arch::bkl::intento_activo() && !matches!(entry.fd_type, FdType::FsFile(_)) {
        crate::arch::bkl::abortar_intento();
        return (-11, 0);
    }
    // read de 0 bytes sobre un fd válido: 0 sin tocar nada (semántica Linux).
    if count == 0 { return (0, 0); }
    // [HITO2-DIAG] /dev/udmabuf comparte DeviceType::Null con /dev/null
    // (leer null no es rutina): registrar para ver si Mesa sondea el fd
    // tras el open — escenario de la fase6.
    if let FdType::Device(info) = &entry.fd_type {
        if info.dev_type == process::DeviceType::Null {
            serial::write_str("[NULL-READ] fd=");
            serial::write_usize(fd as usize);
            serial::write_str(" count=");
            serial::write_usize(count);
            serial::write_str("\n");
        }
    }
    match &entry.fd_type {
        // [D-BUS] extremo aceptado de AF_UNIX: se comporta como la tuberia de
        // lectura del par, que es lo que era antes de tener tipo propio.
        FdType::Stdin              => sys_read_stdin(buf, count, current_rsp, reiniciable),
        FdType::Stdout | FdType::Stderr => {
            if serial::trace_enabled() {
                serial::write_str("[SYS] READ: fd not readable\n");
            }
            (-9, 0)
        }
        FdType::FsFile(ref info) => {
            sys_read_ramfile(fd, buf, count, info)
        }
        FdType::Device(ref info) if info.dev_type == process::DeviceType::Drm => {
            loop {
                match crate::drivers::gpu::drm_device::leer_eventos(info.pos, buf, count) {
                    Ok(n) => return (n as i64, 0),
                    Err(-11) => {
                        match crate::drivers::gpu::drm_device::flags_archivo(info.pos) {
                            Ok(flags) if force_nonblock || flags & 0x800 != 0 => return (-11, 0),
                            Ok(_) => {},
                            Err(e) => return (e, 0),
                        }
                        if crate::process::signals::senal_interrumpe() { return (-4, 0); }
                        crate::process::scheduler::wait_hlt_preemptible();
                    }
                    Err(e) => return (e, 0),
                }
            }
        }
        FdType::Device(ref info) if info.dev_type == process::DeviceType::Tty => {
            // /dev/tty: terminal de control — misma cola que stdin (bloqueante).
            sys_read_stdin(buf, count, current_rsp, reiniciable)
        }
        FdType::Device(ref info) => {
            sys_read_device(fd, buf, count, info)
        }
        FdType::PipeRead(pipe_id) => {
            let pid = *pipe_id;
            // [CICLO 47] Semantica POSIX: read() sobre una tuberia vacia con
            // escritores vivos BLOQUEA hasta que llegue un byte, se cierre el
            // ultimo escritor o una senal lo interrumpa. No hay tope de tiempo.
            // [T-005b, defecto 29] Si sale por señal sin datos: -EINTR, nunca 0
            // (EOF falso). [2.2.0] La espera la despierta el escritor.
            let no_bloqueante = process::fd_no_bloqueante(&entry);
            if !no_bloqueante {
                match esperar_datos_tuberia(pid, current_rsp, reiniciable) {
                    EsperaTuberia::Seguir => {}
                    EsperaTuberia::Intr => return (-4, 0), // -EINTR
                    EsperaTuberia::Conmutar(rsp) => return (SYSCALL_RESTART, rsp),
                }
            }
            let mut total_read = 0usize;
            let mut kbuf = [0u8; 512];
            while total_read < count {
                let to_read = (count - total_read).min(kbuf.len());
                let n = process::pipe_read_bytes(pid, &mut kbuf[..to_read]);
                if n == 0 {
                    break;
                }
                if paging::copy_to_user(buf + total_read, &kbuf[..n]).is_err() {
                    return if total_read == 0 { (-14, 0) } else { (total_read as i64, 0) };
                }
                total_read += n;
                if n < to_read {
                    break;
                }
            }
            if total_read == 0 && no_bloqueante && process::pipe_has_writers(pid) {
                // [HITO2-DEFECTO8] Traza temporal: quién y cuándo recibe EAGAIN.
                serial::write_str("[PIPE-EAGAIN] read no bloqueante, sin datos\n");
                return (-11, 0); // -EAGAIN on non-blocking pipe with active writers
            }
            (total_read as i64, 0)
        }
        FdType::PipeWrite(_) => {
            if serial::trace_enabled() {
                serial::write_str("[SYS] READ: write end of pipe not readable\n");
            }
            (-9, 0)
        }
        FdType::Socket(_) => {
            let msg_flags = if force_nonblock { 0x40 } else { 0 }; // MSG_DONTWAIT
            let n = sys_recvfrom(fd, buf, count, msg_flags, 0, 0);
            (n, 0)
        }
        FdType::SocketPairEnd { read_pipe, .. } => {
            let pid = *read_pipe;
            // Como PipeRead: un socket vacío con el par vivo espera sin plazo
            // artificial. Sólo una señal entregable y no ignorada interrumpe;
            // SIGCHLD o una señal bloqueada nunca producen EOF falso.
            if !force_nonblock && !process::fd_no_bloqueante(&entry) {
                while !process::pipe_has_data(pid)
                    && process::pipe_has_writers(pid)
                    && !crate::process::signals::senal_interrumpe()
                {
                    crate::process::scheduler::wait_hlt_preemptible();
                }
                if !process::pipe_has_data(pid) && process::pipe_has_writers(pid) {
                    return (-4, 0); // -EINTR; un escritor vivo no es EOF
                }
            } else if !process::pipe_has_data(pid) && process::pipe_has_writers(pid) {
                return (-11, 0); // -EAGAIN (O_NONBLOCK o MSG_DONTWAIT)
            }
            // [DBUS-TRAZA] que bytes llegan en sentido servidor->cliente con trace_enabled().
            if serial::trace_enabled() {
                let mut m = [0u8; 24];
                let mut n = 0usize;
                {
                    let ptab = process::PIPE_TABLE.lock();
                    if let Some(pp) = ptab.pipes.get(pid as usize) {
                        let ini = pp.tail;
                        let cnt = pp.count.min(24);
                        for k in 0..cnt {
                            m[n] = pp.buf[(ini + k) % process::PIPE_BUF_SIZE];
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    let mut t = alloc::string::String::from("[DBUS-RX] '");
                    for b in m[..n].iter() {
                        if *b >= 0x20 && *b < 0x7f { t.push(*b as char); } else { t.push('.'); }
                    }
                    t.push_str("'\n");
                    crate::drivers::serial::write_str(&t);
                }
            }
            // [T-178] Todo lo que haya en cola hasta `count`, como `PipeRead`.
            // Antes, 128 bytes como mucho por llamada: libuv toma una lectura
            // corta con POLLHUP por fin de datos y perdía el resto de la salida
            // de sus hijos (CMake/AutoMoc, `moc_predefs.h` cortado).
            let mut read_bytes = 0usize;
            let mut kbuf = [0u8; 512];
            while read_bytes < count {
                let to_read = (count - read_bytes).min(kbuf.len());
                let n = process::pipe_read_bytes(pid, &mut kbuf[..to_read]);
                if n == 0 {
                    break;
                }
                if paging::copy_to_user(buf + read_bytes, &kbuf[..n]).is_err() {
                    return if read_bytes == 0 { (-14, 0) } else { (read_bytes as i64, 0) };
                }
                read_bytes += n;
                if n < to_read {
                    break;
                }
            }
            (read_bytes as i64, 0)
        }
        FdType::EventFd(id) => {
            if count < 8 { return (-22, 0); }
            // [CICLO 48] Contador a cero: con EFD_NONBLOCK -EAGAIN; si no,
            // BLOQUEA cediendo la CPU hasta que alguien escriba (tope 10 s o
            // senal). Antes devolvia 0 bytes, imposible para un eventfd.
            let tope = crate::time::pit::ticks().wrapping_add(TOPE_BLOQUEO_TICKS);
            loop {
                let (vacio, nonblock) = {
                    let table = process::EVENTFD_TABLE.lock();
                    match table.fds.get(*id as usize) {
                        Some(e) if e.in_use => (e.val == 0, (e.flags & 0x0800) != 0),
                        _ => return (-9, 0),
                    }
                };
                if !vacio { break; }
                if nonblock || crate::time::pit::ticks() >= tope { return (-11, 0); }
                if crate::process::signals::senal_interrumpe() { return (-4, 0); }
                crate::process::scheduler::wait_hlt_preemptible();
            }
            let mut table = process::EVENTFD_TABLE.lock();
            let ef = match table.fds.get_mut(*id as usize) {
                Some(e) if e.in_use => e,
                _ => return (-9, 0),
            };
            if ef.val == 0 {
                return (-11, 0);
            }
            let ret_val = if (ef.flags & 1) != 0 {
                ef.val -= 1;
                1u64
            } else {
                let v = ef.val;
                ef.val = 0;
                v
            };
            drop(table);
            if paging::copy_to_user(buf, &ret_val.to_ne_bytes()).is_err() {
                return (-14, 0);
            }
            (8, 0)
        }
        FdType::Epoll(_) => {
            (-22, 0)
        }
        FdType::TimerFd(id) => {
            if count < 8 {
                return (-22, 0); // -EINVAL
            }
            let mut table = process::TIMERFD_TABLE.lock();
            let tf = match table.fds.get_mut(*id as usize) {
                Some(t) if t.in_use => t,
                _ => return (-9, 0),
            };
            let cur_ticks = crate::time::pit::ticks();
            let mut expirations = tf.expirations;
            if tf.expire_ticks > 0 && cur_ticks >= tf.expire_ticks {
                expirations += 1;
                if tf.interval_ticks > 0 {
                    let elapsed = cur_ticks - tf.expire_ticks;
                    let extra = elapsed / tf.interval_ticks;
                    expirations += extra;
                    tf.expire_ticks += (extra + 1) * tf.interval_ticks;
                } else {
                    tf.expire_ticks = 0;
                }
            }
            tf.expirations = 0;
            drop(table);

            if expirations == 0 {
                if (entry.flags & 0x800) != 0 {
                    (-11, 0) // -EAGAIN
                } else {
                    (0, 0)
                }
            } else {
                if paging::copy_to_user(buf, &expirations.to_ne_bytes()).is_ok() {
                    (8, 0)
                } else {
                    (-14, 0)
                }
            }
        }
        FdType::SignalFd(id) => {
            if count < core::mem::size_of::<SignalFdSigInfo>() {
                return (-22, 0); // -EINVAL
            }
            let table = process::SIGNALFD_TABLE.lock();
            let mask = match table.fds.get(*id as usize) {
                Some(s) if s.in_use => s.mask,
                _ => return (-9, 0),
            };
            drop(table);

            let pending_signo = process::current_sig_consume(mask);

            match pending_signo {
                Some(signo) => {
                    let mut info = SignalFdSigInfo::default();
                    info.ssi_signo = signo;
                    let info_bytes = crate::mem::plain::as_bytes(&info);
                    if paging::copy_to_user(buf, info_bytes).is_ok() {
                        (core::mem::size_of::<SignalFdSigInfo>() as i64, 0)
                    } else {
                        (-14, 0)
                    }
                }
                None => {
                    if (entry.flags & 0x800) != 0 {
                        (-11, 0) // -EAGAIN
                    } else {
                        (0, 0)
                    }
                }
            }
        }
        FdType::PtyMaster(id) => {
            let ptab = process::PTY_TABLE.lock();
            let master_pipe = ptab.ptys.get(*id as usize).map(|p| p.master_pipe);
            drop(ptab);
            match master_pipe {
                Some(pipe_id) => {
                    let mut kbuf = [0u8; 128];
                    let to_read = count.min(128);
                    let mut read_bytes = 0;
                    while read_bytes < to_read {
                        match process::pipe_read_byte(pipe_id) {
                            Some(b) => {
                                kbuf[read_bytes] = b;
                                read_bytes += 1;
                            }
                            None => break,
                        }
                    }
                    if read_bytes == 0 {
                        (0, 0)
                    } else if paging::copy_to_user(buf, &kbuf[..read_bytes]).is_ok() {
                        (read_bytes as i64, 0)
                    } else {
                        (-14, 0)
                    }
                }
                None => (-9, 0),
            }
        }
        FdType::PtySlave(id) => {
            let ptab = process::PTY_TABLE.lock();
            let slave_pipe = ptab.ptys.get(*id as usize).map(|p| p.slave_pipe);
            let (icanon, vmin, eof_pend) = match ptab.ptys.get(*id as usize) {
                Some(p) => {
                    let lflag = u32::from_le_bytes([p.termios[12], p.termios[13], p.termios[14], p.termios[15]]);
                    (lflag & process::TTY_ICANON != 0, p.termios[23], p.eof_pend) // cc[6]=VMIN
                }
                None => (false, 0u8, false),
            };
            drop(ptab);
            match slave_pipe {
                Some(pipe_id) => {
                    // VEOF: sin datos pendientes, una lectura devuelve EOF (0).
                    if eof_pend && !process::pipe_has_data(pipe_id) {
                        let mut ptab2 = process::PTY_TABLE.lock();
                        if let Some(p) = ptab2.ptys.get_mut(*id as usize) { p.eof_pend = false; }
                        return (0, 0);
                    }
                    // Bloqueo sólo cuando la disciplina lo pide (ICANON o VMIN>=1)
                    // y el fd no es no-bloqueante; por defecto (VMIN=0) se
                    // conserva el comportamiento histórico no bloqueante.
                    let no_bloqueante = process::fd_no_bloqueante(&entry) || force_nonblock;
                    if !no_bloqueante && (icanon || vmin >= 1) {
                        while !process::pipe_has_data(pipe_id)
                            && process::pipe_has_writers(pipe_id)
                            && !crate::process::signals::senal_interrumpe()
                        {
                            crate::process::scheduler::wait_hlt_preemptible();
                        }
                        if !process::pipe_has_data(pipe_id) {
                            return (-4, 0); // -EINTR (o EOF del escritor)
                        }
                    }
                    let mut kbuf = [0u8; 128];
                    let to_read = count.min(128);
                    let mut read_bytes = 0;
                    while read_bytes < to_read {
                        match process::pipe_read_byte(pipe_id) {
                            Some(b) => {
                                kbuf[read_bytes] = b;
                                read_bytes += 1;
                            }
                            None => break,
                        }
                    }
                    if read_bytes == 0 {
                        (0, 0)
                    } else if paging::copy_to_user(buf, &kbuf[..read_bytes]).is_ok() {
                        (read_bytes as i64, 0)
                    } else {
                        (-14, 0)
                    }
                }
                None => (-9, 0),
            }
        }
        FdType::Inotify(id) => {
            // [CICLO 48] Lectura de eventos reales; bloquea (tope 10 s, EINTR)
            // salvo IN_NONBLOCK/O_NONBLOCK (-EAGAIN).
            let id = *id;
            let nonblock = (entry.flags & 0x800) != 0 || (process::inotify_flags(id) & 0x800) != 0;
            let tope = crate::time::pit::ticks().wrapping_add(TOPE_BLOQUEO_TICKS);
            while !process::inotify_has_events(id) {
                if nonblock || crate::time::pit::ticks() >= tope { return (-11, 0); }
                if crate::process::signals::senal_interrumpe() { return (-4, 0); }
                crate::process::scheduler::wait_hlt_preemptible();
            }
            let mut kbuf = [0u8; 1024];
            let n = count.min(1024);
            let r = process::inotify_read(id, &mut kbuf[..n]);
            if r < 0 { return (r, 0); }
            if paging::copy_to_user(buf, &kbuf[..r as usize]).is_err() { return (-14, 0); }
            (r, 0)
        }
        FdType::PidFd(_) | FdType::IoUring(_) | FdType::Mq(_) | FdType::Fanotify(_) => (-9, 0),
        FdType::ProcFile(info) => {
            let content = crate::drivers::storage::procfs::generate_content(info.file_type);
            if (info.pos as usize) >= content.len() {
                return (0, 0); // EOF
            }
            let remaining = &content[info.pos as usize..];
            let to_copy = remaining.len().min(count);
            if paging::copy_to_user(buf, &remaining[..to_copy]).is_err() {
                return (-14, 0);
            }
            if let Some(proc) = process::current_process() {
                if let Some(Some(ref mut fde)) = process::tabla_fds(proc).get_mut(fd as usize) {
                    if let process::FdType::ProcFile(ref mut pi) = fde.fd_type {
                        pi.pos += to_copy as u32;
                    }
                }
            }
            (to_copy as i64, 0)
        }
    }
}



fn sys_write_ramfs(fd: i32, buf: usize, count: usize, mut info: process::FsFileInfo) -> Result<i64, i32> {
    if fd < 0 || fd as usize >= process::MAX_FDS { return Err(0); }
    if count == 0 { return Ok(0); }
    // [T-002] NUNCA `vec![0; count]` con el tamaño que pida el usuario: un
    // `write(fd, buf, 9 MiB)` (APKINDEX de community) agotaba el heap del
    // núcleo y lo tiraba con "memory allocation of 9095663 bytes failed".
    // Se copia y escribe por trozos acotados; si un trozo falla tras haber
    // escrito algo, se devuelve la escritura corta (POSIX).
    const TROZO: usize = 256 * 1024;
    let path = core::str::from_utf8(&info.path[..info.path_len]).map_err(|_| 0)?;
    // [CICLO 51] escritura por el contrato `SistemaDeFicheros`
    let tam = |p: &str| crate::drivers::storage::vfs::con_fs(p, |fs| fs.metadatos(p).map(|m| m.tam).unwrap_or(0)).unwrap_or(0);
    if (info.flags & 0x0400) != 0 {
        // POSIX O_APPEND: Seek to end of file before writing
        info.pos = tam(path);
    }
    // [2.2.0] Directo desde el búfer del usuario, como en `sys_read_ramfile`:
    // antes cada trozo se copiaba a un búfer del núcleo reservado y puesto a
    // cero. `is_user_range_safe` deja las páginas presentes (materializa las
    // perezosas) y la syscall corre bajo el cerrojo grande, que la escritura
    // no suelta (el IDE va por sondeo): nadie puede desmapearlas entretanto.
    let mut n = 0usize;
    while n < count {
        let k = (count - n).min(TROZO);
        if !paging::is_user_range_safe(buf + n, k) {
            if n > 0 { break; }
            return Err(0);
        }
        // SAFETY: `is_user_range_safe` acaba de dejar `[buf + n, buf + n + k)` presente y de
        // usuario en el CR3 cargado. Nadie la desmapea antes de que acabe `escribir`: se tiene el
        // cerrojo grande (`write` nunca va por los intentos sin él), que la escritura no suelta.
        // El VFS solo lee de `origen`.
        let origen = unsafe { core::slice::from_raw_parts((buf + n) as *const u8, k) };
        let pos = info.pos + n as u64;
        match crate::drivers::storage::vfs::con_fs(path, |fs| fs.escribir(path, pos, origen)) {
            Some(Ok(w)) => { n += w; if w < k { break; } }
            Some(Err(e)) => { if n > 0 { break; } return Err(e); }
            None => { if n > 0 { break; } return Err(0); }
        }
    }

    info.pos += n as u64;
    info.size = tam(path);

    if let Some(proc) = process::current_process() {
        if let Some(fd_entry) = process::fd_get_mut(proc, fd as usize) {
            if let FdType::FsFile(ref mut fi) = fd_entry.fd_type {
                fi.pos = info.pos;
                fi.size = info.size;
                crate::syscall::cerrojos::guardar_posicion(fi.ofd, fi.pos);
            }
        }
    }

    Ok(n as i64)
}

// ── SYS_READ stdin ───────────────────────────────────────────────────────
//
// REGLA CRÍTICA: NUNCA leer del puerto PS/2 (0x60/0x64) directamente aquí.
// IRQ1 es el único propietario de 0x60. Si sys_read_stdin roba bytes del
// hardware compite con irq1_handler, desincroniza el estado del KBD del
// kernel y genera break-codes huérfanos → teclas fantasma → #UD → #DF.
//
// El único canal legítimo es el ring buffer SCANCODE_BUF llenado por IRQ1.
// Para esperar input sin quemar CPU usamos el mecanismo de blocking:
//   1. Marcar el proceso como Blocked (set_stdin_blocked).
//   2. Forzar reschedule vía schedule_tick → el scheduler saltará a otro
//      proceso; IRQ1 llamará wake_stdin_blocked cuando llegue un scancode.
//   3. Cuando este proceso retome, el loop reintenta pop_scancode.
//
// El KBD estático local es necesario porque syscall.rs no tiene acceso al
// KeyboardState del loop principal. SOLO procesa scancodes del ring buffer
// de IRQ1 — nunca del hardware directamente.

// Estado compartido entre read(stdin) y las consultas poll/select: la UART
// suele haber sido drenada ya por la IRQ al anillo TTY, por eso rx_ready() por
// sí solo no describe la disponibilidad real de caracteres.
struct StdinState {
    buf: [u8; 256],
    head: usize,
    tail: usize,
    // [TERM-R3] Disciplina canónica para el teclado PS/2 cuando hay una sesión
    // del terminal del escritorio (ui::terminal_r3): línea en edición y EOF.
    linea: [u8; 256],
    linea_len: usize,
    eof: bool,
    // Eco producido desde la IRQ del temporizador: se pinta en la próxima lectura.
    eco_pend: [u8; 64],
    eco_pend_n: usize,
}
static STDIN: Spinlock<StdinState> = Spinlock::new(StdinState {
    buf: [0; 256], head: 0, tail: 0,
    linea: [0; 256], linea_len: 0, eof: false, eco_pend: [0; 64], eco_pend_n: 0,
});

impl StdinState {
    fn meter(&mut self, b: u8) -> bool {
        let next = (self.head + 1) % self.buf.len();
        if next == self.tail { return false; }
        self.buf[self.head] = b;
        self.head = next;
        true
    }
}

const ECO_MAX: usize = 64;

// [T-247, RFC-0014] Un solo dueño del anillo Ring 3 del teclado y una sola
// traducción de scancodes. Antes lo vaciaban dos lectores, `sys_poll_key`
// (`portix-wm`) y el stdin de la consola, cada uno con su `KeyboardState`:
// cada scancode se lo llevaba el primero que llegara, se perdían letras y una
// pulsación de Mayúsculas cuya suelta recibía el otro se quedaba pegada.

/// Pid del proceso que lee el teclado con `poll_key` (0: nadie). Mientras haya
/// dueño, el stdin de la consola no saca scancodes del anillo.
static KEYBOARD_OWNER: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// La única traducción de scancodes del anillo Ring 3. Se saca y se traduce
/// bajo este cerrojo: dos lectores no pueden partirse un scancode ni leer el
/// mismo dos veces (el anillo es de un solo consumidor).
static RING3_KEYBOARD: Spinlock<KeyboardState> = Spinlock::new(KeyboardState::new());

/// Saca el siguiente scancode del anillo y lo traduce: `None` con el anillo
/// vacío, `Some(None)` si el scancode no completa una tecla (prefijo o suelta).
fn next_ring3_key() -> Option<Option<Key>> {
    let mut keyboard = RING3_KEYBOARD.lock();
    let scancode = pop_ring3_scancode()?;
    Some(keyboard.feed_byte(scancode))
}

/// Descarta lo pendiente en el anillo y olvida modificadores a medias.
fn discard_ring3_keys() {
    let mut keyboard = RING3_KEYBOARD.lock();
    while pop_ring3_scancode().is_some() {}
    *keyboard = KeyboardState::new();
}

/// `sys_poll_key` toma el teclado para `pid`: si no tiene dueño, si ya es suyo
/// o si el dueño anterior ya no existe. Con otro dueño vivo devuelve false.
fn claim_keyboard(pid: u64) -> bool {
    use core::sync::atomic::Ordering;
    let owner = KEYBOARD_OWNER.load(Ordering::Acquire);
    if owner == pid { return true; }
    if owner != 0 && process::with_process(owner, |_| ()).is_some() { return false; }
    if KEYBOARD_OWNER.compare_exchange(owner, pid, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return KEYBOARD_OWNER.load(Ordering::Acquire) == pid;
    }
    // Lo que se tecleó antes no es para el nuevo dueño.
    discard_ring3_keys();
    true
}

/// Lo llama `process_exit`: si `pid` tenía el teclado lo suelta y vacía el
/// anillo, para que nada de lo tecleado en su sesión llegue después a la consola.
pub fn release_keyboard(pid: u64) {
    use core::sync::atomic::Ordering;
    if pid != 0 && KEYBOARD_OWNER.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        discard_ring3_keys();
    }
}

/// Pid del dueño del teclado (0: nadie, la consola puede leerlo).
pub fn keyboard_owner() -> u64 {
    KEYBOARD_OWNER.load(core::sync::atomic::Ordering::Acquire)
}

/// Bombea scancodes del anillo Ring 3 al búfer de stdin. Sin sesión del
/// terminal del escritorio el comportamiento es el histórico (sólo caracteres,
/// Enter, Retroceso y Tab). Con sesión: teclas especiales como secuencias
/// xterm, ^C/^Z/^\ como señales (ISIG) y modo canónico con eco (ICANON/ECHO),
/// según el termios real de la consola. El eco se devuelve al llamante para
/// pintarlo FUERA del cerrojo de STDIN.
fn bombear_teclado(guard: &mut StdinState, eco: &mut [u8; ECO_MAX], neco: &mut usize) {
    let sesion = crate::ui::terminal_r3::activa();
    let (iflag, lflag, cc) = if sesion {
        let t = *TERMIOS_CONSOLA.lock();
        (u32::from_le_bytes([t[0], t[1], t[2], t[3]]),
         u32::from_le_bytes([t[12], t[13], t[14], t[15]]), [t[17], t[18], t[19], t[20], t[21]])
    } else { (0, 0, [0; 5]) };
    let (vintr, vquit, verase, vkill, veof) = (cc[0], cc[1], cc[2], cc[3], cc[4]);
    const ISIG: u32 = 0x1; const ICANON: u32 = 0x2; const ECHO: u32 = 0x8;
    let eco_byte = |b: u8, eco: &mut [u8; ECO_MAX], neco: &mut usize| {
        if *neco < ECO_MAX { eco[*neco] = b; *neco += 1; }
    };
    // [T-247] Con un dueño del teclado (`portix-wm`) la consola no saca nada.
    if keyboard_owner() != 0 { return; }
    loop {
        let next = (guard.head + 1) % guard.buf.len();
        if next == guard.tail { break; }
        let key = match next_ring3_key() { Some(Some(key)) => key, Some(None) => continue, None => break };
        if !sesion {
            let ch = match key {
                Key::Char(c) => c, Key::Enter => b'\n', Key::Backspace => 0x08,
                Key::Tab => b'\t', _ => 0,
            };
            if ch != 0 { guard.buf[guard.head] = ch; guard.head = next; }
            continue;
        }
        let app = crate::ui::terminal_r3::cursor_aplicacion();
        let seq: &[u8] = match key {
            Key::Up => if app { b"\x1bOA" } else { b"\x1b[A" },
            Key::Down => if app { b"\x1bOB" } else { b"\x1b[B" },
            Key::Right => if app { b"\x1bOC" } else { b"\x1b[C" },
            Key::Left => if app { b"\x1bOD" } else { b"\x1b[D" },
            Key::Home => if app { b"\x1bOH" } else { b"\x1b[H" },
            Key::End => if app { b"\x1bOF" } else { b"\x1b[F" },
            Key::Insert => b"\x1b[2~", Key::Delete => b"\x1b[3~",
            Key::PageUp => b"\x1b[5~", Key::PageDown => b"\x1b[6~",
            Key::F1 => b"\x1bOP", Key::F2 => b"\x1bOQ", Key::F3 => b"\x1bOR", Key::F4 => b"\x1bOS",
            Key::Escape => b"\x1b",
            _ => b"",
        };
        if !seq.is_empty() {
            // Las secuencias pasan tal cual (en modo canónico, como en Linux).
            for &b in seq { if !guard.meter(b) { break; } }
            continue;
        }
        let ch = match key {
            Key::Char(c) => c, Key::Enter => b'\r', Key::Backspace => 0x7F, Key::Tab => b'\t',
            _ => continue,
        };
        // ICRNL (activo por defecto en la consola): Enter -> NL. Los programas
        // en modo crudo (nano, ncurses) lo desactivan y reciben CR, como en Linux.
        const ICRNL: u32 = 0x100;
        let ch = if ch == b'\r' && iflag & ICRNL != 0 { b'\n' } else { ch };
        if lflag & ISIG != 0 && ch != 0 && (ch == vintr || ch == vquit || ch == 0x1A) {
            let sig = if ch == vintr { crate::process::signals::SIGINT }
                else if ch == vquit { 3 } else { crate::process::signals::SIGTSTP };
            let pg = crate::process::fg_pgid();
            if pg != 0 { let _ = crate::process::signals::kill_matching(-(pg as i64), sig as i32, pg); }
            if lflag & ECHO != 0 {
                eco_byte(b'^', eco, neco); eco_byte(ch + 0x40, eco, neco); eco_byte(b'\n', eco, neco);
            }
            guard.linea_len = 0;
            continue;
        }
        if lflag & ICANON == 0 {
            if !guard.meter(ch) { break; }
            if lflag & ECHO != 0 { eco_byte(ch, eco, neco); }
            continue;
        }
        // Modo canónico: la línea se entrega entera al pulsar Enter.
        if ch == verase || ch == 0x08 {
            if guard.linea_len > 0 {
                guard.linea_len -= 1;
                if lflag & ECHO != 0 { eco_byte(8, eco, neco); eco_byte(b' ', eco, neco); eco_byte(8, eco, neco); }
            }
        } else if ch == vkill {
            while guard.linea_len > 0 {
                guard.linea_len -= 1;
                if lflag & ECHO != 0 { eco_byte(8, eco, neco); eco_byte(b' ', eco, neco); eco_byte(8, eco, neco); }
            }
        } else if ch == veof && veof != 0 {
            if guard.linea_len == 0 { guard.eof = true; }
            let n = guard.linea_len;
            for i in 0..n { let b = guard.linea[i]; guard.meter(b); }
            guard.linea_len = 0;
        } else if ch == b'\n' {
            let n = guard.linea_len;
            for i in 0..n { let b = guard.linea[i]; guard.meter(b); }
            guard.meter(b'\n');
            guard.linea_len = 0;
            if lflag & ECHO != 0 { eco_byte(b'\n', eco, neco); }
        } else if guard.linea_len < guard.linea.len() - 1 {
            let n = guard.linea_len;
            guard.linea[n] = ch;
            guard.linea_len += 1;
            if lflag & ECHO != 0 {
                if ch < 0x20 && ch != b'\t' { eco_byte(b'^', eco, neco); eco_byte(ch + 0x40, eco, neco); }
                else { eco_byte(ch, eco, neco); }
            }
        }
    }
}

fn stdin_tiene_datos() -> bool {
    let mut eco = [0u8; ECO_MAX];
    let mut neco: usize;
    let hay = {
        let mut guard = STDIN.lock();
        loop {
            let h = guard.head;
            let next = (h + 1) % guard.buf.len();
            if next == guard.tail { break; }
            let b = match crate::process::tty_read_byte() { Some(b) => b, None => break };
            guard.buf[h] = if b == b'\r' { b'\n' } else { b };
            guard.head = next;
        }
        let pend = guard.eco_pend_n;
        eco[..pend].copy_from_slice(&guard.eco_pend[..pend]);
        neco = pend;
        guard.eco_pend_n = 0;
        bombear_teclado(&mut guard, &mut eco, &mut neco);
        guard.head != guard.tail || guard.eof
    };
    if neco > 0 { crate::ui::terminal_r3::escribir(&eco[..neco]); }
    hay
}

/// [TERM-R3] Descarta todo lo pendiente en stdin de consola (anillo Ring 3,
/// búfer y línea canónica). Lo usa el terminal del escritorio al abrir y
/// cerrar una sesión para que no se cuelen teclas pulsadas en el escritorio.
pub fn vaciar_stdin() {
    let mut g = STDIN.lock();
    if keyboard_owner() == 0 { discard_ring3_keys(); }
    g.tail = g.head;
    g.linea_len = 0;
    g.eof = false;
    g.eco_pend_n = 0;
}

/// [TERM-R3] Respuestas del terminal (p. ej. DSR «ESC[6n» -> posición del
/// cursor) como si se hubieran tecleado.
pub fn inyectar_stdin(bytes: &[u8]) {
    {
        let mut g = STDIN.lock();
        for &b in bytes { if !g.meter(b) { break; } }
    }
    crate::arch::isr_handlers::wake_stdin_blocked();
}

/// [TERM-R3] Lo consulta el terminal del escritorio: con OPOST|ONLCR (estado por
/// defecto) un LF de la salida también vuelve al margen izquierdo.
pub fn consola_onlcr() -> bool {
    let t = TERMIOS_CONSOLA.lock();
    let oflag = u32::from_le_bytes([t[4], t[5], t[6], t[7]]);
    oflag & 0x1 != 0 && oflag & 0x4 != 0
}

/// [TERM-R3] Llamada desde el temporizador: con una sesión del terminal del
/// escritorio, ^C/^Z deben llegar aunque ningún proceso esté leyendo stdin
/// (p. ej. `sleep 100` lanzado desde bash). Nunca bloquea.
pub fn bombear_teclado_desde_irq() {
    if !crate::ui::terminal_r3::activa() { return; }
    let mut eco = [0u8; ECO_MAX];
    let mut neco = 0usize;
    let hay = match STDIN.try_lock() {
        Some(mut g) => {
            bombear_teclado(&mut g, &mut eco, &mut neco);
            // Eco inmediato si el terminal está libre (como el «^C» de Linux
            // con `sleep` en primer plano); si no, se pinta en la próxima lectura.
            if neco > 0 && g.eco_pend_n == 0 && crate::ui::terminal_r3::escribir_si_libre(&eco[..neco]) {
                neco = 0;
            }
            let ini = g.eco_pend_n;
            let n = neco.min(g.eco_pend.len() - ini);
            g.eco_pend[ini..ini + n].copy_from_slice(&eco[..n]);
            g.eco_pend_n += n;
            g.head != g.tail || g.eof
        }
        None => return,
    };
    // [T-191] Desde el tick: sin tomas con espera (las contaría el contador
    // `cerrojos_con_espera_en_aviso_irq` de /proc/ipc).
    if hay {
        let _marca = crate::arch::spinlock::entrar_aviso_irq();
        crate::arch::isr_handlers::wake_stdin_blocked();
    }
}

/// `reiniciable`: llamada directa del proceso (`read`), que puede rebobinarse
/// (`SYSCALL_RESTART`); `readv` y la lectura de dispositivo no.
fn sys_read_stdin(buf: usize, count: usize, current_rsp: u64, reiniciable: bool) -> (i64, u64) {
    if count == 0 { return (0, 0); }
    // [CONTROL DE TRABAJOS] Un trabajo en segundo plano que lee la terminal
    // recibe SIGTTIN (y se detiene) en vez de robar las teclas del primer plano.
    if let Some(err) = crate::process::signals::tty_access_check(crate::process::signals::SIGTTIN) {
        return (err, 0);
    }

    // ── Fase 1: bombear scancodes → chars hasta tener al menos uno ──
    loop {
        if stdin_tiene_datos() { break; }
        // [T-190, RFC-0025] Sin datos y con una señal entregable pendiente,
        // EINTR: la señal se entrega al salir (SIGKILL lo termina). Llega aquí
        // el lector al que una señal despertó (la llamada se repite) y el que
        // espera en `hlt` (cada vuelta del bucle); antes sólo una tecla lo
        // sacaba de la espera.
        if crate::process::signals::senal_interrumpe() {
            if let Some(cur) = process::current_process() {
                crate::arch::isr_handlers::clear_stdin_blocked_si(cur.pid);
            }
            return (-4, 0);
        }

        // Sin caracteres: bloquear el proceso y forzar reschedule.
        // IRQ1 → irq1_handler_rust → wake_stdin_blocked nos despertará
        // cuando llegue el próximo scancode.
        if let Some(cur) = process::current_process() {
            set_stdin_blocked(cur.pid);
            cur.state = process::ProcessState::Blocked;
            cur.espera_interrumpible = crate::process::ESPERA_SENAL; // [T-190] una señal lo despierta
        }
        // [T-191] Un carácter llegado entre la comprobación de arriba y el
        // registro (la IRQ vio el pid a 0 y no despertó a nadie) dejaría al
        // lector dormido hasta la tecla siguiente: se mira otra vez ya
        // registrado y Blocked.
        if stdin_tiene_datos() {
            clear_stdin_blocked();
            resume_current_running();
            break;
        }

        // [T-191, RFC-0025] Con otro proceso listo se cede la CPU y la
        // llamada se REPITE entera al despertar (`SYSCALL_RESTART`, como la
        // lectura de una tubería). Antes devolvía (0, new_rsp): el lector
        // recibía 0 —un EOF falso— al despertar, en vez de su línea. Si la
        // llamada no puede rebobinarse (`readv`, dispositivo), se espera
        // en `hlt` sin ceder la CPU (un 0 después sería el mismo EOF falso).
        if reiniciable && syscall_rebobinable(current_rsp) {
            let cs = saved_cs_from_rsp(current_rsp);
            let owner_cr3 = paging::read_cr3();
            let new_rsp = process::schedule_desde_syscall(current_rsp, cs);
            if new_rsp != 0 {
                // El registro "bloqueado en stdin" se CONSERVA: es lo que
                // permite que IRQ1 o el bombeo serie del temporizador nos
                // despierten.
                let _ = rewind_syscall_entry(current_rsp, owner_cr3);
                return (SYSCALL_RESTART, new_rsp);
            }
        }

        // No hay otros procesos: esperar con HLT (bajo consumo).
        // STI primero para que IRQ1 pueda despertar al proceso.
        // CLI inmediatamente después del HLT para volver a deshabilitar.
        process::wait_hlt_preemptible(); // [E3d] suelta el CGN mientras espera teclado
        clear_stdin_blocked();
        // El despertar (IRQ1 o bombeo serie) pudo dejarnos en `Ready`
        // mientras seguimos en la CPU: restaurar `Running` sobre el
        // proceso ACTUAL (por PID), no sobre "el que esté Running" —
        // antes quedaba en `Ready` y todo syscall posterior fallaba con
        // "sin proceso actual".
        resume_current_running();
    }

    // ── Fase 2: copiar caracteres al buffer de usuario ───────────────
    let mut guard = STDIN.lock();
    if guard.tail == guard.head && guard.eof {
        guard.eof = false; // VEOF (^D) en línea vacía: read() devuelve 0
        return (0, 0);
    }
    let mut copied = 0usize;
    while guard.tail != guard.head && copied < count {
        let ch = guard.buf[guard.tail];
        guard.tail = (guard.tail + 1) % guard.buf.len();
        if paging::copy_to_user(buf + copied, &[ch]).is_err() { break; }
        copied += 1;
    }
    drop(guard);

    if serial::trace_enabled() {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] READ stdin chars=");
            serial::write_usize(copied);
            serial::write_str("\n");
        }
    }

    (copied as i64, 0)

}

// ── SYS_OPEN ─────────────────────────────────────────────────────────────


/// [T-001] Registro único por arranque de que una ruta llegó a una syscall de
/// ficheros sin ningún sistema montado que la sirva (raíz ext2 ausente). La
/// FAT de arranque ya no actúa de rescate: el fallo es explícito (ENODEV).
static SIN_RAIZ_AVISADO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub(crate) fn sin_raiz(path: &str) {
    if !SIN_RAIZ_AVISADO.swap(true, core::sync::atomic::Ordering::Relaxed) {
        serial::write_str("[VFS] MODO DEGRADADO: ninguna raiz montada sirve '");
        serial::write_str(path);
        serial::write_str("' -> ENODEV (sin rescate FAT)\n");
    }
}

pub(crate) fn do_open_path(path: &str, flags: u32, modo: u32) -> i64 {
    // [2.2.0] Sin copia si ya viene normalizada (lo normal desde sys_open).
    let norm_path_str;
    let path = if crate::drivers::storage::vfs::is_normalized(path) { path } else {
        norm_path_str = crate::drivers::storage::vfs::normalize_path(path);
        norm_path_str.as_str()
    };
    let mut path_buf = [0u8; 256];
    let actual_len = path.len().min(255);
    path_buf[..actual_len].copy_from_slice(&path.as_bytes()[..actual_len]);

    // [T-189] Permisos del inodo (y del padre si se crea), salvo en /proc.
    if !crate::drivers::storage::procfs::is_procfs_path(path) {
        let r = permiso_abrir(path, flags);
        if r != 0 { return r as i64; }
    }

    // [2.2.0] devfs y procfs, con el cerrojo grande.
    if crate::arch::bkl::intento_activo()
        && (crate::drivers::storage::vfs::is_devfs_path(path) || crate::drivers::storage::procfs::is_procfs_path(path))
    {
        crate::arch::bkl::abortar_intento();
        return -11;
    }
    // VFS routing: check if path belongs to devfs (/dev)
    if crate::drivers::storage::vfs::is_devfs_path(path) {
        return sys_open_devfs(path, &path_buf, actual_len, flags);
    }

    // VFS routing: check if path belongs to procfs (/proc)
    if crate::drivers::storage::procfs::is_procfs_path(path) {
        return sys_open_procfs(path, flags);
    }

    // [CICLO 51] VFS: toda ruta servida por un sistema bajo el contrato
    // `SistemaDeFicheros` (ramfs, ext2...) pasa por la apertura genérica.
    if crate::drivers::storage::vfs::es_ruta_fs(path) {
        return sys_open_ramfs(path, &path_buf, actual_len, flags, modo);
    }
    if crate::arch::bkl::intento_activo() { crate::arch::bkl::abortar_intento(); return -11; }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    sin_raiz(path);
    return -19;
}

/// [T-189] `modo`: el tercer argumento de open (y el segundo de creat).
fn sys_open(path_ptr: usize, flags: u32, modo: u32) -> i64 {
    if !verify_user_string(path_ptr, 256) {
        serial::write_str("[SYSCALL] sys_open: invalid user string\n");
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n)   => n,
        Err(()) => return -14,
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    // [2.2.0] Ruta ya resuelta: sin las reservas de componerla con el cwd.
    if path_is_final(&path_buf, actual_len) {
        let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");
        return do_open_path(path, flags, modo);
    }
    let raw = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    if raw.is_empty() { return -2; }
    let n = resolver_con_cwd(&raw, &mut path_buf);
    let path = core::str::from_utf8(&path_buf[..n]).unwrap_or("");
    do_open_path(path, flags, modo)
}

// ── RamFS helpers (Phase 10) ──────────────────────────────────────────

/// [CICLO 51] Apertura sobre cualquier `SistemaDeFicheros` (nombre histórico).
fn sys_open_ramfs(path: &str, path_buf: &[u8; 256], actual_len: usize, flags: u32, modo: u32) -> i64 {
    use crate::drivers::storage::vfs;
    // [2.2.0] Con el VFS compartido si el sistema lo admite.
    let meta = vfs::metadatos_de(path, true).flatten().unwrap_or(Err(crate::fs::errno::ENOENT));
    if crate::arch::bkl::intento_activo() {
        // Un intento (sólo lectura, ver `es_intento`) no crea, no trunca y no
        // abre FIFOs; abortado, no reserva el fd.
        let es_fifo = matches!(meta, Ok(m) if m.modo & 0o170000 == 0o010000);
        if crate::arch::bkl::intento_abortado() || es_fifo || meta.is_err() && (flags & 0x0040) != 0 {
            crate::arch::bkl::abortar_intento();
            return -11;
        }
    }
    let is_dir = matches!(meta, Ok(m) if m.es_dir());
    if is_dir {
        if (flags & (0x0001 | 0x0002 | 0x0040 | 0x0200)) != 0 {
            if serial::trace_enabled() {
                serial::write_str("[RAMFS] OPEN: path is a directory (EISDIR)\n");
            }
            return -21i64;
        }
        let proc = match process::current_process() {
            Some(p) => p,
            None => return -3i64,
        };
        let mut rpath = [0u8; 256];
        rpath[..actual_len].copy_from_slice(&path_buf[..actual_len]);
        let ofd = cerrojos::nueva_ofd();
        let info = process::FsFileInfo {
            ofd,
            path: rpath,
            path_len: actual_len,
            size: 0,
            pos: 0,
            flags: 0,
        };
        let fd_entry = process::FdEntry::new(process::FdType::FsFile(info));
        return match process::fd_alloc(proc, fd_entry) {
            Some(fd) => fd as i64,
            // [2.2.0] Sin fd (o intento abortado, que se repetirá entero): la
            // descripción nueva no la usa nadie.
            None => { cerrojos::soltar_ofd(ofd); -24i64 }
        };
    }
    // [CICLO 48] FIFO con nombre: se abre como tuberia compartida, no como fichero.
    let es_fifo = matches!(meta, Ok(m) if m.modo & 0o170000 == 0o010000);
    if es_fifo {
        if (flags & 0x0040) != 0 && (flags & 0x0080) != 0 { return -17; } // O_CREAT|O_EXCL sobre FIFO existente
        let proc = match process::current_process() { Some(p) => p, None => return -9 };
        let tipo = match process::fifo_open(path, flags & 3, (flags & 0x800) != 0) { Ok(t) => t, Err(e) => return e as i64 };
        let mut entry = process::FdEntry::new(tipo);
        if (flags & 0x800) != 0 { entry.flags |= 0x800; }
        if (flags & 0x80000) != 0 { entry.flags |= 1; }
        return match process::fd_alloc(proc, entry) { Some(fd) => fd as i64, None => -24 };
    }
    let exists = meta.is_ok();
    if exists && (flags & 0x0040) != 0 && (flags & 0x0080) != 0 {
        // O_CREAT | O_EXCL specified on existing file returns -EEXIST
        if serial::trace_enabled() {
            serial::write_str("[RAMFS] OPEN: file exists with O_CREAT | O_EXCL (EEXIST)\n");
        }
        return -17i64;
    }
    if !exists {
        if (flags & 0x0040) != 0 {
            // errno exacto del sistema de ficheros (ENOENT padre, ENOTDIR, ENOSPC)
            // [T-189] El modo pedido menos la umask, como Linux. Antes se
            // ignoraba y todo fichero nuevo salía 0666 & !umask: creat(f, 0600)
            // lo dejaba legible por todos y un binario recién escrito no tenía x.
            // Los sistemas toman 0 por «el de siempre»: un 0 pedido se fija aparte.
            let m = modo & 0o7777 & !process::current_umask();
            match vfs::con_fs(path, |fs| fs.crear(path, m).and_then(|()| if m == 0 { fs.cambiar_modo(path, 0) } else { Ok(()) })) {
                Some(Ok(())) => {}
                Some(Err(e)) => return -(e as i64),
                None => return -2i64,
            }
        } else {
            // ENOENT es un resultado normal de open(2) (busquedas por PATH,
            // sondas de ficheros de configuracion, fuzzing): no se registra en
            // el puerto serie; el proceso ya recibe el errno exacto.
            return -2i64;
        }
    } else if (flags & 0x0200) != 0 && (flags & 0x0003) != 0 {
        if let Some(Err(e)) = vfs::con_fs(path, |fs| fs.truncar(path, 0)) { return -(e as i64); }
    }
    // [2.2.0] El tamaño de los metadatos de arriba si nada lo cambió (antes,
    // otra resolución de la ruta en cada `open`). Creado: 0; truncado: 0.
    let size = match &meta {
        Ok(m) if (flags & 0x0200) == 0 || (flags & 0x0003) == 0 => m.tam,
        Ok(_) => 0,
        Err(_) => vfs::con_fs(path, |fs| fs.metadatos(path).map(|m| m.tam).unwrap_or(0)).unwrap_or(0),
    };
    let pos = if (flags & 0x0400) != 0 { size } else { 0 };
    let mut rpath = [0u8; 256];
    rpath[..actual_len].copy_from_slice(&path_buf[..actual_len]);
    let ofd = cerrojos::nueva_ofd();
    let info = process::FsFileInfo {
        ofd,
        path: rpath,
        path_len: actual_len,
        size,
        pos,
        flags,
    };
    let fd_entry = process::FdEntry::new(process::FdType::FsFile(info));
    if let Some(proc) = process::current_process() {
        match process::fd_alloc(proc, fd_entry) {
            Some(fd) => {
                if serial::trace_enabled() {
                    { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                        serial::write_str("[RAMFS] OPEN -> fd=");
                        serial::write_usize(fd);
                        serial::write_str(" path='");
                        serial::write_str(path);
                        serial::write_str("'\n");
                    }
                }
                return fd as i64;
            }
            None => {
                if serial::trace_enabled() {
                    serial::write_str("[RAMFS] OPEN: no free fd\n");
                }
                cerrojos::soltar_ofd(ofd); // [2.2.0] (o intento abortado)
                return -24;
            }
        }
    }
    -1
}

fn sys_read_ramfile(fd: i32, buf: usize, count: usize, info: &process::FsFileInfo) -> (i64, u64) {
    if fd < 0 || fd as usize >= process::MAX_FDS { return (-9, 0); }
    let t0 = crate::drivers::storage::ata::perfil::tsc();
    let r = sys_read_ramfile_medido(fd, buf, count, info, t0);
    use crate::fs::ext2::perfil as pf;
    crate::drivers::storage::ata::perfil::sumar(&pf::LECT_LLAMADAS, 1);
    crate::drivers::storage::ata::perfil::sumar(&pf::LECT_CICLOS, crate::drivers::storage::ata::perfil::tsc().wrapping_sub(t0));
    r
}

/// [2.2.0] Cuerpo de `sys_read_ramfile`, con el reparto de /proc/perfil_disco.
fn sys_read_ramfile_medido(fd: i32, buf: usize, count: usize, info: &process::FsFileInfo, t0: u64) -> (i64, u64) {
    use crate::drivers::storage::ata::perfil::{tsc, sumar};
    use crate::fs::ext2::perfil as pf;
    let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("/tmp/f");
    // [CICLO 51] lectura por el contrato `SistemaDeFicheros`
    let intento = crate::arch::bkl::intento_activo();
    let actual_size = match crate::drivers::storage::vfs::metadatos_de(path_str, true) {
        Some(Some(Ok(m))) => m.tam,
        _ => info.size,
    };
    // [2.2.0] Un intento abortado no sigue: la posición no debe avanzar dos veces.
    if intento && crate::arch::bkl::intento_abortado() { return (-11, 0); }
    let t1 = tsc();
    sumar(&pf::LECT_CICLOS_METADATOS, t1.wrapping_sub(t0));
    if info.pos >= actual_size { return (0, 0); }
    // [T-002] lectura acotada a 1 MiB por llamada: el usuario reintenta
    // (lectura corta POSIX) y el heap del núcleo no se agota con `read(9 MiB)`.
    let to_read = (count as u64).min(actual_size - info.pos).min(1 << 20) as usize;
    if to_read == 0 { return (0, 0); }

    // [2.2.0] Directo al búfer del usuario, como Linux: antes se reservaba y
    // ponía a cero un búfer del núcleo de `to_read` bytes, el sistema de
    // ficheros lo llenaba y `copy_to_user` lo copiaba (dos pasadas de más por
    // la memoria: 10 de los 32 ms de releer 16 MiB con TCG). Es seguro igual
    // que `copy_to_user`: `is_user_range_writable` deja todas las páginas
    // presentes y escribibles (materializa las perezosas, rompe las COW), y
    // la syscall corre bajo el cerrojo grande, que la lectura no suelta (el
    // IDE va por sondeo), así que ningún otro hilo puede desmapearlas o
    // protegerlas antes de que termine. Así tampoco hay fallos de página con
    // el cerrojo del VFS tomado.
    // [2.2.0] Sin el cerrojo grande no se materializa nada: si falta alguna
    // página, el intento se repite con él.
    if intento {
        if !paging::rango_usuario_escribible_ya(buf, to_read) { crate::arch::bkl::abortar_intento(); return (-11, 0); }
    } else if !paging::is_user_range_writable(buf, to_read) { return (-14, 0); }
    // SAFETY: `[buf, buf + to_read)` está presente, es de usuario y escribible en el CR3
    // cargado (`is_user_range_writable`, o `rango_usuario_escribible_ya` en un intento), y
    // sigue así hasta el final por lo que explica el comentario de arriba (cerrojo grande o
    // proceso sin hilos con IF=0). Nadie más tiene una referencia de Rust a esa memoria.
    let destino = unsafe { core::slice::from_raw_parts_mut(buf as *mut u8, to_read) };
    sumar(&pf::LECT_CICLOS_VALIDAR, tsc().wrapping_sub(t1));

    let leido = crate::drivers::storage::vfs::leer_de(path_str, info.pos as u64, destino);
    if intento && crate::arch::bkl::intento_abortado() { return (-11, 0); }
    let n = match leido {
        Some(Ok(n)) => n.min(to_read),
        Some(Err(e)) => return (-(e as i64), 0),
        None => return (-9, 0),
    };

    if n == 0 { return (0, 0); }

    if let Some(proc) = process::current_process() {
        if let Some(fd_entry) = process::fd_get_mut(proc, fd as usize) {
            if let process::FdType::FsFile(ref mut fi) = fd_entry.fd_type {
                fi.pos += n as u64;
                fi.size = actual_size;
                crate::syscall::cerrojos::guardar_posicion(fi.ofd, fi.pos);
            }
        }
    }

    if serial::trace_enabled() {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[RAMFS] READ fd=");
            serial::write_usize(fd as usize);
            serial::write_str(" bytes=");
            serial::write_usize(n);
            serial::write_str("\n");
        }
    }

    (n as i64, 0)
}

fn sys_getdents_ramfs(path: &str, buf: usize, count: usize) -> i64 {
    let mut entries: alloc::vec::Vec<([u8; 64], usize, bool)> = alloc::vec::Vec::new();
    // [CICLO 51] listado por el contrato `SistemaDeFicheros`
    match crate::drivers::storage::vfs::con_fs(path, |fs| fs.listar(path)) {
        Some(Ok(lista)) => for e in lista {
            let mut nb = [0u8; 64];
            let nl = e.nombre.len().min(63);
            nb[..nl].copy_from_slice(&e.nombre.as_bytes()[..nl]);
            entries.push((nb, nl, e.es_dir()));
        },
        Some(Err(e)) => return -(e as i64),
        None => return -2,
    }

    let mut total = 0usize;
    for (name_bytes, name_len, is_dir) in &entries {
        let d_reclen = 19 + name_len + 1;
        if total + d_reclen > count { break; }
        let mut hdr = [0u8; 512];
        let d_type: u8 = if *is_dir { 2u8 } else { 1u8 };
        hdr[0..8].copy_from_slice(&0u64.to_le_bytes());
        hdr[8..16].copy_from_slice(&(total as u64).to_le_bytes());
        hdr[16..18].copy_from_slice(&(d_reclen as u16).to_le_bytes());
        hdr[18] = d_type;
        hdr[19..19 + name_len].copy_from_slice(&name_bytes[..*name_len]);
        if paging::copy_to_user(buf + total, &hdr[..d_reclen.min(512)]).is_err() { break; }
        total += d_reclen;
    }

    if serial::trace_enabled() {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[RAMFS] GETDIRENTS path='");
            serial::write_str(path);
            serial::write_str("' entries=");
            serial::write_usize(entries.len());
            serial::write_str(" bytes=");
            serial::write_usize(total);
            serial::write_str("\n");
        }
    }

    total as i64
}

fn sys_getdents_devfs(path: &str, buf: usize, count: usize) -> i64 {
    let es_raiz = path == "/dev" || path == "/dev/";
    let es_dri = path == "/dev/dri" || path == "/dev/dri/";
    if !es_raiz && !es_dri { return -2; }
    let mut nodos_bloque: alloc::vec::Vec<crate::drivers::storage::bloques::Nodo> = alloc::vec::Vec::new();
    let mut entries: alloc::vec::Vec<(&str, u8)> = alloc::vec::Vec::new();
    if es_dri {
        entries.push(("card0", 1));
    } else {
        for &name in crate::drivers::storage::vfs::DEVFS_ENTRIES { entries.push((name, 1)); }
        entries.push(("dri", 2));
        // [T-090] Nodos de bloque del registro de discos (d_type DT_BLK).
        nodos_bloque = crate::drivers::storage::bloques::nodos();
    }
    for n in &nodos_bloque { entries.push((n.nombre.as_str(), 6)); }
    let mut total = 0usize;
    for &(name, d_type) in &entries {
        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len();
        let d_reclen = 19 + name_len + 1;
        if total + d_reclen > count { break; }
        let mut hdr = [0u8; 512];
        hdr[0..8].copy_from_slice(&0u64.to_le_bytes());
        hdr[8..16].copy_from_slice(&(total as u64).to_le_bytes());
        hdr[16..18].copy_from_slice(&(d_reclen as u16).to_le_bytes());
        hdr[18] = d_type;
        hdr[19..19 + name_len].copy_from_slice(name_bytes);
        if paging::copy_to_user(buf + total, &hdr[..d_reclen.min(512)]).is_err() { break; }
        total += d_reclen;
    }

    if serial::trace_enabled() {
        serial::write_str("[DEVFS] GETDIRENTS entries=");
        serial::write_usize(entries.len());
        serial::write_str(" bytes=");
        serial::write_usize(total);
        serial::write_str("\n");
    }

    total as i64
}

fn sys_getdents_procfs(path: &str, buf: usize, count: usize) -> i64 {
    let entries = crate::drivers::storage::procfs::list_proc_dir(path);
    if entries.is_empty() {
        return -2; // -ENOENT
    }
    let mut total = 0usize;
    for (name, is_dir) in &entries {
        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len();
        let d_reclen = 19 + name_len + 1;
        if total + d_reclen > count { break; }
        let mut hdr = [0u8; 512];
        let d_type: u8 = if *is_dir { 2u8 } else { 1u8 };
        hdr[0..8].copy_from_slice(&0u64.to_le_bytes());
        hdr[8..16].copy_from_slice(&(total as u64).to_le_bytes());
        hdr[16..18].copy_from_slice(&(d_reclen as u16).to_le_bytes());
        hdr[18] = d_type;
        hdr[19..19 + name_len].copy_from_slice(name_bytes);
        if paging::copy_to_user(buf + total, &hdr[..d_reclen.min(512)]).is_err() { break; }
        total += d_reclen;
    }

    serial::write_str("[PROCFS] GETDIRENTS path='");
    serial::write_str(path);
    serial::write_str("' entries=");
    serial::write_usize(entries.len());
    serial::write_str(" bytes=");
    serial::write_usize(total);
    serial::write_str("\n");

    total as i64
}

fn sys_open_procfs(path: &str, flags: u32) -> i64 {
    use crate::drivers::storage::procfs;
    // O_WRONLY = 0x0001, O_RDWR = 0x0002, O_CREAT = 0x0040, O_TRUNC = 0x0200
    let (ft, _is_dir) = match procfs::resolve_proc_path(path) {
        Some(x) => x,
        None => return -2, // -ENOENT
    };
    // [Trazador] Los nodos de control de la suite de desarrollo admiten
    // escritura (trazador y profiler); el resto de /proc es de solo lectura.
    let writable_node = matches!(
        ft,
        process::ProcFileType::SyscallTrace
            | process::ProcFileType::SerialTrace
            | process::ProcFileType::ProcessTraces
            | process::ProcFileType::DirtyExpire
            | process::ProcFileType::DropCaches
            | process::ProcFileType::PipePollUs
            | process::ProcFileType::BklFree
            | process::ProcFileType::ConsoleBatchUs
            | process::ProcFileType::PerfilVida
            | process::ProcFileType::CpuProfiler
            | process::ProcFileType::DebugChannel
            | process::ProcFileType::IpcStatus
    );
    if !writable_node && (flags & (0x0001 | 0x0002 | 0x0040 | 0x0200)) != 0 {
        return -30; // -EROFS
    }
    // [2.2.0] process_traces es 0644 como un sysctl de Linux: sólo root lo escribe.
    // [T-163, RFC-0025] Igual el resto de nodos de control (trazador, traza de la
    // serie, profiler y dbg), como tracefs en Linux: antes cualquiera los encendía.
    let escritura = writable_node && (flags & (0x0001 | 0x0002)) != 0;
    if escritura && process::current_euid() != 0 {
        return -13; // -EACCES
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let info = process::ProcFileInfo {
        file_type: ft,
        pos: 0,
        escritura,
    };
    let fd_entry = process::FdEntry::new(process::FdType::ProcFile(info));
    match process::fd_alloc(proc, fd_entry) {
        Some(fd) => {
            serial::write_str("[PROCFS] OPEN '");
            serial::write_str(path);
            serial::write_str("' -> fd=");
            serial::write_usize(fd);
            serial::write_str("\n");
            fd as i64
        }
        None => -24, // -EMFILE
    }
}

// ── DevFS helpers (Phase 12) ──────────────────────────────────────────

fn sys_open_devfs(path: &str, _path_buf: &[u8; 256], _actual_len: usize, flags: u32) -> i64 {
    // [T-090] Nodos de bloque (`sdX`, `sdXN`, `srN`, `ramN`): root:disk 0660.
    if let Some(n) = path.strip_prefix("/dev/").and_then(crate::drivers::storage::bloques::buscar) {
        let (euid, egid) = process::current_process().map(|p| (p.euid, p.egid)).unwrap_or((u32::MAX, u32::MAX));
        if euid != 0 && egid != 6 { return -13; } // -EACCES
        let info = process::DeviceInfo { dev_type: process::DeviceType::Bloque(n.codigo()), pos: 0 };
        let fd_entry = process::FdEntry::new(process::FdType::Device(info));
        return match process::current_process().and_then(|p| process::fd_alloc(p, fd_entry)) {
            Some(fd) => fd as i64,
            None => -24,
        };
    }
    let name = match crate::drivers::storage::vfs::resolve_devfs(path) {
        Some(n) => n,
        None => {
            serial::write_str("[DEVFS] no such device: '");
            serial::write_str(path);
            serial::write_str("'\n");
            return -2;
        }
    };

    if name == "ptmx" {
        return sys_posix_openpt(0x0002); // O_RDWR
    }
    if name == "pts" {
        let num_str = if path.starts_with("/dev/pts/") {
            &path[9..]
        } else {
            ""
        };
        let pty_id = match num_str.parse::<u32>() {
            Ok(id) if (id as usize) < process::MAX_PTYS => id,
            _ => return -2,
        };
        let ptable = process::PTY_TABLE.lock();
        if !ptable.ptys[pty_id as usize].in_use {
            return -2;
        }
        drop(ptable);
        let proc = match process::current_process() {
            Some(p) => p,
            None => return -3,
        };
        process::pty_retain(pty_id);
        let fd_entry = process::FdEntry::new(process::FdType::PtySlave(pty_id));
        return match process::fd_alloc(proc, fd_entry) {
            Some(fd) => fd as i64,
            None => {
                process::pty_close(pty_id);
                -1
            }
        };
    }

    let dev_type = match name {
        "kbd" => process::DeviceType::Kbd,
        "null" => process::DeviceType::Null,
        "udmabuf" => process::DeviceType::Null, // stub: open OK, ioctl ENOTTY
        "zero" => process::DeviceType::Zero,
        "urandom" => process::DeviceType::Urandom,
        "tty" => process::DeviceType::Tty,
        "dsp" | "audio" => process::DeviceType::Dsp,
        "dri/card0" => {
            if !crate::drivers::gpu::drm_device::disponible() {
                let mode = *crate::graphics::driver::framebuffer::FB_MODE.lock();
                let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                serial::write_str("[DRM] card0 sin LFB24/32: phys=");
                serial::write_hex(mode.phys as usize);
                serial::write_str(" mode=");
                serial::write_usize(mode.width);
                serial::write_byte(b'x');
                serial::write_usize(mode.height);
                serial::write_str(" bpp=");
                serial::write_usize(mode.bpp as usize);
                serial::write_byte(b'\n');
                return -19;
            }
            process::DeviceType::Drm
        }
        _ => {
            serial::write_str("[DEVFS] unknown device: ");
            serial::write_str(name);
            serial::write_str("\n");
            return -2;
        }
    };

    // En DRM, pos identifica la apertura y su cola de eventos; dup/fork la
    // comparten y close libera su referencia. Los demás dispositivos conservan
    // su interpretación previa de pos.
    let pos = if dev_type == process::DeviceType::Drm {
        match crate::drivers::gpu::drm_device::abrir_archivo(flags) {
            Ok(id) => id,
            Err(e) => return e,
        }
    } else { 0 };
    let info = process::DeviceInfo { dev_type, pos };
    let mut fd_entry = process::FdEntry::new(process::FdType::Device(info));
    if dev_type == process::DeviceType::Drm && flags & 0x80000 != 0 { fd_entry.flags |= 1; }
    if let Some(proc) = process::current_process() {
        match process::fd_alloc(proc, fd_entry) {
            Some(fd) => {
                if serial::trace_enabled() {
                    serial::write_str("[DEVFS] OPEN '");
                    serial::write_str(path);
                    serial::write_str("' -> fd=");
                    serial::write_usize(fd);
                    serial::write_str("\n");
                }
                return fd as i64;
            }
            None => {
                if dev_type == process::DeviceType::Drm { crate::drivers::gpu::drm_device::cerrar_archivo(pos); }
                serial::write_str("[DEVFS] OPEN: no free fd\n");
                return -24;
            }
        }
    }
    if dev_type == process::DeviceType::Drm { crate::drivers::gpu::drm_device::cerrar_archivo(pos); }
    -1
}

// ── SYS_CLOSE ────────────────────────────────────────────────────────────

fn sys_close(fd: i32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    if let Some(mut proc) = process::current_process() {
        // [2.2.0] Sin el cerrojo grande sólo un fichero del VFS sin cerrojos
        // POSIX/flock vivos (soltarlos puede despertar a otros procesos).
        if crate::arch::bkl::intento_activo() {
            let fichero = matches!(process::tabla_fds(proc)[fd as usize], Some(process::FdEntry { fd_type: process::FdType::FsFile(_), .. }));
            if !fichero || cerrojos::hay_cerrojos() { crate::arch::bkl::abortar_intento(); return -11; }
        }
        if process::tabla_fds(proc)[fd as usize].is_none() {
            if serial::trace_enabled() {
                serial::write_str("[SYS] CLOSE: fd not open (EBADF)\n");
            }
            return -9;
        }
        process::fd_close(&mut proc, fd as usize);
        if serial::trace_enabled() {
            { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                serial::write_str("[SYS] CLOSE fd=");
                serial::write_usize(fd as usize);
                serial::write_str("\n");
            }
        }
        0
    } else {
        -1
    }
}

// ── SYS_DUP2 ─────────────────────────────────────────────────────────────

fn sys_dup2(oldfd: i32, newfd: i32) -> i64 {
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    if oldfd < 0 || oldfd as usize >= process::MAX_FDS { return -9; }
    if newfd < 0 || newfd as usize >= process::MAX_FDS { return -9; }

    // dup2(fd, fd) valida el fd pero no duplica la descripción ni sus
    // referencias; antes de clonar evita fugas en pipes, DRM y otros objetos.
    if oldfd == newfd {
        return if process::fd_get(proc, oldfd as usize).is_some() { newfd as i64 } else { -9 };
    }
    let mut src = match process::fd_get(proc, oldfd as usize) {
        Some(e) => process::fd_clone_entry(e),
        None => return -9, // oldfd is not an open file descriptor
    };
    src.flags &= !1; // [defecto 33] POSIX: dup2 no hereda FD_CLOEXEC

    // Close newfd cleanly first if already open to prevent resource/pipe leaks
    process::fd_close(proc, newfd as usize);

    let _ = process::fd_alloc_at(proc, newfd as usize, src);

    if serial::trace_enabled() {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] DUP2 oldfd=");
            serial::write_usize(oldfd as usize);
            serial::write_str(" newfd=");
            serial::write_usize(newfd as usize);
            serial::write_str("\n");
        }
    }

    newfd as i64
}

fn sys_dup(oldfd: i32) -> i64 {
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    if oldfd < 0 || oldfd as usize >= process::MAX_FDS { return -9; }

    let mut src = match process::fd_get(proc, oldfd as usize) {
        Some(e) => process::fd_clone_entry(e),
        None => return -9,
    };
    src.flags &= !1; // [defecto 33] POSIX: dup no hereda FD_CLOEXEC

    match process::fd_alloc(proc, src) {
        Some(newfd) => {
            if serial::trace_enabled() {
                { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                    serial::write_str("[SYS] DUP oldfd=");
                    serial::write_usize(oldfd as usize);
                    serial::write_str(" newfd=");
                    serial::write_usize(newfd);
                    serial::write_str("\n");
                }
            }
            newfd as i64
        }
        None => { process::fd_entry_release(src); -24 },
    }
}

// ── SYS_FCNTL ────────────────────────────────────────────────────────────

pub const F_DUPFD: i32 = 0;
pub const F_GETFD: i32 = 1;
pub const F_SETFD: i32 = 2;
pub const F_GETFL: i32 = 3;
pub const F_SETFL: i32 = 4;

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Flock {
        pub l_type: i16,   // F_RDLCK=0, F_WRLCK=1, F_UNLCK=2
        pub l_whence: i16, // SEEK_SET=0, SEEK_CUR=1, SEEK_END=2
        // [T-224] Relleno explícito (el que antes ponía el compilador): `Plain` no admite huecos.
        pub _pad0: u32,
        pub l_start: i64,
        pub l_len: i64,
        pub l_pid: i32,
        // [T-224] Relleno explícito (el que antes ponía el compilador): `Plain` no admite huecos.
        pub _pad1: u32,
    }
}

fn sys_fcntl(fd: i32, cmd: i32, arg: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };

    match cmd {
        0 | 1030 => { // F_DUPFD / F_DUPFD_CLOEXEC: duplicar al menor fd libre >= arg
            // [CICLO 49 / T1] 1030 = F_DUPFD_CLOEXEC: lo usa ash (busybox) para
            // mover el guion a un fd >= 10 con close-on-exec. Faltaba -> EPERM.
            let min_fd = arg;
            if min_fd >= process::MAX_FDS { return -24; } // -EMFILE
            let mut entry = match process::fd_get(proc, fd as usize) {
                Some(e) => process::fd_clone_entry(e),
                None => return -9, // -EBADF
            };
            if cmd == 1030 { entry.flags |= 1; } else { entry.flags &= !1; }
            for i in min_fd..process::MAX_FDS {
                if process::tabla_fds(proc)[i].is_none() {
                    process::tabla_fds(proc)[i] = Some(entry);
                    if serial::trace_enabled() {
                        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[SYS] FCNTL F_DUPFD fd=");
                            serial::write_usize(fd as usize);
                            serial::write_str(" -> newfd=");
                            serial::write_usize(i);
                            serial::write_str("\n");
                        }
                    }
                    return i as i64;
                }
            }
            process::fd_entry_release(entry);
            -24 // EMFILE
        }
        1 => { // F_GETFD: Get descriptor flags (e.g. FD_CLOEXEC)
            match process::fd_get(proc, fd as usize) {
                Some(e) => (e.flags & 1) as i64,
                None => -9,
            }
        }
        2 => { // F_SETFD: Set descriptor flags
            match process::fd_get_mut(proc, fd as usize) {
                Some(e) => {
                    e.flags = (e.flags & !1) | ((arg as u32) & 1);
                    0
                }
                None => -9,
            }
        }
        3 => { // F_GETFL: Get file status flags
            match process::fd_get(proc, fd as usize) {
                Some(e) => match &e.fd_type {
                    FdType::FsFile(info) => info.flags as i64,
                    FdType::PipeRead(_) | FdType::Stdin => {
                        if process::fd_no_bloqueante(e) { 0x800 } else { 0 } // O_RDONLY
                    }
                    FdType::PipeWrite(_) | FdType::Stdout | FdType::Stderr => {
                        1 | if process::fd_no_bloqueante(e) { 0x800 } else { 0 } // O_WRONLY
                    }
                    FdType::Socket(_) | FdType::SocketPairEnd { .. } => {
                        2 | if process::fd_no_bloqueante(e) { 0x800 } else { 0 } // O_RDWR
                    }
                    FdType::Device(info) if info.dev_type == process::DeviceType::Drm => {
                        match crate::drivers::gpu::drm_device::flags_archivo(info.pos) {
                            Ok(flags) => flags as i64,
                            Err(e) => e,
                        }
                    }
                    _ => 0,
                },
                None => -9,
            }
        }
        4 => { // F_SETFL: Set file status flags
            match process::fd_get_mut(proc, fd as usize) {
                Some(e) => match &mut e.fd_type {
                    FdType::FsFile(ref mut info) => {
                        info.flags = arg as u32;
                        0
                    }
                    FdType::Device(info) if info.dev_type == process::DeviceType::Drm => {
                        match crate::drivers::gpu::drm_device::cambiar_flags_archivo(info.pos, arg as u32) {
                            Ok(()) => 0,
                            Err(e) => e,
                        }
                    }
                    // Conservar FD_CLOEXEC y otros bits por descriptor; el bit
                    // de socketpair se guarda además en su objeto compartido.
                    _ => {
                        process::fd_fijar_no_bloqueante(e, (arg as u32 & 0x800) != 0);
                        0
                    }
                },
                None => -9,
            }
        }
        // [2.2.0] Cerrojos reales por fichero y rango (syscall::cerrojos).
        5 | 6 | 7 => cerrojos::fcntl_cerrojo(fd, cmd, arg),
        _ => -22, // EINVAL
    }
}

// ── SYS_GETPPID ──────────────────────────────────────────────────────────

fn sys_getppid() -> u64 {
    process::proceso_memoria().map(|p| p.ppid).unwrap_or(0)
}

/// [T-103] Nombre de dominio NIS: una sola fuente para `uname` y
/// `getdomainname` (antes, «localdomain» en uno y «portix.local» en el otro).
const NOMBRE_DOMINIO: &str = "portix.local";

// ── SYS_UNAME ────────────────────────────────────────────────────────────

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KernelUtsName {
        sysname: [u8; 65],
        nodename: [u8; 65],
        release: [u8; 65],
        version: [u8; 65],
        machine: [u8; 65],
        domainname: [u8; 65],
    }
}

fn sys_uname(buf_ptr: usize) -> i64 {
    let size = core::mem::size_of::<KernelUtsName>();
    if !verify_user_buffer(buf_ptr, size) {
        return -14;
    }

    let mut uts = KernelUtsName {
        sysname: [0; 65],
        nodename: [0; 65],
        release: [0; 65],
        version: [0; 65],
        machine: [0; 65],
        domainname: [0; 65],
    };

    let copy_str = |dst: &mut [u8; 65], src: &str| {
        let b = src.as_bytes();
        let len = b.len().min(64);
        dst[..len].copy_from_slice(&b[..len]);
        dst[len] = 0;
    };

    copy_str(&mut uts.sysname, "Portix");
    {
        let h = HOSTNAME.lock();
        let h_len = h.iter().position(|&b| b == 0).unwrap_or(64);
        uts.nodename[..h_len].copy_from_slice(&h[..h_len]);
        uts.nodename[h_len] = 0;
    }
    copy_str(&mut uts.release, crate::version::PORTIX_VERSION);
    copy_str(&mut uts.version, "Portix x86_64 SMP (100% Rust Bare-Metal)");
    copy_str(&mut uts.machine, "x86_64");
    copy_str(&mut uts.domainname, NOMBRE_DOMINIO);

    let bytes = crate::mem::plain::as_bytes(&uts);

    if paging::copy_to_user(buf_ptr, bytes).is_ok() {
        0
    } else {
        -1
    }
}

// ── SYS_UPTIME ───────────────────────────────────────────────────────────

fn sys_uptime() -> u64 {
    let ticks = crate::time::pit::ticks();
    if serial::trace_enabled() {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] UPTIME ticks=");
            serial::write_usize(ticks as usize);
            serial::write_str("\n");
        }
    }
    ticks
}

// ── SYS_BRK ──────────────────────────────────────────────────────────────

fn sys_brk(addr: usize) -> i64 {
    let proc = match process::proceso_memoria() {
        Some(p) => p,
        None    => return -3,
    };
    if addr == 0 { return proc.program_break as i64; }
    // Enforce bounds: heap cannot grow into device space or kernel space
    if addr < process::PROGRAM_BREAK_BASE || addr > 0x3F00_0000_0000 {
        return proc.program_break as i64;
    }

    let cr3         = proc.cr3;
    let current_end = proc.program_break_end;
    let new_brk     = addr.max(process::PROGRAM_BREAK_BASE);

    if new_brk > current_end {
        let start_page = (current_end + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let end_page   = (new_brk   + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let pages      = (end_page - start_page) / PAGE_SIZE;
        for i in 0..pages {
            let vaddr = start_page + i * PAGE_SIZE;
            let paddr = match alloc_page() {
                Some(p) => p,
                None    => {
                    if serial::trace_enabled() { serial::write_str("[SYS] BRK: OOM\n"); }
                    return proc.program_break as i64;
                }
            };
            if paging::map_page_user(cr3, vaddr, paddr).is_err() {
                return proc.program_break as i64;
            }
        }
        proc.program_break_end = end_page;
    } else if new_brk < current_end {
        let unmap_start = (new_brk + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let unmap_end = (current_end + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let mut vaddr = unmap_start;
        while vaddr < unmap_end {
            let _ = paging::unmap_page(cr3, vaddr);
            vaddr += PAGE_SIZE;
        }
        proc.program_break_end = unmap_start;
    } else if new_brk < process::PROGRAM_BREAK_BASE {
        return -12;
    }

    proc.program_break = new_brk;
    // [CIERRE B-3] Sin traza serial por cada `brk`: a 115200 baudios costaba
    // más que la propia syscall y era la mayor parte de los ~45 730 ciclos de
    // `alloc+free` medidos por portix-bench. Las ampliaciones reales de la
    // arena (nuevas páginas) sí se registran para auditoría.
    if new_brk > current_end && serial::trace_enabled() {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] BRK arena → ");
            serial::write_hex(proc.program_break_end);
            serial::write_str("\n");
        }
    }

    new_brk as i64
}

// ── SYS_MMAP & Shared Memory Structures ───────────────────────────────────

#[derive(Clone)]
pub struct SharedMmapEntry {
    pub pid: u64,
    pub vaddr: usize,
    pub len: usize,
    pub fd: i32,
    pub flags: u32,
    pub path: [u8; 256],
    pub path_len: usize,
    pub is_ramfile: bool,
    /// [2.2.0] Posición en el fichero que corresponde a `vaddr` (el `offset`
    /// de mmap). Antes se suponía 0 y un mapeo con offset se escribía de vuelta
    /// al principio del fichero.
    pub offset: u64,
}

/// [2.2.0] Entradas vivas de SHARED_MMAPS (/proc/smp, `tablas:`).
pub fn shared_mmaps_vivas() -> usize { SHARED_MMAPS.lock().len() }

static SHARED_MMAPS: crate::arch::Spinlock<alloc::vec::Vec<SharedMmapEntry>> =
    crate::arch::Spinlock::new(alloc::vec::Vec::new());

/// fork conserva también los metadatos de escritura de vuelta/desmapeo. Las
/// páginas memfd se comparten por shared_pages; estos registros gobiernan la
/// sincronización con el archivo cuando el último proceso desmapea.
pub(crate) fn duplicar_shared_mmaps(parent_pid: u64, child_pid: u64) {
    let mut nuevos = alloc::vec::Vec::new();
    {
        let tabla = SHARED_MMAPS.lock();
        for e in tabla.iter().filter(|e| e.pid == parent_pid) {
            let mut copia = e.clone();
            copia.pid = child_pid;
            nuevos.push(copia);
        }
    }
    if !nuevos.is_empty() { SHARED_MMAPS.lock().extend(nuevos); }
}

/// [2.2.0] Escribe de vuelta `[ini, fin)` de un `MAP_SHARED` de fichero leyendo
/// la memoria del espacio `cr3` (no hace falta que sea el cargado). No alarga
/// el fichero: como en Linux, lo mapeado más allá del final no se escribe.
fn volcar_shared(e: &SharedMmapEntry, cr3: u64, ini: usize, fin: usize) {
    if e.flags & 0x01 == 0 || !e.is_ramfile || fin <= ini { return; }
    let ruta = match core::str::from_utf8(&e.path[..e.path_len]) { Ok(s) => s, Err(_) => return };
    let tam = match crate::drivers::storage::vfs::tam_fs(ruta) { Some(t) => t as u64, None => return };
    let mut buf = alloc::vec![0u8; PAGE_SIZE];
    let mut v = ini;
    while v < fin {
        let hasta = ((v & !(PAGE_SIZE - 1)) + PAGE_SIZE).min(fin);
        let pos = e.offset + (v - e.vaddr) as u64;
        if pos >= tam { break; }
        let n = ((hasta - v) as u64).min(tam - pos) as usize;
        if paging::read_remote(cr3, v, &mut buf[..n]) {
            let _ = crate::drivers::storage::vfs::escribir_fs(ruta, pos, &buf[..n]);
        }
        v = hasta;
    }
}

/// [2.2.0] Al morir el espacio de direcciones de `pid` (`exit` o `execve`):
/// escribe de vuelta sus `MAP_SHARED` de fichero y borra todos sus registros.
pub(crate) fn cerrar_shared_mmaps(pid: u64, cr3: u64) {
    let suyos: alloc::vec::Vec<SharedMmapEntry> = {
        let mut tabla = SHARED_MMAPS.lock();
        let suyos = tabla.iter().filter(|e| e.pid == pid).cloned().collect();
        tabla.retain(|e| e.pid != pid);
        suyos
    };
    for e in &suyos { volcar_shared(e, cr3, e.vaddr, e.vaddr + e.len); }
}

/// [CICLO 50 / T1b] Lee `kbuf.len()` bytes de un descriptor de fichero regular
/// (RamFS o FAT32) a partir de `offset`, sin tocar la posición del descriptor.
/// Es el lector que usa `mmap` para los mapeos respaldados por fichero: los
/// cargadores dinámicos (ld-musl) mapean cada PT_LOAD con su propio offset.
fn leer_fd_en(entry: &process::FdEntry, offset: usize, kbuf: &mut [u8]) -> Result<usize, i64> {
    match &entry.fd_type {
        process::FdType::FsFile(info) => {
            let path_str = core::str::from_utf8(&info.path[..info.path_len]).map_err(|_| -22i64)?;
            crate::drivers::storage::vfs::leer_fs(path_str, offset as u64, kbuf)
                .map_err(|_| -5i64)
        }
        _ => Err(-19), // -ENODEV: no es un fichero mapeable
    }
}

/// Obtiene la página física común de un memfd. El candidato se rellena desde
/// el archivo ANTES de publicarlo; una segunda CPU nunca ve una página a medias.
fn pagina_memfd_compartida(entry: &process::FdEntry, pagina: u64) -> Result<usize, i64> {
    let info = match &entry.fd_type {
        process::FdType::FsFile(info) => info,
        _ => return Err(-19),
    };
    let ruta = &info.path[..info.path_len];
    if let Some(p) = crate::mem::shared_pages::buscar(ruta, pagina) { return Ok(p); }

    let nuevo = alloc_page().ok_or(-12i64)?;
    // [T-224] Sin borrarlo aquí: `alloc_page` (`asignar_marco_usuario`) ya lo da a cero.
    let dst = paging::phys_to_virt(nuevo) as *mut u8;
    let mut temp = [0u8; 256];
    let mut hecho = 0usize;
    while hecho < PAGE_SIZE {
        let n = match leer_fd_en(entry, pagina as usize * PAGE_SIZE + hecho, &mut temp) {
            Ok(n) => n,
            Err(e) => { paging::liberar_marco_usuario(nuevo); return Err(e); }
        };
        if n == 0 { break; }
        // SAFETY: `dst` es el alias de núcleo de una página de 4 KiB recién asignada que nadie
        // más ve aún; `hecho` avanza de 256 en 256 mientras `n == temp.len()`, así que
        // `hecho + n <= PAGE_SIZE`. `temp` es local: no se solapan.
        unsafe { core::ptr::copy_nonoverlapping(temp.as_ptr(), dst.add(hecho), n); }
        hecho += n;
        if n < temp.len() { break; }
    }

    match crate::mem::shared_pages::insertar(ruta, pagina, nuevo) {
        Ok(p) => Ok(p),
        Err(existente) => {
            // Otro CPU publicó primero; el candidato no tiene referencias.
            paging::liberar_marco_usuario(nuevo);
            Ok(existente)
        }
    }
}

struct DrmMmapGuard {
    pages: alloc::vec::Vec<usize>,
    cr3: u64,
    base: usize,
    instaladas: usize,
    armado: bool,
}

impl Drop for DrmMmapGuard {
    fn drop(&mut self) {
        if !self.armado { return; }
        for i in 0..self.instaladas {
            let _ = paging::unmap_page(self.cr3, self.base + i * PAGE_SIZE);
        }
        for &page in &self.pages { paging::liberar_marco_usuario(page); }
    }
}

/// `mmap(addr, len, prot, flags, fd, offset)` con semántica Linux suficiente
/// para cargadores dinámicos:
///  * `MAP_FIXED` (0x10) sustituye lo que hubiera en el rango: las páginas ya
///    presentes se conservan físicamente y se ponen a cero (contenido nuevo),
///    las ausentes se asignan. Así `ld-musl` puede mapear PT_LOAD encima de la
///    reserva PROT_NONE inicial y el .bss anónimo sobre la cola del fichero.
///  * `offset` debe ser múltiplo de página (EINVAL si no) y se respeta de
///    verdad: se copia `fichero[offset .. offset+len]` al rango mapeado.
///  * `prot` se acepta (EINVAL si tiene bits desconocidos) y SE APLICA (T1b.2):
///    las páginas se crean RW+NX para volcar el contenido y al final se ajustan
///    con `mprotect_range(prot)`: PROT_EXEC quita NX, sin PROT_WRITE se retira
///    W. Limitación conocida: PROT_NONE queda legible (no escribible, no
///    ejecutable) porque la PTE sigue presente.
/// [T-026] Perfil (ciclos TSC acumulados) del bucle de páginas de `sys_mmap`:
/// 0 pte_cruda/unmap, 1 translate+mprotect, 2 copy_to_user(cero), 3 translate+alloc_page,
/// 4 map_page_user, 5 nº páginas sustituidas, 6 nº páginas nuevas.
#[allow(clippy::declare_interior_mutable_const)]
const CERO_U64: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static MMAP_PERFIL: [core::sync::atomic::AtomicU64; 7] = [CERO_U64; 7];

fn sys_mmap(addr: usize, len: usize, prot: u32, flags: u32, fd: i32, offset: i64) -> i64 {
    const MAP_SHARED: u32 = 0x01;
    const MAP_FIXED: u32 = 0x10;
    const MAP_ANONYMOUS: u32 = 0x20;
    const MAP_POPULATE: u32 = 0x8000;
    // [b191 / T-014] Hasta 2 GiB por mapeo: las reservas anónimas son perezosas (sólo
    // tablas de páginas: 2 GiB = 8 MiB de tablas); ENOMEM por encima, como Linux sin RAM.
    if len == 0 { return -22; }
    if len > 0x8000_0000 { return -12; }
    if (prot & !0x7) != 0 { return -22; }
    if offset < 0 || (offset as usize) % PAGE_SIZE != 0 { return -22; }
    let fixed = (flags & MAP_FIXED) != 0;
    if fixed && addr == 0 { return -22; }
    let con_fichero = (flags & MAP_ANONYMOUS) == 0;
    if con_fichero && fd < 0 { return -9; }

    let proc = match process::proceso_memoria() {
        Some(p) => p,
        None    => return -3,
    };

    // El descriptor se valida ANTES de tocar el espacio de direcciones.
    let fd_entry = if con_fichero {
        if (fd as usize) >= process::MAX_FDS { return -9; }
        match process::fd_get(&proc, fd as usize) {
            Some(e) => Some(e.clone()),
            None => return -9,
        }
    } else { None };
    if let Some(e) = &fd_entry {
        match &e.fd_type {
            process::FdType::FsFile(_) => {}
            process::FdType::Device(info) if info.dev_type == process::DeviceType::Drm => {}
            process::FdType::Device(info) if info.dev_type == process::DeviceType::Null => {
                // [HITO2-DIAG] mmap del stub /dev/udmabuf (fase6): ¿Mesa
                // mapea el ctrl fd tras el open? Comportamiento = ENODEV.
                serial::write_str("[NULL-MMAP] fd=");
                serial::write_usize(fd as usize);
                serial::write_str(" len=");
                serial::write_usize(len);
                serial::write_str("\n");
                return -19; // -ENODEV
            }
            _ => return -19, // -ENODEV
        }
    }
    let es_drm = fd_entry.as_ref().map_or(false, |e| match &e.fd_type {
        process::FdType::Device(info) => info.dev_type == process::DeviceType::Drm,
        _ => false,
    });
    if es_drm && ((flags & MAP_SHARED) == 0 || prot != 3 || fixed) { return -22; }
    let mut drm_guard = if es_drm {
        match crate::drivers::gpu::drm_device::retain_mapping(offset as u64, len) {
            Ok(pages) => Some(DrmMmapGuard { pages, cr3: 0, base: 0, instaladas: 0, armado: true }),
            Err(e) => return e,
        }
    } else { None };
    // [T-006] wl_shm exige páginas comunes en memfd escriturable, no copias
    // privadas sincronizadas en munmap. MAP_FIXED queda explícitamente fuera
    // de este primer camino en vez de conservar semántica incorrecta.
    // [HITO2] CUALQUIER memfd (también MAP_PRIVATE/PROT_READ) mapea sus
    // páginas comunes: el camino perezoso registra el VMA por RUTA y lo lee
    // del VFS en el #PF, pero un memfd NO vive en el VFS (su contenido está
    // en shared_pages). mmap(PROT_READ, MAP_PRIVATE, fd_de_memfd) devolvía
    // ceros y xkbcommon no compilaba el keymap de wl_keyboard: GTK4 y SDL2
    // perdían TODAS las teclas (eventos=0) y sólo los clientes de codigos
    // crudos funcionaban.
    let memfd_compartido = fd_entry.as_ref().map_or(false, |e| match &e.fd_type {
        process::FdType::FsFile(info) => crate::mem::shared_pages::es_memfd(&info.path[..info.path_len]),
        _ => false,
    });
    if memfd_compartido && fixed { return -22; }

    let pages = (len + PAGE_SIZE - 1) / PAGE_SIZE;
    let cr3 = proc.cr3;
    let mut desde_base = addr == 0;
    if !desde_base {
        let a = addr & !(PAGE_SIZE - 1);
        if fixed && a != addr { return -22; } // MAP_FIXED exige alineación exacta
        // [Fase B.4] El umbral bajo ya no es 0x20000000 (origen histórico del
        // userland Rust): el único límite inferior es la zona de arranque
        // 0–0x200000 (`ZONAS_IDENTIDAD_RESERVADAS`), como `mmap_min_addr`.
        if a < 0x20_0000 || a.checked_add(pages * PAGE_SIZE).map_or(true, |end| end >= 0x0000_8000_0000_0000) {
            if fixed { return -22; }
            desde_base = true; // pista inválida: se ignora (semántica Linux)
        } else if !paging::rango_usuario_permitido(a, a + pages * PAGE_SIZE) {
            // [CICLO 49 / Fase A] ni sobre la ventana MMIO/LFB ni sobre el back buffer
            if fixed { return -22; }
            desde_base = true;
        } else if !fixed && (0..pages).any(|i| paging::pagina_del_proceso(cr3, a + i * PAGE_SIZE)) {
            // Pista sobre un rango ya ocupado: sin MAP_FIXED, Linux elige otra
            // dirección en vez de pisar el mapeo existente.
            desde_base = true;
        }
    }
    let aligned_addr = if desde_base {
        let base = proc.mmap_base;
        if base.checked_add(pages * PAGE_SIZE).map_or(true, |end| end >= 0x0000_8000_0000_0000) {
            return -12;
        }
        proc.mmap_base += pages * PAGE_SIZE;
        base
    } else {
        let pista = addr & !(PAGE_SIZE - 1);
        // [T-006/llvmpipe] Una pista no fija también consume espacio por encima
        // del high-water. Si no se avanza, el siguiente mmap(0) —o una pista
        // ocupada que vuelve a la base— reutiliza esta misma dirección y pisa el
        // mapping anterior. LLVM separa así sus bloques de código y RO-data;
        // solaparlos hacía que el mprotect(PROT_READ) de RO-data aplicara NX al
        // código JIT que acababa de quedar RX.
        if !fixed { proc.mmap_base = proc.mmap_base.max(pista + pages * PAGE_SIZE); }
        pista
    };
    if let Some(guard) = &mut drm_guard {
        guard.cr3 = cr3;
        guard.base = aligned_addr;
    }

    // [b191 / T-014] Anónimo privado sin MAP_POPULATE: reserva perezosa, sin marcos.
    // Un mapeo presente previo (MAP_FIXED) se libera; una reserva previa se sustituye.
    // [T-014b] También los mapeos PRIVADOS de fichero: el contenido se lee en el #PF
    // (`mem::vmas`). MAP_SHARED sigue siendo ansioso (tiene escritura de vuelta).
    // MAP_SHARED de sólo lectura sobre fichero (la JVM mapea así `modules`, 134 MB):
    // también perezoso, nada que escribir de vuelta.
    let compartido_ro = (flags & MAP_SHARED) != 0 && con_fichero && (prot & 2) == 0;
    let perezoso = ((flags & MAP_SHARED) == 0 || compartido_ro) && (flags & MAP_POPULATE) == 0;
    if perezoso {
        crate::mem::vmas::recortar(cr3, aligned_addr, aligned_addr + pages * PAGE_SIZE);
        if let Some(e) = &fd_entry {
            if let process::FdType::FsFile(info) = &e.fd_type {
                crate::mem::vmas::registrar(cr3, aligned_addr, aligned_addr + pages * PAGE_SIZE, &info.path[..info.path_len], offset as u64, compartido_ro);
            }
        }
        // [T-026 / T-043] Este bucle costaba 213 ms seguidos con IF=0 (medido en
        // `respirar()` con símbolos: `peor_tramo_us 212912 en mod.rs`). La causa
        // no era el recorrido de tablas, eran los **shootdowns de TLB por
        // página**: cada `unmap_page` invalidaba en el otro núcleo y esperaba
        // acuse (~830 µs bajo TCG), y el `mapear_perezosa` siguiente volvía a
        // invalidar. Ahora se invalida UNA vez por tanda de 128 páginas y los
        // marcos se liberan DESPUÉS del shootdown, así que ningún otro núcleo
        // puede reutilizar un marco cuya traducción vieja siga en su TLB.
        let mut lib: [usize; 128] = [0; 128];
        let mut n_lib = 0usize;
        paging::inicio_lote_tlb();
        for i in 0..pages {
            if i != 0 && i & 0x7F == 0 {
                paging::fin_lote_tlb();
                for k in 0..n_lib { paging::liberar_marco_usuario(lib[k]); }
                n_lib = 0;
                paging::respirar();
                paging::inicio_lote_tlb();
            }
            let vaddr = aligned_addr + i * PAGE_SIZE;
            if let Some((paddr, f)) = paging::translate(cr3, vaddr) {
                if f & paging::USER != 0 {
                    let _ = paging::unmap_page(cr3, vaddr); // sólo la PTE; el shootdown va en lote
                    if paging::is_dynamic_addr(paddr) && n_lib < lib.len() { lib[n_lib] = paddr; n_lib += 1; }
                }
            } else if let Some(pte) = paging::pte_cruda(cr3, vaddr) {
                // [T-035] MAP_FIXED sobre una página protegida con marco: se
                // devuelve el marco antes de dejar la nueva reserva.
                if paging::es_protegida(pte) {
                    let p = (pte & paging::PTE_ADDR_MASK) as usize;
                    let _ = paging::unmap_page(cr3, vaddr);
                    if paging::is_dynamic_addr(p) && n_lib < lib.len() { lib[n_lib] = p; n_lib += 1; }
                }
            }
            if paging::mapear_perezosa(cr3, vaddr, prot & 7).is_err() {
                paging::fin_lote_tlb();
                for k in 0..n_lib { paging::liberar_marco_usuario(lib[k]); }
                return -12;
            }
        }
        paging::fin_lote_tlb();
        for k in 0..n_lib { paging::liberar_marco_usuario(lib[k]); }
        if serial::trace_enabled() {
            // Una sola escritura: T1b busca esta línea literalmente (ver serial::linea).
            if con_fichero {
                serial::linea(format_args!("[SYS] MMAP perezoso addr=0x{:016X} pages={} prot={} fd={} off=0x{:016X}\n",
                    aligned_addr, pages, prot as usize, fd as usize, offset as usize));
            } else {
                serial::linea(format_args!("[SYS] MMAP perezoso addr=0x{:016X} pages={} prot={}\n",
                    aligned_addr, pages, prot as usize));
            }
        }
        return aligned_addr as i64;
    }

    let cero = [0u8; PAGE_SIZE];
    // [T-026] Cambios por lotes. Los marcos retirados se retienen hasta que
    // `fin_lote_tlb` confirma el acuse remoto; un acuse ausente detiene el
    // núcleo en fail-closed antes de que el asignador pueda reutilizarlos.
    let mut marcos_retirados = [0usize; 128];
    let mut n_retirados = 0usize;
    paging::inicio_lote_tlb();
    for i in 0..pages {
        if i != 0 && i & 0x7F == 0 {
            paging::fin_lote_tlb();
            for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); }
            n_retirados = 0;
            paging::inicio_lote_tlb();
        }
        let vaddr = aligned_addr + i * PAGE_SIZE;
        // [T-026] Al PRINCIPIO del cuerpo, para que cubra también la rama
        // MAP_FIXED sobre páginas ya mapeadas (`continue` más abajo): la JVM
        // mapea `modules` (34 000 páginas) sobre su reserva previa y cada
        // página costaba un shootdown con acuse (1,4 s seguidos con IF=0).
        if i & 0xFF == 0xFF { paging::respirar(); }
        // [Fase B.4] Sólo cuenta como "ya mapeado" un marco de USUARIO: la
        // identidad plana del núcleo (huge pages sin bit USER) que cubre
        // 0x200000–0x5300000 no es un mapeo del proceso; `map_page` la divide
        // en la copia privada de la tabla y superpone la página del usuario.
        let t0 = crate::time::pit::read_tsc_now();
        if paging::pte_cruda(cr3, vaddr).map_or(false, paging::es_perezosa) {
            // [b191] Reserva perezosa previa bajo un mapeo de fichero: se sustituye por marco.
            let _ = paging::unmap_page(cr3, vaddr);
        } else if let Some(pte) = paging::pte_cruda(cr3, vaddr) {
            // [T-035/T-033] PROTEGIDA con marco bajo MAP_FIXED: quitar la PTE,
            // guardar el marco y liberarlo sólo tras el acuse al cerrar el lote.
            if paging::es_protegida(pte) {
                let p = (pte & paging::PTE_ADDR_MASK) as usize;
                if paging::unmap_page(cr3, vaddr).is_ok() && paging::is_dynamic_addr(p) {
                    marcos_retirados[n_retirados] = p;
                    n_retirados += 1;
                }
            }
        }
        let t1 = crate::time::pit::read_tsc_now();
        MMAP_PERFIL[0].fetch_add(t1 - t0, core::sync::atomic::Ordering::Relaxed);
        if paging::translate(cr3, vaddr).map_or(false, |(_, f)| f & paging::USER != 0) {
            // Sólo posible con MAP_FIXED: el mapeo nuevo arranca a cero sobre
            // el marco existente (sustitución del contenido anterior).
            // [T1b.2] El marco puede venir de una reserva PROT_NONE/RO: se abre a
            // RW para volcar el contenido; el `prot` definitivo se aplica al final.
            if paging::mprotect_page(cr3, vaddr, 3).is_err() { paging::fin_lote_tlb(); for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); } return -12; }
            let t2 = crate::time::pit::read_tsc_now();
            MMAP_PERFIL[1].fetch_add(t2 - t1, core::sync::atomic::Ordering::Relaxed);
            if paging::copy_to_user(vaddr, &cero).is_err() { paging::fin_lote_tlb(); for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); } return -14; }
            let t3 = crate::time::pit::read_tsc_now();
            MMAP_PERFIL[2].fetch_add(t3 - t2, core::sync::atomic::Ordering::Relaxed);
            MMAP_PERFIL[5].fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            continue;
        }
        let paddr = if let Some(guard) = &drm_guard {
            guard.pages[i]
        } else if memfd_compartido {
            match pagina_memfd_compartida(fd_entry.as_ref().unwrap(), (offset as usize / PAGE_SIZE + i) as u64) {
                Ok(p) => p,
                Err(e) => {
                    paging::fin_lote_tlb();
                    for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); }
                    return e;
                }
            }
        } else {
            match alloc_page() {
                Some(p) => p,
                None    => { paging::fin_lote_tlb(); for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); } return -12; }
            }
        };
        let t2 = crate::time::pit::read_tsc_now();
        MMAP_PERFIL[3].fetch_add(t2 - t1, core::sync::atomic::Ordering::Relaxed);
        if paging::map_page_user(cr3, vaddr, paddr).is_err() {
            if memfd_compartido { paging::liberar_marco_usuario(paddr); }
            paging::fin_lote_tlb();
            for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); }
            return -12;
        }
        if let Some(guard) = &mut drm_guard { guard.instaladas = i + 1; }
        let t3 = crate::time::pit::read_tsc_now();
        MMAP_PERFIL[4].fetch_add(t3 - t2, core::sync::atomic::Ordering::Relaxed);
        MMAP_PERFIL[6].fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }
    paging::fin_lote_tlb();
    for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); }

    // Mapeo respaldado por fichero: se copia fichero[offset .. offset+len].
    if let Some(entry) = &fd_entry {
        // [T-004] Por trozos de 256 KiB: `libcrypto.so.3` de Debian mapea 6,5 MiB de
        // golpe y `vec![0u8; len]` reventaba el montículo del núcleo (KERNEL PANIC
        // "memory allocation of 6528040 bytes failed" al arrancar `sha256sum`).
        if !memfd_compartido && !es_drm {
            const TROZO: usize = 256 * 1024;
            let mut temp = alloc::vec![0u8; TROZO.min(len)];
            let mut hecho = 0usize;
            while hecho < len {
                let n_pedir = TROZO.min(len - hecho);
                match leer_fd_en(entry, offset as usize + hecho, &mut temp[..n_pedir]) {
                    Ok(0) => break, // fin de fichero: el resto queda a cero (.bss sobre la cola del fichero)
                    Ok(n) => {
                        if paging::copy_to_user(aligned_addr + hecho, &temp[..n]).is_err() { return -14; }
                        hecho += n;
                        paging::respirar(); // [T-026] 256 KiB copiados: pasan las IRQ pendientes
                        if n < n_pedir { break; }
                    }
                    Err(e) => return e,
                }
            }
        }
        // memfd_compartido ya inicializó sólo las páginas nuevas: copiar aquí
        // desde el archivo sobrescribiría los bytes escritos por otro mapping.
        if (flags & MAP_SHARED) != 0 {
            if let process::FdType::FsFile(info) = &entry.fd_type {
                // [2.2.0] Como el anónimo: `fork` hereda el MISMO marco (memfd ya
                // lo hacía por `shared_pages`).
                if !memfd_compartido {
                    for i in 0..pages {
                        let _ = paging::marcar_compartida(cr3, aligned_addr + i * PAGE_SIZE);
                    }
                }
                let sm = SharedMmapEntry {
                    pid: proc.pid,
                    vaddr: aligned_addr,
                    len,
                    fd,
                    flags,
                    path: info.path,
                    path_len: info.path_len,
                    is_ramfile: true,
                    offset: offset as u64,
                };
                SHARED_MMAPS.lock().push(sm);
            }
        }
    } else if (flags & MAP_SHARED) != 0 {
        // MAP_SHARED anónimo
        // [2.2.0] Las páginas se marcan compartidas para que `fork` herede el
        // MISMO marco (antes el hijo recibía una copia: lo que escribía uno no
        // lo veía el otro, al contrario que en Linux).
        for i in 0..pages {
            let _ = paging::marcar_compartida(cr3, aligned_addr + i * PAGE_SIZE);
        }
        let sm = SharedMmapEntry {
            pid: proc.pid,
            vaddr: aligned_addr,
            len,
            fd: -1,
            flags,
            path: [0u8; 256],
            path_len: 0,
            is_ramfile: false,
            offset: 0,
        };
        SHARED_MMAPS.lock().push(sm);
    }

    // [T1b.2] Se aplica el `prot` pedido de verdad: PROT_EXEC quita NX; sin
    // PROT_WRITE la página queda de sólo lectura (RELRO, texto de bibliotecas).
    // Se hace DESPUÉS de volcar el contenido del fichero, que exige escritura.
    if prot != 0x3 {
        if paging::mprotect_range(cr3, aligned_addr, pages, prot as i32).is_err() { return -12; }
    }

    if serial::trace_enabled() {
        let (_, libres, _, _) = crate::mem::marcos::estadisticas(); // fuera del turno de la serie
        let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
        serial::write_str("[SYS] MMAP addr=");
        serial::write_hex(aligned_addr);
        serial::write_str(" pages=");
        serial::write_usize(pages);
        if con_fichero {
            serial::write_str(" fd=");
            serial::write_usize(fd as usize);
            serial::write_str(" off=");
            serial::write_hex(offset as usize);
        }
        if fixed { serial::write_str(" FIXED"); }
        serial::write_str(" libres="); serial::write_usize(libres);
        serial::write_str("\n");
        drop(_linea);
    }

    if cr3 == paging::read_cr3() {
        paging::flush_tlb();
    }
    if let Some(guard) = &mut drm_guard { guard.armado = false; }

    aligned_addr as i64
}

fn sys_munmap(addr: usize, len: usize) -> i32 {
    if len == 0 || addr == 0 || (addr & (PAGE_SIZE - 1)) != 0 {
        return -22;
    }
    // [Fase B.4] la ventana baja (0x200000–0x20000000) ya es desmapeable; la
    // imagen sigue protegida por la comprobación de ventanas de abajo.
    if addr < 0x20_0000 || addr.checked_add(len).map_or(true, |end| end > 0x0000_8000_0000_0000) {
        return -22;
    }
    let proc = match process::proceso_memoria() {
        Some(p) => p,
        None => return -3,
    };
    // [CIERRE B-3] `munmap` no puede destruir la imagen ELF (texto/datos/bss),
    // el heap de `brk` ni la pila del proceso: antes `munmap(0x2000_0000, …)`
    // desmapeaba el propio código. Los mapeos con pista (`mmap(hint, …)`) en
    // otras zonas y la región MMAP_BASE.. siguen siendo desmapeables.
    {
        let end = addr + len;
        let solapa = |a: usize, b: usize| addr < b && end > a;
        let imagen = proc.image_end > 0 && { let (ii, fi) = process::ventana_imagen(proc.image_end); solapa(ii, fi) };
        let heap = solapa(process::PROGRAM_BREAK_BASE, proc.program_break_end.max(process::PROGRAM_BREAK_BASE));
        let pila = solapa(process::USER_STACK_TOP - process::USER_STACK_SIZE, process::USER_STACK_TOP);
        if imagen || heap || pila {
            if serial::trace_enabled() {
                serial::write_str("[SYS] MUNMAP rechazado: rango fuera de la region mmap (texto/heap/pila protegidos)\n");
            }
            return -22; // EINVAL
        }
    }

    // Sincronizar y desregistrar de SHARED_MMAPS.
    // [2.2.0] Un `munmap` parcial escribe de vuelta sólo lo desmapeado y CONSERVA
    // el resto del registro (antes se borraba entero y lo que se escribiera
    // después en la parte que seguía mapeada no llegaba nunca al fichero).
    {
        let fin_rango = addr.saturating_add((len + PAGE_SIZE - 1) & !(PAGE_SIZE - 1));
        let afectados: alloc::vec::Vec<SharedMmapEntry> = {
            let mut guard = SHARED_MMAPS.lock();
            let afectados: alloc::vec::Vec<SharedMmapEntry> = guard.iter()
                .filter(|e| e.pid == proc.pid && addr < e.vaddr + e.len && fin_rango > e.vaddr)
                .cloned().collect();
            guard.retain(|e| !(e.pid == proc.pid && addr < e.vaddr + e.len && fin_rango > e.vaddr));
            for e in &afectados {
                if e.vaddr < addr {
                    let mut izq = e.clone();
                    izq.len = addr - e.vaddr;
                    guard.push(izq);
                }
                if e.vaddr + e.len > fin_rango {
                    let mut der = e.clone();
                    der.vaddr = fin_rango;
                    der.len = e.vaddr + e.len - fin_rango;
                    der.offset = e.offset + (fin_rango - e.vaddr) as u64;
                    guard.push(der);
                }
            }
            afectados
        };
        for e in &afectados {
            volcar_shared(e, proc.cr3, addr.max(e.vaddr), fin_rango.min(e.vaddr + e.len));
        }
    }

    // [2.2.0] Como Linux (`update_hiwater_rss` antes de bajar el RSS): un
    // desmapeo grande muestrea antes la marca de agua de `ru_maxrss`. Los
    // pequeños no (recorrer las tablas en cada `free` de malloc costaría más
    // que lo que pueden mover del pico).
    if len >= 1024 * 1024 { process::muestrear_rss_actual(proc.cr3); }
    let pages = (len + PAGE_SIZE - 1) / PAGE_SIZE;
    let cr3 = proc.cr3;
    crate::mem::vmas::recortar(cr3, addr, addr + pages * PAGE_SIZE); // [T-014b]
    // [T-043 / T-026] Igual que en `sys_mmap`: una invalidación de TLB por tanda
    // de 128 páginas y marcos liberados DESPUÉS del shootdown de su tanda. Aquí
    // el orden anterior era además el peligroso —se liberaba el marco ANTES de
    // quitar la PTE—: con otro CPU en el mismo espacio, entre una cosa y otra el
    // marco podía reutilizarse mientras su traducción vieja seguía viva. Medido
    // antes del arreglo en el `munmap` de la JVM: `peor_tramo_us 75 380` con IF=0.
    // [2.2.0] UN shootdown por munmap (hasta `LOTE_MUNMAP` páginas con marco),
    // que cubre también las tablas que quedan vacías: antes era uno por tanda
    // de 128 páginas más otro por las tablas (~2,7 por munmap de 256 páginas
    // con KVM, cada uno esperando el acuse del otro hilo). El respiro de cada
    // 128 páginas sigue (dentro del lote, como `mprotect_range`).
    const LOTE_MUNMAP: usize = 4096;
    let mut lib: alloc::vec::Vec<usize> = alloc::vec::Vec::new();
    // Sin memoria para la lista: cada marco se libera tras su propio shootdown.
    let cap = if lib.try_reserve_exact(pages.min(LOTE_MUNMAP)).is_ok() { pages.min(LOTE_MUNMAP) } else { 0 };
    paging::inicio_lote_tlb();
    for i in 0..pages {
        if i != 0 && i & 0x7F == 0 { paging::respirar(); }
        let vaddr = addr + i * PAGE_SIZE;
        let mut marco: Option<usize> = None;
        if let Some((paddr, flags)) = paging::translate(cr3, vaddr) {
            if flags & paging::USER != 0 && paging::is_dynamic_addr(paddr) {
                marco = Some(paddr);
                let _ = paging::unmap_page(cr3, vaddr);
            }
        } else if let Some(pte) = paging::pte_cruda(cr3, vaddr) {
            if paging::es_perezosa(pte) {
                let _ = paging::unmap_page(cr3, vaddr); // [b191] reserva perezosa: sólo la PTE
            } else if paging::es_protegida(pte) {
                // [T-035] Página protegida con marco: el marco es del proceso y
                // se devuelve; después se quita la entrada.
                let p = (pte & paging::PTE_ADDR_MASK) as usize;
                if paging::is_dynamic_addr(p) { marco = Some(p); }
                let _ = paging::unmap_page(cr3, vaddr);
            }
        }
        if let Some(m) = marco {
            if lib.len() >= cap {
                // Lista llena: shootdown de lo retirado hasta aquí y a liberar.
                paging::fin_lote_tlb();
                for &k in &lib { paging::liberar_marco_usuario(k); }
                lib.clear();
                if cap == 0 { paging::liberar_marco_usuario(m); paging::inicio_lote_tlb(); continue; }
                paging::inicio_lote_tlb();
            }
            lib.push(m);
        }
    }
    // [2.2.0] Las tablas que este munmap dejó vacías, fuera (sólo en la zona
    // de mmap, que no comparte tablas con el núcleo), en el mismo lote.
    let lo = addr.max(process::MMAP_BASE);
    let hi = addr + pages * PAGE_SIZE;
    let mut tablas: [usize; 64] = [0; 64];
    let n_tablas = if hi > lo { paging::retirar_tablas_vacias_en_lote(cr3, lo, hi, &mut tablas) } else { 0 };
    paging::fin_lote_tlb();
    for &k in &lib { paging::liberar_marco_usuario(k); }
    paging::liberar_tablas_retiradas(&tablas[..n_tablas]);
    // Sólo esta CPU: las demás ya recibieron el shootdown del lote (antes
    // `flush_tlb` mandaba OTRO, con acuse, si un hilo tenía el espacio cargado).
    if cr3 == paging::read_cr3() {
        paging::flush_tlb_local();
    }
    0
}

// ── SYS_GETDIRENTS ─────────────────────────────────────────────────────────

const DIRENT_HEADER_SIZE: usize = 19; // matches portix.h: d_ino(8)+d_off(8)+d_reclen(2)+d_type(1)
const DT_FILE: u8 = 1;
const DT_DIR: u8 = 2;


fn sys_getdents(path_ptr: usize, buf: usize, count: usize) -> i64 {
    if !verify_user_string(path_ptr, 256) || !verify_user_buffer(buf, count) {
        serial::write_str("[SYSCALL] sys_getdents: invalid user pointers\n");
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n) => n,
        Err(_) => return -14,
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    let raw_rel = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    let actual_len = if raw_rel.is_empty() { 0 } else { resolver_con_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");

    if crate::drivers::storage::procfs::is_procfs_path(path) {
        return sys_getdents_procfs(path, buf, count);
    }

    // [CICLO 51 / L3c] cualquier montaje bajo el contrato (raiz ext2, ramfs,
    // /boot): antes solo ramfs, y la FAT (ya sin arbol) devolvia 0 entradas.
    if crate::drivers::storage::vfs::es_ruta_fs(path) {
        return sys_getdents_ramfs(path, buf, count);
    }

    if crate::drivers::storage::vfs::is_devfs_path(path) {
        return sys_getdents_devfs(path, buf, count);
    }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    sin_raiz(path);
    -19
}

// ── SYS_EXECVE ─────────────────────────────────────────────────────────────

fn copy_user_str_array(arr_ptr: usize) -> alloc::vec::Vec<alloc::vec::Vec<u8>> {
    let mut result: alloc::vec::Vec<alloc::vec::Vec<u8>> = alloc::vec::Vec::new();
    if arr_ptr == 0 { return result; }
    let mut ptr = arr_ptr;
    loop {
        let mut ptr_bytes = [0u8; 8];
        if paging::copy_from_user(&mut ptr_bytes, ptr, 8).is_err() { break; }
        let s_ptr = u64::from_le_bytes(ptr_bytes) as usize;
        if s_ptr == 0 { break; }
        // [FRENTE B-3] Copia de la cadena página a página: una cadena corta al
        // final de la última página mapeada del heap (justo bajo el `brk`) hacía
        // fallar la copia de 512 bytes en bloque y el argumento llegaba VACÍO
        // (`pkg: comando desconocido ''` en el segundo fork+execve del WM).
        // [T-004] Hasta 128 KiB por cadena (MAX_ARG_STRLEN de Linux); antes 512 B,
        // que truncaba `-D`/`--greeting=` largos y PATHs reales de glibc.
        const MAX_ARG_STRLEN: usize = 128 * 1024;
        let mut buf: alloc::vec::Vec<u8> = alloc::vec::Vec::new();
        let mut copied = 0usize;
        let mut done = false;
        let mut trozo = [0u8; 4096];
        while copied < MAX_ARG_STRLEN && !done {
            let src = s_ptr + copied;
            let hasta_pagina = 0x1000 - (src & 0xFFF);
            let n = hasta_pagina.min(MAX_ARG_STRLEN - copied);
            match paging::copy_from_user(&mut trozo[..n], src, n) {
                Ok(_) => {
                    let fin = trozo[..n].iter().position(|&b| b == 0);
                    let util = fin.unwrap_or(n);
                    buf.extend_from_slice(&trozo[..util]);
                    if fin.is_some() { done = true; }
                    copied += n;
                }
                Err(_) => break,
            }
        }
        result.push(buf);
        ptr += 8;
    }
    result
}

// Owns only a never-published exec candidate. Publication transfers ownership
// to Process; every earlier Result/errno return runs this rollback.
struct ExecCandidato {
    cr3: u64,
    pila: usize,
}

impl Drop for ExecCandidato {
    fn drop(&mut self) {
        if self.cr3 == 0 { return; }
        assert!(self.cr3 != paging::read_cr3()
            && !crate::arch::percpu::cr3_en_otra_cpu(self.cr3),
            "exec rollback: candidate is active");
        // The contiguous stack is one allocation, not sixteen independent
        // frames. Remove its mapped prefix before releasing it exactly once.
        if self.pila != 0 {
            let base = process::USER_STACK_TOP - process::USER_STACK_SIZE;
            for i in 0..process::USER_STACK_SIZE / PAGE_SIZE {
                let va = base + i * PAGE_SIZE;
                if paging::pte_cruda(self.cr3, va).map_or(false, |pte|
                    pte & paging::PRESENT != 0 || paging::es_protegida(pte)) {
                    paging::unmap_page(self.cr3, va).expect("exec rollback: stack unmap");
                }
            }
            paging::liberar_marcos_usuario_contiguos(self.pila, process::USER_STACK_SIZE / PAGE_SIZE);
        }
        // Sparse walk of the lower canonical half: includes ELF/interpreter
        // and extended arguments. PTE removal prevents duplicate ref releases
        // when free_address_space subsequently destroys the private tables.
        paging::free_user_pages_dispersos(self.cr3, 0, 0x0000_8000_0000_0000);
        paging::free_address_space(self.cr3);
    }
}

// Validate the whole saved frame, retaining 256 bytes of lower-stack margin.
// Pure helper so boundary/overflow cases can be tested without a live kernel.
fn exec_frame_valido(bottom: usize, top: usize, rsp: usize) -> bool {
    if bottom >= top { return false; }
    let Some(margen) = rsp.checked_sub(bottom) else { return false; };
    if margen < 256 { return false; }
    match rsp.checked_add(process::signals::KERNEL_FRAME_SIZE) {
        Some(end) => end <= top,
        None => false,
    }
}

/// [2.2.0] Reparto del tiempo de `execve` (ciclos TSC acumulados, sólo de las
/// llamadas que terminan bien) para /proc/perfil_exec. Fases en el orden de `FASES`.
pub mod perfil_exec {
    use core::sync::atomic::{AtomicU64, Ordering};
    pub const N: usize = 12;
    pub const FASES: [&str; N] = ["ruta", "abrir", "elf", "espacio", "segmentos", "interprete",
                                  "argumentos", "pila", "publicar", "simbolos", "cr3", "liberar"];
    #[allow(clippy::declare_interior_mutable_const)]
    const CERO: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS: [AtomicU64; N] = [CERO; N];
    pub static EXECS: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_TOTAL: AtomicU64 = AtomicU64::new(0);
    /// Bytes del ejecutable abiertos (tamaño del fichero).
    pub static BYTES_LEIDOS: AtomicU64 = AtomicU64::new(0);
    /// Salidas de proceso que liberaron su espacio de direcciones, y sus ciclos.
    pub static SALIDAS: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_SALIDA_LIBERAR: AtomicU64 = AtomicU64::new(0);
    /// Forks completados y sus ciclos (copia del espacio incluida).
    pub static FORKS: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_FORK: AtomicU64 = AtomicU64::new(0);
    /// Reparto interno de `segmentos` (todas las cargas de imagen, también la
    /// del intérprete): páginas, y ciclos de traducir, asignar marco, mapear,
    /// contar referencia, copiar del ELF y rellenar ceros.
    pub const SEG: [&str; 7] = ["paginas", "traducir", "asignar", "mapear", "retener", "copiar", "ceros"];
    pub static SEG_CICLOS: [AtomicU64; 7] = [CERO; 7];
    /// Ciclo de vida alrededor de `execve`, por ranura `pid % 64` (TSC de la
    /// marca anterior; 0 = sin marca): fin de `fork` → inicio de `execve`
    /// ("hijo"), fin de `execve` → salida ("vida": el programa, con sus
    /// syscalls y fallos de página) y zombi publicado → recogido ("recoger").
    pub static MARCA_FORK: [AtomicU64; 64] = [CERO; 64];
    pub static MARCA_EXEC: [AtomicU64; 64] = [CERO; 64];
    pub static MARCA_ZOMBI: [AtomicU64; 64] = [CERO; 64];
    pub const TRAMOS: [&str; 3] = ["hijo", "vida", "recoger"];
    pub static TRAMO_N: [AtomicU64; 3] = [CERO; 3];
    pub static TRAMO_CICLOS: [AtomicU64; 3] = [CERO; 3];
    /// Reparto del tramo "vida": syscalls que hizo el programa (por número,
    /// ciclos de la envoltura completa, espera del BKL incluida), la espera del
    /// BKL aparte y lo que tarda la salida (entrada de exit_group → zombi). Se
    /// acumula por ranura y sólo pasa al global cuando el tramo se cierra, así
    /// un proceso largo (el shell, el propio banco) no ensucia la media.
    pub const VS: usize = 16;
    pub const SC_MAX: usize = 512;
    pub static VIDA_NUM: [[AtomicU64; VS]; 64] = [const { [CERO; VS] }; 64];
    pub static VIDA_N: [[AtomicU64; VS]; 64] = [const { [CERO; VS] }; 64];
    pub static VIDA_CIC: [[AtomicU64; VS]; 64] = [const { [CERO; VS] }; 64];
    pub static VIDA_BKL: [AtomicU64; 64] = [CERO; 64];
    pub static MARCA_SALIDA: [AtomicU64; 64] = [CERO; 64];
    pub static SC_N: [AtomicU64; SC_MAX] = [CERO; SC_MAX];
    pub static SC_CICLOS: [AtomicU64; SC_MAX] = [CERO; SC_MAX];
    pub static VIDA_SYS_N: AtomicU64 = AtomicU64::new(0);
    pub static VIDA_SYS_CICLOS: AtomicU64 = AtomicU64::new(0);
    pub static VIDA_BKL_CICLOS: AtomicU64 = AtomicU64::new(0);
    pub static VIDA_SALIDA_N: AtomicU64 = AtomicU64::new(0);
    pub static VIDA_SALIDA_CICLOS: AtomicU64 = AtomicU64::new(0);
    /// [2.2.0] /proc/sys/portix/perfil_vida. El reparto por syscall cuesta en
    /// CADA syscall Linux tres `rdtsc` y tres sumas atómicas (con KVM en Intel,
    /// buena parte de los ~300 ciclos de la envoltura de getppid): sólo lo
    /// enciende quien lo va a leer (`portix-bench forkexec`).
    pub static VIDA_ACTIVA: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    #[inline] pub fn vida_activa() -> bool { VIDA_ACTIVA.load(Ordering::Relaxed) }
    /// Una syscall de `pid` (ya terminada) durante su "vida".
    pub fn syscall_en_vida(pid: u64, num: u64, ciclos: u64, bkl: u64) {
        let r = (pid % 64) as usize;
        if MARCA_EXEC[r].load(Ordering::Relaxed) == 0 { return; }
        let clave = num + 1;
        for j in 0..VS {
            let k = VIDA_NUM[r][j].load(Ordering::Relaxed);
            if k == clave || k == 0 {
                if k == 0 { VIDA_NUM[r][j].store(clave, Ordering::Relaxed); }
                sumar(&VIDA_N[r][j], 1);
                sumar(&VIDA_CIC[r][j], ciclos);
                break;
            }
        }
        sumar(&VIDA_BKL[r], bkl);
    }
    /// Entrada en exit_group/exit: marca para el reparto de la salida.
    pub fn entrar_salida(pid: u64) {
        let r = (pid % 64) as usize;
        if MARCA_EXEC[r].load(Ordering::Relaxed) != 0 { MARCA_SALIDA[r].store(tsc(), Ordering::Relaxed); }
    }
    /// Vacía la ranura `r`; con `publicar`, la suma a los globales.
    fn vaciar_vida(r: usize, publicar: bool, ahora: u64) {
        for j in 0..VS {
            let k = VIDA_NUM[r][j].swap(0, Ordering::Relaxed);
            let n = VIDA_N[r][j].swap(0, Ordering::Relaxed);
            let c = VIDA_CIC[r][j].swap(0, Ordering::Relaxed);
            if publicar && k != 0 && ((k - 1) as usize) < SC_MAX {
                sumar(&SC_N[(k - 1) as usize], n);
                sumar(&SC_CICLOS[(k - 1) as usize], c);
                sumar(&VIDA_SYS_N, n);
                sumar(&VIDA_SYS_CICLOS, c);
            }
        }
        let b = VIDA_BKL[r].swap(0, Ordering::Relaxed);
        let t = MARCA_SALIDA[r].swap(0, Ordering::Relaxed);
        if publicar {
            sumar(&VIDA_BKL_CICLOS, b);
            if t != 0 && ahora > t { sumar(&VIDA_SALIDA_N, 1); sumar(&VIDA_SALIDA_CICLOS, ahora - t); }
        }
    }
    /// Fallos de página (todos) y sus ciclos dentro del manejador.
    /// [2.2.0] Por CPU: se suman en cada fallo y la línea global rebotaba.
    pub static FALLOS_PAGINA: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
    pub static CICLOS_FALLOS_PAGINA: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
    /// Pone la marca de `pid` en `marcas` y, si había una en `previas`,
    /// acumula el tramo `i` desde ella.
    pub fn tramo(previas: Option<(&[AtomicU64; 64], usize)>, pid: u64, marcas: Option<&[AtomicU64; 64]>) {
        let ahora = tsc();
        let r = (pid % 64) as usize;
        if let Some((prev, i)) = previas {
            let t = prev[r].swap(0, Ordering::Relaxed);
            if t != 0 && ahora > t {
                sumar(&TRAMO_N[i], 1);
                sumar(&TRAMO_CICLOS[i], ahora - t);
            }
            if i == 1 { vaciar_vida(r, t != 0 && ahora > t, ahora); }
        }
        if let Some(m) = marcas { m[r].store(ahora, Ordering::Relaxed); }
    }
    #[inline] pub fn tsc() -> u64 { crate::time::pit::read_tsc_now() }
    #[inline] pub fn sumar(c: &AtomicU64, v: u64) { c.fetch_add(v, Ordering::Relaxed); }
    /// Marcas de una llamada: `marcar(i)` cierra la fase `i` desde la marca anterior.
    pub struct Marcas { t0: u64, ultima: u64, fases: [u64; N] }
    impl Marcas {
        pub fn nueva() -> Marcas { let t = tsc(); Marcas { t0: t, ultima: t, fases: [0; N] } }
        #[inline] pub fn marcar(&mut self, i: usize) { let t = tsc(); self.fases[i] += t.wrapping_sub(self.ultima); self.ultima = t; }
        pub fn publicar(&self, pid: u64) {
            // Tramo "hijo": del fin del fork al principio de este execve.
            let r = (pid % 64) as usize;
            let t = MARCA_FORK[r].swap(0, Ordering::Relaxed);
            if t != 0 && self.t0 > t { sumar(&TRAMO_N[0], 1); sumar(&TRAMO_CICLOS[0], self.t0 - t); }
            vaciar_vida(r, false, 0);
            MARCA_EXEC[r].store(tsc(), Ordering::Relaxed);
            for (i, c) in CICLOS.iter().enumerate() { sumar(c, self.fases[i]); }
            sumar(&EXECS, 1);
            sumar(&CICLOS_TOTAL, tsc().wrapping_sub(self.t0));
        }
    }
}

fn sys_execve(path_ptr: usize, argv: usize, envp: usize, current_rsp: u64) -> SyscallResult {
    let mut marcas = perfil_exec::Marcas::nueva();
    // Reject an invalid frame before acquiring candidate resources or changing
    // group identity, CLOEXEC descriptors or the published address space.
    {
        let Some(proc) = process::current_process() else {
            return SyscallResult(-3i64 as u64, 0);
        };
        if !exec_frame_valido(proc.kernel_stack_base, proc.kernel_stack_top, current_rsp as usize) {
            serial::write_str("[EXEC] CRITICAL: invalid current_rsp in IRET frame\n");
            return SyscallResult(-14i64 as u64, 0);
        }
    }

    let exec_transaccion = match process::iniciar_exec() {
        Ok(owner) => owner,
        Err(e) => return SyscallResult(e as u64, 0),
    };

    // 1. Copy path from user
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n) => n,
        Err(_) => return SyscallResult(-14i64 as u64, 0),
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    let raw_rel = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    let actual_len = if raw_rel.is_empty() { 0 } else { resolver_con_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");
    marcas.marcar(0);

    if serial::trace_enabled() {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] EXECVE path='");
            serial::write_str(path);
            serial::write_str("'\n");
        }
    }

    // 2. Leer el ELF: FAT32 o ramfs (/tmp). [CICLO 44] Antes solo FAT32, asi que
    // `sh` no podia ejecutar un binario recien compilado en /tmp por portix-cc
    // (la consola del nucleo si, via `elf::read_binary_file`).
    // [T-003] Por trozos si es grande (cc1 de gcc: 37 MiB), nunca entero al montículo.
    // [T-189] x en un fichero regular, también para root (algún bit x).
    let r = permiso_ejecutar(path);
    if r != 0 { return SyscallResult(r as i64 as u64, 0); }
    let Some(mut fuente) = crate::elf::FuenteElf::abrir(path) else {
        serial::write_str("[EXEC] file not found\n");
        return SyscallResult(-2i64 as u64, 0);
    };

    // [HITO2] Shebang (#!): resolver la cadena de interpretes (max. 4 niveles)
    // y recordar (interprete, arg-opcional) para reescribir argv mas abajo,
    // como hace Linux: [interp_final, optN, ..., interp1, opt1, script, args...]
    // [2.2.0] El guion va en argv tal como lo ve el proceso (sin su raíz).
    let ruta_script: alloc::vec::Vec<u8> = alloc::vec::Vec::from(raiz::vista_usuario(path).as_bytes());
    let mut cadena_interp: alloc::vec::Vec<(alloc::vec::Vec<u8>, Option<alloc::vec::Vec<u8>>)> = alloc::vec::Vec::new();
    loop {
        if !fuente.cabecera().starts_with(b"#!") { break; }
        if cadena_interp.len() >= 4 {
            serial::write_str("[EXEC] shebang: cadena demasiado profunda\n");
            return SyscallResult(-8i64 as u64, 0);
        }
        let cab = fuente.cabecera();
        let fin = cab.iter().position(|&b| b == b'\n').unwrap_or(cab.len());
        let linea = core::str::from_utf8(&cab[2..fin]).unwrap_or("").trim();
        let mut partes = linea.splitn(2, |c: char| c.is_whitespace());
        let interp = partes.next().unwrap_or("").trim();
        if interp.is_empty() {
            return SyscallResult(-8i64 as u64, 0); // -ENOEXEC
        }
        let optarg = partes.next().map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .map(|t| alloc::vec::Vec::from(t.as_bytes()));
        cadena_interp.push((alloc::vec::Vec::from(interp.as_bytes()), optarg));
        // [2.2.0] El intérprete se busca como cualquier ruta del proceso:
        // relativa al cwd y dentro de su raíz (chroot), como open_exec de Linux.
        let mut ib = [0u8; 256];
        let il = resolver_con_cwd(interp, &mut ib);
        let interp_global = alloc::string::String::from(core::str::from_utf8(&ib[..il]).unwrap_or(""));
        let r = permiso_ejecutar(&interp_global); // [T-189] el intérprete también
        if r != 0 { return SyscallResult(r as i64 as u64, 0); }
        let Some(f) = crate::elf::FuenteElf::abrir(&interp_global) else {
            serial::write_str("[EXEC] shebang: interprete no encontrado\n");
            return SyscallResult(-2i64 as u64, 0);
        };
        fuente = f;
    }
    perfil_exec::sumar(&perfil_exec::BYTES_LEIDOS, fuente.len() as u64);
    marcas.marcar(1);

    // 3. Validate and parse ELF
    let mut info = match crate::elf::elf_load_raw(fuente.cabecera()) {
        Ok(i) => i,
        Err(e) => { serial::write_str("[EXEC] "); serial::write_str(e); serial::write_str("\n"); return SyscallResult(-8i64 as u64, 0); }
    };

    // 4. Create new address space
    marcas.marcar(2);
    let new_cr3 = match paging::new_address_space() {
        Some(c) => c,
        None => { serial::write_str("[EXEC] OOM: new_address_space\n"); return SyscallResult(-12i64 as u64, 0); }
    };
    marcas.marcar(3);

    let mut candidato = ExecCandidato { cr3: new_cr3, pila: 0 };

    // 5. Load ELF segments into new CR3
    if let Err(e) = crate::elf::load_segments_fuente(new_cr3, &mut fuente, info.load_bias) {
        serial::write_str("[EXEC] segment load failed: ");
        serial::write_str(e);
        serial::write_str("\n");
        return SyscallResult(-12i64 as u64, 0);
    }
    // [CICLO 50 / T1b] PT_INTERP: el RIP inicial es la entrada del cargador
    // dinámico; AT_ENTRY sigue siendo la entrada del programa.
    marcas.marcar(4);
    let rip_inicial = match crate::elf::cargar_interprete(new_cr3, &mut info) {
        Some(r) => r,
        None => { // ENOENT: liberar la imagen ya cargada en new_cr3 (ventana baja + tablas)
            return SyscallResult(-2i64 as u64, 0);
        }
    };

    // 6. Copy argv/envp from old userspace (limit to prevent stack overflow)
    // [T-004] 1024 argumentos y 1024 variables (collect2/ld reciben cientos);
    // sus punteros (≤16 KiB) siempre caben en la pila inicial porque las
    // cadenas largas se desvían a la pila extendida (ver Phase 1).
    marcas.marcar(5);
    const MAX_ARGV: usize = 1024;
    const MAX_ENVP: usize = 1024;
    let mut argv_strs = copy_user_str_array(argv);
    let mut envp_strs = copy_user_str_array(envp);
    // [HITO2] Reescritura de argv para shebang (ver cadena_interp arriba).
    if !cadena_interp.is_empty() {
        let mut nuevo: alloc::vec::Vec<alloc::vec::Vec<u8>> = alloc::vec::Vec::new();
        nuevo.push(cadena_interp[cadena_interp.len() - 1].0.clone());
        for i in (0..cadena_interp.len()).rev() {
            if let Some(opt) = &cadena_interp[i].1 { nuevo.push(opt.clone()); }
            if i > 0 { nuevo.push(cadena_interp[i - 1].0.clone()); }
            else { nuevo.push(ruta_script.clone()); }
        }
        for a in argv_strs.iter().skip(1) { nuevo.push(a.clone()); }
        argv_strs = nuevo;
    }
    argv_strs.truncate(MAX_ARGV);
    envp_strs.truncate(MAX_ENVP);

    let mut pila_ocupada = false;
    paging::for_each_user_page(new_cr3, process::USER_STACK_TOP - process::USER_STACK_SIZE,
        process::USER_STACK_TOP, &mut |_, _, _| { pila_ocupada = true; });
    if pila_ocupada { return SyscallResult(-8i64 as u64, 0); }
    marcas.marcar(6);

    // 7. Allocate and set up new user stack
    let us_size = crate::process::USER_STACK_SIZE;
    let us_layout = match core::alloc::Layout::from_size_align(us_size, crate::mem::paging::PAGE_SIZE) {
        Ok(layout) => layout,
        Err(_) => {
            serial::write_str("[EXEC] CRITICAL: invalid Layout for user stack\n");
            return SyscallResult(-12i64 as u64, 0);
        }
    };
    let _ = us_layout;
    let us_base = match paging::asignar_marcos_usuario_contiguos(us_size / crate::mem::paging::PAGE_SIZE) { // [Fase B.4]
        Some(b) => b,
        None => {
            serial::write_str("[EXEC] OOM: user stack\n");
            return SyscallResult(-12i64 as u64, 0);
        }
    };
    candidato.pila = us_base;
    let us_vaddr = crate::process::USER_STACK_TOP - us_size;

    // Map user stack in new CR3
    for i in 0..(us_size / crate::mem::paging::PAGE_SIZE) {
        if paging::map_page_user(new_cr3, us_vaddr + i * crate::mem::paging::PAGE_SIZE, us_base + i * crate::mem::paging::PAGE_SIZE).is_err() {
            serial::write_str("[EXEC] stack map failed\n");
            return SyscallResult(-12i64 as u64, 0);
        }
    }

    // Build user stack in kernel heap
    // SAFETY: `us_base` es el alias de núcleo de `us_size` bytes de marcos contiguos recién
    // asignados; solo los ve la tabla nueva (`new_cr3`), que aún no está cargada en ninguna CPU.
    let stack_slice = unsafe { core::slice::from_raw_parts_mut(us_base as *mut u8, us_size) };
    let mut sp = us_size;

    macro_rules! push_u64 {
        ($val:expr) => {{
            let bytes = $val.to_le_bytes();
            sp = sp.wrapping_sub(8);
            stack_slice[sp..sp + 8].copy_from_slice(&bytes);
        }};
    }
    
    // ── Phase 1: Place all strings ──
    // [T-004] Si las cadenas no caben con holgura en los 64 KiB iniciales (Linux
    // admite hasta 2 MiB de argumentos), van a páginas de la pila extendida
    // justo debajo, mapeadas una a una (las libera `free_user_pages_dispersos`
    // en exit/execve y las copia `fork` como el resto de la pila extendida).
    const ARG_MAX_TOTAL: usize = 512 * 1024;
    let mut total_cadenas: usize = 0;
    for s in envp_strs.iter().chain(argv_strs.iter()) { total_cadenas += s.len() + 1; }
    if total_cadenas > ARG_MAX_TOTAL {
        return SyscallResult(-7i64 as u64, 0); // E2BIG
    }
    let mut ext_paginas: alloc::vec::Vec<usize> = alloc::vec::Vec::new(); // marcos, de arriba abajo
    let mut ext_sp: usize = 0; // bytes ocupados bajo us_vaddr
    let usar_ext = total_cadenas + 24 * 1024 > us_size;
    if usar_ext {
        let np = (total_cadenas + paging::PAGE_SIZE - 1) / paging::PAGE_SIZE;
        for i in 0..np {
            let v = us_vaddr - (i + 1) * paging::PAGE_SIZE;
            let Some(m) = paging::asignar_marco_usuario() else {
                serial::write_str("[EXEC] OOM: paginas de argumentos\n");
                return SyscallResult(-12i64 as u64, 0);
            };
            // [T-224] Sin borrarlo aquí: `asignar_marco_usuario` ya lo entrega a cero.
            if paging::map_page(new_cr3, v, m, paging::PRESENT | paging::WRITABLE | paging::USER | paging::NO_EXECUTE).is_err() {
                serial::write_str("[EXEC] mapeo de paginas de argumentos fallo\n");
                paging::liberar_marco_usuario(m); // not installed: guard cannot see it
                return SyscallResult(-12i64 as u64, 0);
            }
            ext_paginas.push(m);
        }
    }
    // Escribe `s` + NUL y devuelve su dirección virtual (en la pila inicial o en la extendida).
    let mut colocar = |s: &[u8], sp: &mut usize| -> Option<u64> {
        let total_len = s.len() + 1;
        if usar_ext {
            ext_sp += total_len;
            let va = us_vaddr - ext_sp;
            for (i, &b) in s.iter().enumerate() {
                let off = ext_sp - i; // distancia desde us_vaddr del byte i
                let pag = (off - 1) / paging::PAGE_SIZE;
                let dentro = paging::PAGE_SIZE - 1 - ((off - 1) % paging::PAGE_SIZE);
                // SAFETY: `ext_paginas[pag]` es el alias de núcleo de una página recién asignada que solo
                // mapea `new_cr3` (aún sin cargar); el índice está acotado por el `Vec` y `dentro` < PAGE_SIZE.
                unsafe { *((ext_paginas[pag] + dentro) as *mut u8) = b; }
            }
            Some(va as u64)
        } else {
            if total_len > *sp { return None; }
            *sp = sp.wrapping_sub(total_len);
            stack_slice[*sp..*sp + s.len()].copy_from_slice(s);
            stack_slice[*sp + s.len()] = 0;
            Some((us_vaddr + *sp) as u64)
        }
    };
    // Envp strings (preserve order)
    let mut envp_str_addrs: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
    for s in &envp_strs {
        match colocar(s, &mut sp) { Some(va) => envp_str_addrs.push(va), None => break }
    }
    
    // Argv strings (preserve order)
    let mut argv_str_addrs: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
    for s in &argv_strs {
        match colocar(s, &mut sp) { Some(va) => argv_str_addrs.push(va), None => break }
    }
    
    // [CICLO 49 / T1] 16 bytes para AT_RANDOM (musl/glibc los leen en el arranque)
    sp = sp.wrapping_sub(16);
    for i in 0..16 {
        stack_slice[sp + i] = (crate::time::pit::ticks() as u8).wrapping_mul(29).wrapping_add(i as u8).wrapping_mul(53) ^ 0x5A;
    }
    let random_va = (us_vaddr + sp) as u64;

    // [T-004] Base alineada a 16: la paridad de palabras de abajo sólo garantiza
    // RSP % 16 == 0 en la entrada si se parte de 16 (glibc hace `movaps` sobre la pila
    // y un RSP a 8 mod 16 acababa en #GP dentro de ld-linux).
    sp &= !15;

    // ── [CICLO 49 / T1] Vector auxiliar (auxv) ──
    // execve no empujaba NINGÚN auxv: los programas de Portix (crt0 propio) no
    // lo necesitan, pero musl/glibc leen auxv justo después del NULL de envp
    // (AT_PHDR para TLS, AT_RANDOM para el canario, AT_PAGESZ...). Sin él,
    // `busybox sh -c cmd` leía basura hasta el tope de la pila y moría con
    // #PF en 0x7F0000000000. Mismo contenido que la ruta de creación inicial.
    use crate::process::types::{AT_NULL, AT_PHDR, AT_PHENT, AT_PHNUM, AT_PAGESZ, AT_BASE, AT_FLAGS, AT_ENTRY, AT_UID, AT_EUID, AT_GID, AT_EGID, AT_SECURE, AT_RANDOM, AT_EXECFN, AT_CLKTCK, AT_SYSINFO_EHDR};
    let execfn_va = argv_str_addrs.first().copied().unwrap_or(0);
    let auxv_pairs: [(u64, u64); 17] = [
        // [2.2.0] vDSO: clock_gettime/gettimeofday/time sin syscall (0 = sin vDSO).
        (AT_SYSINFO_EHDR, crate::time::vdso::auxv_value()),
        (AT_PHDR, info.auxv.phdr),
        (AT_PHENT, info.auxv.phent),
        (AT_PHNUM, info.auxv.phnum),
        (AT_PAGESZ, 4096),
        (AT_BASE, info.auxv.base),
        (AT_FLAGS, 0),
        (AT_ENTRY, info.entry),
        (AT_UID, 0), (AT_EUID, 0), (AT_GID, 0), (AT_EGID, 0),
        (AT_SECURE, 0),
        (AT_CLKTCK, 100),
        (AT_RANDOM, random_va),
        (AT_EXECFN, execfn_va),
        (AT_NULL, 0),
    ];
    // Alineación a 16 bytes del RSP final: argc + argv + NULL + envp + NULL + auxv*2
    let palabras = 1 + argv_str_addrs.len() + 1 + envp_str_addrs.len() + 1 + auxv_pairs.len() * 2;
    if palabras % 2 != 0 { push_u64!(0u64); }
    for &(tag, val) in auxv_pairs.iter().rev() {
        push_u64!(val);
        push_u64!(tag);
    }
    
    // ── Phase 2: Push envp pointers (NULL terminated) ──
    // Push NULL first (highest address), then envp[n-1]..envp[0] so that
    // envp[0] ends up at the lowest address (where crt0.s expects it).
    push_u64!(0u64); // envp NULL terminator
    for addr in envp_str_addrs.iter().rev() {
        push_u64!(*addr);
    }
    
    // ── Phase 3: Push argv pointers (NULL terminated) ──
    push_u64!(0u64); // argv NULL terminator
    for addr in argv_str_addrs.iter().rev() {
        push_u64!(*addr);
    }
    
    // ── Phase 4: Push argc ──
    let argc = argv_strs.len() as u64;
    push_u64!(argc);
    
    let user_rsp = (us_vaddr + sp) as u64;
    marcas.marcar(7);

    // [T-017] `execve` desde un hilo secundario: el llamador se convierte en
    // el líder (PID del proceso) y los demás hilos mueren antes de tocar nada.
    let era_hilo = match process::execve_desde_hilo(exec_transaccion.token()) {
        Ok(h) => h,
        Err(e) => {
            return SyscallResult(e as u64, 0);
        }
    };

    // 8. Free old address space and user stack
    let proc = match process::current_process() {
        Some(p) => p,
        None => { serial::write_str("[EXEC] no current process\n"); return SyscallResult(-3i64 as u64, 0); }
    };
    // [2.2.0] Como `futex_exec_release` de Linux: la lista robusta se recorre con
    // la imagen vieja aún cargada y se olvida.
    robusta::al_morir(proc);
    // [2.2.0] La imagen vieja se va: sus `MAP_SHARED` de fichero se escriben de
    // vuelta y se olvidan (como en `exit`).
    cerrar_shared_mmaps(process::proceso_memoria().map_or(proc.pid, |l| l.pid), proc.cr3);

    let old_cr3 = proc.cr3;
    let old_us_phys = proc.user_stack_phys;
    // [FRENTE C-4] Extension real del monticulo y de la zona mmap de la imagen
    // que se abandona: hay que devolver esos marcos al salir de ella.
    let old_end_break = proc.program_break_end.max(proc.program_break);
    let old_mmap_end = proc.mmap_base;
    let old_image_end = proc.image_end; // [Fase B.4] ventana baja libre de la imagen vieja

    // [T-005b, defecto 33] execve(2), ABI Linux: sólo se cierran los descriptores
    // con FD_CLOEXEC; los demás sobreviven a la nueva imagen. Antes se descartaban
    // TODOS los fd >= 3 sin pasar por `fd_close`: una tubería heredada por el hijo
    // (fork + dup2 + exec, como hace `Command::output()` de la std de Rust) no
    // restaba nunca su escritor, y el `poll` del padre esperando EOF de gcc no
    // veía POLLHUP: rustc se quedaba dormido en `poll` para siempre tras enlazar.
    for i in 0..process::MAX_FDS {
        let cerrar = match process::tabla_fds(proc)[i] { Some(ref e) => (e.flags & 1) != 0, None => false };
        if cerrar { process::fd_close(proc, i); }
    }

    // [HITO2] POSIX: execve restablece a SIG_DFL los manejadores CAPTURADOS
    // (los ignorados SIG_IGN y la mascara de bloqueo se conservan). Sin esto
    // un hijo heredaba el handler SIGCHLD del padre (p. ej. busybox sh) en
    // una direccion de la imagen vieja y el padre moria con #PF al salir el hijo.
    for i in 0..65 {
        if proc.sig_actions[i] > process::signals::SIG_IGN {
            proc.sig_actions[i] = process::signals::SIG_DFL;
            proc.sig_flags[i] = 0;
            proc.sig_restorers[i] = 0;
        }
    }
    // [2.2.0] POSIX: execve borra los temporizadores de timer_create.
    process::temporizadores::borrar_todos(proc);
    proc.sueno_fin = 0;
    proc.sueno_reinicio = false;
    proc.sys_rebobinada = false;
    proc.eintr_restart_rip = 0;

    // Update process struct
    candidato.cr3 = 0; // transfer ownership immediately before publication
    proc.cr3 = new_cr3;
    proc.user_rip = rip_inicial;
    proc.user_rsp = user_rsp;
    proc.user_stack_phys = us_base;
    proc.program_break = process::PROGRAM_BREAK_BASE;
    proc.program_break_end = process::PROGRAM_BREAK_BASE;
    proc.mmap_base = process::MMAP_BASE;
    proc.image_end = info.total_size as usize;

    // Update name
    let name_bytes = path_buf[..actual_len.min(31)].to_vec(); // already have path in buffer
    proc.name_len = actual_len.min(31);
    proc.name[..proc.name_len].copy_from_slice(&name_bytes);
    {
        let ruta = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");
        proc.set_exe_path(ruta);
    }

    // [CICLO v6.x] La imagen cambió: se publica la tabla de símbolos del NUEVO
    // ejecutable para este PID, de modo que un depurador enganchado reciba la
    // parada de execve con los símbolos ya disponibles (y el profiler deje de
    // atribuir muestras a la imagen anterior).
    let pid_actual = proc.pid;
    marcas.marcar(8);
    if let Some(d) = fuente.imagen() { crate::system::symbols::register_for_pid_con_huella(pid_actual, d, info.load_bias, fuente.huella()); }
    marcas.marcar(9);

    // Conservar todos los recursos antiguos hasta conmutar y confirmar
    // quiescencia remota. La desigualdad con CR3 local no basta.
    let mut old_cr3_pendiente = old_cr3;

    // The caller's kernel stack survives identity transfer; its entire frame
    // was validated before preparation/retirement. No fallible frame check
    // after publication of proc.cr3 or closure of CLOEXEC descriptors.

    // 10. Modify IRET frame on current kernel stack:
    //     PUSH_REGS guarda 256 B de XMM + 15 GPR = 376 B, y encima vienen los
    //     cinco qwords que empuja el CPU: [RIP][CS][RFLAGS][RSP][SS]. Por eso el
    //     frame vivo está en `kernel_stack_top - KERNEL_FRAME_SIZE` y sus
    //     offsets son los de `process::signals` (+376 … +408).
    //     [BUGFIX v6.x] Antes se escribían offsets de un layout antiguo (+120),
    //     que caían en el área de XMM: el reemplazo de imagen sólo funcionaba
    //     cuando el kernel relanzaba el proceso por otra vía, y un `execve`
    //     dentro de un `fork` reanudaba en el contexto equivocado.
    // SAFETY: `current_rsp` es el marco guardado de este proceso en su pila del núcleo:
    // KERNEL_FRAME_SIZE bytes vivos, validados antes de preparar la imagen (ver arriba); todos
    // los offsets usados son < KERNEL_FRAME_SIZE y múltiplos de 8. `write_unaligned`: el stub
    // no promete alineamiento.
    unsafe {
        use crate::process::signals::{FRAME_RIP, FRAME_RSP, FRAME_CS, FRAME_SS, FRAME_RFLAGS};
        let base = current_rsp as *mut u64;
        core::ptr::write_unaligned(base.add(FRAME_RIP / 8), rip_inicial);
        core::ptr::write_unaligned(base.add(FRAME_RSP / 8), user_rsp);
        core::ptr::write_unaligned(base.add(FRAME_CS / 8), 0x23u64);    // USER_CS | 3
        core::ptr::write_unaligned(base.add(FRAME_SS / 8), 0x1Bu64);    // USER_DS | 3
        core::ptr::write_unaligned(base.add(FRAME_RFLAGS / 8), 0x202u64); // IF=1
        // [T-004] ABI de entrada: GPR a cero. RDX en particular es `rtld_fini`
        // para glibc; aquí llevaba el puntero `envp` del execve antiguo y glibc
        // lo registraba con atexit (salto a basura al terminar el programa).
        // RAX lo fija el valor de retorno; RCX/R11 los usa la puerta de retorno.
        use crate::process::signals::{FRAME_RDX, FRAME_RSI, FRAME_RDI, FRAME_R8, FRAME_R9, FRAME_R10};
        for off in [FRAME_RDX, FRAME_RSI, FRAME_RDI, FRAME_R8, FRAME_R9, FRAME_R10, 328, 336, 344, 352, 360, 368] {
            core::ptr::write_unaligned(base.add(off / 8), 0u64); // rbx rbp r12 r13 r14 r15 en +328..+368
        }
    }

    // 10. Switch to new CR3
    let current_cr3 = paging::read_cr3();
    if new_cr3 != current_cr3 {
        paging::write_cr3(new_cr3);
    }
    // [T-017] Los hilos terminados en otras CPUs pueden estar aún saliendo
    // sobre el CR3 antiguo: no se libera mientras alguna lo tenga cargado.
    #[cfg(portix_tlb_fault_test)]
    let retiro_forzado = T033_RETIRE_TIMEOUT.swap(false, core::sync::atomic::Ordering::SeqCst);
    #[cfg(not(portix_tlb_fault_test))]
    let retiro_forzado = false;
    if old_cr3_pendiente != 0 && (retiro_forzado || crate::arch::percpu::cr3_en_otra_cpu(old_cr3_pendiente)) {
        // Preserve the caller's IF, as in exit and esperar_sin_cgn. The
        // temporary IRQ window must not leak into old-mm reclamation.
        let rf: u64;
        // SAFETY: `pushfq; pop` lee RFLAGS por la pila (equilibrada); no cambia nada.
        unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rf, options(nomem, preserves_flags)); }
        let d_cgn = crate::arch::bkl::soltar_todo();
        let t0 = crate::time::pit::ticks();
        // SAFETY: ring 0 sin cerrojos (`soltar_todo` arriba): abrir IF solo deja entrar
        // interrupciones; abajo se restaura el IF de `rf`.
        unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
        while (retiro_forzado || crate::arch::percpu::cr3_en_otra_cpu(old_cr3_pendiente)) && crate::time::pit::ticks().wrapping_sub(t0) < 200 {
            core::hint::spin_loop();
        }
        // SAFETY: restaura IF=0, como estaba en `rf`.
        if rf & (1 << 9) == 0 { unsafe { core::arch::asm!("cli", options(nomem, nostack)); } }
        crate::arch::bkl::retomar(d_cgn);
        #[cfg(portix_tlb_fault_test)]
        if retiro_forzado {
            let despues: u64;
            // SAFETY: `pushfq; pop` lee RFLAGS por la pila (equilibrada); no cambia nada.
            unsafe { core::arch::asm!("pushfq; pop {}", out(reg) despues, options(nomem, preserves_flags)); }
            assert_eq!(rf & 0x200, despues & 0x200, "exec retirement leaked IF");
            assert!(crate::arch::bkl::soy_dueno(), "exec retirement lost BKL");
            serial::write_str(if rf & 0x200 == 0 {
                "[T033-RETIRE-IF] before=0 after=0 bkl=1\n"
            } else {
                "[T033-RETIRE-IF] before=1 after=1 bkl=1\n"
            });
        }
        if retiro_forzado || crate::arch::percpu::cr3_en_otra_cpu(old_cr3_pendiente) {
            #[cfg(portix_tlb_fault_test)]
            if retiro_forzado { serial::write_str("[T033-RETIRE-TIMEOUT] old_mm_and_stack_retained\n"); }
            serial::write_str("[T-017] execve: otra CPU sigue sobre el CR3 antiguo tras 2 s; tablas huerfanas\n");
            old_cr3_pendiente = 0;
        }
    }
    // [FRENTE C-4] Ya sobre el espacio nuevo (la pila de kernel y el ELF en
    // memoria viven en el monticulo del nucleo, mapeado en todos los espacios),
    // se devuelve el espacio de direcciones anterior: marcos del monticulo,
    // de mmap, referencias COW de la imagen y tablas privadas.
    marcas.marcar(10);
    if old_cr3_pendiente != 0 && old_cr3_pendiente != new_cr3 {
        // [2.2.0] `ru_maxrss` sobrevive a execve (Linux lo guarda en el grupo):
        // último muestreo de la imagen vieja antes de devolverla.
        process::muestrear_rss_actual(old_cr3_pendiente);
        if old_us_phys != 0 {
            paging::liberar_marcos_usuario_contiguos(old_us_phys, us_size / crate::mem::paging::PAGE_SIZE);
        }
        if old_end_break > process::PROGRAM_BREAK_BASE {
            paging::free_user_heap_pages(old_cr3_pendiente, process::PROGRAM_BREAK_BASE, old_end_break);
        }
        if old_mmap_end > process::MMAP_BASE {
            paging::free_user_heap_pages(old_cr3_pendiente, process::MMAP_BASE, old_mmap_end);
        }
        { let (lo, hi) = process::ventana_baja_libre(old_image_end); paging::free_user_pages_dispersos(old_cr3_pendiente, lo, hi); } // [Fase B.4]
        { let (lo, hi) = process::pila_extendida(); paging::free_user_pages_dispersos(old_cr3_pendiente, lo, hi); } // [T-004]
        paging::free_address_space(old_cr3_pendiente);
    }
    marcas.marcar(11);
    marcas.publicar(pid_actual);

    // [CICLO v6.x] Parada de `execve`: un proceso trazado se detiene justo
    // después de cargar la imagen nueva y antes de ejecutar su primera
    // instrucción, para que el trazador pueda inspeccionar el punto de entrada
    // e instalar puntos de parada simbólicos (misma semántica que Linux).
    // Publication and old-mm retirement are complete. Release explicitly before
    // ptrace waits or the AP's noreturn idle handoff (which do not unwind Rust).
    drop(exec_transaccion);
    // Imagen nueva: estado x87/SSE/AVX inicial (FCW 0x037F, MXCSR 0x1F80), como Linux.
    // SAFETY: `proc` es el proceso en curso de esta CPU (`current_process`), que es lo que
    // pide `fpu::reiniciar_actual`: restaura el estado FPU inicial en los registros de esta CPU.
    unsafe { crate::arch::fpu::reiniciar_actual(proc as *mut _); }
    if proc.ptrace_traced {
        crate::process::stop_for_tracer(proc.pid, crate::process::signals::SIGTRAP as u8, rip_inicial);
        crate::drivers::serial::write_str("[EXEC-STOP] PID=");
        crate::drivers::serial::write_usize(proc.pid as usize);
        crate::drivers::serial::write_str(" detenido en el punto de entrada tras execve\n");
        // [85ª, defecto 22] En un AP sin nadie listo `switch_away` devolvía 0 y el
        // hijo arrancaba sin esperar al trazador (el breakpoint llegaba tarde).
        let next = crate::process::esperar_mientras_detenido();
        return SyscallResult(0, next);
    }

    if serial::trace_enabled() {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] EXECVE done: entry=");
            serial::write_hex(rip_inicial as usize);
            serial::write_str(" rsp=");
            serial::write_hex(user_rsp as usize);
            serial::write_str(" argc=");
            serial::write_usize(argc as usize);
            serial::write_str("\n");
        }
    }

    // [T-017] Regla E3d: la continuación de consola (`ring3_ret_addr`) nunca
    // vive en un AP. Si el hilo que hizo `execve` corría en un AP y heredó la
    // del líder, este AP abandona el contexto (frame ya preparado, `Ready`,
    // afinidad al BSP) y es el BSP quien lo reanuda con `iretq` al programa nuevo.
    if era_hilo && proc.ring3_ret_addr != 0 && !crate::arch::smp::is_bsp() {
        serial::write_str("[T-017] lider nuevo con continuacion de consola en un AP: lo reanuda el BSP\n");
        proc.affinity_mask = 1;
        proc.kernel_rsp = current_rsp;
        proc.ticks_used = 0;
        proc.fs_base = 0;
        proc.state = process::ProcessState::Ready;
        crate::arch::smp::ap_ir_a_ocioso();
    }

    // Return (0, 0): no context switch, but modified IRET frame redirects to new program
    SyscallResult(0, 0)
}

// ── SYS_SEND ───────────────────────────────────────────────────────────────

fn sys_send(dst_pid: u64, msg_type: u64, data_ptr: u64, data_len: u64) -> i64 {
    let src_pid = match process::current_process() {
        Some(p) => p.pid,
        None => return -3,
    };
    // [T-173, RFC-0025] La regla de kill: sin root, solo a procesos propios
    // (EPERM y no se encola nada). Antes cualquiera encolaba a cualquiera.
    if let Err(e) = crate::process::signals::comprobar_envio_ipc(dst_pid) {
        return e;
    }

    let len = (data_len as usize).min(crate::ipc::IPC_DATA_SIZE);
    let mut kbuf = [0u8; crate::ipc::IPC_DATA_SIZE];
    if len > 0 {
        if paging::copy_from_user(&mut kbuf[..len], data_ptr as usize, len).is_err() {
            return -14;
        }
    }

    crate::ipc::send(src_pid, dst_pid, msg_type, &kbuf[..len])
}

// ── SYS_RECV ───────────────────────────────────────────────────────────────

fn sys_recv(buf: usize, len: usize, options: u32, current_rsp: u64) -> (i64, u64) {
    if !verify_user_buffer(buf, len) {
        serial::write_str("[SYSCALL] sys_recv: invalid user buffer\n");
        return (-14, 0);
    }
    let pid = match process::current_process() {
        Some(p) => p.pid,
        None => {
            serial::write_str("[SYSCALL] sys_recv: no current process\n");
            return (-3, 0);
        }
    };

    let mut kbuf = [0u8; 64];
    let res = crate::ipc::recv(pid, &mut kbuf);
    match res {
        0 => {
            let copy_len = len.min(64);
            if paging::copy_to_user(buf, &kbuf[..copy_len]).is_err() {
                return (-14, 0);
            }
            (copy_len as i64, 0)
        }
        1 => {
            // IPC_NOWAIT (bit 0 = 1): return 0 immediately without blocking
            if (options & 1) != 0 {
                return (0, 0);
            }
            // [T-190, RFC-0025] Con una señal entregable pendiente no se duerme:
            // vuelve sin mensaje (0) y la señal se entrega al salir (SIGKILL lo
            // termina; un manejador corre). Es lo que ve un receptor al que una
            // señal despertó y que vuelve a llamar antes del siguiente tick.
            if process::signals::senal_interrumpe() {
                return (0, 0);
            }
            if let Some(proc) = process::current_process() {
                proc.state = process::ProcessState::Blocked;
                proc.sleep_until = 0;
                proc.espera_interrumpible = crate::process::ESPERA_SENAL; // [T-190] una señal lo despierta
            }
            // [T-186] El tick de otra CPU puede haber entregado un aviso de
            // IRQ entre el `recv` de arriba y el `Blocked` (sin despertar a
            // nadie, porque aún no estaba bloqueado): se mira otra vez.
            if crate::ipc::recv(pid, &mut kbuf) == 0 {
                if let Some(proc) = process::current_process() {
                    proc.state = process::ProcessState::Running;
                    proc.espera_interrumpible = crate::process::ESPERA_NO;
                }
                let copy_len = len.min(64);
                if paging::copy_to_user(buf, &kbuf[..copy_len]).is_err() {
                    return (-14, 0);
                }
                return (copy_len as i64, 0);
            }
            let cs = saved_cs_from_rsp(current_rsp);
            let owner_cr3 = paging::read_cr3();
            let new_rsp = process::schedule_desde_syscall(current_rsp, cs);
            if new_rsp != 0 {
                // [T-190] Al despertar se REPITE la llamada (como `waitpid`): con
                // el mensaje ya en el buzón lo devuelve; con una señal, la
                // comprobación de arriba vuelve sin mensaje y la señal se entrega
                // antes de que el programa vea el retorno. Antes volvía 0 al
                // despertar y la señal esperaba al siguiente tick.
                let restart = rewind_syscall_entry(current_rsp, owner_cr3);
                return (if restart { SYSCALL_RESTART } else { 0 }, new_rsp);
            }
            resume_current_running();
            (0, 0)
        }
        _ => (-22, 0),
    }
}

// ── SYS_REG_IRQ ────────────────────────────────────────────────────────────

// [T-057, RFC-0004] Las llamadas nativas que tocan el hardware (REG_IRQ, IOPORT, IOREAD,
// IOWRITE y MMAP_DEVICE) son solo para root: antes no miraban quién llamaba y, como la ABI
// se elige por instrucción, cualquier binario de Linux podía usarlas por `int 0x80` (leer
// el disco en crudo, reprogramar el PCI, desviar el teclado con REG_IRQ). Es la opción (a)
// de RFC-0004, transitoria: el diseño final (T-139) es una concesión explícita por proceso
// y dispositivo que ni root tiene sin ella. Falla cerrado: sin proceso actual, no.
// Cada llamada lo comprueba (no solo IOPORT): un proceso que registró un puerto como root
// y luego bajó con setuid no puede seguir usándolo.
fn puede_tocar_hardware() -> bool {
    process::current_process().map(|p| p.euid == 0).unwrap_or(false)
}

fn sys_reg_irq(irq: u64, pid: u64) -> i64 {
    if !puede_tocar_hardware() { return -1; } // -EPERM
    crate::ipc::register_irq(irq as usize, pid)
}

// ── SYS_IOPORT ───────────────────────────────────────────────────────────

/// Ports that DRIVERS are allowed to register (whitelist).
/// Sensitive kernel ports (PIC 0x20/0xA0, PIT 0x40, CMOS 0x70) are DENIED.
const DENY_PORTS: &[u16] = &[0x20, 0x21, 0xA0, 0xA1, 0x40, 0x43, 0x70, 0x71];

fn sys_ioport(port: u16, enable: u8) -> i64 {
    if !puede_tocar_hardware() { return -1; } // -EPERM (T-057)
    if DENY_PORTS.contains(&port) {
        serial::write_str("[IOPORT] DENIED port ");
        serial::write_hex(port as usize);
        serial::write_str("\n");
        return -1; // -EPERM
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    if enable != 0 {
        if proc.registered_port_count >= 16 {
            return -12;
        }
        for i in 0..proc.registered_port_count {
            if proc.registered_ports[i] == port {
                return 0; // already registered
            }
        }
        proc.registered_ports[proc.registered_port_count] = port;
        proc.registered_port_count += 1;
    } else {
        for i in 0..proc.registered_port_count {
            if proc.registered_ports[i] == port {
                proc.registered_ports[i] = proc.registered_ports[proc.registered_port_count - 1];
                proc.registered_port_count -= 1;
                break;
            }
        }
    }
    serial::write_str("[IOPORT] PID ");
    serial::write_usize(proc.pid as usize);
    serial::write_str(" port ");
    serial::write_hex(port as usize);
    serial::write_str(" enable=");
    serial::write_usize(enable as usize);
    serial::write_str("\n");
    0
}

fn port_is_registered(port: u16) -> bool {
    match process::current_process() {
        Some(proc) => {
            for i in 0..proc.registered_port_count {
                if proc.registered_ports[i] == port {
                    return true;
                }
            }
            false
        }
        None => false,
    }
}

// ── SYS_IOREAD ───────────────────────────────────────────────────────────

fn sys_ioread(port: u16) -> i64 {
    if !puede_tocar_hardware() || !port_is_registered(port) {
        serial::write_str("[IOREAD] DENIED port ");
        serial::write_hex(port as usize);
        serial::write_str("\n");
        return -1; // -EPERM
    }
    let val: u8;
    // SAFETY: `in` de un puerto que el proceso tiene registrado y con permiso de hardware
    // (comprobado arriba); no toca memoria de Rust.
    unsafe {
        core::arch::asm!("in al, dx", out("al") val, in("dx") port, options(nostack, nomem));
    }
    serial::write_str("[IOREAD] port ");
    serial::write_hex(port as usize);
    serial::write_str(" -> ");
    serial::write_hex(val as usize);
    serial::write_str("\n");
    val as i64
}

// ── SYS_IOWRITE ──────────────────────────────────────────────────────────

fn sys_iowrite(port: u16, value: u8) -> i64 {
    if !puede_tocar_hardware() || !port_is_registered(port) {
        serial::write_str("[IOWRITE] DENIED port ");
        serial::write_hex(port as usize);
        serial::write_str("\n");
        return -1; // -EPERM
    }
    // SAFETY: `out` a un puerto que el proceso tiene registrado y con permiso de hardware
    // (comprobado arriba); no toca memoria de Rust.
    unsafe {
        core::arch::asm!("out dx, al", in("dx") port, in("al") value, options(nostack, nomem));
    }
    serial::write_str("[IOWRITE] port ");
    serial::write_hex(port as usize);
    serial::write_str(" <- ");
    serial::write_hex(value as usize);
    serial::write_str("\n");
    0
}

// ── SYS_MMAP_DEVICE ─────────────────────────────────────────────────────

fn sys_mmap_device(phys: usize, size: usize) -> i64 {
    if !puede_tocar_hardware() { return -1; } // -EPERM (T-057)
    if phys == 0 || size == 0 || size > 0x100_0000 {
        serial::write_str("[MMAP_DEV] invalid params\n");
        return -22;
    }
    // Only allow device memory regions:
    //   - VGA: 0xA0000-0xBFFFF
    //   - Framebuffer/PCI MMIO: >= 0xE000_0000
    //   - Also allow framebuffer at 0xFD00_0000 (QEMU stdvga)
    let allow = (phys >= 0xA0000 && phys < 0xC0000)
             || (phys >= 0xE000_0000)
             || (phys >= 0xFC00_0000 && phys < 0xFE00_0000);
    if !allow {
        serial::write_str("[MMAP_DEV] DENIED phys ");
        serial::write_hex(phys);
        serial::write_str(" (not device region)\n");
        return -22;
    }

    let cr3 = match process::current_process() {
        Some(p) => p.cr3,
        None => return -3,
    };

    let pages = (size + paging::PAGE_SIZE - 1) / paging::PAGE_SIZE;
    let vaddr = 0x4000_0000_0000usize; // fixed device mapping region

    for i in 0..pages {
        let vaddr_i = vaddr + i * paging::PAGE_SIZE;
        let paddr_i = (phys + i * paging::PAGE_SIZE) as u64;
        if paging::map_page(cr3, vaddr_i, paddr_i as usize,
            paging::PRESENT | paging::WRITABLE | paging::USER | paging::ACCESSED).is_err() {
            serial::write_str("[MMAP_DEV] map failed\n");
            return -12;
        }
    }

    serial::write_str("[MMAP_DEV] phys ");
    serial::write_hex(phys);
    serial::write_str(" -> vaddr ");
    serial::write_hex(vaddr);
    serial::write_str(" pages=");
    serial::write_usize(pages);
    serial::write_str("\n");

    vaddr as i64
}

// ── Device file read (for /dev/kbd, /dev/sda) ─────────────────────────

fn sys_read_device(fd: i32, buf: usize, count: usize, info: &process::DeviceInfo) -> (i64, u64) {
    match info.dev_type {
        process::DeviceType::Null => (0, 0),
        process::DeviceType::Tty => sys_read_stdin(buf, count, 0, false),
        process::DeviceType::Zero => {
            // [2.2.0] Lo normal: el destino entero es válido y se pone a cero
            // validándolo una vez. Antes eran 32 validaciones (CR3 y recorrido
            // de la tabla) por cada 4 KiB: `read` de /dev/zero a ×3,5 de Linux.
            if paging::zero_user(buf, count).is_ok() {
                return (count as i64, 0);
            }
            // Destino parcialmente inválido: por trozos, devuelve lo copiado.
            let chunk = [0u8; 128];
            let mut total = 0;
            while total < count {
                let to_copy = (count - total).min(128);
                if paging::copy_to_user(buf + total, &chunk[..to_copy]).is_err() {
                    break;
                }
                total += to_copy;
            }
            (total as i64, 0)
        }
        process::DeviceType::Urandom => {
            let res = sys_getrandom(buf, count, 0);
            (res, 0)
        }
        process::DeviceType::Kbd => {
            // Read scancodes from the /dev/kbd ring buffer
            let mut copied = 0usize;
            let mut temp = [0u8; 64];
            while copied < count.min(64) {
                match kbd_buf_read() {
                    Some(b) => {
                        temp[copied] = b;
                        copied += 1;
                    }
                    None => break,
                }
            }
            if copied > 0 {
                if paging::copy_to_user(buf, &temp[..copied]).is_err() {
                    return (-14, 0);
                }
            }
            serial::write_str("[DEV] /dev/kbd read ");
            serial::write_usize(copied);
            serial::write_str(" scancodes\n");
            (copied as i64, 0)
        }
        process::DeviceType::Bloque(codigo) => {
            // [T-090] Lectura del nodo: sus sectores, desde su LBA, sin pasar
            // del final (EOF). Antes siempre el disco 0 desde el sector 0.
            let Some(nodo) = crate::drivers::storage::bloques::por_codigo(codigo) else { return (-6, 0) }; // -ENXIO
            crate::drivers::storage::vfs::volcar_pendientes(); // [2.2.0] leer lo ya escrito por ext2
            let pos = info.pos as u64;
            if pos >= nodo.bytes() || count == 0 { return (0, 0); }
            let count = (count as u64).min(nodo.bytes() - pos).min(64 * 1024) as usize;
            let offset = (pos % 512) as usize;
            let count_sectors = (offset + count + 511) / 512;
            let mut kbuf = alloc::vec![0u8; count_sectors * 512];
            let lba = nodo.lba + pos / 512;
            let ok = crate::drivers::storage::registry::with_device(nodo.dispositivo, |d| {
                d.map_or(false, |d| d.read_sectors(lba, count_sectors, &mut kbuf).is_ok())
            });
            if !ok { return (-5, 0); }
            let to_copy = count;
            if paging::copy_to_user(buf, &kbuf[offset..offset + to_copy]).is_err() {
                return (-14, 0);
            }
            if let Some(proc) = process::current_process() {
                if let Some(fde) = process::fd_get_mut(proc, fd as usize) {
                    if let process::FdType::Device(ref mut di) = fde.fd_type {
                        di.pos = di.pos.wrapping_add(to_copy as u32);
                    }
                }
            }
            if serial::trace_enabled() {
                serial::write_str("[DEV] /dev/");
                serial::write_str(&nodo.nombre);
                serial::write_str(" read LBA=");
                serial::write_usize(lba as usize);
                serial::write_str(" bytes=");
                serial::write_usize(to_copy);
                serial::write_str("\n");
            }
            (to_copy as i64, 0)
        }
        process::DeviceType::Dsp => {
            (0, 0)
        }
        process::DeviceType::Drm => (-22, 0),
    }
}

// ── POSIX Syscalls ────────────────────────────────────────────────────────

/// [CICLO 44] Resuelve una ruta de usuario contra el directorio de trabajo del
/// proceso: las rutas relativas (`Makefile`, `src/main.c`, `../x`) se
/// anteponen con `cwd` antes de normalizar. Hasta ahora el nucleo trataba
/// `Makefile` como `/Makefile`, y `chdir` solo servia para `getcwd`.
/// [T-004] Base para rutas relativas de las syscalls `*at` con `dirfd` real
/// (findutils/coreutils descienden con `openat(fd, "b")`, `newfstatat(fd, "b")`).
/// Hasta b187 TODAS las `*at` ignoraban `dirfd` y resolvían contra `cwd`:
/// `find /tmp/a` fallaba con ENOENT en el primer subdirectorio.
/// [T-224] Tras un `Spinlock` en vez de dos `static mut`: solo se escribe y se lee
/// con el cerrojo grande (los intentos sin él no lo miran: `bkl::intento_activo`),
/// así que el cerrojo propio nunca espera, y las lecturas dejan de ser `unsafe`.
struct DirfdBase {
    path: [u8; 256],
    len: usize,
}

static DIRFD_BASE: crate::arch::spinlock::Spinlock<DirfdBase> =
    crate::arch::spinlock::Spinlock::new(DirfdBase { path: [0; 256], len: 0 });

/// Copia de la base del `dirfd` activo, o `None` si no hay (o en un intento sin el
/// cerrojo grande, que siempre va con AT_FDCWD y no debe leer la de otra CPU).
fn dirfd_base() -> Option<alloc::string::String> {
    if crate::arch::bkl::intento_activo() { return None; }
    let base = DIRFD_BASE.lock();
    if base.len == 0 { return None; }
    Some(alloc::string::String::from(core::str::from_utf8(&base.path[..base.len]).unwrap_or("/")))
}

/// Ejecuta `f` resolviendo las rutas relativas contra el directorio de `dirfd`.
/// Devuelve `Err(errno)` si `dirfd` no es válido o no es un fichero de FS.
fn con_dirfd<R>(dirfd: i32, f: impl FnOnce() -> R) -> Result<R, i32> {
    if dirfd == AT_FDCWD { return Ok(f()); }
    if dirfd < 0 || dirfd as usize >= process::MAX_FDS { return Err(-9); }
    let Some(proc) = process::current_process() else { return Err(-9) };
    let (path, len) = match process::fd_get(proc, dirfd as usize) {
        Some(e) => match &e.fd_type {
            process::FdType::FsFile(info) => (info.path, info.path_len),
            _ => return Err(-20), // -ENOTDIR
        },
        None => return Err(-9),
    };
    let len = len.min(255);
    {
        let mut base = DIRFD_BASE.lock();
        base.path[..len].copy_from_slice(&path[..len]);
        base.len = len;
    }
    let r = f();
    DIRFD_BASE.lock().len = 0;
    Ok(r)
}

/// [2.2.0] ¿Es `buf[..len]` ya la ruta resuelta? Absoluta, normalizada y sin
/// chroot: `resolver_con_cwd` devolvería lo mismo (un dirfd o el cwd no
/// cuentan con una ruta absoluta), así que se usa tal cual, sin reservar.
fn path_is_final(buf: &[u8; 256], len: usize) -> bool {
    len > 0 && len < buf.len() && buf[0] == b'/'
        && core::str::from_utf8(&buf[..len]).map(crate::drivers::storage::vfs::is_normalized).unwrap_or(false)
        && !raiz::has_own_root()
}

fn resolver_con_cwd(raw: &str, buf: &mut [u8; 256]) -> usize {
    // [2.2.0] Con raíz propia (chroot) la ruta se compone en la vista del
    // proceso y se cuelga de su raíz; ver `raiz.rs`.
    if let Some(r) = raiz::raiz_actual() {
        let global = resolver_en_jaula(&r, raw);
        let nb = global.as_bytes();
        let n = nb.len().min(255);
        buf[..n].copy_from_slice(&nb[..n]);
        buf[n] = 0;
        return n;
    }
    let mut tmp = alloc::string::String::new();
    if !raw.starts_with('/') {
        // [2.2.0] `DIRFD_BASE` es global y lo protege el cerrojo grande: un
        // intento sin él (siempre con AT_FDCWD) no debe leer el de otra CPU.
        if let Some(base) = dirfd_base() {
            tmp.push_str(&base);
            if !tmp.ends_with('/') { tmp.push('/'); }
        } else if let Some(proc) = process::current_process() {
            if proc.cwd_len > 0 {
                if let Ok(c) = core::str::from_utf8(&proc.cwd[..proc.cwd_len]) {
                    tmp.push_str(c);
                    if !tmp.ends_with('/') { tmp.push('/'); }
                }
            }
        }
        if tmp.is_empty() { tmp.push('/'); }
    }
    tmp.push_str(raw);
    let norm = crate::drivers::storage::vfs::normalize_path(&tmp);
    let nb = norm.as_bytes();
    let n = nb.len().min(255);
    buf[..n].copy_from_slice(&nb[..n]);
    buf[n] = 0;
    n
}

/// Ruta de usuario SIN resolver contra `cwd` (nombres que no son rutas del
/// sistema de ficheros: colas POSIX `mq_*`, comprobaciones de forma).
/// [2.2.0] `resolver_con_cwd` para un proceso con raíz `r` (ruta global).
fn resolver_en_jaula(r: &str, raw: &str) -> alloc::string::String {
    use alloc::string::String;
    use crate::drivers::storage::vfs::normalize_path;
    if raw.starts_with('/') {
        return raiz::colgar(r, &normalize_path(raw));
    }
    // Base global: el dirfd de un `*at` o el cwd del hilo.
    let base: String = if let Some(base) = dirfd_base() {
        base
    } else {
        match process::current_process() {
            Some(p) if p.cwd_len > 0 => String::from(core::str::from_utf8(&p.cwd[..p.cwd_len]).unwrap_or("/")),
            _ => String::from("/"),
        }
    };
    let mut t = String::new();
    match raiz::vista_de(r, &normalize_path(&base)) {
        Some(v) => {
            // Dentro de la raíz: «..» se para en ella.
            t.push_str(&v);
            if !t.ends_with('/') { t.push('/'); }
            t.push_str(raw);
            raiz::colgar(r, &normalize_path(&t))
        }
        None => {
            // Base fuera de la raíz (chroot sin chdir): como Linux, sin tope.
            t.push_str(&base);
            if !t.ends_with('/') { t.push('/'); }
            t.push_str(raw);
            normalize_path(&t)
        }
    }
}
fn read_user_path_raw<'a>(path_ptr: usize, buf: &'a mut [u8; 256]) -> Option<&'a str> {
    if !verify_user_string(path_ptr, 256) { return None; }
    let path_len = paging::copy_cstr_from_user(buf, path_ptr).ok()?;
    let actual_len = buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    if actual_len == 0 { return Some(""); }
    let raw = alloc::string::String::from(core::str::from_utf8(&buf[..actual_len]).ok()?);
    let norm = crate::drivers::storage::vfs::normalize_path(&raw);
    let nb = norm.as_bytes();
    let n = nb.len().min(255);
    buf[..n].copy_from_slice(&nb[..n]);
    buf[n] = 0;
    core::str::from_utf8(&buf[..n]).ok()
}

/// ¿La ruta que pasó el usuario es relativa (no empieza por '/')?
fn user_path_is_relative(path_ptr: usize) -> bool {
    let mut b = [0u8; 1];
    match paging::copy_from_user(&mut b, path_ptr, 1) { Ok(1) => b[0] != b'/', _ => false }
}

fn read_user_path<'a>(path_ptr: usize, buf: &'a mut [u8; 256]) -> Option<&'a str> {
    if !verify_user_string(path_ptr, 256) {
        return None;
    }
    let path_len = paging::copy_cstr_from_user(buf, path_ptr).ok()?;
    let actual_len = buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    if actual_len == 0 {
        return Some("");
    }
    // [2.2.0] Ruta absoluta ya normalizada y sin chroot (lo habitual): tal
    // cual, sin las tres o cuatro reservas de componerla con el cwd.
    if path_is_final(buf, actual_len) {
        return core::str::from_utf8(&buf[..actual_len]).ok();
    }
    let raw = alloc::string::String::from(core::str::from_utf8(&buf[..actual_len]).ok()?);
    let nlen = resolver_con_cwd(&raw, buf);
    core::str::from_utf8(&buf[..nlen]).ok()
}

fn sys_fork(current_rsp: u64) -> i64 {
    process::reintentar_mm_pendientes(); // [T-207] espacios de Zombie pendientes
    match process::process_fork(current_rsp) {
        Some(child_pid) => child_pid as i64,
        None => -11,
    }
}

pub const CLONE_VM: u64 = 0x00000100;
pub const CLONE_FS: u64 = 0x00000200;
pub const CLONE_FILES: u64 = 0x00000400;
pub const CLONE_SIGHAND: u64 = 0x00000800;
pub const CLONE_THREAD: u64 = 0x00010000;
pub const CLONE_SETTLS: u64 = 0x00080000;
pub const CLONE_PARENT_SETTID: u64 = 0x00100000;
pub const CLONE_CHILD_CLEARTID: u64 = 0x00200000;
pub const CLONE_CHILD_SETTID: u64 = 0x01000000;

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct LinuxCloneArgs {
        pub flags: u64,
        pub pidfd: u64,
        pub child_tid: u64,
        pub parent_tid: u64,
        pub exit_signal: u64,
        pub stack: u64,
        pub stack_size: u64,
        pub tls: u64,
        pub set_tid: u64,
        pub set_tid_size: u64,
        pub cgroup: u64,
    }
}

fn sys_clone(flags: u64, child_stack: usize, ptid_ptr: usize, ctid_ptr: usize, new_tls: usize, current_rsp: u64) -> i64 {
    // [T-005] Hilo real: CLONE_VM|CLONE_THREAD (lo que emiten pthread_create de
    // musl y glibc, y std::thread de Rust). CLONE_THREAD exige CLONE_SIGHAND, y
    // CLONE_SIGHAND exige CLONE_VM (EINVAL en Linux).
    if flags & CLONE_THREAD != 0 && flags & CLONE_SIGHAND == 0 { return -22; }
    if flags & CLONE_SIGHAND != 0 && flags & CLONE_VM == 0 { return -22; }
    let es_hilo = flags & CLONE_VM != 0 && flags & CLONE_THREAD != 0;
    if es_hilo && child_stack == 0 { return -22; }
    let set_child_tid = if flags & CLONE_CHILD_SETTID != 0 { ctid_ptr } else { 0 };
    let clear_child_tid = if flags & CLONE_CHILD_CLEARTID != 0 { ctid_ptr } else { 0 };
    let child_pid = if es_hilo {
        let tls = if flags & CLONE_SETTLS != 0 { new_tls as u64 } else {
            process::current_process().map(|p| p.fs_base).unwrap_or(0)
        };
        match process::process_clone_thread(current_rsp, child_stack, tls, set_child_tid, clear_child_tid) {
            Some(tid) => tid as i64,
            None => return -11,
        }
    } else {
        let tls = if flags & CLONE_SETTLS != 0 { Some(new_tls as u64) } else { None };
        match process::process_fork_with_stack(current_rsp, child_stack, set_child_tid, clear_child_tid, tls) {
            Some(pid) => pid as i64,
            None => return -11, // -EAGAIN
        }
    };
    // PARENT_SETTID es la única escritura que pertenece al padre. Tras fork,
    // el destino puede ser COW y hay que resolverlo antes de escribir.
    if (flags & CLONE_PARENT_SETTID) != 0 && ptid_ptr != 0 {
        let _ = paging::write_remote_user(paging::read_cr3(), ptid_ptr, &(child_pid as i32).to_le_bytes());
    }
    child_pid
}

fn sys_clone3(uargs: usize, size: usize, current_rsp: u64) -> i64 {
    if size < core::mem::size_of::<LinuxCloneArgs>() {
        return -22; // -EINVAL
    }
    if uargs == 0 || !verify_user_buffer(uargs, size) {
        return -14; // -EFAULT
    }

    let mut args = LinuxCloneArgs::default();
    let bytes = crate::mem::plain::as_bytes_mut(&mut args);
    if paging::copy_from_user(bytes, uargs, core::mem::size_of::<LinuxCloneArgs>()).is_err() {
        return -14;
    }

    // clone3: `stack` es la dirección MÁS BAJA de la pila y `stack_size` su
    // tamaño; el RSP inicial del hijo es la suma (en clone(2) clásico el
    // argumento ya es el tope). Sin esto, el primer `push` del hilo caía
    // justo debajo de la región (#PF en CR2 = stack - 8).
    let tope = if args.stack != 0 && args.stack_size != 0 { args.stack + args.stack_size } else { args.stack };
    sys_clone(
        args.flags,
        tope as usize,
        args.parent_tid as usize,
        args.child_tid as usize,
        args.tls as usize,
        current_rsp,
    )
}

/// [FRENTE C-4] Valor centinela: el syscall debe REINICIARSE cuando el proceso
/// vuelva a ejecutarse (el despachador vuelve a poner el numero de syscall en
/// RAX y `rewind_syscall_entry` ya dejo RIP sobre la instruccion de entrada).
pub const SYSCALL_RESTART: i64 = i64::MIN + 7;

/// [FRENTE C-4] Rebobina RIP del frame de Ring 3 a la instruccion que entro
/// al nucleo (`int 0x80` = CD 80 o `syscall` = 0F 05, ambas de 2 bytes) para
/// que, al reanudarse el proceso, la llamada se ejecute de nuevo completa.
/// Antes, un `waitpid` bloqueante devolvia 0 al despertar (el valor que el
/// despachador escribio en el frame antes de conmutar) y el zombi nunca se
/// recogia: tras ~14 hijos se agotaba la tabla de procesos (fork -> -1).
///
/// [T-166] Casi siempre se llama DESPUÉS de `schedule_desde_syscall`, que ya
/// cargó el CR3 del proceso entrante. Antes la instrucción se leía con
/// `copy_from_user`, es decir, en el espacio del OTRO proceso: si allí no había
/// nada en esa dirección no se rebobinaba y la llamada volvía con 0 (un futex
/// con plazo daba 0 en vez de `ETIMEDOUT`; `rt_sigsuspend`, `-EINTR` sin
/// señal). Entre procesos de un mismo `fork` no se notaba (mismo código en las
/// mismas direcciones); con `/bin/init` corriendo en la misma CPU, sí (TEST
/// 4924). Ahora se lee en las tablas de `owner_cr3`, el espacio dueño del marco,
/// que el llamador toma antes de ceder la CPU.
fn rewind_syscall_entry(current_rsp: u64, owner_cr3: u64) -> bool {
    use crate::process::signals::FRAME_RIP;
    if current_rsp == 0 { return false; }
    let rip_ptr = (current_rsp as usize + FRAME_RIP) as *mut u64;
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa el
    // despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
    // `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    // `current_rsp != 0` se comprueba arriba.
    let rip = unsafe { core::ptr::read_unaligned(rip_ptr) } as usize;
    if rip < 2 { return false; }
    let opcode = [user_byte_in(owner_cr3, rip - 2), user_byte_in(owner_cr3, rip - 1)];
    if opcode == [Some(0xCD), Some(0x80)] || opcode == [Some(0x0F), Some(0x05)] {
        // SAFETY: el mismo marco que arriba; `rip >= 2` se comprueba arriba.
        unsafe { core::ptr::write_unaligned(rip_ptr, (rip - 2) as u64); }
        true
    } else {
        false
    }
}

/// [T-166] Byte de usuario en `vaddr` del espacio `cr3`, cargado o no: se
/// traduce con sus tablas y se lee por el alias del núcleo de la página física.
/// `None` si la página no está presente o no es de usuario.
fn user_byte_in(cr3: u64, vaddr: usize) -> Option<u8> {
    let (phys, flags) = paging::translate(cr3, vaddr)?;
    if flags & paging::USER == 0 { return None; }
    // SAFETY: `translate` acaba de dar una página presente y de usuario del espacio `cr3`, que
    // sigue vivo (su dueño está bloqueado en esta syscall y no puede desmapearla); el alias de
    // `phys_to_virt` cubre la RAM física y se lee un solo byte, sin alineamiento que respetar.
    Some(unsafe { core::ptr::read_volatile(paging::phys_to_virt(phys) as *const u8) })
}

fn sys_waitpid(target_pid: i64, status_ptr: usize, options: u32, current_rsp: u64) -> (i64, u64) {
    sys_wait4(target_pid, status_ptr, options, 0, current_rsp)
}

/// [2.2.0] wait4 con `struct rusage` del hijo recogido (antes se ignoraba el
/// cuarto argumento y el buffer del llamador quedaba sin escribir).
fn sys_wait4(target_pid: i64, status_ptr: usize, options: u32, rusage_ptr: usize, current_rsp: u64) -> (i64, u64) {
    process::reintentar_mm_pendientes(); // [T-207] espacios de Zombie pendientes
    let escribir_rusage = |wpid: u64| {
        if rusage_ptr != 0 && verify_user_buffer(rusage_ptr, core::mem::size_of::<RUsage>()) {
            let ru = rusage_de_hijo(wpid);
            let b = crate::mem::plain::as_bytes(&ru);
            let _ = paging::copy_to_user(rusage_ptr, b);
        }
    };
    let (cur_pid, cur_pgid) = match process::current_process() {
        Some(p) => (p.pid, p.pgid),
        None => return (-3, 0),
    };

    // [CICLO v6.x] `waitpid` de job control completo: además de hijos
    // terminados (zombies) se reportan las PARADAS de los procesos que este
    // proceso está trazando — con o sin `WUNTRACED`, como hace un depurador
    // real — escritas en el formato POSIX `(señal << 8) | 0x7f`.
    let want_stops = (options & 2) != 0 || (options & 4) != 0;
    let (found_child, waitable) = process::find_waitable(cur_pid, target_pid, cur_pgid, want_stops);

    if let Some((wpid, status, es_parada)) = waitable {
        if status_ptr != 0 && verify_user_buffer(status_ptr, core::mem::size_of::<i32>()) {
            let code_bytes = status.to_le_bytes();
            let _ = paging::copy_to_user(status_ptr, &code_bytes);
        }
        escribir_rusage(wpid);
        if !es_parada {
            perfil_exec::tramo(Some((&perfil_exec::MARCA_ZOMBI, 2)), wpid, None);
            process::process_exit(wpid, status);
        }
        return (wpid as i64, 0);
    }

    if !found_child {
        return (-10, 0); // -ECHILD: no hay hijos que esperar
    }

    // POSIX WNOHANG = 1: if child is running and caller requested non-blocking, return 0 immediately
    if (options & 1) != 0 {
        return (0, 0);
    }

    // [HITO2] Una senal entregable con manejador instalado (SIGCHLD de libuv, o
    // cualquiera que la aplicacion haya puesto) rompe la espera con EINTR, como
    // en Linux: el proceso vuelve a Ring 3, corre su manejador, recolecta al
    // hijo y llama otra vez. Antes se dormia aqui y el SIGCHLD no lo sacaba
    // (solo despertaba a quien estaba en `sig_suspend`), de modo que
    // `cmake -E cmake_autogen` se quedaba esperando a un hijo ya muerto.
    if process::signals::senal_interrumpe() { return (-4, 0); }
    // [FIX EXIT-DEADLOCK-2] Re-escaneo + dormir ATÓMICOS bajo la tabla. Sin
    // esto, un hijo que publica su Zombie entre el `find_waitable` inicial y el
    // `Blocked` ve al padre Running, no lo despierta, y el padre duerme para
    // siempre (lost wakeup; firma v11: el exit de ninja completa todo su camino
    // pero nunca llega `PROC: exit` del reap). La publicación de Zombie y los
    // kills ocurren bajo la tabla: o los vemos aquí (re-escaneo/señal) o nos
    // verán `Blocked` y nos despertarán. `lock_irqsave` porque el tick puede
    // tomar la tabla (`consumir_despertar_pendiente`).
    {
        let guard = process::PROCESS_TABLE.lock_irqsave();
        let (_hallado, waitable) = process::find_waitable_guardado(
            &guard, cur_pid, target_pid, cur_pgid, want_stops,
        );
        if let Some((wpid, status, es_parada)) = waitable {
            drop(guard);
            if status_ptr != 0 && verify_user_buffer(status_ptr, core::mem::size_of::<i32>()) {
                let code_bytes = status.to_le_bytes();
                let _ = paging::copy_to_user(status_ptr, &code_bytes);
            }
            escribir_rusage(wpid);
            if !es_parada {
                perfil_exec::tramo(Some((&perfil_exec::MARCA_ZOMBI, 2)), wpid, None);
                process::process_exit(wpid, status);
            }
            return (wpid as i64, 0);
        }
        if process::signals::senal_interrumpe_guardada(&guard, 0) {
            drop(guard);
            return (-4, 0);
        }
        if let Some(cur) = guard.current_process_ref() {
            cur.state = process::ProcessState::Blocked;
            // [T-190, RFC-0025] Una señal entregable lo despierta: al repetir
            // `waitpid` (rebobinado) la comprobación de arriba devuelve EINTR y la
            // señal se entrega (SIGKILL lo termina). Antes sólo lo sacaba la
            // muerte de un hijo: `kill -9` a un padre esperando no hacía nada.
            cur.espera_interrumpible = crate::process::ESPERA_SENAL;
        }
    }
    // [FRENTE C-4] Al despertar, el proceso repetira `waitpid` desde el
    // principio y recogera al zombi por la via rapida de arriba.
    let restart = rewind_syscall_entry(current_rsp, paging::read_cr3());
    let cs = saved_cs_from_rsp(current_rsp);
    let new_rsp = process::schedule_desde_syscall(current_rsp, cs);
    if new_rsp == 0 {
        resume_current_running();
    }
    (if restart { SYSCALL_RESTART } else { 0 }, new_rsp)
}

fn sys_lseek(fd: i32, offset: i64, whence: i32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let entry = match process::fd_get_mut(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match &mut entry.fd_type {
        process::FdType::FsFile(ref mut info) => {
            let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
            if let Some(actual_sz) = crate::drivers::storage::vfs::tam_fs(path_str) {
                info.size = actual_sz as u64;
            }
            let new_pos = match whence {
                0 => offset,
                1 => match (info.pos as i64).checked_add(offset) {
                    Some(p) => p,
                    None => return -22,
                },
                2 => match (info.size as i64).checked_add(offset) {
                    Some(p) => p,
                    None => return -22,
                },
                _ => return -22,
            };
            if new_pos < 0 { return -22; } // [T-001] 64 bits: sin tope de 4 GiB
            info.pos = new_pos as u64;
            crate::syscall::cerrojos::guardar_posicion(info.ofd, info.pos);
            new_pos
        }
        process::FdType::ProcFile(ref mut info) => {
            let content = crate::drivers::storage::procfs::generate_content(info.file_type);
            let sz = content.len() as i64;
            let new_pos = match whence {
                0 => offset,
                1 => match (info.pos as i64).checked_add(offset) {
                    Some(p) => p,
                    None => return -22,
                },
                2 => match sz.checked_add(offset) {
                    Some(p) => p,
                    None => return -22,
                },
                _ => return -22,
            };
            if new_pos < 0 || new_pos > u32::MAX as i64 { return -22; }
            info.pos = new_pos as u32;
            new_pos
        }
        _ => -29,
    }
}

/// [2.1.0] `Stat` a partir de los metadatos del contrato `SistemaDeFicheros`.
/// Única copia para stat, lstat y fstat: antes eran tres y sólo stat copiaba
/// mtime, así que `ls -l`, `find -newer` o `tar` (lstat/statx NOFOLLOW) veían
/// todas las fechas en 1970. [T-172] atime y ctime son los del inodo (antes
/// `Metadatos` sólo guardaba mtime y los tres campos lo repetían).
fn stat_de_metadatos(st: &mut Stat, path: &str, m: &crate::fs::Metadatos) {
    st.st_mode = m.modo;
    st.st_uid = m.uid;
    st.st_gid = m.gid;
    st.st_size = m.tam as i64;
    st.st_ino = m.ino;
    st.st_dev = vfs::st_dev_de(path);
    st.st_blksize = 4096;
    // [T-001] bloques reales asignados (ficheros dispersos); ramfs no los cuenta
    st.st_blocks = if m.bloques > 0 || m.tam == 0 { m.bloques as i64 } else { (st.st_size + 511) / 512 };
    st.st_nlink = m.nlink as u64;
    st.st_mtime = m.mtime as i64;
    st.st_atime = m.atime as i64;
    st.st_ctime = m.ctime as i64;
}

/// [T-005b] `lstat` por ruta absoluta sin copia al usuario (metadatos del propio nodo,
/// sin seguir el enlace); fuera de los sistemas de ficheros del contrato cae en `stat`.
fn lstat_path_internal(path: &str) -> Result<Stat, i32> {
    if !path.is_empty() {
        if let Some(Some(Ok(m))) = vfs::metadatos_de(path, false) {
            let mut st = Stat::default();
            stat_de_metadatos(&mut st, path, &m);
            return Ok(st);
        }
    }
    stat_path_internal(path)
}

pub(crate) fn stat_path_internal(path: &str) -> Result<Stat, i32> {
    if path.is_empty() {
        return Err(-2); // -ENOENT: empty path
    }
    // [2.2.0] Sin copia si ya viene normalizada (lo normal desde read_user_path).
    let norm_path_str;
    let path = if crate::drivers::storage::vfs::is_normalized(path) { path } else {
        norm_path_str = crate::drivers::storage::vfs::normalize_path(path);
        norm_path_str.as_str()
    };
    // Sin raíz montada (modo degradado) «/» es un directorio sintético; con
    // raíz, sus metadatos reales (inodo 2, st_dev del montaje): GNU df/stat
    // suben con stat("..") hasta que dev o inodo cambian, y un «/» con
    // dev=0 ino=0 los paraba en el primer nivel (`df /usr` -> «- /usr»).
    // [2.2.0] procfs y devfs no se recorren sin el cerrojo grande.
    if crate::arch::bkl::intento_activo()
        && (crate::drivers::storage::procfs::is_procfs_path(path) || vfs::is_devfs_path(path))
    {
        crate::arch::bkl::abortar_intento();
        return Err(-11);
    }
    if path == "/" && !vfs::es_ruta_fs("/") && !crate::arch::bkl::intento_abortado() {
        let mut st = Stat::default();
        st.st_mode = 0o040755;
        st.st_size = 4096;
        st.st_blksize = 512;
        st.st_blocks = 8;
        st.st_nlink = 2;
        return Ok(st);
    }
    if crate::drivers::storage::procfs::is_procfs_path(path) {
        return crate::drivers::storage::procfs::stat_proc(path);
    }
    // [CICLO 47] devfs: /dev es un directorio y sus nodos informan S_IFCHR o
    // S_IFBLK reales (antes stat("/dev/null") devolvia ENOENT y st_mode=0).
    if vfs::is_devfs_path(path) {
        let mut st = Stat::default();
        st.st_blksize = 512;
        st.st_nlink = 1;
        if path == "/dev" || path == "/dev/" || path == "/dev/dri" || path == "/dev/dri/" {
            st.st_mode = 0o040755;
            st.st_size = 4096;
            st.st_nlink = 2;
            return Ok(st);
        }
        if let Some(n) = path.strip_prefix("/dev/").and_then(crate::drivers::storage::bloques::buscar) {
            identidad_bloque(&mut st, &n);
            return Ok(st);
        }
        return match vfs::resolve_devfs(path) {
            Some(nombre) => {
                st.st_mode = 0o020666;
                identidad_devfs(&mut st, nombre);
                Ok(st)
            }
            None => Err(-2),
        };
    }
    let mut st = Stat::default();
    // [CICLO 51] metadatos por el contrato `SistemaDeFicheros`; errno exacto.
    // [2.2.0] Con el VFS compartido si el sistema lo admite (`vfs::metadatos_de`).
    if let Some(r) = vfs::metadatos_de(path, true) {
        return match r {
            Some(Ok(m)) => {
                stat_de_metadatos(&mut st, path, &m);
                Ok(st)
            }
            Some(Err(e)) => Err(-e),
            None => Err(-2),
        };
    }

    if crate::arch::bkl::intento_activo() { crate::arch::bkl::abortar_intento(); return Err(-11); }
    sin_raiz(path);
    Err(-19)
}

fn sys_stat(path_ptr: usize, statbuf_ptr: usize) -> i32 {
    if !verify_user_string(path_ptr, 256) || !verify_user_buffer(statbuf_ptr, core::mem::size_of::<Stat>()) {
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };

    match stat_path_internal(path) {
        Ok(st) => {
            let st_bytes = crate::mem::plain::as_bytes(&st);
            if paging::copy_to_user(statbuf_ptr, st_bytes).is_ok() { 0 } else { -14 }
        }
        // [CICLO 49 / T1] errno real (-ENOENT, ...), no -1 generico: `rm -rf` de
        // busybox distingue "no existe" (silencio) de EPERM (error).
        Err(e) => if e < 0 { e } else { -2 },
    }
}

/// [2.1.0] Identidad (st_dev, st_ino, st_rdev) de los nodos de /dev con los números
/// mayor/menor de Linux. Antes todos valían 0: la terminal y /dev/null eran el
/// «mismo fichero» para fstat, y GNU grep, que trata `> /dev/null` como `-q`
/// comparando dev+ino, no imprimía nada en la terminal (`grep x f` salía mudo).
const DEVFS_ST_DEV: u64 = 5;
fn identidad_devfs(st: &mut Stat, nombre: &str) {
    let (mayor, menor): (u64, u64) = match nombre {
        "null" | "udmabuf" => (1, 3),
        "zero" => (1, 5),
        "urandom" => (1, 9),
        "tty" => (5, 0),
        "ptmx" => (5, 2),
        "pts" => (136, 0),
        "kbd" => (13, 64),
        "dsp" | "audio" => (14, 3),
        "dri/card0" => (226, 0),
        _ => (1, 0),
    };
    st.st_dev = DEVFS_ST_DEV;
    st.st_rdev = ((mayor & 0xfff) << 8) | (menor & 0xff) | ((menor & !0xff) << 12);
    st.st_ino = match nombre {
        "pts" => 100,
        "dri/card0" => 101,
        _ => crate::drivers::storage::vfs::DEVFS_ENTRIES
            .iter().position(|e| *e == nombre).map(|i| i as u64 + 1).unwrap_or(99),
    };
}

/// [T-090] Identidad de un nodo de bloque: S_IFBLK 0660 root:disk, su
/// mayor/menor de Linux e inodo propio (0x10000 + código, fuera de los de
/// `DEVFS_ENTRIES`). `st_size` 0, como Linux (el tamaño es `BLKGETSIZE64`).
fn identidad_bloque(st: &mut Stat, n: &crate::drivers::storage::bloques::Nodo) {
    st.st_mode = 0o060660;
    st.st_gid = 6;
    st.st_blksize = 512;
    st.st_nlink = 1;
    st.st_dev = DEVFS_ST_DEV;
    let (mayor, menor) = (n.mayor as u64, n.menor as u64);
    st.st_rdev = ((mayor & 0xfff) << 8) | (menor & 0xff) | ((menor & !0xff) << 12);
    st.st_ino = 0x10000 + n.codigo() as u64;
}

fn sys_fstat(fd: i32, statbuf_ptr: usize) -> i32 {
    if !verify_user_buffer(statbuf_ptr, core::mem::size_of::<Stat>()) {
        return -14;
    }
    let st = match fstat_interno(fd) { Ok(s) => s, Err(e) => return e };
    let st_bytes = crate::mem::plain::as_bytes(&st);
    if paging::copy_to_user(statbuf_ptr, st_bytes).is_err() {
        return -14;
    }
    0
}

/// [T-005b] `fstat` sin copia al usuario: lo comparten `fstat` y `statx(fd, "", AT_EMPTY_PATH)`
/// (así consulta `File::metadata()` de la std de Rust: rustc lo hace antes de mapear cada .rlib).
fn fstat_interno(fd: i32) -> Result<Stat, i32> {
    if fd < 0 || fd as usize >= process::MAX_FDS { return Err(-9); }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return Err(-3),
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return Err(-9),
    };

    let mut st = Stat::default();
    match &entry.fd_type {
        process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr => {
            st.st_mode = 0o020620;
            identidad_devfs(&mut st, "pts");
        }
        process::FdType::FsFile(info) => {
            let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
            // [T-001] fstat por el contrato: inodo, nlink y bloques reales (no inventados).
            if let Some(Ok(m)) = crate::drivers::storage::vfs::con_fs(path_str, |fs| fs.metadatos(path_str)) {
                stat_de_metadatos(&mut st, path_str, &m);
            } else if let Some((mode, uid, gid, sz, is_dir, _is_symlink)) = crate::drivers::storage::vfs::meta_fs(path_str) {
                st.st_mode = mode;
                st.st_uid = uid;
                st.st_gid = gid;
                st.st_size = sz as i64;
                st.st_blksize = 512;
                st.st_blocks = (st.st_size + 511) / 512;
                st.st_nlink = if is_dir { 2 } else { 1 };
                st.st_dev = vfs::st_dev_de(path_str);
            } else {
                st.st_mode = 0o100644;
                st.st_size = info.size as i64;
                st.st_blksize = 512;
                st.st_blocks = (st.st_size + 511) / 512;
                st.st_nlink = 1;
            }
        }
        process::FdType::Device(info) => {
            use process::DeviceType as D;
            let nombre = match info.dev_type {
                D::Kbd => "kbd", D::Null => "null",
                D::Zero => "zero", D::Urandom => "urandom", D::Dsp => "dsp",
                D::Drm => "dri/card0", D::Tty => "tty",
                D::Bloque(c) => {
                    match crate::drivers::storage::bloques::por_codigo(c) {
                        Some(n) => identidad_bloque(&mut st, &n),
                        None => { st.st_mode = 0o060660; st.st_rdev = c as u64; }
                    }
                    ""
                }
            };
            if !nombre.is_empty() {
                st.st_mode = 0o020666;
                identidad_devfs(&mut st, nombre);
            }
        }
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) => {
            st.st_mode = 0o010666;
        }
        process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } => {
            st.st_mode = 0o140777; // S_IFSOCK
            st.st_size = 0;
        }
        process::FdType::EventFd(_) => {
            st.st_mode = 0o020666; // S_IFCHR
            st.st_size = 0;
        }
        process::FdType::Epoll(_) => {
            st.st_mode = 0o020666; // S_IFCHR
            st.st_size = 0;
        }
        process::FdType::TimerFd(_) | process::FdType::SignalFd(_) => {
            st.st_mode = 0o020666; // S_IFCHR
            st.st_size = 0;
        }
        process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) | process::FdType::PidFd(_) | process::FdType::IoUring(_) | process::FdType::Mq(_) | process::FdType::Fanotify(_) | process::FdType::Inotify(_) => {
            st.st_mode = 0o020666; // S_IFCHR
            st.st_size = 0;
        }
        process::FdType::ProcFile(info) => {
            let content = crate::drivers::storage::procfs::generate_content(info.file_type);
            st.st_mode = 0o100444; // S_IFREG | 0444
            st.st_size = content.len() as i64;
            st.st_blksize = 512;
            st.st_blocks = (st.st_size + 511) / 512;
            st.st_nlink = 1;
        }
    }
    Ok(st)
}

/// `kill(2)`; también `tkill`/`tgkill` de la ABI Linux y `pidfd_send_signal`.
/// [T-162, RFC-0025] Con la regla de permisos de Linux y el pid 1 protegido
/// (`signals::kill_desde_usuario`).
fn sys_kill(target_pid_raw: u64, sig: i32) -> i32 {
    match process::signals::kill_desde_usuario(target_pid_raw as i64, sig) {
        Ok(_) => 0,
        Err(e) => e, // -EINVAL, -ESRCH o -EPERM
    }
}

fn sys_getcwd(buf_ptr: usize, size: usize) -> i64 {
    if !verify_user_buffer(buf_ptr, size) {
        return -14;
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    // [2.2.0] Con chroot, el cwd sin el prefijo de la raíz (o «(unreachable)»
    // delante si quedó fuera), como `d_path` de Linux.
    let global = alloc::string::String::from(core::str::from_utf8(&proc.cwd[..proc.cwd_len]).unwrap_or("/"));
    let vista = raiz::vista_usuario(&global);
    let vb = vista.as_bytes();
    if size < vb.len() + 1 {
        return -34;
    }
    let mut slice = alloc::vec![0u8; vb.len() + 1];
    slice[..vb.len()].copy_from_slice(vb);
    if paging::copy_to_user(buf_ptr, &slice).is_err() {
        return -14;
    }
    // [HITO2] Linux devuelve la LONGITUD (con NUL), no el puntero: glibc
    // comparaba el retorno con el bufer y cmake abortaba en getcwd.
    (vb.len() + 1) as i64
}

fn sys_chdir(path_ptr: usize) -> i32 {
    // [T-180] Hasta 256 bytes, como las demás llamadas con ruta (antes 128).
    if !verify_user_string(path_ptr, 256) {
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    if path.is_empty() { return -2; } // -ENOENT, como Linux

    // [T-180] El errno de Linux: búsqueda (x) en los directorios del camino;
    // si la ruta no existe, -ENOENT (antes -ENOTDIR siempre); si existe y no
    // es un directorio, -ENOTDIR; un fichero en medio del camino, lo que diga
    // el sistema de ficheros (-ENOTDIR en ext2).
    let c = Credencial::ficheros();
    let r = permiso_camino(&c, path);
    if r != 0 { return r; }
    match stat_path_internal(path) {
        Ok(st) if !es_dir_st(&st) => return -20, // -ENOTDIR
        Ok(_) => {}
        Err(e) if es_reintento(e) => return -11,
        Err(e) => return e,
    }
    let r = permiso_fichero(&c, path, 1); // [T-189] x en el directorio
    if r != 0 { return r; }

    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    // [T-180] `proc.cwd` mide 256 bytes, lo que admite `read_user_path`: la
    // ruta entra entera (antes se cortaba en silencio a 63 bytes y el proceso
    // quedaba en otro directorio). Si no cupiera, -ENAMETOOLONG.
    if path.len() > proc.cwd.len() { return -36; }
    let len = path.len();
    proc.cwd[..len].copy_from_slice(path.as_bytes());
    proc.cwd_len = len;
    0
}

fn sys_unlink(path_ptr: usize) -> i32 {
    if !verify_user_string(path_ptr, 256) { // [T-180] 256, como las demás (antes 128)
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux
    let r = permiso_borrar(&Credencial::ficheros(), path); // [T-189]
    if r != 0 { return r; }
    if vfs::es_ruta_fs(path) {
        // [CICLO 51] contrato `SistemaDeFicheros`: ENOENT / EISDIR exactos
        return match vfs::con_fs(path, |fs| fs.eliminar(path)) { Some(Ok(())) => 0, Some(Err(e)) => -e, None => -2 };
    }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    sin_raiz(path);
    -19
}

fn sys_pipe(pipefd_ptr: usize) -> i32 {
    sys_pipe2(pipefd_ptr, 0)
}

fn sys_pipe2(pipefd_ptr: usize, flags: i32) -> i32 {
    const VALID_FLAGS: i32 = 0x80000 | 0x0080 | 0x0800 | 0x0004;
    if (flags & !VALID_FLAGS) != 0 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(pipefd_ptr, 8) {
        return -14; // -EFAULT
    }
    let pipe_id = match process::pipe_alloc() {
        Some(id) => id,
        None => return -24, // -EMFILE
    };
    process::pipe_marcar_anonima(pipe_id);
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };

    let cloexec = (flags & (0x80000 | 0x0080)) != 0;
    let mut fd_flags = if cloexec { 1 } else { 0 };
    if (flags & (0x0800 | 0x0004)) != 0 {
        fd_flags |= 0x800;
    }

    let mut entry0 = process::FdEntry::new(process::FdType::PipeRead(pipe_id));
    entry0.flags = fd_flags;
    process::fd_fijar_no_bloqueante(&mut entry0, (fd_flags & 0x800) != 0);
    let fd0 = match process::fd_alloc(proc, entry0) {
        Some(fd) => fd,
        None => {
            process::pipe_close_reader(pipe_id);
            process::pipe_close_writer(pipe_id);
            return -24;
        }
    };

    let mut entry1 = process::FdEntry::new(process::FdType::PipeWrite(pipe_id));
    entry1.flags = fd_flags;
    process::fd_fijar_no_bloqueante(&mut entry1, (fd_flags & 0x800) != 0);
    let fd1 = match process::fd_alloc(proc, entry1) {
        Some(fd) => fd,
        None => {
            process::fd_close(proc, fd0);
            process::pipe_close_writer(pipe_id);
            return -24;
        }
    };

    let fds: [i32; 2] = [fd0 as i32, fd1 as i32];
    let fds_bytes = crate::mem::plain::as_bytes(&fds);
    if paging::copy_to_user(pipefd_ptr, fds_bytes).is_err() {
        process::fd_close(proc, fd0);
        process::fd_close(proc, fd1);
        return -14;
    }

    if serial::trace_enabled() {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] PIPE2 created fd0=");
            serial::write_usize(fd0);
            serial::write_str(" fd1=");
            serial::write_usize(fd1);
            serial::write_str(" flags=");
            serial::write_usize(flags as usize);
            serial::write_str("\n");
        }
    }
    0
}

fn sys_access(path_ptr: usize, mode: i32) -> i32 {
    acceso_ruta(path_ptr, mode, false, false)
}

/// [T-187] access(2) y faccessat(2) con la regla de Linux (`do_faccessat` e
/// `inode_permission`). Antes solo se miraba que la ruta existiera y se
/// devolvía 0 con cualquier modo (y /dev daba ENODEV).
/// - Los metadatos salen de `stat` (o `lstat` con AT_SYMLINK_NOFOLLOW), así
///   que vale para ramfs, ext2, la FAT de /boot, /dev y /proc.
/// - W_OK en un sistema de solo lectura da EROFS antes que los permisos, para
///   ficheros, directorios y enlaces.
/// - Con el uid real (o el de ficheros con AT_EACCESS), por `Credencial::permite`.
/// - [T-189] Y la búsqueda (x) en los directorios del camino.
fn acceso_ruta(path_ptr: usize, mode: i32, efectivas: bool, sin_seguir: bool) -> i32 {
    if (mode & !7) != 0 {
        return -22; // -EINVAL
    }
    if !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14, // -EFAULT
    };
    if path.is_empty() {
        return -2; // -ENOENT
    }
    let c = Credencial::de(efectivas);
    let r = permiso_camino(&c, path);
    if r != 0 {
        return r;
    }
    let st = match if sin_seguir { lstat_path_internal(path) } else { stat_path_internal(path) } {
        Ok(st) => st,
        Err(e) => return if e < 0 { e } else { -2 },
    };
    if mode == 0 {
        return 0; // F_OK
    }
    let tipo = st.st_mode & 0o170000;
    if mode & 2 != 0 && matches!(tipo, 0o100000 | 0o040000 | 0o120000)
        && vfs::con_fs(path, |fs| fs.solo_lectura()) == Some(true)
    {
        return -30; // -EROFS
    }
    if c.permite(st.st_mode, st.st_uid, st.st_gid, mode as u32) { 0 } else { -13 } // -EACCES
}

// ── [T-189] Permisos de ficheros con la regla de Linux ──────────────────────
// Antes solo `access` (T-187) miraba el modo: `open` abría para leer o escribir
// un fichero 0600 ajeno, `execve` ejecutaba uno sin bit x y cualquiera creaba,
// borraba o renombraba en un directorio 0755 de root. Ahora:
// - abrir pide r y/o w en el fichero (O_TRUNC, w) y crearlo, w y x en el padre;
// - ejecutar pide x en un fichero regular (root: algún bit x);
// - crear, borrar o renombrar pide w y x en el padre y, con el bit sticky,
//   ser el dueño del fichero o del directorio (si no, EPERM);
// - chdir pide x en el directorio y truncate, w en el fichero;
// - todas piden la búsqueda (x) en cada directorio del camino.
// Root (fsuid 0) no pasa por nada de esto salvo el bit x de `execve`.
// No se miran: /proc (sus dueños no son los del proceso), ni stat, readlink,
// xattr, chmod, chown o utimes en cuanto a la búsqueda del camino.

/// Credenciales con las que se miran los permisos de un fichero.
struct Credencial {
    uid: u32,
    gid: u32,
    grupos: [u32; 16],
    n: usize,
}

impl Credencial {
    /// Las de ficheros (fsuid, fsgid y suplementarios), las de casi todas las
    /// llamadas; `access` sin AT_EACCESS usa las reales.
    fn ficheros() -> Self { Self::de(true) }

    fn de(efectivas: bool) -> Self {
        let (uid, gid, grupos, n) = process::credenciales_acceso(efectivas);
        Credencial { uid, gid, grupos, n }
    }

    /// `generic_permission` de Linux con `pedido` en bits r=4 w=2 x=1: root
    /// (CAP_DAC_OVERRIDE) pasa r y w siempre y x si hay algún bit x o es un
    /// directorio; los demás, por la primera clase que toque (dueño, grupo
    /// o suplementario, otros), y falta un bit → no.
    fn permite(&self, modo: u32, uid: u32, gid: u32, pedido: u32) -> bool {
        if pedido == 0 {
            return true;
        }
        if self.uid == 0 {
            return pedido & 1 == 0 || modo & 0o170000 == 0o040000 || modo & 0o111 != 0;
        }
        let clase = if uid == self.uid {
            (modo >> 6) & 7
        } else if gid == self.gid || self.grupos[..self.n].contains(&gid) {
            (modo >> 3) & 7
        } else {
            modo & 7
        };
        pedido & !clase == 0
    }
}

/// Un `stat` que no se pudo hacer sin el cerrojo grande (intento abortado):
/// la llamada se repetirá entera con él y su resultado se descarta.
fn es_reintento(_e: i32) -> bool {
    crate::arch::bkl::intento_abortado()
}

fn es_dir_st(st: &Stat) -> bool { st.st_mode & 0o170000 == 0o040000 }

/// ¿Sirve `path` un sistema de solo lectura (la FAT de /boot)? Ahí escribir
/// lo rechaza el propio sistema con EROFS antes que los permisos, como
/// `sb_permission` de Linux va antes que los bits del modo.
fn solo_lectura(path: &str) -> bool {
    vfs::con_fs(path, |fs| fs.solo_lectura()) == Some(true)
}

fn padre_de(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}

/// Búsqueda (x) en cada directorio del camino de `path` (absoluta y
/// normalizada), sin el último componente. Un componente que no existe o no
/// es un directorio se deja a la propia llamada (ENOENT, ENOTDIR).
fn permiso_camino(c: &Credencial, path: &str) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let b = path.as_bytes();
    for i in 0..b.len() {
        if b[i] != b'/' {
            continue;
        }
        let dir = if i == 0 { "/" } else { &path[..i] };
        match stat_path_internal(dir) {
            Ok(st) if !es_dir_st(&st) => return 0,
            Ok(st) => if !c.permite(st.st_mode, st.st_uid, st.st_gid, 1) { return -13; },
            Err(e) if es_reintento(e) => return -11,
            Err(_) => return 0,
        }
    }
    0
}

/// Crear una entrada en el directorio de `path`: búsqueda y w y x en el
/// padre (`may_create` de Linux).
fn permiso_padre(c: &Credencial, path: &str) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let r = permiso_camino(c, path);
    if r != 0 || solo_lectura(path) {
        return r;
    }
    match stat_path_internal(padre_de(path)) {
        Ok(st) if es_dir_st(&st) => if c.permite(st.st_mode, st.st_uid, st.st_gid, 3) { 0 } else { -13 },
        Err(e) if es_reintento(e) => -11,
        _ => 0,
    }
}

/// Borrar (o mover) la entrada `path`: lo de `permiso_padre` y, con el bit
/// sticky en el padre, ser el dueño del fichero o del directorio
/// (`may_delete` y `check_sticky` de Linux: EPERM).
fn permiso_borrar(c: &Credencial, path: &str) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let r = permiso_padre(c, path);
    if r != 0 || solo_lectura(path) {
        return r;
    }
    let dir = match stat_path_internal(padre_de(path)) {
        Ok(st) => st,
        Err(e) => return if es_reintento(e) { -11 } else { 0 },
    };
    if dir.st_mode & 0o1000 == 0 || dir.st_uid == c.uid {
        return 0;
    }
    match lstat_path_internal(path) {
        Ok(st) if st.st_uid != c.uid => -1, // -EPERM
        Err(e) if es_reintento(e) => -11,
        _ => 0,
    }
}

/// `pedido` (r=4 w=2 x=1) sobre el propio `path`, con la búsqueda en su
/// camino. Si no existe, 0: la llamada da su ENOENT.
fn permiso_fichero(c: &Credencial, path: &str, pedido: u32) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let r = permiso_camino(c, path);
    if r != 0 || (pedido & 2 != 0 && solo_lectura(path)) {
        return r;
    }
    match stat_path_internal(path) {
        Ok(st) => if c.permite(st.st_mode, st.st_uid, st.st_gid, pedido) { 0 } else { -13 },
        Err(e) if es_reintento(e) => -11,
        Err(_) => 0,
    }
}

/// `open`: r y/o w según O_ACCMODE (3 cuenta como r y w, como Linux) y w con
/// O_TRUNC; si no existe y hay O_CREAT, w y x en el padre. O_PATH no abre el
/// contenido; O_CREAT|O_EXCL sobre uno que existe y w sobre un directorio
/// dejan su EEXIST y su EISDIR a la apertura.
fn permiso_abrir(path: &str, flags: u32) -> i32 {
    let c = Credencial::ficheros();
    if c.uid == 0 || flags & 0x0020_0000 != 0 {
        return 0;
    }
    let r = permiso_camino(&c, path);
    if r != 0 {
        return r;
    }
    match stat_path_internal(path) {
        Ok(st) => {
            if flags & 0x40 != 0 && flags & 0x80 != 0 {
                return 0;
            }
            let mut pedido = match flags & 3 { 0 => 4, 1 => 2, _ => 6 };
            if flags & 0x200 != 0 {
                pedido |= 2;
            }
            if pedido & 2 != 0 && (es_dir_st(&st) || solo_lectura(path)) {
                return 0;
            }
            if c.permite(st.st_mode, st.st_uid, st.st_gid, pedido) { 0 } else { -13 }
        }
        Err(e) if es_reintento(e) => -11,
        Err(_) if flags & 0x40 != 0 => permiso_padre(&c, path), // (en solo lectura, EROFS)
        Err(_) => 0,
    }
}

/// `execve`: x en un fichero regular (root también necesita algún bit x) y
/// la búsqueda en el camino; un directorio u otro tipo, EACCES. /proc no se
/// mira (/proc/self/exe es un enlace).
fn permiso_ejecutar(path: &str) -> i32 {
    if crate::drivers::storage::procfs::is_procfs_path(path) {
        return 0;
    }
    let c = Credencial::ficheros();
    let r = permiso_camino(&c, path);
    if r != 0 {
        return r;
    }
    match stat_path_internal(path) {
        Ok(st) if st.st_mode & 0o170000 != 0o100000 => -13,
        Ok(st) => if c.permite(st.st_mode, st.st_uid, st.st_gid, 1) { 0 } else { -13 },
        Err(e) if es_reintento(e) => -11,
        Err(_) => 0,
    }
}

/// `rename`: borrar el origen y crear en el destino; si el destino existe,
/// borrarlo también (sticky); mover un directorio a otro padre pide además
/// w en él (su «..» cambia).
fn permiso_renombrar(viejo: &str, nuevo: &str) -> i32 {
    let c = Credencial::ficheros();
    if c.uid == 0 {
        return 0;
    }
    let mut r = permiso_borrar(&c, viejo);
    if r == 0 {
        r = if lstat_path_internal(nuevo).is_ok() { permiso_borrar(&c, nuevo) } else { permiso_padre(&c, nuevo) };
    }
    if r == 0 && padre_de(viejo) != padre_de(nuevo) {
        if let Ok(st) = lstat_path_internal(viejo) {
            if es_dir_st(&st) && !c.permite(st.st_mode, st.st_uid, st.st_gid, 2) {
                r = -13;
            }
        }
    }
    r
}

/// Ruta absoluta y normalizada de `raw` (relativa al cwd) en `buf`, para las
/// llamadas que trabajan con la ruta tal como llega.
fn ruta_absoluta<'a>(raw: &str, buf: &'a mut [u8; 256]) -> &'a str {
    let n = resolver_con_cwd(raw, buf);
    core::str::from_utf8(&buf[..n]).unwrap_or("")
}

fn sys_rename(old_ptr: usize, new_ptr: usize) -> i32 {
    if !verify_user_string(old_ptr, 256) || !verify_user_string(new_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut old_buf = [0u8; 256];
    let mut new_buf = [0u8; 256];
    let old_path = match read_user_path(old_ptr, &mut old_buf) {
        Some(s) => s,
        None => return -14,
    };
    let new_path = match read_user_path(new_ptr, &mut new_buf) {
        Some(s) => s,
        None => return -14,
    };

    if old_path.is_empty() || new_path.is_empty() {
        return -2; // -ENOENT
    }

    // [CICLO 47] POSIX: rename entre sistemas de ficheros distintos (ramfs /tmp
    // <-> FAT32) no mueve datos: devuelve EXDEV y el usuario copia+borra.
    if vfs::es_ruta_fs(old_path) != vfs::es_ruta_fs(new_path) {
        return -18; // -EXDEV
    }
    if vfs::es_ruta_fs(old_path) && vfs::es_ruta_fs(new_path) {
        // [CICLO 51] contrato `SistemaDeFicheros`; entre montajes distintos, EXDEV
        let (tipo_old, idx_old) = vfs::resolve_fs(old_path);
        let (tipo_new, idx_new) = vfs::resolve_fs(new_path);
        if idx_old != idx_new && (tipo_old != vfs::FsType::RamFs || tipo_new != vfs::FsType::RamFs) {
            return -18; // -EXDEV: montajes distintos (ramfs comparte una sola instancia)
        }
        // [T-189] Después de EXDEV, como Linux (`do_renameat2` mira el montaje
        // antes que `may_delete`/`may_create`).
        let r = permiso_renombrar(old_path, new_path);
        if r != 0 { return r; }
        return match vfs::con_fs(old_path, |fs| fs.renombrar(old_path, new_path)) { Some(Ok(())) => 0, Some(Err(e)) => -e, None => -2 };
    }

    sin_raiz(old_path);
    -19
}

fn sys_nanosleep(req_ptr: usize, rem_ptr: usize, current_rsp: u64) -> (i64, u64) {
    if !verify_user_buffer(req_ptr, core::mem::size_of::<Timespec>()) {
        return (-14, 0); // -EFAULT
    }
    let mut req = Timespec::default();
    let req_bytes = crate::mem::plain::as_bytes_mut(&mut req);
    if paging::copy_from_user(req_bytes, req_ptr, core::mem::size_of::<Timespec>()).is_err() {
        return (-14, 0);
    }

    if req.tv_sec < 0 || req.tv_nsec < 0 || req.tv_nsec >= 1_000_000_000 {
        return (-22, 0); // -EINVAL
    }

    // [2.2.0] Con el reloj en nanosegundos se nota el trozo de tick ya
    // transcurrido: el plazo se cuenta desde AHORA, no desde el último tick
    // (antes `nanosleep(15 ms)` podía durar 11 ms medidos con clock_gettime).
    let req_ns = (req.tv_sec as u64).saturating_mul(1_000_000_000).saturating_add(req.tv_nsec as u64);
    let total_ticks = crate::time::pit::ticks_relativos(req_ns);

    if total_ticks == 0 {
        return (0, 0);
    }

    // [2.2.0] Como Linux: `rem` sólo se escribe si una señal interrumpe el
    // sueño (-EINTR); antes se ponía a cero siempre y el corte devolvía 0.
    let rem = if rem_ptr != 0 && verify_user_buffer(rem_ptr, core::mem::size_of::<Timespec>()) { rem_ptr } else { 0 };
    let fin = crate::time::pit::ticks().wrapping_add(total_ticks);
    sueno::dormir_hasta(fin, req_ptr, rem, current_rsp)
}

fn sys_time(tloc_ptr: usize) -> i64 {
    // Tiempo de pared real (RTC CMOS + PIT), no el uptime.
    let sec = crate::time::rtc::now_epoch();
    if tloc_ptr != 0 && verify_user_buffer(tloc_ptr, core::mem::size_of::<i64>()) {
        let sec_bytes = sec.to_le_bytes();
        let _ = paging::copy_to_user(tloc_ptr, &sec_bytes);
    }
    sec
}

fn sys_mkdir(path_ptr: usize, mode: u32) -> i64 {
    if !verify_user_string(path_ptr, 256) { return -14; }
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n) => n,
        Err(()) => return -14,
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    let raw_rel = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    let actual_len = if raw_rel.is_empty() { 0 } else { resolver_con_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux

    // [CICLO 49 / T1] `mkdir -p` de busybox recorre los componentes y espera
    // -EEXIST (17) para los que ya existen (incluida "/"); -1 (EPERM) lo aborta.
    if path == "/" || stat_path_internal(path).is_ok() {
        return -17;
    }
    let r = permiso_padre(&Credencial::ficheros(), path); // [T-189]
    if r != 0 { return r as i64; }
    if vfs::es_ruta_fs(path) {
        // [CICLO 51] contrato `SistemaDeFicheros`: EEXIST / ENOENT / ENOTDIR / ENOSPC exactos
        // [T-189] El modo pedido (permisos y sticky) menos la umask, como
        // Linux; antes siempre 0777 & !umask (ramfs) o 0755 (ext2).
        let m = mode & 0o1777 & !process::current_umask();
        return match vfs::con_fs(path, |fs| fs.crear_directorio(path, m).and_then(|()| if m == 0 { fs.cambiar_modo(path, 0) } else { Ok(()) })) { Some(Ok(())) => 0, Some(Err(e)) => -(e as i64), None => -2 };
    }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    sin_raiz(path);
    -19i64
}

fn sys_ftruncate(fd: i32, length: i64) -> i64 {
    if length < 0 { return -22; } // -EINVAL
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let entry = match process::fd_get_mut(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };

    match &mut entry.fd_type {
        process::FdType::FsFile(ref mut info) => {
            let path = match core::str::from_utf8(&info.path[..info.path_len]) {
                Ok(s) => s,
                Err(_) => return -14,
            };
            // [CICLO 51] contrato `SistemaDeFicheros`
            match vfs::con_fs(path, |fs| fs.truncar(path, length as u64)) {
                Some(Ok(())) => { info.size = length as u64; 0 }
                Some(Err(e)) => -(e as i64),
                None => -2,
            }
        }
        _ => -22, // EINVAL: fd does not refer to a regular file
    }
}

fn sys_truncate(path_ptr: usize, length: i64) -> i64 {
    if length < 0 { return -22; } // -EINVAL
    if !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux
    let r = permiso_fichero(&Credencial::ficheros(), path, 2); // [T-189] w en el fichero
    if r != 0 { return r as i64; }
    if vfs::es_ruta_fs(path) {
        // [CICLO 51] contrato `SistemaDeFicheros`
        return match vfs::con_fs(path, |fs| fs.truncar(path, length as u64)) { Some(Ok(())) => 0, Some(Err(e)) => -(e as i64), None => -2 };
    }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    sin_raiz(path);
    -19
}

fn sys_rmdir(path_ptr: usize) -> i32 {
    if !verify_user_string(path_ptr, 256) {
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux (antes -EINVAL)
    if path == "/" || path == "/tmp" {
        return -22;
    }
    let r = permiso_borrar(&Credencial::ficheros(), path); // [T-189]
    if r != 0 { return r; }

    if vfs::es_ruta_fs(path) {
        // [CICLO 51] contrato `SistemaDeFicheros`: ENOENT / ENOTDIR / ENOTEMPTY exactos
        return match vfs::con_fs(path, |fs| fs.eliminar_directorio(path)) { Some(Ok(())) => 0, Some(Err(e)) => -e, None => -2 };
    }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    sin_raiz(path);
    -19
}

fn sys_socket(domain: i32, sock_type: i32, protocol: i32) -> i64 {
    // [CICLO 50 / auditoria] errno discriminante: dominio desconocido -> EAFNOSUPPORT,
    // tipo desconocido -> EINVAL, tabla llena -> ENFILE, sin fd libre -> EMFILE.
    if domain != 1 && domain != 2 && domain != 10 { return -97; } // -EAFNOSUPPORT
    if sock_type != 1 && sock_type != 2 && sock_type != 5 { return -22; } // -EINVAL
    match crate::net::socket::socket_create(domain, sock_type, protocol) {
        Some(sock_id) => {
            let fd_entry = FdEntry::new(FdType::Socket(sock_id));
            if let Some(proc) = process::current_process() {
                if let Some(fd) = process::fd_alloc(proc, fd_entry) {
                    if serial::trace_enabled() {
                        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[SYS] SOCKET created fd=");
                            serial::write_usize(fd);
                            serial::write_str("\n");
                        }
                    }
                    return fd as i64;
                }
            }
            crate::net::socket::socket_close(sock_id);
            -24 // -EMFILE
        }
        None => -23, // -ENFILE
    }
}


// [CICLO 47-c] Lee `sun_path` de un sockaddr_un de usuario (family AF_UNIX=1).
fn leer_sockaddr_un(addr_ptr: usize, addrlen: u32) -> Option<alloc::vec::Vec<u8>> {
    if addrlen < 3 || addrlen as usize > 110 { return None; }
    let mut raw = [0u8; 110];
    let n = addrlen as usize;
    if paging::copy_from_user(&mut raw[..n], addr_ptr, n).is_err() { return None; }
    if u16::from_ne_bytes([raw[0], raw[1]]) != 1 { return None; }
    let mut fin = 2;
    while fin < n && raw[fin] != 0 { fin += 1; }
    if fin == 2 { return None; }
    Some(raw[2..fin].to_vec())
}

/// [T-223] `sun_path` de usuario resuelta contra el cwd (y la raíz propia),
/// como la busca Linux: bind y connect con la misma ruta, relativa o absoluta,
/// dan con el mismo socket. Antes se usaba la ruta tal cual.
fn ruta_unix(raw: &[u8], buf: &mut [u8; 256]) -> Option<usize> {
    let raw = core::str::from_utf8(raw).ok()?;
    Some(resolver_con_cwd(raw, buf))
}

/// [T-223] Lo que Linux mira antes de crear el nodo de un bind AF_UNIX y en su
/// orden (`filename_create` y `may_create`): búsqueda en cada directorio del
/// camino (EACCES), un padre que exista (ENOENT) y sea un directorio
/// (ENOTDIR), la ruta libre (EADDRINUSE con cualquier fichero, también un
/// enlace roto, antes que los permisos), sistema de solo lectura (EROFS) y
/// escritura y búsqueda en el padre (EACCES).
fn permiso_bind_unix(path: &str) -> i32 {
    let c = Credencial::ficheros();
    let r = permiso_camino(&c, path);
    if r != 0 { return r; }
    match stat_path_internal(padre_de(path)) {
        Ok(st) if !es_dir_st(&st) => return -20, // -ENOTDIR
        Ok(_) => {}
        Err(e) if es_reintento(e) => return -11,
        Err(_) => return -2, // -ENOENT
    }
    match lstat_path_internal(path) {
        Ok(_) => return -98, // -EADDRINUSE
        Err(e) if es_reintento(e) => return -11,
        Err(_) => {}
    }
    if solo_lectura(path) || vfs::con_fs(path, |_| ()).is_none() { return -30; } // -EROFS
    permiso_padre(&c, path)
}

fn sys_bind(fd: i32, addr_ptr: usize, addrlen: u32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    // [T-104] Como Linux, el descriptor se mira antes que la dirección: cerrado → -EBADF,
    // abierto pero sin ser un socket (una tubería, un fichero) → -ENOTSOCK (antes, -1).
    match process::current_process().and_then(|p| process::fd_get(p, fd as usize).map(|e| e.fd_type)) {
        None => return -9,
        Some(FdType::Socket(_)) | Some(FdType::SocketPairEnd { .. }) => {}
        Some(_) => return -88,
    }
    // [CICLO 47-c] AF_UNIX con nombre
    if let Some(proc) = process::current_process() {
        if let Some(entry) = process::fd_get(proc, fd as usize) {
            if let FdType::Socket(sock_id) = entry.fd_type {
                if crate::net::socket::socket_domain(sock_id) == 1 {
                    if !verify_user_buffer(addr_ptr, addrlen as usize) { return -14; }
                    let Some(cruda) = leer_sockaddr_un(addr_ptr, addrlen) else { return -22; };
                    let mut buf = [0u8; 256];
                    let Some(n) = ruta_unix(&cruda, &mut buf) else { return -22; };
                    let path = core::str::from_utf8(&buf[..n]).unwrap_or("");
                    let r = permiso_bind_unix(path);
                    if r != 0 { return r as i64; }
                    let modo = 0o777 & !process::current_umask();
                    return match crate::net::socket::unix_bind(sock_id, path.as_bytes(), modo) { Ok(()) => 0, Err(e) => e as i64 };
                }
            }
        }
    }
    if addrlen < 8 { return -22; } // -EINVAL
    if !verify_user_buffer(addr_ptr, addrlen as usize) {
        return -14; // -EFAULT
    }
    let mut saddr = [0u8; 16];
    let to_copy = (addrlen as usize).min(16);
    if paging::copy_from_user(&mut saddr[..to_copy], addr_ptr, to_copy).is_err() {
        return -14;
    }
    let port = u16::from_be_bytes([saddr[2], saddr[3]]);
    // [T-163, RFC-0025] Como Linux (CAP_NET_BIND_SERVICE, ip_unprivileged_port_start
    // = 1024): un puerto entre 1 y 1023 es de root; sin él, EACCES.
    if port != 0 && port < 1024 && process::current_euid() != 0 {
        return -13; // -EACCES
    }

    if let Some(proc) = process::current_process() {
        if let Some(entry) = process::fd_get(proc, fd as usize) {
            if let FdType::Socket(sock_id) = entry.fd_type {
                // [T-188] Puerto ocupado: EADDRINUSE (antes -1, y antes aún, 0).
                if let Err(e) = crate::net::socket::socket_bind(sock_id, port) { return e as i64; }
                {
                    if serial::trace_enabled() {
                        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[SYS] SOCKET fd=");
                            serial::write_usize(fd as usize);
                            serial::write_str(" bound to port ");
                            serial::write_usize(port as usize);
                            serial::write_str("\n");
                        }
                    }
                    return 0;
                }
            }
        }
    }
    -1
}

/// [T-241] Tope de lo que una llamada de socket copia al núcleo de una vez.
/// En flujo (TCP, AF_UNIX) el resto es una cuenta corta, como en Linux; en
/// recepción, una lectura corta.
const SOCKET_IO_MAX: usize = 64 * 1024;
/// [T-241] Carga útil máxima de un datagrama UDP sobre IPv4 (65535 − 8 − 20).
const UDP_MAX_PAYLOAD: usize = 65_507;

/// [T-241] Longitud que se copia al enviar por el socket `sock_id`: un datagrama
/// que no cabe en uno solo es EMSGSIZE (no se trocea en silencio); en flujo se
/// acota a SOCKET_IO_MAX.
fn socket_send_len(sock_id: usize, len: usize) -> Result<usize, i64> {
    if crate::net::socket::socket_is_dgram(sock_id) && len > UDP_MAX_PAYLOAD {
        return Err(-90); // -EMSGSIZE
    }
    Ok(len.min(SOCKET_IO_MAX))
}

/// [T-241] Como `socket_send_len`, a partir del descriptor; lo que no es un
/// socket de red (extremo de `socketpair`, fd inválido) solo se acota.
fn bounded_send_len_for_fd(fd: i32, len: usize) -> Result<usize, i64> {
    let sock_id = process::current_process()
        .and_then(|proc| process::fd_get(proc, fd as usize))
        .and_then(|entry| match entry.fd_type { FdType::Socket(id) => Some(id), _ => None });
    match sock_id {
        Some(id) => socket_send_len(id, len),
        None => Ok(len.min(SOCKET_IO_MAX)),
    }
}

/// [T-241] Trozo de ceros que `fallocate` escribe cada vez (estático: ni
/// montón ni pila del núcleo).
static ZERO_CHUNK: [u8; 16 * 1024] = [0; 16 * 1024];

/// [T-241] Extiende `path` con ceros de `from` a `to`, por trozos de ZERO_CHUNK.
/// Si el sistema de ficheros se llena (o el fichero pasa del tope del ramfs),
/// -ENOSPC, como un tmpfs lleno; lo ya escrito se queda.
fn append_zeroes(path: &str, from: usize, to: usize) -> i64 {
    let mut pos = from;
    while pos < to {
        let chunk = (to - pos).min(ZERO_CHUNK.len());
        match vfs::escribir_fs(path, pos as u64, &ZERO_CHUNK[..chunk]) {
            Ok(written) if written > 0 => pos += written,
            _ => return -28, // -ENOSPC
        }
    }
    0
}

fn sys_sendto(
    fd: i32,
    buf_ptr: usize,
    len: usize,
    flags: i32,
    dest_addr_ptr: usize,
    addrlen: u32,
) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    // [T-043] POSIX: sendto de longitud 0 es una operación válida (incluso con
    // búfer NULL) y devuelve 0. Antes devolvía -14 (-EFAULT).
    if len == 0 {
        return 0;
    }
    if !verify_user_buffer(buf_ptr, len) {
        return -14;
    }
    // [T-241] Antes se reservaba `len` entero, lo que pidiera el usuario: el
    // fuzzer de T-225 tiró el núcleo con 2 GiB. Ahora la copia se acota.
    let len = match bounded_send_len_for_fd(fd, len) { Ok(n) => n, Err(e) => return e };
    let mut payload = alloc::vec![0u8; len];
    if paging::copy_from_user(&mut payload, buf_ptr, len).is_err() {
        return -14;
    }

    let mut dst_ip = crate::net::IpAddr::V4([10, 0, 2, 2]);
    let mut dst_port = 80u16;

    if dest_addr_ptr != 0 && addrlen >= 8 {
        let mut saddr = [0u8; 28];
        let to_copy = (addrlen as usize).min(28);
        if paging::copy_from_user(&mut saddr[..to_copy], dest_addr_ptr, to_copy).is_ok() {
            let family = u16::from_le_bytes([saddr[0], saddr[1]]);
            dst_port = u16::from_be_bytes([saddr[2], saddr[3]]);
            if family == 10 && to_copy >= 24 {
                // [IPv6 REAL] sockaddr_in6: dirección en [8..24]
                let mut a = [0u8; 16]; a.copy_from_slice(&saddr[8..24]);
                dst_ip = crate::net::IpAddr::V6(crate::net::ipv6::Ipv6Addr(a));
            } else {
                dst_ip = crate::net::IpAddr::V4([saddr[4], saddr[5], saddr[6], saddr[7]]);
            }
        }
    }

    if let Some(proc) = process::current_process() {
        if let Some(entry) = process::fd_get(proc, fd as usize) {
            // [D-BUS] sendto() sobre un extremo AF_UNIX ya aceptado: caia en el
            // `-1` final (ni siquiera EINVAL) y libdbus lo tomaba por un fallo
            // sin traza. Se escribe en la tuberia del par, que es lo que es.
            if let FdType::SocketPairEnd { write_pipe, .. } = entry.fd_type {
                // [T-043] Misma semántica que sys_write (PipeWrite) y que Linux
                // send(2): cuenta por byte real (un parcial nunca se pierde),
                // SIGPIPE+EPIPE sin lectores salvo MSG_NOSIGNAL (0x4000),
                // O_NONBLOCK/MSG_DONTWAIT (0x40) con cuenta corta o -EAGAIN, y
                // espera de espacio interrumpible por señales. Antes: flags
                // ignorados, cuenta por trozo de 128 (parciales perdidos) y
                // espera muda de hasta 10 minutos.
                let sin_sigpipe = (flags & 0x4000) != 0; // MSG_NOSIGNAL
                if !process::pipe_has_readers(write_pipe) {
                    if !sin_sigpipe {
                        crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                        crate::process::signals::note_sigpipe();
                    }
                    return -32; // -EPIPE
                }
                let no_bloqueante = (flags & 0x40) != 0 || process::fd_no_bloqueante(&entry);
                let mut escrito = 0usize;
                let mut kbuf = [0u8; 128];
                while escrito < payload.len() {
                    let trozo = (payload.len() - escrito).min(128);
                    kbuf[..trozo].copy_from_slice(&payload[escrito..escrito + trozo]);
                    for i in 0..trozo {
                        if !process::pipe_write_byte(write_pipe, kbuf[i]) {
                            if !process::pipe_has_readers(write_pipe) {
                                if !sin_sigpipe {
                                    crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                    crate::process::signals::note_sigpipe();
                                }
                                return if escrito > 0 { escrito as i64 } else { -32 };
                            }
                            if no_bloqueante {
                                return if escrito == 0 { -11 } else { escrito as i64 };
                            }
                            let tope = crate::time::pit::ticks().wrapping_add(TOPE_BLOQUEO_TICKS);
                            while !process::pipe_has_space(write_pipe)
                                && process::pipe_has_readers(write_pipe)
                                && crate::time::pit::ticks() < tope
                                && !crate::process::signals::senal_interrumpe() {
                                crate::process::scheduler::wait_hlt_preemptible();
                            }
                            if !process::pipe_has_readers(write_pipe) {
                                if !sin_sigpipe {
                                    crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                    crate::process::signals::note_sigpipe();
                                }
                                return if escrito > 0 { escrito as i64 } else { -32 };
                            }
                            if !process::pipe_write_byte(write_pipe, kbuf[i]) {
                                // Sin espacio: cuenta corta si ya hubo escritura.
                                return if escrito == 0 { -4 } else { escrito as i64 };
                            }
                        }
                        escrito += 1;
                    }
                }
                return escrito as i64;
            }
            if let FdType::Socket(sock_id) = entry.fd_type {
                if dest_addr_ptr == 0 {
                    return match crate::net::socket::socket_write(sock_id, &payload) {
                        Ok(sent) => sent as i64,
                        Err(e) => e as i64,
                    };
                } else {
                    match crate::net::socket::socket_sendto(sock_id, &payload, dst_ip, dst_port) {
                        Ok(sent) => return sent as i64,
                        // [2.1.1] Sin tarjeta: ENETUNREACH (como Linux sin ruta),
                        // no EINVAL, para que el programa pueda explicarlo.
                        Err(e) if e == crate::drivers::net::nic::ERR_SIN_NIC => return -101,
                        Err(_) => return -22,
                    }
                }
            }
        }
    }
    -1
}

fn sys_recvfrom(
    fd: i32,
    buf_ptr: usize,
    len: usize,
    flags: i32,
    src_addr_ptr: usize,
    addrlen_ptr: usize,
) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; } // -EBADF
    if len > 0 && !verify_user_buffer(buf_ptr, len) {
        return -14; // -EFAULT
    }

    if let Some(proc) = process::current_process() {
        if let Some(entry) = process::fd_get(proc, fd as usize) {
            // [D-BUS / AF_UNIX] GIO/GDBus lee respuestas AUTH y mensajes sobre
            // sockets AF_UNIX mediante recv()/recvfrom() (syscall 45), simétrico
            // a sendto() (syscall 44). Antes caía al -9 (-EBADF) final.
            if let FdType::SocketPairEnd { .. } = entry.fd_type {
                if src_addr_ptr != 0 && addrlen_ptr != 0 {
                    let _ = paging::copy_to_user(addrlen_ptr, &0u32.to_le_bytes());
                }
                if len == 0 { return 0; }
                let (r, _) = sys_read_impl(fd, buf_ptr, len, 0, (flags & 0x40) != 0, false);
                return r;
            }
            if len == 0 {
                return -14;
            }
            if let FdType::Socket(sock_id) = entry.fd_type {
                crate::net::poll();

                // [T-241] Lectura corta antes que reservar lo que pida el usuario;
                // ningún datagrama ni trozo de TCP pasa de SOCKET_IO_MAX.
                let mut kbuf = alloc::vec![0u8; len.min(SOCKET_IO_MAX)];
                // [IPv6] Para UDP se espera aquí (hasta 5 s) con `socket_recvfrom`, que
                // conserva la dirección de origen (IPv4 o IPv6) del datagrama; antes la
                // espera caía en `socket_read` y el origen se perdía (sockaddr a ceros).
                let mut primero = crate::net::socket::socket_recvfrom(sock_id, &mut kbuf);
                if primero.is_none() && (flags & 0x40) == 0 && crate::net::socket::socket_is_dgram(sock_id) {
                    let inicio = crate::time::pit::ticks();
                    while primero.is_none() {
                        let e = crate::net::socket::socket_take_error(sock_id);
                        if e != 0 { return e as i64; }
                        if crate::time::pit::ticks().wrapping_sub(inicio) > 500 { return -11; }
                        crate::process::scheduler::wait_hlt_preemptible();
                        crate::net::poll();
                        primero = crate::net::socket::socket_recvfrom(sock_id, &mut kbuf);
                    }
                }
                if let Some((n, src_ip, src_port)) = primero {
                    if paging::copy_to_user(buf_ptr, &kbuf[..n]).is_err() {
                        return -14;
                    }
                    if src_addr_ptr != 0 && addrlen_ptr != 0 {
                        match src_ip {
                            crate::net::IpAddr::V4(a4) => {
                                let mut saddr = [0u8; 16];
                                saddr[0] = 2; // AF_INET lo
                                saddr[1] = 0; // AF_INET hi
                                saddr[2] = (src_port >> 8) as u8;
                                saddr[3] = (src_port & 0xFF) as u8;
                                saddr[4..8].copy_from_slice(&a4);
                                let _ = paging::copy_to_user(src_addr_ptr, &saddr);
                                let sixteen = 16u32;
                                let _ = paging::copy_to_user(addrlen_ptr, &sixteen.to_le_bytes());
                            }
                            crate::net::IpAddr::V6(a6) => {
                                // [IPv6 REAL] sockaddr_in6 sólo si el usuario reservó 28 bytes
                                let mut cap = [0u8; 4];
                                let _ = paging::copy_from_user(&mut cap, addrlen_ptr, 4);
                                if u32::from_le_bytes(cap) >= 28 {
                                    let mut saddr = [0u8; 28];
                                    saddr[0] = 10; saddr[2] = (src_port >> 8) as u8; saddr[3] = (src_port & 0xFF) as u8;
                                    saddr[8..24].copy_from_slice(&a6.0);
                                    let _ = paging::copy_to_user(src_addr_ptr, &saddr);
                                    let _ = paging::copy_to_user(addrlen_ptr, &28u32.to_le_bytes());
                                }
                            }
                        }
                    }
                    return n as i64;
                }

                if (flags & 0x40) != 0 {
                    return -11; // -EAGAIN
                }

                // [FRENTE B] Lectura TCP bloqueante real: se procesa la red
                // hasta que haya datos, llegue el FIN (EOF = 0) o venza el
                // plazo de 5 s (-EAGAIN). Con MSG_DONTWAIT se devuelve al instante.
                let inicio = crate::time::pit::ticks();
                let mut resultado = crate::net::socket::socket_read(sock_id, &mut kbuf);
                while let Err(-11) = resultado {
                    // [IPv6] ICMPv6 destino inalcanzable → error inmediato (no 5 s de espera)
                    let e = crate::net::socket::socket_take_error(sock_id);
                    if e != 0 { return e as i64; }
                    if crate::time::pit::ticks().wrapping_sub(inicio) > 500 { break; }
                    crate::process::scheduler::wait_hlt_preemptible();
                    crate::net::poll();
                    resultado = crate::net::socket::socket_read(sock_id, &mut kbuf);
                }
                match resultado {
                    Ok(n) => {
                        if paging::copy_to_user(buf_ptr, &kbuf[..n]).is_err() {
                            return -14;
                        }
                        if src_addr_ptr != 0 && addrlen_ptr != 0 {
                            let (src_ip, src_port) = crate::net::socket::socket_get_peer(sock_id).unwrap_or(([0,0,0,0], 0));
                            let mut saddr = [0u8; 16];
                            saddr[0] = 2; // AF_INET lo
                            saddr[1] = 0; // AF_INET hi
                            saddr[2] = (src_port >> 8) as u8;
                            saddr[3] = (src_port & 0xFF) as u8;
                            saddr[4..8].copy_from_slice(&src_ip);
                            let _ = paging::copy_to_user(src_addr_ptr, &saddr);
                            let sixteen = 16u32;
                            let _ = paging::copy_to_user(addrlen_ptr, &sixteen.to_le_bytes());
                        }
                        return n as i64;
                    }
                    Err(e) => {
                        if (flags & 0x40) != 0 {
                            return -11; // -EAGAIN
                        }
                        return e as i64;
                    }
                }
            }
        }
    }
    -9
}

// ── SYS_INIT_MODULE ──────────────────────────────────────────────────────
//
// [2.2.0] Carga de módulos con las reglas de Linux (kernel/module/main.c):
//   * sin CAP_SYS_MODULE (en Portix, euid != 0) -> -EPERM ANTES de mirar nada
//     más. Antes cualquier proceso podía meter código en el Ring 0;
//   * imagen menor que una cabecera ELF -> -ENOEXEC; puntero ilegible -> -EFAULT;
//     ELF no válido -> -ENOEXEC; símbolo sin resolver -> -ENOENT; sin memoria ->
//     -ENOMEM; nombre ya cargado -> -EEXIST; el init devuelve < 0 -> ese valor.
//     Antes todo fallo era un -1 genérico (que además se leía como EPERM).
// En la ABI nativa de Portix el tercer argumento es el NOMBRE del módulo (Linux
// lo usa para los parámetros; los módulos de Portix no tienen `.modinfo`).

/// Tope de imagen (Linux no tiene; aquí es memoria del núcleo sin paginar).
const LKM_TAM_MAX: usize = 16 * 1024 * 1024;

fn puede_cargar_modulos() -> bool { process::current_euid() == 0 }

fn errno_lkm(e: &str) -> i64 {
    match e {
        "Out of memory allocating module space" => -12,          // ENOMEM
        "Unresolved external symbol" => -2,                       // ENOENT (Unknown symbol)
        "Module already loaded" => -17,                           // EEXIST
        "init_module failed" => {
            let r = crate::lkm::ULTIMO_RET_INIT.load(core::sync::atomic::Ordering::Relaxed);
            if r < 0 { r as i64 } else { -22 }
        }
        _ => -8,                                                  // ENOEXEC: ELF no válido
    }
}

fn cargar_modulo(img: &[u8], nombre: Option<&str>) -> i64 {
    match crate::lkm::load_module(img, nombre) {
        Ok(_) => 0,
        Err(e) => {
            serial::write_str("[SYSCALL] carga de modulo fallida: ");
            serial::write_str(e);
            serial::write_str("\n");
            errno_lkm(e)
        }
    }
}

fn sys_init_module(img_ptr: usize, len: usize, param_ptr: usize) -> i64 {
    if !puede_cargar_modulos() { return -1; }                      // EPERM
    if len < core::mem::size_of::<crate::lkm::Elf64Ehdr>() { return -8; } // ENOEXEC
    if !verify_user_buffer(img_ptr, len) { return -14; }
    if len > LKM_TAM_MAX { return -12; }
    let mut kbuf = alloc::vec![0u8; len];
    if paging::copy_from_user(&mut kbuf, img_ptr, len).is_err() {
        return -14;
    }

    let mut name_buf = [0u8; 64];
    let mut mod_name_opt = None;
    if param_ptr != 0 && verify_user_string(param_ptr, 64) {
        if let Ok(n) = paging::copy_from_user(&mut name_buf, param_ptr, 64) {
            let act_len = name_buf.iter().position(|&b| b == 0).unwrap_or(n);
            if let Ok(s) = core::str::from_utf8(&name_buf[..act_len]) {
                if !s.is_empty() {
                    mod_name_opt = Some(s);
                }
            }
        }
    }

    cargar_modulo(&kbuf, mod_name_opt)
}

// ── SYS_DELETE_MODULE ────────────────────────────────────────────────────

fn sys_delete_module(name_ptr: usize, _flags: u32) -> i64 {
    // [2.2.0] Linux: sin CAP_SYS_MODULE -> -EPERM antes de leer el nombre.
    if !puede_cargar_modulos() { return -1; }
    if !verify_user_string(name_ptr, 64) {
        return -14;
    }
    let mut name_buf = [0u8; 64];
    let n = match paging::copy_from_user(&mut name_buf, name_ptr, 64) {
        Ok(n) => n,
        Err(_) => return -14,
    };
    let act_len = name_buf.iter().position(|&b| b == 0).unwrap_or(n);
    let Ok(mod_name) = core::str::from_utf8(&name_buf[..act_len]) else {
        return -14;
    };

    match crate::lkm::unload_module(mod_name) {
        Ok(_) => 0,
        Err(e) => {
            serial::write_str("[SYSCALL] sys_delete_module error: ");
            serial::write_str(e);
            serial::write_str("\n");
            -2 // -ENOENT: modulo no cargado
        }
    }
}

// ── SYS_QUERY_MODULE ─────────────────────────────────────────────────────

fn sys_query_module(buf_ptr: usize, buf_len: usize) -> i64 {
    if !verify_user_buffer(buf_ptr, buf_len) || buf_len == 0 {
        return -14;
    }
    let text = crate::lkm::list_modules_text();
    let bytes = text.as_bytes();
    let to_copy = bytes.len().min(buf_len);
    if paging::copy_to_user(buf_ptr, &bytes[..to_copy]).is_err() {
        return -14;
    }
    to_copy as i64
}

// ── SYS_GET_MOUSE & SYS_POLL_KEY ─────────────────────────────────────────

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct UserMouseEvent {
        pub x: i32,
        pub y: i32,
        pub buttons: u8,
        // [T-224] Relleno explícito (el que antes ponía el compilador): `Plain` no admite huecos.
        pub _pad0: [u8; 3],
        pub scroll_delta: i32,
    }
}

/// [T-171, RFC-0004] El ratón y el teclado globales son hardware: solo root,
/// como IOPORT y el resto (opción (a) de RFC-0004; la concesión por dispositivo
/// de T-139 lo afinará). Antes cualquier proceso leía lo que tecleaba otro
/// usuario. Se comprueba antes de tocar el búfer.
fn sys_get_mouse(ptr: usize) -> i64 {
    if !puede_tocar_hardware() { return -1; } // -EPERM
    if !verify_user_buffer(ptr, core::mem::size_of::<UserMouseEvent>()) {
        return -14;
    }
    crate::drivers::input::mouse::poll_global_mouse();
    let guard = crate::drivers::input::mouse::GLOBAL_MOUSE.lock();
    let ev = UserMouseEvent {
        x: guard.x,
        y: guard.y,
        buttons: guard.buttons,
        _pad0: [0; 3],
        scroll_delta: guard.scroll_delta,
    };
    drop(guard);

    let bytes = crate::mem::plain::as_bytes(&ev);
    if paging::copy_to_user(ptr, bytes).is_err() {
        return -14;
    }
    0
}

crate::mem::plain::plain_struct! {
    /// SYS_FB_INFO: copia a Ring 3 el modo REAL del LFB (leído del hardware VBE/VESA).
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct UserFbInfo { pub phys: u64, pub width: u32, pub height: u32, pub bpp: u32, pub pitch: u32 }
}

fn sys_fb_info(ptr: usize) -> i64 {
    if !verify_user_buffer(ptr, core::mem::size_of::<UserFbInfo>()) { return -14; }
    let m = *crate::graphics::driver::framebuffer::FB_MODE.lock();
    if m.width == 0 { return -19; } // ENODEV: sin framebuffer lineal
    let info = UserFbInfo { phys: m.phys, width: m.width as u32, height: m.height as u32, bpp: m.bpp as u32, pitch: m.pitch as u32 };
    let bytes = crate::mem::plain::as_bytes(&info);
    if paging::copy_to_user(ptr, bytes).is_err() { return -14; }
    0
}

fn sys_poll_key() -> i64 {
    // Devuelve el byte leido o -1 como centinela de "sin tecla" (no es errno; la prueba 2296 lo exige exacto).
    // [T-171, RFC-0004] Solo root, como GET_MOUSE. Sin euid 0, EACCES y no
    // EPERM: EPERM es -1, el centinela de «sin tecla» (decisión del 2026-12-08).
    // Se comprueba antes de leer: un proceso sin root no consume la tecla.
    if !puede_tocar_hardware() { return -13; } // -EACCES
    // 1. Check serial COM1
    if let Some(b) = crate::process::tty_read_byte() {
        let ch = if b == b'\r' { b'\n' } else { b };
        return ch as i64;
    }
    // 2. Anillo del teclado: [T-247] quien lo lee se queda con él hasta que
    // sale, y con otro dueño vivo no hay tecla para este proceso.
    if !claim_keyboard(process::current_pid()) { return -1; }
    while let Some(translated) = next_ring3_key() {
        let ch: u8 = match translated {
            Some(Key::Char(c)) => c,
            Some(Key::Enter) => b'\n',
            Some(Key::Backspace) => 0x08,
            Some(Key::Tab) => b'\t',
            Some(Key::Escape) => 0x1B,
            _ => 0,
        };
        if ch != 0 { return ch as i64; }
    }
    -1
}

fn check_fd_poll(proc: &process::Process, fd: i32, events: i16) -> i16 {
    if fd < 0 {
        return 0; // POSIX ignores negative fd
    }
    let ufd = fd as usize;
    if ufd >= process::MAX_FDS {
        return POLLNVAL;
    }
    let entry = match &process::tabla_fds(proc)[ufd] {
        Some(e) => e,
        None => return POLLNVAL,
    };

    let mut revents = 0i16;

    match entry.fd_type {
        process::FdType::Stdin => {
            if events & POLLIN != 0 && stdin_tiene_datos() { revents |= POLLIN; }
        }
        process::FdType::Stdout | process::FdType::Stderr => {
            revents |= POLLOUT;
        }
        process::FdType::FsFile(_) | process::FdType::ProcFile(_) => {
            revents |= POLLIN | POLLOUT;
        }
        process::FdType::Device(info) => {
            match info.dev_type {
                process::DeviceType::Kbd => {
                    if crate::drivers::serial::rx_ready() {
                        revents |= POLLIN;
                    }
                }
                process::DeviceType::Drm => {
                    if crate::drivers::gpu::drm_device::tiene_eventos(info.pos) { revents |= POLLIN; }
                }
                process::DeviceType::Null | process::DeviceType::Bloque(_) | process::DeviceType::Zero | process::DeviceType::Urandom | process::DeviceType::Dsp | process::DeviceType::Tty => {
                    revents |= POLLIN | POLLOUT;
                }
            }
        }
        process::FdType::PipeRead(pipe_id) => {
            let ptab = process::PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get(pipe_id as usize) {
                if !p.in_use {
                    revents |= POLLHUP;
                } else {
                    if p.count > 0 {
                        revents |= POLLIN;
                    }
                    if p.writers == 0 {
                        revents |= POLLHUP;
                    }
                }
            } else {
                revents |= POLLNVAL;
            }
        }
        process::FdType::PipeWrite(pipe_id) => {
            let ptab = process::PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get(pipe_id as usize) {
                if !p.in_use || p.readers == 0 {
                    revents |= POLLERR;
                } else if p.count < process::PIPE_BUF_SIZE {
                    revents |= POLLOUT;
                }
            } else {
                revents |= POLLNVAL;
            }
        }
        process::FdType::Socket(sock_id) => {
            let (can_read, can_write) = crate::net::socket::socket_poll_status(sock_id);
            if can_read {
                revents |= POLLIN;
            }
            if can_write {
                revents |= POLLOUT;
            }
        }
        process::FdType::SocketPairEnd { read_pipe, write_pipe } => {
            let ptab = process::PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get(read_pipe as usize) {
                if p.count > 0 {
                    revents |= POLLIN;
                }
                if p.writers == 0 {
                    revents |= POLLHUP;
                }
            }
            if let Some(p) = ptab.pipes.get(write_pipe as usize) {
                if p.count < process::PIPE_BUF_SIZE {
                    revents |= POLLOUT;
                }
                if p.readers == 0 {
                    revents |= POLLERR;
                }
            }
        }
        process::FdType::EventFd(id) => {
            let table = process::EVENTFD_TABLE.lock();
            if let Some(ef) = table.fds.get(id as usize) {
                if ef.val > 0 {
                    revents |= POLLIN;
                }
                if ef.val < u64::MAX - 1 {
                    revents |= POLLOUT;
                }
            }
        }
        process::FdType::Epoll(_) => {}
        process::FdType::TimerFd(id) => {
            let table = process::TIMERFD_TABLE.lock();
            if let Some(tf) = table.fds.get(id as usize) {
                let cur = crate::time::pit::ticks();
                if tf.expirations > 0 || (tf.expire_ticks > 0 && cur >= tf.expire_ticks) {
                    revents |= POLLIN;
                }
            }
        }
        process::FdType::SignalFd(id) => {
            let table = process::SIGNALFD_TABLE.lock();
            if let Some(sf) = table.fds.get(id as usize) {
                if (process::current_sig_pending() & sf.mask) != 0 {
                    revents |= POLLIN;
                }
            }
        }
        process::FdType::PtyMaster(id) => {
            let ptab = process::PTY_TABLE.lock();
            if let Some(pty) = ptab.ptys.get(id as usize) {
                let pipes = process::PIPE_TABLE.lock();
                if let Some(p) = pipes.pipes.get(pty.master_pipe as usize) {
                    if p.count > 0 { revents |= POLLIN; }
                }
                if let Some(p) = pipes.pipes.get(pty.slave_pipe as usize) {
                    if p.count < process::PIPE_BUF_SIZE { revents |= POLLOUT; }
                }
            }
        }
        process::FdType::PtySlave(id) => {
            let ptab = process::PTY_TABLE.lock();
            if let Some(pty) = ptab.ptys.get(id as usize) {
                let pipes = process::PIPE_TABLE.lock();
                if let Some(p) = pipes.pipes.get(pty.slave_pipe as usize) {
                    if p.count > 0 { revents |= POLLIN; }
                }
                if let Some(p) = pipes.pipes.get(pty.master_pipe as usize) {
                    if p.count < process::PIPE_BUF_SIZE { revents |= POLLOUT; }
                }
            }
        }
        process::FdType::PidFd(target_pid) => {
            if let Some(target) = process::process_by_pid(target_pid as u64) {
                if target.state == process::ProcessState::Dead || target.state == process::ProcessState::Zombie {
                    revents |= POLLIN;
                }
            } else {
                revents |= POLLIN | POLLHUP;
            }
        }
        process::FdType::Inotify(id) => {
            if process::inotify_has_events(id) { revents |= POLLIN; }
        }
        process::FdType::IoUring(_) | process::FdType::Mq(_) | process::FdType::Fanotify(_) => {
            revents |= POLLIN | POLLOUT;
        }
    }

    (revents & events) | (revents & (POLLERR | POLLHUP | POLLNVAL))
}

// Retirar TODAS las instancias RT ignoradas desbloqueadas antes de dormir.
// Las bloqueadas se preservan para sigtimedwait; las llegadas posteriores se
// descartan en signals.rs mientras sig_suspend_activo permanece marcado.
fn poll_descartar_ignoradas() {
    loop {
        let (pendientes, bloqueadas) = process::signals::pendientes_y_bloqueadas();
        let mut entregables = pendientes & !bloqueadas & !1u64;
        let mut retirada = false;
        while entregables != 0 {
            let sig = entregables.trailing_zeros();
            entregables &= !(1u64 << sig);
            let disp = process::signals::current_disposition(sig);
            if disp == process::signals::SIG_IGN || (disp == process::signals::SIG_DFL &&
                matches!(process::signals::default_action(sig), process::signals::DefaultAction::Ignore | process::signals::DefaultAction::Continue)) {
                let _ = process::signals::tomar_pendiente(1u64 << sig);
                retirada = true;
                break;
            }
        }
        if !retirada { break; }
    }
}

fn poll_restaurar_temporal() {
    if let Some(p) = process::current_process() {
        if p.sig_suspend_activo {
            p.sig_blocked = p.sig_suspend_prev;
            p.sig_suspend_activo = false;
        }
    }
}

// Núcleo compartido por poll/ppoll. None significa espera infinita; incluso con
// nfds=0 debe poder interrumpirse por una señal entregable. El reloj PIT tiene
// resolución de 10 ms y los plazos positivos se redondean hacia arriba.
// mascara_previa conserva la máscara anterior a ppoll; None indica que no hubo
// reemplazo y se debe mantener la actual.
fn poll_comun(fds_ptr: usize, nfds: usize, wait_ticks: Option<u64>, mascara_previa: Option<u64>) -> i32 {
    if nfds > 256 { return -22; } // límite actual de Portix
    let bytes_len = nfds * core::mem::size_of::<PollFd>();
    let mut kfds = alloc::vec![PollFd::default(); nfds];
    if bytes_len != 0 {
        if fds_ptr == 0 || !verify_user_buffer(fds_ptr, bytes_len) { return -14; }
        let bytes = crate::mem::plain::slice_as_bytes_mut(&mut kfds);
        if paging::copy_from_user(bytes, fds_ptr, bytes_len).is_err() { return -14; }
    }
    {
        let proc = match process::current_process() { Some(p) => p, None => return -3 };
        proc.sig_suspend_prev = mascara_previa.unwrap_or(proc.sig_blocked);
        proc.sig_suspend_activo = true;
    }
    let start = crate::time::pit::ticks();
    let rc = loop {
        let mut ready = 0;
        if nfds != 0 {
            let proc = match process::current_process() { Some(p) => p, None => break -3 };
            for pfd in &mut kfds {
                pfd.revents = check_fd_poll(proc, pfd.fd, pfd.events);
                if pfd.revents != 0 { ready += 1; }
            }
        }
        let elapsed = crate::time::pit::ticks().wrapping_sub(start);
        // Al igual que poll Linux, descriptores listos o plazo cero preceden a
        // la comprobación de señales; no escribir revents en la ruta EINTR.
        if ready != 0 || wait_ticks.map(|t| elapsed >= t).unwrap_or(false) {
            if bytes_len != 0 {
                let bytes = crate::mem::plain::slice_as_bytes(&kfds);
                if paging::copy_to_user(fds_ptr, bytes).is_err() { break -14; }
            }
            break ready;
        }
        if process::signals::senal_interrumpe() { break -4; }
        poll_descartar_ignoradas();
        crate::process::scheduler::wait_hlt_preemptible();
    };
    // En EINTR la máscara anterior se restaura al despachar la señal, no aquí.
    if rc != -4 { poll_restaurar_temporal(); }
    rc
}

fn sys_poll(fds_ptr: usize, nfds: usize, timeout_ms: i32) -> i32 {
    let ticks = if timeout_ms < 0 { None } else { Some(crate::time::pit::ticks_relativos((timeout_ms as u64) * 1_000_000)) };
    poll_comun(fds_ptr, nfds, ticks, None)
}

fn sys_clock_gettime(clk_id: i32, tp_ptr: usize) -> i32 {
    if tp_ptr == 0 || !verify_user_buffer(tp_ptr, core::mem::size_of::<Timespec>()) {
        return -14; // -EFAULT
    }

    let ticks = crate::time::pit::ticks();
    let ts = match clk_id {
        // [2.2.0] Resolución de nanosegundos: tick del PIT + TSC dentro del
        // tick (`pit::monotonic_ns`). Antes el reloj avanzaba a saltos de 10 ms.
        CLOCK_REALTIME => {
            let (sec, nsec) = crate::time::rtc::realtime();
            Timespec { tv_sec: sec, tv_nsec: nsec }
        }
        CLOCK_MONOTONIC | CLOCK_MONOTONIC_RAW | CLOCK_BOOTTIME => {
            let ns = crate::time::pit::monotonic_ns();
            Timespec { tv_sec: (ns / 1_000_000_000) as i64, tv_nsec: (ns % 1_000_000_000) as i64 }
        }
        // Los «gruesos» de Linux: el último tick, sin interpolar (más baratos).
        CLOCK_REALTIME_COARSE => {
            Timespec { tv_sec: crate::time::rtc::now_epoch(), tv_nsec: ((ticks % 100) * 10_000_000) as i64 }
        }
        CLOCK_MONOTONIC_COARSE => {
            Timespec { tv_sec: (ticks / 100) as i64, tv_nsec: ((ticks % 100) * 10_000_000) as i64 }
        }
        CLOCK_PROCESS_CPUTIME_ID | CLOCK_THREAD_CPUTIME_ID => {
            // [2.2.0] CPU consumida de verdad (utime+stime): la del proceso
            // entero o la del hilo. Antes devolvía `ticks_used`, la rodaja del
            // planificador, que vuelve a 0 cada 100 ms: el reloj iba hacia atrás.
            let used = if clk_id == CLOCK_THREAD_CPUTIME_ID {
                process::current_process().map(|p| p.utime + p.stime).unwrap_or(0)
            } else {
                process::uso_grupo(process::tgid_actual()).map(|u| u.utime + u.stime).unwrap_or(0)
            };
            Timespec {
                tv_sec: (used / 100) as i64,
                tv_nsec: ((used % 100) * 10_000_000) as i64,
            }
        }
        _ => return -22, // -EINVAL
    };

    let ts_bytes = crate::mem::plain::as_bytes(&ts);
    if paging::copy_to_user(tp_ptr, ts_bytes).is_err() {
        return -14;
    }
    0
}

/// [2.2.0] Resolución de verdad de cada reloj, la misma por la ABI nativa y
/// por la de Linux (antes la nativa decía 10 ms para todos y la de Linux 1 ns
/// para cualquier id, también los que no existen). Los relojes interpolados con
/// el TSC dan 1 ns como Linux con hrtimers; los gruesos y los de CPU (que se
/// cuentan en ticks) dan 10 ms. Sin TSC calibrado, todo va a 10 ms.
fn resolucion_reloj_ns(clk_id: i32) -> Option<i64> {
    let interpolado = if crate::time::pit::tsc_hz_cacheado() != 0 { 1 } else { 10_000_000 };
    match clk_id {
        CLOCK_REALTIME | CLOCK_MONOTONIC | CLOCK_MONOTONIC_RAW | CLOCK_BOOTTIME => Some(interpolado),
        CLOCK_PROCESS_CPUTIME_ID | CLOCK_THREAD_CPUTIME_ID
        | CLOCK_REALTIME_COARSE | CLOCK_MONOTONIC_COARSE => Some(10_000_000),
        _ => None,
    }
}

fn sys_clock_getres(clk_id: i32, res_ptr: usize) -> i32 {
    let Some(res_ns) = resolucion_reloj_ns(clk_id) else {
        return -22; // -EINVAL
    };
    if res_ptr != 0 {
        if !verify_user_buffer(res_ptr, core::mem::size_of::<Timespec>()) {
            return -14; // -EFAULT
        }
        let res = Timespec {
            tv_sec: 0,
            tv_nsec: res_ns,
        };
        let res_bytes = crate::mem::plain::as_bytes(&res);
        if paging::copy_to_user(res_ptr, res_bytes).is_err() {
            return -14;
        }
    }
    0
}

/// [T-021] Rellena `statvfs` con la geometría del sistema que sirve `ruta`.
/// Las cifras anteriores (16384 bloques, 12288 libres) eran constantes y podían
/// autorizar una instalación sobre un ext2 ya lleno. procfs no almacena paquetes:
/// conserva su tamaño de bloque y declara capacidad desconocida con ceros.
fn statvfs_desde_fs(ruta: &str, buf_ptr: usize) -> i32 {
    if buf_ptr == 0 || !verify_user_buffer(buf_ptr, core::mem::size_of::<Statvfs>()) {
        return -14; // -EFAULT
    }
    let (libres, totales, bloque) = if crate::drivers::storage::procfs::is_procfs_path(ruta) {
        (0, 0, 4096)
    } else {
        let Some(valores) = vfs::con_fs(ruta, |fs| fs.espacio()) else { return -2; };
        valores
    };
    let bloque = bloque as u64;
    let st = Statvfs {
        f_bsize: bloque,
        f_frsize: bloque,
        f_blocks: totales,
        f_bfree: libres,
        f_bavail: libres,
        // El contrato actual no expone inodos; cero significa desconocido, no
        // una cantidad inventada como los antiguos 1024/1000.
        f_files: 0,
        f_ffree: 0,
        f_favail: 0,
        f_fsid: 0x505458, // 'PTX'
        f_flag: 0,
        f_namemax: 255,
    };
    let st_bytes = crate::mem::plain::as_bytes(&st);
    if paging::copy_to_user(buf_ptr, st_bytes).is_err() { return -14; }
    0
}

fn sys_statvfs(path_ptr: usize, buf_ptr: usize) -> i32 {
    if buf_ptr == 0 || !verify_user_buffer(buf_ptr, core::mem::size_of::<Statvfs>()) {
        return -14; // -EFAULT
    }
    if !verify_user_string(path_ptr, 256) {
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n) => n,
        Err(()) => return -14,
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    let raw_rel = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    let actual_len = if raw_rel.is_empty() { 0 } else { resolver_con_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");

    let exists = if path == "/" || path == "." {
        true
    } else if crate::drivers::storage::procfs::is_procfs_path(path) {
        crate::drivers::storage::procfs::resolve_proc_path(path).is_some()
    } else if vfs::es_ruta_fs(path) {
        vfs::meta_fs(path).is_some()
    } else {
        false
    };
    if !exists { return -2; } // -ENOENT
    statvfs_desde_fs(path, buf_ptr)
}

// ─────────────────────────────────────────────────────────────────────────────
//  [Señales] rt_sigreturn — restauración del contexto tras un manejador
// ─────────────────────────────────────────────────────────────────────────────
/// Retorno desde un manejador de señales. `user_frame` es la dirección del
/// `SigFrame` en el stack de usuario (0 = deducirla del RSP guardado).
///
/// El valor devuelto en RAX es el que el propio frame de señales restaura,
/// porque el stub de ensamblador reescribe el RAX del frame con el resultado
/// del despachador: hay que devolver exactamente el RAX restaurado.
fn sys_rt_sigreturn(user_frame: usize, current_rsp: u64) -> SyscallResult {
    let mut rsp = user_frame as u64;
    if rsp == 0 && current_rsp != 0 {
        // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo
        // (lo pasa el despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la
        // llamada, y `FRAME_RSP` cae dentro. `read_unaligned`: el stub no promete alineamiento.
        rsp = unsafe {
            core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_RSP) as *const u64)
        };
    }
    match crate::process::signals::sigreturn_restore(rsp) {
        Ok(()) => {
            crate::process::signals::note_syscall_sigreturn();
            serial::write_str("[SIG] rt_sigreturn (syscall) -> contexto restaurado\n");
            SyscallResult(crate::process::signals::frame_rax(current_rsp), 0)
        }
        Err(e) => {
            serial::write_str("[SIG] rt_sigreturn: frame invalido (EINVAL)\n");
            SyscallResult(e as u64, 0)
        }
    }
}

fn sys_sigaction(signum: i32, act_ptr: usize, oldact_ptr: usize) -> i32 {
    let act = if act_ptr != 0 {
        if !verify_user_buffer(act_ptr, core::mem::size_of::<SigAction>()) {
            return -14; // -EFAULT
        }
        let mut kact = SigAction::default();
        let kbytes = crate::mem::plain::as_bytes_mut(&mut kact);
        if paging::copy_from_user(kbytes, act_ptr, core::mem::size_of::<SigAction>()).is_err() {
            return -14;
        }
        Some((kact.sa_handler, kact.sa_flags, kact.sa_mask))
    } else {
        None
    };

    match crate::process::sigaction(signum, act) {
        Ok((old_h, old_f, old_m)) => {
            if oldact_ptr != 0 {
                if !verify_user_buffer(oldact_ptr, core::mem::size_of::<SigAction>()) {
                    return -14;
                }
                let oldact = SigAction {
                    sa_handler: old_h,
                    sa_flags: old_f,
                    _pad0: 0,
                    sa_mask: old_m,
                };
                let bytes = crate::mem::plain::as_bytes(&oldact);
                if paging::copy_to_user(oldact_ptr, bytes).is_err() {
                    return -14;
                }
            }
            0
        }
        Err(e) => e,
    }
}

// x86-64 Linux: handler u64, flags u64, restorer u64, máscara u64.
// La ABI nativa SigAction es distinta (24 bytes y sin restorer).
fn sys_linux_rt_sigaction(signum: i32, act_ptr: usize, oldact_ptr: usize, size: usize) -> i32 {
    if size != 8 { return -22; }
    let act = if act_ptr != 0 {
        if !verify_user_buffer(act_ptr, 32) { return -14; }
        let mut bytes = [0u8; 32];
        if paging::copy_from_user(&mut bytes, act_ptr, 32).is_err() { return -14; }
        let read = |offset: usize| u64::from_ne_bytes(bytes[offset..offset + 8].try_into().unwrap_or_default());
        Some((read(0) as usize, read(8) as u32, linux_sigset_interna(read(24)), read(16) as usize))
    } else {
        None
    };
    match crate::process::signals::sigaction_con_restorer(signum, act) {
        Ok((handler, flags, mask, restorer)) => {
            if oldact_ptr != 0 {
                if !verify_user_buffer(oldact_ptr, 32) { return -14; }
                let mut out = [0u8; 32];
                out[0..8].copy_from_slice(&(handler as u64).to_ne_bytes());
                out[8..16].copy_from_slice(&(flags as u64).to_ne_bytes());
                out[16..24].copy_from_slice(&(restorer as u64).to_ne_bytes());
                out[24..32].copy_from_slice(&interna_sigset_linux(mask).to_ne_bytes());
                if paging::copy_to_user(oldact_ptr, &out).is_err() { return -14; }
            }
            0
        }
        Err(e) => e,
    }
}

// Portix usa el bit N para la señal N (1..63); Linux usa N-1 (1..64).
// El bit interno 0, que no es ninguna señal nativa válida, conserva SOLO la
// máscara Linux de la 64. Así una máscara completa de glibc se puede guardar,
// heredar y restaurar sin perder bits; NO implementa la entrega de señal 64.
#[inline]
fn linux_sigset_interna(mask: u64) -> u64 { mask.rotate_left(1) }

#[inline]
fn interna_sigset_linux(mask: u64) -> u64 { mask.rotate_right(1) }

fn sys_linux_rt_sigprocmask(how: i32, set_ptr: usize, oldset_ptr: usize, size: usize) -> i32 {
    if size != 8 { return -22; }
    sys_sigprocmask_comun(how, set_ptr, oldset_ptr, true)
}

fn sys_sigprocmask(how: i32, set_ptr: usize, oldset_ptr: usize) -> i32 {
    sys_sigprocmask_comun(how, set_ptr, oldset_ptr, false)
}

fn sys_sigprocmask_comun(how: i32, set_ptr: usize, oldset_ptr: usize, linux: bool) -> i32 {
    let set = if set_ptr != 0 {
        if !verify_user_buffer(set_ptr, core::mem::size_of::<u64>()) {
            return -14;
        }
        let mut kset = 0u64;
        let kbytes = crate::mem::plain::as_bytes_mut(&mut kset);
        if paging::copy_from_user(kbytes, set_ptr, 8).is_err() {
            return -14;
        }
        if linux { Some(linux_sigset_interna(kset)) } else { Some(kset) }
    } else {
        None
    };

    match crate::process::sigprocmask(how, set) {
        Ok((old, _cur)) => {
            if oldset_ptr != 0 {
                if !verify_user_buffer(oldset_ptr, core::mem::size_of::<u64>()) {
                    return -14;
                }
                let old_bytes = (if linux { interna_sigset_linux(old) } else { old }).to_ne_bytes();
                if paging::copy_to_user(oldset_ptr, &old_bytes).is_err() {
                    return -14;
                }
            }
            0
        }
        Err(e) => e,
    }
}

fn sys_sigpending(set_ptr: usize) -> i32 {
    if set_ptr == 0 || !verify_user_buffer(set_ptr, core::mem::size_of::<u64>()) {
        return -14; // -EFAULT
    }
    match crate::process::sigpending() {
        Ok(pend) => {
            let bytes = pend.to_le_bytes();
            if paging::copy_to_user(set_ptr, &bytes).is_err() {
                return -14;
            }
            0
        }
        Err(e) => e,
    }
}

// Linux permite copiar de 0 a 8 bytes; el argumento 1 es el puntero,
// el argumento 2 es el tamaño. Un tamaño cero no toca el puntero.
fn sys_linux_rt_sigpending(set_ptr: usize, size: usize) -> i32 {
    if size > 8 { return -22; }
    if size == 0 { return 0; }
    if !verify_user_buffer(set_ptr, size) { return -14; }
    match crate::process::sigpending() {
        Ok(pend) => {
            let bytes = interna_sigset_linux(pend).to_ne_bytes();
            if paging::copy_to_user(set_ptr, &bytes[..size]).is_err() { return -14; }
            0
        }
        Err(e) => e,
    }
}

fn sys_getrlimit(resource: i32, rlim_ptr: usize) -> i32 {
    if rlim_ptr == 0 || !verify_user_buffer(rlim_ptr, core::mem::size_of::<Rlimit>()) {
        return -14;
    }
    match crate::process::getrlimit(resource) {
        Ok((soft, hard)) => {
            let rlim = Rlimit { rlim_cur: soft, rlim_max: hard };
            let bytes = crate::mem::plain::as_bytes(&rlim);
            if paging::copy_to_user(rlim_ptr, bytes).is_err() {
                return -14;
            }
            0
        }
        Err(e) => e,
    }
}

fn sys_setrlimit(resource: i32, rlim_ptr: usize) -> i32 {
    if rlim_ptr == 0 || !verify_user_buffer(rlim_ptr, core::mem::size_of::<Rlimit>()) {
        return -14;
    }
    let mut rlim = Rlimit::default();
    let rlim_bytes = crate::mem::plain::as_bytes_mut(&mut rlim);
    if paging::copy_from_user(rlim_bytes, rlim_ptr, core::mem::size_of::<Rlimit>()).is_err() {
        return -14;
    }
    match crate::process::setrlimit(resource, rlim.rlim_cur, rlim.rlim_max) {
        Ok(()) => 0,
        Err(e) => e,
    }
}

fn sys_readlink(path_ptr: usize, buf_ptr: usize, bufsiz: usize) -> i64 {
    if bufsiz == 0 { return -22; }
    if buf_ptr == 0 || !verify_user_buffer(buf_ptr, bufsiz) {
        return -14;
    }
    if !verify_user_string(path_ptr, 256) {
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n) => n,
        Err(()) => return -14,
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    let raw_rel = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    let actual_len = if raw_rel.is_empty() { 0 } else { resolver_con_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux

    if path == "/proc/self/exe" {
        if let Some(proc) = process::current_process() {
            // [b191] Ruta real registrada en exec; si falta (procesos integrados), `/bin/<nombre>`.
            let registrada = proc.exe_path_str();
            let exe_path = if registrada.starts_with('/') { raiz::vista_usuario(registrada) } else { alloc::format!("/bin/{}", proc.name_str()) };
            let to_copy = exe_path.len().min(bufsiz);
            if paging::copy_to_user(buf_ptr, &exe_path.as_bytes()[..to_copy]).is_ok() {
                return to_copy as i64;
            } else {
                return -14;
            }
        }
    }

    if let Some(target) = vfs::readlink_universal(path) {
        let to_copy = target.len().min(bufsiz);
        if paging::copy_to_user(buf_ptr, &target.as_bytes()[..to_copy]).is_ok() {
            return to_copy as i64;
        } else {
            return -14;
        }
    }

    if vfs::es_ruta_fs(path) {
        // [CICLO 51] contrato `SistemaDeFicheros`: EINVAL si no es enlace, ENOENT si no existe
        match vfs::con_fs(path, |fs| fs.leer_enlace(path)) {
            Some(Ok(destino)) => {
                let to_copy = destino.len().min(bufsiz);
                if paging::copy_to_user(buf_ptr, &destino.as_bytes()[..to_copy]).is_ok() { to_copy as i64 } else { -14 }
            }
            Some(Err(e)) => -(e as i64),
            None => -2,
        }
    } else {
        -22 // EINVAL on non-symlink filesystem
    }
}

fn sys_symlink(target_ptr: usize, linkpath_ptr: usize) -> i32 {
    if !verify_user_string(target_ptr, 256) || !verify_user_string(linkpath_ptr, 256) {
        return -14;
    }
    let mut tbuf = [0u8; 256];
    let tlen = match paging::copy_cstr_from_user(&mut tbuf, target_ptr) {
        Ok(n) => n, Err(()) => return -14,
    };
    let actual_tlen = tbuf.iter().position(|&b| b == 0).unwrap_or(tlen);
    let target = core::str::from_utf8(&tbuf[..actual_tlen]).unwrap_or("");

    let mut lbuf = [0u8; 256];
    let llen = match paging::copy_cstr_from_user(&mut lbuf, linkpath_ptr) {
        Ok(n) => n, Err(()) => return -14,
    };
    let actual_llen = lbuf.iter().position(|&b| b == 0).unwrap_or(llen);
    let linkpath = core::str::from_utf8(&lbuf[..actual_llen]).unwrap_or("");

    if target.is_empty() || linkpath.is_empty() {
        return -2; // -ENOENT
    }
    let mut abuf = [0u8; 256];
    let r = permiso_padre(&Credencial::ficheros(), ruta_absoluta(linkpath, &mut abuf)); // [T-189]
    if r != 0 { return r; }

    if vfs::es_ruta_fs(linkpath) {
        // [CICLO 51] contrato `SistemaDeFicheros`: EEXIST / ENOENT / ENOTDIR exactos
        match vfs::con_fs(linkpath, |fs| fs.enlace_simbolico(target, linkpath)) { Some(Ok(())) => 0, Some(Err(e)) => -e, None => -2 }
    } else {
        if vfs::create_symlink_universal(target, linkpath) {
            0
        } else {
            -17
        }
    }
}

fn sys_lstat(path_ptr: usize, statbuf_ptr: usize) -> i64 {
    if statbuf_ptr == 0 || !verify_user_buffer(statbuf_ptr, core::mem::size_of::<Stat>()) {
        return -14;
    }
    if !verify_user_string(path_ptr, 256) {
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n) => n, Err(()) => return -14,
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    let raw_rel = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    let actual_len = if raw_rel.is_empty() { 0 } else { resolver_con_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");

    {
        // [CICLO 51] contrato `SistemaDeFicheros` (lstat no sigue el enlace: metadatos del propio nodo)
        let stat_res = match vfs::metadatos_de(path, false).flatten() {
            Some(Ok(m)) => {
                let mut st = Stat::default();
                stat_de_metadatos(&mut st, path, &m);
                Some(st)
            }
            _ => None,
        };
        if let Some(st) = stat_res {
            let bytes = crate::mem::plain::as_bytes(&st);
            if paging::copy_to_user(statbuf_ptr, bytes).is_err() {
                return -14;
            }
            return 0;
        }
    }

    // Fallback to normal stat
    sys_stat(path_ptr, statbuf_ptr) as i64
}

fn sys_times(buf_ptr: usize) -> i64 {
    if buf_ptr == 0 || !verify_user_buffer(buf_ptr, core::mem::size_of::<crate::process::Tms>()) {
        return -14; // -EFAULT
    }
    let mut tms = crate::process::Tms::default();
    let ticks = match crate::process::get_times(&mut tms) {
        Ok(t) => t,
        Err(e) => return e as i64,
    };
    let bytes = crate::mem::plain::as_bytes(&tms);
    if paging::copy_to_user(buf_ptr, bytes).is_err() {
        return -14;
    }
    ticks as i64
}

fn sys_getgroups(size: usize, list_ptr: usize) -> i64 {
    if size == 0 {
        let mut dummy = [0u32; 16];
        return match crate::process::getgroups(0, &mut dummy) {
            Ok(n) => n as i64,
            Err(e) => e as i64,
        };
    }
    if list_ptr == 0 || !verify_user_buffer(list_ptr, size * 4) {
        return -14; // -EFAULT
    }
    let mut list = [0u32; 16];
    match crate::process::getgroups(size, &mut list) {
        Ok(n) => {
            let bytes = &crate::mem::plain::slice_as_bytes(&list)[..n * 4];
            if paging::copy_to_user(list_ptr, bytes).is_err() {
                return -14;
            }
            n as i64
        }
        Err(e) => e as i64,
    }
}

fn sys_setgroups(size: usize, list_ptr: usize) -> i64 {
    if size > 16 {
        return -22; // -EINVAL
    }
    if size > 0 && (list_ptr == 0 || !verify_user_buffer(list_ptr, size * 4)) {
        return -14; // -EFAULT
    }
    let mut list = [0u32; 16];
    if size > 0 {
        let bytes = &mut crate::mem::plain::slice_as_bytes_mut(&mut list)[..size * 4];
        if paging::copy_from_user(bytes, list_ptr, size * 4).is_err() {
            return -14;
        }
    }
    match crate::process::setgroups(&list[..size]) {
        Ok(()) => 0,
        Err(e) => e as i64,
    }
}

fn sys_fsync(fd: i32) -> i64 {
    if fd < 0 || fd >= process::MAX_FDS as i32 {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match &entry.fd_type {
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) | process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } | process::FdType::EventFd(_) | process::FdType::Epoll(_) => {
            -22 // -EINVAL
        }
        // [T-001] fsync real: el sistema de ficheros vuelca superbloque/GDT y
        // ordena al disco vaciar su caché de escritura (ATA FLUSH CACHE).
        process::FdType::FsFile(info) => {
            let path = match core::str::from_utf8(&info.path[..info.path_len]) { Ok(p) => p, Err(_) => return -5 };
            let t0 = perfil_exec::tsc();
            let v0 = crate::drivers::storage::ata::perfil::CICLOS_VACIADO_CACHE.load(core::sync::atomic::Ordering::Relaxed);
            let r = vfs::con_fs(path, |fs| fs.sincronizar_fichero());
            if r.is_some() {
                let v1 = crate::drivers::storage::ata::perfil::CICLOS_VACIADO_CACHE.load(core::sync::atomic::Ordering::Relaxed);
                crate::fs::ext2::anotar_fsync(t0, perfil_exec::tsc().wrapping_sub(t0), v1.wrapping_sub(v0));
            }
            match r {
                Some(Ok(())) => 0,
                Some(Err(e)) => -(e as i64),
                None => sys_sync(), // devfs/procfs/FAT RO: nada propio que volcar; vaciar el disco
            }
        }
        _ => sys_sync(),
    }
}

fn sys_fdatasync(fd: i32) -> i64 {
    sys_fsync(fd)
}

fn sys_chmod(path_ptr: usize, mode: u32) -> i64 {
    if !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux

    // [L3c] todo montaje bajo el contrato (raiz ext2 persiste el modo; /boot
    // devuelve EROFS); antes solo ramfs y la raiz ext2 "aceptaba" sin hacer nada.
    if vfs::es_ruta_fs(path) {
        let cur_euid = process::current_euid();
        let cur_fsuid = process::current_fsuid(); // [2.1.1] privilegio por euid; propiedad por fsuid, como Linux
        let res = match vfs::meta_fs(path) {
            Some((_m, uid, ..)) if cur_euid != 0 && cur_fsuid != uid => Err(-1), // -EPERM
            Some(_) => vfs::chmod_fs(path, mode),
            None => Err(-2), // -ENOENT
        };
        return match res {
            Ok(()) => 0,
            Err(e) => e as i64,
        };
    }

    // In FAT32/VFS fallback
    0
}

fn sys_fchmod(fd: i32, mode: u32) -> i64 {
    if fd < 0 || fd >= process::MAX_FDS as i32 {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match &entry.fd_type {
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) | process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } | process::FdType::EventFd(_) | process::FdType::Epoll(_) => {
            -22 // -EINVAL
        }
        process::FdType::FsFile(info) => {
            let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                Ok(s) => s,
                Err(_) => return -22,
            };
            let cur_euid = process::current_euid();
            let cur_fsuid = process::current_fsuid(); // [2.1.1] privilegio por euid; propiedad por fsuid, como Linux
            let res = match vfs::meta_fs(path_str) {
                Some((_m, uid, ..)) if cur_euid != 0 && cur_fsuid != uid => Err(-1), // -EPERM
                Some(_) => vfs::chmod_fs(path_str, mode),
                None => Err(-2), // -ENOENT
            };
            match res {
                Ok(()) => 0,
                Err(e) => e as i64,
            }
        }
        _ => 0,
    }
}

fn sys_chown(path_ptr: usize, owner: u32, group: u32) -> i64 {
    if !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    chown_en_ruta(path, owner, group)
}

/// [T-001] Regla POSIX (como Linux sin CAP_CHOWN): root puede todo; el
/// propietario solo puede "cambiar" el uid a si mismo y el gid a uno de sus
/// grupos. [T-172] La comparten chown y fchown (antes fchown negaba al dueño
/// y, con root, solo tocaba ramfs); el grupo vale también si es suplementario.
fn chown_en_ruta(path: &str, owner: u32, group: u32) -> i64 {
    let cur_euid = process::current_euid();
    let cur_fsuid = process::current_fsuid(); // [2.1.1] privilegio por euid; propiedad por fsuid, como Linux
    if cur_euid != 0 {
        let m = match vfs::con_fs(path, |fs| fs.metadatos(path)) {
            Some(Ok(m)) => m,
            Some(Err(e)) => return -(e as i64),
            // [T-172] devfs y /proc: sus nodos son de root; al que no es el
            // dueño, EPERM (como Linux) antes que EROFS.
            None => return match stat_path_internal(path) {
                Err(_) => -2,
                Ok(st) if st.st_uid != cur_fsuid => -1,
                Ok(_) => -30,
            },
        };
        if m.uid != cur_fsuid { return -1; } // -EPERM: no es el dueño
        if owner != u32::MAX && owner != m.uid { return -1; }
        if group != u32::MAX && group != m.gid && !process::en_grupo_actual(group) { return -1; }
    }

    // [T-001] Por el contrato: ramfs y ext2. Nada de "0 sin hacer nada".
    match vfs::con_fs(path, |fs| fs.cambiar_propietario(path, owner, group)) {
        Some(Ok(())) => 0,
        Some(Err(e)) => -(e as i64),
        None => if stat_path_internal(path).is_err() { -2 } else { -30 }, // EROFS: /boot FAT, devfs
    }
}

fn sys_fchown(fd: i32, owner: u32, group: u32) -> i64 {
    if fd < 0 || fd >= process::MAX_FDS as i32 {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match &entry.fd_type {
        // Sin inodo con dueño guardado: sin root, EPERM (como antes); con root, EINVAL.
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) | process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } | process::FdType::EventFd(_) | process::FdType::Epoll(_) => {
            if process::current_euid() != 0 { -1 } else { -22 } // -EPERM / -EINVAL
        }
        process::FdType::FsFile(info) => {
            // [T-172] La misma regla que chown sobre la ruta del fd, por el
            // contrato (ramfs y ext2). Antes: sin root, EPERM siempre (Linux
            // deja al dueño pasar el grupo a uno suyo) y, con root, solo ramfs.
            let mut ruta = [0u8; 256];
            let n = info.path_len.min(255);
            ruta[..n].copy_from_slice(&info.path[..n]);
            match core::str::from_utf8(&ruta[..n]) {
                Ok(p) => chown_en_ruta(p, owner, group),
                Err(_) => -22,
            }
        }
        // Consola y dispositivos sin inodo propio: son de root; el resto, EPERM.
        _ => if process::current_euid() == 0 { 0 } else { -1 },
    }
}

/// [T-001/FIFO] Espera a que el proceso actual tenga una señal entregable
/// (`sig_pending & !sig_blocked`). Si hay otro proceso listo, se cede el
/// procesador con reinicio transparente de la syscall (idioma de `waitpid`);
/// si no hay nadie más, se espera en el núcleo con `hlt` preemptible (idioma
/// de `sleep`), porque un bucle de reinicio desde Ring 3 no deja correr al
/// temporizador. Devuelve `(SYSCALL_RESTART|-EINTR, rsp_siguiente)`.
fn esperar_senal(current_rsp: u64, filtrar_ignoradas: bool) -> (i64, u64) {
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
    // que nadie más mueve ni libera mientras corre (ver `current_raw`).
    // Otra CPU puede marcar `sig_pending` o despertarlo a la vez: el bucle relee los campos.
    unsafe {
        let cur = process::current_raw();
        if cur.is_null() { return (-3, 0); }
        let interrumpe = |p: *const process::Process| if filtrar_ignoradas {
            process::signals::senal_interrumpe()
        } else {
            (*p).sig_pending & !(*p).sig_blocked != 0
        };
        if interrumpe(cur) { return (-4, 0); }
        let cs = saved_cs_from_rsp(current_rsp);
        // Bloquea el proceso y cede la CPU si hay otro listo; si no hay nadie,
        // lo deja otra vez en Running y devuelve None.
        let block_and_switch = move || -> Option<(i64, u64)> {
            (*cur).state = process::ProcessState::Blocked;
            let owner_cr3 = paging::read_cr3();
            let new_rsp = process::schedule_desde_syscall(current_rsp, cs);
            if new_rsp != 0 {
                let restart = rewind_syscall_entry(current_rsp, owner_cr3);
                if restart { note_eintr_restart(cur, current_rsp); }
                return Some((if restart { SYSCALL_RESTART } else { -4 }, new_rsp));
            }
            (*cur).state = process::ProcessState::Running;
            None
        };
        if let Some(result) = block_and_switch() { return result; }
        loop {
            if interrumpe(cur) { break; }
            process::wait_hlt_preemptible();
            crate::net::poll();
            process::wake_blocked();
            // Si mientras dormíamos nos marcaron Ready/Blocked, volvemos a Running:
            // el proceso sigue en su propio contexto de núcleo.
            if (*cur).state != process::ProcessState::Running { (*cur).state = process::ProcessState::Running; }
            if interrumpe(cur) { break; }
            // [T-255] Si ahora hay otro proceso listo, esta espera pasa a ser un
            // bloqueo de verdad. En el bucle de `hlt` el proceso sigue Running:
            // el temporizador lo expropia y vuelve a elegirlo, y cada sched_yield
            // de otro proceso le regalaba una rodaja entera (init en
            // rt_sigsuspend: 26 M ciclos por cesión de portix-bench en lugar de
            // 15 000, y la consola lenta hasta la siguiente señal de init).
            if let Some(result) = block_and_switch() { return result; }
        }
        (-4, 0)
    }
}

/// [T-254] `rt_sigsuspend` y `pause` no se pueden repetir tras un manejador: la
/// señal que debía terminarlos ya se consumió y volverían a dormir para
/// siempre (T-015: `busybox sh` en `wait` con su hijo Zombie sin recoger).
/// Se anota el RIP rebobinado para que `deliver_pending`, si entrega un
/// manejador sobre ese marco antes de que la llamada se repita, la dé por
/// terminada con -EINTR. Se escribe antes de que el stub cambie de pila: el
/// proceso aún no puede correr en otra CPU (ver `marca_rebobinado_salida`).
fn note_eintr_restart(cur: *mut process::Process, current_rsp: u64) {
    if cur.is_null() || current_rsp < 0x1000 { return; }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa
    // el despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
    // `FRAME_RIP` cae dentro (`current_rsp >= 0x1000` comprobado arriba). `read_unaligned`: el stub
    // no promete alineamiento. `cur` no es null (comprobado) y es la ranura del proceso en curso de
    // esta CPU (ver `current_raw`), que nadie más toca hasta que el stub cambie de pila.
    unsafe {
        let rip = core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_RIP) as *const u64);
        (*cur).eintr_restart_rip = rip;
    }
}

/// [T-001/FIFO] `pause` real: bloquea hasta que haya una señal entregable
/// (antes cedía el procesador una vez y devolvía -EINTR sin esperar).
fn sys_pause(current_rsp: u64) -> (i64, u64) {
    esperar_senal(current_rsp, false)
}

fn sys_sched_yield(current_rsp: u64) -> u64 {
    // [2.2.0] Como Linux: cede la CPU si hay otro proceso listo. Antes sólo
    // cedía cuando la rodaja ya estaba agotada (una de cada ~10 llamadas).
    exhaust_current_slice();
    let cs = saved_cs_from_rsp(current_rsp);
    process::schedule_desde_syscall(current_rsp, cs)
}

fn sys_getresuid(ruid_ptr: usize, euid_ptr: usize, suid_ptr: usize) -> i64 {
    if !verify_user_buffer(ruid_ptr, 4) || !verify_user_buffer(euid_ptr, 4) || !verify_user_buffer(suid_ptr, 4) {
        return -14; // -EFAULT
    }
    if let Some((r, e, s)) = process::getresuid() {
        if paging::copy_to_user(ruid_ptr, &r.to_ne_bytes()).is_err() ||
           paging::copy_to_user(euid_ptr, &e.to_ne_bytes()).is_err() ||
           paging::copy_to_user(suid_ptr, &s.to_ne_bytes()).is_err() {
            return -14;
        }
        0
    } else {
        -1
    }
}

fn sys_setresuid(ruid: u32, euid: u32, suid: u32) -> i64 {
    match process::setresuid(ruid, euid, suid) {
        Ok(()) => 0,
        Err(e) => e as i64,
    }
}

fn sys_getresgid(rgid_ptr: usize, egid_ptr: usize, sgid_ptr: usize) -> i64 {
    if !verify_user_buffer(rgid_ptr, 4) || !verify_user_buffer(egid_ptr, 4) || !verify_user_buffer(sgid_ptr, 4) {
        return -14; // -EFAULT
    }
    if let Some((r, e, s)) = process::getresgid() {
        if paging::copy_to_user(rgid_ptr, &r.to_ne_bytes()).is_err() ||
           paging::copy_to_user(egid_ptr, &e.to_ne_bytes()).is_err() ||
           paging::copy_to_user(sgid_ptr, &s.to_ne_bytes()).is_err() {
            return -14;
        }
        0
    } else {
        -1
    }
}

fn sys_setresgid(rgid: u32, egid: u32, sgid: u32) -> i64 {
    match process::setresgid(rgid, egid, sgid) {
        Ok(()) => 0,
        Err(e) => e as i64,
    }
}

fn sys_link(oldpath_ptr: usize, newpath_ptr: usize) -> i64 {
    if !verify_user_string(oldpath_ptr, 256) || !verify_user_string(newpath_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut old_buf = [0u8; 256];
    let mut new_buf = [0u8; 256];
    let old_path = match read_user_path(oldpath_ptr, &mut old_buf) {
        Some(s) => s,
        None => return -14,
    };
    let new_path = match read_user_path(newpath_ptr, &mut new_buf) {
        Some(s) => s,
        None => return -14,
    };
    if old_path.is_empty() || new_path.is_empty() {
        return -2; // -ENOENT
    }
    // [T-001] Enlaces duros por el contrato (ramfs y ext2). Ambas rutas deben
    // caer en el MISMO sistema montado: si no, EXDEV como en Linux.
    let mismo = vfs::mismo_sistema(old_path, new_path);
    if mismo == Some(false) { return -18; } // EXDEV
    // [T-189] Búsqueda hasta el origen y w y x en el padre del nuevo (después
    // de EXDEV, como Linux).
    let c = Credencial::ficheros();
    let r = permiso_camino(&c, old_path);
    if r != 0 { return r as i64; }
    let r = permiso_padre(&c, new_path);
    if r != 0 { return r as i64; }
    match vfs::con_fs(old_path, |fs| fs.enlazar(old_path, new_path)) {
        Some(Ok(())) => 0,
        Some(Err(e)) => -(e as i64),
        // FAT32 (/boot) y los sistemas virtuales no soportan enlaces duros:
        // EPERM, salvo que el origen no exista (ENOENT).
        None => if stat_path_internal(old_path).is_err() { -2 } else { -1 },
    }
}

fn sys_writev(fd: i32, iov_ptr: usize, iovcnt: i32) -> i64 {
    if iovcnt < 0 || iovcnt > 1024 { return -22; } // -EINVAL
    if iovcnt == 0 { return 0; }
    let cnt = iovcnt as usize;
    if !verify_user_buffer(iov_ptr, cnt * core::mem::size_of::<IoVec>()) {
        return -14; // -EFAULT
    }
    let mut iovs = alloc::vec![IoVec::default(); cnt];
    let iov_bytes = crate::mem::plain::slice_as_bytes_mut(&mut iovs);
    if paging::copy_from_user(iov_bytes, iov_ptr, iov_bytes.len()).is_err() {
        return -14;
    }
    let mut total: i64 = 0;
    for iov in &iovs {
        if iov.iov_len == 0 { continue; }
        let written = sys_write(fd, iov.iov_base, iov.iov_len);
        if written < 0 {
            if total > 0 { return total; }
            return written;
        }
        total += written;
        if (written as usize) < iov.iov_len {
            break;
        }
    }
    total
}

fn sys_readv(fd: i32, iov_ptr: usize, iovcnt: i32, current_rsp: u64) -> (i64, u64) {
    if iovcnt < 0 || iovcnt > 1024 { return (-22, 0); } // -EINVAL
    if iovcnt == 0 { return (0, 0); }
    let cnt = iovcnt as usize;
    if !verify_user_buffer(iov_ptr, cnt * core::mem::size_of::<IoVec>()) {
        return (-14, 0); // -EFAULT
    }
    let mut iovs = alloc::vec![IoVec::default(); cnt];
    let iov_bytes = crate::mem::plain::slice_as_bytes_mut(&mut iovs);
    if paging::copy_from_user(iov_bytes, iov_ptr, iov_bytes.len()).is_err() {
        return (-14, 0);
    }
    let mut total: i64 = 0;
    for iov in &iovs {
        if iov.iov_len == 0 { continue; }
        let (n, rsp) = sys_read(fd, iov.iov_base, iov.iov_len, current_rsp);
        if n < 0 {
            if total > 0 { return (total, rsp); }
            return (n, rsp);
        }
        if n == 0 {
            return (total, rsp);
        }
        total += n;
        if (n as usize) < iov.iov_len {
            return (total, rsp);
        }
    }
    (total, 0)
}

fn sys_pread64(fd: i32, buf: usize, count: usize, offset: i64) -> i64 {
    if offset < 0 { return -22; } // -EINVAL
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; } // -EBADF
    if !verify_user_buffer(buf, count) { return -14; } // -EFAULT
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(&proc, fd as usize) {
        Some(e) => e.clone(),
        None => return -9,
    };
    match &entry.fd_type {
        process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr |
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) |
        process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } | process::FdType::EventFd(_) | process::FdType::Epoll(_) |
        process::FdType::TimerFd(_) | process::FdType::SignalFd(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) | process::FdType::PidFd(_) | process::FdType::IoUring(_) | process::FdType::Mq(_) | process::FdType::Fanotify(_) | process::FdType::Inotify(_) => {
            -29 // -ESPIPE
        }
        process::FdType::FsFile(info) => {
            let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                Ok(s) => s,
                Err(_) => return -22,
            };
            let count = count.min(1 << 20); // [T-002] lectura corta antes que agotar el heap
            let mut kbuf = alloc::vec![0u8; count];
            let res = crate::drivers::storage::vfs::leer_fs(path_str, offset as u64, &mut kbuf);
            match res {
                Ok(n) => {
                    if n > 0 && paging::copy_to_user(buf, &kbuf[..n]).is_err() {
                        -14 // -EFAULT
                    } else {
                        n as i64
                    }
                }
                Err(_) => -5,
            }
        }
        process::FdType::Device(info) => {
            match info.dev_type {
                process::DeviceType::Null => 0,
                _ => -29,
            }
        }
        process::FdType::ProcFile(info) => {
            let content = crate::drivers::storage::procfs::generate_content(info.file_type);
            if offset < 0 || (offset as usize) >= content.len() {
                return 0;
            }
            let remaining = &content[offset as usize..];
            let to_copy = remaining.len().min(count);
            if paging::copy_to_user(buf, &remaining[..to_copy]).is_err() {
                return -14;
            }
            to_copy as i64
        }
    }
}

fn sys_pwrite64(fd: i32, buf: usize, count: usize, offset: i64) -> i64 {
    if offset < 0 { return -22; } // -EINVAL
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; } // -EBADF
    if count == 0 { return 0; }
    if !verify_user_buffer(buf, count) { return -14; } // -EFAULT
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(&proc, fd as usize) {
        Some(e) => e.clone(),
        None => return -9,
    };
    match &entry.fd_type {
        process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr |
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) |
        process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } | process::FdType::EventFd(_) | process::FdType::Epoll(_) |
        process::FdType::TimerFd(_) | process::FdType::SignalFd(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) | process::FdType::PidFd(_) | process::FdType::IoUring(_) | process::FdType::Mq(_) | process::FdType::Fanotify(_) | process::FdType::Inotify(_) => {
            -29 // -ESPIPE
        }
        process::FdType::FsFile(info) => {
            let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                Ok(s) => s,
                Err(_) => return -22,
            };
            let count = count.min(1 << 20); // [T-002] escritura corta antes que agotar el heap
            let mut kbuf = alloc::vec![0u8; count];
            if paging::copy_from_user(&mut kbuf, buf, count).is_err() {
                return -14;
            }
            let res = crate::drivers::storage::vfs::escribir_fs(path_str, offset as u64, &kbuf);
            match res {
                Ok(n) => n as i64,
                Err(_) => -5,
            }
        }
        process::FdType::Device(info) => {
            match info.dev_type {
                process::DeviceType::Null => count as i64,
                _ => -29,
            }
        }
        process::FdType::ProcFile(_) => {
            -30 // -EROFS
        }
    }
}

fn sys_mprotect(addr: usize, len: usize, prot: i32) -> i64 {
    if addr % 4096 != 0 { return -22; } // -EINVAL
    if len == 0 { return 0; }
    if (prot & !7) != 0 { return -22; } // -EINVAL
    // [CICLO 50 / T1c] Los binarios de distro no-PIE viven en 0x400000.. (por
    // debajo del userland nativo de Portix en 0x2000_0000): el límite inferior
    // es el espacio de usuario real, y ENOMEM se decide página a página (toda
    // la región debe estar mapeada para el proceso), como en Linux. Así el
    // RELRO de ld-musl (`mprotect(PROT_READ)` sobre .data.rel.ro) funciona.
    if addr < 0x1000 || addr.checked_add(len).map_or(true, |end| end > crate::process::USER_STACK_TOP) {
        return -12; // -ENOMEM
    }
    let pages = (len + 4095) / 4096;
    let proc = match process::proceso_memoria() {
        Some(p) => p,
        None => return -3, // -ESRCH
    };
    for i in 0..pages {
        if i & 0xFF == 0xFF { paging::respirar(); } // [T-026]
        if !paging::pagina_del_proceso(proc.cr3, addr + i * 4096) {
            return -12; // -ENOMEM: página no mapeada para este proceso
        }
    }
    // [T-014b] MAP_SHARED de sólo lectura sobre fichero O_RDONLY: PROT_WRITE → EACCES (Linux).
    if prot & 2 != 0 && crate::mem::vmas::hay_compartido_en(proc.cr3, addr, addr + pages * 4096) { return -13; }
    match paging::mprotect_range(proc.cr3, addr, pages, prot) {
        Ok(()) => 0,
        Err(_) => -12,
    }
}

fn sys_socketpair(domain: i32, sock_type: i32, _protocol: i32, sv_ptr: usize) -> i32 {
    if domain != 1 {
        return -97; // -EAFNOSUPPORT
    }
    if (sock_type & 0xF) != 1 && (sock_type & 0xF) != 2 {
        return -22; // -EINVAL
    }
    if sv_ptr == 0 || !verify_user_buffer(sv_ptr, 8) {
        return -14; // -EFAULT
    }
    let pipe_a = match process::pipe_alloc() {
        Some(id) => id,
        None => return -24, // -EMFILE
    };
    let pipe_b = match process::pipe_alloc() {
        Some(id) => id,
        None => {
            process::pipe_close_reader(pipe_a);
            process::pipe_close_writer(pipe_a);
            return -24; // -EMFILE
        }
    };
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let cloexec = (sock_type & 0x80000) != 0;
    let no_bloqueante = (sock_type & 0x800) != 0; // SOCK_NONBLOCK
    let fd_flags = if cloexec { 1 } else { 0 };

    let mut entry0 = process::FdEntry::new(process::FdType::SocketPairEnd {
        read_pipe: pipe_a,
        write_pipe: pipe_b,
    });
    entry0.flags = fd_flags;
    process::fd_fijar_no_bloqueante(&mut entry0, no_bloqueante);
    let fd0 = match process::fd_alloc(proc, entry0) {
        Some(f) => f,
        None => {
            process::pipe_close_reader(pipe_a);
            process::pipe_close_writer(pipe_a);
            process::pipe_close_reader(pipe_b);
            process::pipe_close_writer(pipe_b);
            return -24;
        }
    };

    let mut entry1 = process::FdEntry::new(process::FdType::SocketPairEnd {
        read_pipe: pipe_b,
        write_pipe: pipe_a,
    });
    entry1.flags = fd_flags;
    process::fd_fijar_no_bloqueante(&mut entry1, no_bloqueante);
    let fd1 = match process::fd_alloc(proc, entry1) {
        Some(f) => f,
        None => {
            process::fd_close(proc, fd0);
            process::pipe_close_reader(pipe_b);
            process::pipe_close_writer(pipe_b);
            return -24;
        }
    };

    let fds: [i32; 2] = [fd0 as i32, fd1 as i32];
    let fds_bytes = crate::mem::plain::as_bytes(&fds);
    if paging::copy_to_user(sv_ptr, fds_bytes).is_err() {
        process::fd_close(proc, fd0);
        process::fd_close(proc, fd1);
        return -14;
    }

    {
        serial::write_str("[SP] pid=");
        serial::write_usize(process::current_pid() as usize);
        serial::write_str(" fds=[");
        serial::write_usize(fd0);
        serial::write_str(", ");
        serial::write_usize(fd1);
        serial::write_str("]\n");
    }

    0
}

fn sys_gettid() -> u64 {
    process::current_process().map(|p| p.pid).unwrap_or(0)
}

// [T-103] Planificación honesta. Portix tiene una sola política, SCHED_OTHER
// (reparto por turnos con nice; que el nice pese en el reparto es T-155). Las
// políticas de Linux que aquí no existen (FIFO, RR, BATCH, IDLE, DEADLINE) dan
// -EPERM, como un Linux sin tiempo real asignado; un número desconocido,
// -EINVAL. Antes se aceptaban y no pasaba nada.
const SCHED_OTHER: i32 = 0;
fn politica_sin_soporte(p: i32) -> bool { matches!(p, 1 | 2 | 3 | 5 | 6) }

/// Proceso objetivo de las sched_*: pid 0 = el actual. Devuelve (pid, uid, euid).
fn sched_objetivo(pid: i64) -> Result<(u64, u32, u32), i64> {
    if pid < 0 { return Err(-22); } // -EINVAL
    let pid = if pid == 0 {
        match process::current_process() { Some(p) => p.pid, None => return Err(-3) }
    } else { pid as u64 };
    match process::process_by_pid(pid) {
        Some(p) => Ok((p.pid, p.uid as u32, p.euid as u32)),
        None => Err(-3), // -ESRCH
    }
}

/// Regla de Linux para cambiar la planificación de otro proceso: root o el
/// mismo usuario (euid propio = uid o euid del objetivo). Cerrada sin proceso.
fn puede_planificar(uid: u32, euid: u32) -> bool {
    process::current_process()
        .map(|p| p.euid == 0 || p.euid as u32 == uid || p.euid as u32 == euid)
        .unwrap_or(false)
}

fn sys_sched_getparam(pid: u64, param_ptr: usize) -> i64 {
    if (pid as i64) < 0 || param_ptr == 0 {
        return -22; // -EINVAL
    }
    if let Err(e) = sched_objetivo(pid as i64) { return e; }
    if !verify_user_buffer(param_ptr, 4) {
        return -14; // -EFAULT
    }
    // SCHED_OTHER no tiene prioridad estática: siempre 0 (verdad, no relleno).
    if paging::copy_to_user(param_ptr, &0i32.to_ne_bytes()).is_err() {
        return -14;
    }
    0
}

/// [T-103] Con SCHED_OTHER la única prioridad estática válida es 0 (Linux).
fn sys_sched_setparam(pid: u64, param_ptr: usize) -> i64 {
    sched_fijar(pid as i64, SCHED_OTHER, param_ptr)
}

fn sched_fijar(pid: i64, politica: i32, param_ptr: usize) -> i64 {
    if pid < 0 || param_ptr == 0 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(param_ptr, 4) {
        return -14; // -EFAULT
    }
    let mut pbuf = [0u8; 4];
    if paging::copy_from_user(&mut pbuf, param_ptr, 4).is_err() {
        return -14;
    }
    let prio = i32::from_ne_bytes(pbuf);
    let (_, uid, euid) = match sched_objetivo(pid) { Ok(t) => t, Err(e) => return e };
    if politica == SCHED_OTHER {
        if prio != 0 { return -22; } // -EINVAL
    } else if politica_sin_soporte(politica) {
        return -1; // -EPERM
    } else {
        return -22; // -EINVAL
    }
    if !puede_planificar(uid, euid) {
        return -1; // -EPERM
    }
    // SCHED_OTHER ya es la política de todo proceso: no hay nada que cambiar.
    0
}

fn sys_sched_getscheduler(pid: u64) -> i64 {
    match sched_objetivo(pid as i64) {
        Ok(_) => SCHED_OTHER as i64, // la única política que existe
        Err(e) => e,
    }
}

fn sys_sched_setscheduler(pid: u64, policy: i32, param_ptr: usize) -> i64 {
    sched_fijar(pid as i64, policy, param_ptr)
}

fn sys_prctl(option: i32, arg2: u64, _arg3: u64, _arg4: u64, _arg5: u64) -> i64 {
    match option {
        15 => { // PR_SET_NAME
            let name_ptr = arg2 as usize;
            if !verify_user_string(name_ptr, 16) {
                return -14; // -EFAULT
            }
            let mut buf = [0u8; 16];
            let len = match paging::copy_from_user(&mut buf, name_ptr, 16) {
                Ok(n) => n,
                Err(()) => return -14,
            };
            let actual_len = buf.iter().position(|&b| b == 0).unwrap_or(len);
            if let Some(proc) = process::current_process() {
                proc.name = [0u8; 32];
                proc.name[..actual_len].copy_from_slice(&buf[..actual_len]);
                proc.name_len = actual_len;
                0
            } else {
                -1
            }
        }
        16 => { // PR_GET_NAME
            let name_ptr = arg2 as usize;
            if !verify_user_buffer(name_ptr, 16) {
                return -14; // -EFAULT
            }
            if let Some(proc) = process::current_process() {
                let mut buf = [0u8; 16];
                let len = proc.name_len.min(15);
                buf[..len].copy_from_slice(&proc.name[..len]);
                if paging::copy_to_user(name_ptr, &buf).is_ok() {
                    0
                } else {
                    -14
                }
            } else {
                -1
            }
        }
        3 => 1, // PR_GET_DUMPABLE
        4 => {  // PR_SET_DUMPABLE
            if arg2 > 1 { -22 } else { 0 }
        }
        1 => {  // PR_SET_PDEATHSIG
            if arg2 > 63 { -22 } else { 0 }
        }
        // [T-159, RFC-0025] PR_SET_PTRACER (Yama): 0 retira la autorización,
        // PR_SET_PTRACER_ANY (-1) deja trazar a cualquiera con las mismas
        // credenciales y un pid, a ese proceso y a sus descendientes. Un pid que
        // no existe da EINVAL. Se guarda en el líder del grupo.
        0x5961_6d61 => {
            let valor = if arg2 == 0 || arg2 == u64::MAX {
                arg2
            } else {
                match process::process_by_pid(arg2) {
                    Some(t) if t.state != process::ProcessState::Dead && t.state != process::ProcessState::Zombie => t.tgid,
                    _ => return -22,
                }
            };
            let Some(p) = process::current_process() else { return -1 };
            let tgid = p.tgid;
            match process::process_by_pid(tgid) {
                Some(l) if l.state != process::ProcessState::Dead => l.ptracer_autorizado = valor,
                _ => p.ptracer_autorizado = valor,
            }
            0
        }
        _ => -22, // -EINVAL
    }
}

fn sys_sync() -> i64 {
    // [T-012] `sync(2)` vuelca también el superbloque/GDT diferidos del ext2 raíz.
    // [2.2.0] Y los bloques diferidos de TODOS los montajes (antes sólo "/").
    let _ = vfs::sincronizar_todos();
    // [T-209] Y la caché de TODOS los discos (antes sólo la del 0): la raíz
    // puede estar en un NVMe, que recibe su FLUSH.
    crate::drivers::storage::registry::flush_all();
    0
}

fn sys_fstatvfs(fd: i32, buf: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; } // -EBADF
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    if !verify_user_buffer(buf, core::mem::size_of::<Statvfs>()) {
        return -14; // -EFAULT
    }
    // Igual que statfs(2): un fichero hereda la geometría de su propio montaje;
    // descriptores sin ruta de fichero conservan la raíz como referencia.
    match process::fd_get(proc, fd as usize).map(|e| e.fd_type) {
        Some(process::FdType::FsFile(info)) => {
            let Ok(ruta) = core::str::from_utf8(&info.path[..info.path_len]) else { return -22; };
            statvfs_desde_fs(ruta, buf) as i64
        }
        Some(_) => statvfs_desde_fs("/", buf) as i64,
        None => -9,
    }
}

fn sys_eventfd2(initval: u32, flags: i32) -> i32 {
    const VALID_FLAGS: i32 = 0x80000 | 0x0800 | 1;
    if (flags & !VALID_FLAGS) != 0 {
        return -22; // -EINVAL
    }
    let id = match process::eventfd_alloc(initval as u64, flags as u32) {
        Some(i) => i,
        None => return -24, // -EMFILE
    };
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let cloexec = (flags & 0x80000) != 0;
    let mut entry = process::FdEntry::new(process::FdType::EventFd(id));
    entry.flags = if cloexec { 1 } else { 0 };

    match process::fd_alloc(proc, entry) {
        Some(fd) => {
            if serial::trace_enabled() {
                { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                    serial::write_str("[SYS] EVENTFD created fd=");
                    serial::write_usize(fd);
                    serial::write_str("\n");
                }
            }
            fd as i32
        }
        None => {
            process::eventfd_close(id);
            -24 // -EMFILE
        }
    }
}

fn sys_dup3(oldfd: i32, newfd: i32, flags: i32) -> i64 {
    if oldfd == newfd {
        return -22; // -EINVAL
    }
    if (flags & !0x80000) != 0 {
        return -22; // -EINVAL
    }
    if oldfd < 0 || oldfd >= process::MAX_FDS as i32 || newfd < 0 || newfd >= process::MAX_FDS as i32 {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let old_entry = match process::fd_get(proc, oldfd as usize) {
        Some(e) => *e,
        None => return -9, // -EBADF
    };
    process::fd_close(proc, newfd as usize);
    let mut new_entry = process::fd_clone_entry(&old_entry);
    if (flags & 0x80000) != 0 {
        new_entry.flags |= 1;
    } else {
        new_entry.flags &= !1; // [defecto 33] sin O_CLOEXEC el nuevo fd no lo hereda
    }
    process::fd_alloc_at(proc, newfd as usize, new_entry);
    newfd as i64
}

fn sys_tgkill(tgid: i32, tid: i32, sig: i32) -> i64 {
    if sig < 0 || sig > 63 || tid <= 0 {
        return -22; // -EINVAL
    }
    let cur_pid = process::current_process().map(|p| p.pid).unwrap_or(0) as i32;
    if tgid != -1 && tgid != cur_pid && tgid != tid {
        // Target thread group check
    }
    let target_proc = match process::process_by_pid(tid as u64) {
        Some(p) => p,
        None => return -3, // -ESRCH
    };
    let _ = target_proc;
    // [T-162, RFC-0025] La misma regla que kill (también con la señal 0).
    match crate::process::signals::comprobar_senal_usuario(tid as u64, sig as u32) {
        Err(e) => return e as i64,
        Ok(false) => return 0, // pid 1 sin manejador: se descarta
        Ok(true) => {}
    }
    if sig == 0 {
        return 0;
    }
    if crate::process::signals::raise_for_pid(tid as u64, sig as u32) { 0 } else { -3 }
}

fn sys_sched_get_priority_max(policy: i32) -> i64 {
    // Constantes por definición (Linux da lo mismo, haya o no permiso).
    match policy {
        0 | 3 | 5 | 6 => 0, // OTHER, BATCH, IDLE, DEADLINE
        1 | 2 => 99,        // FIFO, RR
        _ => -22,           // -EINVAL
    }
}

fn sys_sched_get_priority_min(policy: i32) -> i64 {
    match policy {
        0 | 3 | 5 | 6 => 0,
        1 | 2 => 1,
        _ => -22,
    }
}

/// [T-005] `futex(2)` real. Devuelve `(valor | SYSCALL_RESTART, rsp_siguiente)`.
fn sys_futex(uaddr: usize, op: i32, val: u32, timeout_ptr: usize, uaddr2: usize, val3: u32, current_rsp: u64) -> (i64, u64) {
    if uaddr == 0 || (uaddr % 4) != 0 {
        return (-22, 0); // -EINVAL
    }
    if !verify_user_buffer(uaddr, 4) {
        return (-14, 0); // -EFAULT
    }
    let opu = op as u32;
    let cmd = opu & !(FUTEX_PRIVATE_FLAG | FUTEX_CLOCK_REALTIME);
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se comprueba contra null antes de usarlo.
    let cur = unsafe { process::current_raw() };
    if cur.is_null() { return (-3, 0); }
    // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
    // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
    // campos.
    let (pid, cr3) = unsafe { ((*cur).pid, (*cur).cr3) };
    let ahora = crate::time::pit::ticks();
    // [2.2.0] Clave como Linux: física en páginas compartidas sin FUTEX_PRIVATE_FLAG.
    let privado = opu & FUTEX_PRIVATE_FLAG != 0;
    let (kc, ku) = futex::clave(cr3, uaddr, privado);
    match cmd {
        FUTEX_WAIT | FUTEX_WAIT_BITSET => {
            let bitset = if cmd == FUTEX_WAIT_BITSET { val3 } else { !0u32 };
            if bitset == 0 { return (-22, 0); }
            // Plazo en ticks absolutos del PIT (100 Hz). FUTEX_WAIT: relativo.
            // FUTEX_WAIT_BITSET: absoluto (CLOCK_MONOTONIC = ticks; CLOCK_REALTIME = epoch).
            let mut plazo = 0u64;
            if timeout_ptr != 0 {
                if !verify_user_buffer(timeout_ptr, 16) { return (-14, 0); }
                let mut ts = [0u8; 16];
                if paging::copy_from_user(&mut ts, timeout_ptr, 16).is_err() { return (-14, 0); }
                let sec = i64::from_ne_bytes(ts[0..8].try_into().unwrap_or([0; 8]));
                let nsec = i64::from_ne_bytes(ts[8..16].try_into().unwrap_or([0; 8]));
                if nsec < 0 || nsec >= 1_000_000_000 || sec < 0 { return (-22, 0); }
                let ticks_ts = (sec as u64) * 100 + (nsec as u64 + 9_999_999) / 10_000_000;
                plazo = if cmd == FUTEX_WAIT {
                    // [2.2.0] Relativo: desde ahora, no desde el último tick.
                    crate::time::pit::tick_objetivo((sec as u64).saturating_mul(1_000_000_000).saturating_add(nsec as u64)).max(ahora + 1)
                } else if opu & FUTEX_CLOCK_REALTIME != 0 {
                    let epoch_ahora = crate::time::rtc::now_epoch() as u64;
                    let restante = (sec as u64).saturating_sub(epoch_ahora) * 100;
                    ahora + restante.max(1)
                } else {
                    ticks_ts.max(1)
                };
            }
            let mut v = [0u8; 4];
            if paging::copy_from_user(&mut v, uaddr, 4).is_err() { return (-14, 0); }
            let actual = u32::from_ne_bytes(v);
            // [T-190] Las señales que de verdad interrumpen (desbloqueadas y no
            // ignoradas; SIGKILL/SIGSTOP siempre), como en `waitpid`.
            let hay_senal = process::signals::senal_interrumpe();
            match futex::preparar_espera(pid, cr3, uaddr, (kc, ku), val, actual, bitset, plazo, hay_senal, ahora) {
                futex::Espera::Inmediato(r) => (r, 0),
                futex::Espera::Bloquear { plazo } => {
                    // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                    // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                    // campos.
                    unsafe {
                        (*cur).state = process::ProcessState::Blocked;
                        // `wake_blocked` despierta por tiempo sólo con sleep_until > 0 y
                        // trata distancias > 1000 ticks como vencidas: se acota.
                        (*cur).sleep_until = if plazo != 0 { plazo.min(ahora + 900) } else { 0 };
                        // [T-190, RFC-0025] Una señal entregable lo despierta al
                        // momento y vacía su entrada de la tabla (antes, sin plazo,
                        // sólo el vigilante de 4 s lo sacaba).
                        (*cur).espera_interrumpible = crate::process::ESPERA_SENAL;
                    }
                    // [HITO2] Ventana de despertar perdido (segunda mitad): entre
                    // inscribirse en la tabla y quedar `Blocked` cabe un
                    // `FUTEX_WAKE` de otra CPU. Ese WAKE marca la entrada
                    // `despertado`, pero `poner_listo` sólo cambia
                    // `Blocked -> Ready`: si el proceso todavía estaba
                    // `Running`, el aviso se quedaba dentro de la tabla y, sin
                    // plazo, no había nada que lo sacara nunca (dos hilos de
                    // CMake durmiendo para siempre, uno esperando al otro). Se
                    // consulta el aviso DESPUÉS de fijar `Blocked` y, si llegó,
                    // se consume aquí mismo.
                    if futex::fue_despertado(pid) {
                        futex::retirar(pid);
                        resume_current_running();
                        return (0, 0);
                    }
                    let cs = saved_cs_from_rsp(current_rsp);
                    let owner_cr3 = paging::read_cr3();
                    let new_rsp = process::schedule_desde_syscall(current_rsp, cs);
                    if new_rsp != 0 {
                        // Sólo se rebobina si de verdad se conmuta: si se devuelve
                        // un valor directo (abajo) con RIP rebobinado, el proceso
                        // volvería a ejecutar `syscall` con RAX = ese valor (ENOSYS).
                        let restart = rewind_syscall_entry(current_rsp, owner_cr3);
                        return (if restart { SYSCALL_RESTART } else { 0 }, new_rsp);
                    }
                    // Nadie más listo: esperar en el núcleo con `hlt` expropiable
                    // hasta que un WAKE (desde otro hilo que corra por IRQ0),
                    // una señal o el plazo nos saquen.
                    resume_current_running();
                    loop {
                        if futex::fue_despertado(pid) { futex::retirar(pid); return (0, 0); }
                        // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                        // campos.
                        // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                        // vuelta); es el mismo trato que da `poner_listo`.
                        unsafe {
                            if (*cur).sig_pending & !(*cur).sig_blocked != 0 { futex::retirar(pid); return (-4, 0); }
                        }
                        if plazo != 0 && crate::time::pit::ticks() >= plazo { futex::retirar(pid); return (-110, 0); }
                        process::wait_hlt_preemptible();
                        crate::net::poll();
                        wake_sleepers();
                        // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                        // campos.
                        // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                        // vuelta); es el mismo trato que da `poner_listo`.
                        unsafe {
                            if (*cur).state != process::ProcessState::Running { (*cur).state = process::ProcessState::Running; }
                        }
                    }
                }
            }
        }
        FUTEX_WAKE | FUTEX_WAKE_BITSET => {
            let mascara = if cmd == FUTEX_WAKE_BITSET { val3 } else { !0u32 };
            if mascara == 0 { return (-22, 0); }
            (futex::despertar(kc, ku, val, mascara), 0)
        }
        FUTEX_REQUEUE | FUTEX_CMP_REQUEUE => {
            if uaddr2 == 0 || (uaddr2 % 4) != 0 { return (-22, 0); }
            if !verify_user_buffer(uaddr2, 4) { return (-14, 0); }
            if cmd == FUTEX_CMP_REQUEUE {
                let mut v = [0u8; 4];
                if paging::copy_from_user(&mut v, uaddr, 4).is_err() { return (-14, 0); }
                if u32::from_ne_bytes(v) != val3 { return (-11, 0); }
            }
            // timeout_ptr se reinterpreta como `val2` (número a reencolar) en REQUEUE.
            let (kc2, ku2) = futex::clave(cr3, uaddr2, privado);
            (futex::reencolar(kc, ku, val, kc2, ku2, timeout_ptr as u32), 0)
        }
        FUTEX_WAKE_OP => {
            // [T-018] wake_op: *uaddr2 = op(*uaddr2, oparg) atómico; despierta `val`
            // de uaddr y, si cmp(valor_anterior, cmparg), `val2` (timeout_ptr) de uaddr2.
            // glibc lo usa en pthread_cond_broadcast (<2.25) y en barreras/semaforos.
            if uaddr2 == 0 || (uaddr2 % 4) != 0 { return (-22, 0); }
            if !paging::is_user_range_writable(uaddr2, 4) { return (-14, 0); }
            let op = (val3 >> 28) & 0xF;
            let cmp = (val3 >> 24) & 0xF;
            let mut oparg = ((val3 >> 12) & 0xFFF) as u32;
            let cmparg = (val3 & 0xFFF) as u32;
            if op & 8 != 0 { if oparg > 31 { return (-22, 0); } oparg = 1u32 << oparg; } // FUTEX_OP_OPARG_SHIFT
            // SAFETY: `uaddr2` está alineada a 4 y `is_user_range_writable` acaba de dejarla presente y
            // escribible en el CR3 cargado; nadie la desmapea mientras se tiene el cerrojo grande.
            // AtomicU32 tiene la disposición de u32 y la comparte con el programa, que la usa con
            // atómicas igual. La referencia no pasa de este brazo, que
            // no suelta el cerrojo.
            let a = unsafe { &*(uaddr2 as *const core::sync::atomic::AtomicU32) };
            use core::sync::atomic::Ordering::SeqCst;
            let anterior = match op & 7 {
                0 => a.swap(oparg, SeqCst),
                1 => a.fetch_add(oparg, SeqCst),
                2 => a.fetch_or(oparg, SeqCst),
                3 => a.fetch_and(!oparg, SeqCst),
                4 => a.fetch_xor(oparg, SeqCst),
                _ => return (-38, 0), // -ENOSYS, como Linux con un op desconocido
            };
            let cumple = match cmp {
                0 => anterior == cmparg,
                1 => anterior != cmparg,
                2 => (anterior as i32) < (cmparg as i32),
                3 => (anterior as i32) <= (cmparg as i32),
                4 => (anterior as i32) > (cmparg as i32),
                5 => (anterior as i32) >= (cmparg as i32),
                _ => return (-38, 0),
            };
            let mut n = futex::despertar(kc, ku, val, !0);
            if cumple {
                let (kc2, ku2) = futex::clave(cr3, uaddr2, privado);
                n += futex::despertar(kc2, ku2, timeout_ptr as u32, !0);
            }
            { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                serial::write_str("[FUTEX] WAKE_OP op="); serial::write_usize((op & 7) as usize);
                serial::write_str(" cmp="); serial::write_usize(cmp as usize);
                serial::write_str(" anterior="); serial::write_usize(anterior as usize);
                serial::write_str(if cumple { " cumple despertados=" } else { " no cumple despertados=" });
                serial::write_usize(n as usize); serial::write_str("\n");
            }
            (n, 0)
        }
        FUTEX_LOCK_PI | FUTEX_LOCK_PI2 | FUTEX_TRYLOCK_PI => {
            // [T-018] Mutex con herencia de prioridad (PTHREAD_PRIO_INHERIT). La
            // palabra guarda el tid del dueño; FUTEX_WAITERS (bit 31) avisa de que
            // hay esperadores y el núcleo TRASPASA la propiedad al desbloquear
            // (escribe el tid del elegido). Sin herencia de prioridad efectiva (el
            // planificador no tiene prioridades que heredar): la semántica de
            // propiedad y traspaso es la de Linux, y es la que glibc necesita.
            const FUTEX_WAITERS: u32 = 0x8000_0000;
            const FUTEX_TID_MASK: u32 = 0x3FFF_FFFF;
            if !paging::is_user_range_writable(uaddr, 4) { return (-14, 0); }
            let tid = pid as u32;
            // SAFETY: `uaddr` está alineada a 4 y `is_user_range_writable` acaba de dejarla presente y
            // escribible en el CR3 cargado; nadie la desmapea mientras se tiene el cerrojo grande.
            // AtomicU32 tiene la disposición de u32 y la comparte con el programa, que la usa con
            // atómicas igual. La espera de abajo suelta el cerrojo: tras
            // ella se vuelve a validar la palabra antes de tocarla por `a`.
            let a = unsafe { &*(uaddr as *const core::sync::atomic::AtomicU32) };
            use core::sync::atomic::Ordering::SeqCst;
            // Plazo: LOCK_PI = absoluto CLOCK_REALTIME; LOCK_PI2 = absoluto CLOCK_MONOTONIC
            // salvo FUTEX_CLOCK_REALTIME. (Sólo se lee al inscribirse; en las
            // reentradas por reinicio de syscall manda el plazo de la inscripción.)
            let mut plazo = 0u64;
            if cmd != FUTEX_TRYLOCK_PI && timeout_ptr != 0 {
                if !verify_user_buffer(timeout_ptr, 16) { return (-14, 0); }
                let mut ts = [0u8; 16];
                if paging::copy_from_user(&mut ts, timeout_ptr, 16).is_err() { return (-14, 0); }
                let sec = i64::from_ne_bytes(ts[0..8].try_into().unwrap_or([0; 8]));
                let nsec = i64::from_ne_bytes(ts[8..16].try_into().unwrap_or([0; 8]));
                if nsec < 0 || nsec >= 1_000_000_000 || sec < 0 { return (-22, 0); }
                let ticks_ts = (sec as u64) * 100 + (nsec as u64 + 9_999_999) / 10_000_000;
                plazo = if cmd == FUTEX_LOCK_PI || opu & FUTEX_CLOCK_REALTIME != 0 {
                    let epoch_ahora = crate::time::rtc::now_epoch() as u64;
                    ahora + (sec as u64).saturating_sub(epoch_ahora) * 100
                } else { ticks_ts }.max(1);
            }
            // Reentrada tras dormir (reinicio transparente de la syscall).
            if futex::inscrito(pid) {
                // Había inscripción: si nos traspasaron el mutex (la palabra lleva
                // nuestro tid) hemos terminado; si no, `preparar_espera` decide
                // abajo entre plazo, señal o volver a dormir.
                if a.load(SeqCst) & FUTEX_TID_MASK == tid { futex::retirar(pid); return (0, 0); }
            }
            let mut intentos = 0;
            loop {
                let v = a.load(SeqCst);
                if v & FUTEX_TID_MASK == 0 {
                    // [2.2.0] Conserva FUTEX_OWNER_DIED (dueño muerto con la lista
                    // robusta) para que la libc devuelva EOWNERDEAD, como Linux.
                    if a.compare_exchange(v, tid | (v & (FUTEX_WAITERS | robusta::FUTEX_OWNER_DIED)), SeqCst, SeqCst).is_ok() {
                        futex::retirar(pid);
                        return (0, 0);
                    }
                    intentos += 1; if intentos > 64 { return (-11, 0); }
                    continue;
                }
                if v & FUTEX_TID_MASK == tid { return (-35, 0); } // -EDEADLK
                if cmd == FUTEX_TRYLOCK_PI { return (-11, 0); }   // -EAGAIN (EBUSY para glibc)
                if v & FUTEX_WAITERS == 0 {
                    if a.compare_exchange(v, v | FUTEX_WAITERS, SeqCst, SeqCst).is_err() { continue; }
                }
                let esperado = v | FUTEX_WAITERS;
                let actual = a.load(SeqCst);
                // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                // campos.
                // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                // vuelta); es el mismo trato que da `poner_listo`.
                let sigkill = unsafe { (*cur).sig_pending & (1u64 << process::signals::SIGKILL as u64) != 0 };
                match futex::preparar_espera(pid, cr3, uaddr, (kc, ku), esperado, actual, !0, plazo, sigkill, ahora) {
                    futex::Espera::Inmediato(0) => {
                        // Despertado por UNLOCK_PI: la palabra ya lleva nuestro tid.
                        if a.load(SeqCst) & FUTEX_TID_MASK == tid { return (0, 0); }
                        continue;
                    }
                    futex::Espera::Inmediato(-11) => { intentos += 1; if intentos > 64 { return (-11, 0); } continue; }
                    futex::Espera::Inmediato(r) => return (r, 0),
                    futex::Espera::Bloquear { plazo } => {
                        // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                        // campos.
                        unsafe {
                            (*cur).state = process::ProcessState::Blocked;
                            (*cur).sleep_until = if plazo != 0 { plazo.min(ahora + 900) } else { 0 };
                            // [T-190] Sólo SIGKILL lo despierta: con otras señales un
                            // mutex PI no se interrumpe (vuelve a esperar), como en Linux.
                            (*cur).espera_interrumpible = crate::process::ESPERA_MATABLE;
                        }
                        let cs = saved_cs_from_rsp(current_rsp);
                        let owner_cr3 = paging::read_cr3();
                        let new_rsp = process::schedule_desde_syscall(current_rsp, cs);
                        if new_rsp != 0 {
                            let restart = rewind_syscall_entry(current_rsp, owner_cr3);
                            return (if restart { SYSCALL_RESTART } else { 0 }, new_rsp);
                        }
                        resume_current_running();
                        loop {
                            if futex::fue_despertado(pid) { futex::retirar(pid); break; }
                            // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                            // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                            // campos.
                            // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                            // vuelta); es el mismo trato que da `poner_listo`.
                            if unsafe { (*cur).sig_pending & (1u64 << process::signals::SIGKILL as u64) != 0 } { futex::retirar(pid); return (-4, 0); }
                            if plazo != 0 && crate::time::pit::ticks() >= plazo { futex::retirar(pid); return (-110, 0); }
                            process::wait_hlt_preemptible();
                            crate::net::poll();
                            wake_sleepers();
                            // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                            // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                            // campos.
                            // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                            // vuelta); es el mismo trato que da `poner_listo`.
                            unsafe { if (*cur).state != process::ProcessState::Running { (*cur).state = process::ProcessState::Running; } }
                        }
                        // [T-224] La espera soltó el cerrojo grande: otro hilo pudo
                        // desmapear o proteger la palabra. Se valida otra vez antes de
                        // volver a tocarla por `a`.
                        if !paging::is_user_range_writable(uaddr, 4) { return (-14, 0); }
                        if a.load(SeqCst) & FUTEX_TID_MASK == tid { return (0, 0); }
                        continue;
                    }
                }
            }
        }
        FUTEX_UNLOCK_PI => {
            const FUTEX_WAITERS: u32 = 0x8000_0000;
            const FUTEX_TID_MASK: u32 = 0x3FFF_FFFF;
            if !paging::is_user_range_writable(uaddr, 4) { return (-14, 0); }
            let tid = pid as u32;
            // SAFETY: `uaddr` está alineada a 4 y `is_user_range_writable` acaba de dejarla presente y
            // escribible en el CR3 cargado; nadie la desmapea mientras se tiene el cerrojo grande.
            // AtomicU32 tiene la disposición de u32 y la comparte con el programa, que la usa con
            // atómicas igual. La referencia no pasa de este brazo, que
            // no suelta el cerrojo.
            let a = unsafe { &*(uaddr as *const core::sync::atomic::AtomicU32) };
            use core::sync::atomic::Ordering::SeqCst;
            let v = a.load(SeqCst);
            if v & FUTEX_TID_MASK != tid { return (-1, 0); } // -EPERM: no es el dueño
            match futex::elegir_pi(kc, ku) {
                Some((w, quedan)) => {
                    // Traspaso: la palabra pasa a llevar el tid del elegido ANTES de
                    // que pueda correr (ver `elegir_pi`).
                    let nuevo = (w as u32 & FUTEX_TID_MASK) | if quedan { FUTEX_WAITERS } else { 0 };
                    let mut cur_v = v;
                    while let Err(obs) = a.compare_exchange(cur_v, nuevo, SeqCst, SeqCst) {
                        if obs & FUTEX_TID_MASK != tid { futex::listo_pi(w); return (-1, 0); }
                        cur_v = obs;
                    }
                    futex::listo_pi(w);
                    // Traza acotada: las 8 primeras por arranque (la sonda T-018 genera
                    // ~25 000 traspasos; el total sale en `/proc/smp` como despertares).
                    static TRASPASOS_TRAZADOS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
                    if TRASPASOS_TRAZADOS.fetch_add(1, SeqCst) < 8 {
                        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[FUTEX] UNLOCK_PI traspaso tid=");
                            serial::write_usize(tid as usize);
                            serial::write_str(" -> tid=");
                            serial::write_usize(w as usize);
                            serial::write_str(if quedan { " (quedan esperadores)\n" } else { "\n" });
                        }
                    }
                    (0, 0)
                }
                None => {
                    let mut cur_v = v;
                    while let Err(obs) = a.compare_exchange(cur_v, 0, SeqCst, SeqCst) {
                        if obs & FUTEX_TID_MASK != tid { return (-1, 0); }
                        cur_v = obs;
                    }
                    (0, 0)
                }
            }
        }
        _ => (-22, 0), // -EINVAL
    }
}

fn sys_epoll_create1(flags: i32) -> i64 {
    const VALID_FLAGS: i32 = 0x80000; // EPOLL_CLOEXEC
    if (flags & !VALID_FLAGS) != 0 {
        return -22; // -EINVAL
    }
    let id = match process::epoll_alloc(flags as u32) {
        Some(i) => i,
        None => return -24, // -EMFILE
    };
    let proc = match process::current_process() {
        Some(p) => p,
        None => {
            process::epoll_close(id);
            return -24;
        }
    };
    let cloexec = (flags & 0x80000) != 0;
    let mut entry = process::FdEntry::new(process::FdType::Epoll(id));
    entry.flags = if cloexec { 1 } else { 0 };

    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i64,
        None => {
            process::epoll_close(id);
            -24 // -EMFILE
        }
    }
}

fn sys_epoll_ctl(epfd: i32, op: i32, fd: i32, event_ptr: usize) -> i64 {
    let mut event = process::EpollEvent::default();
    if op != EPOLL_CTL_DEL {
        if !verify_user_buffer(event_ptr, core::mem::size_of::<process::EpollEvent>()) {
            return -14;
        }
        let ev_bytes = crate::mem::plain::as_bytes_mut(&mut event);
        if paging::copy_from_user(ev_bytes, event_ptr, ev_bytes.len()).is_err() {
            return -14;
        }
    }
    epoll_ctl_impl(epfd, op, fd, event)
}

// [T-006] Linux x86-64 empaqueta epoll_event a 12 bytes (events + data),
// mientras que la ABI nativa conserva repr(C) y 16 bytes.
fn sys_linux_epoll_ctl(epfd: i32, op: i32, fd: i32, event_ptr: usize) -> i64 {
    let mut event = process::EpollEvent::default();
    if op != EPOLL_CTL_DEL {
        if !verify_user_buffer(event_ptr, 12) { return -14; }
        let mut raw = [0u8; 12];
        if paging::copy_from_user(&mut raw, event_ptr, 12).is_err() { return -14; }
        event.events = u32::from_ne_bytes([raw[0], raw[1], raw[2], raw[3]]);
        event.data = u64::from_ne_bytes([
            raw[4], raw[5], raw[6], raw[7], raw[8], raw[9], raw[10], raw[11],
        ]);
    }
    epoll_ctl_impl(epfd, op, fd, event)
}

fn epoll_ctl_impl(epfd: i32, op: i32, fd: i32, event: process::EpollEvent) -> i64 {
    if epfd < 0 || epfd as usize >= process::MAX_FDS { return -9; }
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    if epfd == fd { return -22; }

    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };

    let ep_id = match process::fd_get(proc, epfd as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Epoll(id) => id,
            _ => return -22,
        },
        None => return -9,
    };

    if process::fd_get(proc, fd as usize).is_none() {
        return -9;
    }

    let mut table = process::EPOLL_TABLE.lock();
    let inst = match table.instances.get_mut(ep_id as usize) {
        Some(i) if i.in_use => i,
        _ => return -9,
    };

    match op {
        EPOLL_CTL_ADD => {
            for w in inst.watches.iter() {
                if w.in_use && w.fd == fd {
                    return -17; // -EEXIST
                }
            }
            for w in inst.watches.iter_mut() {
                if !w.in_use {
                    w.fd = fd;
                    w.event = event;
                    w.in_use = true;
                    return 0;
                }
            }
            -28 // -ENOSPC
        }
        EPOLL_CTL_DEL => {
            for w in inst.watches.iter_mut() {
                if w.in_use && w.fd == fd {
                    w.in_use = false;
                    w.fd = -1;
                    return 0;
                }
            }
            -2 // -ENOENT
        }
        EPOLL_CTL_MOD => {
            for w in inst.watches.iter_mut() {
                if w.in_use && w.fd == fd {
                    w.event = event;
                    return 0;
                }
            }
            -2 // -ENOENT
        }
        _ => -22, // -EINVAL
    }
}

fn sys_epoll_wait(epfd: i32, events_ptr: usize, maxevents: i32, timeout: i32) -> i64 {
    if maxevents <= 0 { return -22; }
    let required_size = (maxevents as usize).saturating_mul(core::mem::size_of::<process::EpollEvent>());
    if !verify_user_buffer(events_ptr, required_size) { return -14; }
    let mut events = [process::EpollEvent::default(); 16];
    let capacity = (maxevents as usize).min(events.len());
    let count = epoll_wait_impl(epfd, &mut events[..capacity], timeout);
    if count <= 0 { return count; }
    let slice = crate::mem::plain::slice_as_bytes(&events[..count as usize]);
    if paging::copy_to_user(events_ptr, slice).is_err() { return -14; }
    count
}

fn sys_linux_epoll_wait(epfd: i32, events_ptr: usize, maxevents: i32, timeout: i32) -> i64 {
    if maxevents <= 0 { return -22; }
    let required_size = (maxevents as usize).saturating_mul(12);
    if !verify_user_buffer(events_ptr, required_size) { return -14; }
    let mut events = [process::EpollEvent::default(); 16];
    let capacity = (maxevents as usize).min(events.len());
    let count = epoll_wait_impl(epfd, &mut events[..capacity], timeout);
    if count <= 0 { return count; }
    let mut packed = [0u8; 16 * 12];
    for (idx, event) in events[..count as usize].iter().enumerate() {
        let base = idx * 12;
        packed[base..base + 4].copy_from_slice(&event.events.to_ne_bytes());
        packed[base + 4..base + 12].copy_from_slice(&event.data.to_ne_bytes());
    }
    let bytes_to_copy = count as usize * 12;
    if paging::copy_to_user(events_ptr, &packed[..bytes_to_copy]).is_err() { return -14; }
    count
}

fn epoll_wait_impl(epfd: i32, events_out: &mut [process::EpollEvent], timeout: i32) -> i64 {
    if epfd < 0 || epfd as usize >= process::MAX_FDS { return -9; }
    let maxevents = events_out.len() as i32;
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };

    let ep_id = match process::fd_get(proc, epfd as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Epoll(id) => id,
            _ => return -22,
        },
        None => return -9,
    };

    // [2.2.0] El plazo antes que el tick de inicio: si entre los dos pasa un
    // tick, la espera sólo se alarga (nunca vence antes de lo pedido).
    let wait_ticks = if timeout > 0 { crate::time::pit::ticks_relativos((timeout as u64) * 1_000_000) } else { 0 };
    let start_tick = crate::time::pit::ticks();

    loop {
        let mut ready_count = 0usize;
        let mut ready_events = [process::EpollEvent::default(); 16];

        {
            let table = process::EPOLL_TABLE.lock();
            let inst = match table.instances.get(ep_id as usize) {
                Some(i) if i.in_use => i,
                _ => return -9,
            };

            for w in inst.watches.iter() {
                if !w.in_use { continue; }
                let p_status = check_fd_poll(proc, w.fd, w.event.events as i16);
                let revents = (p_status & (w.event.events as i16)) | (p_status & (POLLERR | POLLHUP));
                if revents != 0 {
                    if ready_count < (maxevents as usize).min(ready_events.len()) {
                        ready_events[ready_count] = process::EpollEvent {
                            events: revents as u32,
                            _pad0: 0,
                            data: w.event.data,
                        };
                        ready_count += 1;
                    }
                }
            }
        }

        if ready_count > 0 || timeout == 0 {
            if ready_count > 0 {
                events_out[..ready_count].copy_from_slice(&ready_events[..ready_count]);
            }
            return ready_count as i64;
        }

        if timeout > 0 && crate::time::pit::ticks().wrapping_sub(start_tick) >= wait_ticks {
            return 0;
        }

        // [FIX EXIT-DEADLOCK-3] POSIX: una señal entregable (p. ej. el SIGCHLD
        // de un hijo que acaba de morir) interrumpe la espera con EINTR. Sin
        // esto, un padre (cmake/libuv) en epoll_wait no volvía a usuario, no
        // corría su manejador y el self-pipe de despertar nunca se llenaba:
        // lost wakeup total aunque los ticks siguieran re-chequeando.
        if process::signals::senal_interrumpe() {
            return -4;
        }

        // [FIX EXIT-DEADLOCK-3] Aparcar en `Blocked` (convención de las esperas
        // con despertar por evento): un wake clásico (`Blocked -> Ready`, p. ej.
        // el SIGCHLD de un hijo zombie) rescata al durmiente aunque el bucle no
        // llegue a re-chequear; además lo hace reclamable desde otra CPU.
        //
        // Park with a one-tick deadline instead of `sleep_until == 0`:
        // `wake_blocked` (the per-tick sweep) only revives Blocked processes
        // whose deadline expired, so a waiter parked with no deadline that
        // loses the CPU here is never rescheduled: pipe/sockpair data, closes
        // and EOFs do not target generic epoll waiters, and the watched fds
        // would never be re-scanned (this is the ninja/CMake AUTOMOC hang).
        // The one-tick deadline makes the sweep revive the waiter every tick
        // so the loop re-scans the fds with level-triggered semantics; an
        // explicit wake (SIGCHLD, futex) only makes it faster.
        // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
        // que nadie más mueve ni libera mientras corre (ver `current_raw`).
        unsafe {
            let cur = process::current_raw();
            if !cur.is_null() {
                (*cur).state = process::ProcessState::Blocked;
                (*cur).sleep_until = crate::time::pit::ticks().wrapping_add(1);
            }
        }
        crate::process::scheduler::wait_hlt_preemptible();
        // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
        // que nadie más mueve ni libera mientras corre (ver `current_raw`).
        unsafe {
            let cur = process::current_raw();
            if !cur.is_null() {
                (*cur).sleep_until = 0;
                (*cur).state = process::ProcessState::Running;
            }
        }
    }
}

fn sys_sysinfo(info_ptr: usize) -> i64 {
    if !verify_user_buffer(info_ptr, core::mem::size_of::<SysInfo>()) {
        return -14; // -EFAULT
    }
    let uptime_secs = crate::time::pit::ticks() / 100;
    let proc_count = process::active_process_count();
    let info = SysInfo {
        uptime: uptime_secs as i64,
        // [2.2.0] Carga media real (antes 1.00 fijo): avenrun en SI_LOAD_SHIFT=16.
        loads: { let c = process::carga::carga(0); [c[0] << (16 - process::carga::FSHIFT), c[1] << (16 - process::carga::FSHIFT), c[2] << (16 - process::carga::FSHIFT)] },
        // [b191 / T-011] Cifras reales: marcos de usuario del asignador físico (antes se
        // devolvía el montículo del núcleo, 64 MiB, y el JVM concluía "Too small maximum heap").
        totalram: { let (t, _, _, _) = crate::mem::marcos::estadisticas(); (t * PAGE_SIZE) as u64 },
        freeram: { let (_, l, _, _) = crate::mem::marcos::estadisticas(); (l * PAGE_SIZE) as u64 },
        sharedram: 0,
        bufferram: 0,
        totalswap: 0,
        freeswap: 0,
        procs: proc_count,
        pad: 0,
        _pad1: 0,
        totalhigh: 0,
        freehigh: 0,
        mem_unit: 1,
        _pad2: 0,
        _reserved: [],
    };
    let info_bytes = crate::mem::plain::as_bytes(&info);
    if paging::copy_to_user(info_ptr, info_bytes).is_err() {
        return -14;
    }
    0
}

fn sys_getrandom(buf_ptr: usize, buflen: usize, flags: u32) -> i64 {
    const VALID_FLAGS: u32 = 1 | 2; // GRND_NONBLOCK | GRND_RANDOM
    if (flags & !VALID_FLAGS) != 0 {
        return -22; // -EINVAL
    }
    if buflen == 0 {
        return 0;
    }
    if !verify_user_buffer(buf_ptr, buflen) {
        return -14; // -EFAULT
    }
    let mut kbuf = [0u8; 128];
    let mut total = 0usize;
    let mut state: u64 = crate::time::pit::read_tsc_now() ^ 0x517cc1b727220a95 ^ (crate::time::pit::ticks() << 16);

    while total < buflen {
        let chunk_size = (buflen - total).min(128);
        for chunk in kbuf[..chunk_size].chunks_mut(8) {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            let val = state.wrapping_mul(0x2545F4914F6CDD1D);
            let bytes = val.to_ne_bytes();
            let clen = chunk.len();
            chunk.copy_from_slice(&bytes[..clen]);
        }
        if paging::copy_to_user(buf_ptr + total, &kbuf[..chunk_size]).is_err() {
            return -14;
        }
        total += chunk_size;
    }
    total as i64
}

fn sys_openat(dirfd: i32, path_ptr: usize, flags: u32, modo: u32) -> i64 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    match con_dirfd(dirfd, || sys_open(path_ptr, flags, modo)) { Ok(r) => r, Err(e) => e as i64 }
}

fn sys_mkdirat(dirfd: i32, path_ptr: usize, mode: u32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    match con_dirfd(dirfd, || sys_mkdir(path_ptr, mode) as i32) { Ok(r) => r, Err(e) => e }
}

fn sys_unlinkat(dirfd: i32, path_ptr: usize, flags: i32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    if (flags & !AT_REMOVEDIR) != 0 {
        return -22; // -EINVAL
    }
    match con_dirfd(dirfd, || if (flags & AT_REMOVEDIR) != 0 { sys_rmdir(path_ptr) } else { sys_unlink(path_ptr) }) { Ok(r) => r, Err(e) => e }
}

fn sys_readlinkat(dirfd: i32, path_ptr: usize, buf_ptr: usize, bufsiz: usize) -> i64 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    match con_dirfd(dirfd, || sys_readlink(path_ptr, buf_ptr, bufsiz)) { Ok(r) => r, Err(e) => e as i64 }
}

fn sys_fstatat(dirfd: i32, path_ptr: usize, stat_ptr: usize, flags: i32) -> i32 {
    const AT_NO_AUTOMOUNT: i32 = 0x800;
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    if (flags & !(AT_SYMLINK_NOFOLLOW | AT_EMPTY_PATH | AT_NO_AUTOMOUNT)) != 0 {
        return -22; // -EINVAL
    }
    // [2.1.0] `fstatat(fd, "", AT_EMPTY_PATH)` es fstat(fd) (fstat(AT_FDCWD) es
    // el cwd): glibc lo usa en la emulación de fchmodat con AT_SYMLINK_NOFOLLOW
    // sobre un descriptor O_PATH. Antes devolvía EINVAL.
    if (flags & AT_EMPTY_PATH) != 0 && path_ptr != 0 {
        let mut b = [0u8; 1];
        if paging::copy_from_user(&mut b, path_ptr, 1).is_ok() && b[0] == 0 {
            if !verify_user_buffer(stat_ptr, core::mem::size_of::<Stat>()) { return -14; }
            let st = if dirfd == AT_FDCWD {
                match process::current_process() {
                    Some(p) => {
                        let cwd = alloc::string::String::from(core::str::from_utf8(&p.cwd[..p.cwd_len]).unwrap_or("/"));
                        stat_path_internal(if cwd.is_empty() { "/" } else { &cwd })
                    }
                    None => Err(-3),
                }
            } else {
                fstat_interno(dirfd)
            };
            return match st {
                Ok(st) => {
                    let bytes = crate::mem::plain::as_bytes(&st);
                    if paging::copy_to_user(stat_ptr, bytes).is_ok() { 0 } else { -14 }
                }
                Err(e) => if e < 0 { e } else { -2 },
            };
        }
    }
    let flags = flags & AT_SYMLINK_NOFOLLOW;
    match con_dirfd(dirfd, || if (flags & AT_SYMLINK_NOFOLLOW) != 0 { sys_lstat(path_ptr, stat_ptr) as i32 } else { sys_stat(path_ptr, stat_ptr) as i32 }) { Ok(r) => r, Err(e) => e }
}

static MEMFD_COUNTER: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);

fn sys_memfd_create(name_ptr: usize, flags: u32) -> i64 {
    const VALID_FLAGS: u32 = MFD_CLOEXEC | MFD_ALLOW_SEALING;
    if (flags & !VALID_FLAGS) != 0 {
        return -22; // -EINVAL
    }
    if !verify_user_string(name_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut name_buf = [0u8; 64];
    let name_len = match paging::copy_from_user(&mut name_buf, name_ptr, 64) {
        Ok(n) => n,
        Err(()) => return -14,
    };
    let actual_len = name_buf.iter().position(|&b| b == 0).unwrap_or(name_len);
    if actual_len == 0 {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };

    let id = MEMFD_COUNTER.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let mut path = [0u8; 64];
    let prefix = b"/tmp/.memfd_";
    path[..prefix.len()].copy_from_slice(prefix);
    let mut p_idx = prefix.len();
    let mut id_buf = [0u8; 10];
    let mut id_val = id;
    let mut id_len = 0;
    if id_val == 0 {
        id_buf[0] = b'0';
        id_len = 1;
    } else {
        while id_val > 0 {
            id_buf[id_len] = b'0' + (id_val % 10) as u8;
            id_val /= 10;
            id_len += 1;
        }
        id_buf[..id_len].reverse();
    }
    path[p_idx..p_idx + id_len].copy_from_slice(&id_buf[..id_len]);
    p_idx += id_len;

    let path_str = match core::str::from_utf8(&path[..p_idx]) {
        Ok(s) => s,
        Err(_) => return -14,
    };

    let create_res = vfs::with_ramfs(|ram| ram.create(path_str));
    if !create_res {
        return -12; // -ENOMEM
    }

    let mut info = process::FsFileInfo {
        ofd: cerrojos::nueva_ofd(),
        path: [0; 256],
        path_len: p_idx,
        size: 0,
        flags: 0x0002, // O_RDWR
        pos: 0,
    };
    info.path[..p_idx].copy_from_slice(&path[..p_idx]);

    let mut entry = process::FdEntry::new(process::FdType::FsFile(info));
    if (flags & MFD_CLOEXEC) != 0 {
        entry.flags = 1;
    }
    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i64,
        None => -24, // -EMFILE
    }
}

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmVersion {
        major: i32, minor: i32, patch: i32,
        // [T-224] Relleno explícito (el que antes ponía el compilador): `Plain` no admite huecos.
        _pad0: u32,
        name_len: u64, name: u64, date_len: u64, date: u64, desc_len: u64, desc: u64,
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmGetCap { capability: u64, value: u64 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmModeInfo {
        clock: u32,
        hdisplay: u16, hsync_start: u16, hsync_end: u16, htotal: u16, hskew: u16,
        vdisplay: u16, vsync_start: u16, vsync_end: u16, vtotal: u16, vscan: u16,
        vrefresh: u32, flags: u32, type_: u32, name: [u8; 32],
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmCardRes {
        fb_ptr: u64, crtc_ptr: u64, connector_ptr: u64, encoder_ptr: u64,
        count_fbs: u32, count_crtcs: u32, count_connectors: u32, count_encoders: u32,
        min_width: u32, max_width: u32, min_height: u32, max_height: u32,
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmConnector {
        encoders_ptr: u64, modes_ptr: u64, props_ptr: u64, prop_values_ptr: u64,
        count_modes: u32, count_props: u32, count_encoders: u32,
        encoder_id: u32, connector_id: u32, connector_type: u32, connector_type_id: u32,
        connection: u32, mm_width: u32, mm_height: u32, subpixel: u32, pad: u32,
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmEncoder { encoder_id: u32, encoder_type: u32, crtc_id: u32, possible_crtcs: u32, possible_clones: u32 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmCrtc {
        connectors_ptr: u64, count_connectors: u32, crtc_id: u32, fb_id: u32,
        x: u32, y: u32, gamma_size: u32, mode_valid: u32, mode: DrmModeInfo,
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmPageFlip { crtc_id: u32, fb_id: u32, flags: u32, reserved: u32, user_data: u64 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmFb { fb_id: u32, width: u32, height: u32, pitch: u32, bpp: u32, depth: u32, handle: u32 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmFb2 {
        fb_id: u32, width: u32, height: u32, pixel_format: u32, flags: u32,
        handles: [u32; 4], pitches: [u32; 4], offsets: [u32; 4], pad: u32,
        modifier: [u64; 4],
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmCreateDumb { height: u32, width: u32, bpp: u32, flags: u32, handle: u32, pitch: u32, size: u64 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmMapDumb { handle: u32, pad: u32, offset: u64 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmDestroyDumb { handle: u32 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmGemClose { handle: u32, pad: u32 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmPlaneRes { plane_id_ptr: u64, count_planes: u32, pad: u32 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmObjProps {
        props_ptr: u64, prop_values_ptr: u64, count_props: u32,
        obj_id: u32, obj_type: u32, pad: u32,
    }
}

const _: [(); 64] = [(); core::mem::size_of::<DrmVersion>()];
const _: [(); 68] = [(); core::mem::size_of::<DrmModeInfo>()];
const _: [(); 64] = [(); core::mem::size_of::<DrmCardRes>()];
const _: [(); 80] = [(); core::mem::size_of::<DrmConnector>()];
const _: [(); 104] = [(); core::mem::size_of::<DrmCrtc>()];
const _: [(); 24] = [(); core::mem::size_of::<DrmPageFlip>()];
const _: [(); 28] = [(); core::mem::size_of::<DrmFb>()];
const _: [(); 104] = [(); core::mem::size_of::<DrmFb2>()];
const _: [(); 32] = [(); core::mem::size_of::<DrmCreateDumb>()];
const _: [(); 16] = [(); core::mem::size_of::<DrmMapDumb>()];
const _: [(); 16] = [(); core::mem::size_of::<DrmPlaneRes>()];
const _: [(); 32] = [(); core::mem::size_of::<DrmObjProps>()];

const DRM_IOCTL_VERSION: u64 = 0xc0406400;
const DRM_IOCTL_GET_CAP: u64 = 0xc010640c;
const DRM_IOCTL_GEM_CLOSE: u64 = 0x40086409;
const DRM_IOCTL_MODE_GETRESOURCES: u64 = 0xc04064a0;
const DRM_IOCTL_MODE_GETCRTC: u64 = 0xc06864a1;
const DRM_IOCTL_MODE_SETCRTC: u64 = 0xc06864a2;
const DRM_IOCTL_MODE_GETENCODER: u64 = 0xc01464a6;
const DRM_IOCTL_MODE_GETCONNECTOR: u64 = 0xc05064a7;
const DRM_IOCTL_MODE_GETFB: u64 = 0xc01c64ad;
const DRM_IOCTL_MODE_ADDFB: u64 = 0xc01c64ae;
const DRM_IOCTL_MODE_RMFB: u64 = 0xc00464af;
const DRM_IOCTL_MODE_PAGE_FLIP: u64 = 0xc01864b0;
const DRM_IOCTL_MODE_ADDFB2: u64 = 0xc06864b8;
const DRM_IOCTL_MODE_CREATE_DUMB: u64 = 0xc02064b2;
const DRM_IOCTL_MODE_MAP_DUMB: u64 = 0xc01064b3;
const DRM_IOCTL_MODE_DESTROY_DUMB: u64 = 0xc00464b4;
const DRM_IOCTL_MODE_GETPLANERESOURCES: u64 = 0xc01064b5;
const DRM_IOCTL_MODE_OBJ_GETPROPERTIES: u64 = 0xc02064b9;

fn es_ioctl_drm(request: u64) -> bool {
    matches!(request,
        DRM_IOCTL_VERSION | DRM_IOCTL_GET_CAP | DRM_IOCTL_GEM_CLOSE |
        DRM_IOCTL_MODE_GETRESOURCES | DRM_IOCTL_MODE_GETCRTC | DRM_IOCTL_MODE_SETCRTC |
        DRM_IOCTL_MODE_GETENCODER | DRM_IOCTL_MODE_GETCONNECTOR | DRM_IOCTL_MODE_GETFB |
        DRM_IOCTL_MODE_ADDFB | DRM_IOCTL_MODE_ADDFB2 | DRM_IOCTL_MODE_RMFB | DRM_IOCTL_MODE_PAGE_FLIP |
        DRM_IOCTL_MODE_CREATE_DUMB | DRM_IOCTL_MODE_MAP_DUMB | DRM_IOCTL_MODE_DESTROY_DUMB |
        DRM_IOCTL_MODE_GETPLANERESOURCES | DRM_IOCTL_MODE_OBJ_GETPROPERTIES)
}

fn drm_leer<T: crate::mem::plain::Plain>(arg: usize) -> Result<T, i64> {
    if !verify_user_buffer(arg, core::mem::size_of::<T>()) { return Err(-14); }
    let mut value: T = crate::mem::plain::zeroed();
    let bytes = crate::mem::plain::as_bytes_mut(&mut value);
    let len = bytes.len();
    paging::copy_from_user(bytes, arg, len).map_err(|_| -14i64)?;
    Ok(value)
}

fn drm_escribir<T: crate::mem::plain::Plain>(arg: usize, value: &T) -> i64 {
    if !verify_user_buffer(arg, core::mem::size_of::<T>()) { return -14; }
    let bytes = crate::mem::plain::as_bytes(value);
    if paging::copy_to_user(arg, bytes).is_err() { -14 } else { 0 }
}

fn drm_cadena(ptr: u64, capacity: u64, text: &[u8]) -> i64 {
    if capacity == 0 { return 0; }
    if ptr == 0 || !verify_user_buffer(ptr as usize, capacity as usize) { return -14; }
    // DRM_VERSION devuelve longitudes sin contar el NUL. libdrm reserva
    // longitud + 1, pero pasa solo `longitud` como capacidad en el segundo
    // ioctl y añade el NUL ella misma. Reservar otro byte aquí truncaba el
    // último carácter del nombre ("portix-vbe" -> "portix-vb").
    let n = (capacity as usize).min(text.len());
    if paging::copy_to_user(ptr as usize, &text[..n]).is_err() { return -14; }
    0
}

fn drm_ids(ptr: u64, capacity: u32, ids: &[u32]) -> i64 {
    if ids.is_empty() || (capacity as usize) < ids.len() { return 0; }
    let bytes = crate::mem::plain::slice_as_bytes(ids);
    if ptr == 0 || !verify_user_buffer(ptr as usize, bytes.len()) { return -14; }
    if paging::copy_to_user(ptr as usize, bytes).is_err() { -14 } else { 0 }
}

fn drm_modo() -> Result<DrmModeInfo, i64> {
    let fb = *crate::graphics::driver::framebuffer::FB_MODE.lock();
    if fb.phys == 0 || fb.width == 0 || fb.height == 0 || !matches!(fb.bpp, 24 | 32) { return Err(-19); }
    let w = fb.width as u16;
    let h = fb.height as u16;
    let mut mode = DrmModeInfo {
        clock: (fb.width * fb.height * 60 / 1000) as u32,
        hdisplay: w, hsync_start: w, hsync_end: w, htotal: w, hskew: 0,
        vdisplay: h, vsync_start: h, vsync_end: h, vtotal: h, vscan: 0,
        vrefresh: 60, flags: 0, type_: (1 << 6) | (1 << 3), name: [0; 32],
    };
    let name = alloc::format!("{}x{}", fb.width, fb.height);
    let n = name.len().min(mode.name.len() - 1);
    mode.name[..n].copy_from_slice(&name.as_bytes()[..n]);
    Ok(mode)
}

fn sys_drm_ioctl(file_id: u32, request: u64, arg: usize) -> i64 {
    if !crate::drivers::gpu::drm_device::disponible() { return -19; }
    match request {
        DRM_IOCTL_VERSION => {
            let mut v = match drm_leer::<DrmVersion>(arg) { Ok(v) => v, Err(e) => return e };
            v.major = 1; v.minor = 0; v.patch = 0;
            let name = b"portix-vbe";
            let date = b"20261105";
            let desc = b"Portix firmware framebuffer dumb KMS";
            v.name_len = name.len() as u64; v.date_len = date.len() as u64; v.desc_len = desc.len() as u64;
            let rc = drm_cadena(v.name, match drm_leer::<DrmVersion>(arg) { Ok(old) => old.name_len, Err(e) => return e }, name);
            if rc != 0 { return rc; }
            let old = match drm_leer::<DrmVersion>(arg) { Ok(old) => old, Err(e) => return e };
            let rc = drm_cadena(v.date, old.date_len, date); if rc != 0 { return rc; }
            let rc = drm_cadena(v.desc, old.desc_len, desc); if rc != 0 { return rc; }
            drm_escribir(arg, &v)
        }
        DRM_IOCTL_GET_CAP => {
            let mut cap = match drm_leer::<DrmGetCap>(arg) { Ok(v) => v, Err(e) => return e };
            cap.value = match cap.capability { 1 => 1, 3 => 24, 4 => 1, _ => return -22 };
            drm_escribir(arg, &cap)
        }
        DRM_IOCTL_MODE_OBJ_GETPROPERTIES => {
            let mut p = match drm_leer::<DrmObjProps>(arg) { Ok(v) => v, Err(e) => return e };
            let valid = p.obj_id == 1 && matches!(p.obj_type, 0xcccccccc | 0xc0c0c0c0);
            if !valid { return -2; }
            // El backend VBE legacy todavia no expone propiedades KMS.
            p.count_props = 0;
            drm_escribir(arg, &p)
        }
        DRM_IOCTL_MODE_GETPLANERESOURCES => {
            let mut p = match drm_leer::<DrmPlaneRes>(arg) { Ok(v) => v, Err(e) => return e };
            // SETCRTC es la ruta legacy real; no hay planos universales que enumerar.
            p.count_planes = 0;
            drm_escribir(arg, &p)
        }
        DRM_IOCTL_MODE_GETRESOURCES => {
            let mut r = match drm_leer::<DrmCardRes>(arg) { Ok(v) => v, Err(e) => return e };
            let fbs = crate::drivers::gpu::drm_device::fb_ids();
            let crtcs = [1u32]; let connectors = [1u32]; let encoders = [1u32];
            let rc = drm_ids(r.fb_ptr, r.count_fbs, &fbs); if rc != 0 { return rc; }
            let rc = drm_ids(r.crtc_ptr, r.count_crtcs, &crtcs); if rc != 0 { return rc; }
            let rc = drm_ids(r.connector_ptr, r.count_connectors, &connectors); if rc != 0 { return rc; }
            let rc = drm_ids(r.encoder_ptr, r.count_encoders, &encoders); if rc != 0 { return rc; }
            let fb = *crate::graphics::driver::framebuffer::FB_MODE.lock();
            r.count_fbs = fbs.len() as u32; r.count_crtcs = 1; r.count_connectors = 1; r.count_encoders = 1;
            r.min_width = fb.width as u32; r.max_width = fb.width as u32;
            r.min_height = fb.height as u32; r.max_height = fb.height as u32;
            drm_escribir(arg, &r)
        }
        DRM_IOCTL_MODE_GETCONNECTOR => {
            let old = match drm_leer::<DrmConnector>(arg) { Ok(v) => v, Err(e) => return e };
            if old.connector_id != 1 { return -2; }
            let mode = match drm_modo() { Ok(v) => v, Err(e) => return e };
            let mut c = old;
            c.encoder_id = 1; c.connector_type = 15; c.connector_type_id = 1;
            c.connection = 1; c.mm_width = 0; c.mm_height = 0; c.subpixel = 0; c.pad = 0;
            if old.count_modes >= 1 {
                if old.modes_ptr == 0 { return -14; }
                let rc = drm_escribir(old.modes_ptr as usize, &mode); if rc != 0 { return rc; }
            }
            let rc = drm_ids(old.encoders_ptr, old.count_encoders, &[1]); if rc != 0 { return rc; }
            c.count_modes = 1; c.count_props = 0; c.count_encoders = 1;
            drm_escribir(arg, &c)
        }
        DRM_IOCTL_MODE_GETENCODER => {
            let old = match drm_leer::<DrmEncoder>(arg) { Ok(v) => v, Err(e) => return e };
            if old.encoder_id != 1 { return -2; }
            let e = DrmEncoder { encoder_id: 1, encoder_type: 5, crtc_id: 1, possible_crtcs: 1, possible_clones: 0 };
            drm_escribir(arg, &e)
        }
        DRM_IOCTL_MODE_GETCRTC => {
            let old = match drm_leer::<DrmCrtc>(arg) { Ok(v) => v, Err(e) => return e };
            if old.crtc_id != 1 { return -2; }
            let mode = match drm_modo() { Ok(v) => v, Err(e) => return e };
            let c = DrmCrtc { connectors_ptr: 0, count_connectors: 0, crtc_id: 1,
                fb_id: crate::drivers::gpu::drm_device::current_fb(), x: 0, y: 0,
                gamma_size: 0, mode_valid: 1, mode };
            drm_escribir(arg, &c)
        }
        DRM_IOCTL_MODE_SETCRTC => {
            let c = match drm_leer::<DrmCrtc>(arg) { Ok(v) => v, Err(e) => return e };
            if c.count_connectors != 1 || c.connectors_ptr == 0 { return -22; }
            let connector = match drm_leer::<u32>(c.connectors_ptr as usize) { Ok(v) => v, Err(e) => return e };
            if connector != 1 { return -2; }
            match crate::drivers::gpu::drm_device::set_crtc(c.crtc_id, c.fb_id, c.x, c.y,
                c.mode_valid, c.mode.hdisplay, c.mode.vdisplay) {
                Ok(()) => 0,
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_PAGE_FLIP => {
            let f = match drm_leer::<DrmPageFlip>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::page_flip(file_id, f.crtc_id, f.fb_id, f.flags, f.reserved, f.user_data) {
                Ok(()) => 0,
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_ADDFB => {
            let f = match drm_leer::<DrmFb>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::add_fb(f.handle, f.width, f.height, f.pitch, f.bpp, f.depth) {
                Ok(n) => drm_escribir(arg, &DrmFb { fb_id: n.id, width: n.width, height: n.height,
                    pitch: n.pitch, bpp: n.bpp, depth: n.depth, handle: n.handle }),
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_ADDFB2 => {
            let mut f = match drm_leer::<DrmFb2>(arg) { Ok(v) => v, Err(e) => return e };
            let linear = f.flags == 0 || (f.flags == 2 && f.modifier.iter().all(|&m| m == 0));
            let one_plane = f.handles[1..].iter().all(|&v| v == 0)
                && f.pitches[1..].iter().all(|&v| v == 0)
                && f.offsets.iter().all(|&v| v == 0);
            if f.pixel_format != 0x34325258 || !linear || !one_plane { return -22; }
            match crate::drivers::gpu::drm_device::add_fb(
                f.handles[0], f.width, f.height, f.pitches[0], 32, 24) {
                Ok(n) => { f.fb_id = n.id; drm_escribir(arg, &f) },
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_GETFB => {
            let f = match drm_leer::<DrmFb>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::get_fb(f.fb_id) {
                Ok(n) => drm_escribir(arg, &DrmFb { fb_id: n.id, width: n.width, height: n.height,
                    pitch: n.pitch, bpp: n.bpp, depth: n.depth, handle: n.handle }),
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_RMFB => {
            let id = match drm_leer::<u32>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::rm_fb(id) { Ok(()) => 0, Err(e) => e }
        }
        DRM_IOCTL_MODE_CREATE_DUMB => {
            let c = match drm_leer::<DrmCreateDumb>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::create_dumb(c.width, c.height, c.bpp, c.flags) {
                Ok(n) => drm_escribir(arg, &DrmCreateDumb { height: n.height, width: n.width, bpp: n.bpp,
                    flags: 0, handle: n.handle, pitch: n.pitch, size: n.size }),
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_MAP_DUMB => {
            let m = match drm_leer::<DrmMapDumb>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::map_dumb(m.handle) {
                Ok(offset) => drm_escribir(arg, &DrmMapDumb { handle: m.handle, pad: 0, offset }),
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_DESTROY_DUMB => {
            let d = match drm_leer::<DrmDestroyDumb>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::destroy_dumb(d.handle) { Ok(()) => 0, Err(e) => e }
        }
        DRM_IOCTL_GEM_CLOSE => {
            let d = match drm_leer::<DrmGemClose>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::destroy_dumb(d.handle) { Ok(()) => 0, Err(e) => e }
        }
        _ => -22,
    }
}

/// Estado termios real de la consola (tty de control de los procesos `run`).
/// Valores iniciales = los que TCGETS ha reportado siempre (TEST 315/2862
/// dependen de B38400, VMIN=1 y VEOF=4). TCSETS lo actualiza y TCGETS lo
/// devuelve: `stty` puede leer y fijar banderas con persistencia real.
static TERMIOS_CONSOLA: Spinlock<[u8; 36]> = Spinlock::new([
    0x00, 0x45, 0x00, 0x00, // c_iflag  = ICRNL|IXON|IUTF8 (0x4500)
    0x05, 0x00, 0x00, 0x00, // c_oflag  = OPOST|ONLCR (0x5)
    0xbf, 0x04, 0x00, 0x00, // c_cflag  = B38400|CS8|CREAD|HUPCL (0x4bf)
    0x3b, 0x8a, 0x00, 0x00, // c_lflag  = ISIG|ICANON|ECHO|ECHOE|ECHOK|ECHOCTL|ECHOKE|IEXTEN
    0x00,                   // c_line
    3, 28, 127, 21, 4, 0, 1, 0, 17, 19, 26, 0, 18, 15, 23, 22, 0, 0, 0, // c_cc[19]
]);

fn sys_ioctl(fd: i32, request: u64, arg: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    // [HITO2-DIAG] TODO ioctl sobre Null (/dev/udmabuf comparte tipo con
    // /dev/null): el guard solo capturaba UDMABUF_CREATE (0x7542) y en
    // v46+ hubo 0 llamadas — ver qué cmd real hace Mesa tras el open.
    if let process::FdType::Device(info) = &entry.fd_type {
        if info.dev_type == process::DeviceType::Null {
            serial::write_str("[NULL-IOCTL] fd=");
            serial::write_usize(fd as usize);
            serial::write_str(" req=");
            serial::write_hex(request as usize);
            serial::write_str("\n");
        }
    }
    if es_ioctl_drm(request) {
        match &entry.fd_type {
            process::FdType::Device(info) if info.dev_type == process::DeviceType::Drm => {
                return sys_drm_ioctl(info.pos, request, arg);
            }
            _ => return -25,
        }
    }

    // [HITO2] /dev/udmabuf: UDMABUF_CREATE devuelve el NUEVO fd como valor
    // del ioctl (asi lo hace el driver real de Linux). El stub anterior caia
    // en el default del match (-EINVAL) y Mesa (libgallium), que sondea
    // /dev/udmabuf al iniciar junto a /proc/stat, desreferenciaba el
    // resultado NULL (#PF CR2=0x1B, RIP en libgallium) y mataba a SDL2 con
    // SIGSEGV en la fase 6 de la sonda. Devolvemos un clon del memfd
    // origen: sus paginas son comunes y el mmap del cliente las resuelve
    // eager (fix de memfd_compartido en sys_mmap).
    const UDMABUF_CREATE: u64 = 0x4018_7542; // _IOW('u', 0x42, 24 B: memfd, flags, offset, size)
    if request == UDMABUF_CREATE || (request & 0xffff) == 0x7542 {
        serial::write_str("[UDMABUF] CREATE pid=");
        serial::write_usize(proc.pid as usize);
        serial::write_str(" req=");
        serial::write_hex(request as usize);
        serial::write_str("\n");
        if arg == 0 || !verify_user_buffer(arg, 24) { return -14; }
        let mut raw = [0u8; 24];
        if paging::copy_from_user(&mut raw, arg, 24).is_err() { return -14; }
        let memfd = i32::from_ne_bytes(raw[0..4].try_into().unwrap());
        let offset = u64::from_ne_bytes(raw[8..16].try_into().unwrap());
        let size = u64::from_ne_bytes(raw[16..24].try_into().unwrap());
        if memfd < 0 || size == 0 { return -22; }
        let e = match process::fd_get(proc, memfd as usize) { Some(e) => *e, None => return -9 };
        let tam = match &e.fd_type {
            process::FdType::FsFile(info) => {
                if !crate::mem::shared_pages::es_memfd(&info.path[..info.path_len]) { return -22; }
                info.size
            }
            _ => return -22,
        };
        if offset > tam || size > tam - offset { return -22; }
        let clon = process::fd_clone_entry(&e);
        let p2 = match process::current_process() { Some(p) => p, None => return -9 };
        return match process::fd_alloc(p2, clon) {
            Some(n) => n as i64,
            None => -24, // -EMFILE
        };
    }

    match request {
        // [b190] FIOCLEX / FIONCLEX: poner o quitar FD_CLOEXEC por ioctl. CPython los usa
        // como via rapida de set_inheritable() al abrir cada modulo (open_code): sin ellos
        // devolvia EINVAL y el interprete moria con "Failed to import encodings module".
        0x5451 | 0x5450 => {
            let p2 = match process::current_process() { Some(p) => p, None => return -9 };
            match process::fd_get_mut(p2, fd as usize) {
                Some(e) => { e.flags = if request == 0x5451 { e.flags | 1 } else { e.flags & !1 }; 0 }
                None => -9,
            }
        }
        0x540E => { // [T-006] TIOCSCTTY: login_tty tras setsid/forkpty
            match entry.fd_type {
                process::FdType::PtySlave(id) => process::tiocsctty(id),
                _ => -25, // ENOTTY
            }
        }
        // [CONTROL DE TRABAJOS] grupo en primer plano de consola o del PTY correspondiente.
        0x540F => { // TIOCGPGRP
            if !verify_user_buffer(arg, 4) { return -14; }
            let pg = match entry.fd_type {
                process::FdType::PtyMaster(id) | process::FdType::PtySlave(id) => {
                    process::pty_fg_pgid(id).unwrap_or(0)
                }
                _ => crate::process::fg_pgid(),
            } as u32;
            if paging::copy_to_user(arg, &pg.to_le_bytes()).is_err() { return -14; }
            0
        }
        0x5410 => { // TIOCSPGRP
            if !verify_user_buffer(arg, 4) { return -14; }
            let mut b = [0u8; 4];
            if paging::copy_from_user(&mut b, arg, 4).is_err() { return -14; }
            let pg = u32::from_le_bytes(b) as u64;
            if pg == 0 { return -22; }
            match entry.fd_type {
                process::FdType::PtyMaster(id) | process::FdType::PtySlave(id) => {
                    process::pty_set_fg_pgid(id, pg)
                }
                _ => {
                    // Sólo el grupo de primer plano (o quien ignora SIGTTOU) puede ceder la consola.
                    if let Some(err) = crate::process::signals::tty_access_check(crate::process::signals::SIGTTOU) {
                        return err;
                    }
                    crate::process::set_fg_pgid(pg);
                    0
                }
            }
        }
        TIOCGWINSZ => {
            match &entry.fd_type {
                process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr | process::FdType::Device(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) => {
                    if !verify_user_buffer(arg, core::mem::size_of::<WinSize>()) {
                        return -14; // -EFAULT
                    }
                    // [TERM-R3] Con una sesión del terminal del escritorio, el tamaño
                    // real de la rejilla (readline y ncurses ajustan a él).
                    let (filas, cols) = match &entry.fd_type {
                        process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) => (25, 80),
                        _ => crate::ui::terminal_r3::tamano().unwrap_or((25, 80)),
                    };
                    let ws = WinSize {
                        ws_row: filas,
                        ws_col: cols,
                        ws_xpixel: cols.saturating_mul(8),
                        ws_ypixel: filas.saturating_mul(16),
                    };
                    let ws_bytes = crate::mem::plain::as_bytes(&ws);
                    if paging::copy_to_user(arg, ws_bytes).is_err() {
                        return -14;
                    }
                    0
                }
                _ => -25, // -ENOTTY
            }
        }
        TIOCSWINSZ => {
            match &entry.fd_type {
                process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr | process::FdType::Device(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) => {
                    if !verify_user_buffer(arg, core::mem::size_of::<WinSize>()) {
                        return -14; // -EFAULT
                    }
                    0
                }
                _ => -25, // -ENOTTY
            }
        }
        TCGETS => {
            const TERMIOS_NUCLEO: usize = 36;
            match &entry.fd_type {
                process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr | process::FdType::Device(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) => {
                    if !verify_user_buffer(arg, TERMIOS_NUCLEO) {
                        return -14; // -EFAULT
                    }
                    // [T-004] struct termios del NUCLEO Linux: 4 banderas de 32 bits
                    // + c_line + c_cc[19] = 36 bytes, SIN velocidades (la velocidad va
                    // en CBAUD de c_cflag: 0x0F = B38400). El estado es REAL: lo
                    // actualiza TCSETS y lo respeta la disciplina del PTY.
                    let raw = match &entry.fd_type {
                        process::FdType::PtyMaster(id) | process::FdType::PtySlave(id) => process::pty_termios(*id),
                        _ => *TERMIOS_CONSOLA.lock(),
                    };
                    if paging::copy_to_user(arg, &raw).is_err() {
                        return -14;
                    }
                    0
                }
                _ => -25, // -ENOTTY
            }
        }
        TCSETS | TCSETSW | TCSETSF => {
            match &entry.fd_type {
                process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr | process::FdType::Device(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) => {
                    if !verify_user_buffer(arg, 36) { // [T-004] termios del nucleo Linux: 36 bytes
                        return -14;
                    }
                    let mut raw = [0u8; 36];
                    if paging::copy_from_user(&mut raw, arg, 36).is_err() {
                        return -14;
                    }
                    match &entry.fd_type {
                        process::FdType::PtyMaster(id) | process::FdType::PtySlave(id) => process::pty_set_termios(*id, &raw),
                        _ => { *TERMIOS_CONSOLA.lock() = raw; }
                    }
                    0
                }
                _ => -25,
            }
        }
        0x80045430 => { // TIOCGPTN (get pty number)
            match &entry.fd_type {
                process::FdType::PtyMaster(id) => {
                    if !verify_user_buffer(arg, 4) { return -14; }
                    let id_val = *id as i32;
                    if paging::copy_to_user(arg, &id_val.to_ne_bytes()).is_err() {
                        return -14;
                    }
                    0
                }
                _ => -25, // -ENOTTY
            }
        }
        0x40045431 => { // TIOCSPTLCK (lock/unlock pty)
            match &entry.fd_type {
                process::FdType::PtyMaster(id) => {
                    if !verify_user_buffer(arg, 4) { return -14; }
                    let mut lock_val = [0u8; 4];
                    if paging::copy_from_user(&mut lock_val, arg, 4).is_err() {
                        return -14;
                    }
                    let lock = i32::from_ne_bytes(lock_val);
                    let mut ptab = process::PTY_TABLE.lock();
                    if let Some(pty) = ptab.ptys.get_mut(*id as usize) {
                        pty.locked = lock != 0;
                        0
                    } else {
                        -9
                    }
                }
                _ => -25, // -ENOTTY
            }
        }
        FIONREAD => {
            if !verify_user_buffer(arg, 4) {
                return -14; // -EFAULT
            }
            let bytes_avail: i32 = match &entry.fd_type {
                process::FdType::PipeRead(pipe_id) => {
                    let ptab = process::PIPE_TABLE.lock();
                    ptab.pipes.get(*pipe_id as usize).map(|p| p.count as i32).unwrap_or(0)
                }
                process::FdType::SocketPairEnd { read_pipe, .. } => {
                    let ptab = process::PIPE_TABLE.lock();
                    ptab.pipes.get(*read_pipe as usize).map(|p| p.count as i32).unwrap_or(0)
                }
                process::FdType::EventFd(id) => {
                    let table = process::EVENTFD_TABLE.lock();
                    if table.fds.get(*id as usize).map(|ef| ef.val > 0).unwrap_or(false) {
                        8
                    } else {
                        0
                    }
                }
                process::FdType::PtyMaster(id) => {
                    let ptab = process::PTY_TABLE.lock();
                    if let Some(pty) = ptab.ptys.get(*id as usize) {
                        let pipes = process::PIPE_TABLE.lock();
                        pipes.pipes.get(pty.master_pipe as usize).map(|p| p.count as i32).unwrap_or(0)
                    } else { 0 }
                }
                process::FdType::PtySlave(id) => {
                    let ptab = process::PTY_TABLE.lock();
                    if let Some(pty) = ptab.ptys.get(*id as usize) {
                        let pipes = process::PIPE_TABLE.lock();
                        pipes.pipes.get(pty.slave_pipe as usize).map(|p| p.count as i32).unwrap_or(0)
                    } else { 0 }
                }
                process::FdType::FsFile(info) => {
                    let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
                    vfs::meta_fs(path_str).map(|m| (m.3.saturating_sub(info.pos as usize)) as i32).unwrap_or(0)
                }
                _ => 0,
            };
            if paging::copy_to_user(arg, &bytes_avail.to_ne_bytes()).is_err() {
                return -14;
            }
            0
        }
        FIONBIO => {
            if !verify_user_buffer(arg, 4) { return -14; }
            let mut raw = [0u8; 4];
            if paging::copy_from_user(&mut raw, arg, 4).is_err() { return -14; }
            let activo = i32::from_ne_bytes(raw) != 0;
            let proc = match process::current_process() { Some(p) => p, None => return -9 };
            match process::fd_get_mut(proc, fd as usize) {
                Some(e) => { process::fd_fijar_no_bloqueante(e, activo); 0 }
                None => -9,
            }
        }
        // [T-098] Portix no tiene dispositivos loop (retirados el 2026-12-07; si vuelven,
        // será con RFC propia). Antes estas peticiones devolvían 0 sin hacer nada y
        // LOOP_GET_STATUS64 rellenaba ceros: un programa creía haber asociado un fichero.
        // Las del tipo 'L' (LOOP_SET_FD 0x4C00 … LOOP_CTL_GET_FREE 0x4C82) dan ENOTTY,
        // lo mismo que Linux sobre un descriptor que no es un dispositivo loop.
        0x4C00..=0x4CFF => -25, // -ENOTTY
        _ => -22, // -EINVAL
    }
}

fn sys_setsockopt(fd: i32, level: i32, optname: i32, optval: usize, optlen: u32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match &entry.fd_type {
        process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } => {}
        _ => return -88, // -ENOTSOCK
    }
    if level != SOL_SOCKET {
        return -92; // -ENOPROTOOPT
    }
    if optlen == 0 || !verify_user_buffer(optval, optlen as usize) {
        return -14; // -EFAULT
    }
    // [D-BUS] SO_PASSCRED se guarda de verdad en el socket: dbus-daemon lo
    // activa para autenticar por credenciales (EXTERNAL). Aceptarlo con un
    // "0" sin efecto dejaria el handshake a medias y sin sintoma visible.
    if optname == SO_PASSCRED {
        let mut v = [0u8; 4];
        if paging::copy_from_user(&mut v, optval, 4).is_err() {
            return -14;
        }
        let activo = i32::from_ne_bytes(v) != 0;
        if let process::FdType::Socket(id) = entry.fd_type {
            crate::net::socket::set_passcred(id, activo);
            return 0;
        }
        // [D-BUS] El extremo ACEPTADO tambien puede recibir SO_PASSCRED (libdbus
        // lo pone en el socket de la conexion, no solo en el listener). Sin
        // anotarlo aqui, recvmsg no adjuntaba SCM_CREDENTIALS y el handshake
        // EXTERNAL del daemon se quedaba esperando: medido como "conecta y no
        // recibe respuesta" y, en GTK, como cliente que arranca y no conecta.
        if let process::FdType::SocketPairEnd { read_pipe, write_pipe } = entry.fd_type {
            if activo { crate::net::socket::marcar_passcred(read_pipe, write_pipe); }
            return 0;
        }
        return 0;
    }
    // [T-188] SO_REUSEADDR se guarda: lo mira bind para dejar compartir el puerto.
    if optname == SO_REUSEADDR {
        let mut v = [0u8; 4];
        if optlen < 4 || paging::copy_from_user(&mut v, optval, 4).is_err() {
            return if optlen < 4 { -22 } else { -14 };
        }
        if let process::FdType::Socket(id) = entry.fd_type {
            crate::net::socket::set_reuseaddr(id, i32::from_ne_bytes(v) != 0);
        }
        return 0;
    }
    match optname {
        SO_KEEPALIVE | SO_BROADCAST | SO_DEBUG | SO_DONTROUTE | SO_SNDBUF | SO_RCVBUF => 0,
        _ => -22, // -EINVAL
    }
}

fn sys_getsockopt(fd: i32, level: i32, optname: i32, optval: usize, optlen_ptr: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match &entry.fd_type {
        process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } => {}
        _ => return -88, // -ENOTSOCK
    }
    if level != SOL_SOCKET {
        return -92; // -ENOPROTOOPT
    }
    if !verify_user_buffer(optlen_ptr, 4) {
        return -14; // -EFAULT
    }
    let mut len_bytes = [0u8; 4];
    if paging::copy_from_user(&mut len_bytes, optlen_ptr, 4).is_err() {
        return -14;
    }
    let optlen = u32::from_ne_bytes(len_bytes) as usize;
    if optlen < 4 || !verify_user_buffer(optval, 4) {
        return -14; // -EFAULT
    }

    if optname == 17 { // SO_PEERCRED
        if optlen < 12 || !verify_user_buffer(optval, 12) {
            return -14;
        }
        crate::mem::plain::plain_struct! { #[repr(C)] #[derive(Clone, Copy)] struct Ucred { pid: i32, uid: u32, gid: u32 } }
        let cred = Ucred {
            pid: proc.pid as i32,
            uid: proc.uid,
            gid: proc.gid,
        };
        let cred_bytes = crate::mem::plain::as_bytes(&cred);
        if paging::copy_to_user(optval, cred_bytes).is_err() {
            return -14;
        }
        let out_len: u32 = 12;
        let _ = paging::copy_to_user(optlen_ptr, &out_len.to_ne_bytes());
        return 0;
    }

    let val: i32 = match optname {
        SO_TYPE => 1, // SOCK_STREAM
        SO_ERROR => 0,
        SO_REUSEADDR => match entry.fd_type { // [T-188] lo guardado (antes, 1 siempre)
            process::FdType::Socket(id) => crate::net::socket::get_reuseaddr(id) as i32,
            _ => 0,
        },
        SO_SNDBUF | SO_RCVBUF => 65536,
        SO_KEEPALIVE => 0,
        SO_PASSCRED => match entry.fd_type {
            process::FdType::Socket(id) => crate::net::socket::get_passcred(id) as i32,
            process::FdType::SocketPairEnd { read_pipe, write_pipe } =>
                crate::net::socket::passcred_de_par(read_pipe, write_pipe) as i32,
            _ => 0,
        },
        _ => return -22, // -EINVAL
    };

    if paging::copy_to_user(optval, &val.to_ne_bytes()).is_err() {
        return -14;
    }
    let out_len: u32 = 4;
    let _ = paging::copy_to_user(optlen_ptr, &out_len.to_ne_bytes());
    0
}

fn sys_sethostname(name_ptr: usize, len: usize) -> i64 {
    // [T-162, RFC-0025] Solo root (CAP_SYS_ADMIN en Linux), y antes que la
    // longitud, como Linux. Antes cualquier usuario cambiaba el nombre.
    if !llamador_es_root() {
        return -1; // -EPERM
    }
    if len == 0 || len > 64 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(name_ptr, len) {
        return -14; // -EFAULT
    }
    let mut kbuf = [0u8; 64];
    if paging::copy_from_user(&mut kbuf[..len], name_ptr, len).is_err() {
        return -14;
    }
    let mut h = HOSTNAME.lock();
    h.fill(0);
    h[..len].copy_from_slice(&kbuf[..len]);
    0
}

fn sys_gethostname(name_ptr: usize, len: usize) -> i64 {
    if len == 0 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(name_ptr, len) {
        return -14; // -EFAULT
    }
    let h = HOSTNAME.lock();
    let act_len = h.iter().position(|&b| b == 0).unwrap_or(h.len()).min(len - 1);
    let mut out = alloc::vec![0u8; act_len + 1];
    out[..act_len].copy_from_slice(&h[..act_len]);
    out[act_len] = 0;
    if paging::copy_to_user(name_ptr, &out).is_err() {
        return -14;
    }
    0
}

fn sys_gettimeofday(tv_ptr: usize, tz_ptr: usize) -> i64 {
    if tv_ptr != 0 {
        if !verify_user_buffer(tv_ptr, core::mem::size_of::<TimeVal>()) {
            return -14; // -EFAULT
        }
        // [2.2.0] Microsegundos de verdad (antes, múltiplos de 10 ms).
        let (sec, nsec) = crate::time::rtc::realtime();
        let tv = TimeVal { tv_sec: sec, tv_usec: nsec / 1000 };
        let tv_bytes = crate::mem::plain::as_bytes(&tv);
        if paging::copy_to_user(tv_ptr, tv_bytes).is_err() {
            return -14;
        }
    }
    if tz_ptr != 0 {
        if !verify_user_buffer(tz_ptr, core::mem::size_of::<TimeZone>()) {
            return -14;
        }
        let tz = TimeZone { tz_minuteswest: 0, tz_dsttime: 0 };
        let tz_bytes = crate::mem::plain::as_bytes(&tz);
        if paging::copy_to_user(tz_ptr, tz_bytes).is_err() {
            return -14;
        }
    }
    0
}

/// [2.2.0] TimeVal -> ticks del PIT, redondeando hacia arriba (un valor no
/// nulo nunca se queda en 0 ticks).
fn timeval_a_ticks(t: &TimeVal) -> u64 {
    (t.tv_sec as u64).saturating_mul(100).saturating_add(((t.tv_usec as u64) + 9_999) / 10_000)
}

fn ticks_a_timeval(t: u64) -> TimeVal {
    TimeVal { tv_sec: (t / 100) as i64, tv_usec: ((t % 100) * 10_000) as i64 }
}

/// Estado (restante, intervalo) en ticks de un temporizador de intervalo.
fn itimer_estado(p: &process::Process, which: i32) -> (u64, u64) {
    match which {
        ITIMER_REAL => {
            let cur = crate::time::pit::ticks();
            // Vencido pero aún sin barrer: queda «casi nada», no 0 (0 = desarmado).
            let rest = if p.alarm_ticks == 0 { 0 } else if p.alarm_ticks > cur { p.alarm_ticks - cur } else { 1 };
            (rest, if rest > 0 { p.itimer_real_intervalo } else { 0 })
        }
        ITIMER_VIRTUAL => (p.itimer_virt[0], p.itimer_virt[1]),
        _ => (p.itimer_prof[0], p.itimer_prof[1]),
    }
}

fn sys_getitimer(which: i32, curr_value_ptr: usize) -> i64 {
    if which != ITIMER_REAL && which != ITIMER_VIRTUAL && which != ITIMER_PROF {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(curr_value_ptr, core::mem::size_of::<ITimerVal>()) {
        return -14; // -EFAULT
    }
    // [2.2.0] Devuelve también el intervalo y los temporizadores de CPU (antes,
    // intervalo siempre 0 y VIRTUAL/PROF leían la alarma real).
    let (rest, iv) = process::current_process().map(|p| itimer_estado(p, which)).unwrap_or((0, 0));
    let mut it = ITimerVal { it_interval: ticks_a_timeval(iv), it_value: ticks_a_timeval(rest) };
    // [2.2.0] ITIMER_REAL va por el reloj de pared: lo que falta en microsegundos
    // (redondeado hacia arriba, como Linux) y nunca más de lo pedido.
    if which == ITIMER_REAL && rest > 0 {
        let vence = process::current_process().map(|p| p.alarm_ticks).unwrap_or(0);
        let us = ((crate::time::pit::ns_restantes(vence) + 999) / 1000).max(1);
        it.it_value = TimeVal { tv_sec: (us / 1_000_000) as i64, tv_usec: (us % 1_000_000) as i64 };
    }
    let it_bytes = crate::mem::plain::as_bytes(&it);
    if paging::copy_to_user(curr_value_ptr, it_bytes).is_err() {
        return -14;
    }
    0
}

fn sys_setitimer(which: i32, new_value_ptr: usize, old_value_ptr: usize) -> i64 {
    if which != ITIMER_REAL && which != ITIMER_VIRTUAL && which != ITIMER_PROF {
        return -22; // -EINVAL
    }
    // Linux acepta `new_value` NULL como «todo a cero» (desarmar).
    let mut new_it = ITimerVal::default();
    if new_value_ptr != 0 {
        if !verify_user_buffer(new_value_ptr, core::mem::size_of::<ITimerVal>()) {
            return -14; // -EFAULT
        }
        let new_bytes = crate::mem::plain::as_bytes_mut(&mut new_it);
        if paging::copy_from_user(new_bytes, new_value_ptr, new_bytes.len()).is_err() {
            return -14;
        }
    }
    let valido = |t: &TimeVal| t.tv_sec >= 0 && t.tv_usec >= 0 && t.tv_usec < 1_000_000;
    if !valido(&new_it.it_value) || !valido(&new_it.it_interval) {
        return -22; // -EINVAL
    }
    if old_value_ptr != 0 {
        let r = sys_getitimer(which, old_value_ptr);
        if r < 0 { return r; }
    }
    // [2.2.0] Intervalo y tipo reales (antes sólo ITIMER_REAL de un disparo, y
    // VIRTUAL/PROF armaban también la alarma real).
    let v = timeval_a_ticks(&new_it.it_value);
    let iv = if v > 0 { timeval_a_ticks(&new_it.it_interval) } else { 0 };
    if let Some(p) = process::current_process() {
        match which {
            ITIMER_REAL => {
                // [2.2.0] El primer vencimiento se cuenta desde ahora (ns), no desde el último tick.
                let ns = (new_it.it_value.tv_sec as u64).saturating_mul(1_000_000_000)
                    .saturating_add((new_it.it_value.tv_usec as u64) * 1000);
                p.alarm_ticks = if v > 0 { crate::time::pit::tick_objetivo(ns) } else { 0 };
                p.itimer_real_intervalo = iv;
            }
            ITIMER_VIRTUAL => p.itimer_virt = [v, iv],
            _ => p.itimer_prof = [v, iv],
        }
    }
    0
}

fn sys_mknod(path_ptr: usize, mode: u32, _dev: u64) -> i64 {
    if !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    let file_type = mode & 0o170000;
    if file_type != 0o010000 && file_type != 0o020000 && file_type != 0o100000 && file_type != 0o060000 {
        return -22; // -EINVAL
    }
    if (file_type == 0o020000 || file_type == 0o060000) && process::current_euid() != 0 {
        return -1; // -EPERM
    }
    if file_type == 0o060000 { return MKNOD_BLOQUES; }
    crear_nodo_especial(path, mode) as i64
}

/// [T-172] mknod/mknodat de un dispositivo de bloques (S_IFBLK): EPERM
/// también para root, documentado, «hasta que haga falta». Ningún controlador
/// de Portix atiende un nodo de bloques creado por el usuario (los discos se
/// leen por el VFS, no por /dev/sdX): es lo que Linux devuelve cuando el
/// sistema de ficheros no sabe crear nodos (`vfs_mknod` sin `->mknod`). Sin
/// root también es EPERM, como Linux sin CAP_MKNOD. Antes mknod daba EINVAL
/// (tipo desconocido) y mknodat, con root, creaba en /tmp un nodo que no
/// llevaba a ningún disco.
const MKNOD_BLOQUES: i64 = -1;

/// [CICLO 48] Crea un nodo en ramfs con el tipo pedido (S_IFIFO real: `open`
/// lo tratara como tuberia con nombre). Devuelve 0, -EEXIST o -ENOENT.
fn crear_nodo_especial(raw: &str, mode: u32) -> i32 {
    let mut buf = [0u8; 256];
    let n = resolver_con_cwd(raw, &mut buf);
    let path = core::str::from_utf8(&buf[..n]).unwrap_or("");
    let r = permiso_padre(&Credencial::ficheros(), path); // [T-189]
    if r != 0 { return r; }
    let umask = process::current_umask();
    if !vfs::is_ramfs_path(path) {
        // [T-001] En ext2 (y cualquier sistema del contrato) mknod de un
        // fichero regular es crear(2) y un FIFO es un inodo S_IFIFO real.
        // Dispositivos fuera de ramfs: EPERM, nunca un 0 sin nodo detrás.
        if mode & 0o170000 == 0o100000 || mode & 0o170000 == 0o010000 {
            // [T-001] fichero regular o FIFO: el contrato recibe tipo + permisos
            return match vfs::con_fs(path, |fs| fs.crear(path, (mode & 0o170000) | (mode & 0o777 & !umask))) {
                Some(Ok(())) => 0,
                Some(Err(e)) => -e,
                None => -30, // EROFS: /boot FAT, devfs
            };
        }
        return if vfs::con_fs(path, |_| ()).is_some() { -1 } else { -30 };
    }
    if vfs::with_ramfs(|ram| ram.get_metadata(path).is_some()) { return -17; } // -EEXIST
    let ok = vfs::with_ramfs(|ram| ram.create(path) && ram.set_type(path, mode & 0o170000, mode & 0o777 & !umask));
    if ok { 0 } else { -2 }
}

fn sys_fchdir(dirfd: i32) -> i32 {
    if dirfd < 0 || dirfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let (path_buf, path_len) = match process::fd_get(proc, dirfd as usize) {
        Some(entry) => match &entry.fd_type {
            process::FdType::FsFile(info) => (info.path, info.path_len),
            _ => return -20, // -ENOTDIR
        },
        None => return -9,
    };

    let path_str = match core::str::from_utf8(&path_buf[..path_len]) {
        Ok(s) => s,
        Err(_) => return -20, // -ENOTDIR
    };
    if !crate::drivers::storage::vfs::es_dir_fs(path_str) {
        return -20; // -ENOTDIR
    }
    if path_len > proc.cwd.len() { return -36; } // -ENAMETOOLONG (cwd de 256 B; antes `copy_from_slice` habría hecho PANIC)
    proc.cwd[..path_len].copy_from_slice(&path_buf[..path_len]);
    proc.cwd_len = path_len;
    0
}

/// Número mágico de `f_type` (statfs) y `fs_type` (statmount) para un tipo de
/// sistema de ficheros: una sola tabla para que los dos digan lo mismo.
fn magia_fs(tipo: &str) -> i64 {
    match tipo {
        t if t.starts_with("ext2") || t.starts_with("ext") => 0xEF53,
        t if t.starts_with("fat") || t.starts_with("vfat") => 0x4d44,
        t if t.starts_with("ramfs") || t.starts_with("tmpfs") || t == "devtmpfs" => 0x01021994,
        t if t.starts_with("proc") => 0x9fa0,
        _ => 0x50455254,
    }
}

/// [T-004] `struct statfs` de Linux x86-64 (120 bytes) rellenada con los datos
/// reales del sistema de ficheros que sirve `ruta` (`espacio()` y `tipo()`).
fn statfs_linux(ruta: &str, buf_ptr: usize) -> i64 {
    if !verify_user_buffer(buf_ptr, 120) { return -14; }
    let Some((libres, totales, bloque, tipo)) = crate::drivers::storage::vfs::con_fs(ruta, |fs| { let (l, t, b) = fs.espacio(); (l, t, b, fs.tipo()) }) else { return -2; };
    let f_type = magia_fs(tipo);
    let mut b = [0u8; 120];
    let mut w = |o: usize, v: u64| b[o..o + 8].copy_from_slice(&v.to_le_bytes());
    w(0, f_type as u64); w(8, bloque as u64); w(16, totales); w(24, libres); w(32, libres);
    w(40, 0); w(48, 0); // f_files/f_ffree: el contrato no los expone (0 = desconocido)
    w(56, 42); // f_fsid
    w(64, 255); w(72, bloque as u64); w(80, 0);
    if paging::copy_to_user(buf_ptr, &b).is_err() { return -14; }
    0
}

fn sys_statfs_linux(path_ptr: usize, buf_ptr: usize) -> i64 {
    let mut pb = [0u8; 256];
    let Some(ruta) = read_user_path(path_ptr, &mut pb) else { return -14 };
    if ruta != "/" && crate::drivers::storage::vfs::meta_fs(ruta).is_none() && !crate::drivers::storage::vfs::es_dir_fs(ruta) { return -2; }
    statfs_linux(ruta, buf_ptr)
}

fn sys_fstatfs_linux(fd: i32, buf_ptr: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    let Some(proc) = process::current_process() else { return -9 };
    match process::fd_get(proc, fd as usize).map(|e| e.fd_type) {
        Some(process::FdType::FsFile(info)) => {
            let Ok(ruta) = core::str::from_utf8(&info.path[..info.path_len]) else { return -22 };
            statfs_linux(ruta, buf_ptr)
        }
        Some(_) => statfs_linux("/", buf_ptr),
        None => -9,
    }
}

fn sys_symlinkat(target_ptr: usize, newdirfd: i32, linkpath_ptr: usize) -> i32 {
    if newdirfd != AT_FDCWD && (newdirfd < 0 || newdirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    match con_dirfd(newdirfd, || sys_symlink(target_ptr, linkpath_ptr)) { Ok(r) => r, Err(e) => e }
}

fn sys_linkat(olddirfd: i32, oldpath_ptr: usize, newdirfd: i32, newpath_ptr: usize, flags: i32) -> i32 {
    if olddirfd != AT_FDCWD && (olddirfd < 0 || olddirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if newdirfd != AT_FDCWD && (newdirfd < 0 || newdirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if (flags & !(AT_SYMLINK_FOLLOW | AT_SYMLINK_NOFOLLOW)) != 0 {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if olddirfd >= 0 && process::fd_get(proc, olddirfd as usize).is_none() {
        return -9;
    }
    if newdirfd >= 0 && process::fd_get(proc, newdirfd as usize).is_none() {
        return -9;
    }
    sys_link(oldpath_ptr, newpath_ptr) as i32
}

fn sys_renameat(olddirfd: i32, oldpath_ptr: usize, newdirfd: i32, newpath_ptr: usize) -> i32 {
    if olddirfd != AT_FDCWD && (olddirfd < 0 || olddirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if newdirfd != AT_FDCWD && (newdirfd < 0 || newdirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if olddirfd >= 0 && process::fd_get(proc, olddirfd as usize).is_none() {
        return -9;
    }
    if newdirfd >= 0 && process::fd_get(proc, newdirfd as usize).is_none() {
        return -9;
    }
    sys_rename(oldpath_ptr, newpath_ptr)
}

fn sys_fchmodat(dirfd: i32, path_ptr: usize, mode: u32, flags: i32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if (flags & !AT_SYMLINK_NOFOLLOW) != 0 {
        return -22;
    }
    match con_dirfd(dirfd, || sys_chmod(path_ptr, mode) as i32) { Ok(r) => r, Err(e) => e }
}

/// fchmodat2 (Linux 6.6): como fchmodat, más AT_EMPTY_PATH (= fchmod(dirfd)).
/// Con AT_SYMLINK_NOFOLLOW sobre un enlace simbólico Linux devuelve EOPNOTSUPP
/// (los enlaces no tienen modo propio); sobre el resto equivale a chmod.
fn sys_fchmodat2(dirfd: i32, path_ptr: usize, mode: u32, flags: i32) -> i32 {
    if (flags & !(AT_SYMLINK_NOFOLLOW | AT_EMPTY_PATH)) != 0 { return -22; }
    if (flags & AT_EMPTY_PATH) != 0 && path_ptr != 0 {
        let mut b = [0u8; 1];
        if paging::copy_from_user(&mut b, path_ptr, 1).is_ok() && b[0] == 0 {
            if dirfd == AT_FDCWD { return -22; }
            return sys_fchmod(dirfd, mode) as i32;
        }
    }
    if (flags & AT_SYMLINK_NOFOLLOW) != 0 {
        let mut pb = [0u8; 256];
        let es_enlace = match con_dirfd(dirfd, || {
            match read_user_path(path_ptr, &mut pb) {
                Some(p) => matches!(lstat_path_internal(p), Ok(st) if (st.st_mode & 0o170000) == 0o120000) as i32,
                None => 0,
            }
        }) { Ok(r) => r == 1, Err(_) => false };
        if es_enlace { return -95; } // -EOPNOTSUPP
    }
    sys_fchmodat(dirfd, path_ptr, mode, 0)
}

fn sys_fchownat(dirfd: i32, path_ptr: usize, owner: u32, group: u32, flags: i32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if (flags & !AT_SYMLINK_NOFOLLOW) != 0 {
        return -22;
    }
    match con_dirfd(dirfd, || sys_chown(path_ptr, owner, group) as i32) { Ok(r) => r, Err(e) => e }
}

fn sys_faccessat(dirfd: i32, path_ptr: usize, mode: i32, flags: i32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if (flags & !(AT_EACCESS | AT_SYMLINK_NOFOLLOW)) != 0 {
        return -22;
    }
    // [T-187] AT_EACCESS: con el uid efectivo; AT_SYMLINK_NOFOLLOW: el propio enlace.
    let efectivas = flags & AT_EACCESS != 0;
    let sin_seguir = flags & AT_SYMLINK_NOFOLLOW != 0;
    match con_dirfd(dirfd, || acceso_ruta(path_ptr, mode, efectivas, sin_seguir)) { Ok(r) => r, Err(e) => e }
}

/// [T-172] Valores especiales de `tv_nsec` en utimensat (Linux).
const UTIME_NOW: i64 = (1 << 30) - 1;
const UTIME_OMIT: i64 = (1 << 30) - 2;

/// [T-172] Lo que pide una llamada de fechas: `None` = las dos a la hora
/// actual (tiempos NULL o los dos UTIME_NOW); si no, cada fecha es
/// `Some(segundos)`, `Some(ahora)` con UTIME_NOW o `None` con UTIME_OMIT, y
/// `explicitos` dice que es un cambio explícito (ATTR_TIMES_SET de Linux).
struct PeticionTiempos {
    atime: Option<u64>,
    mtime: Option<u64>,
    explicitos: bool,
}

fn ahora_segundos() -> u64 {
    crate::time::rtc::now_epoch().max(0) as u64
}

/// [T-172] Traduce los dos `timespec` de utimensat. Err(-EINVAL) si un
/// `tv_nsec` no es válido ni especial, o un segundo es negativo (los
/// sistemas guardan segundos sin signo de 32 bits; el resto lo dice el FS).
fn peticion_de_timespec(t: Option<[(i64, i64); 2]>) -> Result<PeticionTiempos, i32> {
    let ahora = ahora_segundos();
    let v = match t {
        None => return Ok(PeticionTiempos { atime: Some(ahora), mtime: Some(ahora), explicitos: false }),
        Some(v) => v,
    };
    for &(sec, ns) in &v {
        if ns != UTIME_NOW && ns != UTIME_OMIT && !(0..1_000_000_000).contains(&ns) { return Err(-22); }
        if ns != UTIME_NOW && ns != UTIME_OMIT && sec < 0 { return Err(-22); }
    }
    if v[0].1 == UTIME_NOW && v[1].1 == UTIME_NOW {
        return Ok(PeticionTiempos { atime: Some(ahora), mtime: Some(ahora), explicitos: false });
    }
    let uno = |(sec, ns): (i64, i64)| match ns { UTIME_OMIT => None, UTIME_NOW => Some(ahora), _ => Some(sec as u64) };
    Ok(PeticionTiempos { atime: uno(v[0]), mtime: uno(v[1]), explicitos: true })
}

/// [T-172] Fija las fechas de `path` con la regla de Linux (`vfs_utimes` y
/// `setattr_prepare`): un cambio explícito exige ser el dueño (fsuid) o root,
/// si no EPERM; poner las dos a la hora actual vale también con permiso de
/// escritura, si no EACCES. ctime pasa a la hora actual. Antes utimensat y
/// utimes solo validaban los argumentos y devolvían 0 sin cambiar nada.
fn fijar_tiempos_ruta(path: &str, p: &PeticionTiempos, seguir: bool) -> i32 {
    if path.is_empty() { return -2; } // -ENOENT
    let m = match vfs::con_fs(path, |fs| if seguir { fs.metadatos(path) } else { fs.metadatos_sin_seguir(path) }) {
        Some(Ok(m)) => m,
        Some(Err(e)) => return -e,
        // devfs y /proc no guardan fechas: EROFS (como un montaje de solo lectura).
        None => return if stat_path_internal(path).is_err() { -2 } else { -30 },
    };
    if process::current_euid() != 0 {
        let fsuid = process::current_fsuid();
        if m.uid != fsuid {
            if p.explicitos { return -1; } // -EPERM
            let w = if process::en_grupo_actual(m.gid) { m.modo & 0o020 } else { m.modo & 0o002 };
            if w == 0 { return -13; } // -EACCES
        }
    }
    match vfs::con_fs(path, |fs| fs.fijar_tiempos(path, p.atime, p.mtime, seguir)) {
        Some(Ok(())) => 0,
        Some(Err(e)) => -e,
        None => -30,
    }
}

fn sys_utimensat(dirfd: i32, path_ptr: usize, times_ptr: usize, flags: i32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if (flags & !AT_SYMLINK_NOFOLLOW) != 0 {
        return -22;
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if dirfd >= 0 && process::fd_get(proc, dirfd as usize).is_none() {
        return -9;
    }
    let mut t: Option<[(i64, i64); 2]> = None;
    if times_ptr != 0 {
        if !verify_user_buffer(times_ptr, 32) {
            return -14;
        }
        let mut b = [0u8; 32];
        if paging::copy_from_user(&mut b, times_ptr, 32).is_err() {
            return -14;
        }
        let rd = |o: usize| i64::from_ne_bytes(b[o..o + 8].try_into().unwrap_or_default());
        t = Some([(rd(0), rd(8)), (rd(16), rd(24))]);
        // Linux: «nada que hacer; ni siquiera se mira la ruta».
        if rd(8) == UTIME_OMIT && rd(24) == UTIME_OMIT { return 0; }
    }
    let peticion = match peticion_de_timespec(t) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let seguir = flags & AT_SYMLINK_NOFOLLOW == 0;
    // utimensat(fd, NULL, ...) opera sobre el propio fd (futimens)
    if path_ptr == 0 {
        if dirfd < 0 { return -14; }
        if !seguir { return -22; }
        let (ruta, n) = match process::fd_get(proc, dirfd as usize).map(|e| match &e.fd_type {
            process::FdType::FsFile(info) => Some((info.path, info.path_len.min(255))),
            _ => None,
        }) {
            Some(Some(v)) => v,
            // Tuberías, sockets y demás no guardan fechas en Portix (fstat da 0).
            _ => return 0,
        };
        return match core::str::from_utf8(&ruta[..n]) {
            Ok(p) => fijar_tiempos_ruta(p, &peticion, true),
            Err(_) => -22,
        };
    }
    let r = con_dirfd(dirfd, || {
        let mut buf = [0u8; 256];
        match read_user_path(path_ptr, &mut buf) {
            Some(p) => fijar_tiempos_ruta(p, &peticion, seguir),
            None => -14,
        }
    });
    match r { Ok(v) => v, Err(e) => e }
}

/// [2.2.0] `struct rusage` del hijo `pid` que `wait4` recoge (RUSAGE_BOTH de
/// Linux: su grupo entero más los hijos que él recogió). Se llama ANTES del
/// reap, mientras su memoria y su contabilidad siguen ahí.
fn rusage_de_hijo(pid: u64) -> RUsage {
    let mut r = RUsage::default();
    if let Some(u) = process::uso_grupo(pid) {
        let rss = process::paginas_residentes(u.cr3).max(u.maxrss_pag).max(u.cmaxrss_pag);
        r.ru_utime = ticks_a_timeval(u.utime + u.cutime);
        r.ru_stime = ticks_a_timeval(u.stime + u.cstime);
        r.ru_maxrss = (rss * 4) as i64;
        poner_eventos(&mut r, &u.ev.mas(&u.cev));
    }
    r
}

/// [2.2.0] Cambios de contexto y fallos de página en la `struct rusage`.
fn poner_eventos(r: &mut RUsage, e: &process::Eventos) {
    r.ru_nvcsw = e.nvcsw as i64;
    r.ru_nivcsw = e.nivcsw as i64;
    r.ru_minflt = e.minflt as i64;
    r.ru_majflt = e.majflt as i64;
}

fn sys_getrusage(who: i32, usage_ptr: usize) -> i64 {
    if who != RUSAGE_SELF && who != RUSAGE_CHILDREN && who != RUSAGE_THREAD {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(usage_ptr, core::mem::size_of::<RUsage>()) {
        return -14; // -EFAULT
    }
    // [2.2.0] Contabilidad real (antes: utime = tiempo desde el arranque,
    // stime = la mitad y maxrss = 4096 fijo, igual para SELF, THREAD y
    // CHILDREN). Ticks de 10 ms del planificador; maxrss en KiB.
    let (tid_utime, tid_stime, tid_ev) = match process::current_process() {
        Some(p) => (p.utime, p.stime, p.ev),
        None => return -3,
    };
    let tg = process::tgid_actual();
    let uso = match process::uso_grupo(tg) { Some(u) => u, None => return -3 };
    let mut usage = RUsage::default();
    let (ut, st, rss) = match who {
        RUSAGE_CHILDREN => (uso.cutime, uso.cstime, uso.cmaxrss_pag),
        _ => {
            let pico = process::anotar_rss(tg, process::paginas_residentes(uso.cr3));
            if who == RUSAGE_THREAD { (tid_utime, tid_stime, pico) } else { (uso.utime, uso.stime, pico) }
        }
    };
    usage.ru_utime = ticks_a_timeval(ut);
    usage.ru_stime = ticks_a_timeval(st);
    usage.ru_maxrss = (rss * 4) as i64;
    poner_eventos(&mut usage, match who {
        RUSAGE_CHILDREN => &uso.cev,
        RUSAGE_THREAD => &tid_ev,
        _ => &uso.ev,
    });

    let usage_bytes = crate::mem::plain::as_bytes(&usage);
    if paging::copy_to_user(usage_ptr, usage_bytes).is_err() {
        return -14;
    }
    0
}

/// [T-172] prlimit64 con la regla de Linux. Otro proceso exige la de
/// `check_prlimit_permission` (la de leer de `acceso_proceso`: el mismo
/// proceso, root, o el uid y el gid reales del llamador coinciden con el real,
/// el efectivo y el guardado del objetivo), también para solo leer; si no,
/// EPERM. El límite nuevo se aplica con `process::fijar_rlimite` (blando >
/// duro, EINVAL; subir el duro sin root, EPERM) y el anterior se copia
/// después. Antes: sin root, EPERM incluso para bajar el límite propio; con
/// root, 0 sin aplicar nada; y con otro pid se leían los límites propios.
fn sys_prlimit64(pid: i32, resource: i32, new_limit_ptr: usize, old_limit_ptr: usize) -> i64 {
    if resource < 0 || resource >= process::RLIM_NLIMITS {
        return -22; // -EINVAL
    }
    if pid < 0 {
        return -3; // -ESRCH
    }
    if old_limit_ptr == 0 && new_limit_ptr == 0 {
        return -14; // -EFAULT
    }
    let mut nuevo: Option<RLimit64> = None;
    if new_limit_ptr != 0 {
        if !verify_user_buffer(new_limit_ptr, core::mem::size_of::<RLimit64>()) {
            return -14; // -EFAULT
        }
        let mut b = [0u8; 16];
        if paging::copy_from_user(&mut b, new_limit_ptr, 16).is_err() {
            return -14;
        }
        let cur = u64::from_ne_bytes(b[0..8].try_into().unwrap_or_default());
        let max = u64::from_ne_bytes(b[8..16].try_into().unwrap_or_default());
        nuevo = Some(RLimit64 { rlim_cur: cur, rlim_max: max });
    }
    if old_limit_ptr != 0 && !verify_user_buffer(old_limit_ptr, core::mem::size_of::<RLimit64>()) {
        return -14; // -EFAULT
    }
    let propio = process::current_process().map(|p| p.pid).unwrap_or(0);
    let objetivo = if pid == 0 || pid as u64 == propio { 0 } else { pid as u64 };
    if objetivo != 0 {
        if let Err(e) = acceso_proceso::comprobar(objetivo, acceso_proceso::Modo::Leer) {
            return e;
        }
    }
    // [b191] Misma tabla que getrlimit nativo (antes el 9 se trataba como NPROC=128 y era
    // RLIMIT_AS: el JVM leía "128 bytes de espacio de direcciones" → "Too small maximum heap").
    let viejo = match nuevo {
        Some(n) => process::fijar_rlimite(objetivo, resource, n.rlim_cur, n.rlim_max),
        None => process::rlimite_de_pid(objetivo, resource),
    };
    let (cur_val, max_val) = match viejo {
        Ok(v) => v,
        Err(e) => return e as i64,
    };
    if old_limit_ptr != 0 {
        let lim = RLimit64 {
            rlim_cur: cur_val,
            rlim_max: max_val,
        };
        let lim_bytes = crate::mem::plain::as_bytes(&lim);
        if paging::copy_to_user(old_limit_ptr, lim_bytes).is_err() {
            return -14;
        }
    }
    0
}

// ── Syscalls 150-159: Advanced POSIX & Linux Extensions ───────────────────

fn sys_clock_nanosleep(clock_id: i32, flags: i32, req_ptr: usize, rem_ptr: usize, current_rsp: u64) -> (i64, u64) {
    if clock_id != 0 && clock_id != 1 { // 0=CLOCK_REALTIME, 1=CLOCK_MONOTONIC
        return (-22, 0); // -EINVAL
    }
    if (flags & !TFD_TIMER_ABSTIME) != 0 {
        return (-22, 0); // -EINVAL
    }
    if !verify_user_buffer(req_ptr, core::mem::size_of::<Timespec>()) {
        return (-14, 0); // -EFAULT
    }
    let mut req = Timespec::default();
    let req_bytes = crate::mem::plain::as_bytes_mut(&mut req);
    if paging::copy_from_user(req_bytes, req_ptr, core::mem::size_of::<Timespec>()).is_err() {
        return (-14, 0);
    }
    if req.tv_sec < 0 || req.tv_nsec < 0 || req.tv_nsec >= 1_000_000_000 {
        return (-22, 0); // -EINVAL
    }
    if (flags & TFD_TIMER_ABSTIME) != 0 {
        // Absolute sleep
        let cur_sec = crate::time::pit::uptime_secs() as i64;
        let cur_nsec = ((crate::time::pit::ticks() % 100) * 10_000_000) as i64;
        let delta_sec = req.tv_sec - cur_sec;
        let delta_nsec = req.tv_nsec - cur_nsec;
        if delta_sec < 0 || (delta_sec == 0 && delta_nsec <= 0) {
            return (0, 0);
        }
        let (adj_sec, adj_nsec) = if delta_nsec < 0 {
            (delta_sec - 1, delta_nsec + 1_000_000_000)
        } else {
            (delta_sec, delta_nsec)
        };
        let rel_req = Timespec { tv_sec: adj_sec, tv_nsec: adj_nsec };
        let ticks = (rel_req.tv_sec as u64 * 100) + ((rel_req.tv_nsec as u64 + 9_999_999) / 10_000_000);
        if ticks == 0 {
            return (0, 0);
        }
        // [T-005] TIMER_ABSTIME: se duerme el intervalo RELATIVO calculado
        // (antes se pasaba el puntero al absoluto y se dormía ese valor).
        // CLOCK_REALTIME absoluto: el reloj de pared difiere del uptime; se
        // convierte restando el epoch actual.
        let ticks = if clock_id == 0 {
            let epoch = crate::time::rtc::now_epoch();
            let d = req.tv_sec - epoch;
            if d < 0 { return (0, 0); }
            (d as u64 * 100).saturating_add(((req.tv_nsec as u64) + 9_999_999) / 10_000_000).max(1)
        } else { ticks };
        // Absoluto: `rem` no se usa (Linux), pero sí el -EINTR y el reinicio.
        let _ = rem_ptr;
        let fin = crate::time::pit::ticks().wrapping_add(ticks);
        sueno::dormir_hasta(fin, req_ptr, 0, current_rsp)
    } else {
        sys_nanosleep(req_ptr, rem_ptr, current_rsp)
    }
}

fn sys_timerfd_create(clockid: i32, flags: i32) -> i64 {
    if clockid != 0 && clockid != 1 { // 0=CLOCK_REALTIME, 1=CLOCK_MONOTONIC
        return -22; // -EINVAL
    }
    if (flags & !(TFD_CLOEXEC | TFD_NONBLOCK)) != 0 {
        return -22; // -EINVAL
    }
    let id = match process::timerfd_alloc(clockid, flags) {
        Some(i) => i,
        None => return -24, // -EMFILE
    };
    let proc = match process::current_process() {
        Some(p) => p,
        None => {
            process::timerfd_close(id);
            return -24;
        }
    };
    let cloexec = (flags & TFD_CLOEXEC) != 0;
    let mut entry = process::FdEntry::new(process::FdType::TimerFd(id));
    entry.flags = if cloexec { 1 } else { 0 };
    if (flags & TFD_NONBLOCK) != 0 {
        entry.flags |= 0x800;
    }
    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i64,
        None => {
            process::timerfd_close(id);
            -24 // -EMFILE
        }
    }
}

fn sys_timerfd_settime(fd: i32, flags: i32, new_value_ptr: usize, old_value_ptr: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if (flags & !TFD_TIMER_ABSTIME) != 0 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(new_value_ptr, core::mem::size_of::<ITimerSpec>()) {
        return -14; // -EFAULT
    }
    let mut new_val = ITimerSpec::default();
    let new_bytes = crate::mem::plain::as_bytes_mut(&mut new_val);
    if paging::copy_from_user(new_bytes, new_value_ptr, core::mem::size_of::<ITimerSpec>()).is_err() {
        return -14;
    }
    if new_val.it_interval.tv_sec < 0 || new_val.it_interval.tv_nsec < 0 || new_val.it_interval.tv_nsec >= 1_000_000_000 ||
       new_val.it_value.tv_sec < 0 || new_val.it_value.tv_nsec < 0 || new_val.it_value.tv_nsec >= 1_000_000_000 {
        return -22; // -EINVAL
    }

    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let timer_id = match fde.fd_type {
        process::FdType::TimerFd(id) => id,
        _ => return -22, // -EINVAL
    };

    let mut table = process::TIMERFD_TABLE.lock();
    let tf = match table.fds.get_mut(timer_id as usize) {
        Some(t) if t.in_use => t,
        _ => return -9,
    };

    let cur_ticks = crate::time::pit::ticks();

    if old_value_ptr != 0 {
        if !verify_user_buffer(old_value_ptr, core::mem::size_of::<ITimerSpec>()) {
            return -14;
        }
        let rem_ns = if tf.expire_ticks > cur_ticks { crate::time::pit::ns_restantes(tf.expire_ticks).max(1) } else { 0 };
        let old_val = ITimerSpec {
            it_interval: Timespec {
                tv_sec: (tf.interval_ticks / 100) as i64,
                tv_nsec: ((tf.interval_ticks % 100) * 10_000_000) as i64,
            },
            it_value: Timespec { // [2.2.0] en ns, nunca más de lo pedido
                tv_sec: (rem_ns / 1_000_000_000) as i64,
                tv_nsec: (rem_ns % 1_000_000_000) as i64,
            },
        };
        let old_bytes = crate::mem::plain::as_bytes(&old_val);
        if paging::copy_to_user(old_value_ptr, old_bytes).is_err() {
            return -14;
        }
    }

    let interval_ticks = (new_val.it_interval.tv_sec as u64 * 100) + ((new_val.it_interval.tv_nsec as u64 + 9_999_999) / 10_000_000);
    tf.interval_ticks = interval_ticks;

    if new_val.it_value.tv_sec == 0 && new_val.it_value.tv_nsec == 0 {
        tf.expire_ticks = 0;
    } else if (flags & TFD_TIMER_ABSTIME) != 0 {
        let val_ticks = (new_val.it_value.tv_sec as u64 * 100) + ((new_val.it_value.tv_nsec as u64 + 9_999_999) / 10_000_000);
        tf.expire_ticks = val_ticks;
    } else {
        // [2.2.0] Relativo: desde ahora (ns), no desde el último tick.
        tf.expire_ticks = crate::time::pit::tick_objetivo((new_val.it_value.tv_sec as u64).saturating_mul(1_000_000_000)
            .saturating_add(new_val.it_value.tv_nsec as u64));
    }
    tf.expirations = 0;

    0
}

fn sys_timerfd_gettime(fd: i32, curr_value_ptr: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if !verify_user_buffer(curr_value_ptr, core::mem::size_of::<ITimerSpec>()) {
        return -14; // -EFAULT
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let timer_id = match fde.fd_type {
        process::FdType::TimerFd(id) => id,
        _ => return -22, // -EINVAL
    };

    let table = process::TIMERFD_TABLE.lock();
    let tf = match table.fds.get(timer_id as usize) {
        Some(t) if t.in_use => t,
        _ => return -9,
    };

    let cur_ticks = crate::time::pit::ticks();
    let rem_ns = if tf.expire_ticks > cur_ticks { crate::time::pit::ns_restantes(tf.expire_ticks).max(1) } else { 0 };

    let cur_val = ITimerSpec {
        it_interval: Timespec {
            tv_sec: (tf.interval_ticks / 100) as i64,
            tv_nsec: ((tf.interval_ticks % 100) * 10_000_000) as i64,
        },
        it_value: Timespec { // [2.2.0] en ns, nunca más de lo pedido
            tv_sec: (rem_ns / 1_000_000_000) as i64,
            tv_nsec: (rem_ns % 1_000_000_000) as i64,
        },
    };

    let cur_bytes = crate::mem::plain::as_bytes(&cur_val);
    if paging::copy_to_user(curr_value_ptr, cur_bytes).is_err() {
        return -14;
    }
    0
}

fn sys_signalfd4(fd: i32, mask_ptr: usize, sizemask: usize, flags: i32) -> i64 {
    if sizemask != 8 && sizemask != 128 {
        return -22; // -EINVAL
    }
    if (flags & !(SFD_CLOEXEC | SFD_NONBLOCK)) != 0 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(mask_ptr, 8) {
        return -14; // -EFAULT
    }
    let mut mask_bytes = [0u8; 8];
    if paging::copy_from_user(&mut mask_bytes, mask_ptr, 8).is_err() {
        return -14;
    }
    let mask = u64::from_ne_bytes(mask_bytes);

    if fd == -1 {
        let id = match process::signalfd_alloc(mask, flags) {
            Some(i) => i,
            None => return -24, // -EMFILE
        };
        let proc = match process::current_process() {
            Some(p) => p,
            None => {
                process::signalfd_close(id);
                return -24;
            }
        };
        let cloexec = (flags & SFD_CLOEXEC) != 0;
        let mut entry = process::FdEntry::new(process::FdType::SignalFd(id));
        entry.flags = if cloexec { 1 } else { 0 };
        if (flags & SFD_NONBLOCK) != 0 {
            entry.flags |= 0x800;
        }
        match process::fd_alloc(proc, entry) {
            Some(f) => f as i64,
            None => {
                process::signalfd_close(id);
                -24 // -EMFILE
            }
        }
    } else {
        if fd < 0 || fd as usize >= process::MAX_FDS {
            return -9; // -EBADF
        }
        let proc = match process::current_process() {
            Some(p) => p,
            None => return -9,
        };
        let fde = match process::fd_get(proc, fd as usize) {
            Some(e) => e,
            None => return -9,
        };
        let sig_id = match fde.fd_type {
            process::FdType::SignalFd(id) => id,
            _ => return -22, // -EINVAL
        };
        let mut table = process::SIGNALFD_TABLE.lock();
        if let Some(sf) = table.fds.get_mut(sig_id as usize) {
            if sf.in_use {
                sf.mask = mask;
                return fd as i64;
            }
        }
        -9
    }
}

fn sys_posix_openpt(flags: i32) -> i64 {
    let id = match process::pty_alloc() {
        Some(i) => i,
        None => return -24, // -EMFILE
    };
    let proc = match process::current_process() {
        Some(p) => p,
        None => {
            process::pty_close(id);
            return -24;
        }
    };
    let cloexec = (flags & 0x80000) != 0;
    let mut entry = process::FdEntry::new(process::FdType::PtyMaster(id));
    entry.flags = if cloexec { 1 } else { 0 };
    if (flags & 0x800) != 0 {
        entry.flags |= 0x800;
    }
    match process::fd_alloc(proc, entry) {
        Some(f) => f as i64,
        None => {
            process::pty_close(id);
            -24 // -EMFILE
        }
    }
}

fn sys_ptsname_r(fd: i32, buf_ptr: usize, buflen: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if buflen < 12 {
        return -34; // -ERANGE
    }
    if !verify_user_buffer(buf_ptr, buflen) {
        return -14; // -EFAULT
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let pty_id = match fde.fd_type {
        process::FdType::PtyMaster(id) => id,
        _ => return -25, // -ENOTTY
    };

    let mut name_buf = [0u8; 32];
    let prefix = b"/dev/pts/";
    name_buf[..9].copy_from_slice(prefix);
    let mut num_str = [0u8; 10];
    let mut temp = pty_id;
    let idx = if temp == 0 {
        num_str[0] = b'0';
        1
    } else {
        let mut digits = [0u8; 10];
        let mut d_idx = 0;
        while temp > 0 {
            digits[d_idx] = b'0' + (temp % 10) as u8;
            temp /= 10;
            d_idx += 1;
        }
        for i in 0..d_idx {
            num_str[i] = digits[d_idx - 1 - i];
        }
        d_idx
    };
    name_buf[9..9 + idx].copy_from_slice(&num_str[..idx]);
    let total_len = 9 + idx;
    name_buf[total_len] = 0;

    if total_len + 1 > buflen {
        return -34; // -ERANGE
    }

    if paging::copy_to_user(buf_ptr, &name_buf[..total_len + 1]).is_err() {
        return -14;
    }
    0
}

/// [2.2.0] Lo que `fadvise64`/`readahead` ven de un descriptor (como Linux).
enum ClaseConsejo {
    /// Tubería o FIFO: `fadvise` → -ESPIPE.
    Fifo { legible: bool },
    /// Fichero regular: `WILLNEED` precarga de verdad la caché de bloques.
    Regular { ruta: [u8; 256], lon: usize, tam: u64, legible: bool },
    /// Dispositivo de bloques (`/dev/sda`): `readahead` vale (no hace nada).
    Bloques,
    /// Directorio, terminal, socket, eventfd...: consejo aceptado e ignorado
    /// (`noop_backing_dev_info`); `readahead` → -EINVAL.
    SinCache { legible: bool },
}

fn clase_consejo(fd: i32) -> Result<ClaseConsejo, i64> {
    if fd < 0 || fd as usize >= process::MAX_FDS { return Err(-9); }
    let proc = process::current_process().ok_or(-9i64)?;
    let e = process::fd_get(&proc, fd as usize).ok_or(-9i64)?.clone();
    Ok(match &e.fd_type {
        process::FdType::PipeRead(_) => ClaseConsejo::Fifo { legible: true },
        process::FdType::PipeWrite(_) => ClaseConsejo::Fifo { legible: false },
        process::FdType::FsFile(info) => {
            let legible = info.flags & 3 != 1; // O_WRONLY
            let ruta = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
            if crate::drivers::storage::vfs::es_dir_fs(ruta) {
                ClaseConsejo::SinCache { legible }
            } else {
                ClaseConsejo::Regular { ruta: info.path, lon: info.path_len, tam: info.size, legible }
            }
        }
        process::FdType::Device(d) if matches!(d.dev_type, process::DeviceType::Bloque(_)) => ClaseConsejo::Bloques,
        // Mismo modo de acceso que publica F_GETFL.
        process::FdType::Stdout | process::FdType::Stderr => ClaseConsejo::SinCache { legible: false },
        _ => ClaseConsejo::SinCache { legible: true },
    })
}

/// [2.2.0] `POSIX_FADV_WILLNEED`/`readahead`: lee el tramo para dejarlo en la
/// caché de bloques del sistema de ficheros (ext2: 2 MiB). `len == 0` es
/// «todo lo posible», como en Linux; se acota a 1 MiB y al final del fichero
/// para no expulsar la caché entera ni tardar más que una lectura normal.
fn precargar(ruta: &[u8], tam: u64, offset: i64, len: i64) {
    const TOPE: u64 = 1 << 20;
    const TROZO: usize = 64 * 1024;
    let ruta = match core::str::from_utf8(ruta) { Ok(s) => s, Err(_) => return };
    let ini = offset as u64;
    if ini >= tam { return; }
    let pedido = if len == 0 { u64::MAX } else { len as u64 };
    let fin = ini.saturating_add(pedido.min(TOPE)).min(tam);
    let mut buf = alloc::vec![0u8; TROZO];
    let mut pos = ini;
    while pos < fin {
        let n = ((fin - pos) as usize).min(TROZO);
        match crate::drivers::storage::vfs::leer_fs(ruta, pos, &mut buf[..n]) {
            Ok(leidos) if leidos > 0 => pos += leidos as u64,
            _ => break,
        }
    }
}

/// [2.2.0] Semántica de `generic_fadvise`: -EBADF, -ESPIPE en tuberías, -EINVAL
/// con `len`/`offset` negativos o consejo desconocido. En un fichero regular
/// `WILLNEED` precarga de verdad; el resto de consejos no tiene efecto que
/// observar en Portix (sin ventana de lectura anticipada ni páginas que soltar).
fn sys_fadvise64(fd: i32, offset: i64, len: i64, advice: i32) -> i64 {
    let clase = match clase_consejo(fd) { Ok(c) => c, Err(e) => return e };
    if let ClaseConsejo::Fifo { .. } = clase { return -29; } // -ESPIPE
    if offset < 0 || len < 0 { return -22; }
    if !(0..=5).contains(&advice) { return -22; }
    if let ClaseConsejo::Regular { ruta, lon, tam, .. } = clase {
        if advice == 3 { precargar(&ruta[..lon], tam, offset, len); } // POSIX_FADV_WILLNEED
    }
    0
}

fn sys_fallocate(fd: i32, mode: i32, offset: i64, len: i64) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if offset < 0 || len <= 0 {
        return -22; // -EINVAL
    }
    if (mode & !FALLOC_FL_KEEP_SIZE) != 0 {
        return -95; // -EOPNOTSUPP
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };

    match &fde.fd_type {
        process::FdType::FsFile(info) => {
            // [T-241] `offset + len` podía desbordar, y los ceros se reservaban de
            // una vez (`vec![0u8; diff]`, de tamaño elegido por el usuario). Ahora:
            // EFBIG si el final no cabe en un i64, y ceros por trozos fijos.
            let req_size = match offset.checked_add(len) {
                Some(end) => end as usize,
                None => return -27, // -EFBIG
            };
            let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
            if let Some((_, _, _, cur_sz, _, _)) = vfs::meta_fs(path_str) {
                if req_size > cur_sz && mode == 0 {
                    return append_zeroes(path_str, cur_sz, req_size);
                }
            }
            0
        }
        _ => -22, // -EINVAL
    }
}

fn sys_membarrier(cmd: i32, flags: u32, cpu_id: i32) -> i64 {
    let _ = (flags, cpu_id);
    if cmd == MEMBARRIER_CMD_QUERY {
        return (MEMBARRIER_CMD_GLOBAL
            | MEMBARRIER_CMD_GLOBAL_EXPEDITED
            | MEMBARRIER_CMD_REGISTER_GLOBAL_EXPEDITED
            | MEMBARRIER_CMD_PRIVATE_EXPEDITED
            | MEMBARRIER_CMD_REGISTER_PRIVATE_EXPEDITED) as i64;
    }
    match cmd {
        MEMBARRIER_CMD_GLOBAL
        | MEMBARRIER_CMD_GLOBAL_EXPEDITED
        | MEMBARRIER_CMD_REGISTER_GLOBAL_EXPEDITED
        | MEMBARRIER_CMD_PRIVATE_EXPEDITED
        | MEMBARRIER_CMD_REGISTER_PRIVATE_EXPEDITED => {
            core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
            0
        }
        _ => -22, // -EINVAL
    }
}

// ── Syscalls 160-169: Advanced High-Performance I/O, IPC & Memory ─────────

fn sys_copy_file_range(fd_in: i32, off_in_ptr: usize, fd_out: i32, off_out_ptr: usize, len: usize) -> i64 {
    if fd_in < 0 || fd_in as usize >= process::MAX_FDS || fd_out < 0 || fd_out as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd_in as usize).is_none() || process::fd_get(proc, fd_out as usize).is_none() {
        return -9; // -EBADF
    }
    if len == 0 {
        return 0;
    }

    let mut cur_in_off: i64 = if off_in_ptr != 0 {
        if !verify_user_buffer(off_in_ptr, 8) { return -14; }
        let mut b = [0u8; 8];
        if paging::copy_from_user(&mut b, off_in_ptr, 8).is_err() { return -14; }
        let o = i64::from_ne_bytes(b);
        if o < 0 { return -22; }
        o
    } else {
        match process::fd_get(proc, fd_in as usize).map(|e| &e.fd_type) {
            Some(process::FdType::FsFile(info)) => info.pos as i64,
            _ => return -22, // -EINVAL
        }
    };

    let mut cur_out_off: i64 = if off_out_ptr != 0 {
        if !verify_user_buffer(off_out_ptr, 8) { return -14; }
        let mut b = [0u8; 8];
        if paging::copy_from_user(&mut b, off_out_ptr, 8).is_err() { return -14; }
        let o = i64::from_ne_bytes(b);
        if o < 0 { return -22; }
        o
    } else {
        match process::fd_get(proc, fd_out as usize).map(|e| &e.fd_type) {
            Some(process::FdType::FsFile(info)) => info.pos as i64,
            _ => return -22, // -EINVAL
        }
    };

    let mut total_copied = 0usize;
    let mut chunk = [0u8; 512];

    while total_copied < len {
        let to_copy = (len - total_copied).min(chunk.len());
        let read_bytes = match process::fd_get(proc, fd_in as usize).map(|e| &e.fd_type) {
            Some(process::FdType::FsFile(info)) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => return -22,
                };
                match crate::drivers::storage::vfs::leer_fs(path_str, cur_in_off as u64, &mut chunk[..to_copy]) {
                    Ok(n) => n,
                    Err(_) => break,
                }
            }
            _ => return -22,
        };

        if read_bytes == 0 {
            break;
        }

        let written_bytes = match process::fd_get(proc, fd_out as usize).map(|e| &e.fd_type) {
            Some(process::FdType::FsFile(info)) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => return -22,
                };
                match crate::drivers::storage::vfs::escribir_fs(path_str, cur_out_off as u64, &chunk[..read_bytes]) {
                    Ok(n) => n,
                    Err(_) => break,
                }
            }
            _ => return -22,
        };

        cur_in_off += written_bytes as i64;
        cur_out_off += written_bytes as i64;
        total_copied += written_bytes;

        if written_bytes < read_bytes {
            break;
        }
    }

    if off_in_ptr != 0 {
        let _ = paging::copy_to_user(off_in_ptr, &cur_in_off.to_ne_bytes());
    } else if let Some(fde) = process::fd_get_mut(proc, fd_in as usize) {
        match &mut fde.fd_type {
            process::FdType::FsFile(ref mut info) => { info.pos = cur_in_off as u64; crate::syscall::cerrojos::guardar_posicion(info.ofd, info.pos); }
            _ => {}
        }
    }

    if off_out_ptr != 0 {
        let _ = paging::copy_to_user(off_out_ptr, &cur_out_off.to_ne_bytes());
    }
    if let Some(fde) = process::fd_get_mut(proc, fd_out as usize) {
        match &mut fde.fd_type {
            process::FdType::FsFile(ref mut info) => {
                if off_out_ptr == 0 {
                    info.pos = cur_out_off as u64;
                    crate::syscall::cerrojos::guardar_posicion(info.ofd, info.pos);
                }
                let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
                let new_sz = vfs::tam_fs(path_str).unwrap_or(0) as u64;
                info.size = new_sz;
            }
            _ => {}
        }
    }

    total_copied as i64
}

fn sys_splice(fd_in: i32, off_in_ptr: usize, fd_out: i32, off_out_ptr: usize, len: usize) -> i64 {
    let _ = (off_in_ptr, off_out_ptr);
    if fd_in < 0 || fd_in as usize >= process::MAX_FDS || fd_out < 0 || fd_out as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let in_type = match process::fd_get(proc, fd_in as usize) {
        Some(e) => e.fd_type,
        None => return -9,
    };
    let out_type = match process::fd_get(proc, fd_out as usize) {
        Some(e) => e.fd_type,
        None => return -9,
    };

    let in_is_pipe = matches!(in_type, process::FdType::PipeRead(_) | process::FdType::SocketPairEnd { .. } | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_));
    let out_is_pipe = matches!(out_type, process::FdType::PipeWrite(_) | process::FdType::SocketPairEnd { .. } | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_));

    if !in_is_pipe && !out_is_pipe {
        return -22; // -EINVAL (at least one must be a pipe)
    }

    let mut total = 0usize;
    let mut chunk = [0u8; 128];
    while total < len {
        let to_read = (len - total).min(128);
        let n = match in_type {
            process::FdType::PipeRead(pipe_id) => {
                let mut read_cnt = 0;
                while read_cnt < to_read {
                    match process::pipe_read_byte(pipe_id) {
                        Some(b) => { chunk[read_cnt] = b; read_cnt += 1; }
                        None => break,
                    }
                }
                read_cnt
            }
            process::FdType::SocketPairEnd { read_pipe, .. } => {
                let mut read_cnt = 0;
                while read_cnt < to_read {
                    match process::pipe_read_byte(read_pipe) {
                        Some(b) => { chunk[read_cnt] = b; read_cnt += 1; }
                        None => break,
                    }
                }
                read_cnt
            }
            process::FdType::PtyMaster(id) => {
                let ptab = process::PTY_TABLE.lock();
                let master_pipe = ptab.ptys.get(id as usize).map(|p| p.master_pipe);
                drop(ptab);
                let mut read_cnt = 0;
                if let Some(pipe_id) = master_pipe {
                    while read_cnt < to_read {
                        match process::pipe_read_byte(pipe_id) {
                            Some(b) => { chunk[read_cnt] = b; read_cnt += 1; }
                            None => break,
                        }
                    }
                }
                read_cnt
            }
            process::FdType::PtySlave(id) => {
                let ptab = process::PTY_TABLE.lock();
                let slave_pipe = ptab.ptys.get(id as usize).map(|p| p.slave_pipe);
                drop(ptab);
                let mut read_cnt = 0;
                if let Some(pipe_id) = slave_pipe {
                    while read_cnt < to_read {
                        match process::pipe_read_byte(pipe_id) {
                            Some(b) => { chunk[read_cnt] = b; read_cnt += 1; }
                            None => break,
                        }
                    }
                }
                read_cnt
            }
            process::FdType::FsFile(info) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => break,
                };
                match crate::drivers::storage::vfs::leer_fs(path_str, info.pos as u64, &mut chunk[..to_read]) {
                    Ok(n) => {
                        if let Some(fde) = process::fd_get_mut(proc, fd_in as usize) {
                            if let process::FdType::FsFile(ref mut i) = fde.fd_type {
                                i.pos += n as u64;
                                crate::syscall::cerrojos::guardar_posicion(i.ofd, i.pos);
                            }
                        }
                        n
                    }
                    Err(_) => break,
                }
            }
            _ => break,
        };

        if n == 0 {
            break;
        }

        let written = match out_type {
            process::FdType::PipeWrite(pipe_id) => {
                let mut wr = 0;
                for i in 0..n {
                    if process::pipe_write_byte(pipe_id, chunk[i]) { wr += 1; } else { break; }
                }
                wr
            }
            process::FdType::SocketPairEnd { write_pipe, .. } => {
                let mut wr = 0;
                for i in 0..n {
                    if process::pipe_write_byte(write_pipe, chunk[i]) { wr += 1; } else { break; }
                }
                wr
            }
            process::FdType::PtyMaster(id) => {
                let ptab = process::PTY_TABLE.lock();
                let slave_pipe = ptab.ptys.get(id as usize).map(|p| p.slave_pipe);
                drop(ptab);
                let mut wr = 0;
                if let Some(pipe_id) = slave_pipe {
                    for i in 0..n {
                        if process::pipe_write_byte(pipe_id, chunk[i]) { wr += 1; } else { break; }
                    }
                }
                wr
            }
            process::FdType::PtySlave(id) => {
                let ptab = process::PTY_TABLE.lock();
                let master_pipe = ptab.ptys.get(id as usize).map(|p| p.master_pipe);
                drop(ptab);
                let mut wr = 0;
                if let Some(pipe_id) = master_pipe {
                    for i in 0..n {
                        if process::pipe_write_byte(pipe_id, chunk[i]) { wr += 1; } else { break; }
                    }
                }
                wr
            }
            process::FdType::FsFile(info) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => break,
                };
                match crate::drivers::storage::vfs::escribir_fs(path_str, info.pos as u64, &chunk[..n]) {
                    Ok(w) => {
                        if let Some(fde) = process::fd_get_mut(proc, fd_out as usize) {
                            if let process::FdType::FsFile(ref mut i) = fde.fd_type {
                                i.pos += w as u64;
                                crate::syscall::cerrojos::guardar_posicion(i.ofd, i.pos);
                            }
                        }
                        w
                    }
                    Err(_) => break,
                }
            }
            _ => break,
        };

        total += written;
        if written < n {
            break;
        }
    }

    total as i64
}

fn sys_tee(fd_in: i32, fd_out: i32, len: usize, flags: u32) -> i64 {
    let _ = flags;
    if fd_in == fd_out {
        return -22; // -EINVAL
    }
    if fd_in < 0 || fd_in as usize >= process::MAX_FDS || fd_out < 0 || fd_out as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let in_pipe_id = match process::fd_get(proc, fd_in as usize).map(|e| e.fd_type) {
        Some(process::FdType::PipeRead(id)) => id,
        Some(process::FdType::SocketPairEnd { read_pipe, .. }) => read_pipe,
        _ => return -22, // -EINVAL
    };
    let out_pipe_id = match process::fd_get(proc, fd_out as usize).map(|e| e.fd_type) {
        Some(process::FdType::PipeWrite(id)) => id,
        Some(process::FdType::SocketPairEnd { write_pipe, .. }) => write_pipe,
        _ => return -22, // -EINVAL
    };

    let mut peek_buf = [0u8; 128];
    let to_peek = len.min(128);
    let peeked = process::pipe_peek_bytes(in_pipe_id, &mut peek_buf[..to_peek]);

    let mut written = 0usize;
    for i in 0..peeked {
        if process::pipe_write_byte(out_pipe_id, peek_buf[i]) {
            written += 1;
        } else {
            break;
        }
    }
    written as i64
}

fn sys_syncfs(fd: i32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    sys_sync()
}

fn sys_statx(dirfd: i32, path_ptr: usize, flags: i32, mask: u32, statxbuf_ptr: usize) -> i64 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    if !verify_user_string(path_ptr, 256) || !verify_user_buffer(statxbuf_ptr, core::mem::size_of::<Statx>()) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    // [T-005b] Antes `statx` ignoraba `dirfd` y `flags`: `statx(fd, "", AT_EMPTY_PATH)`
    // (File::metadata() de la std de Rust) devolvía ENOENT y rustc fallaba con
    // "failed to mmap file ... No such file or directory" sobre cada .rlib.
    let st = if path.is_empty() {
        if (flags & AT_EMPTY_PATH) == 0 || dirfd == AT_FDCWD { return -2; } // -ENOENT (como Linux)
        match fstat_interno(dirfd) { Ok(s) => s, Err(e) => return e as i64 }
    } else {
        let r = con_dirfd(dirfd, || {
            let mut abs = [0u8; 256];
            let n = resolver_con_cwd(path, &mut abs);
            let ruta = core::str::from_utf8(&abs[..n]).unwrap_or("");
            if (flags & AT_SYMLINK_NOFOLLOW) != 0 { lstat_path_internal(ruta) } else { stat_path_internal(ruta) }
        });
        match r { Ok(Ok(s)) => s, Ok(Err(e)) => return e as i64, Err(e) => return e as i64 }
    };

    let mut sx = Statx::default();
    sx.stx_mask = mask & STATX_BASIC_STATS;
    sx.stx_blksize = st.st_blksize as u32;
    sx.stx_nlink = st.st_nlink as u32;
    sx.stx_uid = st.st_uid;
    sx.stx_gid = st.st_gid;
    sx.stx_mode = st.st_mode as u16;
    sx.stx_ino = st.st_ino;
    // [2.1.0] dev/rdev: sin ellos la terminal y /dev/null eran indistinguibles.
    sx.stx_dev_major = ((st.st_dev >> 8) & 0xfff) as u32;
    sx.stx_dev_minor = ((st.st_dev & 0xff) | ((st.st_dev >> 12) & !0xff)) as u32;
    sx.stx_rdev_major = ((st.st_rdev >> 8) & 0xfff) as u32;
    sx.stx_rdev_minor = ((st.st_rdev & 0xff) | ((st.st_rdev >> 12) & !0xff)) as u32;
    sx.stx_size = st.st_size as u64;
    sx.stx_blocks = st.st_blocks as u64;
    sx.stx_atime.tv_sec = st.st_atime;
    sx.stx_mtime.tv_sec = st.st_mtime;
    sx.stx_ctime.tv_sec = st.st_ctime;
    sx.stx_btime.tv_sec = st.st_ctime;

    let sx_bytes = crate::mem::plain::as_bytes(&sx);
    if paging::copy_to_user(statxbuf_ptr, sx_bytes).is_err() {
        return -14;
    }
    0
}

fn sys_close_range(first: u32, last: u32, flags: u32) -> i64 {
    if first > last {
        return -22; // -EINVAL
    }
    // [b190] CLOSE_RANGE_UNSHARE (2) se acepta y se ignora: la tabla ya es privada salvo
    // entre hilos del mismo grupo (que es justo lo que pide: no tocar la de otros).
    if (flags & !(CLOSE_RANGE_CLOEXEC | 2)) != 0 {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };

    let end_slot = last.min((process::MAX_FDS - 1) as u32);
    for fd in first..=end_slot {
        if (flags & CLOSE_RANGE_CLOEXEC) != 0 {
            if let Some(fde) = process::fd_get_mut(proc, fd as usize) {
                fde.flags |= 1; // FD_CLOEXEC
            }
        } else {
            process::fd_close(proc, fd as usize);
        }
    }
    0
}

fn sys_pidfd_open(pid: i32, flags: u32) -> i64 {
    if pid <= 0 {
        return -22; // -EINVAL
    }
    if (flags & !PIDFD_NONBLOCK) != 0 {
        return -22; // -EINVAL
    }
    if process::process_by_pid(pid as u64).is_none() {
        return -3; // -ESRCH
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let mut entry = process::FdEntry::new(process::FdType::PidFd(pid as u32));
    if (flags & PIDFD_NONBLOCK) != 0 {
        entry.flags |= 0x800;
    }
    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i64,
        None => -24, // -EMFILE
    }
}

fn sys_pidfd_send_signal(pidfd: i32, sig: i32, info_ptr: usize, flags: u32) -> i64 {
    let _ = info_ptr;
    if flags != 0 {
        return -22; // -EINVAL
    }
    if sig < 0 || sig > 64 {
        return -22; // -EINVAL
    }
    if pidfd < 0 || pidfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, pidfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let target_pid = match fde.fd_type {
        process::FdType::PidFd(p) => p,
        _ => return -9, // -EBADF
    };

    if sig == 0 {
        // [T-162, RFC-0025] La señal 0 también pide permiso (EPERM).
        match crate::process::signals::comprobar_senal_usuario(target_pid as u64, 0) {
            Ok(_) => 0,
            Err(e) => e as i64, // -ESRCH o -EPERM
        }
    } else {
        sys_kill(target_pid as u64, sig) as i64
    }
}

fn sys_getcpu(cpu_ptr: usize, node_ptr: usize, tcache_ptr: usize) -> i64 {
    let _ = tcache_ptr;
    if cpu_ptr != 0 {
        if !verify_user_buffer(cpu_ptr, 4) { return -14; }
        // [T-025 E3c] índice lógico real de la CPU que ejecuta esta syscall.
        let cpu = crate::arch::percpu::indice_actual() as u32;
        if paging::copy_to_user(cpu_ptr, &cpu.to_ne_bytes()).is_err() { return -14; }
    }
    if node_ptr != 0 {
        if !verify_user_buffer(node_ptr, 4) { return -14; }
        if paging::copy_to_user(node_ptr, &0u32.to_ne_bytes()).is_err() { return -14; }
    }
    0
}

fn sys_mremap(old_address: usize, old_size: usize, new_size: usize, flags: i32, new_address: usize) -> i64 {
    let _ = new_address;
    if (old_address & 0xfff) != 0 || old_size == 0 || new_size == 0 {
        return -22; // -EINVAL
    }
    let proc = match process::proceso_memoria() {
        Some(p) => p,
        None => return -12, // -ENOMEM
    };
    let cr3 = proc.cr3;
    let old_pages = (old_size + PAGE_SIZE - 1) / PAGE_SIZE;
    let new_pages = (new_size + PAGE_SIZE - 1) / PAGE_SIZE;

    if new_pages == old_pages {
        return old_address as i64;
    }

    if new_pages < old_pages {
        // Shrink mapping: unmap and free excess pages
        for idx in new_pages..old_pages {
            let vaddr = old_address + idx * PAGE_SIZE;
            if let Some((paddr, flags_p)) = paging::translate(cr3, vaddr) {
                // Quitar la traducción y esperar su shootdown antes de devolver
                // el marco al asignador.
                if paging::unmap_page(cr3, vaddr).is_ok()
                    && (flags_p & paging::USER != 0) && paging::is_dynamic_addr(paddr) {
                    paging::liberar_marco_usuario(paddr);
                }
            }
        }
        return old_address as i64;
    }

    // Expanding: una reserva perezosa/protegida ocupa espacio aunque no tenga
    // marco y translate() devuelva None. Mirar sólo páginas presentes permitía
    // crecer in-place sobre la VMA vecina y reemplazar sus PTE (T-006/GTK4).
    let mut contiguous = true;
    for idx in old_pages..new_pages {
        let vaddr = old_address + idx * PAGE_SIZE;
        let ocupada = paging::translate(cr3, vaddr).is_some()
            || paging::pte_cruda(cr3, vaddr).map_or(false, |pte| pte != 0);
        if ocupada {
            contiguous = false;
            break;
        }
    }

    if contiguous {
        for idx in old_pages..new_pages {
            let vaddr = old_address + idx * PAGE_SIZE;
            let page_frame = match alloc_page() {
                Some(p) => p,
                None => return -12, // -ENOMEM
            };
            if paging::map_page_user(cr3, vaddr, page_frame).is_err() {
                paging::free_page(page_frame);
                return -12;
            }
            // [T-224] Sin borrarla: `alloc_page` (`asignar_marco_usuario`) ya la da a cero.
        }
        // El espacio ampliado también deja de estar disponible para mmap(0).
        // Sin avanzar este high-water, el siguiente mmap devolvía old+old_size
        // y sustituía la primera página añadida por la reallocación (GTK4).
        proc.mmap_base = proc.mmap_base.max(old_address + new_pages * PAGE_SIZE);
        return old_address as i64;
    }

    if (flags & MREMAP_MAYMOVE) == 0 {
        return -12; // -ENOMEM
    }

    // [T-224] Como Linux, un origen que no está mapeado entero da EFAULT, y se
    // mira antes de reservar el destino. Antes se copiaba sin comprobarlo y un
    // hueco era un fallo de página en el núcleo. `is_user_range_safe` además
    // materializa las reservas perezosas del origen.
    let copy_bytes = old_size.min(new_size);
    if !paging::is_user_range_safe(old_address, copy_bytes) {
        return -14; // -EFAULT
    }

    // Allocate new region from proc.mmap_base
    let dest_base = proc.mmap_base;
    proc.mmap_base += new_pages * PAGE_SIZE;

    for idx in 0..new_pages {
        let vaddr = dest_base + idx * PAGE_SIZE;
        let page_frame = match alloc_page() {
            Some(p) => p,
            None => return -12,
        };
        if paging::map_page_user(cr3, vaddr, page_frame).is_err() {
            paging::free_page(page_frame);
            return -12;
        }
        // [T-224] Sin borrarla: `alloc_page` (`asignar_marco_usuario`) ya la da a cero.
    }

    // Copy old content into new region
    if !paging::is_user_range_writable(dest_base, copy_bytes) {
        return -14; // -EFAULT
    }
    // SAFETY: el origen `[old_address, +copy_bytes)` está presente y es de usuario en el CR3
    // cargado (`is_user_range_safe` arriba) y el destino, recién mapeado, escribible
    // (`is_user_range_writable`). Con el cerrojo grande, que `mremap` lleva siempre, nadie los
    // desmapea entretanto. `copy` admite solape.
    unsafe {
        core::ptr::copy(old_address as *const u8, dest_base as *mut u8, copy_bytes);
    }

    // Unmap old region
    for idx in 0..old_pages {
        let vaddr = old_address + idx * PAGE_SIZE;
        if let Some((paddr, flags_p)) = paging::translate(cr3, vaddr) {
            if paging::unmap_page(cr3, vaddr).is_ok()
                && (flags_p & paging::USER != 0) && paging::is_dynamic_addr(paddr) {
                paging::liberar_marco_usuario(paddr);
            }
        }
    }

    dest_base as i64
}

// ── Syscalls 170-176: Advanced High-Performance Multiplexing & Vectored I/O ─

fn sys_linux_ppoll(fds_ptr: usize, nfds: usize, tmo_ptr: usize,
                   sigmask_ptr: usize, sigsetsize: usize) -> i64 {
    sys_ppoll_con_mascara(fds_ptr, nfds, tmo_ptr, sigmask_ptr, true, sigsetsize)
}

// La ABI Linux usa señal N en bit N-1 y exige sigsetsize=8 si hay máscara;
// la nativa recibe directamente la representación interna (señal N en bit N)
// y no tiene argumento de tamaño. Ambas comparten instalación y restitución.
fn sys_ppoll_con_mascara(fds_ptr: usize, nfds: usize, tmo_ptr: usize,
                         sigmask_ptr: usize, linux: bool, sigsetsize: usize) -> i64 {
    if sigmask_ptr == 0 {
        return sys_ppoll(fds_ptr, nfds, tmo_ptr, linux, None);
    }
    // La syscall Linux, a diferencia del wrapper de glibc, exige el tamaño
    // de la máscara del núcleo (8 bytes en x86-64), no sizeof(sigset_t)=128.
    if linux && sigsetsize != core::mem::size_of::<u64>() { return -22; }
    if !verify_user_buffer(sigmask_ptr, core::mem::size_of::<u64>()) { return -14; }
    let mut mask = 0u64;
    let bytes = crate::mem::plain::as_bytes_mut(&mut mask);
    if paging::copy_from_user(bytes, sigmask_ptr, 8).is_err() { return -14; }
    let mask = if linux { linux_sigset_interna(mask) } else { mask };
    let old = match process::sigprocmask(2, Some(mask)) {
        Ok((old, _)) => old,
        Err(e) => return e as i64,
    };
    let rc = sys_ppoll(fds_ptr, nfds, tmo_ptr, linux, Some(old));
    if rc == -4 {
        // poll_comun dejó la máscara temporal activa para construir el frame;
        // el handler la observa y sigreturn restaura la anterior.
        rc
    } else {
        // También cubre errores anteriores a la entrada en poll_comun.
        match process::sigprocmask(2, Some(old)) {
            Ok(_) => rc,
            Err(e) => e as i64,
        }
    }
}

fn sys_ppoll(fds_ptr: usize, nfds: usize, tmo_ptr: usize,
             actualizar_linux: bool, mascara_previa: Option<u64>) -> i64 {
    let duration_ns = if tmo_ptr != 0 {
        if !verify_user_buffer(tmo_ptr, core::mem::size_of::<Timespec>()) { return -14; }
        let mut ts = Timespec { tv_sec: 0, tv_nsec: 0 };
        let bytes = crate::mem::plain::as_bytes_mut(&mut ts);
        if paging::copy_from_user(bytes, tmo_ptr, bytes.len()).is_err() { return -14; }
        if ts.tv_nsec < 0 || ts.tv_nsec >= 1_000_000_000 || ts.tv_sec < 0 { return -22; }
        // u128 evita que un plazo Linux válido se convierta en negativo al
        // reducirlo a milisegundos i32. La espera se satura sólo en ticks.
        Some((ts.tv_sec as u128) * 1_000_000_000 + (ts.tv_nsec as u128))
    } else { None };
    let ticks = duration_ns.map(|ns| crate::time::pit::ticks_relativos(ns.min(u64::MAX as u128) as u64));
    let start = crate::time::pit::ticks();
    let rc = poll_comun(fds_ptr, nfds, ticks, mascara_previa);
    if actualizar_linux {
        if let Some(ns) = duration_ns {
            // La syscall raw Linux actualiza el tiempo restante; glibc usa
            // una copia local y no modifica el timespec de su llamador.
            let elapsed = crate::time::pit::ticks().wrapping_sub(start) as u128 * (SELECT_TICK_NS as u128);
            let remain = ns.saturating_sub(elapsed);
            let ts = Timespec { tv_sec: (remain / 1_000_000_000) as i64,
                                tv_nsec: (remain % 1_000_000_000) as i64 };
            let bytes = crate::mem::plain::as_bytes(&ts);
            // Linux conserva el resultado de poll si el timespec se pudo leer
            // pero no escribir (sticky timeout), incluso si era EINTR. No
            // cancelar la máscara temporal ni impedir el despacho del handler.
            let _ = paging::copy_to_user(tmo_ptr, bytes);
        }
    }
    rc as i64
}

fn sys_fstatfs(fd: i32, buf_ptr: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9;
    }
    sys_fstatvfs(fd, buf_ptr)
}

/// [2.2.0] Como `ksys_readahead`: -EBADF sin lectura, -EINVAL si el
/// descriptor no es un fichero regular ni un dispositivo de bloques; si lo es,
/// equivale a `fadvise(WILLNEED)` (precarga real del tramo).
fn sys_readahead(fd: i32, offset: i64, count: usize) -> i64 {
    let clase = match clase_consejo(fd) { Ok(c) => c, Err(e) => return e };
    match clase {
        ClaseConsejo::Fifo { legible } | ClaseConsejo::SinCache { legible } => if legible { -22 } else { -9 },
        ClaseConsejo::Bloques => if offset < 0 || (count as i64) < 0 { -22 } else { 0 },
        ClaseConsejo::Regular { legible: false, .. } => -9,
        ClaseConsejo::Regular { ruta, lon, tam, .. } => {
            let len = count as i64;
            if offset < 0 || len < 0 { return -22; }
            precargar(&ruta[..lon], tam, offset, len);
            0
        }
    }
}

fn sys_epoll_pwait(epfd: i32, events_ptr: usize, maxevents: i32, timeout: i32, sigmask_ptr: usize) -> i64 {
    let _ = sigmask_ptr;
    sys_epoll_wait(epfd, events_ptr, maxevents, timeout) as i64
}

fn sys_preadv(fd: i32, iov_ptr: usize, iovcnt: i32, mut offset: i64) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if offset < 0 {
        return -22; // -EINVAL
    }
    if iovcnt < 0 || iovcnt > 1024 {
        return -22; // -EINVAL
    }
    if iovcnt == 0 {
        return 0;
    }
    let cnt = iovcnt as usize;
    if !verify_user_buffer(iov_ptr, cnt * core::mem::size_of::<IoVec>()) {
        return -14; // -EFAULT
    }
    let mut iovs = alloc::vec![IoVec::default(); cnt];
    let iov_bytes = crate::mem::plain::slice_as_bytes_mut(&mut iovs);
    if paging::copy_from_user(iov_bytes, iov_ptr, iov_bytes.len()).is_err() {
        return -14;
    }
    let mut total: i64 = 0;
    for iov in &iovs {
        if iov.iov_len == 0 {
            continue;
        }
        let nr = sys_pread64(fd, iov.iov_base, iov.iov_len, offset);
        if nr < 0 {
            if total > 0 {
                return total;
            }
            return nr;
        }
        total += nr;
        offset += nr;
        if (nr as usize) < iov.iov_len {
            break;
        }
    }
    total
}

fn sys_pwritev(fd: i32, iov_ptr: usize, iovcnt: i32, mut offset: i64) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if offset < 0 {
        return -22; // -EINVAL
    }
    if iovcnt < 0 || iovcnt > 1024 {
        return -22; // -EINVAL
    }
    if iovcnt == 0 {
        return 0;
    }
    let cnt = iovcnt as usize;
    if !verify_user_buffer(iov_ptr, cnt * core::mem::size_of::<IoVec>()) {
        return -14; // -EFAULT
    }
    let mut iovs = alloc::vec![IoVec::default(); cnt];
    let iov_bytes = crate::mem::plain::slice_as_bytes_mut(&mut iovs);
    if paging::copy_from_user(iov_bytes, iov_ptr, iov_bytes.len()).is_err() {
        return -14;
    }
    let mut total: i64 = 0;
    for iov in &iovs {
        if iov.iov_len == 0 {
            continue;
        }
        let nw = sys_pwrite64(fd, iov.iov_base, iov.iov_len, offset);
        if nw < 0 {
            if total > 0 {
                return total;
            }
            return nw;
        }
        total += nw;
        offset += nw;
        if (nw as usize) < iov.iov_len {
            break;
        }
    }
    total
}

fn sys_faccessat2(dirfd: i32, path_ptr: usize, mode: i32, flags: i32) -> i32 {
    sys_faccessat(dirfd, path_ptr, mode, flags)
}

fn sys_msync(addr: usize, len: usize, flags: i32) -> i64 {
    if (addr & 0xfff) != 0 {
        return -22; // -EINVAL
    }
    if (flags & !(MS_ASYNC | MS_INVALIDATE | MS_SYNC)) != 0 {
        return -22; // -EINVAL
    }
    if (flags & MS_ASYNC != 0) && (flags & MS_SYNC != 0) {
        return -22; // -EINVAL
    }
    if len == 0 {
        return 0;
    }
    if addr.checked_add(len).is_none() {
        return -22; // -EINVAL
    }

    let proc = match process::proceso_memoria() {
        Some(p) => p,
        None => return -3,
    };

    let targets: alloc::vec::Vec<SharedMmapEntry> = {
        let guard = SHARED_MMAPS.lock();
        guard.iter()
            .filter(|e| e.pid == proc.pid && (e.flags & 0x01 != 0) && addr < e.vaddr + e.len && addr + len > e.vaddr)
            .cloned()
            .collect()
    };

    for target in targets {
        // [2.2.0] Con el offset del mapeo y sin alargar el fichero.
        volcar_shared(&target, proc.cr3, addr.max(target.vaddr), (addr + len).min(target.vaddr + target.len));
    }

    sys_sync();
    0
}

/// [T-240] Techo canónico del espacio de usuario: un rango de `mincore` que lo
/// pasa es ENOMEM, como `access_ok` en Linux. No es `USER_STACK_TOP`: el vDSO
/// vive encima y `mincore` sobre él sigue respondiendo.
const MINCORE_USER_END: usize = 0x0000_8000_0000_0000;
/// [T-240] Resultados que se calculan y copian de una vez (uno por página).
const MINCORE_CHUNK: usize = 256;

/// mincore(2). [T-240] Por tramos de `MINCORE_CHUNK` páginas en la pila: antes
/// reservaba `len / 4096` bytes de golpe con `vec!` y una longitud enorme
/// (32 TiB → 8 GiB; la encontró el fuzzer de T-225) paraba el núcleo con
/// «memory allocation of N bytes failed». Como Linux, la residencia de las
/// páginas mapeadas que preceden a la primera sin mapear queda escrita.
fn sys_mincore(addr: usize, len: usize, vec_ptr: usize) -> i64 {
    if (addr & 0xfff) != 0 {
        return -22; // -EINVAL
    }
    if len == 0 {
        return 0;
    }
    match addr.checked_add(len) {
        Some(end) if end <= MINCORE_USER_END => {}
        _ => return -12, // -ENOMEM: el rango sale del espacio de usuario
    }
    let pages = len.div_ceil(4096);
    if !verify_user_buffer(vec_ptr, pages) {
        return -14; // -EFAULT
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -14,
    };
    let cr3 = proc.cr3;
    let mut chunk = [0u8; MINCORE_CHUNK];
    let mut done = 0;
    while done < pages {
        let count = (pages - done).min(MINCORE_CHUNK);
        match mincore_chunk(cr3, addr + done * 4096, &mut chunk[..count]) {
            Ok(()) => {}
            Err(resident_prefix) => {
                let _ = paging::copy_to_user(vec_ptr + done, &chunk[..resident_prefix]);
                return -12; // -ENOMEM
            }
        }
        if paging::copy_to_user(vec_ptr + done, &chunk[..count]).is_err() {
            return -14;
        }
        done += count;
    }
    0
}

/// [T-240] Residencia de `out.len()` páginas desde `start`. `Err(n)` si la
/// página `n` no está mapeada (las `n` anteriores ya están en `out`).
fn mincore_chunk(cr3: u64, start: usize, out: &mut [u8]) -> Result<(), usize> {
    for (i, item) in out.iter_mut().enumerate() {
        let vaddr = start + i * 4096;
        // [Fase6 / Mesa25] Semántica Linux de mincore(2): devuelve -ENOMEM si
        // ALGUNA página del rango no está mapeada ("addr..addr+len-1 contained
        // unmapped memory"). Mesa25 llama a mincore sobre la página 0 para
        // decidir si `wl_egl_window->version` (=3) es dereferenceable; si el
        // mincore tiene ÉXITO, Mesa trata el 3 como puntero a wl_surface y
        // `wl_proxy_create_wrapper(0x3)` revienta en libwayland-client con
        // #PF CR2=0x1B. En Linux real mincore(0) falla con ENOMEM y Mesa lee
        // correctamente `window->surface`. Un PTE nulo (Some(0)) o una tabla
        // ausente (None) = página no mapeada.
        match paging::pte_cruda(cr3, vaddr) {
            None | Some(0) => return Err(i),
            Some(p) => {
                // Bit de residencia: presente y materializada = 1; perezosa
                // (lazy) o protegida (mprotect) = 0, como Linux.
                *item = if !paging::es_perezosa(p) && !paging::es_protegida(p) {
                    1
                } else {
                    0
                };
            }
        }
    }
    Ok(())
}

fn sys_madvise(addr: usize, len: usize, advice: i32) -> i64 {
    if (addr & 0xfff) != 0 {
        return -22; // -EINVAL
    }
    if advice < 0 || advice > 19 {
        return -22; // -EINVAL
    }
    if len == 0 {
        return 0;
    }
    if advice == MADV_DONTNEED {
        let proc = match process::proceso_memoria() {
            Some(p) => p,
            None => return -12,
        };
        let cr3 = proc.cr3;
        let pages = (len + 4095) / 4096;
        for i in 0..pages {
            let vaddr = addr + i * 4096;
            if i & 0xFF == 0xFF { paging::respirar(); } // [T-026]
            if let Some((paddr, flags)) = paging::translate(cr3, vaddr) {
                if flags & paging::USER != 0 {
                    // [b191 / T-014] Semántica Linux: la página privada vuelve a ser una
                    // reserva perezosa (se libera el marco; el siguiente acceso lee ceros).
                    // Páginas no dinámicas: se limpian en el sitio como antes.
                    // [2.2.0] Las COW también vuelven a ser reserva: soltar el marco
                    // sólo baja su cuenta (el otro proceso lo conserva). Antes se
                    // dejaban intactas (no son escribibles) y seguían leyendo los
                    // datos viejos en vez de ceros; desde que fork comparte con COW
                    // el montículo y mmap, eso era cualquier página tras un fork.
                    if paging::is_dynamic_addr(paddr) {
                        // [T-036] Vale tanto para la página escribible (PROT_READ|WRITE) como
                        // para la de sólo lectura: la protección de la reserva resultante se
                        // deduce de la entrada actual, no se fija a lectura+escritura.
                        let escribible = flags & paging::WRITABLE != 0
                            || (flags & paging::COW_FLAG != 0 && flags & paging::COW_READ_ONLY == 0);
                        let mut prot = if escribible { 1u32 | 2 } else { 1 };
                        if flags & paging::NO_EXECUTE == 0 { prot |= 4; }
                        // Retirar la PTE y completar el shootdown antes de que
                        // el marco pueda volver al asignador. Si no hay acuse,
                        // paging se detiene en fail-closed y el marco no se libera.
                        if paging::unmap_page(cr3, vaddr).is_err() { return -12; }
                        paging::liberar_marco_usuario(paddr);
                        if paging::mapear_perezosa(cr3, vaddr, prot).is_err() { return -12; }
                    } else if flags & paging::WRITABLE != 0 {
                        // SAFETY: `translate` acaba de dar `vaddr` (alineada a 4 KiB) presente, de usuario y
                        // escribible en `cr3`, que es el cargado (el del proceso en curso); con el cerrojo grande
                        // nadie la desmapea antes de borrarla.
                        unsafe { core::ptr::write_bytes(vaddr as *mut u8, 0, 4096); }
                    }
                }
            } else if let Some(pte) = paging::pte_cruda(cr3, vaddr) {
                // [T-036] Página PROTEGIDA con marco (PROT_NONE/PROT_READ): no está
                // PRESENTE, así que `translate` devuelve None y el MADV_DONTNEED se
                // ignoraba; el contenido seguía ahí al volver a permitir el acceso
                // (se observaba 77 en vez de 0). Se libera el marco y se deja una
                // reserva perezosa con la MISMA protección.
                if paging::es_protegida(pte) {
                    let prot = paging::prot_guardada(pte);
                    let p = (pte & paging::PTE_ADDR_MASK) as usize;
                    if paging::unmap_page(cr3, vaddr).is_err() { return -12; }
                    if paging::is_dynamic_addr(p) { paging::liberar_marco_usuario(p); }
                    if paging::mapear_perezosa(cr3, vaddr, prot).is_err() { return -12; }
                }
            }
        }
    }
    0
}

/// [2.2.0] Rango de páginas de `mlock`/`munlock`/`mlock2`: `addr` se redondea
/// hacia abajo y el final hacia arriba (Linux); desbordar es -EINVAL.
fn rango_mlock(addr: usize, len: usize) -> Result<(usize, usize), i64> {
    let ini = addr & !0xfff;
    let fin = addr.checked_add(len).and_then(|f| f.checked_add(0xfff)).ok_or(-22i64)? & !0xfff;
    Ok((ini, fin))
}

/// [2.2.0] Comprueba que todo el rango pertenece al proceso (-ENOMEM si no,
/// como Linux) y, si `poblar`, materializa las reservas perezosas. Portix no
/// tiene swap: una página presente ya no puede salir de la memoria, así que
/// fijarla es traerla (antes devolvía 0 sin mirar si había algo mapeado).
fn mlock_rango(addr: usize, len: usize, poblar: bool) -> i64 {
    if len == 0 { return 0; }
    let (ini, fin) = match rango_mlock(addr, len) { Ok(r) => r, Err(e) => return e };
    if fin > 0x0000_8000_0000_0000 { return -12; }
    let cr3 = match process::proceso_memoria() { Some(p) => p.cr3, None => return -12 };
    let mut va = ini;
    while va < fin {
        if !paging::pagina_del_proceso(cr3, va) { return -12; } // -ENOMEM
        va += PAGE_SIZE;
    }
    if poblar {
        let mut va = ini;
        while va < fin {
            if paging::pte_cruda(cr3, va).map_or(false, paging::es_perezosa) {
                let _ = paging::materializar_perezosa(cr3, va, false); // PROT_NONE: se queda reservada
            }
            va += PAGE_SIZE;
        }
    }
    0
}

fn sys_mlock(addr: usize, len: usize) -> i64 {
    mlock_rango(addr, len, true)
}

fn sys_munlock(addr: usize, len: usize) -> i64 {
    mlock_rango(addr, len, false)
}

fn sys_mlockall(flags: i32) -> i64 {
    // Linux: 0, bits desconocidos o MCL_ONFAULT solo son -EINVAL.
    if flags == 0 || (flags & !(MCL_CURRENT | MCL_FUTURE | MCL_ONFAULT)) != 0 || flags == MCL_ONFAULT {
        return -22; // -EINVAL
    }
    // Sin swap, lo presente ya está fijado; las reservas perezosas se traen al
    // primer acceso (el comportamiento de MCL_ONFAULT).
    0
}

fn sys_munlockall() -> i64 {
    0
}

fn sys_renameat2(olddirfd: i32, oldpath_ptr: usize, newdirfd: i32, newpath_ptr: usize, flags: u32) -> i32 {
    if (flags & !(RENAME_NOREPLACE | RENAME_EXCHANGE | RENAME_WHITEOUT)) != 0 {
        return -22; // -EINVAL
    }
    if (flags & RENAME_NOREPLACE != 0) && (flags & RENAME_EXCHANGE != 0) {
        return -22; // -EINVAL
    }
    if (flags & RENAME_NOREPLACE) != 0 {
        // Verify newpath does not exist
        if !verify_user_string(newpath_ptr, 256) {
            return -14;
        }
        let mut path_buf = [0u8; 256];
        if let Some(newpath) = read_user_path(newpath_ptr, &mut path_buf) {
            if stat_path_internal(newpath).is_ok() {
                return -17; // -EEXIST
            }
        }
    }
    sys_renameat(olddirfd, oldpath_ptr, newdirfd, newpath_ptr)
}

fn sys_memfd_secret(flags: u32) -> i64 {
    if (flags & !1) != 0 {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    static SECRET_COUNTER: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);
    let id = SECRET_COUNTER.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let mut name = [0u8; 256];
    let prefix = b"/tmp/memfd_secret_";
    name[..prefix.len()].copy_from_slice(prefix);
    let digit = b'0' + ((id % 10) as u8);
    name[prefix.len()] = digit;
    let actual_len = prefix.len() + 1;
    let name_str = match core::str::from_utf8(&name[..actual_len]) {
        Ok(s) => s,
        Err(_) => return -22,
    };

    vfs::with_ramfs(|ram| {
        let _ = ram.create(name_str);
    });

    let info = process::FsFileInfo {
        ofd: cerrojos::nueva_ofd(),
        path: name,
        path_len: actual_len,
        size: 0,
        pos: 0,
        flags: 2, // O_RDWR
    };
    let mut entry = process::FdEntry::new(process::FdType::FsFile(info));
    if (flags & 1) != 0 {
        entry.flags |= 1; // FD_CLOEXEC
    }
    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i64,
        None => -24, // -EMFILE
    }
}

fn sys_epoll_pwait2(epfd: i32, events_ptr: usize, maxevents: i32, tmo_ts_ptr: usize, sigmask_ptr: usize) -> i64 {
    let _ = sigmask_ptr;
    let timeout_ms = if tmo_ts_ptr != 0 {
        if !verify_user_buffer(tmo_ts_ptr, core::mem::size_of::<Timespec>()) {
            return -14;
        }
        let mut ts = Timespec { tv_sec: 0, tv_nsec: 0 };
        let ts_bytes = crate::mem::plain::as_bytes_mut(&mut ts);
        if paging::copy_from_user(ts_bytes, tmo_ts_ptr, ts_bytes.len()).is_err() {
            return -14;
        }
        if ts.tv_nsec < 0 || ts.tv_nsec >= 1_000_000_000 || ts.tv_sec < 0 {
            return -22;
        }
        (ts.tv_sec * 1000) + ((ts.tv_nsec + 999_999) / 1_000_000)
    } else {
        -1
    };
    sys_epoll_wait(epfd, events_ptr, maxevents, timeout_ms as i32) as i64
}

/// [T-172] process_madvise: primero el acceso al objetivo, como Linux
/// (`mm_access` con PTRACE_MODE_READ, la regla de leer de `acceso_proceso`, y
/// CAP_SYS_NICE, es decir root, si no es el propio proceso): pid muerto,
/// ESRCH; sin permiso, EPERM. Después, EINVAL con cualquier consejo: Linux
/// acepta MADV_WILLNEED, MADV_COLD, MADV_PAGEOUT y MADV_COLLAPSE, y Portix no
/// aplica ninguno a otro espacio de direcciones (no hay swap, ni listas LRU,
/// ni páginas enormes transparentes); el que llama sabe así que no se hizo.
/// Antes no miraba el acceso y devolvía la suma de longitudes sin hacer nada.
fn sys_process_madvise(pidfd: i32, _iov_ptr: usize, _vlen: usize, _advice: i32, flags: u32) -> i64 {
    if flags != 0 {
        return -22; // -EINVAL
    }
    if pidfd < 0 || pidfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, pidfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let target_pid = match fde.fd_type {
        process::FdType::PidFd(p) => p as u64,
        _ => return -9, // -EBADF
    };
    if let Err(e) = acceso_proceso::comprobar(target_pid, acceso_proceso::Modo::Leer) {
        return e;
    }
    let mismo = process::process_by_pid(target_pid).map(|t| t.tgid) == Some(process::tgid_actual());
    if !mismo && process::current_euid() != 0 {
        return -1; // -EPERM: CAP_SYS_NICE
    }
    -22 // -EINVAL: ningún consejo se aplica (ver arriba)
}

/// [T-103] Solo root cambia la hora (RFC-0004: «solo root» hasta las
/// concesiones). Comprobación cerrada: sin proceso actual, no.
fn puede_cambiar_hora() -> bool {
    process::current_process().map(|p| p.euid == 0).unwrap_or(false)
}

/// [T-103] settimeofday real (nativa 189 y Linux 164). Orden de Linux: -EFAULT
/// al copiar, -EINVAL al validar, -EPERM al final. Portix no guarda zona
/// horaria en el núcleo (la hora local es cosa del userland y gettimeofday
/// siempre informa 0): una zona distinta de 0 da -EINVAL en vez de fingir.
fn sys_settimeofday(tv_ptr: usize, tz_ptr: usize) -> i32 {
    let mut tv = [0u8; 16];
    if tv_ptr != 0 && (!verify_user_buffer(tv_ptr, 16) || paging::copy_from_user(&mut tv, tv_ptr, 16).is_err()) {
        return -14; // -EFAULT
    }
    let mut tz = [0u8; 8];
    if tz_ptr != 0 && (!verify_user_buffer(tz_ptr, 8) || paging::copy_from_user(&mut tz, tz_ptr, 8).is_err()) {
        return -14; // -EFAULT
    }
    if tv_ptr == 0 && tz_ptr == 0 {
        return 0;
    }
    let seg = i64::from_ne_bytes(tv[0..8].try_into().unwrap_or_default());
    let useg = i64::from_ne_bytes(tv[8..16].try_into().unwrap_or_default());
    if tv_ptr != 0 && (seg < 0 || !(0..1_000_000).contains(&useg)) {
        return -22; // -EINVAL
    }
    if tz_ptr != 0 && tz != [0u8; 8] {
        return -22; // -EINVAL: sin zona horaria del núcleo
    }
    if !puede_cambiar_hora() {
        return -1; // -EPERM
    }
    if tv_ptr != 0 {
        if let Err(e) = crate::time::rtc::ajustar(seg, useg * 1000) {
            return e;
        }
    }
    0
}

fn sys_sync_file_range(fd: i32, offset: i64, nbytes: i64, flags: u32) -> i32 {
    const SYNC_FILE_RANGE_WRITE: u32 = 2;
    if offset < 0 || nbytes < 0 || offset.checked_add(nbytes).is_none() {
        return -22; // -EINVAL
    }
    if (flags & !7) != 0 {
        return -22; // -EINVAL
    }
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let tipo = {
        let proc = match process::current_process() { Some(p) => p, None => return -9 };
        match process::fd_get(proc, fd as usize) { Some(e) => e.fd_type, None => return -9 }
    };
    // [2.2.0] Sólo ficheros y discos (Linux: S_ISREG/S_ISBLK/S_ISDIR); el resto
    // es -ESPIPE. Con SYNC_FILE_RANGE_WRITE se escribe de verdad por la ruta de
    // fsync (antes devolvía 0 sin escribir nada); sin ella no hay nada que hacer.
    match tipo {
        process::FdType::FsFile(_) => {}
        process::FdType::Device(d) if matches!(d.dev_type, process::DeviceType::Bloque(_)) => {}
        _ => return -29, // -ESPIPE
    }
    if flags & SYNC_FILE_RANGE_WRITE == 0 {
        return 0;
    }
    sys_fsync(fd) as i32
}

fn sys_vmsplice(fd: i32, iov_ptr: usize, nr_segs: usize, _flags: u32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e.clone(),
        None => return -9,
    };
    // [T-188] El orden de Linux: el descriptor y que sea una tubería
    // (`get_pipe_info`: EBADF), después los segmentos (`import_iovec`: más de
    // UIO_MAXIOV, EINVAL; ninguno, 0 bytes sin leer el vector). Antes 0
    // segmentos daban EINVAL.
    if !matches!(entry.fd_type, process::FdType::PipeWrite(_) | process::FdType::PipeRead(_)) {
        return -9; // -EBADF
    }
    if nr_segs > 1024 {
        return -22; // -EINVAL
    }
    if nr_segs == 0 {
        return 0;
    }
    if iov_ptr == 0 || !verify_user_buffer(iov_ptr, nr_segs * 16) {
        return -14; // -EFAULT
    }
    match entry.fd_type {
        process::FdType::PipeWrite(pipe_id) => {
            let mut total = 0usize;
            for seg in 0..nr_segs {
                let mut iov_buf = [0u8; 16];
                if paging::copy_from_user(&mut iov_buf, iov_ptr + seg * 16, 16).is_err() {
                    return -14;
                }
                let base = usize::from_ne_bytes(iov_buf[0..8].try_into().unwrap_or([0; 8]));
                let len = usize::from_ne_bytes(iov_buf[8..16].try_into().unwrap_or([0; 8]));
                if len == 0 { continue; }
                if !verify_user_buffer(base, len) { return -14; }
                let mut chunk = [0u8; 128];
                let mut sub_total = 0;
                while sub_total < len {
                    let to_read = (len - sub_total).min(128);
                    if paging::copy_from_user(&mut chunk[..to_read], base + sub_total, to_read).is_err() {
                        break;
                    }
                    for i in 0..to_read {
                        if !process::pipe_write_byte(pipe_id, chunk[i]) {
                            return if total == 0 { -11 } else { total as i64 };
                        }
                        total += 1;
                        sub_total += 1;
                    }
                }
            }
            total as i64
        }
        process::FdType::PipeRead(pipe_id) => {
            let mut total = 0usize;
            for seg in 0..nr_segs {
                let mut iov_buf = [0u8; 16];
                if paging::copy_from_user(&mut iov_buf, iov_ptr + seg * 16, 16).is_err() {
                    return -14;
                }
                let base = usize::from_ne_bytes(iov_buf[0..8].try_into().unwrap_or([0; 8]));
                let len = usize::from_ne_bytes(iov_buf[8..16].try_into().unwrap_or([0; 8]));
                if len == 0 { continue; }
                if !verify_user_buffer(base, len) { return -14; }
                let mut chunk = [0u8; 128];
                let mut sub_total = 0;
                while sub_total < len {
                    let to_read = (len - sub_total).min(128);
                    let mut read_bytes = 0;
                    while read_bytes < to_read {
                        match process::pipe_read_byte(pipe_id) {
                            Some(b) => {
                                chunk[read_bytes] = b;
                                read_bytes += 1;
                            }
                            None => break,
                        }
                    }
                    if read_bytes == 0 { break; }
                    if paging::copy_to_user(base + sub_total, &chunk[..read_bytes]).is_err() {
                        return -14;
                    }
                    total += read_bytes;
                    sub_total += read_bytes;
                    if read_bytes < to_read { break; }
                }
            }
            total as i64
        }
        _ => -9, // [T-104] -EBADF, como Linux (fs/splice.c): vmsplice exige una tubería (antes -EINVAL)
    }
}

fn sys_kcmp(pid1: i64, pid2: i64, ktype: i32, idx1: u64, idx2: u64) -> i32 {
    if pid1 < 0 || pid2 < 0 || ktype < 0 || ktype > 4 {
        return -22; // -EINVAL
    }
    if process::get_process_snapshot(pid1 as u64).is_none() || process::get_process_snapshot(pid2 as u64).is_none() {
        return -3; // -ESRCH
    }
    // [T-159, RFC-0025] La regla de lectura sobre los dos (Linux exige
    // PTRACE_MODE_READ_REALCREDS): antes se comparaban procesos de cualquiera.
    for p in [pid1, pid2] {
        if let Err(e) = acceso_proceso::comprobar(p as u64, acceso_proceso::Modo::Leer) {
            return e as i32;
        }
    }
    if pid1 == pid2 {
        if ktype == KCMP_FILE {
            if idx1 == idx2 { 0 } else { 1 }
        } else {
            0 // Same process shares same VM, FILES, FS, SIGHAND
        }
    } else {
        1 // Different processes
    }
}

fn sys_personality(persona: u64) -> i32 {
    // [2.2.0] Guardada por proceso: 0xffffffff consulta, cualquier otro valor la
    // fija; siempre devuelve la anterior (antes, 0 sin guardar nada).
    let p = match process::current_process() { Some(p) => p, None => return -3 };
    let anterior = p.personalidad;
    if persona as u32 != 0xFFFF_FFFF {
        p.personalidad = persona as u32;
    }
    anterior as i32
}



fn sys_sched_setaffinity(pid: i64, cpusetsize: usize, mask_ptr: usize) -> i32 {
    if cpusetsize < 8 { return -22; }
    if !verify_user_buffer(mask_ptr, cpusetsize) { return -14; }
    if pid < 0 { return -22; }
    let mut mask_bytes = [0u8; 8];
    if paging::copy_from_user(&mut mask_bytes, mask_ptr, 8).is_err() {
        return -14;
    }
    let mask = u64::from_ne_bytes(mask_bytes);
    if mask == 0 { return -22; } // Al menos un núcleo debe estar asignado
    // [CICLO 47-b] POSIX/Linux: EINVAL si la mascara no intersecta con las CPUs
    // en linea (antes se aceptaba cualquier bit, incluso de CPUs inexistentes).
    let ncpu = crate::arch::smp::cpu_count().clamp(1, 64);
    let en_linea: u64 = if ncpu >= 64 { u64::MAX } else { (1u64 << ncpu) - 1 };
    if mask & en_linea == 0 { return -22; }
    let objetivo = if pid == 0 { process::current_pid() } else { pid as u64 };
    // [T-163, RFC-0025] Como Linux (check_same_owner): root o el mismo usuario.
    if pid != 0 {
        match sched_objetivo(pid) {
            Ok((_, uid, euid)) => if !puede_planificar(uid, euid) { return -1; }, // -EPERM
            Err(e) => return e as i32,
        }
    }
    if let Err(e) = process::set_affinity(pid as u64, mask & en_linea) { return e; }
    // [2.2.0] Como Linux, al volver la tarea ya no corre en una CPU que la
    // máscara excluye. La propia se va en el punto seguro del final de esta
    // syscall; otra que corre en una CPU excluida cede la CPU en su próximo
    // tick o al acabar su syscall: se la espera (hasta 50 ms).
    if objetivo != process::current_pid() {
        let fin = crate::time::pit::ticks() + 5;
        loop {
            match crate::arch::percpu::cpu_de_pid(objetivo) {
                Some(c) if (mask & en_linea) & (1u64 << (c as u64 & 63)) == 0 => {}
                _ => break,
            }
            if crate::time::pit::ticks() >= fin { break; }
            process::wait_hlt_preemptible();
        }
    }
    0
}

fn sys_sched_getaffinity(pid: i64, cpusetsize: usize, mask_ptr: usize) -> i32 {
    if cpusetsize < 8 { return -22; }
    if !verify_user_buffer(mask_ptr, cpusetsize) { return -14; }
    if pid < 0 { return -22; }
    let mask = match process::get_affinity(pid as u64) {
        // [T-025 E3c] 0 = "cualquier CPU": se presenta como la máscara de las
        // CPUs planificables reales (1 bit por núcleo de `cpu_count()`).
        Some(0) => { let n = crate::arch::smp::cpu_count().min(63); (1u64 << n) - 1 }
        Some(m) => m,
        None => return -3, // -ESRCH
    };
    if paging::copy_to_user(mask_ptr, &mask.to_ne_bytes()).is_err() {
        return -14;
    }
    8
}

/// [T-103] clock_settime real (nativa 201 y Linux 227): solo CLOCK_REALTIME se
/// puede fijar (los demás relojes, -EINVAL como en Linux); antes devolvía 0 a
/// cualquier usuario sin cambiar nada.
fn sys_clock_settime(clock_id: i32, tp_ptr: usize) -> i32 {
    if clock_id != 0 {
        return -22; // -EINVAL (solo CLOCK_REALTIME)
    }
    if tp_ptr == 0 || !verify_user_buffer(tp_ptr, core::mem::size_of::<Timespec>()) {
        return -14; // -EFAULT
    }
    let mut ts_bytes = [0u8; core::mem::size_of::<Timespec>()];
    let ts_len = ts_bytes.len();
    if paging::copy_from_user(&mut ts_bytes, tp_ptr, ts_len).is_err() {
        return -14;
    }
    let seg = i64::from_ne_bytes(ts_bytes[0..8].try_into().unwrap_or_default());
    let nseg = i64::from_ne_bytes(ts_bytes[8..16].try_into().unwrap_or_default());
    if seg < 0 || !(0..1_000_000_000).contains(&nseg) {
        return -22; // -EINVAL
    }
    if !puede_cambiar_hora() {
        return -1; // -EPERM
    }
    match crate::time::rtc::ajustar(seg, nseg) {
        Ok(()) => 0,
        Err(e) => e,
    }
}

fn sys_getdents64(fd: i32, buf_ptr: usize, count: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if buf_ptr == 0 || count == 0 || !verify_user_buffer(buf_ptr, count) {
        return -14; // -EFAULT
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e.clone(),
        None => return -9,
    };

    let entries: alloc::vec::Vec<(alloc::string::String, bool)> = match entry.fd_type {
        process::FdType::ProcFile(info) => {
            match info.file_type {
                process::ProcFileType::Directory(pid) => {
                    if pid == 0 {
                        crate::drivers::storage::procfs::list_proc_dir("/proc")
                    } else {
                        crate::drivers::storage::procfs::list_proc_dir(&alloc::format!("/proc/{}", pid))
                    }
                }
                process::ProcFileType::SysDirectory(0) => {
                    crate::drivers::storage::procfs::list_proc_dir("/proc/sys")
                }
                process::ProcFileType::SysDirectory(1) => {
                    crate::drivers::storage::procfs::list_proc_dir("/proc/sys/portix")
                }
                process::ProcFileType::SysDirectory(2) => {
                    crate::drivers::storage::procfs::list_proc_dir("/proc/net")
                }
                process::ProcFileType::SysDirectory(3) => {
                    crate::drivers::storage::procfs::list_proc_dir("/proc/sys/vm")
                }
                _ => return -20, // -ENOTDIR
            }
        }
        process::FdType::FsFile(info) => {
            let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
            let mut list = alloc::vec::Vec::new();
            list.extend(crate::drivers::storage::vfs::listar_fs(path_str));
            list
        }
        _ => return -20, // -ENOTDIR
    };

    // [CICLO 49 / T1] Cursor REAL de directorio. Antes cada llamada devolvía el
    // listado completo desde el principio y nunca 0: cualquier bucle readdir()
    // de musl/glibc (busybox `ls`) giraba para siempre reservando memoria.
    // El cursor es `pos` del descriptor (índice de la siguiente entrada);
    // `lseek(fd, 0, SEEK_SET)` lo devuelve a 0 (rewinddir). Al agotarse: 0.
    let inicio = match &entry.fd_type {
        process::FdType::FsFile(i) => i.pos as usize,
        process::FdType::ProcFile(i) => i.pos as usize,
        _ => 0,
    };
    if inicio >= entries.len() { return 0; }
    let mut total = 0usize;
    let mut emitidas = 0usize;
    for (idx, (name, is_dir)) in entries.iter().enumerate().skip(inicio) {
        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len();
        // d_reclen alineado a 8 como en Linux (cabecera 19 B + nombre + NUL)
        let d_reclen = (19 + name_len + 1 + 7) & !7;
        if total + d_reclen > count {
            // Si ni la primera entrada cabe: EINVAL (como Linux), no un bucle sin fin
            if emitidas == 0 { return -22; }
            break;
        }
        let mut hdr = [0u8; 512];
        let d_type: u8 = if *is_dir { 4u8 } else { 8u8 }; // DT_DIR / DT_REG
        // d_ino nunca 0 (algunas libc descartan las entradas con inodo 0)
        let mut ino: u64 = 1469598103934665603;
        for b in name_bytes { ino ^= *b as u64; ino = ino.wrapping_mul(1099511628211); }
        hdr[0..8].copy_from_slice(&(ino | 1).to_le_bytes());
        hdr[8..16].copy_from_slice(&((idx + 1) as u64).to_le_bytes()); // d_off = siguiente cursor
        hdr[16..18].copy_from_slice(&(d_reclen as u16).to_le_bytes());
        hdr[18] = d_type;
        hdr[19..19 + name_len].copy_from_slice(name_bytes);
        if paging::copy_to_user(buf_ptr + total, &hdr[..d_reclen.min(512)]).is_err() { break; }
        total += d_reclen;
        emitidas += 1;
    }
    if let Some(e) = process::fd_get_mut(proc, fd as usize) {
        let nuevo = (inicio + emitidas) as u32;
        match &mut e.fd_type {
            process::FdType::FsFile(i) => { i.pos = nuevo as u64; crate::syscall::cerrojos::guardar_posicion(i.ofd, i.pos); }
            process::FdType::ProcFile(i) => i.pos = nuevo,
            _ => {}
        }
    }
    total as i64
}

fn sys_pidfd_getfd(pidfd: i32, target_fd: i32, flags: u32) -> i32 {
    if flags != 0 { return -22; } // -EINVAL
    if target_fd < 0 || target_fd as usize >= process::MAX_FDS { return -9; } // -EBADF
    if pidfd < 0 || pidfd as usize >= process::MAX_FDS { return -9; }
    let cur_proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(cur_proc, pidfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let target_pid = match fde.fd_type {
        process::FdType::PidFd(p) => p as u64,
        _ => return -9,
    };
    // [T-159, RFC-0025] La regla de ptrace (PTRACE_MODE_ATTACH_REALCREDS), antes
    // de mirar el descriptor: antes se copiaba cualquier fd de cualquier proceso.
    if let Err(e) = acceso_proceso::comprobar(target_pid, acceso_proceso::Modo::Trazar) {
        return e as i32;
    }
    let mut cloned_entry = match process::clone_fd_from_pid(target_pid, target_fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    // [2.2.0] Como Linux: el fd nuevo nace con FD_CLOEXEC (y comparte la
    // descripción, posición incluida, con el del otro proceso).
    cloned_entry.flags |= 1;
    match process::fd_alloc(cur_proc, cloned_entry) {
        Some(new_fd) => new_fd as i32,
        None => -24, // -EMFILE
    }
}

fn sys_openat2(dirfd: i32, path_ptr: usize, how_ptr: usize, size: usize) -> i64 {
    if size != core::mem::size_of::<OpenHow>() {
        return -22; // -EINVAL
    }
    if how_ptr == 0 || !verify_user_buffer(how_ptr, size) {
        return -14; // -EFAULT
    }
    let mut how_bytes = [0u8; core::mem::size_of::<OpenHow>()];
    if paging::copy_from_user(&mut how_bytes, how_ptr, size).is_err() {
        return -14;
    }
    let Some(how) = crate::mem::plain::read_from::<OpenHow>(&how_bytes) else { return -14 };
    if (how.resolve & !0x3F) != 0 {
        return -22; // -EINVAL
    }
    sys_openat(dirfd, path_ptr, how.flags as u32, how.mode as u32)
}

fn sys_process_mrelease(pidfd: i32, flags: u32) -> i32 {
    if flags != 0 { return -22; } // -EINVAL
    if pidfd < 0 || pidfd as usize >= process::MAX_FDS { return -9; } // -EBADF
    let cur_proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(cur_proc, pidfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let target_pid = match fde.fd_type {
        process::FdType::PidFd(p) => p as u64,
        _ => return -9, // -EBADF
    };
    if let Some(snap) = process::get_process_snapshot(target_pid) {
        if snap.state != process::ProcessState::Dead && snap.state != process::ProcessState::Zombie {
            return -16; // -EBUSY
        }
    } else {
        return -3; // -ESRCH
    }
    0
}

/// [2.2.0] Politica NUMA real por proceso (`numa.rs`).
fn sys_set_mempolicy(mode: i32, nmask_ptr: usize, maxnode: usize) -> i32 {
    numa::set_mempolicy(mode, nmask_ptr, maxnode)
}

fn sys_get_mempolicy(mode_ptr: usize, nmask_ptr: usize, maxnode: usize, addr: usize, flags: u32) -> i32 {
    numa::get_mempolicy(mode_ptr, nmask_ptr, maxnode, addr, flags)
}


fn sys_capget(hdr_ptr: usize, data_ptr: usize) -> i32 {
    if hdr_ptr == 0 || !verify_user_buffer(hdr_ptr, core::mem::size_of::<CapUserHeader>()) {
        return -14; // -EFAULT
    }
    let mut hdr_bytes = [0u8; core::mem::size_of::<CapUserHeader>()];
    let len = hdr_bytes.len();
    if paging::copy_from_user(&mut hdr_bytes, hdr_ptr, len).is_err() {
        return -14;
    }
    let Some(mut hdr) = crate::mem::plain::read_from::<CapUserHeader>(&hdr_bytes) else { return -14 };
    if hdr.pid < 0 {
        return -22; // -EINVAL
    }
    if hdr.version != LINUX_CAPABILITY_VERSION_1
        && hdr.version != LINUX_CAPABILITY_VERSION_2
        && hdr.version != LINUX_CAPABILITY_VERSION_3
    {
        hdr.version = LINUX_CAPABILITY_VERSION_3;
        let _ = paging::copy_to_user(hdr_ptr, crate::mem::plain::as_bytes(&hdr));
        return -22; // -EINVAL
    }
    if data_ptr != 0 {
        let dlen = core::mem::size_of::<CapUserData>();
        if !verify_user_buffer(data_ptr, dlen) {
            return -14;
        }
        let is_root = process::current_uid() == 0 || process::current_euid() == 0;
        let cap_bits = if is_root { 0xffff_ffff } else { 0x0000_0000 };
        let data = CapUserData {
            effective: cap_bits,
            permitted: cap_bits,
            inheritable: cap_bits,
        };
        let _ = paging::copy_to_user(data_ptr, crate::mem::plain::as_bytes(&data));
    }
    0
}


/// [T-103] Datos reales: SCHED_OTHER y el nice del proceso (antes, ceros).
fn sys_sched_getattr(pid: i32, attr_ptr: usize, size: u32, flags: u32) -> i32 {
    let tam = core::mem::size_of::<SchedAttr>() as u32;
    if attr_ptr == 0 || pid < 0 || flags != 0 || size < tam || size as usize > PAGE_SIZE {
        return -22; // -EINVAL
    }
    let (objetivo, _, _) = match sched_objetivo(pid as i64) { Ok(t) => t, Err(e) => return e as i32 };
    let nice = match process::getpriority(0, objetivo) { Ok(n) => n, Err(e) => return e };
    if !verify_user_buffer(attr_ptr, tam as usize) {
        return -14; // -EFAULT
    }
    let attr = SchedAttr {
        size: tam,
        sched_policy: SCHED_OTHER as u32,
        sched_flags: 0,
        sched_nice: nice,
        sched_priority: 0,
        sched_runtime: 0,
        sched_deadline: 0,
        sched_period: 0,
    };
    if paging::copy_to_user(attr_ptr, crate::mem::plain::as_bytes(&attr)).is_err() {
        return -14;
    }
    0
}

/// [T-103] SCHED_OTHER con su nice se aplica de verdad (vía `setpriority`);
/// SCHED_FLAG_KEEP_POLICY (0x08) y SCHED_FLAG_KEEP_PARAMS (0x10) se respetan; el
/// resto de banderas (reset-on-fork, reclaim, util-clamp) no existen: -EINVAL.
fn sys_sched_setattr(pid: i32, attr_ptr: usize, flags: u32) -> i32 {
    const KEEP_POLICY: u64 = 0x08;
    const KEEP_PARAMS: u64 = 0x10;
    if attr_ptr == 0 || pid < 0 || flags != 0 {
        return -22; // -EINVAL
    }
    let tam = core::mem::size_of::<SchedAttr>();
    if !verify_user_buffer(attr_ptr, tam) {
        return -14; // -EFAULT
    }
    let mut attr_bytes = [0u8; core::mem::size_of::<SchedAttr>()];
    if paging::copy_from_user(&mut attr_bytes, attr_ptr, tam).is_err() {
        return -14;
    }
    let Some(attr) = crate::mem::plain::read_from::<SchedAttr>(&attr_bytes) else { return -14 };
    if attr.size != 0 && (attr.size as usize) < tam {
        return -7; // -E2BIG, como Linux con un tamaño menor que la versión 0
    }
    let (objetivo, uid, euid) = match sched_objetivo(pid as i64) { Ok(t) => t, Err(e) => return e as i32 };
    if attr.sched_flags & !(KEEP_POLICY | KEEP_PARAMS) != 0 {
        return -22;
    }
    if attr.sched_flags & KEEP_POLICY == 0 {
        let politica = attr.sched_policy as i32;
        if politica_sin_soporte(politica) { return -1; } // -EPERM
        if politica != SCHED_OTHER { return -22; }
    }
    if attr.sched_priority != 0 {
        return -22;
    }
    let cambia_nice = attr.sched_flags & KEEP_PARAMS == 0;
    if cambia_nice && !(-20..=19).contains(&attr.sched_nice) {
        return -22;
    }
    if !puede_planificar(uid, euid) {
        return -1; // -EPERM
    }
    if cambia_nice {
        if let Err(e) = process::setpriority(0, objetivo, attr.sched_nice) {
            return e;
        }
    }
    0
}

/// [T-103] statmount nativa con datos reales de la tabla de montajes (antes,
/// un montaje inventado). `req.mnt_id` es el id estable del montaje
/// (`vfs::montajes_con_id`). Rellena id, padre y tipo (el mismo número que
/// `statfs` sobre su punto); `mnt_root`/`mnt_point` quedan a 0 y fuera de
/// `mask`, que dice qué campos son válidos.
const STATMOUNT_ID: u64 = 0x1;
const STATMOUNT_PADRE: u64 = 0x2;
const STATMOUNT_TIPO: u64 = 0x4;
fn sys_statmount(req_ptr: usize, buf_ptr: usize, bufsize: usize, flags: u64) -> i64 {
    let req_len = core::mem::size_of::<MntIdReq>();
    if req_ptr == 0 || !verify_user_buffer(req_ptr, req_len) {
        return -14;
    }
    let sm_size = core::mem::size_of::<Statmount>();
    if buf_ptr == 0 || !verify_user_buffer(buf_ptr, bufsize) {
        return -14;
    }
    if bufsize < sm_size {
        return -22;
    }
    if flags != 0 {
        return -22;
    }
    let mut rb = [0u8; core::mem::size_of::<MntIdReq>()];
    if paging::copy_from_user(&mut rb, req_ptr, req_len).is_err() {
        return -14;
    }
    let mnt_id = u64::from_ne_bytes(rb[8..16].try_into().unwrap_or_default());
    let Some((id, padre, _punto, nombre)) = crate::drivers::storage::vfs::montajes_con_id()
        .into_iter().find(|(i, _, _, _)| *i == mnt_id) else {
        return -2; // -ENOENT
    };
    // [T-158] El tipo sale de la tabla de montajes (la misma que `mountinfo`):
    // `/proc` y `/dev` no tienen un `SistemaDeFicheros` detrás.
    let tipo = magia_fs(nombre);
    let sm = Statmount {
        size: sm_size as u32,
        mnt_id: id,
        mnt_parent_id: padre,
        fs_type: tipo as u64,
        mnt_root: 0,
        mnt_point: 0,
        mask: STATMOUNT_ID | STATMOUNT_PADRE | STATMOUNT_TIPO,
        _pad0: 0,
    };
    if paging::copy_to_user(buf_ptr, crate::mem::plain::as_bytes(&sm)).is_err() {
        return -14;
    }
    0
}

/// [T-103] listmount nativa con la tabla real (antes, los ids fijos [1, 2]).
/// `req.mnt_id` = 0 lista todos los montajes; otro valor, los hijos de ese
/// montaje (-ENOENT si no existe). `req.param` = último id ya visto (0 para
/// empezar): devuelve los ids mayores, en orden, hasta `nr_mnt_ids`.
fn sys_listmount(req_ptr: usize, mnt_ids_ptr: usize, nr_mnt_ids: usize, flags: u64) -> i64 {
    if mnt_ids_ptr == 0 || nr_mnt_ids == 0 {
        return -14;
    }
    let Some(bytes) = nr_mnt_ids.checked_mul(8) else { return -22; };
    if !verify_user_buffer(mnt_ids_ptr, bytes) {
        return -14;
    }
    if flags != 0 {
        return -22;
    }
    let req_len = core::mem::size_of::<MntIdReq>();
    if req_ptr == 0 || !verify_user_buffer(req_ptr, req_len) {
        return -14;
    }
    let mut rb = [0u8; core::mem::size_of::<MntIdReq>()];
    if paging::copy_from_user(&mut rb, req_ptr, req_len).is_err() {
        return -14;
    }
    let padre = u64::from_ne_bytes(rb[8..16].try_into().unwrap_or_default());
    let desde = u64::from_ne_bytes(rb[16..24].try_into().unwrap_or_default());
    let montajes = crate::drivers::storage::vfs::montajes_con_id();
    if padre != 0 && !montajes.iter().any(|(i, _, _, _)| *i == padre) {
        return -2; // -ENOENT
    }
    let ids: alloc::vec::Vec<u64> = montajes.iter()
        .filter(|(i, p, _, _)| *i > desde && (padre == 0 || (*p == padre && *i != padre)))
        .map(|(i, _, _, _)| *i)
        .take(nr_mnt_ids)
        .collect();
    let mut out = alloc::vec::Vec::with_capacity(ids.len() * 8);
    for i in &ids { out.extend_from_slice(&i.to_ne_bytes()); }
    if paging::copy_to_user(mnt_ids_ptr, &out).is_err() {
        return -14;
    }
    ids.len() as i64
}

// ── Sockets & System V IPC Subsystems (Syscalls 225-240) ────────────────────

fn sys_shutdown(sockfd: i32, how: i32) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if how < 0 || how > 2 {
        return -22; // -EINVAL
    }
    let cur_proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(cur_proc, sockfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match entry.fd_type {
        FdType::Socket(id) => match crate::net::socket::socket_shutdown(id, how) {
            Ok(()) => 0,
            Err(e) => e,
        },
        FdType::SocketPairEnd { .. } => 0,
        _ => -88, // -ENOTSOCK
    }
}

fn sys_getsockname(sockfd: i32, addr_ptr: usize, addrlen_ptr: usize) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9;
    }
    if addr_ptr == 0 || addrlen_ptr == 0 {
        return -14;
    }
    if !verify_user_buffer(addrlen_ptr, 4) {
        return -14;
    }
    let mut ulen_bytes = [0u8; 4];
    if paging::copy_from_user(&mut ulen_bytes, addrlen_ptr, 4).is_err() {
        return -14;
    }
    let ulen = u32::from_ne_bytes(ulen_bytes) as usize;
    if ulen < 16 {
        return -22;
    }
    if !verify_user_buffer(addr_ptr, 16) {
        return -14;
    }

    let cur_proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(cur_proc, sockfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match entry.fd_type {
        FdType::Socket(id) => {
            let port = crate::net::socket::socket_get_local(id).unwrap_or(0);
            let mut sa = [0u8; 16];
            sa[0] = 2; sa[1] = 0; // AF_INET
            sa[2..4].copy_from_slice(&port.to_be_bytes());
            let _ = paging::copy_to_user(addr_ptr, &sa);
            let out_len: u32 = 16;
            let _ = paging::copy_to_user(addrlen_ptr, &out_len.to_ne_bytes());
            0
        }
        FdType::SocketPairEnd { .. } => {
            let mut sa = [0u8; 16];
            sa[0] = 1; sa[1] = 0; // AF_UNIX
            let _ = paging::copy_to_user(addr_ptr, &sa);
            let out_len: u32 = 16;
            let _ = paging::copy_to_user(addrlen_ptr, &out_len.to_ne_bytes());
            0
        }
        _ => -88, // -ENOTSOCK
    }
}

fn sys_getpeername(sockfd: i32, addr_ptr: usize, addrlen_ptr: usize) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9;
    }
    if addr_ptr == 0 || addrlen_ptr == 0 {
        return -14;
    }
    if !verify_user_buffer(addrlen_ptr, 4) {
        return -14;
    }
    let mut ulen_bytes = [0u8; 4];
    if paging::copy_from_user(&mut ulen_bytes, addrlen_ptr, 4).is_err() {
        return -14;
    }
    let ulen = u32::from_ne_bytes(ulen_bytes) as usize;
    if ulen < 16 {
        return -22;
    }
    if !verify_user_buffer(addr_ptr, 16) {
        return -14;
    }

    let cur_proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(cur_proc, sockfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match entry.fd_type {
        FdType::Socket(id) => match crate::net::socket::socket_get_peer(id) {
            Some((ip, port)) => {
                let mut sa = [0u8; 16];
                sa[0] = 2; sa[1] = 0; // AF_INET
                sa[2..4].copy_from_slice(&port.to_be_bytes());
                sa[4..8].copy_from_slice(&ip);
                let _ = paging::copy_to_user(addr_ptr, &sa);
                let out_len: u32 = 16;
                let _ = paging::copy_to_user(addrlen_ptr, &out_len.to_ne_bytes());
                0
            }
            None => -107, // -ENOTCONN
        },
        FdType::SocketPairEnd { .. } => {
            let mut sa = [0u8; 16];
            sa[0] = 1; sa[1] = 0; // AF_UNIX
            let _ = paging::copy_to_user(addr_ptr, &sa);
            let out_len: u32 = 16;
            let _ = paging::copy_to_user(addrlen_ptr, &out_len.to_ne_bytes());
            0
        }
        _ => -88, // -ENOTSOCK
    }
}

// [CICLO 48] Descriptores en transito por SCM_RIGHTS: cola FIFO por tuberia
// de destino (la de lectura del receptor). Cada entrada ya lleva su
// referencia tomada (fd_clone_entry); si nadie la recoge se libera.
static SCM_COLA: Spinlock<alloc::vec::Vec<(u32, u64, process::FdEntry)>> = Spinlock::new(alloc::vec::Vec::new());
const SCM_MAX_FDS: usize = 16;

fn leer_msghdr(msg_ptr: usize) -> Result<MsgHdr, i64> {
    let hdr_size = core::mem::size_of::<MsgHdr>();
    if msg_ptr == 0 || !verify_user_buffer(msg_ptr, hdr_size) { return Err(-14); }
    let mut hdr_bytes = [0u8; core::mem::size_of::<MsgHdr>()];
    let len = hdr_bytes.len();
    if paging::copy_from_user(&mut hdr_bytes, msg_ptr, len).is_err() { return Err(-14); }
    let Some(hdr) = crate::mem::plain::read_from::<MsgHdr>(&hdr_bytes) else { return Err(-14) };
    if hdr.msg_iovlen > 1024 { return Err(-22); }
    if hdr.msg_iovlen > 0 && (hdr.msg_iov == 0 || !verify_user_buffer(hdr.msg_iov, hdr.msg_iovlen * 16)) { return Err(-14); }
    Ok(hdr)
}

fn sys_sendmsg(sockfd: i32, msg_ptr: usize, _flags: i32) -> i64 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS { return -9; }
    let hdr = match leer_msghdr(msg_ptr) { Ok(h) => h, Err(e) => return e };
    let cur_proc = match process::current_process() { Some(p) => p, None => return -9 };
    let entry = match process::fd_get(cur_proc, sockfd as usize) { Some(e) => *e, None => return -9 };
    let destino = match entry.fd_type {
        FdType::SocketPairEnd { write_pipe, .. } => Some(write_pipe),
        FdType::Socket(_) => None,
        _ => return -88, // -ENOTSOCK
    };
    // 1) Datos auxiliares: SCM_RIGHTS duplica los descriptores AHORA (el
    //    emisor puede cerrarlos despues sin que el receptor los pierda).
    let mut clonados: alloc::vec::Vec<process::FdEntry> = alloc::vec::Vec::new();
    if hdr.msg_control != 0 && hdr.msg_controllen >= 16 {
        if !verify_user_buffer(hdr.msg_control, hdr.msg_controllen) { return -14; }
        let mut off = 0usize;
        while off + 16 <= hdr.msg_controllen {
            let mut ch = [0u8; 16];
            if paging::copy_from_user(&mut ch, hdr.msg_control + off, 16).is_err() { return -14; }
            let cmsg_len = u64::from_ne_bytes([ch[0],ch[1],ch[2],ch[3],ch[4],ch[5],ch[6],ch[7]]) as usize;
            let level = i32::from_ne_bytes([ch[8],ch[9],ch[10],ch[11]]);
            let tipo = i32::from_ne_bytes([ch[12],ch[13],ch[14],ch[15]]);
            if cmsg_len < 16 || off + cmsg_len > hdr.msg_controllen { return -22; }
            // [D-BUS] SCM_CREDENTIALS en el envio: libdbus manda sus
            // credenciales en el primer mensaje de la autenticacion EXTERNAL y
            // da por fallido el handshake si el kernel responde EPERM. El
            // emisor no elige identidad: se ignora el contenido y vale la del
            // proceso que escribe (igual que Linux).
            if level == 1 && tipo == 2 {
                // [D-BUS] Avanzar al siguiente cmsg: sin `off +=` un cmsg de
                // credenciales (como envia GIO/GDBus en GTK4) dejaba a sendmsg
                // en bucle infinito reteniendo el cerrojo del nucleo.
                off += (cmsg_len + 7) & !7;
                continue;
            }
            if level == 1 && tipo == 1 { // SOL_SOCKET / SCM_RIGHTS
                if destino.is_none() { return -22; }
                let n = (cmsg_len - 16) / 4;
                if n + clonados.len() > SCM_MAX_FDS { return -90; } // -EMSGSIZE
                for i in 0..n {
                    let mut fb = [0u8; 4];
                    if paging::copy_from_user(&mut fb, hdr.msg_control + off + 16 + i * 4, 4).is_err() { return -14; }
                    let fd = i32::from_ne_bytes(fb);
                    if fd < 0 || fd as usize >= process::MAX_FDS { for c in clonados { process::fd_entry_release(c); } return -9; }
                    match process::fd_get(cur_proc, fd as usize) {
                        Some(e) => { let mut c = process::fd_clone_entry(e); c.flags &= !1; clonados.push(c); }
                        None => { for c in clonados { process::fd_entry_release(c); } return -9; }
                    }
                }
            }
            off += (cmsg_len + 7) & !7;
        }
    }
    // 2) Datos: cada iovec se escribe por la ruta normal del descriptor.
    let mut total = 0i64;
    for i in 0..hdr.msg_iovlen {
        let mut iov_bytes = [0u8; 16];
        if paging::copy_from_user(&mut iov_bytes, hdr.msg_iov + i * 16, 16).is_err() { break; }
        let Some(iov) = crate::mem::plain::read_from::<IoVec>(&iov_bytes) else { break };
        if iov.iov_len == 0 { continue; }
        let r = sys_write(sockfd, iov.iov_base, iov.iov_len);
        if r < 0 { if total == 0 { for c in clonados { process::fd_entry_release(c); } return r; } break; }
        total += r;
        if (r as usize) < iov.iov_len { break; }
    }
    if let Some(p) = destino {
        // Anclados al desplazamiento del primer byte de ESTE mensaje.
        let ancla = process::pipe_totales(p).0 - total as u64;
        let mut cola = SCM_COLA.lock();
        for c in clonados { cola.push((p, ancla, c)); }
    }
    total
}

fn sys_recvmsg(sockfd: i32, msg_ptr: usize, _flags: i32) -> i64 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS { return -9; }
    let hdr = match leer_msghdr(msg_ptr) { Ok(h) => h, Err(e) => return e };
    let cur_proc = match process::current_process() { Some(p) => p, None => return -9 };
    let entry = match process::fd_get(cur_proc, sockfd as usize) { Some(e) => *e, None => return -9 };
    let origen = match entry.fd_type {
        FdType::SocketPairEnd { read_pipe, .. } => Some(read_pipe),
        FdType::Socket(_) => None,
        _ => return -88,
    };
    // 1) Datos por la ruta normal de lectura (bloqueante segun el descriptor).
    let desde = origen.map(|p| process::pipe_totales(p).1).unwrap_or(0);
    let mut total = 0i64;
    for i in 0..hdr.msg_iovlen {
        let mut iov_bytes = [0u8; 16];
        if paging::copy_from_user(&mut iov_bytes, hdr.msg_iov + i * 16, 16).is_err() { break; }
        let Some(iov) = crate::mem::plain::read_from::<IoVec>(&iov_bytes) else { break };
        if iov.iov_len == 0 { continue; }
        let (r, _) = sys_read_impl(sockfd, iov.iov_base, iov.iov_len, 0, (_flags & 0x40) != 0, false);
        if r < 0 {
            if total == 0 { return r; } break;
        }
        total += r;
        if (r as usize) < iov.iov_len { break; }
    }
    // 2) Descriptores pendientes para esta tuberia -> nuevos fds del receptor.
    let mut msg_flags: i32 = 0;
    let mut controllen_usado = 0usize;
    if let Some(p) = origen {
        let recibidos: alloc::vec::Vec<process::FdEntry> = {
            let mut cola = SCM_COLA.lock();
            let mut v = alloc::vec::Vec::new();
            let mut i = 0;
            // Solo los fds anclados dentro del tramo [desde, hasta) leido ahora.
            let hasta = desde + total as u64;
            while i < cola.len() {
                let (pp, ancla, _) = cola[i];
                if pp == p && ancla >= desde && (ancla < hasta || hasta == desde) { v.push(cola.remove(i).2); } else { i += 1; }
            }
            v
        };
        // [D-BUS] Con SO_PASSCRED el receptor espera SCM_CREDENTIALS junto a los
        // datos (total > 0); si tambien viajan descriptores (SCM_RIGHTS), se
        // encadenan ambos mensajes auxiliares en msg_control (CMSG_NXTHDR).
        if total > 0 {
            let passcred = match process::fd_get(cur_proc, sockfd as usize) {
                Some(e) => match e.fd_type {
                    process::FdType::Socket(id) => crate::net::socket::get_passcred(id),
                    process::FdType::SocketPairEnd { read_pipe, write_pipe } =>
                        crate::net::socket::passcred_de_par(read_pipe, write_pipe),
                    _ => false,
                },
                None => false,
            };
            if passcred && hdr.msg_control != 0 && hdr.msg_controllen >= 28
                && verify_user_buffer(hdr.msg_control, hdr.msg_controllen) {
                crate::mem::plain::plain_struct! { #[repr(C)] #[derive(Clone, Copy)] struct Ucred { pid: i32, uid: u32, gid: u32 } }
                let mut ch = [0u8; 28];
                ch[0..8].copy_from_slice(&28u64.to_ne_bytes());          // cmsg_len
                ch[8..12].copy_from_slice(&1i32.to_ne_bytes());          // SOL_SOCKET
                ch[12..16].copy_from_slice(&2i32.to_ne_bytes());         // SCM_CREDENTIALS
                let (c_pid, c_uid, c_gid) = match process::current_process() {
                    Some(p) => (p.pid as i32, p.uid, p.gid),
                    None => (0, 0, 0),
                };
                let cred = Ucred { pid: c_pid, uid: c_uid, gid: c_gid };
                let cb = crate::mem::plain::as_bytes(&cred);
                ch[16..28].copy_from_slice(cb);
                if paging::copy_to_user(hdr.msg_control, &ch).is_err() { return -14; }
                controllen_usado = 32usize.min(hdr.msg_controllen);
            }
        }
        if !recibidos.is_empty() {
            let base_ctrl = hdr.msg_control + controllen_usado;
            let disp_ctrl = hdr.msg_controllen.saturating_sub(controllen_usado);
            let cabe = hdr.msg_control != 0 && disp_ctrl >= 20 && verify_user_buffer(base_ctrl, disp_ctrl);
            let max_fds = if cabe { ((disp_ctrl - 16) / 4).min(recibidos.len()) } else { 0 };
            if max_fds < recibidos.len() { msg_flags |= 0x8; } // MSG_CTRUNC
            let cloexec = (_flags & 0x4000_0000) != 0; // MSG_CMSG_CLOEXEC
            let mut nuevos: alloc::vec::Vec<i32> = alloc::vec::Vec::new();
            for (idx, e) in recibidos.into_iter().enumerate() {
                if idx < max_fds {
                    let mut e2 = e; if cloexec { e2.flags |= 1; }
                    match process::fd_alloc(cur_proc, e2) {
                        Some(fd) => nuevos.push(fd as i32),
                        None => { process::fd_entry_release(e2); msg_flags |= 0x8; }
                    }
                } else {
                    process::fd_entry_release(e);
                }
            }
            if cabe && !nuevos.is_empty() {
                let cmsg_len = (16 + nuevos.len() * 4) as u64;
                let mut ch = [0u8; 16];
                ch[0..8].copy_from_slice(&cmsg_len.to_ne_bytes());
                ch[8..12].copy_from_slice(&1i32.to_ne_bytes());
                ch[12..16].copy_from_slice(&1i32.to_ne_bytes());
                if paging::copy_to_user(base_ctrl, &ch).is_err() { return -14; }
                for (i, fd) in nuevos.iter().enumerate() {
                    if paging::copy_to_user(base_ctrl + 16 + i * 4, &fd.to_ne_bytes()).is_err() { return -14; }
                }
                controllen_usado += (((cmsg_len as usize) + 7) & !7).min(disp_ctrl);
            }
        }
    }
    // 3) Actualizar msg_controllen y msg_flags en el msghdr del usuario.
    let off_controllen = 40; let off_flags = 48;
    let _ = paging::copy_to_user(msg_ptr + off_controllen, &(controllen_usado as u64).to_ne_bytes());
    let _ = paging::copy_to_user(msg_ptr + off_flags, &msg_flags.to_ne_bytes());
    total
}

// ── Temporizadores POSIX (syscalls 241-245) ─────────────────────────────────
// [2.2.0, limpieza 2c] Reales y por proceso: ver `process::temporizadores`.
// Antes una tabla global de 16 compartida por todos, sin disparar nunca.

/// Temporizador `id` del proceso actual, si existe y está en uso.
fn temporizador_actual(id: i32) -> Option<&'static mut process::types::TemporizadorPosix> {
    if id < 0 || id as usize >= process::types::MAX_TEMPORIZADORES { return None; }
    // Por proceso (POSIX): todos los hilos del grupo ven los del líder.
    let p = process::proceso_memoria()?;
    let t = &mut p.temporizadores[id as usize];
    if t.en_uso { Some(t) } else { None }
}

/// Valor actual (lo que falta y el periodo) en formato `itimerspec`.
fn itimerspec_de(t: &process::types::TemporizadorPosix) -> ITimerSpec {
    // [2.2.0] Lo que falta, en nanosegundos y nunca más de lo pedido.
    let falta = if t.vence == 0 { 0 } else { crate::time::pit::ns_restantes(t.vence).max(1) };
    let ts = |k: u64| Timespec { tv_sec: (k / 100) as i64, tv_nsec: ((k % 100) * 10_000_000) as i64 };
    let tsn = |n: u64| Timespec { tv_sec: (n / 1_000_000_000) as i64, tv_nsec: (n % 1_000_000_000) as i64 };
    ITimerSpec { it_interval: ts(t.intervalo), it_value: tsn(falta) }
}

fn sys_timer_create(clockid: i32, sevp_ptr: usize, timerid_ptr: usize) -> i32 {
    use process::temporizadores::{SIGEV_NONE, SIGEV_SIGNAL, SIGEV_THREAD_ID};
    // CLOCK_REALTIME, CLOCK_MONOTONIC y CLOCK_BOOTTIME (aquí, igual que MONOTONIC).
    if clockid != 0 && clockid != 1 && clockid != 7 {
        return -22; // -EINVAL
    }
    if timerid_ptr == 0 || !verify_user_buffer(timerid_ptr, 4) {
        return -14; // -EFAULT
    }
    // Se guardan en el líder del grupo de hilos: son por proceso, no por hilo,
    // y la señal por defecto va al proceso (tgid).
    let p = match process::proceso_memoria() { Some(p) => p, None => return -3 };
    let pid = p.pid;
    // struct sigevent: sigev_value (+0), sigev_signo (+8), sigev_notify (+12), _tid (+16).
    let (mut senal, mut notify, mut valor, mut destino) = (14u8, SIGEV_SIGNAL, 0u64, pid);
    let mut valor_es_id = true;
    if sevp_ptr != 0 {
        if !verify_user_buffer(sevp_ptr, 20) { return -14; }
        let mut ev = [0u8; 20];
        if paging::copy_from_user(&mut ev, sevp_ptr, 20).is_err() { return -14; }
        valor = u64::from_ne_bytes(ev[0..8].try_into().unwrap_or([0; 8]));
        valor_es_id = false;
        let signo = i32::from_ne_bytes(ev[8..12].try_into().unwrap_or([0; 4]));
        let modo = i32::from_ne_bytes(ev[12..16].try_into().unwrap_or([0; 4]));
        let tid = i32::from_ne_bytes(ev[16..20].try_into().unwrap_or([0; 4]));
        match modo {
            0 => notify = SIGEV_SIGNAL,
            1 => notify = SIGEV_NONE,
            4 => {
                notify = SIGEV_THREAD_ID;
                if tid <= 0 || process::process_by_pid(tid as u64).is_none() { return -22; }
                destino = tid as u64;
            }
            _ => return -22, // SIGEV_THREAD lo resuelve la libc con SIGEV_THREAD_ID
        }
        if notify != SIGEV_NONE {
            if signo <= 0 || signo > 63 { return -22; }
            senal = signo as u8;
        }
    }
    let idx = match p.temporizadores.iter().position(|t| !t.en_uso) {
        Some(i) => i,
        None => return -11, // -EAGAIN
    };
    p.temporizadores[idx] = process::types::TemporizadorPosix {
        en_uso: true, pendiente: false, senal, notify, reloj: clockid, destino,
        valor: if valor_es_id { idx as u64 } else { valor }, // sin sigevent: si_value = id
        vence: 0, intervalo: 0, overrun: 0, overrun_ult: 0,
    };
    let id = idx as i32;
    if paging::copy_to_user(timerid_ptr, &id.to_ne_bytes()).is_err() {
        p.temporizadores[idx].en_uso = false;
        return -14;
    }
    0
}

fn sys_timer_settime(timerid: i32, flags: i32, new_val_ptr: usize, old_val_ptr: usize) -> i32 {
    const TIMER_ABSTIME: i32 = 1;
    let spec_size = core::mem::size_of::<ITimerSpec>();
    if new_val_ptr == 0 || !verify_user_buffer(new_val_ptr, spec_size) {
        return -14;
    }
    let mut spec_bytes = [0u8; core::mem::size_of::<ITimerSpec>()];
    let len = spec_bytes.len();
    if paging::copy_from_user(&mut spec_bytes, new_val_ptr, len).is_err() {
        return -14;
    }
    let Some(nuevo) = crate::mem::plain::read_from::<ITimerSpec>(&spec_bytes) else { return -14 };
    let t = match temporizador_actual(timerid) { Some(t) => t, None => return -22 };
    for ts in [&nuevo.it_value, &nuevo.it_interval] {
        if ts.tv_sec < 0 || ts.tv_nsec < 0 || ts.tv_nsec >= 1_000_000_000 { return -22; }
    }
    if old_val_ptr != 0 {
        if !verify_user_buffer(old_val_ptr, spec_size) { return -14; }
        let viejo = itimerspec_de(t);
        let _ = paging::copy_to_user(old_val_ptr, crate::mem::plain::as_bytes(&viejo));
    }
    let ahora = crate::time::pit::ticks();
    t.overrun = 0;
    t.overrun_ult = 0;
    t.pendiente = false;
    if nuevo.it_value.tv_sec == 0 && nuevo.it_value.tv_nsec == 0 {
        t.vence = 0; // desarmar
        t.intervalo = 0;
        return 0;
    }
    let pi = process::temporizadores::a_ticks(nuevo.it_interval.tv_sec, nuevo.it_interval.tv_nsec);
    t.intervalo = if nuevo.it_interval.tv_sec == 0 && nuevo.it_interval.tv_nsec == 0 { 0 } else { pi.max(1) };
    t.vence = if flags & TIMER_ABSTIME != 0 {
        if t.reloj == 0 {
            // CLOCK_REALTIME absoluto: segundos de la época (RTC).
            let epoca = crate::time::rtc::now_epoch().max(0) as u64;
            let s = nuevo.it_value.tv_sec as u64;
            if s <= epoca { ahora + 1 } else { ahora + (s - epoca) * 100 }
        } else {
            // CLOCK_MONOTONIC/BOOTTIME absoluto: misma base que clock_gettime (ticks).
            process::temporizadores::a_ticks(nuevo.it_value.tv_sec, nuevo.it_value.tv_nsec).max(ahora + 1)
        }
    } else {
        // [2.2.0] Relativo: desde ahora (ns), no desde el último tick.
        crate::time::pit::tick_objetivo((nuevo.it_value.tv_sec.max(0) as u64).saturating_mul(1_000_000_000)
            .saturating_add(nuevo.it_value.tv_nsec.max(0) as u64)).max(ahora + 1)
    };
    0
}

fn sys_timer_gettime(timerid: i32, curr_val_ptr: usize) -> i32 {
    let spec_size = core::mem::size_of::<ITimerSpec>();
    if curr_val_ptr == 0 || !verify_user_buffer(curr_val_ptr, spec_size) {
        return -14;
    }
    let t = match temporizador_actual(timerid) { Some(t) => t, None => return -22 };
    let v = itimerspec_de(t);
    if paging::copy_to_user(curr_val_ptr, crate::mem::plain::as_bytes(&v)).is_err() {
        return -14;
    }
    0
}

/// Rebase (vencimientos perdidos) de la última señal entregada del temporizador.
fn sys_timer_getoverrun(timerid: i32) -> i32 {
    match temporizador_actual(timerid) {
        Some(t) => t.overrun_ult as i32,
        None => -22,
    }
}

fn sys_timer_delete(timerid: i32) -> i32 {
    match temporizador_actual(timerid) {
        Some(t) => { *t = process::types::TemporizadorPosix::default(); 0 }
        None => -22,
    }
}

// ── Vectorized Futex, Memory Page Locking & Scheduling (Syscalls 246-255) ────

fn path_exists_check(path: &str) -> bool {
    if path == "/swapfile" {
        return true;
    }
    stat_path_internal(path).is_ok()
}

/// [2.2.0, limpieza 2c] `futex_waitv(2)` real, con la semántica de Linux 5.16+.
/// Antes validaba los argumentos y devolvía 0 sin mirar los valores ni dormir
/// (y suponía entradas de 32 bytes: `struct futex_waitv` ocupa 24).
/// - cada entrada exige `FUTEX2_SIZE_U32`, `__reserved == 0`, `val` de 32 bits
///   y `uaddr` alineada; `flags` del llamador debe ser 0; 1..=128 entradas;
/// - plazo ABSOLUTO en `clockid` (CLOCK_REALTIME o CLOCK_MONOTONIC);
/// - si alguna palabra ya no vale `val`: -EAGAIN sin dormir; si no, duerme
///   hasta que un FUTEX_WAKE sobre cualquiera de ellas lo despierte y devuelve
///   el índice de esa entrada (-ETIMEDOUT al vencer, -EINTR con una señal).
fn sys_futex_waitv(waiters_ptr: usize, nr_futexes: u32, flags: u32, timeout_ptr: usize,
                   clockid: i32, current_rsp: u64) -> (i64, u64) {
    const FUTEX2_SIZE_U32: u32 = 0x02;
    const FUTEX2_SIZE_MASK: u32 = 0x03;
    const FUTEX2_VALID_MASK: u32 = FUTEX2_SIZE_MASK | 0x04 | 0x80; // SIZE | NUMA | PRIVATE
    const FUTEX_WAITV_MAX: u32 = 128;
    if flags != 0 { return (-22, 0); }
    if waiters_ptr == 0 || nr_futexes == 0 || nr_futexes > FUTEX_WAITV_MAX { return (-22, 0); }
    let ahora = crate::time::pit::ticks();
    let mut plazo = 0u64;
    if timeout_ptr != 0 {
        if clockid != 0 && clockid != 1 { return (-22, 0); }
        if !verify_user_buffer(timeout_ptr, 16) { return (-14, 0); }
        let mut ts = [0u8; 16];
        if paging::copy_from_user(&mut ts, timeout_ptr, 16).is_err() { return (-14, 0); }
        let sec = i64::from_ne_bytes(ts[0..8].try_into().unwrap_or([0; 8]));
        let nsec = i64::from_ne_bytes(ts[8..16].try_into().unwrap_or([0; 8]));
        if sec < 0 || nsec < 0 || nsec >= 1_000_000_000 { return (-22, 0); }
        // Mismas bases que FUTEX_WAIT_BITSET: CLOCK_MONOTONIC = ticks del PIT
        // (100 Hz), CLOCK_REALTIME = segundos de la época.
        plazo = if clockid == 1 {
            ((sec as u64) * 100 + (nsec as u64 + 9_999_999) / 10_000_000).max(1)
        } else {
            let epoch_ahora = crate::time::rtc::now_epoch() as u64;
            if (sec as u64) <= epoch_ahora { 1 } else { ahora + (sec as u64 - epoch_ahora) * 100 }
        };
    }
    let n = nr_futexes as usize;
    if !verify_user_buffer(waiters_ptr, n * 24) { return (-14, 0); }
    let mut vigilados = [(0usize, 0u32, (0u64, 0usize)); FUTEX_WAITV_MAX as usize];
    let mut privados = [false; FUTEX_WAITV_MAX as usize];
    for k in 0..n {
        let mut e = [0u8; 24];
        if paging::copy_from_user(&mut e, waiters_ptr + k * 24, 24).is_err() { return (-14, 0); }
        let val = u64::from_ne_bytes(e[0..8].try_into().unwrap_or([0; 8]));
        let uaddr = u64::from_ne_bytes(e[8..16].try_into().unwrap_or([0; 8])) as usize;
        let fl = u32::from_ne_bytes(e[16..20].try_into().unwrap_or([0; 4]));
        let reservado = u32::from_ne_bytes(e[20..24].try_into().unwrap_or([0; 4]));
        if fl & !FUTEX2_VALID_MASK != 0 || reservado != 0 { return (-22, 0); }
        if fl & FUTEX2_SIZE_MASK != FUTEX2_SIZE_U32 { return (-22, 0); } // sólo 32 bits, como Linux
        if val > u32::MAX as u64 { return (-22, 0); }
        if uaddr == 0 || uaddr % 4 != 0 { return (-22, 0); }
        if !verify_user_buffer(uaddr, 4) { return (-14, 0); }
        vigilados[k] = (uaddr, val as u32, (0, 0));
        privados[k] = fl & 0x80 != 0; // FUTEX2_PRIVATE
    }
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se comprueba contra null antes de usarlo.
    let cur = unsafe { process::current_raw() };
    if cur.is_null() { return (-3, 0); }
    // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
    // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
    // campos.
    let (pid, cr3) = unsafe { ((*cur).pid, (*cur).cr3) };
    // [2.2.0] Sin FUTEX2_PRIVATE y en memoria compartida, clave física (como Linux).
    for k in 0..n { vigilados[k].2 = futex::clave(cr3, vigilados[k].0, privados[k]); }
    // Primera lectura fuera del cerrojo (copy_from_user puede fallar por página
    // ausente); `preparar_espera_v` vuelve a leer con la tabla bloqueada.
    for &(uaddr, val, _) in &vigilados[..n] {
        let mut v = [0u8; 4];
        if paging::copy_from_user(&mut v, uaddr, 4).is_err() { futex::retirar(pid); return (-14, 0); }
        if u32::from_ne_bytes(v) != val && !futex::inscrito(pid) { return (-11, 0); }
    }
    let hay_senal = process::signals::senal_interrumpe(); // [T-190]
    match futex::preparar_espera_v(pid, cr3, &vigilados[..n], plazo, hay_senal, ahora) {
        futex::Espera::Inmediato(r) => (r, 0),
        futex::Espera::Bloquear { plazo } => {
            // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
            // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
            // campos.
            unsafe {
                (*cur).state = process::ProcessState::Blocked;
                (*cur).sleep_until = if plazo != 0 { plazo.min(ahora + 900) } else { 0 };
                (*cur).espera_interrumpible = crate::process::ESPERA_SENAL; // [T-190]
            }
            // Misma ventana de despertar perdido que en FUTEX_WAIT.
            if let Some(i) = futex::despertado_v(pid) {
                futex::retirar(pid);
                resume_current_running();
                return (i, 0);
            }
            let cs = saved_cs_from_rsp(current_rsp);
            let owner_cr3 = paging::read_cr3();
            let new_rsp = process::schedule_desde_syscall(current_rsp, cs);
            if new_rsp != 0 {
                let restart = rewind_syscall_entry(current_rsp, owner_cr3);
                return (if restart { SYSCALL_RESTART } else { 0 }, new_rsp);
            }
            resume_current_running();
            loop {
                if let Some(i) = futex::despertado_v(pid) { futex::retirar(pid); return (i, 0); }
                // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                // campos.
                // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                // vuelta); es el mismo trato que da `poner_listo`.
                unsafe {
                    if (*cur).sig_pending & !(*cur).sig_blocked != 0 { futex::retirar(pid); return (-4, 0); }
                }
                if plazo != 0 && crate::time::pit::ticks() >= plazo { futex::retirar(pid); return (-110, 0); }
                process::wait_hlt_preemptible();
                crate::net::poll();
                wake_sleepers();
                // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                // campos.
                // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                // vuelta); es el mismo trato que da `poner_listo`.
                unsafe {
                    if (*cur).state != process::ProcessState::Running { (*cur).state = process::ProcessState::Running; }
                }
            }
        }
    }
}

fn sys_mlock2(start: usize, len: usize, flags: i32) -> i32 {
    const MLOCK_ONFAULT: i32 = 1;
    if (flags & !MLOCK_ONFAULT) != 0 {
        return -22; // -EINVAL
    }
    mlock_rango(start, len, flags & MLOCK_ONFAULT == 0) as i32
}

/// [2.2.0] ioprio efectivo: el fijado o, sin fijar, IOPRIO_DEFAULT de Linux
/// (clase BE, nivel 4 = 16388).
fn ioprio_efectivo(p: &process::Process) -> i32 {
    if p.ioprio != 0 { p.ioprio as i32 } else { (2 << 13) | 4 }
}

/// Aplica `f` a los procesos que designan (which, who) de ioprio_*; devuelve
/// cuántos. which: 1 = proceso/hilo, 2 = grupo de procesos, 3 = usuario.
fn ioprio_para_cada(which: i32, who: i32, mut f: impl FnMut(&mut process::Process)) -> Result<usize, i32> {
    if !(1..=3).contains(&which) { return Err(-22); }
    if who < 0 { return Err(-3); } // -ESRCH
    let (yo, pgid, uid) = match process::current_process() { Some(p) => (p.pid, p.pgid, p.uid), None => return Err(-3) };
    let objetivo = if who == 0 { match which { 1 => yo, 2 => pgid, _ => uid as u64 } } else { who as u64 };
    let guard = process::PROCESS_TABLE.lock();
    let mut n = 0;
    for q in guard.processes.iter() {
        let qp = q.as_ptr() as *mut process::Process;
        // SAFETY: `qp` es una ranura de la tabla estática, recorrida con su cerrojo tomado; ningún
        // proceso se crea ni se libera mientras tanto. Los llamadores leen `ioprio`, `niceness` y `uid`
        // y solo escriben `ioprio`; quien cambia esos campos (setuid, setpriority, ioprio_set) es otra
        // syscall, que también lleva el cerrojo grande que esta tiene: no se pisan.
        unsafe {
            if (*qp).state == process::ProcessState::Dead || (*qp).pid == 0 { continue; }
            let ok = match which { 1 => (*qp).pid == objetivo, 2 => (*qp).pgid == objetivo, _ => (*qp).uid as u64 == objetivo };
            if ok { f(&mut *qp); n += 1; }
        }
    }
    if n == 0 { Err(-3) } else { Ok(n) }
}

fn sys_ioprio_get(which: i32, who: i32) -> i32 {
    // [2.2.0] Real (antes, 16388 fijo): con varios procesos, el de más prioridad
    // (clase menor, salvo NONE; y nivel menor).
    let mut mejor: Option<i32> = None;
    let clave = |v: i32| { let c = v >> 13; ((if c == 0 { 2 } else { c }), v & 0x1fff) };
    match ioprio_para_cada(which, who, |p| {
        let v = ioprio_efectivo(p);
        if mejor.map_or(true, |m| clave(v) < clave(m)) { mejor = Some(v); }
    }) {
        Ok(_) => mejor.unwrap_or(2 << 13 | 4),
        Err(e) => e,
    }
}

fn sys_ioprio_set(which: i32, who: i32, ioprio: i32) -> i32 {
    // [2.2.0] Se guarda por proceso (antes devolvía 0 sin guardar nada).
    if !(0..=0x7fff).contains(&ioprio) { return -22; }
    let (clase, nivel) = (ioprio >> 13, ioprio & 0x1fff);
    match clase {
        0 => if nivel != 0 { return -22; },               // NONE: sin nivel
        1 | 2 => if nivel >= 8 { return -22; },           // RT / BE: niveles 0-7
        3 => {}                                           // IDLE
        _ => return -22,
    }
    if clase == 1 {
        // RT exige privilegios (CAP_SYS_ADMIN / CAP_SYS_NICE): root.
        let euid = process::current_process().map(|p| p.euid).unwrap_or(1);
        if euid != 0 { return -1; } // -EPERM
    }
    // [T-163, RFC-0025] Como Linux (set_task_ioprio): sin root, cada objetivo
    // debe tener por uid el uid o el euid propio; si alguno no, EPERM y no se
    // cambia ninguno.
    let (mi_uid, mi_euid) = process::current_process()
        .map(|p| (p.uid as u32, p.euid as u32))
        .unwrap_or((u32::MAX, u32::MAX));
    if mi_euid != 0 {
        let mut ajeno = false;
        if let Err(e) = ioprio_para_cada(which, who, |p| {
            let u = p.uid as u32;
            if u != mi_uid && u != mi_euid { ajeno = true; }
        }) { return e; }
        if ajeno { return -1; } // -EPERM
    }
    match ioprio_para_cada(which, who, |p| p.ioprio = ioprio as u16) {
        Ok(_) => 0,
        Err(e) => e,
    }
}

/// [T-103] El cuanto real del planificador (TIME_SLICE ticks = 100 ms; antes
/// decía 10 ms). Linux también informa el turno para SCHED_OTHER.
fn sys_sched_rr_get_interval(pid: i32, interval_ptr: usize) -> i32 {
    if let Err(e) = sched_objetivo(pid as i64) {
        return e as i32;
    }
    if interval_ptr == 0 || !verify_user_buffer(interval_ptr, 16) {
        return -14; // -EFAULT
    }
    let ns = process::TIME_SLICE * crate::time::pit::NS_POR_TICK;
    let ts = [(ns / 1_000_000_000) as i64, (ns % 1_000_000_000) as i64];
    let bytes = crate::mem::plain::as_bytes(&ts);
    if paging::copy_to_user(interval_ptr, bytes).is_err() {
        return -14;
    }
    0
}

/// [2.2.0] Como Linux: pid 0 es el propio hilo; un pid que no existe (también
/// uno negativo) es -ESRCH; otro usuario sin ser root, -EPERM (ptrace_may_access);
/// `len` es siempre sizeof(struct robust_list_head) y se escribe antes que la cabeza.
fn sys_get_robust_list(pid: i32, head_ptr_ptr: usize, len_ptr: usize) -> i32 {
    let (uid, euid, propia) = match process::current_process() {
        Some(p) => (p.uid, p.euid, p.robust_list_head),
        None => return -3,
    };
    let head = if pid == 0 {
        propia
    } else {
        if pid < 0 { return -3; } // -ESRCH
        match process::process_by_pid(pid as u64) {
            Some(p) if p.state != process::ProcessState::Dead && p.state != process::ProcessState::Zombie => {
                if euid != 0 && p.uid != uid { return -1; } // -EPERM
                p.robust_list_head
            }
            _ => return -3, // -ESRCH
        }
    };
    if paging::copy_to_user(len_ptr, &robusta::TAM_CABEZA.to_ne_bytes()).is_err() { return -14; }
    if paging::copy_to_user(head_ptr_ptr, &head.to_ne_bytes()).is_err() { return -14; }
    0
}

/// [2.2.0] Como Linux: sólo se valida `len`; la cabeza no se lee hasta que el
/// hilo muere (una que apunte a basura no hace nada).
fn sys_set_robust_list(head_ptr: usize, len: usize) -> i32 {
    if len != robusta::TAM_CABEZA {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    proc.robust_list_head = head_ptr;
    proc.robust_list_len = len;
    0
}

/// [2.2.0] `restart_syscall`: reanuda la espera que dejó un bloque de reinicio
/// (`syscall/sueno.rs`: un sueño parado por SIGSTOP o despertado en falso) hasta
/// su plazo original. Sin bloque, -EINTR como Linux (antes devolvía 0 siempre).
fn sys_restart_syscall(current_rsp: u64) -> (i64, u64) {
    let bloque = process::current_process()
        .and_then(|p| if p.sueno_reinicio && p.sueno_fin != 0 { Some((p.sueno_fin, p.sueno_req, p.sueno_rem)) } else { None });
    match bloque {
        Some((fin, req, rem)) => sueno::dormir_hasta(fin, req, rem, current_rsp),
        None => (-4, 0), // -EINTR
    }
}

fn sys_preadv2(fd: i32, iov_ptr: usize, iovcnt: i32, offset: i64, flags: i32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    if (flags & !0x1f) != 0 {
        return -22; // -EINVAL
    }
    sys_preadv(fd, iov_ptr, iovcnt, offset)
}

fn sys_pwritev2(fd: i32, iov_ptr: usize, iovcnt: i32, offset: i64, flags: i32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    if (flags & !0x1f) != 0 {
        return -22; // -EINVAL
    }
    sys_pwritev(fd, iov_ptr, iovcnt, offset)
}

fn sys_mq_open(name_ptr: usize, oflag: i32, _mode: u32, _attr_ptr: usize) -> i32 {
    if name_ptr == 0 || !verify_user_string(name_ptr, 64) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let name = match read_user_path_raw(name_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    if !name.starts_with('/') || name == "/" || name.len() > 63 {
        return -22; // -EINVAL
    }

    let mut table = process::POSIX_MQ_TABLE.lock();
    let mut found_idx: Option<usize> = None;
    for (i, q) in table.queues.iter().enumerate() {
        if q.in_use && q.name_len == name.len() && &q.name[..name.len()] == name.as_bytes() {
            found_idx = Some(i);
            break;
        }
    }

    let is_create = (oflag & 0x40) != 0; // O_CREAT
    let is_excl = (oflag & 0x80) != 0;   // O_EXCL

    let target_idx = match found_idx {
        Some(_) if is_create && is_excl => return -17, // -EEXIST
        Some(idx) => idx,
        None => {
            if !is_create {
                return -2; // -ENOENT
            }
            let mut free_slot = None;
            for (i, q) in table.queues.iter().enumerate() {
                if !q.in_use {
                    free_slot = Some(i);
                    break;
                }
            }
            let slot = match free_slot {
                Some(s) => s,
                None => return -24, // -EMFILE
            };
            let q = &mut table.queues[slot];
            q.in_use = true;
            q.ref_count = 1;
            q.name_len = name.len();
            q.name[..name.len()].copy_from_slice(name.as_bytes());
            q.flags = oflag as i64;
            q.maxmsg = 10;
            q.msgsize = 128;
            q.curmsgs = 0;
            slot
        }
    };

    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    match process::fd_alloc(proc, process::FdEntry::new(process::FdType::Mq(target_idx as u32))) {
        Some(fd) => fd as i32,
        None => -24,
    }
}

fn sys_mq_unlink(name_ptr: usize) -> i32 {
    if name_ptr == 0 || !verify_user_string(name_ptr, 64) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let name = match read_user_path_raw(name_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    let mut table = process::POSIX_MQ_TABLE.lock();
    for q in table.queues.iter_mut() {
        if q.in_use && q.name_len == name.len() && &q.name[..name.len()] == name.as_bytes() {
            q.in_use = false;
            return 0;
        }
    }
    -2 // -ENOENT
}

fn sys_mq_timedsend(mqdes: i32, msg_ptr: usize, msg_len: usize, msg_prio: u32, _abs_timeout_ptr: usize) -> i32 {
    if mqdes < 0 || mqdes as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let q_id = match process::fd_get(proc, mqdes as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Mq(id) => id,
            _ => return -9,
        },
        None => return -9,
    };
    let mut table = process::POSIX_MQ_TABLE.lock();
    let q = match table.queues.get_mut(q_id as usize) {
        Some(q) if q.in_use => q,
        _ => return -9,
    };
    if msg_len > q.msgsize as usize {
        return -90; // -EMSGSIZE
    }
    if msg_ptr == 0 || !verify_user_buffer(msg_ptr, msg_len) {
        return -14; // -EFAULT
    }
    if q.curmsgs >= q.maxmsg as usize {
        return -11; // -EAGAIN
    }

    let mut msg_buf = [0u8; 256];
    if paging::copy_from_user(&mut msg_buf[..msg_len], msg_ptr, msg_len).is_err() {
        return -14;
    }

    let slot = q.curmsgs;
    q.messages[slot] = process::MqMessage {
        len: msg_len,
        prio: msg_prio,
        data: msg_buf,
    };
    q.curmsgs += 1;

    for i in (1..q.curmsgs).rev() {
        if q.messages[i].prio > q.messages[i - 1].prio {
            q.messages.swap(i, i - 1);
        }
    }
    0
}

fn sys_mq_timedreceive(mqdes: i32, msg_ptr: usize, msg_len: usize, msg_prio_ptr: usize, _abs_timeout_ptr: usize) -> i32 {
    if mqdes < 0 || mqdes as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let q_id = match process::fd_get(proc, mqdes as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Mq(id) => id,
            _ => return -9,
        },
        None => return -9,
    };
    let mut table = process::POSIX_MQ_TABLE.lock();
    let q = match table.queues.get_mut(q_id as usize) {
        Some(q) if q.in_use => q,
        _ => return -9,
    };
    if msg_len < q.msgsize as usize {
        return -90; // -EMSGSIZE
    }
    if msg_ptr == 0 || !verify_user_buffer(msg_ptr, msg_len) {
        return -14; // -EFAULT
    }
    if q.curmsgs == 0 {
        return -11; // -EAGAIN
    }

    let msg = q.messages[0];
    for i in 1..q.curmsgs {
        q.messages[i - 1] = q.messages[i];
    }
    q.curmsgs -= 1;

    if paging::copy_to_user(msg_ptr, &msg.data[..msg.len]).is_err() {
        return -14;
    }
    if msg_prio_ptr != 0 && verify_user_buffer(msg_prio_ptr, 4) {
        let _ = paging::copy_to_user(msg_prio_ptr, &msg.prio.to_ne_bytes());
    }
    msg.len as i32
}

fn sys_mq_notify(mqdes: i32, _sevp_ptr: usize) -> i32 {
    if mqdes < 0 || mqdes as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    match process::fd_get(proc, mqdes as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Mq(_) => 0,
            _ => -9,
        },
        None => -9,
    }
}

fn sys_mq_getsetattr(mqdes: i32, newattr_ptr: usize, oldattr_ptr: usize) -> i32 {
    if mqdes < 0 || mqdes as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let q_id = match process::fd_get(proc, mqdes as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Mq(id) => id,
            _ => return -9,
        },
        None => return -9,
    };
    let mut table = process::POSIX_MQ_TABLE.lock();
    let q = match table.queues.get_mut(q_id as usize) {
        Some(q) if q.in_use => q,
        _ => return -9,
    };

    if oldattr_ptr != 0 {
        if !verify_user_buffer(oldattr_ptr, 64) {
            return -14; // -EFAULT
        }
        let old = [q.flags as i64, q.maxmsg as i64, q.msgsize as i64, q.curmsgs as i64, 0i64, 0i64, 0i64, 0i64];
        let bytes = crate::mem::plain::as_bytes(&old);
        if paging::copy_to_user(oldattr_ptr, bytes).is_err() {
            return -14;
        }
    }
    if newattr_ptr != 0 {
        if !verify_user_buffer(newattr_ptr, 64) {
            return -14; // -EFAULT
        }
        let mut nbuf = [0u8; 64];
        if paging::copy_from_user(&mut nbuf, newattr_ptr, 64).is_err() {
            return -14;
        }
        let new_flags = i64::from_ne_bytes(nbuf[0..8].try_into().unwrap_or_default());
        q.flags = new_flags;
    }
    0
}




fn sys_set_tid_address(tidptr: usize) -> i32 {
    if tidptr != 0 && !verify_user_buffer(tidptr, 4) {
        return -14; // -EFAULT
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return 1,
    };
    proc.clear_child_tid = tidptr as u64; // [T-005] se limpia y despierta al morir el hilo
    proc.pid as i32
}

/// [2.2.0] `finit_module` real: lee el módulo del descriptor y lo carga con el
/// mismo cargador que `init_module` (antes devolvía siempre -ENOEXEC). Orden de
/// comprobaciones de Linux: permiso (-EPERM), flags fuera de
/// IGNORE_MODVERSIONS|IGNORE_VERMAGIC|COMPRESSED_FILE (-EINVAL), fd no válido o
/// no abierto para leer (-EBADF), no es un fichero regular (-EINVAL), fichero
/// comprimido (-EOPNOTSUPP: Portix no descomprime), cabecera ELF (-ENOEXEC),
/// `uargs` ilegible (-EFAULT) y después lo mismo que `init_module`.
/// `uargs` es, como en `init_module` de Portix, el nombre; vacío = el nombre del
/// fichero sin `.ko`.
fn sys_finit_module(fd: i32, uargs_ptr: usize, flags: i32) -> i32 {
    if !puede_cargar_modulos() { return -1; }                      // EPERM
    if (flags & !0x07) != 0 { return -22; }
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    let proc = match process::current_process() { Some(p) => p, None => return -9 };
    let (ruta, ruta_len) = match process::fd_get(proc, fd as usize) {
        None => return -9,
        Some(e) => match &e.fd_type {
            process::FdType::FsFile(info) => {
                if info.flags & 3 == 1 { return -9; }              // O_WRONLY: sin FMODE_READ
                (info.path, info.path_len)
            }
            _ => return -22,                                       // tubería, socket, dispositivo...
        },
    };
    let ruta = match core::str::from_utf8(&ruta[..ruta_len]) { Ok(r) => r, Err(_) => return -22 };
    if crate::drivers::storage::vfs::es_dir_fs(ruta) { return -22; }
    if flags & 0x04 != 0 { return -95; }                           // EOPNOTSUPP
    let tam = match crate::drivers::storage::vfs::tam_fs(ruta) { Some(t) => t as usize, None => return -9 };
    if tam > LKM_TAM_MAX { return -27; }                           // EFBIG
    let mut img = alloc::vec![0u8; tam];
    let mut hecho = 0usize;
    while hecho < tam {
        match crate::drivers::storage::vfs::leer_fs(ruta, hecho as u64, &mut img[hecho..]) {
            Ok(n) if n > 0 => hecho += n,
            _ => return -5,                                        // EIO
        }
    }
    if !crate::lkm::cabecera_valida(&img) { return -8; }
    if uargs_ptr == 0 || !verify_user_string(uargs_ptr, 64) { return -14; }
    let mut nb = [0u8; 64];
    let n = match paging::copy_cstr_from_user(&mut nb, uargs_ptr) { Ok(n) => n, Err(_) => return -14 };
    let n = nb.iter().position(|&b| b == 0).unwrap_or(n).min(63);
    let nombre_arg = core::str::from_utf8(&nb[..n]).unwrap_or("");
    let base = ruta.rsplit('/').next().unwrap_or(ruta);
    let nombre = if nombre_arg.is_empty() { base.strip_suffix(".ko").unwrap_or(base) } else { nombre_arg };
    if nombre.is_empty() { return -8; }
    cargar_modulo(&img, Some(nombre)) as i32
}

fn sys_sendfile(out_fd: i32, in_fd: i32, offset_ptr: usize, count: usize) -> i64 {
    if count == 0 {
        return 0;
    }
    if out_fd < 0 || in_fd < 0 || out_fd as usize >= process::MAX_FDS || in_fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, out_fd as usize).is_none() || process::fd_get(proc, in_fd as usize).is_none() {
        return -9; // -EBADF
    }
    if offset_ptr != 0 && !verify_user_buffer(offset_ptr, 8) {
        return -14; // -EFAULT
    }

    let cur_in_off: i64 = if offset_ptr != 0 {
        let mut b = [0u8; 8];
        if paging::copy_from_user(&mut b, offset_ptr, 8).is_err() {
            return -14;
        }
        let o = i64::from_ne_bytes(b);
        if o < 0 { return -22; }
        o
    } else {
        match process::fd_get(proc, in_fd as usize).map(|e| e.fd_type) {
            Some(process::FdType::FsFile(info)) => info.pos as i64,
            _ => 0,
        }
    };

    let mut total_transferred = 0usize;
    let mut chunk = [0u8; 512];

    while total_transferred < count {
        let to_read = (count - total_transferred).min(chunk.len());
        let read_bytes = match process::fd_get(proc, in_fd as usize).map(|e| e.fd_type) {
            Some(process::FdType::FsFile(info)) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => break,
                };
                match crate::drivers::storage::vfs::leer_fs(path_str, (cur_in_off as u64) + (total_transferred as u64), &mut chunk[..to_read]) {
                    Ok(n) => n,
                    Err(_) => break,
                }
            }
            Some(process::FdType::PipeRead(pipe_id)) => {
                let mut read_cnt = 0;
                while read_cnt < to_read {
                    match process::pipe_read_byte(pipe_id) {
                        Some(b) => { chunk[read_cnt] = b; read_cnt += 1; }
                        None => break,
                    }
                }
                read_cnt
            }
            // [T-004] busybox `head -c N /dev/zero` usa sendfile(2): /dev/zero y /dev/null como entrada.
            Some(process::FdType::Device(info)) if info.dev_type == process::DeviceType::Zero => {
                for b in chunk[..to_read].iter_mut() { *b = 0; }
                to_read
            }
            Some(process::FdType::Device(info)) if info.dev_type == process::DeviceType::Null => 0,
            _ => break,
        };

        if read_bytes == 0 {
            break;
        }

        let written = match process::fd_get(proc, out_fd as usize).map(|e| e.fd_type) {
            Some(process::FdType::PipeWrite(pipe_id)) => {
                let mut wr = 0;
                let no_bloqueante = process::fd_get(proc, out_fd as usize).map(process::fd_no_bloqueante).unwrap_or(false);
                for i in 0..read_bytes {
                    if process::pipe_write_byte(pipe_id, chunk[i]) {
                        wr += 1;
                    } else {
                        // [T-004] tubería llena: bloquear como write(2) (tope 10 s)
                        if no_bloqueante { break; }
                        let tope = crate::time::pit::ticks().wrapping_add(TOPE_BLOQUEO_TICKS);
                        while !process::pipe_has_space(pipe_id) && process::pipe_has_readers(pipe_id)
                            && crate::time::pit::ticks() < tope && !crate::process::signals::senal_interrumpe()
                        {
                            crate::process::scheduler::wait_hlt_preemptible();
                        }
                        if process::pipe_write_byte(pipe_id, chunk[i]) { wr += 1; } else { break; }
                    }
                }
                wr
            }
            Some(process::FdType::FsFile(info)) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => break,
                };
                match crate::drivers::storage::vfs::escribir_fs(path_str, info.pos as u64, &chunk[..read_bytes]) {
                    Ok(n) => {
                        if let Some(fde) = process::fd_get_mut(proc, out_fd as usize) {
                            if let process::FdType::FsFile(ref mut i) = fde.fd_type {
                                i.pos += n as u64;
                                crate::syscall::cerrojos::guardar_posicion(i.ofd, i.pos);
                            }
                        }
                        n
                    }
                    Err(_) => break,
                }
            }
            Some(process::FdType::Stdout) | Some(process::FdType::Stderr) => {
                // [T-045] La consola sólo transporta texto: los bytes del
                // llamador se sanean (no imprimibles -> '.') como en el resto
                // de la consola. Antes se copiaban crudos al UART y un
                // `sendfile` de un binario a stdout inundaba la serie con
                // ceros, rompiendo las comprobaciones de texto.
                serial::write_bytes_texto(&chunk[..read_bytes]);
                read_bytes
            }
            _ => break,
        };

        total_transferred += written;
        if written < read_bytes {
            break;
        }
    }

    if offset_ptr != 0 {
        let new_off = cur_in_off + (total_transferred as i64);
        let _ = paging::copy_to_user(offset_ptr, &new_off.to_ne_bytes());
    } else {
        if let Some(fde) = process::fd_get_mut(proc, in_fd as usize) {
            match fde.fd_type {
                process::FdType::FsFile(ref mut info) => {
                    info.pos = (cur_in_off + (total_transferred as i64)) as u64;
                    crate::syscall::cerrojos::guardar_posicion(info.ofd, info.pos);
                }
                _ => {}
            }
        }
    }

    total_transferred as i64
}

fn sys_connect(sockfd: i32, addr_ptr: usize, addrlen: u32) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, sockfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    if addr_ptr == 0 || !verify_user_buffer(addr_ptr, addrlen as usize) {
        return -14; // -EFAULT
    }
    // [CICLO 47-c] AF_UNIX con nombre: la conexion se materializa como un par
    // de tuberias y el descriptor pasa a ser un extremo `SocketPairEnd`.
    if let process::FdType::Socket(id) = entry.fd_type {
        if crate::net::socket::socket_domain(id) == 1 {
            let cruda = match leer_sockaddr_un(addr_ptr, addrlen) { Some(r) => r, None => return -22 };
            // [T-223] La misma ruta resuelta que guardó bind.
            let mut buf = [0u8; 256];
            let Some(n) = ruta_unix(&cruda, &mut buf) else { return -22 };
            let (rd, wr) = match crate::net::socket::unix_connect(&buf[..n]) { Ok(x) => x, Err(e) => return e };
            let flags = entry.flags;
            process::fd_close(proc, sockfd as usize);
            let mut nuevo = process::FdEntry::new(process::FdType::SocketPairEnd { read_pipe: rd, write_pipe: wr });
            nuevo.flags = flags;
            process::fd_fijar_no_bloqueante(&mut nuevo, (flags & 0x800) != 0);
            let _ = process::fd_alloc_at(proc, sockfd as usize, nuevo);
            return 0;
        }
    }
    if addrlen < 16 {
        return -22; // -EINVAL
    }
    let mut saddr = [0u8; 16];
    if paging::copy_from_user(&mut saddr, addr_ptr, 16).is_err() {
        return -14; // -EFAULT
    }
    let family = (saddr[0] as u16) | ((saddr[1] as u16) << 8);
    let port = ((saddr[2] as u16) << 8) | (saddr[3] as u16);
    // [IPv6 REAL] AF_INET (2): sockaddr_in; AF_INET6 (10): sockaddr_in6 (28 bytes, dirección en [8..24])
    let ip = match family {
        2 => crate::net::IpAddr::V4([saddr[4], saddr[5], saddr[6], saddr[7]]),
        10 => {
            if addrlen < 28 { return -22; }
            let mut s6 = [0u8; 28];
            if paging::copy_from_user(&mut s6, addr_ptr, 28).is_err() { return -14; }
            let mut a = [0u8; 16]; a.copy_from_slice(&s6[8..24]);
            crate::net::IpAddr::V6(crate::net::ipv6::Ipv6Addr(a))
        }
        _ => return -97, // -EAFNOSUPPORT
    };

    // [2.1.1] Sin tarjeta de red sólo hay bucle local: ENETUNREACH.
    let local = match ip {
        crate::net::IpAddr::V4(a) => a[0] == 127,
        crate::net::IpAddr::V6(a) => a.0 == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    };
    if !local && !crate::drivers::net::nic::is_active() {
        return -101;
    }
    match entry.fd_type {
        process::FdType::Socket(id) => {
            match crate::net::socket::socket_connect(id, ip, port) {
                Ok(()) => {
                    // [FRENTE B] Handshake TCP real: esperar el SYN-ACK del
                    // servidor (hasta 3 s) antes de declarar la conexion.
                    match crate::net::socket::socket_tcp_conn(id) {
                        Some(t_id) => match crate::net::tcp::tcp_wait_established(t_id, 300) {
                            Ok(()) => 0,
                            Err(e) => {
                                crate::drivers::serial::write_str("[TCP] connect sin SYN-ACK: plazo vencido / rechazada\n");
                                e
                            }
                        },
                        None => 0, // UDP: no hay handshake
                    }
                }
                Err(e) => e,
            }
        }
        _ => -88, // -ENOTSOCK
    }
}

fn sys_listen(sockfd: i32, backlog: i32) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, sockfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match entry.fd_type {
        process::FdType::Socket(id) if crate::net::socket::socket_domain(id) == 1 => {
            match crate::net::socket::unix_listen(id, backlog) { Ok(()) => 0, Err(e) => e }
        }
        process::FdType::Socket(id) => {
            match crate::net::socket::socket_listen(id, backlog) {
                Ok(()) => 0,
                Err(e) => e,
            }
        }
        _ => -88, // -ENOTSOCK
    }
}

fn sys_accept(sockfd: i32, addr_ptr: usize, addrlen_ptr: usize) -> i32 {
    sys_accept4(sockfd, addr_ptr, addrlen_ptr, 0)
}

fn sys_accept4(sockfd: i32, addr_ptr: usize, addrlen_ptr: usize, flags: i32) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, sockfd as usize) {
        Some(e) => *e,
        None => return -9,
    };
    // [CICLO 47-c] AF_UNIX con nombre: el nuevo descriptor es un extremo de par de tuberias.
    if let process::FdType::Socket(id) = entry.fd_type {
        if crate::net::socket::socket_domain(id) == 1 {
            if !crate::net::socket::socket_is_listening(id) { return -22; }
            if (flags & !(0x80000 | 0x800)) != 0 { return -22; }
            let is_nonblock = (flags & 0x800) != 0 || (entry.flags & 0x800) != 0;
            let (rd, wr) = match crate::net::socket::unix_accept(id, !is_nonblock) { Ok(x) => x, Err(e) => return e };
            // El extremo aceptado hereda SO_PASSCRED del listener: se anota
            // sobre sus tuberias (sin cambiar el tipo del descriptor, que el
            // protocolo Wayland ya certificado usa como SocketPairEnd).
            if crate::net::socket::passcred_de_listener(id) {
                crate::net::socket::marcar_passcred(rd, wr);
            }
            let mut nuevo = process::FdEntry::new(process::FdType::SocketPairEnd { read_pipe: rd, write_pipe: wr });
            if (flags & 0x80000) != 0 { nuevo.flags |= 1; }
            process::fd_fijar_no_bloqueante(&mut nuevo, (flags & 0x800) != 0);
            if addr_ptr != 0 && addrlen_ptr != 0 {
                let fam: [u8; 2] = 1u16.to_ne_bytes();
                let _ = paging::copy_to_user(addr_ptr, &fam);
                let _ = paging::copy_to_user(addrlen_ptr, &2u32.to_ne_bytes());
            }
            return match process::fd_alloc(proc, nuevo) { Some(fd) => fd as i32, None => -24 };
        }
    }
    let new_sock_id = match entry.fd_type {
        process::FdType::Socket(id) => {
            if !crate::net::socket::socket_is_listening(id) {
                return -22; // -EINVAL
            }
            if (flags & !(0x80000 | 0x800)) != 0 {
                return -22; // -EINVAL
            }
            let is_nonblock = (flags & 0x800) != 0 || (entry.flags & 0x800) != 0;
            match if is_nonblock { crate::net::socket::socket_accept_nowait(id) } else { crate::net::socket::socket_accept(id) } {
                Ok(new_id) => new_id,
                Err(e) => return e,
            }
        }
        _ => return -88, // -ENOTSOCK
    };

    if (flags & !(0x80000 | 0x800)) != 0 {
        crate::net::socket::socket_close(new_sock_id);
        return -22; // -EINVAL
    }

    if addr_ptr != 0 && addrlen_ptr != 0 {
        // [CIERRE RED] Dirección real del par aceptado.
        let (rip, rport) = crate::net::socket::socket_get_peer_addr(new_sock_id).unwrap_or((crate::net::IpAddr::UNSPECIFIED4, 0));
        let mut cap = [0u8; 4]; let _ = paging::copy_from_user(&mut cap, addrlen_ptr, 4);
        let cap = u32::from_ne_bytes(cap) as usize;
        match rip {
            crate::net::IpAddr::V4(a4) => {
                let bytes = [2u8, 0, (rport >> 8) as u8, (rport & 0xff) as u8, a4[0], a4[1], a4[2], a4[3], 0, 0, 0, 0, 0, 0, 0, 0];
                let _ = paging::copy_to_user(addr_ptr, &bytes[..cap.min(16)]);
                let _ = paging::copy_to_user(addrlen_ptr, &16u32.to_ne_bytes());
            }
            crate::net::IpAddr::V6(a6) => {
                // [IPv6 REAL] sockaddr_in6; como Linux, se copia lo que quepa y addrlen informa del tamaño real (28)
                let mut bytes = [0u8; 28];
                bytes[0] = 10; bytes[2] = (rport >> 8) as u8; bytes[3] = (rport & 0xff) as u8;
                bytes[8..24].copy_from_slice(&a6.0);
                let _ = paging::copy_to_user(addr_ptr, &bytes[..cap.min(28)]);
                let _ = paging::copy_to_user(addrlen_ptr, &28u32.to_ne_bytes());
            }
        }
    }

    let mut fd_entry = process::FdEntry::new(process::FdType::Socket(new_sock_id));
    if (flags & 0x800) != 0 {
        fd_entry.flags |= 0x800; // O_NONBLOCK
    }
    match process::fd_alloc(proc, fd_entry) {
        Some(fd) => fd as i32,
        None => {
            crate::net::socket::socket_close(new_sock_id);
            -24 // -EMFILE
        }
    }
}

fn sys_inotify_init() -> i32 {
    sys_inotify_init1(0)
}

fn sys_inotify_init1(flags: i32) -> i32 {
    if (flags & !(0x80000 | 0x800)) != 0 {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    // [CICLO 48] Instancia real con cola de eventos.
    let id = match process::inotify_alloc(flags) { Some(i) => i, None => return -24 };
    let mut entry = process::FdEntry::new(process::FdType::Inotify(id));
    if (flags & 0x800) != 0 { entry.flags |= 0x800; }
    if (flags & 0x80000) != 0 { entry.flags |= 1; }
    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i32,
        None => { process::inotify_close(id); -24 }
    }
}

/// Identificador de instancia inotify de un fd, o -EINVAL si no lo es.
fn inotify_id_de(proc: &mut process::Process, fd: i32) -> Result<u32, i32> {
    if fd < 0 || fd as usize >= process::MAX_FDS { return Err(-9); }
    match process::fd_get(proc, fd as usize) {
        Some(e) => match e.fd_type { process::FdType::Inotify(id) => Ok(id), _ => Err(-22) },
        None => Err(-9),
    }
}

fn sys_inotify_add_watch(fd: i32, path_ptr: usize, mask: u32) -> i32 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let id = match inotify_id_de(proc, fd) { Ok(i) => i, Err(e) => return e };
    if mask == 0 {
        return -22; // -EINVAL
    }
    if path_ptr == 0 || !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let raw = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    let mut abs = [0u8; 256];
    let n = resolver_con_cwd(raw, &mut abs);
    let path = core::str::from_utf8(&abs[..n]).unwrap_or("");
    if !path_exists_check(path) {
        return -2; // -ENOENT
    }
    process::inotify_add_watch(id, path, mask)
}

fn sys_inotify_rm_watch(fd: i32, wd: i32) -> i32 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let id = match inotify_id_de(proc, fd) { Ok(i) => i, Err(e) => return e };
    process::inotify_rm_watch(id, wd)
}

fn xattr_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn sys_setxattr(path_ptr: usize, name_ptr: usize, val_ptr: usize, size: usize, flags: i32) -> i32 {
    if path_ptr == 0 || name_ptr == 0 || !verify_user_string(path_ptr, 256) || !verify_user_string(name_ptr, 64) {
        return -14; // -EFAULT
    }
    if size > 128 {
        return -22; // -EINVAL
    }
    if size > 0 && (val_ptr == 0 || !verify_user_buffer(val_ptr, size)) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    if !path_exists_check(path) {
        return -2; // -ENOENT
    }
    let mut nbuf = [0u8; 256];
    let name = match read_user_path(name_ptr, &mut nbuf) {
        Some(s) => s,
        None => return -14,
    };

    let p_hash = xattr_hash(path);
    let mut table = process::XATTR_TABLE.lock();

    let existing_idx = table.entries.iter().position(|e| e.in_use && e.path_hash == p_hash && e.name_len == name.len() && &e.name[..name.len()] == name.as_bytes());

    if flags == 1 && existing_idx.is_some() { // XATTR_CREATE
        return -17; // -EEXIST
    }
    if flags == 2 && existing_idx.is_none() { // XATTR_REPLACE
        return -61; // -ENODATA
    }

    let target_idx = match existing_idx {
        Some(idx) => idx,
        None => match table.entries.iter().position(|e| !e.in_use) {
            Some(free_idx) => free_idx,
            None => return -28, // -ENOSPC
        },
    };

    let entry = &mut table.entries[target_idx];
    entry.in_use = true;
    entry.path_hash = p_hash;
    entry.name_len = name.len();
    entry.name[..name.len()].copy_from_slice(name.as_bytes());
    entry.value_len = size;
    if size > 0 {
        let _ = paging::copy_from_user(&mut entry.value[..size], val_ptr, size);
    }
    0
}

fn sys_getxattr(path_ptr: usize, name_ptr: usize, val_ptr: usize, size: usize) -> i64 {
    if path_ptr == 0 || name_ptr == 0 || !verify_user_string(path_ptr, 256) || !verify_user_string(name_ptr, 64) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    if !path_exists_check(path) {
        return -2; // -ENOENT
    }
    let mut nbuf = [0u8; 256];
    let name = match read_user_path(name_ptr, &mut nbuf) {
        Some(s) => s,
        None => return -14,
    };

    let p_hash = xattr_hash(path);
    let table = process::XATTR_TABLE.lock();
    let entry = match table.entries.iter().find(|e| e.in_use && e.path_hash == p_hash && e.name_len == name.len() && &e.name[..name.len()] == name.as_bytes()) {
        Some(e) => e,
        None => return -61, // -ENODATA
    };

    if size == 0 {
        return entry.value_len as i64;
    }
    if size < entry.value_len {
        return -34; // -ERANGE
    }
    if val_ptr == 0 || !verify_user_buffer(val_ptr, entry.value_len) {
        return -14;
    }
    if paging::copy_to_user(val_ptr, &entry.value[..entry.value_len]).is_err() {
        return -14;
    }
    entry.value_len as i64
}

fn sys_listxattr(path_ptr: usize, list_ptr: usize, size: usize) -> i64 {
    if path_ptr == 0 || !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    if !path_exists_check(path) {
        return -2; // -ENOENT
    }

    let p_hash = xattr_hash(path);
    let table = process::XATTR_TABLE.lock();
    let mut total_len = 0;
    for e in table.entries.iter() {
        if e.in_use && e.path_hash == p_hash {
            total_len += e.name_len + 1; // name + null byte
        }
    }

    if size == 0 {
        return total_len as i64;
    }
    if size < total_len {
        return -34; // -ERANGE
    }
    if list_ptr == 0 || !verify_user_buffer(list_ptr, total_len) {
        return -14;
    }

    let mut offset = 0;
    for e in table.entries.iter() {
        if e.in_use && e.path_hash == p_hash {
            let _ = paging::copy_to_user(list_ptr + offset, &e.name[..e.name_len]);
            offset += e.name_len;
            let _ = paging::copy_to_user(list_ptr + offset, &[0u8]);
            offset += 1;
        }
    }
    total_len as i64
}

fn sys_removexattr(path_ptr: usize, name_ptr: usize) -> i32 {
    if path_ptr == 0 || name_ptr == 0 || !verify_user_string(path_ptr, 256) || !verify_user_string(name_ptr, 64) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    if !path_exists_check(path) {
        return -2; // -ENOENT
    }
    let mut nbuf = [0u8; 256];
    let name = match read_user_path(name_ptr, &mut nbuf) {
        Some(s) => s,
        None => return -14,
    };

    let p_hash = xattr_hash(path);
    let mut table = process::XATTR_TABLE.lock();
    for e in table.entries.iter_mut() {
        if e.in_use && e.path_hash == p_hash && e.name_len == name.len() && &e.name[..name.len()] == name.as_bytes() {
            e.in_use = false;
            return 0;
        }
    }
    -61 // -ENODATA
}

fn sys_fsetxattr(fd: i32, name_ptr: usize, val_ptr: usize, size: usize, flags: i32) -> i32 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }

    let p_hash = 0x8000_0000_0000_0000 | (fd as u64);
    if name_ptr == 0 || !verify_user_string(name_ptr, 64) {
        return -14;
    }
    if size > 128 {
        return -22;
    }
    if size > 0 && (val_ptr == 0 || !verify_user_buffer(val_ptr, size)) {
        return -14;
    }
    let mut nbuf = [0u8; 256];
    let name = match read_user_path(name_ptr, &mut nbuf) {
        Some(s) => s,
        None => return -14,
    };

    let mut table = process::XATTR_TABLE.lock();
    let existing_idx = table.entries.iter().position(|e| e.in_use && e.path_hash == p_hash && e.name_len == name.len() && &e.name[..name.len()] == name.as_bytes());

    if flags == 1 && existing_idx.is_some() { return -17; }
    if flags == 2 && existing_idx.is_none() { return -61; }

    let target_idx = match existing_idx {
        Some(idx) => idx,
        None => match table.entries.iter().position(|e| !e.in_use) {
            Some(free_idx) => free_idx,
            None => return -28,
        },
    };

    let entry = &mut table.entries[target_idx];
    entry.in_use = true;
    entry.path_hash = p_hash;
    entry.name_len = name.len();
    entry.name[..name.len()].copy_from_slice(name.as_bytes());
    entry.value_len = size;
    if size > 0 {
        let _ = paging::copy_from_user(&mut entry.value[..size], val_ptr, size);
    }
    0
}

fn sys_fgetxattr(fd: i32, name_ptr: usize, val_ptr: usize, size: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    let p_hash = 0x8000_0000_0000_0000 | (fd as u64);
    if name_ptr == 0 || !verify_user_string(name_ptr, 64) {
        return -14;
    }
    let mut nbuf = [0u8; 256];
    let name = match read_user_path(name_ptr, &mut nbuf) {
        Some(s) => s,
        None => return -14,
    };

    let table = process::XATTR_TABLE.lock();
    let entry = match table.entries.iter().find(|e| e.in_use && e.path_hash == p_hash && e.name_len == name.len() && &e.name[..name.len()] == name.as_bytes()) {
        Some(e) => e,
        None => return -61,
    };

    if size == 0 {
        return entry.value_len as i64;
    }
    if size < entry.value_len {
        return -34;
    }
    if val_ptr == 0 || !verify_user_buffer(val_ptr, entry.value_len) {
        return -14;
    }
    if paging::copy_to_user(val_ptr, &entry.value[..entry.value_len]).is_err() {
        return -14;
    }
    entry.value_len as i64
}

fn sys_lsetxattr(path_ptr: usize, name_ptr: usize, val_ptr: usize, size: usize, flags: i32) -> i32 {
    sys_setxattr(path_ptr, name_ptr, val_ptr, size, flags)
}

fn sys_lgetxattr(path_ptr: usize, name_ptr: usize, val_ptr: usize, size: usize) -> i64 {
    sys_getxattr(path_ptr, name_ptr, val_ptr, size)
}

fn sys_llistxattr(path_ptr: usize, list_ptr: usize, size: usize) -> i64 {
    sys_listxattr(path_ptr, list_ptr, size)
}

fn sys_lremovexattr(path_ptr: usize, name_ptr: usize) -> i32 {
    sys_removexattr(path_ptr, name_ptr)
}

fn sys_flistxattr(fd: i32, list_ptr: usize, size: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    let p_hash = 0x8000_0000_0000_0000 | (fd as u64);
    let table = process::XATTR_TABLE.lock();
    let mut total_len = 0;
    for e in table.entries.iter() {
        if e.in_use && e.path_hash == p_hash {
            total_len += e.name_len + 1;
        }
    }
    if size == 0 {
        return total_len as i64;
    }
    if size < total_len {
        return -34;
    }
    if list_ptr == 0 || !verify_user_buffer(list_ptr, total_len) {
        return -14;
    }
    let mut offset = 0;
    for e in table.entries.iter() {
        if e.in_use && e.path_hash == p_hash {
            let _ = paging::copy_to_user(list_ptr + offset, &e.name[..e.name_len]);
            offset += e.name_len;
            let _ = paging::copy_to_user(list_ptr + offset, &[0u8]);
            offset += 1;
        }
    }
    total_len as i64
}

fn sys_fremovexattr(fd: i32, name_ptr: usize) -> i32 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    let p_hash = 0x8000_0000_0000_0000 | (fd as u64);
    if name_ptr == 0 || !verify_user_string(name_ptr, 64) {
        return -14;
    }
    let mut nbuf = [0u8; 256];
    let name = match read_user_path(name_ptr, &mut nbuf) {
        Some(s) => s,
        None => return -14,
    };
    let mut table = process::XATTR_TABLE.lock();
    for e in table.entries.iter_mut() {
        if e.in_use && e.path_hash == p_hash && e.name_len == name.len() && &e.name[..name.len()] == name.as_bytes() {
            e.in_use = false;
            return 0;
        }
    }
    -61 // -ENODATA
}

fn sys_mknodat(dfd: i32, path_ptr: usize, mode: u32, _dev: u64) -> i32 {
    if dfd != -100 && (dfd < 0 || dfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    if path_ptr == 0 || !verify_user_string(path_ptr, 256) {
        return -14;
    }
    let mut buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    let ftype = mode & 0o170000;
    if ftype != 0o100000 && ftype != 0o020000 && ftype != 0o060000 && ftype != 0o010000 && ftype != 0o140000 {
        return -22; // -EINVAL: invalid file type
    }
    if path_exists_check(path) {
        return -17; // -EEXIST
    }
    if (ftype == 0o020000 || ftype == 0o060000) && process::current_euid() != 0 {
        return -1; // -EPERM
    }
    if ftype == 0o060000 { return MKNOD_BLOQUES as i32; } // [T-172]
    crear_nodo_especial(path, mode)
}

// Select de propósito general sobre el mismo estado de readiness que poll.
// Límite ABI de fd_set: 1024; Portix puede mantener MAX_FDS abiertos.
const SELECT_MAX: usize = 1024;
const SELECT_WORDS: usize = SELECT_MAX / 64;
const SELECT_TICK_NS: u64 = 10_000_000; // PIT a 100 Hz

fn select_leer_set(ptr: usize, nbytes: usize) -> Result<[u64; SELECT_WORDS], i32> {
    let mut set = [0u64; SELECT_WORDS];
    if ptr != 0 && nbytes != 0 {
        if !verify_user_buffer(ptr, nbytes) { return Err(-14); }
        let bytes = &mut crate::mem::plain::slice_as_bytes_mut(&mut set)[..nbytes];
        if paging::copy_from_user(bytes, ptr, nbytes).is_err() { return Err(-14); }
    }
    Ok(set)
}

fn select_escribir_set(ptr: usize, nbytes: usize, set: &[u64; SELECT_WORDS]) -> Result<(), i32> {
    if ptr != 0 && nbytes != 0 {
        let bytes = &crate::mem::plain::slice_as_bytes(set)[..nbytes];
        if paging::copy_to_user(ptr, bytes).is_err() { return Err(-14); }
    }
    Ok(())
}

fn select_timeout(ptr: usize, nanosegundos: bool) -> Result<Option<u64>, i32> {
    if ptr == 0 { return Ok(None); }
    let mut b = [0u8; 16];
    if !verify_user_buffer(ptr, b.len()) || paging::copy_from_user(&mut b, ptr, 16).is_err() {
        return Err(-14);
    }
    let secs = i64::from_ne_bytes(b[..8].try_into().unwrap_or_default());
    let frac = i64::from_ne_bytes(b[8..].try_into().unwrap_or_default());
    let base = if nanosegundos { 1_000_000_000 } else { 1_000_000 };
    if secs < 0 || frac < 0 || frac >= base { return Err(-22); }
    let ns = (secs as u64).saturating_mul(1_000_000_000)
        .saturating_add(if nanosegundos { frac as u64 } else { (frac as u64) * 1000 });
    Ok(Some(ns))
}

fn select_actualizar_timeout(ptr: usize, ns: u64, nanosegundos: bool) -> Result<(), i32> {
    if ptr == 0 { return Ok(()); }
    let secs = (ns / 1_000_000_000) as i64;
    let frac = if nanosegundos { ns % 1_000_000_000 } else { (ns % 1_000_000_000) / 1000 } as i64;
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&secs.to_ne_bytes());
    b[8..].copy_from_slice(&frac.to_ne_bytes());
    if paging::copy_to_user(ptr, &b).is_err() { Err(-14) } else { Ok(()) }
}

fn select_comun(nfds: i32, rd: usize, wr: usize, ex: usize, timeout: usize, nano: bool) -> i32 {
    if nfds < 0 || nfds as usize > SELECT_MAX { return -22; }
    let n = nfds as usize;
    let nbytes = ((n + 63) / 64) * 8;
    let r = match select_leer_set(rd, nbytes) { Ok(v) => v, Err(e) => return e };
    let w = match select_leer_set(wr, nbytes) { Ok(v) => v, Err(e) => return e };
    let x = match select_leer_set(ex, nbytes) { Ok(v) => v, Err(e) => return e };
    let duration = match select_timeout(timeout, nano) { Ok(v) => v, Err(e) => return e };
    let wait = duration.map(crate::time::pit::ticks_relativos);
    let start = crate::time::pit::ticks();
    loop {
        let proc = match process::current_process() { Some(p) => p, None => return -3 };
        let mut rr = [0u64; SELECT_WORDS];
        let mut ww = [0u64; SELECT_WORDS];
        let mut xx = [0u64; SELECT_WORDS];
        let mut ready = 0i32;
        for fd in 0..n {
            let word = fd / 64;
            let bit = 1u64 << (fd % 64);
            let want_r = r[word] & bit != 0;
            let want_w = w[word] & bit != 0;
            let want_x = x[word] & bit != 0;
            if !(want_r || want_w || want_x) { continue; }
            let events = (if want_r { POLLIN } else { 0 })
                | (if want_w { POLLOUT } else { 0 })
                | (if want_x { POLLPRI } else { 0 });
            let got = check_fd_poll(proc, fd as i32, events);
            if got & POLLNVAL != 0 { return -9; }
            if want_r && got & (POLLIN | POLLHUP | POLLERR) != 0 { rr[word] |= bit; ready += 1; }
            if want_w && got & (POLLOUT | POLLERR) != 0 { ww[word] |= bit; ready += 1; }
            if want_x && got & POLLPRI != 0 { xx[word] |= bit; ready += 1; }
        }
        let elapsed = crate::time::pit::ticks().wrapping_sub(start);
        if ready != 0 || wait.map(|t| elapsed >= t).unwrap_or(false) {
            if let Err(e) = select_escribir_set(rd, nbytes, &rr) { return e; }
            if let Err(e) = select_escribir_set(wr, nbytes, &ww) { return e; }
            if let Err(e) = select_escribir_set(ex, nbytes, &xx) { return e; }
            if let Some(ns) = duration {
                let remain = ns.saturating_sub(elapsed.saturating_mul(SELECT_TICK_NS));
                if let Err(e) = select_actualizar_timeout(timeout, remain, nano) { return e; }
            }
            return ready;
        }
        if process::signals::senal_interrumpe() {
            if let Some(ns) = duration {
                let remain = ns.saturating_sub(elapsed.saturating_mul(SELECT_TICK_NS));
                if let Err(e) = select_actualizar_timeout(timeout, remain, nano) { return e; }
            }
            return -4; // EINTR; no destruir los conjuntos de entrada
        }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

fn sys_select(nfds: i32, rd: usize, wr: usize, ex: usize, timeout: usize) -> i32 {
    select_comun(nfds, rd, wr, ex, timeout, false)
}

// Linux pselect6 pasa {puntero a sigset, tamaño} como sexto argumento, no el
// sigset directamente. La conversión Linux conserva también el bit de máscara
// de la señal 64, pero esa señal aún no puede enviarse ni entregarse.
fn sys_pselect6(nfds: i32, rd: usize, wr: usize, ex: usize, timeout: usize,
                sigarg: usize, linux: bool) -> i32 {
    let mut oldmask = None;
    if sigarg != 0 {
        let mut b = [0u8; 16];
        if !verify_user_buffer(sigarg, 16) || paging::copy_from_user(&mut b, sigarg, 16).is_err() { return -14; }
        let ptr = u64::from_ne_bytes(b[..8].try_into().unwrap_or_default()) as usize;
        let size = u64::from_ne_bytes(b[8..].try_into().unwrap_or_default()) as usize;
        if ptr != 0 {
            if size != 8 { return -22; }
            let mut m = [0u8; 8];
            if !verify_user_buffer(ptr, 8) || paging::copy_from_user(&mut m, ptr, 8).is_err() { return -14; }
            let mut mask = u64::from_ne_bytes(m);
            if linux { mask = linux_sigset_interna(mask); }
            oldmask = match process::sigprocmask(2, Some(mask)) {
                Ok((old, _)) => Some(old), Err(e) => return e,
            };
        }
    }
    let result = select_comun(nfds, rd, wr, ex, timeout, true);
    if let Some(old) = oldmask {
        if result == -4 {
            // Igual que sigsuspend: entregar bajo la máscara temporal, restaurar
            // la anterior después del manejador, no antes de entregarlo.
            if let Some(p) = process::current_process() {
                p.sig_suspend_prev = old;
                p.sig_suspend_activo = true;
            } else { return -3; }
        } else if let Err(e) = process::sigprocmask(2, Some(old)) { return e; }
    }
    result
}

fn sys_migrate_pages(pid: i32, maxnode: usize, old_nodes_ptr: usize, new_nodes_ptr: usize) -> i64 {
    numa::migrate_pages(pid, maxnode, old_nodes_ptr, new_nodes_ptr)
}

fn sys_move_pages(pid: i32, count: usize, pages_ptr: usize, nodes_ptr: usize, status_ptr: usize, flags: i32) -> i64 {
    numa::move_pages(pid, count, pages_ptr, nodes_ptr, status_ptr, flags)
}

fn sys_execveat(dirfd: i32, pathname_ptr: usize, argv: usize, envp: usize, flags: i32, current_rsp: u64) -> SyscallResult {
    if (flags & !(0x100 | 0x1000)) != 0 {
        return SyscallResult(-22i64 as u64, 0); // -EINVAL
    }
    if pathname_ptr == 0 {
        return SyscallResult(-14i64 as u64, 0); // -EFAULT
    }
    if !verify_user_string(pathname_ptr, 256) {
        return SyscallResult(-14i64 as u64, 0); // -EFAULT
    }
    let mut buf = [0u8; 256];
    let path_str = match read_user_path(pathname_ptr, &mut buf) {
        Some(s) => s,
        None => return SyscallResult(-14i64 as u64, 0),
    };
    if path_str.is_empty() {
        if (flags & 0x1000) != 0 {
            if dirfd != -100 && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
                return SyscallResult(-9i64 as u64, 0); // -EBADF
            }
        }
        return SyscallResult(-2i64 as u64, 0); // -ENOENT
    }
    if user_path_is_relative(pathname_ptr) && dirfd != -100 {
        if dirfd < 0 || dirfd as usize >= process::MAX_FDS {
            return SyscallResult(-9i64 as u64, 0); // -EBADF
        }
    }
    if !path_exists_check(path_str) {
        return SyscallResult(-2i64 as u64, 0); // -ENOENT
    }
    sys_execve(pathname_ptr, argv, envp, current_rsp)
}

fn sys_set_mempolicy_home_node(start: usize, len: usize, home_node: u64, flags: u64) -> i32 {
    numa::set_mempolicy_home_node(start, len, home_node, flags)
}

fn sys_cachestat(fd: i32, cstat_range_ptr: usize, cstat_ptr: usize, flags: u32) -> i32 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9;
    }
    if cstat_range_ptr == 0 || !verify_user_buffer(cstat_range_ptr, 16) ||
       cstat_ptr == 0 || !verify_user_buffer(cstat_ptr, 40) {
        return -14; // -EFAULT
    }
    if flags != 0 {
        return -22; // -EINVAL
    }
    let cstat_data = [1u64, 0u64, 0u64, 0u64, 0u64];
    let bytes = crate::mem::plain::as_bytes(&cstat_data);
    if paging::copy_to_user(cstat_ptr, bytes).is_err() {
        return -14;
    }
    0
}

#[derive(Clone, Copy)]
struct KernelAltstack {
    sp: usize,
    flags: i32,
    size: usize,
}

/// [b187] Pila alternativa de señales POR PROCESO (tabla pid -> altstack).
/// Antes era un único global: `sort` de coreutils (c-stack) la fijaba y
/// `test_posix` (otro proceso) leía esa pila en vez de SS_DISABLE (TEST 923).
/// Las señales todavía no se ENTREGAN sobre esta pila (deuda anotada).
const ALTSTACK_RANURAS: usize = 32;
static CURRENT_ALTSTACK: crate::arch::Spinlock<[(u64, KernelAltstack); ALTSTACK_RANURAS]> =
    crate::arch::Spinlock::new([(0, KernelAltstack { sp: 0, flags: 2, size: 0 }); ALTSTACK_RANURAS]);

fn sys_sigaltstack(uss_ptr: usize, uoss_ptr: usize) -> i32 {
    let pid = process::current_pid();
    let mut tabla = CURRENT_ALTSTACK.lock();
    let idx = match tabla.iter().position(|(p, _)| *p == pid) {
        Some(i) => i,
        None => {
            // ranura libre o, si no hay, la de un pid ya muerto; si tampoco, la 0
            let libre = tabla.iter().position(|(p, _)| *p == 0)
                .or_else(|| tabla.iter().position(|(p, _)| process::with_process(*p, |_| ()).is_none()))
                .unwrap_or(0);
            tabla[libre] = (pid, KernelAltstack { sp: 0, flags: 2, size: 0 });
            libre
        }
    };
    let cur = &mut tabla[idx].1;
    if uoss_ptr != 0 {
        if !verify_user_buffer(uoss_ptr, 24) {
            return -14; // -EFAULT
        }
        let old_st = [cur.sp, cur.flags as usize, cur.size];
        let bytes = crate::mem::plain::as_bytes(&old_st);
        if paging::copy_to_user(uoss_ptr, bytes).is_err() {
            return -14;
        }
    }
    if uss_ptr != 0 {
        if !verify_user_buffer(uss_ptr, 24) {
            return -14; // -EFAULT
        }
        let mut buf = [0u8; 24];
        if paging::copy_from_user(&mut buf, uss_ptr, 24).is_err() {
            return -14;
        }
        let ss_sp = usize::from_ne_bytes(buf[0..8].try_into().unwrap_or_default());
        let ss_flags = i32::from_ne_bytes(buf[8..12].try_into().unwrap_or_default());
        let ss_size = usize::from_ne_bytes(buf[16..24].try_into().unwrap_or_default());

        if (ss_flags & !2) != 0 {
            return -22; // -EINVAL
        }
        if (ss_flags & 2) == 0 {
            if ss_size < 2048 {
                return -12; // -ENOMEM: MINSIGSTKSZ
            }
            cur.sp = ss_sp;
            cur.flags = ss_flags;
            cur.size = ss_size;
        } else {
            cur.flags = 2; // SS_DISABLE
        }
    }
    0
}

/// [T-001/FIFO] `rt_sigsuspend` REAL. Antes devolvía -EINTR en el acto sin
/// esperar ni tocar la máscara: `busybox sh` (`wait`, y cualquier guion con
/// `&`) giraba para siempre porque su manejador de SIGCHLD nunca corría.
/// La máscara temporal permanece activa hasta el despacho real; el manejador
/// restaura la previa al retornar, y la acción predeterminada la restaura al
/// despacharse. El retorno observable tras un manejador es -EINTR.
fn sys_rt_sigsuspend(unewset: usize, sigsetsize: usize, current_rsp: u64, linux: bool) -> (i64, u64) {
    if sigsetsize != 8 { return (-22, 0); }
    if unewset == 0 || !verify_user_buffer(unewset, 8) { return (-14, 0); }
    let mut b = [0u8; 8];
    if paging::copy_from_user(&mut b, unewset, 8).is_err() { return (-14, 0); }
    let recibida = u64::from_ne_bytes(b);
    // Linux representa la señal N en el bit N-1; la ABI nativa usa N. El
    // bit interno 0 conserva exclusivamente la sombra de la máscara Linux 64.
    let interna = if linux { linux_sigset_interna(recibida) } else { recibida };
    let newset = interna & !((1u64 << 9) | (1u64 << 19)); // SIGKILL/SIGSTOP inmutables
    {
        let proc = match process::current_process() { Some(p) => p, None => return (-3, 0) };
        if !proc.sig_suspend_activo {
            proc.sig_suspend_prev = proc.sig_blocked;
            proc.sig_suspend_activo = true;
        }
        proc.sig_blocked = newset;
    }
    loop {
        // Volver a consultar bajo el cerrojo tras cada descarte: no conservar
        // una referencia mutable al proceso a la vez que otra API lo modifica.
        let (pendientes, bloqueadas) = process::signals::pendientes_y_bloqueadas();
        let entregable = pendientes & !bloqueadas;
        if entregable == 0 { break; }
        let sig = entregable.trailing_zeros();
        let disp = process::signals::current_disposition(sig);
        if disp == process::signals::SIG_IGN || (disp == process::signals::SIG_DFL &&
            matches!(process::signals::default_action(sig), process::signals::DefaultAction::Ignore | process::signals::DefaultAction::Continue)) {
            // La cola RT puede contener varias instancias del mismo signo: hay
            // que retirar cada instancia, no sólo limpiar su bit pendiente.
            let _ = process::signals::tomar_pendiente(1u64 << sig);
            continue;
        }
        // No restaurar aquí: si la señal estaba bloqueada en la máscara PREVIA,
        // volvería a bloquearse y la acción predeterminada nunca se entregaría.
        return (-4, 0);
    }
    esperar_senal(current_rsp, true)
}

fn sys_rt_sigpending(uset_ptr: usize, sigsetsize: usize) -> i32 {
    if sigsetsize != 8 { return -22; }
    // La ABI nativa conserva su mapa de bits propio, sin la traslación Linux.
    sys_sigpending(uset_ptr)
}

fn sys_rt_sigqueueinfo(pid: i32, sig: i32, uinfo_ptr: usize) -> i32 {
    if sig < 0 || sig > 64 {
        return -22; // -EINVAL
    }
    if uinfo_ptr == 0 || !verify_user_buffer(uinfo_ptr, 128) {
        return -14; // -EFAULT
    }
    if pid <= 0 {
        return -3; // -ESRCH
    }
    if process::process_by_pid(pid as u64).is_none() {
        return -3; // -ESRCH
    }
    // [CICLO 48] si_code (desplazamiento 8) y si_value (24) viajan hasta el
    // manejador SA_SIGINFO del destinatario. Un proceso no puede falsificar
    // codigos del nucleo (>= 0) hacia otros (EPERM), como en Linux.
    let mut raw = [0u8; 32];
    if paging::copy_from_user(&mut raw, uinfo_ptr, 32).is_err() { return -14; }
    let code = i32::from_ne_bytes([raw[8], raw[9], raw[10], raw[11]]);
    let value = u64::from_ne_bytes([raw[24], raw[25], raw[26], raw[27], raw[28], raw[29], raw[30], raw[31]]);
    let yo = process::current_process().map(|p| p.pid).unwrap_or(0);
    if code >= 0 && pid as u64 != yo { return -1; } // -EPERM
    // [T-162, RFC-0025] La regla de kill.
    match crate::process::signals::comprobar_senal_usuario(pid as u64, sig as u32) {
        Err(e) => return e,
        Ok(false) => return 0, // pid 1 sin manejador: se descarta
        Ok(true) => {}
    }
    if sig == 0 { return 0; }
    crate::process::signals::raise_for_pid_res(pid as u64, sig as u32, code, value)
}

fn sys_rt_sigtimedwait(uthese_ptr: usize, uinfo_ptr: usize, uts_ptr: usize,
                       sigsetsize: usize, linux: bool) -> i32 {
    if sigsetsize != 8 {
        return -22; // -EINVAL
    }
    if uthese_ptr == 0 || !verify_user_buffer(uthese_ptr, 8) {
        return -14; // -EFAULT
    }
    let mut espera_ticks: Option<u64> = None;
    if uts_ptr != 0 {
        if !verify_user_buffer(uts_ptr, 16) {
            return -14; // -EFAULT
        }
        let mut ts_buf = [0u8; 16];
        if paging::copy_from_user(&mut ts_buf, uts_ptr, 16).is_err() {
            return -14;
        }
        let tv_sec = i64::from_ne_bytes(ts_buf[0..8].try_into().unwrap_or_default());
        let tv_nsec = i64::from_ne_bytes(ts_buf[8..16].try_into().unwrap_or_default());
        if tv_nsec < 0 || tv_nsec >= 1_000_000_000 || tv_sec < 0 {
            return -22; // -EINVAL
        }
        espera_ticks = Some(crate::time::pit::ticks_relativos((tv_sec as u64).saturating_mul(1_000_000_000).saturating_add(tv_nsec as u64)));
    }
    let mut set_b = [0u8; 8];
    if paging::copy_from_user(&mut set_b, uthese_ptr, 8).is_err() { return -14; }
    let mut set = u64::from_ne_bytes(set_b);
    if linux {
        // La 64 tiene almacenamiento de máscara, pero todavía no se puede
        // encolar/entregar. No simular que sigtimedwait sabe consumirla.
        if set & (1u64 << 63) != 0 { return -22; }
        set = linux_sigset_interna(set);
    }
    if uinfo_ptr != 0 && !verify_user_buffer(uinfo_ptr, 128) { return -14; }
    // [CICLO 48] Espera REAL sobre las senales pendientes (bitmap + cola RT):
    // consume la de menor numero del conjunto y entrega su siginfo (origen,
    // si_code, si_value). Sin plazo: tope de seguridad de 10 s (-EAGAIN).
    let inicio = crate::time::pit::ticks();
    let tope = inicio.wrapping_add(espera_ticks.unwrap_or(1000).min(1000));
    loop {
        if let Some((sig, origen)) = crate::process::signals::tomar_pendiente(set) {
            if uinfo_ptr != 0 {
                let mut info = [0u8; 128];
                info[0..4].copy_from_slice(&(sig as i32).to_ne_bytes());
                info[8..12].copy_from_slice(&origen.code.to_ne_bytes());
                info[16..20].copy_from_slice(&origen.pid.to_ne_bytes());
                info[20..24].copy_from_slice(&origen.uid.to_ne_bytes());
                info[24..32].copy_from_slice(&origen.value.to_ne_bytes());
                if paging::copy_to_user(uinfo_ptr, &info).is_err() { return -14; }
            }
            return sig as i32;
        }
        if espera_ticks == Some(0) || crate::time::pit::ticks() >= tope { return -11; } // -EAGAIN
        // Sólo una señal entregable, no ignorada y ajena al conjunto causa
        // EINTR. La del conjunto se consume en la próxima vuelta; excluirla
        // evita una carrera si llegó justo después de tomar_pendiente().
        if crate::process::signals::senal_interrumpe_fuera_de(set) { return -4; }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

fn sys_arch_prctl(code: i32, addr: usize) -> i32 {
    match code {
        0x1001 => { // ARCH_SET_GS
            if addr >= 0x0000_8000_0000_0000 {
                return -14; // -EFAULT
            }
            // SAFETY: escribe la base de GS de usuario (KERNEL_GS_BASE: `swapgs` la intercambia al volver) en ring 0; `addr` es canónica (< 0x8000_0000_0000,
            // comprobado arriba), así que `wrmsr` no da #GP. No toca memoria de Rust.
            unsafe {
                let low = addr as u32;
                let high = (addr >> 32) as u32;
                core::arch::asm!("wrmsr", in("ecx") 0xC0000102u32, in("eax") low, in("edx") high, options(nostack, preserves_flags));
            }
            0
        }
        0x1002 => { // ARCH_SET_FS
            if addr >= 0x0000_8000_0000_0000 {
                return -14; // -EFAULT
            }
            if let Some(proc) = process::current_process() {
                proc.fs_base = addr as u64;
            }
            // SAFETY: escribe la base de FS en ring 0; `addr` es canónica (< 0x8000_0000_0000,
            // comprobado arriba), así que `wrmsr` no da #GP. No toca memoria de Rust.
            unsafe {
                let low = addr as u32;
                let high = (addr >> 32) as u32;
                core::arch::asm!("wrmsr", in("ecx") 0xC0000100u32, in("eax") low, in("edx") high, options(nostack, preserves_flags));
            }
            0
        }
        0x1003 => { // ARCH_GET_FS
            if addr == 0 || !verify_user_buffer(addr, 8) {
                return -14; // -EFAULT
            }
            // SAFETY: `rdmsr` de un MSR de arquitectura (siempre presente en x86-64) en ring 0; sin memoria.
            let val: u64 = unsafe {
                let low: u32;
                let high: u32;
                core::arch::asm!("rdmsr", in("ecx") 0xC0000100u32, out("eax") low, out("edx") high, options(nostack, preserves_flags));
                ((high as u64) << 32) | (low as u64)
            };
            if paging::copy_to_user(addr, &val.to_ne_bytes()).is_err() {
                return -14;
            }
            0
        }
        0x1004 => { // ARCH_GET_GS
            if addr == 0 || !verify_user_buffer(addr, 8) {
                return -14; // -EFAULT
            }
            // SAFETY: `rdmsr` de un MSR de arquitectura (siempre presente en x86-64) en ring 0; sin memoria.
            let val: u64 = unsafe {
                let low: u32;
                let high: u32;
                core::arch::asm!("rdmsr", in("ecx") 0xC0000102u32, out("eax") low, out("edx") high, options(nostack, preserves_flags));
                ((high as u64) << 32) | (low as u64)
            };
            if paging::copy_to_user(addr, &val.to_ne_bytes()).is_err() {
                return -14;
            }
            0
        }
        _ => -22, // -EINVAL
    }
}

fn sys_flock(fd: i32, operation: i32) -> i32 {
    // [2.2.0] Real: por descripción abierta, LOCK_NB -> -EWOULDBLOCK (syscall::cerrojos).
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    cerrojos::flock(fd, operation)
}

fn sys_lchown(path_ptr: usize, _owner: u32, _group: u32) -> i32 {
    if path_ptr == 0 || !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let path_str = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    if !path_exists_check(path_str) {
        return -2; // -ENOENT
    }
    // [T-001] Si la ruta es un enlace simbolico, cambiar el dueño del propio
    // enlace no esta soportado: EOPNOTSUPP (nunca un 0 sin efecto). Si no,
    // es chown(2).
    if let Some(Ok(m)) = vfs::con_fs(path_str, |fs| fs.metadatos(path_str)) { if m.es_enlace() { return -95; } }
    sys_chown(path_ptr, _owner, _group) as i32
}

fn sys_utimes(path_ptr: usize, times_ptr: usize) -> i32 {
    if path_ptr == 0 || !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let path_str = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    // [T-172] utimes(2) son dos `timeval` (segundos, microsegundos) sin
    // valores especiales; NULL, la hora actual. Hace el cambio con la regla
    // de utimensat (antes solo validaba y devolvía 0).
    let mut t: Option<[(i64, i64); 2]> = None;
    if times_ptr != 0 {
        if !verify_user_buffer(times_ptr, 32) {
            return -14; // -EFAULT
        }
        let mut tv_buf = [0u8; 32];
        if paging::copy_from_user(&mut tv_buf, times_ptr, 32).is_err() {
            return -14;
        }
        let rd = |o: usize| i64::from_ne_bytes(tv_buf[o..o + 8].try_into().unwrap_or_default());
        let (sec1, usec1, sec2, usec2) = (rd(0), rd(8), rd(16), rd(24));
        if usec1 < 0 || usec1 >= 1_000_000 || usec2 < 0 || usec2 >= 1_000_000 {
            return -22; // -EINVAL
        }
        t = Some([(sec1, usec1 * 1000), (sec2, usec2 * 1000)]);
    }
    let peticion = match peticion_de_timespec(t) {
        Ok(p) => p,
        Err(e) => return e,
    };
    fijar_tiempos_ruta(path_str, &peticion, true)
}

// ── Syscalls 331 - 345: Modern POSIX Primitives & Process Virtualization ─────

/// [T-103] Lee la misma fuente que `uname` (`NOMBRE_DOMINIO`). Semántica
/// nativa: si el nombre con su NUL no cabe en `len`, -EINVAL (no se recorta en
/// silencio; antes el corte era un «menos de 8» arbitrario).
fn sys_getdomainname(name_ptr: usize, len: usize) -> i32 {
    let nombre = NOMBRE_DOMINIO.as_bytes();
    if len < nombre.len() + 1 {
        return -22; // -EINVAL
    }
    if name_ptr == 0 || !verify_user_buffer(name_ptr, nombre.len() + 1) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 65];
    buf[..nombre.len()].copy_from_slice(nombre);
    if paging::copy_to_user(name_ptr, &buf[..nombre.len() + 1]).is_err() {
        return -14;
    }
    0
}

fn sys_eventfd(initval: u32) -> i64 {
    sys_eventfd2(initval, 0) as i64
}

fn sys_rt_tgsigqueueinfo(tgid: i32, tid: i32, sig: i32, uinfo_ptr: usize) -> i32 {
    if sig < 0 || sig > 64 {
        return -22; // -EINVAL
    }
    if uinfo_ptr == 0 || !verify_user_buffer(uinfo_ptr, 128) {
        return -14; // -EFAULT
    }
    if tgid <= 0 || tid <= 0 {
        return -3; // -ESRCH
    }
    if process::process_by_pid(tgid as u64).is_none() {
        return -3; // -ESRCH
    }
    // [T-162, RFC-0025] La regla de kill (antes, sin credenciales).
    match process::signals::kill_desde_usuario(tgid as i64, sig) {
        Ok(_) => 0,
        Err(e) => e,
    }
}

fn sys_recvmmsg(sockfd: i32, msgvec_ptr: usize, vlen: u32, flags: u32, timeout_ptr: usize) -> i32 {
    if sockfd < 0 || sockfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, sockfd as usize).is_none() {
        return -9; // -EBADF
    }
    if (flags & !0x4000) != 0 {
        return -22; // -EINVAL
    }
    if vlen == 0 || vlen > 1024 {
        return -22; // -EINVAL
    }
    if msgvec_ptr == 0 || !verify_user_buffer(msgvec_ptr, vlen as usize * 32) {
        return -14; // -EFAULT
    }
    if timeout_ptr != 0 {
        if !verify_user_buffer(timeout_ptr, 16) {
            return -14; // -EFAULT
        }
        let mut ts_buf = [0u8; 16];
        if paging::copy_from_user(&mut ts_buf, timeout_ptr, 16).is_err() {
            return -14;
        }
        let tv_nsec = i64::from_ne_bytes(ts_buf[8..16].try_into().unwrap_or_default());
        if tv_nsec < 0 || tv_nsec >= 1_000_000_000 {
            return -22; // -EINVAL
        }
    }
    0
}

fn sys_process_vm_readv(pid: i32, lvec_ptr: usize, liovcnt: usize, rvec_ptr: usize, riovcnt: usize, flags: u64) -> i64 {
    vm_remoto::process_vm_rw(pid, lvec_ptr, liovcnt, rvec_ptr, riovcnt, flags, false)
}

fn sys_process_vm_writev(pid: i32, lvec_ptr: usize, liovcnt: usize, rvec_ptr: usize, riovcnt: usize, flags: u64) -> i64 {
    vm_remoto::process_vm_rw(pid, lvec_ptr, liovcnt, rvec_ptr, riovcnt, flags, true)
}


fn sys_setfsuid(fsuid: u32) -> i32 {
    process::setfsuid(fsuid) as i32
}

fn sys_setfsgid(fsgid: u32) -> i32 {
    process::setfsgid(fsgid) as i32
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
// [CICLO v6.x] Extensiones de Portix: puntos de vigilancia por hardware.
// data = código de longitud DR7 (bits 0-7) | código de acceso (bits 8-15).
pub const PTRACE_SETWATCHPOINT: i64 = 0x50;
pub const PTRACE_CLEARWATCHPOINTS: i64 = 0x51;
pub const PTRACE_GETWATCHPOINTS: i64 = 0x52;
// [CICLO v6.x] Breakpoints condicionales: `addr` es la dirección del punto de
// parada y `data` un puntero a la especificación (registro, operador, valor).
pub const PTRACE_SETBPCOND: i64 = 0x53;
pub const PTRACE_GETBPCOND: i64 = 0x54;
pub const PTRACE_CLEARBPCOND: i64 = 0x55;
/// `ignore N` sobre una condición ya definida (`addr` = punto de parada, `data` = N).
pub const PTRACE_SETBPCIGNORE: i64 = 0x56;
/// Condición de DOS cláusulas (conjunción). La especificación son 40 bytes:
/// `n` (u32, 1..2) + dos cláusulas de 16 bytes (`reg` u32, `op` u32, `value` u64).
pub const PTRACE_SETBPCOND2: i64 = 0x57;
/// Lenguaje completo de condiciones: hasta cuatro cláusulas en dos grupos
/// (Y dentro del grupo, O entre grupos). Especificación de 72 bytes: `n` (u32),
/// `g2` (u32), y cuatro cláusulas de 16 bytes (`reg` u32, `op` u32, `value` u64).
pub const PTRACE_SETBPCONDN: i64 = 0x58;
/// [FRENTE C] Información de la última parada por #DB: 40 bytes
/// (DR6 u64, ranura u8 + 7 de relleno, dirección vigilada u64, código de
/// longitud u8 + 7 de relleno, RIP de la parada u64).
pub const PTRACE_GETTRAPINFO: i64 = 0x59;

fn sys_ptrace(request: i64, pid: i64, addr: usize, data: usize) -> i64 {
    let cur_pid = process::current_pid();
    // [CICLO v6.x] Cualquier operación de depuración dirigida a OTRO proceso
    // convierte al llamador en trazador activo: desde ese momento el objetivo
    // se detiene en los traps y la parada se entrega por `waitpid`. Sin esta
    // marca, `PTRACE_TRACEME` por sí solo dejaría colgado a cualquier proceso
    // que sólo verifique el ABI (es lo que hacía la suite POSIX: el proceso se
    // declaraba trazable, disparaba un trap y nadie lo reanudaba).
    //
    // [T-159, RFC-0025] Antes de tocar a OTRO proceso se comprueba el permiso
    // (`acceso_proceso`: root, un descendiente propio con las mismas
    // credenciales o quien lo autorizó con PR_SET_PTRACER). Antes se marcaba
    // al trazador y se operaba sobre cualquier pid, también uno de root.
    if request != PTRACE_TRACEME && pid > 0 && pid as u64 != cur_pid {
        if let Err(e) = acceso_proceso::comprobar(pid as u64, acceso_proceso::Modo::Trazar) {
            return e;
        }
        process::mark_tracer_engaged(pid as u64);
    }
    match request {
        // [T-159] Como Linux: el trazador es el padre real, una sola vez (ya
        // trazado por un proceso vivo, EPERM), y un proceso con privilegios no
        // se entrega a un padre sin ellos (`cap_ptrace_traceme`). Sin padre vivo
        // no hay a quién entregar las paradas: EPERM.
        PTRACE_TRACEME => {
            let Some(proc) = process::current_process() else { return -1 };
            let vivo = |pid: u64| pid != 0 && matches!(process::process_by_pid(pid),
                Some(p) if p.state != process::ProcessState::Dead && p.state != process::ProcessState::Zombie);
            if proc.ptrace_traced && vivo(proc.ptrace_tracer) { return -1; }
            let ppid = proc.ppid;
            if !vivo(ppid) { return -1; }
            let privilegiado = proc.uid == 0 || proc.euid == 0 || proc.suid == 0;
            let padre_root = process::process_by_pid(ppid).map(|p| p.euid == 0).unwrap_or(false);
            if privilegiado && !padre_root { return -1; }
            proc.ptrace_traced = true;
            proc.ptrace_tracer = ppid;
            0
        }
        PTRACE_ATTACH => {
            if pid <= 0 || pid as u64 == cur_pid {
                return -22; // -EINVAL
            }
            if process::set_process_traced(pid as u64, cur_pid) {
                0
            } else {
                -3 // -ESRCH
            }
        }
        PTRACE_DETACH => {
            if pid <= 0 { return -22; }
            if process::set_process_traced(pid as u64, 0) {
                // Un proceso detenido no puede quedarse colgado al soltarlo:
                // se limpia TF y se reanuda, como exige la semántica de ptrace.
                let _ = process::cont_process(pid as u64, false);
                0
            } else {
                -3 // -ESRCH
            }
        }
        // [CICLO v6.x] PEEK/POKE operan sobre el espacio de direcciones del
        // PROCESO OBJETIVO (antes leían el del llamador, lo que impedía
        // depurar de verdad). La escritura atraviesa el bit de sólo lectura
        // del PTE: es la semántica que necesita un depurador para instalar
        // puntos de parada en la página de código.
        PTRACE_PEEKTEXT | PTRACE_PEEKDATA => {
            if addr == 0 { return -14; }
            let target_cr3 = if pid == 0 {
                process::current_process().map(|p| p.cr3)
            } else {
                process::get_process_cr3(pid as u64)
            };
            let Some(cr3) = target_cr3 else { return -3; }; // -ESRCH
            let mut bytes = [0u8; 8];
            if paging::read_remote(cr3, addr, &mut bytes) {
                if data != 0 {
                    // Convención depurador: con puntero de salida, el valor
                    // viaja por `data` y el retorno sólo indica éxito (0) o
                    // error, evitando ambigüedad con valores negativos.
                    if paging::copy_to_user(data, &bytes).is_ok() { 0 } else { -14 }
                } else {
                    i64::from_ne_bytes(bytes)
                }
            } else {
                -14 // -EFAULT
            }
        }
        PTRACE_POKETEXT | PTRACE_POKEDATA => {
            if addr == 0 { return -14; }
            let target_cr3 = if pid == 0 {
                process::current_process().map(|p| p.cr3)
            } else {
                process::get_process_cr3(pid as u64)
            };
            let Some(cr3) = target_cr3 else { return -3; };
            let bytes = (data as u64).to_ne_bytes();
            // [T-160, RFC-0025] En una copia privada del objetivo (FOLL_FORCE).
            if paging::escribir_forzado(cr3, addr, &bytes) { 0 } else { -14 }
        }
        // [CICLO v6.x] Vigilancia por hardware (DR0-DR3): el proceso objetivo
        // queda armado y el kernel carga los registros en cada cambio de
        // contexto. `pid == 0` designa al propio invocador.
        PTRACE_SETBPCOND => {
            // Especificación de la condición: reg (u32) | op (u32) | valor (u64)
            let mut spec = [0u8; 16];
            if data == 0 || paging::copy_from_user(&mut spec, data, 16).is_err() {
                return -14; // -EFAULT
            }
            let reg = u32::from_le_bytes([spec[0], spec[1], spec[2], spec[3]]) as u8;
            let op = u32::from_le_bytes([spec[4], spec[5], spec[6], spec[7]]) as u8;
            let valor = u64::from_le_bytes([spec[8], spec[9], spec[10], spec[11], spec[12], spec[13], spec[14], spec[15]]);
            process::set_bp_cond(pid as u64, addr as u64, reg, op, valor)
        }
        PTRACE_SETBPCOND2 => {
            let mut spec = [0u8; 40];
            if data == 0 || paging::copy_from_user(&mut spec, data, 40).is_err() {
                return -14; // -EFAULT
            }
            let u32at = |o: usize| u32::from_le_bytes([spec[o], spec[o + 1], spec[o + 2], spec[o + 3]]) as u8;
            let u64at = |o: usize| u64::from_le_bytes([spec[o], spec[o + 1], spec[o + 2], spec[o + 3], spec[o + 4], spec[o + 5], spec[o + 6], spec[o + 7]]);
            // El layout debe coincidir byte a byte con `portix_rt::BpCond2`
            // (repr(C)): n(0), _pad(4), reg(8), op(12), value(16), reg2(24), op2(28),
            // value2(32). Un desajuste aquí produce condiciones con registros y
            // valores equivocados, que es un fallo silencioso: se evaluaba `rax`
            // con una constante basura en lugar de `rdi` con la del programa.
            process::set_bp_cond2(
                pid as u64, addr as u64,
                u32at(8), u32at(12), u64at(16),
                u32at(24), u32at(28), u64at(32),
            )
        }
        PTRACE_SETBPCONDN => {
            let mut spec = [0u8; 72];
            if data == 0 || paging::copy_from_user(&mut spec, data, 72).is_err() {
                return -14; // -EFAULT
            }
            let u32at = |o: usize| u32::from_le_bytes([spec[o], spec[o + 1], spec[o + 2], spec[o + 3]]) as u8;
            let u64at = |o: usize| u64::from_le_bytes([spec[o], spec[o + 1], spec[o + 2], spec[o + 3], spec[o + 4], spec[o + 5], spec[o + 6], spec[o + 7]]);
            let n = u32at(0);
            let g2 = u32at(4);
            let mut cl = [(0u8, 0u8, 0u64); 4];
            for c in 0..4usize {
                let base = 8 + c * 16;
                cl[c] = (u32at(base), u32at(base + 4), u64at(base + 8));
            }
            process::set_bp_condn(pid as u64, addr as u64, n, g2, &cl)
        }
        PTRACE_SETBPCIGNORE => {
            let n = (data & 0xFFFF_FFFF) as u32;
            process::set_bp_cond_ignore(pid as u64, addr as u64, n)
        }
        PTRACE_GETBPCOND => {
            let (hits, skips, ignore, n, g2, cl) = match process::bp_cond_stats(pid as u64, addr as u64) {
                Some(v) => v,
                None => return -2, // -ENOENT
            };
            // Estado de 80 bytes: contadores, forma de la condición y sus cuatro
            // cláusulas. El layout coincide con `portix_rt::BpCondStat` (repr(C)).
            let mut out = [0u8; 80];
            out[0..4].copy_from_slice(&hits.to_le_bytes());
            out[4..8].copy_from_slice(&skips.to_le_bytes());
            out[8..12].copy_from_slice(&ignore.to_le_bytes());
            out[12] = n;
            out[13] = g2;
            for c in 0..4usize {
                let base = 16 + c * 16;
                out[base..base + 4].copy_from_slice(&(cl[c].0 as u32).to_le_bytes());
                out[base + 4..base + 8].copy_from_slice(&(cl[c].1 as u32).to_le_bytes());
                out[base + 8..base + 16].copy_from_slice(&cl[c].2.to_le_bytes());
            }
            if paging::copy_to_user(data, &out).is_err() {
                return -14;
            }
            0
        }
        PTRACE_CLEARBPCOND => process::clear_bp_cond(pid as u64, addr as u64),
        PTRACE_SETWATCHPOINT => {
            let target = if pid <= 0 { cur_pid } else { pid as u64 };
            let len_code = (data & 0xFF) as u8;
            let rw = ((data >> 8) & 0xFF) as u8;
            process::set_watchpoint(target, addr as u64, len_code, rw)
        }
        PTRACE_GETTRAPINFO => {
            let target = if pid <= 0 { cur_pid } else { pid as u64 };
            if data == 0 || !verify_user_buffer(data, 40) { return -14; }
            let Some((dr6, slot, vaddr, lcode, rip)) = process::trap_info(target) else { return -3 };
            let mut buf = alloc::vec::Vec::with_capacity(40);
            buf.extend_from_slice(&dr6.to_ne_bytes());
            buf.extend_from_slice(&(slot as u64).to_ne_bytes());
            buf.extend_from_slice(&vaddr.to_ne_bytes());
            buf.extend_from_slice(&(lcode as u64).to_ne_bytes());
            buf.extend_from_slice(&rip.to_ne_bytes());
            let _ = paging::copy_to_user(data, &buf);
            if slot == 0xFF { 0 } else { 1 }
        }
        PTRACE_CLEARWATCHPOINTS => {
            let target = if pid <= 0 { cur_pid } else { pid as u64 };
            if process::clear_watchpoints(target) { 0 } else { -3 }
        }
        PTRACE_GETWATCHPOINTS => {
            let target = if pid <= 0 { cur_pid } else { pid as u64 };
            let (mut n, mut addrs, mut lens, mut rws) = process::get_watchpoints(target);
            // Si el objetivo es el proceso que está en el CPU, la respuesta se
            // lee de los registros de depuración REALES (DR0-DR3/DR7), no de las
            // estructuras del kernel: el depurador comprueba así el hardware.
            if target == cur_pid {
                let snap = crate::arch::debug_regs::snapshot();
                let d = [snap.0, snap.1, snap.2, snap.3];
                let dr7 = snap.5;
                let (mut cnt, mut a2, mut l2, mut r2) = (0usize, [0u64; 4], [0u8; 4], [0u8; 4]);
                for i in 0..4 {
                    if (dr7 >> (2 * i)) & 1 == 1 {
                        a2[cnt] = d[i];
                        r2[cnt] = ((dr7 >> (16 + 4 * i)) & 3) as u8;
                        l2[cnt] = ((dr7 >> (18 + 4 * i)) & 3) as u8;
                        cnt += 1;
                    }
                }
                n = cnt; addrs = a2; lens = l2; rws = r2;
            }
            if data == 0 || !verify_user_buffer(data, 1 + 4 * 8 + 4 + 4) { return -14; }
            let mut buf = alloc::vec::Vec::new();
            buf.push(n as u8);
            for i in 0..4 { buf.extend_from_slice(&addrs[i].to_ne_bytes()); }
            for i in 0..4 { buf.push(lens[i]); }
            for i in 0..4 { buf.push(rws[i]); }
            let _ = paging::copy_to_user(data, &buf);
            n as i64
        }
        // [CICLO v6.x] Reanudación real: el proceso detenido vuelve a ser
        // planificable y su contexto (guardado en el kernel stack) se restaura
        // en el siguiente cambio de contexto.
        PTRACE_CONT => {
            if pid <= 0 { return -22; }
            if process::cont_process(pid as u64, false) { 0 } else { -3 }
        }
        PTRACE_KILL => {
            if pid <= 0 { return -22; }
            // [T-162] Ya pasó la regla de ptrace: SIGKILL sin la de kill.
            match process::kill_matching(pid, 9, 0) { Ok(_) => 0, Err(e) => e as i64 }
        }
        // [CICLO v6.x] Paso a paso real: la bandera TF del frame de retorno
        // hace que el procesador entregue #DB tras UNA instrucción, lo que
        // detiene otra vez al objetivo y notifica al trazador.
        PTRACE_SINGLESTEP => {
            if pid <= 0 { return -22; }
            if process::cont_process(pid as u64, true) { 0 } else { -3 }
        }
        PTRACE_GETREGS => {
            if data == 0 || !verify_user_buffer(data, core::mem::size_of::<process::UserRegs>()) {
                return -14;
            }
            let target_pid = if pid == 0 { cur_pid } else { pid as u64 };
            if let Some(regs) = process::get_process_regs(target_pid) {
                let bytes = crate::mem::plain::as_bytes(&regs);
                if paging::copy_to_user(data, bytes).is_ok() {
                    0
                } else {
                    -14
                }
            } else {
                -3 // -ESRCH
            }
        }
        PTRACE_SETREGS => {
            if data == 0 || !verify_user_buffer(data, core::mem::size_of::<process::UserRegs>()) {
                return -14;
            }
            let target_pid = if pid == 0 { cur_pid } else { pid as u64 };
            let mut regs = process::UserRegs::default();
            let bytes = crate::mem::plain::as_bytes_mut(&mut regs);
            if paging::copy_from_user(bytes, data, core::mem::size_of::<process::UserRegs>()).is_ok() {
                if process::set_process_regs(target_pid, &regs) {
                    0
                } else {
                    -3
                }
            } else {
                -14
            }
        }
        _ => -22, // -EINVAL
    }
}

/// [T-161, RFC-0025] Root efectivo; falla cerrado si no hay proceso actual.
fn llamador_es_root() -> bool {
    process::current_process().map(|p| p.euid == 0).unwrap_or(false)
}

/// [T-161, RFC-0025] mount(2) con el orden de Linux: primero se copian los
/// argumentos (EFAULT) y se mira la ruta (ENOENT); despues, sin root, EPERM
/// sin tocar nada (`may_mount`); con root, sin tipo EINVAL y un tipo que no
/// existe ENODEV (`get_fs_type`). [T-090] Monta de verdad el dispositivo
/// pedido: `montaje.rs`.
fn sys_mount(dev_name_ptr: usize, dir_name_ptr: usize, type_ptr: usize, flags: u64, data_ptr: usize) -> i32 {
    montaje::sys_mount(dev_name_ptr, dir_name_ptr, type_ptr, flags, data_ptr)
}

fn sys_umount2(target_ptr: usize, flags: i32) -> i32 {
    montaje::sys_umount2(target_ptr, flags)
}
