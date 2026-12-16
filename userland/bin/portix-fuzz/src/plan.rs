//! [T-225] Plan del fuzzer de estrés: generador pseudoaleatorio, argumentos y
//! tablas de llamadas permitidas en las dos ABI (nativa por `int 0x80`, Linux
//! por `syscall`).
//!
//! Este módulo no usa `asm` ni portix-rt: el binario lo usa como módulo y
//! `scripts/test_t225_fuzz.py` lo compila además en el anfitrión con
//! `rustc --test` para comprobar las garantías de abajo sin arrancar Portix.
//!
//! Garantías que el estrés necesita para que toda parada sea del núcleo:
//!
//! * Ningún valor generado cae en memoria propia del proceso (imagen, pila,
//!   vDSO o zona de mmap de portix-rt): `sanitize` lo sustituye. El núcleo sólo
//!   puede escribir en la región de estrés o en direcciones sin mapear.
//! * Ninguna llamada de la lista negra se genera al azar: ni las que matan o
//!   sustituyen el proceso (exit, execve, kill, fork...), ni las que cambian
//!   la memoria del proceso (eso es trabajo exclusivo del hilo desmapeador), ni
//!   las que tocan estado global del sistema (mount, reboot, hora, syslog...),
//!   ni las que bloquean sin plazo (pause, nanosleep, wait4, futex...).

/// Tamaño de página.
pub const PAGE: u64 = 4096;
/// Región de estrés: sólo el desmapeador la mapea, protege y desmapea.
pub const REGION_BASE: u64 = 0x4F00_0000_0000;
pub const REGION_PAGES: u64 = 64;
pub const REGION_LEN: u64 = REGION_PAGES * PAGE;

/// Memoria propia del proceso que ningún argumento puede señalar.
/// Imagen del binario (userland/linker.ld la carga en 0x2000_0000) y su brk.
const OWN_IMAGE: (u64, u64) = (0x2000_0000, 0x2800_0000);
/// Pila (USER_STACK_TOP = 0x7F00_0000_0000), argv/envp y vDSO (0x7F00_0020_0000).
const OWN_STACK_AND_VDSO: (u64, u64) = (0x7EF0_0000_0000, 0x7F10_0000_0000);
/// Inicio de la zona de mmap del núcleo (MMAP_BASE), por si portix-rt reserva algo.
const OWN_MMAP_AREA: (u64, u64) = (0x3000_0000_0000, 0x3001_0000_0000);
pub const PROTECTED_RANGES: [(u64, u64); 3] = [OWN_IMAGE, OWN_STACK_AND_VDSO, OWN_MMAP_AREA];

/// Punteros fuera de toda memoria válida: nulo, primera página, borde de la
/// región, techo del espacio de usuario, no canónicos y mitad del núcleo.
pub const INVALID_POINTERS: [u64; 12] = [
    0,
    1,
    0xFFF,
    0x1000,
    REGION_BASE - 8,
    0x7FFF_FFFF_F000,
    0x7FFF_FFFF_FFFF,
    0x8000_0000_0000,
    0xFFFF_8000_0000_0000,
    0xFFFF_FFFF_8000_0000,
    u64::MAX - 7,
    u64::MAX,
];

/// Longitudes en los bordes: cero, páginas, la región exacta y desbordes.
pub const EDGE_SIZES: [u64; 17] = [
    0,
    1,
    7,
    8,
    64,
    PAGE - 1,
    PAGE,
    PAGE + 1,
    65_536,
    1 << 20,
    REGION_LEN,
    REGION_LEN + 1,
    1 << 31,
    1 << 32,
    u32::MAX as u64,
    i64::MAX as u64,
    u64::MAX,
];

/// SplitMix64: un paso. Es el mismo en el binario, en la prueba del anfitrión
/// y en scripts/fuzz_syscalls.py, así que una semilla impresa reproduce la ronda.
pub fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Semilla de la ronda siguiente: `portix-fuzz --seed S` empieza por la ronda
/// de semilla S, así que cualquier semilla impresa reproduce su ronda.
pub fn next_round_seed(seed: u64) -> u64 {
    let mut state = seed;
    splitmix64(&mut state)
}

