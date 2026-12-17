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
//  Entrega de señales sobre un frame de kernel conocido
// ─────────────────────────────────────────────────────────────────────────────

/// Dirección del frame de registro guardado del proceso actual.
///
/// El stub de excepción/IRQ construye siempre un frame de tamaño
/// `KERNEL_FRAME_SIZE` inmediatamente por debajo de `kernel_stack_top`.
pub fn current_saved_frame() -> Option<u64> {
    let guard = PROCESS_TABLE.lock();
    let p = guard.current_process_ref()?;
    let top = p.kernel_stack_top as u64;
    if top < KERNEL_FRAME_SIZE as u64 {
        return None;
    }
    Some(top - KERNEL_FRAME_SIZE as u64)
}

/// Máscara de señales activa mientras se ejecuta un manejador.
/// La señal despachada y `sa_mask` se añaden; SIGKILL/SIGSTOP nunca se bloquean.
fn handler_mask(sig: u32, sa_mask: u64, old_blocked: u64, nodefer: bool) -> u64 {
    let mut m = old_blocked;
    if sig <= 63 && !nodefer {
        m |= 1u64 << sig;
    }
    m |= sa_mask;
    m &= !((1u64 << SIGKILL) | (1u64 << SIGSTOP));
    m
}

/// Construye el frame de señales sobre el stack de usuario y redirige el
/// contexto de ejecución hacia el manejador registrado.
///
/// `saved_rax`: valor que debe restaurar el sigreturn en RAX. Para el retorno
/// de una llamada al sistema es el resultado del syscall (que el stub de
/// ensamblador todavía no ha escrito en el frame); `None` conserva el valor
/// presente en el frame (interrupción asíncrona).
fn setup_user_handler(
    frame_rsp: u64,
    sig: u32,
    handler: u64,
    sa_mask: u64,
    old_blocked: u64,
    active_blocked: u64,
    saved_rax: Option<u64>,
    sa_flags: u64,
    restorer: usize,
    fallo: Option<InfoFallo>,
) -> Result<bool, i32> {
    let f = frame_rsp as *mut u64;
    let con_siginfo = (sa_flags & SA_SIGINFO) != 0;

    let saved_rip = unsafe { core::ptr::read_unaligned(f.add(FRAME_RIP / 8)) };
    let saved_cs = unsafe { core::ptr::read_unaligned(f.add(FRAME_CS / 8)) };
    let saved_rflags = unsafe { core::ptr::read_unaligned(f.add(FRAME_RFLAGS / 8)) };
    let saved_rsp = unsafe { core::ptr::read_unaligned(f.add(FRAME_RSP / 8)) };

    // Sólo se puede redirigir a un manejador si la interrupción provino de Ring 3.
    if (saved_cs & 3) != 3 {
        return Ok(false);
    }
    // [HITO2] Fuera del rango de pila el código no puede redirigir la señal:
    // con la pila del núcleo (CS de Ring 0) eso lo decide la comprobación de
    // abajo, y la pila de usuario todavía no se ha tocado, así que no hay nada
    // que reparar. Aquí SÍ hay que hacerlo: si la interrupción llegó justo
    // cuando la aplicación escribía bajo el puntero de pila (un `push`, el
    // marco de `pthread_join`, el `alloca` de `glibc`), el valor guardado apunta
    // unas decenas de bytes por debajo de la última página mapeada. Linux mapea
    // esa página y entrega la señal; rechazarla con EFAULT mata al proceso con
    // la señal por defecto — que es justo lo que le pasaba a CMake: `sigaction`
    // devolvía EFAULT=14 y después moría con SIGCHLD (código 145 = 128 + 17).
    if saved_rsp < 0x1000 || saved_rsp >= USER_STACK_TOP as u64 {
        crate::drivers::serial::write_str("[SIGX-A]\n");
        return Err(-14); // -EFAULT
    }
    if !crate::mem::paging::is_user_range_writable(saved_rsp as usize, ZONA_ROJA as usize) {
        // Una página por debajo del puntero: se materializa si de verdad es
        // zona de pila (el asignador perezoso ya se niega fuera de ella).
        let pagina = (saved_rsp as usize & !0xFFF).saturating_sub(0x1000);
        if !crate::mem::paging::is_user_range_writable(pagina, 8) {
            crate::drivers::serial::write_str("[SIGX-B]\n");
            return Err(-14);
        }

    }

    // Distribución del bloque en el stack de usuario:
    //
    //   slot      -> dirección de retorno (restorer Linux o trampolín Portix)
    //   frame_ptr -> inicio del SigFrame (slot + 8), alineado a 16 bytes
    //
    // El manejador arranca con RSP = slot, de modo que un `ret` salta al
    // retorno y deja RSP = frame_ptr, justo donde espera `rt_sigreturn`.
    // Además slot ≡ 8 (mod 16) satisface la convención de alineación de la ABI.
    // [CICLO 48] Con SA_SIGINFO se reserva ademas un `siginfo_t` (128 bytes,
    // alineado a 16) por ENCIMA del SigFrame, de modo que el `ret` del
    // manejador siga dejando RSP = frame_ptr para `rt_sigreturn`.
    // [b191] Se respeta la zona roja y SIEMPRE se construye un `ucontext_t` (Linux lo pasa
    // aunque no haya SA_SIGINFO); el siginfo sólo se rellena con SA_SIGINFO.
    if saved_rsp < ZONA_ROJA + UCONTEXT_SIZE as u64 + SIGINFO_SIZE as u64 + SIGFRAME_SIZE as u64 + 0x1000 {
        crate::drivers::serial::write_str("[SIGX-C]\n");
        return Err(-14);
    }
    let uc_ptr = (saved_rsp - ZONA_ROJA - UCONTEXT_SIZE as u64) & !0xF_u64;
    let info_ptr = if con_siginfo { (uc_ptr - SIGINFO_SIZE as u64 - 16) & !0xF_u64 } else { uc_ptr };
    if info_ptr < 0x1000 + SIGFRAME_SIZE as u64 {
        return Err(-14);
    }
    let frame_ptr = (info_ptr - SIGFRAME_SIZE as u64 - 16) & !0xF_u64;
    if frame_ptr < 0x1000 {
        return Err(-14); // desbordamiento del stack de usuario
    }
    let slot = frame_ptr - 8;

    // [HITO2] El marco (y el slot del retorno) caen por debajo de la pila ya
    // tocada por el usuario: se materializan esas páginas en vez de rechazar la
    // señal. Es lo que Linux hace y lo que faltaba tras arreglar la página de
    // RSP: con `alloca(8192)` en el manejador, `frame_ptr` quedaba sin mapear y
    // la rama D terminaba el proceso (code=145).
    if !crate::mem::paging::preparar_rango_de_pila(frame_ptr as usize, SIGFRAME_SIZE + 16) {
        crate::drivers::serial::write_str("[SIGX-F] fp=");
        crate::drivers::serial::write_hex(frame_ptr as usize);
        crate::drivers::serial::write_str(" rsp=");
        crate::drivers::serial::write_hex(saved_rsp as usize);
        crate::drivers::serial::write_str("\n");
        return Err(-14);
    }
    if !crate::mem::paging::preparar_rango_de_pila(slot as usize, 8) {
        crate::drivers::serial::write_str("[SIGX-E]\n");
        return Err(-14);
    }

    let mut sf = SigFrame::empty();
    sf.magic = SIGFRAME_MAGIC;
    sf.rip = saved_rip;
    sf.rsp = saved_rsp;
    sf.rflags = saved_rflags;
    sf.rax = match saved_rax {
        Some(v) => v,
        None => unsafe { core::ptr::read_unaligned(f.add(FRAME_RAX / 8)) },
    };
    sf.rcx = unsafe { core::ptr::read_unaligned(f.add(FRAME_RCX / 8)) };
    sf.rdx = unsafe { core::ptr::read_unaligned(f.add(FRAME_RDX / 8)) };
    sf.rsi = unsafe { core::ptr::read_unaligned(f.add(FRAME_RSI / 8)) };
    sf.rdi = unsafe { core::ptr::read_unaligned(f.add(FRAME_RDI / 8)) };
    sf.r8 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R8 / 8)) };
    sf.r9 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R9 / 8)) };
    sf.r10 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R10 / 8)) };
    sf.r11 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R11 / 8)) };
    sf.rbx = unsafe { core::ptr::read_unaligned(f.add(FRAME_RBX / 8)) };
    sf.rbp = unsafe { core::ptr::read_unaligned(f.add(FRAME_RBP / 8)) };
    sf.r12 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R12 / 8)) };
    sf.r13 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R13 / 8)) };
    sf.r14 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R14 / 8)) };
    sf.r15 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R15 / 8)) };
    sf.signum = sig as u64;
    sf.old_blocked = old_blocked;
    sf.handler = handler;
    sf.reserved = uc_ptr; // [b191] rt_sigreturn restaura desde el ucontext (el manejador puede modificarlo)

    // Copia del frame de señales al espacio del usuario
    let src = unsafe {
        core::slice::from_raw_parts(&sf as *const SigFrame as *const u8, SIGFRAME_SIZE)
    };
    unsafe {
        core::ptr::copy_nonoverlapping(src.as_ptr(), frame_ptr as *mut u8, SIGFRAME_SIZE);
    }
    // Linux puede proporcionar su propio restorer; la ABI nativa y las
    // acciones sin restorer usan el trampolín Portix resuelto por #PF.
    let retorno = if (sa_flags & SA_RESTORER) != 0 && restorer != 0 {
        restorer as u64
    } else {
        SIGRETURN_TRAMPOLINE
    };
    if !uwrite_u64(slot, retorno) {
        return Err(-14);
    }
    // [b191] ucontext_t con gregs, cs/ss, err/trapno/cr2, máscara previa y bloque FXSAVE
    // con los XMM del contexto interrumpido (isr.asm los guarda en frame+0..256).
    {
        if !crate::mem::paging::is_user_range_writable(uc_ptr as usize, UCONTEXT_SIZE) {
            return Err(-14);
        }
        let mut uc = alloc::vec![0u8; UCONTEXT_SIZE];
        let w = |uc: &mut [u8], off: usize, v: u64| uc[off..off + 8].copy_from_slice(&v.to_ne_bytes());
        w(&mut uc, 24, 2); // ss_flags = SS_DISABLE (sin pila alternativa)
        let g = |i: usize| UC_GREGS + i * 8;
        w(&mut uc, g(REG_R8), sf.r8);     w(&mut uc, g(REG_R8 + 1), sf.r9);
        w(&mut uc, g(REG_R8 + 2), sf.r10); w(&mut uc, g(REG_R8 + 3), sf.r11);
        w(&mut uc, g(REG_R8 + 4), sf.r12); w(&mut uc, g(REG_R8 + 5), sf.r13);
        w(&mut uc, g(REG_R8 + 6), sf.r14); w(&mut uc, g(REG_R8 + 7), sf.r15);
        w(&mut uc, g(REG_RDI), sf.rdi); w(&mut uc, g(REG_RSI), sf.rsi);
        w(&mut uc, g(REG_RBP), sf.rbp); w(&mut uc, g(REG_RBX), sf.rbx);
        w(&mut uc, g(REG_RDX), sf.rdx); w(&mut uc, g(REG_RAX), sf.rax);
        w(&mut uc, g(REG_RCX), sf.rcx); w(&mut uc, g(REG_RSP), sf.rsp);
        w(&mut uc, g(REG_RIP), sf.rip); w(&mut uc, g(REG_EFL), sf.rflags);
        let saved_ss = unsafe { core::ptr::read_unaligned(f.add(FRAME_SS / 8)) };
        w(&mut uc, g(REG_CSGSFS), (saved_cs & 0xFFFF) | ((saved_ss & 0xFFFF) << 48));
        if let Some(fi) = fallo {
            w(&mut uc, g(REG_ERR), fi.err);
            w(&mut uc, g(REG_TRAPNO), fi.trapno);
            w(&mut uc, g(REG_CR2), fi.addr);
        }
        w(&mut uc, g(REG_OLDMASK), old_blocked);
        w(&mut uc, UC_SIGMASK, old_blocked);
        w(&mut uc, UC_FPSTATE_PTR, uc_ptr + UC_FXSAVE as u64);
        // [2.1.1] Estado real x87/MXCSR/YMM del contexto interrumpido (formato de
        // Linux); el manejador arranca con el inicial. Antes: FCW y MXCSR fijos y
        // sin YMM, y un manejador con AVX (vzeroupper) borraba las mitades altas
        // del código interrumpido (el JIT del JVM).
        if unsafe { crate::arch::fpu::volcar_para_senal(&mut uc[UC_FXSAVE..]) } {
            w(&mut uc, 0, 1); // uc_flags = UC_FP_XSTATE
        }
        let xmm = unsafe { core::slice::from_raw_parts(frame_rsp as *const u8, 256) };
        uc[UC_FXSAVE + FX_XMM..UC_FXSAVE + FX_XMM + 256].copy_from_slice(xmm);
        unsafe { core::ptr::copy_nonoverlapping(uc.as_ptr(), uc_ptr as *mut u8, UCONTEXT_SIZE); }
    }
    // [CICLO 48] siginfo_t real: si_signo, si_errno, si_code, si_pid, si_uid, si_value.
    // [b191] En fallos síncronos: si_code SEGV_MAPERR/ACCERR/FPE_INTDIV y si_addr (+16).
    if con_siginfo {
        if !crate::mem::paging::is_user_range_writable(info_ptr as usize, SIGINFO_SIZE) {
            return Err(-14);
        }
        let mut info = [0u8; SIGINFO_SIZE];
        info[0..4].copy_from_slice(&(sig as i32).to_ne_bytes());
        if let Some(fi) = fallo {
            info[8..12].copy_from_slice(&fi.code.to_ne_bytes());
            info[16..24].copy_from_slice(&fi.addr.to_ne_bytes());
        } else {
            let origen = {
                let guard = PROCESS_TABLE.lock();
                guard.current_process_ref().map(|p| origen_para(p, sig)).unwrap_or_default()
            };
            info[8..12].copy_from_slice(&origen.code.to_ne_bytes());
            info[16..20].copy_from_slice(&origen.pid.to_ne_bytes());
            info[20..24].copy_from_slice(&origen.uid.to_ne_bytes());
            info[24..32].copy_from_slice(&origen.value.to_ne_bytes());
        }
        unsafe { core::ptr::copy_nonoverlapping(info.as_ptr(), info_ptr as *mut u8, SIGINFO_SIZE); }
    }

    // Redirección del contexto: el manejador recibe (signum, 0) y arranca con
    // RSP apuntando a la dirección de retorno del trampolín.
    unsafe {
        core::ptr::write_unaligned(f.add(FRAME_RIP / 8), handler);
        core::ptr::write_unaligned(f.add(FRAME_RSP / 8), slot);
        core::ptr::write_unaligned(f.add(FRAME_RDI / 8), sig as u64);
        // RSI = siginfo_t (solo con SA_SIGINFO); RDX = ucontext_t [b191].
        core::ptr::write_unaligned(f.add(FRAME_RSI / 8), if con_siginfo { info_ptr } else { 0u64 });
        core::ptr::write_unaligned(f.add(FRAME_RDX / 8), uc_ptr);
        core::ptr::write_unaligned(f.add(FRAME_RAX / 8), 0u64);
        // El manejador arranca con un estado saneado (sin TF/DF/AC heredados)
        core::ptr::write_unaligned(
            f.add(FRAME_RFLAGS / 8),
            saved_rflags & !((1u64 << 8) | (1u64 << 10) | (1u64 << 18)),
        );
    }

    // Bloqueo temporal y disposición de una sola entrega: ambos se fijan
    // ANTES de entrar en Ring 3, tanto desde syscalls como desde excepciones.
    {
        let guard = PROCESS_TABLE.lock();
        if let Some(p) = guard.current_process_ref() {
            // Con pselect/sigsuspend la máscara durante el manejador parte de
            // la temporal; el frame conserva la anterior para sigreturn.
            p.sig_blocked = handler_mask(sig, sa_mask, active_blocked, (sa_flags & SA_NODEFER) != 0);
            // Linux sólo reemplaza el handler por SIG_DFL: flags, máscara y
            // restorer permanecen consultables. No borrar un registro distinto
            // que haya sustituido la acción mientras se preparaba el frame.
            let i = sig as usize;
            if sa_flags & SA_RESETHAND != 0 && p.sig_actions[i] == handler as usize
                && p.sig_flags[i] as u64 == sa_flags && p.sig_masks[i] == sa_mask
                && p.sig_restorers[i] == restorer
            {
                p.sig_actions[i] = SIG_DFL;
            }
        }
    }

    // [Auditoria 12-11-2026] Solo se cuenta cuando el frame ya está construido
    // en el stack de usuario: eso es una entrega, no un intento.
    SENALES_ENTREGADAS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    Ok(true)
}

