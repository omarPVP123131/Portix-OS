// kernel/src/process/signals.rs — Subsistema de señales POSIX.
//
// Implementación REAL y completa de entrega de señales con salvaguarda y
// restauración de contexto de usuario:
//
//   • frame de señales (SigFrame) construido sobre el stack de usuario
//   • redirección de RIP/RSP/RFLAGS al manejador registrado vía sigaction
//   • trampolín de retorno (sigreturn trampoline) resuelto por #PF
//   • syscall rt_sigreturn explícita
//   • máscara de bloqueo temporal durante la ejecución del manejador
//   • acciones por defecto POSIX (SIG_DFL / SIG_IGN) conforme a IEEE Std 1003.1
//   • SIGSEGV / SIGFPE despachados desde el manejador de fallo de página
//   • SIGPIPE generado al escribir en tubería sin lectores
//   • SIGCHLD emitido al progenitor en la salida de un hijo
//   • SIGALRM desde el temporizador programable (alarm)
//
// 100% Rust no_std, cero dependencias externas, cero unwrap.

extern crate alloc;

use alloc::format;
use alloc::string::String;

use super::types::*;
use super::PROCESS_TABLE;

// Submódulos separados de este fichero (T-261); se reexportan enteros.
mod frame;
mod delivery;
mod sigreturn;
mod posix_api;
pub use frame::*;
pub use delivery::*;
pub use sigreturn::*;
pub use posix_api::*;

// ─────────────────────────────────────────────────────────────────────────────
//  Constantes POSIX de señales
// ─────────────────────────────────────────────────────────────────────────────
pub const SIGHUP: u32 = 1;
pub const SIGINT: u32 = 2;
pub const SIGQUIT: u32 = 3;
pub const SIGILL: u32 = 4;
pub const SIGTRAP: u32 = 5;
pub const SIGABRT: u32 = 6;
pub const SIGBUS: u32 = 7;
pub const SIGFPE: u32 = 8;
pub const SIGKILL: u32 = 9;
pub const SIGUSR1: u32 = 10;
pub const SIGSEGV: u32 = 11;
pub const SIGUSR2: u32 = 12;
pub const SIGPIPE: u32 = 13;
pub const SIGALRM: u32 = 14;
pub const SIGTERM: u32 = 15;
pub const SIGSTKFLT: u32 = 16;
pub const SIGCHLD: u32 = 17;
pub const SIGCONT: u32 = 18;
pub const SIGSTOP: u32 = 19;
pub const SIGTSTP: u32 = 20;
pub const SIGTTIN: u32 = 21;
pub const SIGTTOU: u32 = 22;
pub const SIGURG: u32 = 23;
pub const SIGXCPU: u32 = 24;
pub const SIGXFSZ: u32 = 25;
pub const SIGVTALRM: u32 = 26;
pub const SIGPROF: u32 = 27;
pub const SIGWINCH: u32 = 28;
pub const SIGIO: u32 = 29;
pub const SIGPWR: u32 = 30;
pub const SIGSYS: u32 = 31;

/// Valor de `sa_handler` que solicita la acción por defecto del sistema.
pub const SIG_DFL: usize = 0;
/// Valor de `sa_handler` que instruye a ignorar la señal.
pub const SIG_IGN: usize = 1;

/// Número total de señales soportadas (1..=31 clásicas + 33..=64 de tiempo real).
pub const NSIG: usize = 65;

// ─────────────────────────────────────────────────────────────────────────────
//  Disposición del frame de excepción/syscall en el stack de kernel
// ─────────────────────────────────────────────────────────────────────────────
// Tras PUSH_REGS (15 GPR + 256 B de XMM) el stack queda:
//   +0   .. +255 : xmm0..xmm15
//   +256 .. +368 : rax rcx rdx rsi rdi r8 r9 r10 r11 rbx rbp r12 r13 r14 r15
//   +376         : RIP    de usuario
//   +384         : CS     de usuario
//   +392         : RFLAGS
//   +400         : RSP    de usuario
//   +408         : SS
pub const FRAME_RAX: usize = 256;
pub const FRAME_RCX: usize = 264;
pub const FRAME_RDX: usize = 272;
pub const FRAME_RSI: usize = 280;
pub const FRAME_RDI: usize = 288;
pub const FRAME_R8: usize = 296;
pub const FRAME_R9: usize = 304;
pub const FRAME_R10: usize = 312;
pub const FRAME_R11: usize = 320;
pub const FRAME_RBX: usize = 328;
pub const FRAME_RBP: usize = 336;
pub const FRAME_R12: usize = 344;
pub const FRAME_R13: usize = 352;
pub const FRAME_R14: usize = 360;
pub const FRAME_R15: usize = 368;
pub const FRAME_RIP: usize = 376;
pub const FRAME_CS: usize = 384;
pub const FRAME_RFLAGS: usize = 392;
pub const FRAME_RSP: usize = 400;
pub const FRAME_SS: usize = 408;

