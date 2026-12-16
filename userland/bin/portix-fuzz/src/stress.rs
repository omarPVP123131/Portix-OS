//! [T-225] Modo de estrés de portix-fuzz (RFC-0006, punto 6).
//!
//! `portix-fuzz --seed S --secs T [--threads K] [--round-secs R] [--rounds N]`
//!
//! El trabajo va por rondas de R segundos. Cada ronda corre en un hijo nuevo
//! (`fork`): K hilos (`clone` con CLONE_VM|CLONE_THREAD) hacen llamadas al
//! sistema al azar por las dos ABI con punteros a una región compartida, y un
//! hilo más la mapea, protege, mueve y desmapea sin parar. A los R segundos el
//! hilo principal del hijo para a los hilos, deja el recuento de llamadas en
//! `/tmp/portix-fuzz-<pid>.calls` (el padre lo lee y lo borra) y termina el
//! grupo con `exit_group`, que también se lleva a los hilos bloqueados.
//!
//! El padre espera al hijo con un plazo y clasifica el final:
//!
//! * salida 0 dentro del plazo — ronda limpia;
//! * muerte por señal o código distinto de 0 — parada (el plan garantiza que el
//!   hijo nunca toca memoria que el núcleo pueda quitarle, ver plan.rs);
//! * no termina en el plazo — SIGKILL y parada «no-termina»; si ni así se
//!   recoge, parada «inmortal» y el estrés acaba.
//!
//! Cada ronda imprime su semilla ANTES de empezar, así que si el núcleo entra
//! en pánico o se cuelga, la última línea `[PORTIX-FUZZ-RONDA]` del serie dice
//! qué semilla lo reproduce (`portix-fuzz --seed <semilla> --rounds 1`). Con
//! varias CPU el orden entre hilos no se repite exactamente: la semilla fija
//! las llamadas y los argumentos, no el entrelazado.

use core::arch::asm;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use portix_rt::println;
use portix_rt::syscall::{
    sys_chdir, sys_close, sys_exit_group, sys_fork, sys_getpid, sys_kill, sys_nanosleep, sys_open,
    sys_read, sys_unlink, sys_uptime, sys_waitpid, sys_write, Timespec, SIGKILL,
};

use crate::plan::{self, Abi, RegionAction, Rng, PAGE, REGION_BASE, REGION_LEN};

pub const MAX_WORKERS: u64 = 8;
const STACK_SIZE: usize = 65_536;
/// Ranura 0: desmapeador; 1..=MAX_WORKERS: hilos de llamadas.
const SLOTS: usize = MAX_WORKERS as usize + 1;
/// Tabla de descriptores de un proceso (MAX_FDS del núcleo). Las llamadas al
/// azar la recorren entera, así que el hijo no puede guardar un descriptor
/// para el padre: cuenta sus llamadas en un fichero al acabar la ronda.
const MAX_FDS: i32 = 32;
const REPORT_PREFIX: &[u8] = b"/tmp/portix-fuzz-";
const REPORT_SUFFIX: &[u8] = b".calls";
const TICKS_PER_SECOND: u64 = 100; // PIT_HZ
/// Margen sobre la duración de la ronda antes de dar al hijo por colgado.
const EXIT_GRACE_TICKS: u64 = 10 * TICKS_PER_SECOND;
const KILL_GRACE_TICKS: u64 = 10 * TICKS_PER_SECOND;
const WNOHANG: i32 = 1;