/// Decide y registra el estado de una señal fatal, cerrando los demás hilos
/// salvo cuando se trate de un cierre interno ya decidido. El llamador debe
/// terminar inmediatamente el proceso sin volver a Ring 3.
pub(crate) fn preparar_terminacion_por_senal(sig: u32, pid: u64) -> i32 {
    // Un líder puede recibir SIGKILL INTERNO para que termine en su propia
    // CPU tras exit_group de otro hilo. En ese caso el código/señal del grupo
    // ya están decididos y no son necesariamente 137/SIGKILL.
    let (solo, es_hilo, lider_salio, guardado, senal_guardada) = super::process_by_pid(pid)
        .map(|p| (p.salir_solo, p.es_hilo, p.lider_salio, p.exit_code, p.term_signal))
        .unwrap_or((false, false, false, 0, 0));
    let (code, term_signal) = super::exit_status::estado_por_senal(
        sig, solo, es_hilo, lider_salio, guardado, senal_guardada);
    // [T-017] Un hilo marcado `salir_solo` muere sin arrastrar al grupo.
    if !solo { super::matar_grupo_por_senal(pid, code, term_signal); } // [T-005]
    {
        let guard = PROCESS_TABLE.lock();
        for p in &guard.processes {
            unsafe {
                let proc = p.as_ptr() as *mut Process;
                if (*proc).pid == pid && (*proc).state != ProcessState::Dead {
                    (*proc).exit_code = code;
                    (*proc).term_signal = term_signal;
                    (*proc).sig_pending = 0;
                    (*proc).alarm_ticks = 0;
                    break;
                }
            }
        }
    }
    code
}