/// Semilla propia de cada hilo de una ronda (el desmapeador usa `u64::MAX`).
pub fn thread_seed(round_seed: u64, slot: u64) -> u64 {
    let mut state = round_seed ^ slot.wrapping_add(1).wrapping_mul(0xD1B5_4A32_D192_ED03);
    splitmix64(&mut state)
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        splitmix64(&mut self.0)
    }

    /// Entero en `0..n` (0 si `n` es 0).
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next_u64() % n }
    }

    fn pick(&mut self, values: &[u64]) -> u64 {
        values[self.below(values.len() as u64) as usize]
    }
}

/// Devuelve `value`, o el inicio de la región si cae en memoria propia.
pub fn sanitize(value: u64) -> u64 {
    if PROTECTED_RANGES.iter().any(|&(start, end)| value >= start && value < end) {
        REGION_BASE
    } else {
        value
    }
}

/// Puntero dentro de la región o justo detrás de su final, sesgado a los
/// bordes de página (donde un desmapeo a medias se nota antes).
pub fn region_pointer(rng: &mut Rng) -> u64 {
    let page = rng.below(REGION_PAGES + 1);
    let offset = match rng.below(5) {
        0 => 0,
        1 => PAGE - 1,
        2 => PAGE - 8,
        3 => PAGE - 16,
        _ => rng.below(PAGE),
    };
    REGION_BASE + page * PAGE + offset
}

/// Valor de cualquier clase: lo que recibe una llamada elegida al azar.
pub fn any_value(rng: &mut Rng) -> u64 {
    let value = match rng.below(8) {
        0 => 0,
        1 => rng.below(64),
        2 => region_pointer(rng),
        3 => rng.pick(&INVALID_POINTERS),
        4 => rng.pick(&EDGE_SIZES),
        5 => (-1 - rng.below(64) as i64) as u64,
        6 => rng.next_u64() & rng.next_u64(), // pocos bits: banderas
        _ => rng.next_u64(),
    };
    sanitize(value)
}

/// Clase de cada argumento de una llamada dirigida.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arg {
    Any,
    Fd,
    Ptr,
    Len,
    Zero,
    /// Operación de futex acotada: WAIT, WAKE y sus variantes PRIVATE.
    FutexOp,
    /// Puntero a un plazo corto que pone el hilo (la llamada nunca bloquea sin fin).
    Timeout,
}

