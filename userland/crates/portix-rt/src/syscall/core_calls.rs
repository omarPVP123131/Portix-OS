//! Envoltorios de las llamadas nativas de Portix y de las POSIX básicas, con sus tipos.
//!
//! Separado de `syscall.rs` sin cambios en el código (T-267).

use super::*;

pub fn sys_exit(code: i32) -> ! {
    unsafe { syscall!(SYS_EXIT, code as u64); }
    loop { unsafe { asm!("hlt", options(nostack)); } }
}

/// [T-048] Salida de TODO el grupo de procesos, como `exit()`/`_exit()` de Linux.
/// Es la salida correcta para un proceso recién creado con `fork()`: con
/// `sys_exit` sólo moría el hilo llamador y el resto del grupo quedaba vivo, de
/// modo que el padre podía no ver nunca la terminación que `waitpid` aguarda.
pub fn sys_exit_group(code: i32) -> ! {
    // [T-058] Por `int 0x80` con el número nativo (354): ya no cruza a la puerta de Linux.
    unsafe { syscall!(SYS_EXIT_GROUP, code as i64 as u64); }
    loop { unsafe { asm!("hlt", options(nostack)); } }
}

pub fn sys_write(fd: i32, buf: *const u8, len: usize) -> i64 {
    unsafe { syscall!(SYS_WRITE, fd as u64, buf as u64, len as u64) as i64 }
}

pub fn sys_read(fd: i32, buf: *mut u8, len: usize) -> i64 {
    unsafe { syscall!(SYS_READ, fd as u64, buf as u64, len as u64) as i64 }
}

/// Con O_CREAT el fichero sale 0666 menos la umask (como `fopen`).
pub fn sys_open(path: *const u8, flags: u32) -> i64 {
    sys_open_mode(path, flags, 0o666)
}

/// [T-189] open con el modo de creación explícito (menos la umask).
pub fn sys_open_mode(path: *const u8, flags: u32, mode: u32) -> i64 {
    unsafe { syscall!(SYS_OPEN, path as u64, flags as u64, mode as u64) as i64 }
}

pub fn sys_close(fd: i32) -> i64 {
    unsafe { syscall!(SYS_CLOSE, fd as u64) as i64 }
}

pub fn sys_getpid() -> u64 {
    unsafe { syscall!(SYS_GETPID) }
}

pub fn sys_yield() {
    unsafe { syscall!(SYS_YIELD); }
}

pub fn sys_sleep(ticks: u64) {
    unsafe { syscall!(SYS_SLEEP, ticks); }
}

pub fn sys_brk(addr: usize) -> i64 {
    unsafe { syscall!(SYS_BRK, addr as u64) as i64 }
}

// [CICLO 50 / T1b] mmap siempre viaja con los 6 argumentos de la ABI
// (fd=-1 y offset=0 para los anónimos): r8/r9 nunca quedan con basura.
pub fn sys_mmap(addr: usize, len: usize, prot: u32, flags: u32) -> i64 {
    unsafe { syscall!(SYS_MMAP, addr as u64, len as u64, prot as u64, flags as u64, (-1i64) as u64, 0u64) as i64 }
}

pub fn sys_mmap_file(addr: usize, len: usize, prot: u32, flags: u32, fd: i32) -> i64 {
    unsafe { syscall!(SYS_MMAP, addr as u64, len as u64, prot as u64, flags as u64, fd as i64 as u64, 0u64) as i64 }
}

/// mmap con offset de fichero (múltiplo de página), como usan los cargadores ELF.
pub fn sys_mmap_off(addr: usize, len: usize, prot: u32, flags: u32, fd: i32, offset: i64) -> i64 {
    unsafe { syscall!(SYS_MMAP, addr as u64, len as u64, prot as u64, flags as u64, fd as i64 as u64, offset as u64) as i64 }
}

pub fn sys_munmap(addr: usize, len: usize) -> i32 {
    unsafe { syscall!(SYS_MUNMAP, addr as u64, len as u64) as i32 }
}

pub fn sys_getdents(path: *const u8, buf: *mut u8, count: usize) -> i64 {
    unsafe { syscall!(SYS_GETDIRENTS, path as u64, buf as u64, count as u64) as i64 }
}

pub fn sys_execve(path: *const u8, argv: *const u8, envp: *const u8) -> i64 {
    unsafe { syscall!(SYS_EXECVE, path as u64, argv as u64, envp as u64) as i64 }
}