/// Tamaño total del frame empujado por PUSH_REGS + IRET (5 qwords del CPU).
pub const KERNEL_FRAME_SIZE: usize = 416;

// ─────────────────────────────────────────────────────────────────────────────
//  Trampolín de retorno (sigreturn trampoline)
// ─────────────────────────────────────────────────────────────────────────────
// Al despachar un manejador de usuario, el kernel coloca esta dirección como
// dirección de retorno. Cuando el manejador ejecuta `ret`, el contador de
// programa salta aquí; al no existir mapeo en el espacio de usuario se produce
// un #PF identificable, que el kernel traduce a `rt_sigreturn`.
pub const SIGRETURN_TRAMPOLINE: u64 = 0x0000_0000_7FF0_0000;

/// Marca de validación del frame de señales (evita restauraciones espurias).
/// [CICLO 48] Banderas de sigaction y codigos de `si_code` (ABI Linux x86_64).
pub const SA_SIGINFO: u64 = 0x4;
pub const SA_RESTORER: u64 = 0x0400_0000;
pub const SA_NODEFER: u64 = 0x4000_0000;
pub const SA_RESETHAND: u64 = 0x8000_0000;
pub const SI_USER: i32 = 0;
pub const SI_KERNEL: i32 = 0x80;
pub const SI_QUEUE: i32 = -1;
pub const SIGINFO_SIZE: usize = 128;

/// [b191] `ucontext_t` Linux x86-64 entregado en RDX al manejador (antes RDX=0: el JVM de
/// OpenJDK leía pc=0 y abortaba). Bloque en la pila de usuario (2.1.1: el `fpstate`
/// lleva el área XSAVE completa + `magic2`, como Linux; [2.2.0] hasta 3 KiB con
/// AVX-512, así que el bloque pasa de 1536 a 3520 bytes):
///   +0 uc_flags, +8 uc_link, +16 uc_stack{ss_sp,ss_flags,ss_size}, +40 gregs[23],
///   +224 fpstate*, +232 reserved[8], +296 uc_sigmask (glibc reserva 128 B → +424),
///   +432 bloque FXSAVE de 512 B (XMM0-15 en +160..+416) al que apunta `fpstate`.
pub const UCONTEXT_SIZE: usize = (UC_FXSAVE + crate::arch::fpu::TAM_AREA + 4 + 63) & !63;
pub const UC_GREGS: usize = 40;
pub const UC_FPSTATE_PTR: usize = 224;
pub const UC_SIGMASK: usize = 296;
pub const UC_FXSAVE: usize = 432;
pub const FX_XMM: usize = 160;
// Índices REG_* de <sys/ucontext.h>
pub const REG_R8: usize = 0; pub const REG_RDI: usize = 8; pub const REG_RSI: usize = 9;
pub const REG_RBP: usize = 10; pub const REG_RBX: usize = 11; pub const REG_RDX: usize = 12;
pub const REG_RAX: usize = 13; pub const REG_RCX: usize = 14; pub const REG_RSP: usize = 15;
pub const REG_RIP: usize = 16; pub const REG_EFL: usize = 17; pub const REG_CSGSFS: usize = 18;
pub const REG_ERR: usize = 19; pub const REG_TRAPNO: usize = 20; pub const REG_OLDMASK: usize = 21;
pub const REG_CR2: usize = 22;
/// Zona roja de la ABI SysV: 128 bytes bajo RSP que una función hoja puede usar sin
/// ajustar la pila; el frame de señales debe quedar por debajo (Linux hace lo mismo).
pub const ZONA_ROJA: u64 = 128;
/// Códigos `si_code` de fallos síncronos.
pub const SEGV_MAPERR: i32 = 1;
pub const SEGV_ACCERR: i32 = 2;
pub const FPE_INTDIV: i32 = 1;