pub fn value_for(kind: Arg, rng: &mut Rng) -> u64 {
    let value = match kind {
        Arg::Any => any_value(rng),
        Arg::Fd => match rng.below(10) {
            0..=6 => rng.below(32),
            7 => u64::MAX,                 // -1
            8 => (-100i64) as u64,         // AT_FDCWD
            _ => any_value(rng),
        },
        Arg::Ptr => match rng.below(10) {
            0..=6 => region_pointer(rng),
            7 | 8 => rng.pick(&INVALID_POINTERS),
            _ => any_value(rng),
        },
        Arg::Len => match rng.below(10) {
            0..=5 => rng.pick(&EDGE_SIZES),
            6..=8 => rng.below(2 * PAGE),
            _ => any_value(rng),
        },
        Arg::Zero | Arg::Timeout => 0,
        Arg::FutexOp => rng.pick(&[0, 1, 128, 129]),
    };
    sanitize(value)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Abi {
    /// Tabla nativa de Portix (`int 0x80`, kernel/src/syscall/numbers.rs).
    Native,
    /// Tabla Linux x86-64 (`syscall`), la que usan musl y glibc.
    Linux,
}

/// Llamada que toca memoria: el argumento `Ptr` apunta casi siempre a la región.
pub struct Targeted {
    pub abi: Abi,
    pub nr: u16,
    pub args: &'static [Arg],
}

const fn targeted(abi: Abi, nr: u16, args: &'static [Arg]) -> Targeted {
    Targeted { abi, nr, args }
}

use Arg::{Any, Fd, FutexOp, Len, Ptr, Timeout, Zero};

pub const TARGETED: &[Targeted] = &[
    // Linux
    targeted(Abi::Linux, 0, &[Fd, Ptr, Len]),                // read
    targeted(Abi::Linux, 1, &[Fd, Ptr, Len]),                // write
    targeted(Abi::Linux, 2, &[Ptr, Any, Any]),               // open
    targeted(Abi::Linux, 4, &[Ptr, Ptr]),                    // stat
    targeted(Abi::Linux, 5, &[Fd, Ptr]),                     // fstat
    targeted(Abi::Linux, 6, &[Ptr, Ptr]),                    // lstat
    targeted(Abi::Linux, 7, &[Ptr, Len, Zero]),              // poll, plazo 0
    targeted(Abi::Linux, 17, &[Fd, Ptr, Len, Any]),          // pread64
    targeted(Abi::Linux, 18, &[Fd, Ptr, Len, Any]),          // pwrite64
    targeted(Abi::Linux, 19, &[Fd, Ptr, Len]),               // readv
    targeted(Abi::Linux, 20, &[Fd, Ptr, Len]),               // writev
    targeted(Abi::Linux, 21, &[Ptr, Any]),                   // access
    targeted(Abi::Linux, 22, &[Ptr]),                        // pipe
    targeted(Abi::Linux, 27, &[Ptr, Len, Ptr]),              // mincore
    targeted(Abi::Linux, 53, &[Any, Any, Any, Ptr]),         // socketpair
    targeted(Abi::Linux, 55, &[Fd, Any, Any, Ptr, Ptr]),     // getsockopt
    targeted(Abi::Linux, 63, &[Ptr]),                        // uname
    targeted(Abi::Linux, 79, &[Ptr, Len]),                   // getcwd
    targeted(Abi::Linux, 89, &[Ptr, Ptr, Len]),              // readlink
    targeted(Abi::Linux, 96, &[Ptr, Ptr]),                   // gettimeofday
    targeted(Abi::Linux, 98, &[Any, Ptr]),                   // getrusage
    targeted(Abi::Linux, 99, &[Ptr]),                        // sysinfo
    targeted(Abi::Linux, 100, &[Ptr]),                       // times
    targeted(Abi::Linux, 127, &[Ptr, Len]),                  // rt_sigpending
    targeted(Abi::Linux, 202, &[Ptr, FutexOp, Any, Timeout]), // futex con plazo de 1 ms
    targeted(Abi::Linux, 204, &[Zero, Len, Ptr]),            // sched_getaffinity
    targeted(Abi::Linux, 217, &[Fd, Ptr, Len]),              // getdents64
    targeted(Abi::Linux, 228, &[Any, Ptr]),                  // clock_gettime
    targeted(Abi::Linux, 262, &[Fd, Ptr, Ptr, Any]),         // newfstatat
    targeted(Abi::Linux, 293, &[Ptr, Any]),                  // pipe2
    targeted(Abi::Linux, 318, &[Ptr, Len, Any]),             // getrandom
    targeted(Abi::Linux, 332, &[Fd, Ptr, Any, Any, Ptr]),    // statx
    // Nativas
    targeted(Abi::Native, 1, &[Fd, Ptr, Len]),               // WRITE
    targeted(Abi::Native, 5, &[Fd, Ptr, Len]),               // READ
    targeted(Abi::Native, 6, &[Ptr, Any]),                   // OPEN
    targeted(Abi::Native, 10, &[Ptr, Ptr, Len]),             // GETDIRENTS
    targeted(Abi::Native, 25, &[Ptr, Ptr]),                  // STAT
    targeted(Abi::Native, 26, &[Fd, Ptr]),                   // FSTAT
    targeted(Abi::Native, 28, &[Ptr, Len]),                  // GETCWD
    targeted(Abi::Native, 31, &[Ptr]),                       // PIPE
    targeted(Abi::Native, 51, &[Ptr]),                       // UNAME
    targeted(Abi::Native, 70, &[Any, Ptr]),                  // CLOCK_GETTIME
    targeted(Abi::Native, 72, &[Ptr, Ptr]),                  // STATVFS
    targeted(Abi::Native, 83, &[Ptr]),                       // TIMES
    targeted(Abi::Native, 100, &[Fd, Ptr, Len]),             // READV
    targeted(Abi::Native, 101, &[Fd, Ptr, Len]),             // WRITEV
    targeted(Abi::Native, 123, &[Ptr]),                      // SYSINFO
    targeted(Abi::Native, 124, &[Ptr, Len, Any]),            // GETRANDOM
    targeted(Abi::Native, 178, &[Ptr, Len, Ptr]),            // MINCORE
    targeted(Abi::Native, 353, &[Ptr]),                      // FB_INFO
];

/// Dirigidas que la lista negra prohíbe al azar pero que aquí van acotadas:
/// poll con plazo 0 y futex con plazo de 1 ms (Arg::Zero / Arg::Timeout).
/// Sólo la consultan las pruebas: la acotación la hacen las clases de TARGETED.
#[cfg(test)]
pub const BOUNDED_EXCEPTIONS: [(Abi, u16); 2] = [(Abi::Linux, 7), (Abi::Linux, 202)];

/// Última llamada de la tabla nativa (FB_INFO).
pub const NATIVE_LAST: u16 = 353;
/// Tabla Linux: 0..=335 y 424..=462 (el hueco 336..424 no existe en x86-64).
pub const LINUX_LOW_LAST: u16 = 335;
pub const LINUX_HIGH: (u16, u16) = (424, 462);

/// Nativas que nunca se generan al azar (números de kernel/src/syscall/numbers.rs).
pub const NATIVE_DENY: &[u16] = &[
    // Terminan, sustituyen o duplican el proceso.
    0, 11, 22, 316,                       // EXIT, EXECVE, FORK, EXECVEAT
    // Señales a otros procesos o manejadores a direcciones al azar.
    27, 73, 116, 167, 325, 334, 352, 93, 138, 241, 242, // KILL, SIGACTION, TGKILL, PIDFD_SEND_SIGNAL,
                                          // RT_SIGQUEUEINFO, RT_TGSIGQUEUEINFO, RT_SIGRETURN,
                                          // ALARM, SETITIMER, TIMER_CREATE, TIMER_SETTIME
    // Memoria del proceso: sólo la cambia el desmapeador.
    8, 9, 47, 104, 169, 179, 187, 231, 232, 256, 270, 285, // BRK, MMAP, MUNMAP, MPROTECT, MREMAP,
                                          // MADVISE, PROCESS_MADVISE, SHMAT, SHMDT,
                                          // PKEY_MPROTECT, USERFAULTFD, REMAP_FILE_PAGES
    // TLS, LDT, tid y estructuras que el núcleo escribe más tarde.
    277, 279, 252, 259, 327, 344,         // SET_THREAD_AREA, SET_TID_ADDRESS, SET_ROBUST_LIST,
                                          // RSEQ, ARCH_PRCTL, MODIFY_LDT
    111, 222, 221, 253, 165,              // PRCTL, SECCOMP, LANDLOCK_RESTRICT_SELF,
                                          // RESTART_SYSCALL, CLOSE_RANGE
    // Hardware, módulos y depuración.
    16, 17, 18, 19, 20, 21, 268, 269,     // REG_IRQ, BLOCK_READ, IOPORT, IOREAD, IOWRITE,
                                          // MMAP_DEVICE, IOPERM, IOPL
    38, 39, 40, 284, 254, 255, 347, 338,  // módulos, KEXEC_*, PTRACE, PROCESS_VM_WRITEV
    // Estado global del sistema.
    348, 349, 196, 331, 209, 210, 215, 216, 217, 319, // MOUNT, UMOUNT2, PIVOT_ROOT, CHROOT, FS*
    134, 265, 189, 201, 311, 312,         // SETHOSTNAME, SETDOMAINNAME, hora y ADJTIME*
    112, 163, 266, 267, 340, 343, 342, 218, 315, // SYNC, SYNCFS, SWAPON/OFF, ACCT, VHANGUP,
                                          // SYSLOG (puede apagar la consola), QUOTACTL*
    14, 15, 41, 42,                       // SEND/RECV (IPC a otros pid), GET_MOUSE, POLL_KEY
    149, 79, 108, 110, 199, 214, 249, 77, // PRLIMIT64, SETPRIORITY, SCHED_SET*, IOPRIO_SET,
                                          // SETRLIMIT (afectan a otros pid o al propio)
    313, 314,                             // MIGRATE_PAGES, MOVE_PAGES
    230, 234, 237, 271,                   // SHMGET, SEMGET, MSGGET, MQ_OPEN: sobreviven a la ronda
    // Bloquean sin plazo.
    4, 62, 150, 92, 23, 69, 170, 309, 310, 122, 173, 186, 208, // SLEEP, NANOSLEEP, CLOCK_NANOSLEEP,
                                          // PAUSE, WAITPID, POLL, PPOLL, SELECT, PSELECT6,
                                          // EPOLL_WAIT*, IO_PGETEVENTS
    37, 229, 335, 289, 290, 287, 239, 238, 235, 339, 274, // RECVFROM, RECVMSG, RECVMMSG, ACCEPT*,
                                          // CONNECT, MSGRCV, MSGSND, SEMOP, SEMTIMEDOP,
                                          // MQ_TIMEDRECEIVE
    323, 326, 119, 246, 328,              // RT_SIGSUSPEND, RT_SIGTIMEDWAIT, FUTEX, FUTEX_WAITV, FLOCK
];

/// Linux x86-64 que nunca se generan al azar (mismos criterios que la nativa).
pub const LINUX_DENY: &[u16] = &[
    // Terminan, sustituyen o duplican el proceso.
    60, 231, 59, 322, 56, 57, 58, 435,    // exit, exit_group, execve, execveat, clone, fork,
                                          // vfork, clone3
    // Señales.
    62, 200, 234, 129, 297, 424, 13, 15, 37, 38, 222, 223, // kill, tkill, tgkill,
                                          // rt_sigqueueinfo, rt_tgsigqueueinfo,
                                          // pidfd_send_signal, rt_sigaction, rt_sigreturn,
                                          // alarm, setitimer, timer_create, timer_settime
    // Memoria del proceso.
    9, 10, 11, 12, 25, 28, 29, 30, 67, 216, 323, 329, 440, 453, 462, 134, // mmap, mprotect, munmap,
                                          // brk, mremap, madvise, shmget, shmat, shmdt,
                                          // remap_file_pages, userfaultfd, pkey_mprotect,
                                          // process_madvise, map_shadow_stack, mseal, uselib
    // TLS, LDT, tid y estructuras que el núcleo escribe más tarde.
    158, 205, 154, 218, 273, 334, 157, 317, 446, 219, 436, 335, // arch_prctl, set_thread_area,
                                          // modify_ldt, set_tid_address, set_robust_list, rseq,
                                          // prctl, seccomp, landlock_restrict_self,
                                          // restart_syscall, close_range, uretprobe
    // Hardware, módulos y depuración.
    172, 173, 174, 175, 176, 313, 246, 320, 101, 311, 321, // iopl, ioperm, módulos, kexec,
                                          // ptrace, process_vm_writev, bpf
    // Estado global del sistema.
    165, 166, 155, 161, 428, 429, 430, 431, 432, 433, 442, // mount, umount2, pivot_root, chroot,
                                          // open_tree, move_mount, fs*, mount_setattr
    169, 170, 171, 164, 227, 159, 305,    // reboot, sethostname, setdomainname, hora, adjtime*
    162, 306, 167, 168, 163, 153, 103, 179, 443, // sync, syncfs, swapon/off, acct, vhangup,
                                          // syslog, quotactl*
    302, 160, 141, 142, 144, 203, 251, 314, // prlimit64, setrlimit, setpriority, sched_set*,
                                          // ioprio_set, sched_setattr
    256, 279,                             // migrate_pages, move_pages
    64, 68, 240,                          // semget, msgget, mq_open: sobreviven a la ronda
    // Bloquean sin plazo.
    34, 35, 230, 61, 247, 7, 271, 23, 270, 232, 281, 441, 208, 333, 215, // pause, nanosleep,
                                          // clock_nanosleep, wait4, waitid, poll, ppoll, select,
                                          // pselect6, epoll_wait*, io_getevents*, epoll_wait_old
    43, 288, 42, 45, 47, 299, 70, 69, 65, 220, 243, // accept*, connect, recvfrom, recvmsg,
                                          // recvmmsg, msgrcv, msgsnd, semop, semtimedop,
                                          // mq_timedreceive
    130, 128, 202, 449, 455, 73,          // rt_sigsuspend, rt_sigtimedwait, futex, futex_waitv,
                                          // futex_wait, flock
];

/// ¿Puede generarse `nr` al azar en `abi`?
pub fn is_allowed(abi: Abi, nr: u16) -> bool {
    match abi {
        Abi::Native => nr <= NATIVE_LAST && !NATIVE_DENY.contains(&nr),
        Abi::Linux => {
            let exists = nr <= LINUX_LOW_LAST || (LINUX_HIGH.0..=LINUX_HIGH.1).contains(&nr);
            exists && !LINUX_DENY.contains(&nr)
        }
    }
}

fn random_number(abi: Abi, rng: &mut Rng) -> u16 {
    loop {
        let nr = match abi {
            Abi::Native => rng.below(NATIVE_LAST as u64 + 1) as u16,
            Abi::Linux => {
                let low = LINUX_LOW_LAST as u64 + 1;
                let high = (LINUX_HIGH.1 - LINUX_HIGH.0) as u64 + 1;
                let index = rng.below(low + high);
                if index < low { index as u16 } else { LINUX_HIGH.0 + (index - low) as u16 }
            }
        };
        if is_allowed(abi, nr) {
            return nr;
        }
    }
}

/// Una llamada lista para ejecutar.
pub struct Call {
    pub abi: Abi,
    pub nr: u16,
    pub args: [u64; 6],
    /// Índice del argumento que el hilo sustituye por su plazo corto.
    pub timeout_arg: Option<usize>,
}

/// Siguiente llamada de un hilo de trabajo: 60 % dirigidas (punteros a la
/// región), 20 % nativas al azar y 20 % Linux al azar, con argumentos de
/// cualquier clase.
pub fn next_call(rng: &mut Rng) -> Call {
    let mut args = [0u64; 6];
    let choice = rng.below(10);
    if choice < 6 {
        let entry = &TARGETED[rng.below(TARGETED.len() as u64) as usize];
        let mut timeout_arg = None;
        for (index, &kind) in entry.args.iter().enumerate() {
            args[index] = value_for(kind, rng);
            if kind == Arg::Timeout {
                timeout_arg = Some(index);
            }
        }
        return Call { abi: entry.abi, nr: entry.nr, args, timeout_arg };
    }
    let abi = if choice < 8 { Abi::Native } else { Abi::Linux };
    let nr = random_number(abi, rng);
    for arg in args.iter_mut() {
        *arg = any_value(rng);
    }
    Call { abi, nr, args, timeout_arg: None }
}

/// Lo que hace el desmapeador con un tramo de la región.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RegionAction {
    /// mmap MAP_FIXED lectura/escritura y relleno con valores de `any_value`.
    MapAndFill,
    Unmap,
    /// mprotect a PROT_NONE (0), PROT_READ (1) o PROT_READ|PROT_WRITE (3).
    Protect(u64),
    /// madvise MADV_DONTNEED: la página vuelve a cero en el próximo acceso.
    DiscardPages,
    /// mremap MREMAP_MAYMOVE|MREMAP_FIXED a otro tramo de la región.
    MoveTo(u64),
}