pub fn sys_dup2(oldfd: i32, newfd: i32) -> i64 {
    unsafe { syscall!(SYS_DUP2, oldfd as u64, newfd as u64) as i64 }
}

pub fn sys_dup(oldfd: i32) -> i64 {
    unsafe { syscall!(SYS_DUP, oldfd as u64) as i64 }
}

pub fn sys_uptime() -> u64 {
    unsafe { syscall!(SYS_UPTIME) }
}

pub fn sys_fork() -> i64 {
    unsafe { syscall!(SYS_FORK) as i64 }
}

pub fn sys_waitpid(pid: i32, status: *mut i32, options: i32) -> i64 {
    unsafe { syscall!(SYS_WAITPID, pid as u64, status as u64, options as u64) as i64 }
}

pub fn sys_lseek(fd: i32, offset: i64, whence: i32) -> i64 {
    unsafe { syscall!(SYS_LSEEK, fd as u64, offset as u64, whence as u64) as i64 }
}

pub fn sys_stat(path: *const u8, statbuf: *mut u8) -> i64 {
    unsafe { syscall!(SYS_STAT, path as u64, statbuf as u64) as i64 }
}

pub fn sys_fstat(fd: i32, statbuf: *mut u8) -> i64 {
    unsafe { syscall!(SYS_FSTAT, fd as u64, statbuf as u64) as i64 }
}

pub fn sys_kill(pid: i32, sig: i32) -> i64 {
    unsafe { syscall!(SYS_KILL, pid as u64, sig as u64) as i64 }
}

pub fn sys_getcwd(buf: *mut u8, size: usize) -> i64 {
    unsafe { syscall!(SYS_GETCWD, buf as u64, size as u64) as i64 }
}

pub fn sys_chdir(path: *const u8) -> i64 {
    unsafe { syscall!(SYS_CHDIR, path as u64) as i64 }
}

pub fn sys_unlink(path: *const u8) -> i64 {
    unsafe { syscall!(SYS_UNLINK, path as u64) as i64 }
}

pub fn sys_pipe(pipefd: *mut i32) -> i64 {
    unsafe { syscall!(SYS_PIPE, pipefd as u64) as i64 }
}

pub fn sys_time(tloc: *mut i64) -> i64 {
    unsafe { syscall!(SYS_TIME, tloc as u64) as i64 }
}

pub fn sys_mkdir(path: *const u8, mode: u32) -> i64 {
    unsafe { syscall!(SYS_MKDIR, path as u64, mode as u64) as i64 }
}

pub fn sys_socket(domain: i32, sock_type: i32, protocol: i32) -> i64 {
    unsafe { syscall!(SYS_SOCKET, domain as u64, sock_type as u64, protocol as u64) as i64 }
}

pub fn sys_bind(sockfd: i32, addr: *const u8, addrlen: u32) -> i64 {
    unsafe { syscall!(SYS_BIND, sockfd as u64, addr as u64, addrlen as u64) as i64 }
}

pub fn sys_sendto(sockfd: i32, buf: *const u8, len: usize, flags: i32, dest_addr: *const u8, addrlen: u32) -> i64 {
    unsafe { syscall!(SYS_SENDTO, sockfd as u64, buf as u64, len as u64, flags as u64, dest_addr as u64, addrlen as u64) as i64 }
}

pub fn sys_recvfrom(sockfd: i32, buf: *mut u8, len: usize, flags: i32, src_addr: *mut u8, addrlen: *mut u32) -> i64 {
    unsafe { syscall!(SYS_RECVFROM, sockfd as u64, buf as u64, len as u64, flags as u64, src_addr as u64, addrlen as u64) as i64 }
}

pub fn sys_init_module(image: *const u8, len: usize, params: *const u8) -> i64 {
    unsafe { syscall!(SYS_INIT_MODULE, image as u64, len as u64, params as u64) as i64 }
}

pub fn sys_delete_module(name: *const u8, flags: i32) -> i64 {
    unsafe { syscall!(SYS_DELETE_MODULE, name as u64, flags as u64) as i64 }
}

pub fn sys_query_module(buf: *mut u8, len: usize) -> i64 {
    unsafe { syscall!(SYS_QUERY_MODULE, buf as u64, len as u64) as i64 }
}