fn terminate_current(sig: u32, pid: u64) -> ! {
    preparar_terminacion_por_senal(sig, pid);
    super::scheduler::process_exit_trampoline()
}

fn restaurar_mascara_suspendida() {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        if p.sig_suspend_activo {
            p.sig_blocked = p.sig_suspend_prev;
            p.sig_suspend_activo = false;
        }
    }
}

/// Despacha todas las señales pendientes no bloqueadas del proceso en curso
/// escribiendo directamente sobre el frame guardado en el stack de kernel.
///
/// `frame_rsp` es el valor de RSP en el instante de PUSH_REGS (tal como lo
/// reciben `schedule_tick` y los despachadores de syscalls).
///
/// Devuelve `true` si se aplicó alguna acción sobre el proceso en curso.
/// Si la acción por defecto es terminar, esta función no retorna: el proceso
/// sale por el trampolín del planificador.
pub fn deliver_pending(frame_rsp: u64, saved_rax: Option<u64>) -> bool {
    if frame_rsp < 0x1000 {
        return false;
    }

    // Sólo se procesa contexto de Ring 3: en Ring 0 la señal permanece
    // pendiente y se reintenta al volver a usuario (evita reentradas).
    let saved_cs = unsafe { core::ptr::read_unaligned((frame_rsp as *const u64).add(FRAME_CS / 8)) };
    if (saved_cs & 3) != 3 {
        return false;
    }

    // Cooperative exec retirement is not a signal and must not consume or
    // overwrite a user signal. BKL serializes acknowledgement with cancellation.
    {
        let cur = unsafe { super::current_raw() };
        // [2.2.0] La bandera se lee sin el cerrojo de la tabla (se vuelve a
        // mirar bajo el BKL): misma ranura que buscaba `with_process` por pid.
        let estricto = unsafe { super::scheduler::current_estricto() };
        let requested = !cur.is_null() && !estricto.is_null() && unsafe { (*estricto).exec_retirando };
        if requested {
            let _retire = crate::arch::bkl::Guard::tomar();
            if unsafe { (*cur).exec_retirando } && super::exec_retiro_permitido() {
                super::scheduler::process_exit_trampoline();
            }
        }
    }

    // [2.2.0] Sin el cerrojo de la tabla: quien marca una señal la escribe
    // bajo el cerrojo, y leerla un instante antes es lo mismo que haber
    // tomado el cerrojo antes que él (se entrega en la siguiente vuelta a
    // usuario). Lectura volátil de dos u64 alineados, sin desgarro en x86-64.
    let (pending, blocked) = unsafe {
        let p = super::current_raw();
        if p.is_null() { return false; }
        (core::ptr::read_volatile(core::ptr::addr_of!((*p).sig_pending)),
         core::ptr::read_volatile(core::ptr::addr_of!((*p).sig_blocked)))
    };
    // [2.2.0] Lo normal: nada que entregar (el bucle de abajo no haría nada).
    if pending & !blocked & !1u64 == 0 {
        return false;
    }

    let mut action_taken = false;

    // [CICLO 47] Recorre tambien las senales de tiempo real 32..=63 (antes
    // SIGRTMAX=63 en Portix: la mascara usa el bit `sig` y el bit 64 no existe;
    // quedaban pendientes para siempre porque el bucle paraba en 32).
    for sig in 1u32..=63u32 {
        let bit = 1u64 << sig;
        if (pending & bit) == 0 || (blocked & bit) != 0 {
            continue;
        }

        if sig == SIGKILL {
            // SIGKILL nunca puede ser capturado, ignorado ni bloqueado.
            matar_por_sigkill();
            return true;
        }

        // [CICLO 48] Antes se pasaba `sig_flags` como mascara (SA_RESTART
        // bloqueaba SIGWINCH y SA_SIGINFO bloqueaba SIGINT dentro del manejador).
        let (handler, sa_mask, sa_flags, restorer) = {
            let guard = PROCESS_TABLE.lock();
            match guard.current_process_ref() {
                Some(p) => (p.sig_actions[sig as usize], p.sig_masks[sig as usize],
                            p.sig_flags[sig as usize] as u64, p.sig_restorers[sig as usize]),
                None => return action_taken,
            }
        };

        if handler == SIG_IGN {
            consume_signal(sig);
            stat_bump(1);
            action_taken = true;
            continue;
        }

        if handler == SIG_DFL {
            match default_action(sig) {
                DefaultAction::Stop => {
                    restaurar_mascara_suspendida();
                    // [CONTROL DE TRABAJOS] Parada real (POSIX): el proceso queda
                    // `Stopped` con la señal registrada; su padre la recoge con
                    // `waitpid(WUNTRACED)` como (señal << 8) | 0x7f y sólo
                    // SIGCONT (o SIGKILL) lo saca de ahí. El llamador debe ceder
                    // la CPU al ver el estado `Stopped`.
                    let pid = current_process_pid();
                    consume_signal(sig);
                    stat_bump(2);
                    if pid != 0 {
                        crate::process::stop_for_tracer(pid, sig as u8, 0);
                        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                            crate::drivers::serial::write_str("[JOB] ");
                            crate::drivers::serial::write_str(signal_name(sig));
                            crate::drivers::serial::write_str(" -> PID ");
                            crate::drivers::serial::write_usize(pid as usize);
                            crate::drivers::serial::write_str(" detenido (esperando SIGCONT)\n");
                        }
                    }
                    return true;
                }
                DefaultAction::Ignore | DefaultAction::Continue => {
                    consume_signal(sig);
                    stat_bump(2);
                    action_taken = true;
                    continue;
                }
                DefaultAction::Terminate | DefaultAction::CoreDump => {
                    restaurar_mascara_suspendida();
                    let pid = current_process_pid();
                    consume_signal(sig);
                    stat_bump(2);
                    { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                        crate::drivers::serial::write_str("[SIG] Accion por defecto ");
                        crate::drivers::serial::write_str(signal_name(sig));
                        crate::drivers::serial::write_str(" -> terminacion PID ");
                        crate::drivers::serial::write_usize(pid as usize);
                        crate::drivers::serial::write_str("\n");
                    }
                    if pid != 0 {
                        terminate_current(sig, pid);
                    }
                    return true;
                }
            }
        }

        // Manejador de usuario registrado
        let (old_blocked, active_blocked) = {
            let guard = PROCESS_TABLE.lock();
            match guard.current_process_ref() {
                // Dentro de `rt_sigsuspend`/pselect la máscara vigente es la
                // temporal; sigreturn tiene que restaurar la PREVIA.
                Some(p) if p.sig_suspend_activo => {
                    p.sig_suspend_activo = false; (p.sig_suspend_prev, p.sig_blocked)
                }
                Some(p) => (p.sig_blocked, p.sig_blocked),
                None => (0, 0),
            }
        };
        let saved_rax = cancel_rewound_wait(frame_rsp).or(saved_rax);
        match setup_user_handler(frame_rsp, sig, handler as u64, sa_mask, old_blocked, active_blocked, saved_rax, sa_flags, restorer, None) {
            Ok(true) => {
                consume_signal(sig);
                stat_bump(0);
                return true;
            }
            // Contexto de kernel: la señal queda pendiente y se reintenta al
            // volver a Ring 3.
            Ok(false) => return action_taken,
            Err(e) => {
                // Stack de usuario inutilizable -> terminación controlada
                let pid = current_process_pid();
                consume_signal(sig);
                stat_bump(2);
                let _ = e; // el error ya no se registra: no cabe en la ranura
                if pid != 0 {
                    terminate_current(sig, pid);
                }
                return true;
            }
        }
    }

    action_taken
}