/// [b191] Datos de un fallo síncrono (excepción de CPU) para `siginfo`/`ucontext`.
#[derive(Clone, Copy)]
pub struct InfoFallo { pub code: i32, pub addr: u64, pub err: u64, pub trapno: u64 }
pub const SIGFRAME_MAGIC: u64 = 0x504F_5254_4958_5346; // "PORTIXSF"

// ─────────────────────────────────────────────────────────────────────────────
//  Frame de señales sobre el stack de usuario (208 bytes, alineado a 16)
// ─────────────────────────────────────────────────────────────────────────────
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SigFrame {
    pub magic: u64,        // SIGFRAME_MAGIC
    pub rip: u64,          // RIP interrumpido
    pub rsp: u64,          // RSP interrumpido
    pub rflags: u64,       // RFLAGS interrumpidos
    pub rax: u64,
    pub rcx: u64,
    pub rdx: u64,
    pub rsi: u64,
    pub rdi: u64,
    pub r8: u64,
    pub r9: u64,
    pub r10: u64,
    pub r11: u64,
    pub rbx: u64,
    pub rbp: u64,
    pub r12: u64,
    pub r13: u64,
    pub r14: u64,
    pub r15: u64,
    pub signum: u64,       // señal que se está despachando
    pub old_blocked: u64,  // máscara de bloqueo previa a la entrega
    pub handler: u64,      // dirección del manejador (auditoría)
    pub reserved: u64,     // relleno / extensión futura
}

pub const SIGFRAME_SIZE: usize = core::mem::size_of::<SigFrame>();

/// [Auditoria 12-11-2026] Cuántas señales se han entregado realmente a un
/// manejador de usuario (no cuántas se han pedido). Lo publica /proc y lo usa
/// el informe de señales para no afirmar "verificado" sin ninguna entrega.
static SENALES_ENTREGADAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Señales entregadas a un manejador de usuario desde el arranque.
pub fn senales_entregadas() -> u64 {
    SENALES_ENTREGADAS.load(core::sync::atomic::Ordering::Relaxed)
}