// Números de las llamadas que usa el propio estrés.
const LINUX_OPEN: u64 = 2;
const LINUX_EXIT_THREAD: u64 = 60;
const LINUX_RT_SIGACTION: u64 = 13;
const O_WRONLY_CREAT_TRUNC: u64 = 0o1 | 0o100 | 0o1000;
const NATIVE_MMAP: u64 = 9;
const NATIVE_MUNMAP: u64 = 47;
const NATIVE_MPROTECT: u64 = 104;
const NATIVE_MREMAP: u64 = 169;
const NATIVE_MADVISE: u64 = 179;
const LINUX_MMAP: u64 = 9;
const LINUX_MPROTECT: u64 = 10;
const LINUX_MUNMAP: u64 = 11;
const LINUX_MREMAP: u64 = 25;
const LINUX_MADVISE: u64 = 28;
const PROT_READ_WRITE: u64 = 3;
const MAP_PRIVATE_ANONYMOUS_FIXED: u64 = 0x02 | 0x20 | 0x10;
const MREMAP_MAYMOVE_FIXED: u64 = 1 | 2;
const MADV_DONTNEED: u64 = 4;
/// CLONE_VM|FS|FILES|SIGHAND|THREAD|SYSVSEM|CHILD_CLEARTID, como test_posix.
const THREAD_CLONE_FLAGS: u64 = 0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000 | 0x200000;

#[repr(C, align(16))]
struct ThreadStacks([[u8; STACK_SIZE]; SLOTS]);

static mut STACKS: ThreadStacks = ThreadStacks([[0; STACK_SIZE]; SLOTS]);
static THREAD_TIDS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
static ROUND_SEED: AtomicU64 = AtomicU64::new(0);
static NEXT_WORKER_SLOT: AtomicU64 = AtomicU64::new(1);
static ROUND_CALLS: AtomicU64 = AtomicU64::new(0);
/// Fin de la ronda: los hilos que no estén bloqueados salen solos.
static ROUND_OVER: AtomicBool = AtomicBool::new(false);

pub struct StressOptions {
    pub seed: u64,
    pub secs: u64,
    pub workers: u64,
    pub round_secs: u64,
    /// 0 = sin límite de rondas (sólo cuenta `secs`).
    pub rounds: u64,
}

/// Motivo de una parada; se imprime como `tipo=...`.
#[derive(Clone, Copy)]
enum StopKind {
    Signal(i32),
    ExitCode(i32),
    NoExit,
    Unkillable,
    ForkFailed(i64),
    WaitFailed(i64),
}

impl core::fmt::Display for StopKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            StopKind::Signal(sig) => write!(f, "senal-{}", sig),
            StopKind::ExitCode(code) => write!(f, "salida-{}", code),
            StopKind::NoExit => write!(f, "no-termina"),
            StopKind::Unkillable => write!(f, "inmortal"),
            StopKind::ForkFailed(err) => write!(f, "fork{}", err),
            StopKind::WaitFailed(err) => write!(f, "waitpid{}", err),
        }
    }
}

impl StopKind {
    /// Tras estas el estrés no puede seguir con garantías.
    fn is_fatal(self) -> bool {
        matches!(self, StopKind::Unkillable | StopKind::ForkFailed(_))
    }
}

struct RoundResult {
    calls: u64,
    stop: Option<StopKind>,
}