/// [T-254] Si el marco es el de un `rt_sigsuspend`/`pause` rebobinado que aún no
/// se ha repetido (`eintr_restart_rip`), el manejador no puede volver a la
/// instrucción de syscall: la llamada se repetiría sin la señal que la
/// terminaba. Se avanza el RIP tras la syscall y RAX pasa a -EINTR, lo que
/// habría dado la llamada al ver la señal. Devuelve el RAX nuevo, o `None` si
/// el marco no es ése.
fn cancel_rewound_wait(frame_rsp: u64) -> Option<u64> {
    const EINTR: u64 = (-4i64) as u64;
    if frame_rsp < 0x1000 { return None; }
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
    // que nadie más mueve ni libera mientras corre; `frame_rsp` es su marco de Ring 3 en la pila
    // del núcleo (lo pasa quien entrega la señal), con `FRAME_RIP` y `FRAME_RAX` dentro.
    unsafe {
        let cur = super::current_raw();
        if cur.is_null() { return None; }
        let rewound = (*cur).eintr_restart_rip;
        if rewound == 0 { return None; }
        let f = frame_rsp as *mut u64;
        if core::ptr::read_unaligned(f.add(FRAME_RIP / 8)) != rewound { return None; }
        (*cur).eintr_restart_rip = 0;
        core::ptr::write_unaligned(f.add(FRAME_RIP / 8), rewound + 2);
        core::ptr::write_unaligned(f.add(FRAME_RAX / 8), EINTR);
        REWOUND_WAITS_CANCELLED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }
    Some(EINTR)
}

/// [T-254] Esperas rebobinadas que un manejador dio por terminadas (diagnóstico).
pub static REWOUND_WAITS_CANCELLED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// SIGKILL: termina el proceso en curso (no vuelve si tiene pid).
fn matar_por_sigkill() {
    restaurar_mascara_suspendida();
    let pid = current_process_pid();
    consume_signal(SIGKILL);
    stat_bump(2);
    { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
        crate::drivers::serial::write_str("[SIG] SIGKILL -> terminacion PID ");
        crate::drivers::serial::write_usize(pid as usize);
        crate::drivers::serial::write_str("\n");
    }
    if pid != 0 {
        terminate_current(SIGKILL, pid);
    }
}

/// [T-211] Sólo SIGKILL, para un marco de Ring 3 cuya syscall se va a repetir
/// (las demás señales las decide la propia syscall al reejecutarse).
pub fn entregar_sigkill(frame_rsp: u64) -> bool {
    if frame_rsp < 0x1000 { return false; }
    let saved_cs = unsafe { core::ptr::read_unaligned((frame_rsp as *const u64).add(FRAME_CS / 8)) };
    if (saved_cs & 3) != 3 { return false; }
    let pending = unsafe {
        let p = super::current_raw();
        if p.is_null() { return false; }
        core::ptr::read_volatile(core::ptr::addr_of!((*p).sig_pending))
    };
    if pending & (1u64 << SIGKILL) == 0 { return false; }
    matar_por_sigkill();
    true
}

/// Lee el RAX guardado del frame (necesario tras `rt_sigreturn`, porque el
/// stub de ensamblador reescribe RAX con el valor devuelto por el despachador).
pub fn frame_rax(frame_rsp: u64) -> u64 {
    if frame_rsp < 0x1000 {
        return 0;
    }
    unsafe { core::ptr::read_unaligned((frame_rsp as *const u64).add(FRAME_RAX / 8)) }
}

fn current_process_pid() -> u64 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.pid).unwrap_or(0)
}

fn consume_signal(sig: u32) {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        super::temporizadores::al_consumir(p, sig); // [2.2.0] fija el rebase de timer_getoverrun
        // [CICLO 48] Senal de tiempo real: se retira la instancia mas antigua
        // de la cola FIFO; si quedan mas instancias el bit sigue pendiente.
        if sig >= 32 {
            let n = p.sig_rt_n as usize;
            if let Some(pos) = p.sig_rt_cola[..n].iter().position(|e| e.0 as u32 == sig) {
                for i in pos..n.saturating_sub(1) { p.sig_rt_cola[i] = p.sig_rt_cola[i + 1]; }
                p.sig_rt_n = (n - 1) as u8;
                if p.sig_rt_cola[..n - 1].iter().any(|e| e.0 as u32 == sig) {
                    return;
                }
            }
        }
        p.sig_pending &= !(1u64 << sig);
    }
}

/// [CICLO 48] sigwaitinfo/sigtimedwait: toma la senal pendiente de menor
/// numero dentro de `set` (la consume, con su instancia RT) y devuelve su origen.
pub fn tomar_pendiente(set: u64) -> Option<(u32, super::types::SigOrigen)> {
    let elegida = {
        let guard = PROCESS_TABLE.lock();
        let p = guard.current_process_ref()?;
        let cand = p.sig_pending & set & !(1u64 << SIGKILL) & !(1u64 << SIGSTOP);
        if cand == 0 { return None; }
        let sig = cand.trailing_zeros();
        (sig, origen_para(p, sig))
    };
    consume_signal(elegida.0);
    Some(elegida)
}

pub fn pendientes_y_bloqueadas() -> (u64, u64) {
    let guard = PROCESS_TABLE.lock();
    match guard.current_process_ref() { Some(p) => (p.sig_pending, p.sig_blocked), None => (0, 0) }
}

/// [CICLO 48] Origen que vera el manejador: para senales RT, la instancia mas
/// antigua de la cola; para el resto, el ultimo emisor registrado.
fn origen_para(p: &Process, sig: u32) -> super::types::SigOrigen {
    if sig >= 32 {
        let n = p.sig_rt_n as usize;
        if let Some(e) = p.sig_rt_cola[..n].iter().find(|e| e.0 as u32 == sig) { return e.1; }
    }
    p.sig_src[sig as usize]
}

/// Inyecta una señal en la cola de pendientes de un proceso concreto.
pub fn raise_for_pid(pid: u64, sig: u32) -> bool {
    raise_for_pid_info(pid, sig, SI_USER, 0)
}

/// [CICLO 48] Emite `sig` a `pid` registrando el origen (`si_code`, `si_value`,
/// PID emisor) que recibira un manejador SA_SIGINFO.
pub fn raise_for_pid_info(pid: u64, sig: u32, code: i32, value: u64) -> bool {
    raise_for_pid_res(pid, sig, code, value) == 0
}