pub struct RegionOp {
    pub abi: Abi,
    pub addr: u64,
    pub len: u64,
    pub action: RegionAction,
}

/// Siguiente operación del desmapeador: siempre un tramo de 1 a 8 páginas
/// dentro de la región, por cualquiera de las dos ABI.
pub fn next_region_op(rng: &mut Rng) -> RegionOp {
    let first = rng.below(REGION_PAGES);
    let pages = 1 + rng.below((REGION_PAGES - first).min(8));
    let abi = if rng.below(2) == 0 { Abi::Native } else { Abi::Linux };
    let action = match rng.below(8) {
        0..=2 => RegionAction::MapAndFill,
        3 | 4 => RegionAction::Unmap,
        5 => RegionAction::Protect(rng.pick(&[0, 1, 3])),
        6 => RegionAction::DiscardPages,
        _ => {
            let target = rng.below(REGION_PAGES - pages + 1);
            RegionAction::MoveTo(REGION_BASE + target * PAGE)
        }
    };
    RegionOp { abi, addr: REGION_BASE + first * PAGE, len: pages * PAGE, action }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAWS: usize = 200_000;

    fn in_protected(value: u64) -> bool {
        PROTECTED_RANGES.iter().any(|&(start, end)| value >= start && value < end)
    }

    #[test]
    fn splitmix64_matches_reference_vector() {
        // Primeras salidas de SplitMix64 con estado 0 (Vigna, splitmix64.c).
        let mut state = 0u64;
        assert_eq!(splitmix64(&mut state), 0xE220_A839_7B1D_CDAF);
        assert_eq!(splitmix64(&mut state), 0x6E78_9E6A_A1B9_65F4);
        assert_eq!(next_round_seed(0), 0xE220_A839_7B1D_CDAF);
    }

    #[test]
    fn generated_values_never_point_into_own_memory() {
        let mut rng = Rng::new(0x7225);
        for _ in 0..DRAWS {
            let call = next_call(&mut rng);
            for &arg in &call.args {
                assert!(!in_protected(arg), "argumento {:#x} en memoria propia", arg);
            }
        }
        for &(start, end) in &PROTECTED_RANGES {
            assert_eq!(sanitize(start), REGION_BASE);
            assert_eq!(sanitize(end - 1), REGION_BASE);
            assert_eq!(sanitize(end), end);
        }
    }

    #[test]
    fn random_calls_are_never_denied() {
        let mut rng = Rng::new(42);
        let mut seen_native = false;
        let mut seen_linux = false;
        for _ in 0..DRAWS {
            let call = next_call(&mut rng);
            let bounded = BOUNDED_EXCEPTIONS.contains(&(call.abi, call.nr));
            assert!(is_allowed(call.abi, call.nr) || bounded, "{:?} {} prohibida", call.abi, call.nr);
            seen_native |= call.abi == Abi::Native;
            seen_linux |= call.abi == Abi::Linux;
        }
        assert!(seen_native && seen_linux);
    }

    #[test]
    fn deadly_calls_are_denied_in_both_tables() {
        // exit, execve, fork, kill, sigaction, mmap, munmap, mprotect, brk, mount, nanosleep.
        for nr in [0u16, 11, 22, 27, 73, 9, 47, 104, 8, 348, 62] {
            assert!(!is_allowed(Abi::Native, nr), "nativa {} permitida", nr);
        }
        // exit, exit_group, execve, clone, fork, kill, rt_sigaction, mmap, munmap, mprotect,
        // brk, mount, reboot, nanosleep, wait4, futex, syslog.
        for nr in [60u16, 231, 59, 56, 57, 62, 13, 9, 11, 10, 12, 165, 169, 35, 61, 202, 103] {
            assert!(!is_allowed(Abi::Linux, nr), "linux {} permitida", nr);
        }
        assert!(!is_allowed(Abi::Native, NATIVE_LAST + 1));
        assert!(!is_allowed(Abi::Linux, 400));
        assert!(!is_allowed(Abi::Linux, LINUX_HIGH.1 + 1));
        assert!(is_allowed(Abi::Native, 1) && is_allowed(Abi::Linux, 0));
    }

    #[test]
    fn denylists_name_existing_numbers_once() {
        for (list, last) in [(NATIVE_DENY, NATIVE_LAST), (LINUX_DENY, LINUX_HIGH.1)] {
            for (i, nr) in list.iter().enumerate() {
                assert!(*nr <= last, "{} fuera de la tabla", nr);
                assert!(!list[i + 1..].contains(nr), "{} repetido en la lista negra", nr);
            }
        }
    }

    #[test]
    fn targeted_calls_are_allowed_or_bounded() {
        for entry in TARGETED {
            let bounded = BOUNDED_EXCEPTIONS.contains(&(entry.abi, entry.nr));
            assert!(is_allowed(entry.abi, entry.nr) || bounded, "{:?} {}", entry.abi, entry.nr);
            assert!(entry.args.len() <= 6);
            if bounded {
                assert!(entry.args.contains(&Arg::Zero) || entry.args.contains(&Arg::Timeout));
            }
        }
    }

    #[test]
    fn region_ops_stay_inside_the_region() {
        let mut rng = Rng::new(0xC0FFEE);
        let mut actions = [false; 5];
        for _ in 0..DRAWS {
            let op = next_region_op(&mut rng);
            assert!(op.addr >= REGION_BASE && op.addr + op.len <= REGION_BASE + REGION_LEN);
            assert!(op.len >= PAGE && op.len % PAGE == 0 && op.addr % PAGE == 0);
            let index = match op.action {
                RegionAction::MapAndFill => 0,
                RegionAction::Unmap => 1,
                RegionAction::Protect(prot) => { assert!([0, 1, 3].contains(&prot)); 2 }
                RegionAction::DiscardPages => 3,
                RegionAction::MoveTo(target) => {
                    assert!(target >= REGION_BASE && target + op.len <= REGION_BASE + REGION_LEN);
                    4
                }
            };
            actions[index] = true;
        }
        assert_eq!(actions, [true; 5]);
    }

    #[test]
    fn same_seed_gives_same_calls() {
        let (mut a, mut b) = (Rng::new(thread_seed(9, 3)), Rng::new(thread_seed(9, 3)));
        for _ in 0..1000 {
            let (x, y) = (next_call(&mut a), next_call(&mut b));
            assert_eq!((x.abi, x.nr, x.args), (y.abi, y.nr, y.args));
        }
        assert_ne!(thread_seed(9, 3), thread_seed(9, 4));
    }
}