/// Ejecuta el estrés completo; devuelve el código de salida del programa.
pub fn run(options: &StressOptions) -> i32 {
    println!(
        "[PORTIX-FUZZ-ESTRES] semilla={:#018x} segundos={} hilos={} ronda={}s rondas={}",
        options.seed, options.secs, options.workers, options.round_secs, options.rounds
    );
    let start = sys_uptime();
    let deadline = start + options.secs * TICKS_PER_SECOND;
    let mut seed = options.seed;
    let mut round = 0u64;
    let mut total_calls = 0u64;
    let mut stops = 0u64;
    loop {
        let out_of_rounds = options.rounds != 0 && round >= options.rounds;
        let out_of_time = options.rounds == 0 && round > 0 && sys_uptime() >= deadline;
        if out_of_rounds || out_of_time {
            break;
        }
        println!(
            "[PORTIX-FUZZ-RONDA] n={} semilla={:#018x} t={}s llamadas={}",
            round, seed, (sys_uptime() - start) / TICKS_PER_SECOND, total_calls
        );
        let result = run_one_round(seed, options);
        total_calls += result.calls;
        if let Some(kind) = result.stop {
            stops += 1;
            println!(
                "[PORTIX-FUZZ-PARADA] tipo={} ronda={} semilla={:#018x} reproducir: portix-fuzz --seed {:#x} --rounds 1 --round-secs {} --threads {}",
                kind, round, seed, seed, options.round_secs, options.workers
            );
            if kind.is_fatal() {
                break;
            }
        }
        seed = plan::next_round_seed(seed);
        round += 1;
    }
    let elapsed = (sys_uptime() - start) / TICKS_PER_SECOND;
    if stops == 0 {
        println!(
            "[PORTIX-FUZZ-ESTRES-PASS] {} rondas, {} llamadas en {} s sin paradas (semilla {:#018x})",
            round, total_calls, elapsed, options.seed
        );
        0
    } else {
        println!(
            "[PORTIX-FUZZ-ESTRES-FAIL] {} paradas en {} rondas, {} llamadas en {} s (semilla {:#018x})",
            stops, round, total_calls, elapsed, options.seed
        );
        1
    }
}

fn run_one_round(seed: u64, options: &StressOptions) -> RoundResult {
    let pid = sys_fork();
    if pid == 0 {
        run_round_child(seed, options.workers, options.round_secs * TICKS_PER_SECOND);
    }
    if pid < 0 {
        return RoundResult { calls: 0, stop: Some(StopKind::ForkFailed(pid)) };
    }
    let pid = pid as i32;
    let budget = options.round_secs * TICKS_PER_SECOND + EXIT_GRACE_TICKS;
    let stop = match wait_child(pid, budget) {
        Some(Ok(status)) => classify_status(status),
        Some(Err(err)) => Some(StopKind::WaitFailed(err)),
        None => {
            let _ = sys_kill(pid, SIGKILL);
            match wait_child(pid, KILL_GRACE_TICKS) {
                Some(_) => Some(StopKind::NoExit),
                None => Some(StopKind::Unkillable),
            }
        }
    };
    RoundResult { calls: take_report(pid as u64), stop }
}

/// Espera a `pid` hasta `ticks`: `Some(Ok(estado))`, `Some(Err(errno))` o
/// `None` si sigue vivo.
fn wait_child(pid: i32, ticks: u64) -> Option<Result<i32, i64>> {
    let deadline = sys_uptime() + ticks;
    let pause = Timespec { tv_sec: 0, tv_nsec: 20_000_000 };
    loop {
        let mut status = 0i32;
        let reaped = sys_waitpid(pid, &mut status, WNOHANG);
        if reaped == pid as i64 {
            return Some(Ok(status));
        }
        if reaped < 0 {
            return Some(Err(reaped));
        }
        if sys_uptime() >= deadline {
            return None;
        }
        let _ = sys_nanosleep(&pause, core::ptr::null_mut());
    }
}

/// Estado POSIX de `waitpid`: señal en los 7 bits bajos o código en el byte 1.
fn classify_status(status: i32) -> Option<StopKind> {
    let signal = status & 0x7f;
    if signal != 0 {
        return Some(StopKind::Signal(signal));
    }
    let code = (status >> 8) & 0xff;
    if code != 0 { Some(StopKind::ExitCode(code)) } else { None }
}