/// Variante con codigo de error: 0, -ESRCH (no existe) o -EAGAIN (cola de
/// senales de tiempo real llena, como exige POSIX para `sigqueue`).
pub fn raise_for_pid_res(pid: u64, sig: u32, code: i32, value: u64) -> i32 {
    if sig == 0 || sig > 63 {
        return -22;
    }
    let emisor = crate::arch::percpu::pid_actual() as u32;
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *mut Process;
            if (*proc).pid == pid && (*proc).state != ProcessState::Dead {
                // [CONTROL DE TRABAJOS] SIGCONT reanuda un proceso detenido por
                // señal (no por el trazador) y anula las paradas pendientes;
                // las señales de parada anulan un SIGCONT pendiente (POSIX 2.4.3).
                let stop_mask = (1u64 << SIGSTOP) | (1u64 << SIGTSTP) | (1u64 << SIGTTIN) | (1u64 << SIGTTOU);
                if sig == SIGCONT {
                    (*proc).sig_pending &= !stop_mask;
                    let parada_por_senal = matches!((*proc).stop_signal as u32, SIGSTOP | SIGTSTP | SIGTTIN | SIGTTOU);
                    if (*proc).state == ProcessState::Stopped && parada_por_senal {
                        (*proc).state = ProcessState::Ready;
                        (*proc).stop_signal = 0;
                        (*proc).stop_reported = true;
                        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                            crate::drivers::serial::write_str("[JOB] SIGCONT -> PID ");
                            crate::drivers::serial::write_usize(pid as usize);
                            crate::drivers::serial::write_str(" reanudado\n");
                        }
                    }
                } else if (stop_mask >> sig) & 1 == 1 {
                    (*proc).sig_pending &= !(1u64 << SIGCONT);
                } else if sig == SIGKILL && (*proc).state == ProcessState::Stopped {
                    (*proc).state = ProcessState::Ready; // un detenido también debe poder morir
                }
                let inmutable = sig == SIGKILL || sig == SIGSTOP;
                let desbloqueada = inmutable || (*proc).sig_blocked & (1u64 << sig) == 0;
                let interrumpe = disposicion_interrumpe(sig, (*proc).sig_actions[sig as usize]);
                // [T-006] Durante sigsuspend o la espera poll/ppoll, una señal
                // ignorada y desbloqueada no debe llenar la FIFO RT mientras se
                // espera otro evento. SIGCONT ya aplicó su acción arriba. Si
                // está bloqueada se conserva para sigtimedwait; no cambiar aquí
                // la política general de señales fuera de estas esperas.
                if (*proc).sig_suspend_activo && desbloqueada && !interrumpe {
                    return 0;
                }
                let origen = super::types::SigOrigen { pid: emisor, uid: 0, code, value };
                if sig >= 32 {
                    let n = (*proc).sig_rt_n as usize;
                    if n >= super::types::SIG_RT_COLA_MAX { return -11; } // -EAGAIN
                    (*proc).sig_rt_cola[n] = (sig as u8, origen);
                    (*proc).sig_rt_n = (n + 1) as u8;
                }
                (*proc).sig_pending |= 1u64 << sig;
                (*proc).sig_src[sig as usize] = origen;
                // `sigsuspend` (y la espera poll/ppoll) puede ceder la CPU con
                // sleep_until=0. Una señal entregable lo despierta; las señales
                // bloqueadas/ignoradas no interrumpen.
                // La tabla está bloqueada y el planificador respeta en_cpu.
                if (*proc).sig_suspend_activo && (*proc).state == ProcessState::Blocked &&
                    desbloqueada && interrumpe &&
                    (*proc).pid != crate::arch::percpu::pid_actual() {
                    (*proc).state = ProcessState::Ready;
                }
                // Un SIGKILL externo dirigido al líder que ya hizo exit(2)
                // debe despertar su espera en Ring 0 y conservar la semántica
                // fatal de la señal; no es el SIGKILL interno de cierre.
                if sig == SIGKILL && !(*proc).es_hilo && (*proc).lider_salio {
                    (*proc).salir_solo = false;
                    if (*proc).state == ProcessState::Blocked {
                        (*proc).state = ProcessState::Ready;
                        (*proc).sleep_until = 0;
                    }
                }
                // [T-190, RFC-0025] Espera interrumpible sin plazo (`SYS_RECV`,
                // `waitpid`, lectura de la consola, futex): una señal entregable
                // la despierta al momento; SIGKILL siempre. Antes ninguna señal
                // lo hacía (`sleep_until` 0) y `kill -9` dejaba al proceso
                // `Blocked` para siempre. Las de parada con la acción por defecto
                // no despiertan (el proceso se detiene al despertar por otra
                // causa, como hasta ahora). Las esperas internas no llevan la
                // marca y ninguna señal las toca.
                let parada_por_defecto = (stop_mask >> sig) & 1 == 1
                    && (sig == SIGSTOP || (*proc).sig_actions[sig as usize] == SIG_DFL);
                let despierta = match (*proc).espera_interrumpible {
                    ESPERA_SENAL => desbloqueada && interrumpe && !parada_por_defecto,
                    ESPERA_MATABLE => sig == SIGKILL,
                    _ => false,
                };
                if despierta && (*proc).state == ProcessState::Blocked
                    && (*proc).pid != crate::arch::percpu::pid_actual() {
                    crate::syscall::futex::vaciar_si_libre(pid);
                    (*proc).espera_interrumpible = crate::process::ESPERA_NO;
                    (*proc).sleep_until = 0;
                    (*proc).state = ProcessState::Ready;
                }
                // [CONTROL DE TRABAJOS] Un proceso dormido en `sleep` debe
                // reaccionar al instante a las señales de parada/terminación:
                // se interrumpe el sueño y la señal se entrega al volver del syscall.
                if sig != SIGCONT && sig != SIGCHLD && sig != SIGURG && sig != SIGWINCH
                    && (*proc).state == ProcessState::Blocked && (*proc).sleep_until > 0
                    && (*proc).pid != crate::arch::percpu::pid_actual() {
                    (*proc).sleep_until = 0;
                    (*proc).state = ProcessState::Ready;
                }
                return 0;
            }
        }
    }
    -3
}

/// [CONTROL DE TRABAJOS] Acceso a la terminal desde un grupo que no es el de
/// primer plano (POSIX 11.1.4): devuelve `None` si el acceso está permitido;
/// si no, envía `sig` (SIGTTIN/SIGTTOU) a todo el grupo del proceso en curso y
/// devuelve `Some(-EINTR)`; si la señal está ignorada o bloqueada, `Some(-EIO)`.
pub fn tty_access_check(sig: u32) -> Option<i64> {
    let fg = crate::process::fg_pgid();
    if fg == 0 { return None; }
    let (pid, pgid, ignorada) = {
        let guard = PROCESS_TABLE.lock();
        match guard.current_process_ref() {
            Some(p) => (p.pid, p.pgid, p.sig_actions[sig as usize] == SIG_IGN || (p.sig_blocked >> sig) & 1 == 1),
            None => return None,
        }
    };
    if pgid == fg || pgid == 0 { return None; }
    // Si el grupo de primer plano ya no tiene procesos vivos (p. ej. el hijo
    // terminó y el shell recupera la terminal), el acceso se permite.
    let fg_vivos = {
        let guard = PROCESS_TABLE.lock();
        guard.processes.iter().filter(|p| unsafe {
            let q = p.as_ptr() as *const Process;
            (*q).pgid == fg && (*q).pid != 0 && (*q).state != ProcessState::Dead && (*q).state != ProcessState::Zombie
        }).count()
    };
    if fg_vivos == 0 { return None; }
    // Señal ignorada/bloqueada: tcsetpgrp se permite (POSIX); la lectura falla con EIO.
    if ignorada { return if sig == SIGTTOU { None } else { Some(-5) }; }
    let n = kill_matching(-(pgid as i64), sig as i32, pgid).unwrap_or(0);
    crate::drivers::serial::write_str(if sig == SIGTTIN { "[TTY] lectura desde segundo plano -> SIGTTIN al grupo " } else { "[TTY] tcsetpgrp desde segundo plano -> SIGTTOU al grupo " });
    crate::drivers::serial::write_usize(pgid as usize);
    crate::drivers::serial::write_str(" (PID ");
    crate::drivers::serial::write_usize(pid as usize);
    crate::drivers::serial::write_str(", ");
    crate::drivers::serial::write_usize(n);
    crate::drivers::serial::write_str(" procesos)\n");
    Some(-4)
}

/// Emite una señal al proceso en curso (usado por SIGPIPE / SIGALRM / SIGSEGV).
pub fn raise_current(sig: u32) {
    if sig == 0 || sig > 63 {
        return;
    }
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        p.sig_pending |= 1u64 << sig;
        p.sig_src[sig as usize] = super::types::SigOrigen { pid: 0, uid: 0, code: SI_KERNEL, value: 0 };
    }
}

/// Emite `SIGCHLD` al progenitor de un hijo recién terminado.
pub fn raise_sigchld_to_parent(parent_pid: u64) {
    if parent_pid == 0 {
        return;
    }
    if raise_for_pid(parent_pid, SIGCHLD) {
        stat_bump(7);
    }
}

/// Disposición actual de una señal para el proceso en curso.
pub fn current_disposition(sig: u32) -> usize {
    if sig == 0 || sig as usize >= NSIG {
        return SIG_DFL;
    }
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.sig_actions[sig as usize]).unwrap_or(SIG_DFL)
}

// ─────────────────────────────────────────────────────────────────────────────
//  SIGSEGV / SIGFPE desde excepciones de CPU
// ─────────────────────────────────────────────────────────────────────────────
/// Intenta entregar `sig` al proceso en curso desde un manejador de excepción.
///
/// `sig_rip` / `sig_rsp` / `sig_rflags` corresponden al contexto capturado por
/// la excepción y los registros generales provienen del `crash_frame` (que se
/// captura antes de que el stub de ensamblador altere cualquier registro).
/// Devuelve `true` si el proceso dispone de un manejador de usuario y el
/// contexto fue reencauzado hacia él.
#[allow(clippy::too_many_arguments)]
/// [T-020] ¿El proceso actual tiene un manejador de usuario (ni SIG_DFL ni SIG_IGN) para `sig`?
pub fn tiene_manejador(sig: u32) -> bool {
    if sig as usize >= 64 { return false; }
    let guard = PROCESS_TABLE.lock();
    match guard.current_process_ref() {
        Some(p) => p.sig_actions[sig as usize] > SIG_IGN,
        None => false,
    }
}