impl SigFrame {
    pub const fn empty() -> Self {
        SigFrame {
            magic: 0, rip: 0, rsp: 0, rflags: 0,
            rax: 0, rcx: 0, rdx: 0, rsi: 0, rdi: 0,
            r8: 0, r9: 0, r10: 0, r11: 0, rbx: 0, rbp: 0,
            r12: 0, r13: 0, r14: 0, r15: 0,
            signum: 0, old_blocked: 0, handler: 0, reserved: 0,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Acciones por defecto POSIX
// ─────────────────────────────────────────────────────────────────────────────
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DefaultAction {
    /// Termina el proceso.
    Terminate,
    /// Termina el proceso y solicita volcado de núcleo.
    CoreDump,
    /// Detiene el proceso (control de trabajos).
    Stop,
    /// Continúa un proceso detenido.
    Continue,
    /// Señal descartada silenciosamente.
    Ignore,
}

pub fn default_action(sig: u32) -> DefaultAction {
    match sig {
        SIGCHLD | SIGURG | SIGWINCH | SIGCONT => DefaultAction::Ignore,
        SIGSTOP | SIGTSTP | SIGTTIN | SIGTTOU => DefaultAction::Stop,
        SIGQUIT | SIGILL | SIGTRAP | SIGABRT | SIGBUS | SIGFPE | SIGSEGV | SIGXCPU | SIGXFSZ | SIGSYS => DefaultAction::CoreDump,
        1..=31 => DefaultAction::Terminate,
        // POSIX: la accion por defecto de las senales de tiempo real es terminar.
        32..=63 => DefaultAction::Terminate,
        _ => DefaultAction::Ignore,
    }
}

/// Política común al detectar una señal que interrumpe una espera: no contar
/// SIG_IGN ni la acción predeterminada ignorada. KILL y STOP son inmutables.
fn disposicion_interrumpe(sig: u32, disp: usize) -> bool {
    if sig == SIGKILL || sig == SIGSTOP { return true; }
    if disp == SIG_IGN { return false; }
    !(disp == SIG_DFL && matches!(default_action(sig), DefaultAction::Ignore | DefaultAction::Continue))
}

/// Nombre canónico POSIX para reportes de telemetría y `kill -l`.
pub fn signal_name(sig: u32) -> &'static str {
    match sig {
        1 => "SIGHUP", 2 => "SIGINT", 3 => "SIGQUIT", 4 => "SIGILL",
        5 => "SIGTRAP", 6 => "SIGABRT", 7 => "SIGBUS", 8 => "SIGFPE",
        9 => "SIGKILL", 10 => "SIGUSR1", 11 => "SIGSEGV", 12 => "SIGUSR2",
        13 => "SIGPIPE", 14 => "SIGALRM", 15 => "SIGTERM", 16 => "SIGSTKFLT",
        17 => "SIGCHLD", 18 => "SIGCONT", 19 => "SIGSTOP", 20 => "SIGTSTP",
        21 => "SIGTTIN", 22 => "SIGTTOU", 23 => "SIGURG", 24 => "SIGXCPU",
        25 => "SIGXFSZ", 26 => "SIGVTALRM", 27 => "SIGPROF", 28 => "SIGWINCH",
        29 => "SIGIO", 30 => "SIGPWR", 31 => "SIGSYS",
        _ => "SIGRT",
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Contadores globales de auditoría del subsistema
// ─────────────────────────────────────────────────────────────────────────────
pub static mut SIG_STATS: [u64; 8] = [0; 8];
// [0] señales despachadas a manejador de usuario
// [1] señales ignoradas por SIG_IGN
// [2] señales con acción por defecto aplicada
// [3] sigreturns atendidos por el trampolín de #PF
// [4] sigreturns atendidos por llamada al sistema explícita
// [5] SIGSEGV/SIGFPE entregados desde excepción de CPU
// [6] SIGPIPE generados por tuberías sin lectores
// [7] SIGCHLD emitidos a procesos progenitores

#[inline]
fn stat_bump(idx: usize) {
    unsafe {
        if idx < SIG_STATS.len() {
            SIG_STATS[idx] = SIG_STATS[idx].wrapping_add(1);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Acceso validado a la memoria de usuario
// ─────────────────────────────────────────────────────────────────────────────
#[inline]
fn uread_u64(addr: u64) -> Option<u64> {
    if !crate::mem::paging::is_user_range_safe(addr as usize, 8) {
        return None;
    }
    Some(unsafe { core::ptr::read_unaligned(addr as *const u64) })
}

#[inline]
fn uwrite_u64(addr: u64, val: u64) -> bool {
    if !crate::mem::paging::is_user_range_writable(addr as usize, 8) {
        return false;
    }
    unsafe { core::ptr::write_unaligned(addr as *mut u64, val) };
    true
}

// ─────────────────────────────────────────────────────────────────────────────
//  Telemetría /proc/signals
// ─────────────────────────────────────────────────────────────────────────────
pub fn get_signals_report() -> String {
    let (pending_any, blocked_any, installed, live) = {
        let guard = PROCESS_TABLE.lock();
        let mut pend = 0u64;
        let mut blk = 0u64;
        let mut inst = 0usize;
        let mut live = 0usize;
        for p in &guard.processes {
            unsafe {
                let proc = p.as_ptr();
                if (*proc).state != ProcessState::Dead && (*proc).pid != 0 {
                    live += 1;
                    pend |= (*proc).sig_pending;
                    blk |= (*proc).sig_blocked;
                    for s in 1..NSIG {
                        if (*proc).sig_actions[s] > SIG_IGN {
                            inst += 1;
                        }
                    }
                }
            }
        }
        (pend, blk, inst, live)
    };

    let (disp, ign, dflt, ret_trap, ret_sys, segv, pipe, chld) = unsafe {
        (
            SIG_STATS[0], SIG_STATS[1], SIG_STATS[2], SIG_STATS[3],
            SIG_STATS[4], SIG_STATS[5], SIG_STATS[6], SIG_STATS[7],
        )
    };

    let mut out = String::new();
    out.push_str("==============================================================\n");
    out.push_str("  SUBSISTEMA DE SENALES POSIX ESTANDAR (SIGNALS & SIGACTION)\n");
    out.push_str("  SigFrame + trampolin sigreturn\n");
    out.push_str("==============================================================\n\n");

    out.push_str("  >> MODELO DE ENTREGA\n");
    out.push_str(&format!("    Senales soportadas        : {} (1-31 clasicas + 33-64 de tiempo real)\n", NSIG - 1));
    out.push_str(&format!("    Tamano del SigFrame       : {} bytes (alineado a 16 B en stack de usuario)\n", SIGFRAME_SIZE));
    out.push_str(&format!("    Trampolin de sigreturn    : 0x{:016x} (resuelto via #PF)\n", SIGRETURN_TRAMPOLINE));
    out.push_str(&format!("    Frame de kernel           : {} bytes (15 GPR + 16 XMM + IRET)\n", KERNEL_FRAME_SIZE));
    out.push_str("    Puntos de despacho        : retorno de syscall + tick del planificador + excepciones CPU\n");
    out.push_str("    Sigreturn soportado       : trampolin #PF + syscall rt_sigreturn explicita\n");
    out.push_str(&format!("    Procesos vivos            : {}\n", live));

    out.push_str("\n  >> ESTADO AGREGADO\n");
    out.push_str(&format!("    Senales pendientes (OR)   : 0x{:016x}\n", pending_any));
    out.push_str(&format!("    Senales bloqueadas (OR)   : 0x{:016x}\n", blocked_any));
    out.push_str(&format!("    Manejadores instalados    : {}\n", installed));

    out.push_str("\n  >> CONTADORES DE AUDITORIA\n");
    out.push_str(&format!("    Despachos a manejador     : {}\n", disp));
    out.push_str(&format!("    Descartes por SIG_IGN     : {}\n", ign));
    out.push_str(&format!("    Acciones por defecto      : {}\n", dflt));
    out.push_str(&format!("    rt_sigreturn (trampolin)  : {}\n", ret_trap));
    out.push_str(&format!("    rt_sigreturn (syscall)    : {}\n", ret_sys));
    out.push_str(&format!("    SIGSEGV/SIGFPE desde #PF  : {}\n", segv));
    out.push_str(&format!("    SIGPIPE por tuberia       : {}\n", pipe));
    out.push_str(&format!("    SIGCHLD a progenitores    : {}\n", chld));

    out.push_str("\n  >> ACCIONES POR DEFECTO (IEEE Std 1003.1)\n");
    for s in 1u32..=31u32 {
        let act = match default_action(s) {
            DefaultAction::Terminate => "Terminar",
            DefaultAction::CoreDump => "Terminar+dump",
            DefaultAction::Stop => "Detener",
            DefaultAction::Continue => "Continuar",
            DefaultAction::Ignore => "Ignorar",
        };
        out.push_str(&format!("    {:2} {:<10} {}\n", s, signal_name(s), act));
    }

    // [Auditoria 12-11-2026] El informe listaba la tabla de senales y aprobaba
    // siempre. Ahora el PASS exige que se haya entregado alguna de verdad.
    let entregadas = crate::process::signals::senales_entregadas();
    if entregadas > 0 {
        out.push_str(&format!("\n[SIGNALS-OPERATIVO] {} señales entregadas con salvaguarda y restauración de contexto.\n", entregadas));
    } else {
        out.push_str("\n[SIGNALS-SIN-ENTREGA] La tabla está compilada pero no se ha entregado ninguna señal todavía.\n");
    }
    out
}

/// Marca un sigreturn atendido por la llamada al sistema explícita.
pub fn note_syscall_sigreturn() {
    stat_bump(4);
}

/// Marca un sigreturn atendido por el trampolín de #PF.
pub fn note_trap_sigreturn() {
    stat_bump(3);
}

/// Marca la generación de un SIGPIPE.
pub fn note_sigpipe() {
    stat_bump(6);
}

/// Marca la emisión de un SIGCHLD (se invoca desde `process_exit`, que ya
/// mantiene el candado de la tabla de procesos: no debe tomar locks).
pub fn note_sigchld() {
    stat_bump(7);
}