/// `/tmp/portix-fuzz-<pid>.calls` terminado en NUL.
fn report_path(pid: u64) -> [u8; 48] {
    let mut path = [0u8; 48];
    let mut digits = [0u8; 20];
    let mut count = 0;
    let mut rest = pid;
    loop {
        digits[count] = b'0' + (rest % 10) as u8;
        count += 1;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    let mut len = 0;
    for &byte in REPORT_PREFIX.iter().chain(digits[..count].iter().rev()).chain(REPORT_SUFFIX) {
        path[len] = byte;
        len += 1;
    }
    path
}

/// Llamadas que contó el hijo `pid` (0 si no llegó a escribirlas); borra el fichero.
fn take_report(pid: u64) -> u64 {
    let path = report_path(pid);
    let fd = sys_open(path.as_ptr(), 0);
    if fd < 0 {
        return 0;
    }
    let mut bytes = [0u8; 8];
    let read = sys_read(fd as i32, bytes.as_mut_ptr(), bytes.len());
    let _ = sys_close(fd as i32);
    let _ = sys_unlink(path.as_ptr());
    if read == bytes.len() as i64 { u64::from_le_bytes(bytes) } else { 0 }
}

/// Final de la ronda en el hijo: para los hilos, libera la tabla de
/// descriptores y deja el recuento para el padre.
fn write_report() {
    ROUND_OVER.store(true, Ordering::SeqCst);
    let settle = Timespec { tv_sec: 0, tv_nsec: 50_000_000 };
    let _ = sys_nanosleep(&settle, core::ptr::null_mut());
    for fd in 0..MAX_FDS {
        let _ = sys_close(fd);
    }
    let path = report_path(sys_getpid() as u64);
    let args = [path.as_ptr() as u64, O_WRONLY_CREAT_TRUNC, 0o600, 0, 0, 0];
    // SAFETY: open sólo lee la ruta, que vive en esta pila durante la llamada.
    let fd = unsafe { raw_syscall(Abi::Linux, LINUX_OPEN, args) } as i64;
    if fd >= 0 {
        let calls = ROUND_CALLS.load(Ordering::SeqCst).to_le_bytes();
        let _ = sys_write(fd as i32, calls.as_ptr(), calls.len());
        let _ = sys_close(fd as i32);
    }
}

/// Cuerpo del hijo de una ronda. Nunca vuelve.
fn run_round_child(seed: u64, workers: u64, round_ticks: u64) -> ! {
    // Sin stdin/stdout/stderr: ninguna llamada al azar puede leer o escribir en
    // la consola serie, y el hijo no imprime nada (los hilos comparten su TLS).
    for fd in 0..3 {
        let _ = sys_close(fd);
    }
    ignore_non_fatal_signals();
    let _ = sys_chdir(b"/tmp\0".as_ptr());
    ROUND_SEED.store(seed, Ordering::SeqCst);
    ROUND_CALLS.store(0, Ordering::SeqCst);
    ROUND_OVER.store(false, Ordering::SeqCst);
    NEXT_WORKER_SLOT.store(1, Ordering::SeqCst);
    let mut rng = Rng::new(seed);
    map_and_fill(Abi::Linux, REGION_BASE, REGION_LEN, &mut rng);
    spawn_thread(0, unmapper_main);
    for slot in 1..=workers.min(MAX_WORKERS) as usize {
        spawn_thread(slot, worker_main);
    }
    let end = sys_uptime() + round_ticks;
    let pause = Timespec { tv_sec: 0, tv_nsec: 10_000_000 };
    while sys_uptime() < end {
        let _ = sys_nanosleep(&pause, core::ptr::null_mut());
    }
    write_report();
    sys_exit_group(0)
}

/// SIG_IGN en todas las señales que por defecto matan sin ser un fallo de
/// memoria (SIGPIPE, SIGIO, SIGALRM, SIGTTOU...). SIGILL, SIGTRAP, SIGABRT,
/// SIGBUS, SIGFPE, SIGSEGV, SIGKILL y SIGSTOP conservan su acción: si llegan,
/// son parada.
fn ignore_non_fatal_signals() {
    #[repr(C)]
    struct KernelSigaction {
        handler: u64,
        flags: u64,
        restorer: u64,
        mask: u64,
    }
    const SIG_IGN: u64 = 1;
    const KEEP_DEFAULT: [u64; 8] = [4, 5, 6, 7, 8, 9, 11, 19];
    let action = KernelSigaction { handler: SIG_IGN, flags: 0, restorer: 0, mask: 0 };
    for signal in 1..=31u64 {
        if KEEP_DEFAULT.contains(&signal) {
            continue;
        }
        let args = [signal, &action as *const KernelSigaction as u64, 0, 8, 0, 0];
        // SAFETY: rt_sigaction sólo lee `action`, que vive en esta pila hasta
        // que la llamada vuelve; el puntero de la acción anterior es nulo.
        let _ = unsafe { raw_syscall(Abi::Linux, LINUX_RT_SIGACTION, args) };
    }
}

/// Llamada al sistema cruda por la ABI elegida.
///
/// # Safety
/// El núcleo puede escribir en cualquier dirección que vaya en `args`: quien
/// llama garantiza que ninguna apunta a memoria del proceso que importe (las
/// de plan.rs pasan por `plan::sanitize`).
#[inline(always)]
unsafe fn raw_syscall(abi: Abi, nr: u64, args: [u64; 6]) -> u64 {
    let ret: u64;
    match abi {
        // SAFETY: lo garantiza quien llama (ver arriba); int 0x80 conserva
        // todos los registros salvo rax, y rcx/r11 se declaran destruidos.
        Abi::Native => unsafe {
            asm!("int 0x80",
                 inlateout("rax") nr => ret,
                 in("rdi") args[0], in("rsi") args[1], in("rdx") args[2],
                 in("r10") args[3], in("r8") args[4], in("r9") args[5],
                 lateout("rcx") _, lateout("r11") _, options(nostack));
        },
        // SAFETY: igual; `syscall` destruye rcx y r11.
        Abi::Linux => unsafe {
            asm!("syscall",
                 inlateout("rax") nr => ret,
                 in("rdi") args[0], in("rsi") args[1], in("rdx") args[2],
                 in("r10") args[3], in("r8") args[4], in("r9") args[5],
                 lateout("rcx") _, lateout("r11") _, options(nostack));
        },
    }
    ret
}

/// Crea un hilo en la ranura `slot` que empieza en `entry` con su propia pila.
fn spawn_thread(slot: usize, entry: extern "C" fn() -> !) {
    THREAD_TIDS[slot].store(1, Ordering::SeqCst);
    // SAFETY: sólo se calcula la dirección final de la pila de la ranura, sin
    // crear referencias a `STACKS`; cada ranura la usa un único hilo.
    let stack_top = unsafe { (core::ptr::addr_of_mut!(STACKS) as *mut u8).add((slot + 1) * STACK_SIZE) } as u64;
    let tid_slot = THREAD_TIDS[slot].as_ptr() as u64;
    let _tid: i64;
    // SAFETY: clone(2) de Linux como en test_posix: el hijo vuelve con rax=0 en
    // la pila nueva (alineada a 16) y salta a `entry`, que nunca vuelve; `entry`
    // viaja en r12, que el núcleo conserva (rcx y r11 no). El padre sigue con
    // el tid en rax.
    unsafe {
        asm!("syscall",
             "test rax, rax",
             "jnz 2f",
             "call r12",
             "ud2",
             "2:",
             inlateout("rax") 56i64 => _tid,
             in("rdi") THREAD_CLONE_FLAGS, in("rsi") stack_top, in("rdx") 0u64,
             in("r10") tid_slot, in("r8") 0u64, in("r12") entry as usize as u64,
             lateout("rcx") _, lateout("r11") _);
    }
}

/// Hilo de llamadas: llamadas del plan sin fin hasta el `exit_group` de la ronda.
extern "C" fn worker_main() -> ! {
    let slot = NEXT_WORKER_SLOT.fetch_add(1, Ordering::SeqCst);
    let mut rng = Rng::new(plan::thread_seed(ROUND_SEED.load(Ordering::SeqCst), slot));
    let short_timeout = Timespec { tv_sec: 0, tv_nsec: 1_000_000 };
    while !ROUND_OVER.load(Ordering::Relaxed) {
        let mut call = plan::next_call(&mut rng);
        if let Some(index) = call.timeout_arg {
            call.args[index] = &short_timeout as *const Timespec as u64;
        }
        // SAFETY: los argumentos salen de plan::next_call (todos pasan por
        // plan::sanitize: región de estrés o direcciones sin mapear); el plazo
        // corto sólo lo lee el núcleo.
        let _ = unsafe { raw_syscall(call.abi, call.nr as u64, call.args) };
        ROUND_CALLS.fetch_add(1, Ordering::Relaxed);
    }
    exit_thread()
}

/// exit(2) de Linux: termina sólo el hilo que llama.
fn exit_thread() -> ! {
    // SAFETY: el hilo no vuelve a usar su pila; el núcleo pone a 0 su tid
    // (CLONE_CHILD_CLEARTID) y retira la ranura.
    unsafe { asm!("syscall", in("rax") LINUX_EXIT_THREAD, in("rdi") 0u64, options(noreturn)) }
}

/// Hilo desmapeador: único dueño de los mapeos de la región.
extern "C" fn unmapper_main() -> ! {
    let mut rng = Rng::new(plan::thread_seed(ROUND_SEED.load(Ordering::SeqCst), u64::MAX));
    while !ROUND_OVER.load(Ordering::Relaxed) {
        let op = plan::next_region_op(&mut rng);
        let (native, linux, args) = match op.action {
            RegionAction::MapAndFill => {
                map_and_fill(op.abi, op.addr, op.len, &mut rng);
                ROUND_CALLS.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            RegionAction::Unmap => (NATIVE_MUNMAP, LINUX_MUNMAP, [op.addr, op.len, 0, 0, 0, 0]),
            RegionAction::Protect(prot) => (NATIVE_MPROTECT, LINUX_MPROTECT, [op.addr, op.len, prot, 0, 0, 0]),
            RegionAction::DiscardPages => (NATIVE_MADVISE, LINUX_MADVISE, [op.addr, op.len, MADV_DONTNEED, 0, 0, 0]),
            RegionAction::MoveTo(target) => {
                (NATIVE_MREMAP, LINUX_MREMAP, [op.addr, op.len, op.len, MREMAP_MAYMOVE_FIXED, target, 0])
            }
        };
        let nr = if op.abi == Abi::Native { native } else { linux };
        // SAFETY: todas las direcciones están dentro de la región de estrés
        // (plan::next_region_op), que no contiene nada del proceso.
        let _ = unsafe { raw_syscall(op.abi, nr, args) };
        ROUND_CALLS.fetch_add(1, Ordering::Relaxed);
    }
    exit_thread()
}

/// mmap MAP_FIXED de lectura/escritura sobre `addr..addr+len` y relleno con
/// valores del plan (punteros a la región, inválidos, tamaños...), para que
/// los iovec, rutas y estructuras que el núcleo lea de ahí también sean hostiles.
fn map_and_fill(abi: Abi, addr: u64, len: u64, rng: &mut Rng) {
    let nr = if abi == Abi::Native { NATIVE_MMAP } else { LINUX_MMAP };
    let args = [addr, len, PROT_READ_WRITE, MAP_PRIVATE_ANONYMOUS_FIXED, u64::MAX, 0];
    // SAFETY: tramo de la región de estrés; MAP_FIXED sólo sustituye mapeos de la región.
    let mapped = unsafe { raw_syscall(abi, nr, args) };
    if mapped != addr {
        return;
    }
    let mut word = addr;
    while word < addr + len {
        // SAFETY: el tramo acaba de mapearse con escritura y sólo este hilo
        // cambia los mapeos de la región, así que sigue mapeado; volátil porque
        // el núcleo escribe a la vez en la misma memoria por las llamadas.
        unsafe { core::ptr::write_volatile(word as *mut u64, plan::any_value(rng)) };
        word += 8;
    }
    debug_assert!(len % PAGE == 0);
}