pub fn deliver_from_exception(
    sig: u32,
    sig_rip: u64,
    sig_rsp: u64,
    sig_rflags: u64,
    rax: u64, rbx: u64, rcx: u64, rdx: u64, rsi: u64, rdi: u64,
    r8: u64, r9: u64, r10: u64, r11: u64, r12: u64, r13: u64, r14: u64,
    r15: u64, rbp: u64,
    fallo: InfoFallo,
) -> bool {
    let frame_rsp = match current_saved_frame() {
        Some(v) => v,
        None => return false,
    };
    let f = frame_rsp as *mut u64;

    // Sólo contexto de Ring 3 puede reencauzarse a un manejador de usuario.
    let saved_cs = unsafe { core::ptr::read_unaligned(f.add(FRAME_CS / 8)) };
    if (saved_cs & 3) != 3 || sig_rsp < 0x1000 {
        return false;
    }

    // Relleno del frame con el contexto exacto de la excepción.
    unsafe {
        core::ptr::write_unaligned(f.add(FRAME_RIP / 8), sig_rip);
        core::ptr::write_unaligned(f.add(FRAME_RSP / 8), sig_rsp);
        core::ptr::write_unaligned(f.add(FRAME_RFLAGS / 8), sig_rflags);
        core::ptr::write_unaligned(f.add(FRAME_RAX / 8), rax);
        core::ptr::write_unaligned(f.add(FRAME_RCX / 8), rcx);
        core::ptr::write_unaligned(f.add(FRAME_RDX / 8), rdx);
        core::ptr::write_unaligned(f.add(FRAME_RSI / 8), rsi);
        core::ptr::write_unaligned(f.add(FRAME_RDI / 8), rdi);
        core::ptr::write_unaligned(f.add(FRAME_R8 / 8), r8);
        core::ptr::write_unaligned(f.add(FRAME_R9 / 8), r9);
        core::ptr::write_unaligned(f.add(FRAME_R10 / 8), r10);
        core::ptr::write_unaligned(f.add(FRAME_R11 / 8), r11);
        core::ptr::write_unaligned(f.add(FRAME_RBX / 8), rbx);
        core::ptr::write_unaligned(f.add(FRAME_RBP / 8), rbp);
        core::ptr::write_unaligned(f.add(FRAME_R12 / 8), r12);
        core::ptr::write_unaligned(f.add(FRAME_R13 / 8), r13);
        core::ptr::write_unaligned(f.add(FRAME_R14 / 8), r14);
        core::ptr::write_unaligned(f.add(FRAME_R15 / 8), r15);
    }

    let (handler, sa_mask, old_blocked, sa_flags, restorer) = {
        let guard = PROCESS_TABLE.lock();
        match guard.current_process_ref() {
            Some(p) => (p.sig_actions[sig as usize], p.sig_masks[sig as usize], p.sig_blocked,
                        p.sig_flags[sig as usize] as u64, p.sig_restorers[sig as usize]),
            None => return false,
        }
    };

    if handler == SIG_IGN {
        consume_signal(sig);
        stat_bump(1);
        return true;
    }
    if handler <= SIG_IGN {
        return false; // SIG_DFL -> el llamador aplica la acción por defecto
    }

    match setup_user_handler(frame_rsp, sig, handler as u64, sa_mask, old_blocked, old_blocked, Some(rax), sa_flags, restorer, Some(fallo)) {
        Ok(true) => {
            consume_signal(sig);
            stat_bump(0);
            stat_bump(5);
            true
        }
        _ => false,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  rt_sigreturn — restauración del contexto tras el manejador
// ─────────────────────────────────────────────────────────────────────────────
/// Restaura el contexto de usuario desde el `SigFrame` apuntado por `user_rsp`.
///
/// Se emplea tanto desde el trampolín de #PF como desde la llamada al sistema
/// `rt_sigreturn` explícita. Escribe los registros salvados de vuelta en el
/// frame de kernel del proceso en curso.
pub fn sigreturn_restore(user_rsp: u64) -> Result<(), i32> {
    if user_rsp < 0x1000 || user_rsp >= USER_STACK_TOP as u64 || (user_rsp & 7) != 0 {
        return Err(-14); // -EFAULT
    }
    // El manejador puede haber ajustado RSP en su prólogo antes de invocar
    // rt_sigreturn de forma explícita; se tolera una ventana de hasta 64 bytes
    // por encima del puntero indicado buscando la marca del SigFrame.
    let mut frame_ptr = 0u64;
    for off in 0..=8u64 {
        let cand = user_rsp + off * 8;
        if let Some(v) = uread_u64(cand) {
            if v == SIGFRAME_MAGIC {
                frame_ptr = cand;
                break;
            }
        }
    }
    if frame_ptr == 0 {
        return Err(-22); // -EINVAL: no hay frame de señales válido
    }

    let frame_rsp = match current_saved_frame() {
        Some(v) => v,
        None => return Err(-14), // -EFAULT: sin marco de usuario guardado
    };

    // Lectura del frame de señales del usuario
    if !crate::mem::paging::is_user_range_safe(frame_ptr as usize, SIGFRAME_SIZE) {
        return Err(-14);
    }
    let mut sf = unsafe { core::ptr::read_unaligned(frame_ptr as *const SigFrame) };

    // [b191] El contexto autoritativo es el `ucontext_t` (el manejador puede haber cambiado
    // RIP —continuaciones del JVM—, RSP o cualquier registro); los XMM vuelven al frame.
    let uc_ptr = sf.reserved;
    if uc_ptr != 0 && uc_ptr < USER_STACK_TOP as u64
        && crate::mem::paging::is_user_range_safe(uc_ptr as usize, UCONTEXT_SIZE)
    {
        let r = |i: usize| -> u64 {
            let mut b = [0u8; 8];
            unsafe { core::ptr::copy_nonoverlapping((uc_ptr as usize + UC_GREGS + i * 8) as *const u8, b.as_mut_ptr(), 8); }
            u64::from_ne_bytes(b)
        };
        sf.r8 = r(REG_R8); sf.r9 = r(REG_R8 + 1); sf.r10 = r(REG_R8 + 2); sf.r11 = r(REG_R8 + 3);
        sf.r12 = r(REG_R8 + 4); sf.r13 = r(REG_R8 + 5); sf.r14 = r(REG_R8 + 6); sf.r15 = r(REG_R8 + 7);
        sf.rdi = r(REG_RDI); sf.rsi = r(REG_RSI); sf.rbp = r(REG_RBP); sf.rbx = r(REG_RBX);
        sf.rdx = r(REG_RDX); sf.rax = r(REG_RAX); sf.rcx = r(REG_RCX); sf.rsp = r(REG_RSP);
        sf.rip = r(REG_RIP);
        // RFLAGS: sólo bits modificables por el usuario (CF PF AF ZF SF TF DF OF) + IF forzado
        sf.rflags = (r(REG_EFL) & 0x0000_0CD5) | 0x202;
        let mut m = [0u8; 8];
        unsafe { core::ptr::copy_nonoverlapping((uc_ptr as usize + UC_SIGMASK) as *const u8, m.as_mut_ptr(), 8); }
        sf.old_blocked = u64::from_ne_bytes(m);
        let fp = r((UC_FPSTATE_PTR - UC_GREGS) / 8);
        if fp != 0 && crate::mem::paging::is_user_range_safe(fp as usize, 512) {
            // [2.1.1] x87/MXCSR/YMM saneados con XRSTOR; los XMM bajos, al marco.
            let mut n = crate::arch::fpu::tam_senal();
            if !crate::mem::paging::is_user_range_safe(fp as usize, n) { n = 512; }
            // [2.2.0] En el montículo: con AVX-512 el área ocupa 3 KiB y
            // `restaurar_de_senal` usa otro tanto de la pila del núcleo.
            let mut buf = alloc::vec![0u8; crate::arch::fpu::TAM_AREA + 4];
            let n = n.min(buf.len());
            unsafe {
                core::ptr::copy_nonoverlapping(fp as *const u8, buf.as_mut_ptr(), n);
                crate::arch::fpu::restaurar_de_senal(&buf[..n]);
                core::ptr::copy_nonoverlapping((fp as usize + FX_XMM) as *const u8, frame_rsp as *mut u8, 256);
            }
        }
    }

    let f = frame_rsp as *mut u64;
    unsafe {
        core::ptr::write_unaligned(f.add(FRAME_RIP / 8), sf.rip);
        core::ptr::write_unaligned(f.add(FRAME_RSP / 8), sf.rsp);
        core::ptr::write_unaligned(f.add(FRAME_RFLAGS / 8), sf.rflags);
        core::ptr::write_unaligned(f.add(FRAME_RAX / 8), sf.rax);
        core::ptr::write_unaligned(f.add(FRAME_RCX / 8), sf.rcx);
        core::ptr::write_unaligned(f.add(FRAME_RDX / 8), sf.rdx);
        core::ptr::write_unaligned(f.add(FRAME_RSI / 8), sf.rsi);
        core::ptr::write_unaligned(f.add(FRAME_RDI / 8), sf.rdi);
        core::ptr::write_unaligned(f.add(FRAME_R8 / 8), sf.r8);
        core::ptr::write_unaligned(f.add(FRAME_R9 / 8), sf.r9);
        core::ptr::write_unaligned(f.add(FRAME_R10 / 8), sf.r10);
        core::ptr::write_unaligned(f.add(FRAME_R11 / 8), sf.r11);
        core::ptr::write_unaligned(f.add(FRAME_RBX / 8), sf.rbx);
        core::ptr::write_unaligned(f.add(FRAME_RBP / 8), sf.rbp);
        core::ptr::write_unaligned(f.add(FRAME_R12 / 8), sf.r12);
        core::ptr::write_unaligned(f.add(FRAME_R13 / 8), sf.r13);
        core::ptr::write_unaligned(f.add(FRAME_R14 / 8), sf.r14);
        core::ptr::write_unaligned(f.add(FRAME_R15 / 8), sf.r15);
    }

    // Restauración de la máscara de bloqueo previa a la entrega
    {
        let guard = PROCESS_TABLE.lock();
        if let Some(p) = guard.current_process_ref() {
            p.sig_blocked = sf.old_blocked & !((1u64 << SIGKILL) | (1u64 << SIGSTOP));
        }
    }

    // Invalidación del frame para impedir dobles restauraciones
    let _ = uwrite_u64(frame_ptr, 0);

    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
//  API POSIX (sigprocmask / sigpending / sigaction / alarm)
// ─────────────────────────────────────────────────────────────────────────────
pub fn current_sig_pending() -> u64 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.sig_pending).unwrap_or(0)
}

/// [T-005b, defecto 29] ¿Hay una señal pendiente que de verdad interrumpa una
/// syscall bloqueante? Cuenta sólo las no bloqueadas y cuya disposición NO es
/// ignorarla (SIG_IGN, o SIG_DFL en SIGCHLD/SIGURG/SIGWINCH/SIGCONT). Antes un
/// `read` bloqueado en una tubería salía del bucle con cualquier `sig_pending`
/// (p. ej. el SIGCHLD que recibe rustc cuando termina el enlazador) y devolvía
/// 0 bytes: EOF falso con escritores vivos; el hilo ctrl-c de rustc moría con
/// "Critical system error while waiting for Ctrl-C". SIGKILL/SIGSTOP siempre cuentan.
pub fn senal_interrumpe() -> bool { senal_interrumpe_fuera_de(0) }

/// Como `senal_interrumpe`, salvo las señales que una espera consume por sí
/// misma. SIGKILL/SIGSTOP se consideran siempre, incluso si aparecen en ese
/// conjunto: nunca se bloquean ni pueden consumirse mediante sigtimedwait.
pub fn senal_interrumpe_fuera_de(excluir: u64) -> bool {
    let guard = PROCESS_TABLE.lock();
    senal_interrumpe_guardada(&guard, excluir)
}

/// [FIX EXIT-DEADLOCK-2] Variante para contextos que YA tienen la tabla
/// tomada (el re-escaneo atómico de `sys_waitpid`). Misma lógica, sin tocar
/// el cerrojo.
pub fn senal_interrumpe_guardada(
    guard: &crate::process::ProcessTable, excluir: u64,
) -> bool {
    let p = match guard.current_process_ref() { Some(p) => p, None => return false };
    let mut set = p.sig_pending & !p.sig_blocked & !excluir;
    set |= p.sig_pending & ((1u64 << SIGKILL) | (1u64 << SIGSTOP));
    while set != 0 {
        let sig = set.trailing_zeros();
        set &= !(1u64 << sig);
        if sig as usize >= NSIG { continue; }
        let disp = p.sig_actions[sig as usize];
        if disposicion_interrumpe(sig, disp) { return true; }
    }
    false
}

pub fn current_sig_consume(mask: u64) -> Option<u32> {
    let guard = PROCESS_TABLE.lock();
    if let Some(proc) = guard.current_process_ref() {
        for sig in 1..=63u64 {
            if (mask & (1u64 << sig)) != 0 && (proc.sig_pending & (1u64 << sig)) != 0 {
                proc.sig_pending &= !(1 << sig);
                super::temporizadores::al_consumir(proc, sig as u32);
                return Some(sig as u32);
            }
        }
    }
    None
}

pub fn kill_matching(target_pid: i64, sig: i32, cur_pgid: u64) -> Result<usize, i32> {
    if sig < 0 || sig > 63 { return Err(-22); } // -EINVAL
    let mut matched_pids = alloc::vec::Vec::new();
    {
        let guard = PROCESS_TABLE.lock();
        for p in &guard.processes {
            unsafe {
                let proc = p.as_ptr();
                if (*proc).state != ProcessState::Dead && (*proc).pid != 0 {
                    let matches = if target_pid > 0 {
                        (*proc).pid == target_pid as u64
                    } else if target_pid == 0 {
                        (*proc).pgid == cur_pgid
                    } else if target_pid == -1 {
                        (*proc).pid > 1
                    } else {
                        (*proc).pgid == (-target_pid) as u64
                    };

                    if matches {
                        matched_pids.push((*proc).pid);
                    }
                }
            }
        }
    }

    if matched_pids.is_empty() {
        return Err(-3); // -ESRCH
    }

    if sig == 0 {
        return Ok(matched_pids.len()); // comprobación de existencia
    }

    // Toda señal (no sólo SIGKILL/SIGTERM) queda pendiente para su entrega.
    let mut delivered = 0usize;
    for pid in matched_pids.iter() {
        if raise_for_pid(*pid, sig as u32) {
            delivered += 1;
        }
    }
    if delivered == 0 {
        return Err(-3);
    }
    Ok(delivered)
}

// ─────────────────────────────────────────────────────────────────────────────
//  [T-162, RFC-0025] Señales enviadas desde Ring 3: permiso y pid 1
// ─────────────────────────────────────────────────────────────────────────────
// Antes `kill` y las demás vías de envío no miraban credenciales: cualquier
// usuario detenía o mataba procesos de root, y `kill(-1, 9)` desde un uid sin
// privilegios alcanzaba a todo el sistema salvo al pid 1. Ahora, como
// `check_kill_permission` de Linux:
//
// * se puede señalar al propio grupo de hilos; root (euid 0) a cualquiera; y si
//   no, el uid real o efectivo del emisor debe coincidir con el uid real o
//   guardado del objetivo. Si no, `EPERM`, también con la señal 0.
// * `SIGCONT` vale dentro de la misma sesión aunque los uid no coincidan.
// * El pid 1 descarta las señales para las que no instaló manejador
//   (`SIGNAL_UNKILLABLE`), también las de root y también SIGKILL y SIGSTOP:
//   la llamada da 0 y la señal ni se encola.
//
// `kill_matching` sigue sin comprobar nada: la usan el núcleo (la terminal con
// ISIG, el control de trabajos) y `PTRACE_KILL`, que ya pasó la regla de ptrace.

/// Credenciales del emisor que mira la regla.
#[derive(Clone, Copy)]
struct EmisorSenal {
    pid: u64,
    tgid: u64,
    uid: u32,
    euid: u32,
    sid: u64,
    pgid: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VeredictoSenal {
    Entregar,
    Descartar,
    Denegar,
}

fn emisor_senal(guard: &super::ProcessTable) -> Option<EmisorSenal> {
    guard.current_process_ref().map(|p| EmisorSenal {
        pid: p.pid, tgid: p.tgid, uid: p.uid, euid: p.euid, sid: p.sid, pgid: p.pgid,
    })
}

/// El propio grupo de hilos (por pid si algún `tgid` no está puesto).
fn mismo_grupo(e: &EmisorSenal, t: &Process) -> bool {
    t.pid == e.pid || (e.tgid != 0 && t.tgid == e.tgid)
}

fn veredicto_senal(e: &EmisorSenal, t: &Process, sig: u32) -> VeredictoSenal {
    let permitido = mismo_grupo(e, t)
        || e.euid == 0
        || e.euid == t.suid || e.euid == t.uid
        || e.uid == t.suid || e.uid == t.uid
        || (sig == SIGCONT && t.sid == e.sid);
    if !permitido {
        return VeredictoSenal::Denegar;
    }
    // Pid 1 sin manejador: se descarta, salvo si la tiene bloqueada (Linux
    // tampoco ignora una señal bloqueada: el manejador puede cambiar antes de
    // desbloquearla). SIGKILL y SIGSTOP no se pueden bloquear.
    if sig != 0 && t.pid == 1 && (sig as usize) < NSIG && t.sig_actions[sig as usize] <= SIG_IGN {
        let bloqueable = sig != SIGKILL && sig != SIGSTOP;
        if !(bloqueable && (t.sig_blocked >> sig) & 1 == 1) {
            return VeredictoSenal::Descartar;
        }
    }
    VeredictoSenal::Entregar
}

/// Una señal de usuario a un pid concreto: `Ok(true)` hay que entregarla,
/// `Ok(false)` se descarta (pid 1 sin manejador), `Err(-EPERM)` o `Err(-ESRCH)`.
/// Sin proceso en curso (contexto del núcleo) no hay restricción.
pub fn comprobar_senal_usuario(pid: u64, sig: u32) -> Result<bool, i32> {
    let guard = PROCESS_TABLE.lock();
    let e = match emisor_senal(&guard) {
        Some(e) => e,
        None => return Ok(true),
    };
    for p in &guard.processes {
        let t = unsafe { &*p.as_ptr() };
        if t.pid == pid && t.state != ProcessState::Dead {
            return match veredicto_senal(&e, t, sig) {
                VeredictoSenal::Entregar => Ok(true),
                VeredictoSenal::Descartar => Ok(false),
                VeredictoSenal::Denegar => Err(-1), // -EPERM
            };
        }
    }
    Err(-3) // -ESRCH
}

/// [T-173, RFC-0025] `SYS_SEND` (IPC nativa) con la regla de credenciales de
/// `kill`, sin las excepciones propias de las señales (SIGCONT dentro de la
/// sesión, el pid 1): el propio grupo de hilos, root, o el uid real o efectivo
/// del emisor igual al real o al guardado del destino. Si no, `EPERM`. Un
/// destino que no existe sigue su camino de siempre (`ipc::send` da `ESRCH`).
/// Sin proceso actual, falla cerrado.
pub fn comprobar_envio_ipc(dst_pid: u64) -> Result<(), i64> {
    let guard = PROCESS_TABLE.lock();
    let e = match emisor_senal(&guard) {
        Some(e) => e,
        None => return Err(-1), // -EPERM
    };
    for p in &guard.processes {
        let t = unsafe { &*p.as_ptr() };
        if t.pid == dst_pid && t.state != ProcessState::Dead {
            let permitido = mismo_grupo(&e, t)
                || e.euid == 0
                || e.euid == t.suid || e.euid == t.uid
                || e.uid == t.suid || e.uid == t.uid;
            return if permitido { Ok(()) } else { Err(-1) }; // -EPERM
        }
    }
    Ok(())
}

/// `kill(2)` desde Ring 3. Un pid o un grupo: basta con un destinatario
/// alcanzado; si ninguno lo es, el último error (`EPERM` si faltó permiso).
/// `-1`: todos salvo el pid 1 y el propio grupo de hilos; los que no se
/// pueden señalar se saltan sin error, como `kill_something_info` de Linux.
pub fn kill_desde_usuario(target_pid: i64, sig: i32) -> Result<usize, i32> {
    if sig < 0 || sig > 63 { return Err(-22); } // -EINVAL
    let sigu = sig as u32;
    let mut candidatos: alloc::vec::Vec<(u64, VeredictoSenal)> = alloc::vec::Vec::new();
    {
        let guard = PROCESS_TABLE.lock();
        let e = emisor_senal(&guard);
        let cur_pgid = e.map(|e| e.pgid).unwrap_or(0);
        for p in &guard.processes {
            let t = unsafe { &*p.as_ptr() };
            if t.state == ProcessState::Dead || t.pid == 0 { continue; }
            let coincide = if target_pid > 0 {
                t.pid == target_pid as u64
            } else if target_pid == 0 {
                t.pgid == cur_pgid
            } else if target_pid == -1 {
                t.pid > 1 && e.map_or(true, |e| !mismo_grupo(&e, t))
            } else {
                t.pgid == (-target_pid) as u64
            };
            if coincide {
                let v = match e { Some(e) => veredicto_senal(&e, t, sigu), None => VeredictoSenal::Entregar };
                candidatos.push((t.pid, v));
            }
        }
    }
    if candidatos.is_empty() { return Err(-3); } // -ESRCH
    let entregar = |pid: u64| sig == 0 || raise_for_pid(pid, sigu);
    if target_pid == -1 {
        let mut alcanzados = 0usize;
        let mut error = 0i32;
        for &(pid, v) in candidatos.iter() {
            match v {
                VeredictoSenal::Denegar => {}
                VeredictoSenal::Descartar => alcanzados += 1,
                VeredictoSenal::Entregar => if entregar(pid) { alcanzados += 1 } else { error = -3 },
            }
        }
        return if error == 0 { Ok(alcanzados) } else { Err(error) };
    }
    let mut alcanzados = 0usize;
    let mut ultimo = -3i32;
    for &(pid, v) in candidatos.iter() {
        match v {
            VeredictoSenal::Denegar => ultimo = -1, // -EPERM
            VeredictoSenal::Descartar => alcanzados += 1,
            VeredictoSenal::Entregar => if entregar(pid) { alcanzados += 1 } else { ultimo = -3 },
        }
    }
    if alcanzados > 0 { Ok(alcanzados) } else { Err(ultimo) }
}

pub fn sigprocmask(how: i32, set: Option<u64>) -> Result<(u64, u64), i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    let old = cur.sig_blocked;
    if let Some(mut new_set) = set {
        new_set &= !((1u64 << SIGKILL) | (1u64 << SIGSTOP)); // inmutables
        match how {
            0 => cur.sig_blocked |= new_set,  // SIG_BLOCK
            1 => cur.sig_blocked &= !new_set, // SIG_UNBLOCK
            2 => cur.sig_blocked = new_set,   // SIG_SETMASK
            _ => return Err(-22),             // -EINVAL
        }
    }
    Ok((old, cur.sig_blocked))
}

pub fn sigpending() -> Result<u64, i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    Ok(cur.sig_pending & cur.sig_blocked)
}

