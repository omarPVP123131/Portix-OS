//! Llamadas al sistema por la puerta `syscall` con los números de Linux x86_64.
//!
//! Convención de Linux: número en RAX, argumentos en RDI, RSI, RDX, R10, R8 y R9; el
//! resultado (o `-errno`) en RAX. `syscall` destruye RCX y R11.

pub const READ: u64 = 0;
pub const WRITE: u64 = 1;
pub const OPEN: u64 = 2;
pub const CLOSE: u64 = 3;
pub const STAT: u64 = 4;
pub const MMAP: u64 = 9;
pub const MPROTECT: u64 = 10;
pub const MUNMAP: u64 = 11;
pub const BRK: u64 = 12;
pub const RT_SIGACTION: u64 = 13;
pub const RT_SIGRETURN: u64 = 15;
pub const PIPE: u64 = 22;
pub const SCHED_YIELD: u64 = 24;
pub const MADVISE: u64 = 28;
pub const NANOSLEEP: u64 = 35;
pub const GETPID: u64 = 39;
pub const CLONE: u64 = 56;
pub const FORK: u64 = 57;
pub const EXECVE: u64 = 59;
pub const EXIT: u64 = 60;
pub const WAIT4: u64 = 61;
pub const KILL: u64 = 62;
pub const UNAME: u64 = 63;
pub const UNLINK: u64 = 87;
pub const GETUID: u64 = 102;
pub const GETGID: u64 = 104;
pub const SETUID: u64 = 105;
pub const SETGID: u64 = 106;
pub const SETRESUID: u64 = 117;
pub const SETRESGID: u64 = 119;
pub const GETEUID: u64 = 107;
pub const GETEGID: u64 = 108;
pub const GETPPID: u64 = 110;
pub const GETTID: u64 = 186;
pub const FUTEX: u64 = 202;
pub const SCHED_SETAFFINITY: u64 = 203;
pub const CLOCK_GETTIME: u64 = 228;
pub const CLOCK_GETRES: u64 = 229;
pub const EXIT_GROUP: u64 = 231;
pub const GETRANDOM: u64 = 318;
pub const CLONE3: u64 = 435;

/// Llamada con seis argumentos.
///
/// # Safety
/// Los argumentos tienen que ser válidos para la llamada `n` (los punteros, a memoria del
/// proceso del tamaño que la llamada lee o escribe).
#[inline(always)]
pub unsafe fn call6(n: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64) -> i64 {
    let ret: i64;
    core::arch::asm!(
        "syscall",
        inlateout("rax") n as i64 => ret,
        in("rdi") a1, in("rsi") a2, in("rdx") a3, in("r10") a4, in("r8") a5, in("r9") a6,
        lateout("rcx") _, lateout("r11") _,
        options(nostack)
    );
    ret
}

/// Llamada con hasta tres argumentos.
///
/// # Safety
/// La de [`call6`].
#[inline(always)]
pub unsafe fn call(n: u64, a1: u64, a2: u64, a3: u64) -> i64 {
    call6(n, a1, a2, a3, 0, 0, 0)
}

/// Llamada sin argumentos que no toca memoria (getpid, getuid…).
#[inline(always)]
pub fn call0(n: u64) -> i64 {
    // SAFETY: sin argumentos no hay punteros que el núcleo pueda leer o escribir.
    unsafe { call6(n, 0, 0, 0, 0, 0, 0) }
}

pub fn write(fd: u64, buf: &[u8]) -> i64 {
    // SAFETY: `buf` es memoria del proceso de `buf.len()` bytes.
    unsafe { call(WRITE, fd, buf.as_ptr() as u64, buf.len() as u64) }
}

pub fn read(fd: u64, buf: &mut [u8]) -> i64 {
    // SAFETY: `buf` es memoria del proceso de `buf.len()` bytes que el núcleo puede escribir.
    unsafe { call(READ, fd, buf.as_mut_ptr() as u64, buf.len() as u64) }
}

/// `open` de una ruta terminada en 0.
pub fn open(path: &[u8], flags: u64) -> i64 {
    assert!(path.last() == Some(&0), "ruta sin 0 final");
    // SAFETY: `path` es una cadena terminada en 0 (comprobado arriba).
    unsafe { call(OPEN, path.as_ptr() as u64, flags, 0) }
}

pub fn close(fd: u64) -> i64 {
    // SAFETY: close no toca memoria del proceso.
    unsafe { call(CLOSE, fd, 0, 0) }
}

pub fn fork() -> i64 {
    call0(FORK)
}

/// `pipe` en `fds` (lectura, escritura); 0 o `-errno`.
pub fn pipe(fds: &mut [i32; 2]) -> i64 {
    // SAFETY: `fds` es memoria del proceso de dos `int`.
    unsafe { call(PIPE, fds.as_mut_ptr() as u64, 0, 0) }
}

pub fn sched_yield() -> i64 {
    call0(SCHED_YIELD)
}

/// Fija el proceso (o hilo) que llama a la CPU `cpu` y cede la CPU para que se mueva ya.
pub fn pin_to_cpu(cpu: u32) {
    let mask = 1u64 << cpu;
    // SAFETY: `mask` es una máscara de 8 bytes del proceso que el núcleo sólo lee.
    unsafe { call(SCHED_SETAFFINITY, 0, 8, &mask as *const u64 as u64) };
    sched_yield();
}

/// `wait4` con el estado y, si se pide, el uso de recursos (`struct rusage`, 144 bytes).
pub fn wait4(pid: i64, status: &mut i32, options: u64, rusage: Option<&mut [u64; 18]>) -> i64 {
    let ru = rusage.map_or(0, |r| r.as_mut_ptr() as u64);
    // SAFETY: `status` y `ru` (si no es 0) son memoria del proceso del tamaño que escribe wait4.
    unsafe { call6(WAIT4, pid as u64, status as *mut i32 as u64, options, ru, 0, 0) }
}

/// `execve(path, argv, envp)`; sólo vuelve si falla.
///
/// # Safety
/// `path` y cada `argv[i]` son cadenas terminadas en 0; `argv` y `envp` terminan en NULL.
pub unsafe fn execve(path: *const u8, argv: *const *const u8, envp: *const *const u8) -> i64 {
    call(EXECVE, path as u64, argv as u64, envp as u64)
}

pub fn exit(code: i32) -> ! {
    call0_noreturn(EXIT, code)
}

pub fn exit_group(code: i32) -> ! {
    call0_noreturn(EXIT_GROUP, code)
}

fn call0_noreturn(n: u64, code: i32) -> ! {
    // SAFETY: exit/exit_group no vuelven ni tocan memoria del proceso.
    unsafe {
        core::arch::asm!("syscall", in("rax") n, in("rdi") code as i64 as u64, options(noreturn, nostack));
    }
}

/// `clock_gettime(clock)` en (segundos, nanosegundos); `Err(-errno)` si falla.
pub fn clock_gettime(clock: u64) -> Result<(i64, i64), i64> {
    let mut ts = [0i64; 2];
    // SAFETY: `ts` es un `struct timespec` del proceso.
    let r = unsafe { call(CLOCK_GETTIME, clock, ts.as_mut_ptr() as u64, 0) };
    if r < 0 { Err(r) } else { Ok((ts[0], ts[1])) }
}

/// Estado de salida de `wait4` (bits 8-15) si el hijo terminó con `exit`.
pub fn exit_status(status: i32) -> Option<i32> {
    if status & 0x7f == 0 { Some((status >> 8) & 0xff) } else { None }
}