pub fn sys_mmap_device(phys: usize, size: usize) -> i64 {
    unsafe { syscall!(SYS_MMAP_DEVICE, phys as u64, size as u64) as i64 }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct MouseEvent {
    pub x: i32,
    pub y: i32,
    pub buttons: u8,
    pub scroll_delta: i32,
}

pub fn sys_get_mouse(ev: &mut MouseEvent) -> i64 {
    unsafe { syscall!(SYS_GET_MOUSE, ev as *mut MouseEvent as u64) as i64 }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FbInfo { pub phys: u64, pub width: u32, pub height: u32, pub bpp: u32, pub pitch: u32 }

/// Modo real del framebuffer lineal (SYS_FB_INFO). Devuelve 0 o -errno.
pub fn sys_fb_info(info: *mut FbInfo) -> i64 {
    unsafe { syscall!(SYS_FB_INFO, info as u64) as i64 }
}

pub fn sys_poll_key() -> i64 {
    unsafe { syscall!(SYS_POLL_KEY) as i64 }
}

/// [T-139] Concesión explícita de un dispositivo a UN proceso (`pid`, 0 = no
/// valido): kinds 0 ports / 1 mmio / 2 irq / 3 input (base = len = 0). Sólo
/// root; devuelve 0 o -errno.
pub fn sys_grant_device(pid: u64, kind: u32, base: u64, len: u64) -> i64 {
    unsafe { syscall!(SYS_GRANT_DEVICE, pid, kind as u64, base, len) as i64 }
}

/// [T-139] Retirada de una concesion exacta; devuelve cuantas quito (0 si no
/// habia) o -errno.
pub fn sys_revoke_device(pid: u64, kind: u32, base: u64, len: u64) -> i64 {
    unsafe { syscall!(SYS_REVOKE_DEVICE, pid, kind as u64, base, len) as i64 }
}

pub fn sys_fcntl(fd: i32, cmd: i32, arg: usize) -> i64 {
    unsafe { syscall!(SYS_FCNTL, fd as u64, cmd as u64, arg as u64) as i64 }
}

pub fn sys_getppid() -> u64 {
    unsafe { syscall!(SYS_GETPPID) as u64 }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UtsName {
    pub sysname: [u8; 65],
    pub nodename: [u8; 65],
    pub release: [u8; 65],
    pub version: [u8; 65],
    pub machine: [u8; 65],
    pub domainname: [u8; 65],
}

impl Default for UtsName {
    fn default() -> Self {
        Self {
            sysname: [0; 65],
            nodename: [0; 65],
            release: [0; 65],
            version: [0; 65],
            machine: [0; 65],
            domainname: [0; 65],
        }
    }
}

pub fn sys_uname(buf: *mut UtsName) -> i64 {
    unsafe { syscall!(SYS_UNAME, buf as u64) as i64 }
}

pub fn sys_ftruncate(fd: i32, length: i64) -> i64 {
    unsafe { syscall!(SYS_FTRUNCATE, fd as u64, length as u64) as i64 }
}

pub fn sys_truncate(path: *const u8, length: i64) -> i64 {
    unsafe { syscall!(SYS_TRUNCATE, path as u64, length as u64) as i64 }
}

pub fn sys_getuid() -> u64 {
    unsafe { syscall!(SYS_GETUID) as u64 }
}

pub fn sys_getgid() -> u64 {
    unsafe { syscall!(SYS_GETGID) as u64 }
}

pub fn sys_geteuid() -> u64 {
    unsafe { syscall!(SYS_GETEUID) as u64 }
}

pub fn sys_getegid() -> u64 {
    unsafe { syscall!(SYS_GETEGID) as u64 }
}

pub fn sys_rmdir(path: *const u8) -> i64 {
    unsafe { syscall!(SYS_RMDIR, path as u64) as i64 }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Timespec {
    pub tv_sec: i64,
    pub tv_nsec: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KernelMessage {
    pub src_pid: u64,
    pub dst_pid: u64,
    pub msg_type: u64,
    pub data: [u8; 40],
}

pub fn sys_send(dst_pid: u64, msg_type: u64, data: *const u8, data_len: u64) -> i64 {
    unsafe { syscall!(SYS_SEND, dst_pid, msg_type, data as u64, data_len) as i64 }
}

pub fn sys_recv(buf: *mut u8, len: usize, options: u32) -> i64 {
    unsafe { syscall!(SYS_RECV, buf as u64, len as u64, options as u64) as i64 }
}

/// [T-008] Aviso «tomé el control» al proxy del kernel tras mapear el MMIO
/// concedido: sin este acuse el supervisor no delega los doorbells en el
/// proceso llamador.
pub fn sys_net_driver_up() -> i64 {
    unsafe { syscall!(SYS_NET_DRIVER_UP) as i64 }
}

/// [T-145] Reemplazo en caliente del driver de red por el binario de `path`
/// (copia A/B): 0 si el relevo arrancó, negativo si no (ocupado, sin driver
/// vivo que relevar, sin permiso). El candidato avisa por separado.
pub fn sys_net_driver_replace(path: &str) -> i64 {
    // El kernel lee la ruta como C string (copy_cstr_from_user): el &str de
    // Rust no lleva terminador, asi que va en un buffer cerrado con NUL.
    let mut buf = [0u8; 64];
    let n = path.len().min(buf.len() - 1);
    buf[..n].copy_from_slice(&path.as_bytes()[..n]);
    unsafe { syscall!(SYS_NET_DRIVER_REPLACE, buf.as_ptr() as u64) as i64 }
}

pub fn sys_access(path: *const u8, mode: i32) -> i64 {
    unsafe { syscall!(SYS_ACCESS, path as u64, mode as u64) as i64 }
}

pub fn sys_rename(oldpath: *const u8, newpath: *const u8) -> i64 {
    unsafe { syscall!(SYS_RENAME, oldpath as u64, newpath as u64) as i64 }
}

pub fn sys_seteuid(euid: u32) -> i64 {
    unsafe { syscall!(SYS_SETEUID, euid as u64) as i64 }
}

pub fn sys_setegid(egid: u32) -> i64 {
    unsafe { syscall!(SYS_SETEGID, egid as u64) as i64 }
}

pub fn sys_pipe2(pipefd: *mut i32, flags: i32) -> i64 {
    unsafe { syscall!(SYS_PIPE2, pipefd as u64, flags as u64) as i64 }
}

pub fn sys_nanosleep(req: *const Timespec, rem: *mut Timespec) -> i64 {
    unsafe { syscall!(SYS_NANOSLEEP, req as u64, rem as u64) as i64 }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct PollFd {
    pub fd: i32,
    pub events: i16,
    pub revents: i16,
}

pub const POLLIN: i16   = 0x0001;
pub const POLLPRI: i16  = 0x0002;
pub const POLLOUT: i16  = 0x0004;
pub const POLLERR: i16  = 0x0008;
pub const POLLHUP: i16  = 0x0010;
pub const POLLNVAL: i16 = 0x0020;

pub const CLOCK_REALTIME: i32           = 0;
pub const CLOCK_MONOTONIC: i32          = 1;
pub const CLOCK_PROCESS_CPUTIME_ID: i32 = 2;
pub const CLOCK_THREAD_CPUTIME_ID: i32  = 3;
pub const CLOCK_MONOTONIC_RAW: i32      = 4;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Statvfs {
    pub f_bsize: u64,
    pub f_frsize: u64,
    pub f_blocks: u64,
    pub f_bfree: u64,
    pub f_bavail: u64,
    pub f_files: u64,
    pub f_ffree: u64,
    pub f_favail: u64,
    pub f_fsid: u64,
    pub f_flag: u64,
    pub f_namemax: u64,
}

pub fn sys_getpgrp() -> u64 {
    unsafe { syscall!(SYS_GETPGRP) }
}

pub fn sys_setpgid(pid: u64, pgid: u64) -> i64 {
    unsafe { syscall!(SYS_SETPGID, pid, pgid) as i64 }
}

pub fn sys_getpgid(pid: u64) -> i64 {
    unsafe { syscall!(SYS_GETPGID, pid) as i64 }
}

pub fn sys_setsid() -> i64 {
    unsafe { syscall!(SYS_SETSID) as i64 }
}

pub fn sys_getsid(pid: u64) -> i64 {
    unsafe { syscall!(SYS_GETSID, pid) as i64 }
}

pub fn sys_umask(mask: u32) -> u32 {
    unsafe { syscall!(SYS_UMASK, mask as u64) as u32 }
}

pub fn sys_poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32 {
    unsafe { syscall!(SYS_POLL, fds as u64, nfds as u64, timeout as u64) as i32 }
}

pub fn sys_clock_gettime(clk_id: i32, tp: *mut Timespec) -> i32 {
    unsafe { syscall!(SYS_CLOCK_GETTIME, clk_id as u64, tp as u64) as i32 }
}

pub fn sys_clock_getres(clk_id: i32, res: *mut Timespec) -> i32 {
    unsafe { syscall!(SYS_CLOCK_GETRES, clk_id as u64, res as u64) as i32 }
}

pub fn sys_statvfs(path: *const u8, buf: *mut Statvfs) -> i32 {
    unsafe { syscall!(SYS_STATVFS, path as u64, buf as u64) as i32 }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct SigAction {
    pub sa_handler: usize,
    pub sa_flags: u32,
    pub sa_mask: u64,
}

pub const SIG_DFL: usize = 0;
pub const SIG_IGN: usize = 1;

// Números canónicos de señal (IEEE Std 1003.1)
pub const SIGHUP: i32    = 1;
pub const SIGINT: i32    = 2;
pub const SIGQUIT: i32   = 3;
pub const SIGILL: i32    = 4;
pub const SIGTRAP: i32   = 5;
pub const SIGABRT: i32   = 6;
pub const SIGBUS: i32    = 7;
pub const SIGFPE: i32    = 8;
pub const SIGKILL: i32   = 9;
pub const SIGUSR1: i32   = 10;
pub const SIGSEGV: i32   = 11;
pub const SIGUSR2: i32   = 12;
pub const SIGPIPE: i32   = 13;
pub const SIGALRM: i32   = 14;
pub const SIGTERM: i32   = 15;
pub const SIGCHLD: i32   = 17;
pub const SIGCONT: i32   = 18;
pub const SIGSTOP: i32   = 19;

/// Dirección del trampolín de retorno de manejadores de señales.
/// El kernel coloca esta dirección como dirección de retorno del manejador:
/// al ejecutar `ret`, el programa salta aquí y el #PF resultante se traduce
/// en `rt_sigreturn`, restaurando el contexto interrumpido.
pub const SIGRETURN_TRAMPOLINE: usize = 0x0000_0000_7FF0_0000;

/// rt_sigreturn explícita: restaura el contexto guardado en `frame_ptr`.
/// El frame debe ser el apuntado por RSP dentro del manejador de señales.
#[inline]
pub fn sys_rt_sigreturn(frame_ptr: usize) -> i64 {
    unsafe { syscall!(SYS_RT_SIGRETURN, frame_ptr as u64) as i64 }
}

/// Devuelve el puntero al `SigFrame` del manejador en ejecución (RSP actual).
#[inline]
pub fn sigframe_ptr() -> usize {
    let rsp: usize;
    unsafe { core::arch::asm!("mov {}, rsp", out(reg) rsp, options(nomem, nostack, preserves_flags)); }
    rsp
}

pub const SIG_BLOCK: i32   = 0;
pub const SIG_UNBLOCK: i32 = 1;
pub const SIG_SETMASK: i32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Rlimit {
    pub rlim_cur: u64,
    pub rlim_max: u64,
}

pub const RLIMIT_CPU: i32    = 0;
pub const RLIMIT_FSIZE: i32  = 1;
pub const RLIMIT_DATA: i32   = 2;
pub const RLIMIT_STACK: i32  = 3;
pub const RLIMIT_CORE: i32   = 4;
pub const RLIMIT_NOFILE: i32 = 7;
pub const RLIMIT_AS: i32     = 9;

pub fn sys_sigaction(signum: i32, act: *const SigAction, oldact: *mut SigAction) -> i32 {
    unsafe { syscall!(SYS_SIGACTION, signum as u64, act as u64, oldact as u64) as i32 }
}

pub fn sys_sigprocmask(how: i32, set: *const u64, oldset: *mut u64) -> i32 {
    unsafe { syscall!(SYS_SIGPROCMASK, how as u64, set as u64, oldset as u64) as i32 }
}

pub fn sys_sigpending(set: *mut u64) -> i32 {
    unsafe { syscall!(SYS_SIGPENDING, set as u64) as i32 }
}

pub fn sys_getrlimit(resource: i32, rlim: *mut Rlimit) -> i32 {
    unsafe { syscall!(SYS_GETRLIMIT, resource as u64, rlim as u64) as i32 }
}

pub fn sys_setrlimit(resource: i32, rlim: *const Rlimit) -> i32 {
    unsafe { syscall!(SYS_SETRLIMIT, resource as u64, rlim as u64) as i32 }
}

pub fn sys_getpriority(which: i32, who: u64) -> i32 {
    unsafe { syscall!(SYS_GETPRIORITY, which as u64, who as u64) as i32 }
}

pub fn sys_setpriority(which: i32, who: u64, prio: i32) -> i32 {
    unsafe { syscall!(SYS_SETPRIORITY, which as u64, who as u64, prio as u64) as i32 }
}

pub fn sys_readlink(path: *const u8, buf: *mut u8, bufsiz: usize) -> i64 {
    unsafe { syscall!(SYS_READLINK, path as u64, buf as u64, bufsiz as u64) as i64 }
}

pub fn sys_symlink(target: *const u8, linkpath: *const u8) -> i32 {
    unsafe { syscall!(SYS_SYMLINK, target as u64, linkpath as u64) as i32 }
}

pub fn sys_lstat(path: *const u8, buf: *mut crate::fs::Stat) -> i64 {
    unsafe { syscall!(SYS_LSTAT, path as u64, buf as u64) as i64 }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Tms {
    pub tms_utime: i64,
    pub tms_stime: i64,
    pub tms_cutime: i64,
    pub tms_cstime: i64,
}

pub fn sys_times(buf: *mut Tms) -> i64 {
    unsafe { syscall!(SYS_TIMES, buf as u64) as i64 }
}

pub fn sys_getgroups(size: usize, list: *mut u32) -> i64 {
    unsafe { syscall!(SYS_GETGROUPS, size as u64, list as u64) as i64 }
}

pub fn sys_setgroups(size: usize, list: *const u32) -> i64 {
    unsafe { syscall!(SYS_SETGROUPS, size as u64, list as u64) as i64 }
}

pub fn sys_fsync(fd: i32) -> i64 {
    unsafe { syscall!(SYS_FSYNC, fd as u64) as i64 }
}

pub fn sys_fdatasync(fd: i32) -> i64 {
    unsafe { syscall!(SYS_FDATASYNC, fd as u64) as i64 }
}

pub fn sys_chmod(path: *const u8, mode: u32) -> i64 {
    unsafe { syscall!(SYS_CHMOD, path as u64, mode as u64) as i64 }
}

pub fn sys_fchmod(fd: i32, mode: u32) -> i64 {
    unsafe { syscall!(SYS_FCHMOD, fd as u64, mode as u64) as i64 }
}

pub fn sys_chown(path: *const u8, owner: u32, group: u32) -> i64 {
    unsafe { syscall!(SYS_CHOWN, path as u64, owner as u64, group as u64) as i64 }
}

pub fn sys_fchown(fd: i32, owner: u32, group: u32) -> i64 {
    unsafe { syscall!(SYS_FCHOWN, fd as u64, owner as u64, group as u64) as i64 }
}

pub fn sys_pause() -> i64 {
    unsafe { syscall!(SYS_PAUSE) as i64 }
}

pub fn sys_alarm(seconds: u32) -> u32 {
    unsafe { syscall!(SYS_ALARM, seconds as u64) as u32 }
}

pub fn sys_sched_yield() -> i64 {
    unsafe { syscall!(SYS_SCHED_YIELD) as i64 }
}

pub fn sys_getresuid(ruid: *mut u32, euid: *mut u32, suid: *mut u32) -> i64 {
    unsafe { syscall!(SYS_GETRESUID, ruid as u64, euid as u64, suid as u64) as i64 }
}

pub fn sys_setresuid(ruid: u32, euid: u32, suid: u32) -> i64 {
    unsafe { syscall!(SYS_SETRESUID, ruid as u64, euid as u64, suid as u64) as i64 }
}

pub fn sys_getresgid(rgid: *mut u32, egid: *mut u32, sgid: *mut u32) -> i64 {
    unsafe { syscall!(SYS_GETRESGID, rgid as u64, egid as u64, sgid as u64) as i64 }
}

pub fn sys_setresgid(rgid: u32, egid: u32, sgid: u32) -> i64 {
    unsafe { syscall!(SYS_SETRESGID, rgid as u64, egid as u64, sgid as u64) as i64 }
}

pub fn sys_link(oldpath: *const u8, newpath: *const u8) -> i64 {
    unsafe { syscall!(SYS_LINK, oldpath as u64, newpath as u64) as i64 }
}

pub fn sys_readv(fd: i32, iov: *mut IoVec, iovcnt: i32) -> i64 {
    unsafe { syscall!(SYS_READV, fd as u64, iov as u64, iovcnt as u64) as i64 }
}

pub fn sys_writev(fd: i32, iov: *const IoVec, iovcnt: i32) -> i64 {
    unsafe { syscall!(SYS_WRITEV, fd as u64, iov as u64, iovcnt as u64) as i64 }
}