/// Registra/consulta la disposición de una señal por la ABI nativa.
/// Una acción nativa no suministra restorer, por lo que usa el trampolín Portix.
pub fn sigaction(signum: i32, act: Option<(usize, u32, u64)>) -> Result<(usize, u32, u64), i32> {
    let act = act.map(|(handler, flags, mask)| (handler, flags, mask, 0));
    sigaction_con_restorer(signum, act).map(|(handler, flags, mask, _)| (handler, flags, mask))
}

/// Disposición compartida con el adaptador Linux. La máscara ya está en la
/// representación interna; el restorer se conserva también para consulta y fork.
pub fn sigaction_con_restorer(signum: i32, act: Option<(usize, u32, u64, usize)>)
    -> Result<(usize, u32, u64, usize), i32>
{
    if signum <= 0 || signum > 63 {
        return Err(-22); // -EINVAL; entrega de señal 64 aún no implementada
    }
    if act.is_some() && (signum == SIGKILL as i32 || signum == SIGSTOP as i32) {
        return Err(-22); // se permite consultar, pero no cambiar su disposición
    }
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    let i = signum as usize;
    let old = (cur.sig_actions[i], cur.sig_flags[i], cur.sig_masks[i], cur.sig_restorers[i]);
    if let Some((handler, flags, mask, restorer)) = act {
        cur.sig_actions[i] = handler;
        cur.sig_flags[i] = flags;
        cur.sig_masks[i] = mask & !((1u64 << SIGKILL) | (1u64 << SIGSTOP));
        cur.sig_restorers[i] = restorer;
    }
    Ok(old)
}

pub fn alarm(seconds: u32) -> u32 {
    let now = crate::time::pit::ticks();
    let guard = PROCESS_TABLE.lock();
    if let Some(proc) = guard.current_process_ref() {
        let prev_rem = if proc.alarm_ticks > 0 && proc.alarm_ticks > now {
            ((proc.alarm_ticks - now + 99) / 100) as u32
        } else {
            0
        };
        proc.itimer_real_intervalo = 0; // alarm = ITIMER_REAL sin intervalo
        if seconds == 0 {
            proc.alarm_ticks = 0;
        } else {
            proc.alarm_ticks = now.wrapping_add((seconds as u64) * 100);
        }
        prev_rem
    } else {
        0
    }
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
