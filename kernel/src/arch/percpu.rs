//! [T-025 E3a] Estado por CPU accesible por `gs:` (ver `isr.asm`, macros
//! `SWAPGS_*`). Los desplazamientos de los tres primeros campos son ABI con el
//! ensamblador: NO reordenar.
//!
//! - En Ring 0, `GS_BASE` apunta al `PerCpu` de la CPU actual y
//!   `KERNEL_GS_BASE` guarda el GS del usuario (0).
//! - En Ring 3 es al revés; `swapgs` los intercambia en cada entrada/salida.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const MSR_GS_BASE: u32 = 0xC000_0101;
const MSR_KERNEL_GS_BASE: u32 = 0xC000_0102;
pub const MAX_CPUS: usize = crate::arch::smp::MAX_CORES;

#[repr(C, align(64))]
pub struct PerCpu {
    /// +0  dirección de este mismo bloque (lo lee `actual()` con `mov gs:[0]`).
    pub self_ptr: u64,
    /// +8  cima de la pila de núcleo del proceso en ejecución en esta CPU
    ///     (la lee `syscall_entry`; igual que TSS.RSP0 de esta CPU).
    pub kernel_stack: AtomicU64,
    /// +16 RSP de usuario guardado por `syscall_entry` (antes era global).
    pub user_rsp: u64,
    /// +24 índice lógico de la CPU (0 = BSP).
    pub index: u64,
    /// +32 APIC ID.
    pub apic_id: u64,
    /// +40 PID del proceso en ejecución en esta CPU (0 = ninguno).
    pub pid_actual: AtomicU64,
    /// +48 [E3b] CS del frame de la última excepción en esta CPU (lo escriben
    ///     las macros ISR_* de `isr.asm`; antes `static mut exception_cs`).
    pub exception_cs: u64,
    /// +56 [E3b] pila del invocador de `enter_ring3_asm` en esta CPU (antes
    ///     `ring3_ret_rsp` global en `isr.asm`).
    pub ring3_ret_rsp: u64,
    /// +64 [E3b] ticks del temporizador LAPIC de esta CPU (sólo AP; el BSP
    ///     sigue con el PIT como reloj de planificación).
    pub ticks_lapic: AtomicU64,
    /// +72 [E3c] RDI original al entrar en una excepción con código de error
    ///     (ISR_ERR lo guarda antes del `pop rdi`; antes `crash_frame+72`, global
    ///     y por tanto una carrera entre dos CPUs con #PF a la vez).
    pub exception_rdi: u64,
    /// +80 [E3c] CR3 cargado en esta CPU (lo mantiene `paging::write_cr3`): sirve
    ///     para difundir el TLB shootdown sólo a quien comparte el espacio.
    pub cr3_actual: AtomicU64,
    /// +88 `wait_hlt_preemptible` en curso en esta CPU (IRQ0 puede expropiar en Ring 0).
    pub preempt_ok: AtomicBool,
    pub installed: AtomicBool,
    /// `schedule_tick` invocado desde una syscall (no desde IRQ0): el frame es el
    /// de la syscall (RAX = número, no el RAX del usuario) y las señales las
    /// entrega el propio retorno de la syscall con el resultado correcto.
    pub en_syscall: AtomicBool,
    /// [E3d] Proceso cuyo contexto esta CPU acaba de abandonar y que aún no
    /// puede reclamar otra CPU: su `en_cpu` se limpia en
    /// `release_outgoing_context`, YA SOBRE LA PILA DEL ENTRANTE. Antes se
    /// limpiaba dentro de `schedule_tick`, con el epílogo de la función y el
    /// `mov rsp` del stub todavía pendientes sobre la pila del saliente: otra
    /// CPU lo reanudaba (si dormía en el núcleo, p. ej. `wait_hlt_preemptible`)
    /// y las dos CPU escribían la misma pila (#UD con RIP dentro de la pila).
    pub outgoing: AtomicU64,
    /// +104 [E3d] `CrashFrame` de la última excepción EN ESTA CPU (160 B; lo
    ///     escribe `CAPTURE_FRAME` de `isr.asm` por `gs:`). Antes era el
    ///     `static crash_frame` global: dos CPU con #PF a la vez se pisaban y la
    ///     señal de una se entregaba con el RIP/RSP de la otra (la JVM en el
    ///     bucle de NPE implícitas del AP y C1 en el BSP: RIP=0x3000000010).
    pub crash_frame: [u64; 20],
    /// [T-027] TSC del último tick del LAPIC de esta CPU. Va al FINAL a
    /// propósito: `isr.asm` direcciona varios campos por desplazamiento fijo
    /// desde `gs:` (con sus `assert`), así que no se puede insertar en medio.
    /// Igual que `pit_tick` en el BSP, sirve para COMPENSAR los ticks que el
    /// LAPIC no entregó. Medido: el temporizador del AP se quedaba un 16 % corto
    /// frente al PIT/TSC del BSP en QEMU TCG, y ese desvío se propaga a
    /// CLOCK_MONOTONIC de lo que corre en el AP.
    pub tsc_last_tick: AtomicU64,
    /// [2.2.0] Rodaja agotada con ticks caídos DENTRO de una syscall: el tick no
    /// puede cambiar de proceso en anillo 0 (el núcleo no es expropiable), así
    /// que lo deja marcado y el retorno de la syscall cede la CPU (punto seguro).
    /// Va al final por lo mismo que `tsc_last_tick`.
    pub replanificar: AtomicBool,
    /// [2.2.0] El contexto que esta CPU va a dejar estaba en un punto de espera
    /// del núcleo (`wait_hlt_preemptible`): su cambio cuenta como voluntario
    /// aunque siga `Running`. Lo marca `schedule_tick` y lo consume
    /// `set_current_pid`.
    pub exit_pending: AtomicBool,
    /// [2.2.0] El último `materialize_lazy` de esta CPU leyó la página de
    /// un fichero (fallo mayor para `ru_majflt`).
    pub file_fault: AtomicBool,
    /// [2.2.0] Última ranura de la tabla de procesos que resolvió `pid_actual`
    /// en esta CPU (puntero, 0 = ninguna). Sólo es una pista: quien la usa
    /// comprueba `pid` y estado igual que el recorrido de la tabla (las
    /// ranuras son estáticas, así que el puntero nunca queda colgando).
    pub process_cache: AtomicU64,
}
/// [2.2.0] Contador repartido por CPU para lo que se suma en caminos calientes
/// (cada syscall): un `lock xadd` sobre una línea compartida rebotaba entre
/// CPU. Cada CPU suma en su celda (64 bytes, sin compartir línea) con un `add`
/// sin `lock`, que es atómico frente a las interrupciones de esa CPU; quien
/// lee suma las celdas. Sólo para estadísticas: la suma no es instantánea.
#[repr(align(64))]
struct CounterCell(AtomicU64);
pub struct CpuCounter([CounterCell; MAX_CPUS]);
impl CpuCounter {
    pub const fn new() -> Self {
        const ZERO: CounterCell = CounterCell(AtomicU64::new(0));
        CpuCounter([ZERO; MAX_CPUS])
    }
    /// Suma 1 en la celda de esta CPU.
    #[inline]
    pub fn increment(&self) {
        let p = self.0[current_index().min(MAX_CPUS - 1)].0.as_ptr();
        unsafe { core::arch::asm!("add qword ptr [{}], 1", in(reg) p, options(nostack)); }
    }
    /// Total de todas las CPU (mismo nombre que `AtomicU64::load`).
    /// Suma `v` en la celda de esta CPU (mismo criterio que `sumar`).
    #[inline]
    pub fn add_n(&self, v: u64) {
        let p = self.0[current_index().min(MAX_CPUS - 1)].0.as_ptr();
        unsafe { core::arch::asm!("add qword ptr [{}], {}", in(reg) p, in(reg) v, options(nostack)); }
    }
    /// Igual que `add_n`, con la firma de `AtomicU64::fetch_add` para que los
    /// contadores que eran atómicos globales cambien de tipo sin tocar a quien
    /// suma. No devuelve el valor previo (no existe uno global).
    #[inline]
    pub fn fetch_add(&self, v: u64, _order: Ordering) { self.add_n(v); }
    /// [T-207] Sólo la celda de esta CPU: la diferencia entre dos lecturas en
    /// un tramo sin expropiación cuenta lo que hizo ESTA CPU (sin el ruido de
    /// las demás, que `load` sí suma).
    pub fn of_this_cpu(&self) -> u64 {
        self.0[current_index().min(MAX_CPUS - 1)].0.load(Ordering::Relaxed)
    }
    pub fn load(&self, _order: Ordering) -> u64 {
        // Suma con desbordamiento: `add_n(u64::MAX)` vale como -1.
        self.0.iter().fold(0u64, |t, c| t.wrapping_add(c.0.load(Ordering::Relaxed)))
    }
}

pub const OFF_CRASH_FRAME: usize = 104;
const _: () = assert!(core::mem::offset_of!(PerCpu, crash_frame) == OFF_CRASH_FRAME);
const _: () = assert!(core::mem::offset_of!(PerCpu, exception_rdi) == 72);

impl PerCpu {
    const fn new() -> Self {
        Self {
            self_ptr: 0, kernel_stack: AtomicU64::new(0), user_rsp: 0, index: 0, apic_id: 0,
            pid_actual: AtomicU64::new(0), exception_cs: 0, ring3_ret_rsp: 0,
            ticks_lapic: AtomicU64::new(0), exception_rdi: 0, cr3_actual: AtomicU64::new(0),
            preempt_ok: AtomicBool::new(false),
            installed: AtomicBool::new(false), en_syscall: AtomicBool::new(false),
            outgoing: AtomicU64::new(0),
            tsc_last_tick: AtomicU64::new(0),
            replanificar: AtomicBool::new(false),
            exit_pending: AtomicBool::new(false),
            file_fault: AtomicBool::new(false),
            process_cache: AtomicU64::new(0),
            crash_frame: [0; 20],
        }
    }
}

macro_rules! percpu_blocks { () => { [
    PerCpu::new(), PerCpu::new(), PerCpu::new(), PerCpu::new(),
    PerCpu::new(), PerCpu::new(), PerCpu::new(), PerCpu::new(),
    PerCpu::new(), PerCpu::new(), PerCpu::new(), PerCpu::new(),
    PerCpu::new(), PerCpu::new(), PerCpu::new(), PerCpu::new(),
] } }

/// Veces que `actual()` encontró un GS que no apunta a ningún bloque.
pub static GS_INVALID: AtomicU64 = AtomicU64::new(0);
pub static GS_INVALID_LAST: AtomicU64 = AtomicU64::new(0);
pub static GS_INVALID_P: AtomicU64 = AtomicU64::new(0);
pub static GS_INVALID_APIC: AtomicU64 = AtomicU64::new(0);
pub static GS_INVALID_RSP: AtomicU64 = AtomicU64::new(0);

static mut BLOCKS: [PerCpu; MAX_CPUS] = percpu_blocks!();

#[inline(always)]
unsafe fn wrmsr(msr: u32, v: u64) {
    core::arch::asm!("wrmsr", in("ecx") msr, in("eax") v as u32, in("edx") (v >> 32) as u32,
                     options(nostack, nomem, preserves_flags));
}

/// Instala el bloque de la CPU `indice` en GS_BASE (núcleo) y pone
/// KERNEL_GS_BASE = 0 (GS del usuario). Debe llamarse en Ring 0, en cada CPU,
/// antes de cualquier uso de `actual()` y antes del primer `iretq` a Ring 3.
pub fn install(index: usize, apic_id: u32) {
    let i = index.min(MAX_CPUS - 1);
    unsafe {
        let b = core::ptr::addr_of_mut!(BLOCKS[i]);
        (*b).self_ptr = b as u64;
        (*b).index = i as u64;
        (*b).apic_id = apic_id as u64;
        (*b).installed.store(true, Ordering::SeqCst);
        wrmsr(MSR_GS_BASE, b as u64);
        wrmsr(MSR_KERNEL_GS_BASE, 0);
    }
}

/// Bloque de la CPU que ejecuta esta función. Sólo válido en Ring 0 con GS ya
/// instalado; si `gs:[0]` no coincide con ningún bloque (arranque muy
/// temprano) devuelve el del BSP.
/// [2.2.0] APIC ID de esta CPU si su bloque ya está instalado y GS apunta a
/// él; `None` si no (arranque temprano de un AP). Sin efectos: a diferencia de
/// `actual()`, un GS que no apunta a ningún bloque no cuenta como `gs_invalido`.
#[inline]
pub fn installed_apic_id() -> Option<u32> {
    let p: u64;
    unsafe { core::arch::asm!("mov {}, gs:[0]", out(reg) p, options(nostack, readonly, preserves_flags)); }
    let base = core::ptr::addr_of!(BLOCKS) as u64;
    let end = base + (core::mem::size_of::<PerCpu>() * MAX_CPUS) as u64;
    if p >= base && p < end && (p - base) % core::mem::size_of::<PerCpu>() as u64 == 0 {
        let b = unsafe { &*(p as *const PerCpu) };
        if b.installed.load(Ordering::Relaxed) { return Some(b.apic_id as u32); }
    }
    None
}

/// [2.2.0] Camino caliente inline: una lectura de `gs:[0]` y la comprobación
/// de rango. Antes era una función aparte que compartía marco con el
/// diagnóstico de abajo (5 `push`/`pop` + `call`/`ret` por llamada), y una
/// syscall la llamaba una docena de veces.
#[inline(always)]
pub fn actual() -> &'static PerCpu {
    let p: u64;
    unsafe { core::arch::asm!("mov {}, gs:[0]", out(reg) p, options(nostack, readonly, preserves_flags)); }
    let base = core::ptr::addr_of!(BLOCKS) as u64;
    let end = base + (core::mem::size_of::<PerCpu>() * MAX_CPUS) as u64;
    if p >= base && p < end && (p - base) % core::mem::size_of::<PerCpu>() as u64 == 0 {
        unsafe { &*(p as *const PerCpu) }
    } else {
        current_gs_invalid(p)
    }
}

/// Camino frío de `actual()`: GS sin instalar o invariante `swapgs` roto.
#[cold]
#[inline(never)]
fn current_gs_invalid(p: u64) -> &'static PerCpu {
    {
        // GS no instalado (arranque temprano: no cuenta) o invariante swapgs
        // roto tras `instalar()`: se contabiliza para que /proc/smp lo delate
        // (la suite exige `gs_invalido: 0`).
        if !unsafe { (*core::ptr::addr_of!(BLOCKS[0])).installed.load(Ordering::Relaxed) } {
            return unsafe { &*core::ptr::addr_of!(BLOCKS[0]) };
        }
        GS_INVALID.fetch_add(1, Ordering::Relaxed);
        unsafe {
            let lo: u32; let hi: u32;
            core::arch::asm!("rdmsr", in("ecx") MSR_GS_BASE, out("eax") lo, out("edx") hi, options(nostack, nomem, preserves_flags));
            GS_INVALID_LAST.store(((hi as u64) << 32) | lo as u64, Ordering::Relaxed);
            GS_INVALID_P.store(p, Ordering::Relaxed);
            let apic = (core::arch::x86_64::__cpuid(1).ebx >> 24) & 0xFF;
            GS_INVALID_APIC.store(apic as u64, Ordering::Relaxed);
            let rsp: u64; core::arch::asm!("mov {}, rsp", out(reg) rsp, options(nostack, nomem, preserves_flags));
            GS_INVALID_RSP.store(rsp, Ordering::Relaxed);
            // Diagnóstico (primeras 8 veces): contexto crudo por la serie, sin cerrojo.
            if GS_INVALID.load(Ordering::Relaxed) <= 8 {
                let cr3: u64; core::arch::asm!("mov {}, cr3", out(reg) cr3, options(nostack, nomem, preserves_flags));
                let ret: u64; core::arch::asm!("mov {}, [rsp+8]", out(reg) ret, options(nostack, readonly, preserves_flags));
                let ret2: u64; core::arch::asm!("mov {}, [rsp+16]", out(reg) ret2, options(nostack, readonly, preserves_flags));
                let ret3: u64; core::arch::asm!("mov {}, [rsp+24]", out(reg) ret3, options(nostack, readonly, preserves_flags));
                let hex = b"0123456789abcdef";
                let emit = |tag: &[u8], v: u64| {
                    for &c in tag { crate::drivers::serial::write_byte(c); }
                    for sh in (0..16).rev() { crate::drivers::serial::write_byte(hex[((v >> (sh * 4)) & 0xF) as usize]); }
                };
                emit(b"[GS!] rsp=", rsp); emit(b" cr3=", cr3); emit(b" s8=", ret); emit(b" s16=", ret2); emit(b" s24=", ret3);
                crate::drivers::serial::write_byte(b'\n');
            }
        }
        unsafe { &*core::ptr::addr_of!(BLOCKS[0]) }
    }
}

/// `actual()` sin tocar GS: busca por APIC ID (para contextos donde GS pueda
/// no estar instalado todavía, p. ej. el bucle ocioso de un AP recién llegado).
pub fn by_index(i: usize) -> &'static PerCpu {
    unsafe { &*core::ptr::addr_of!(BLOCKS[i.min(MAX_CPUS - 1)]) }
}

/// [E3b] Comprobación en tiempo de compilación de los desplazamientos que usa `isr.asm`.
const _: () = {
    assert!(core::mem::offset_of!(PerCpu, kernel_stack) == 8);
    assert!(core::mem::offset_of!(PerCpu, user_rsp) == 16);
    assert!(core::mem::offset_of!(PerCpu, exception_cs) == 48);
    assert!(core::mem::offset_of!(PerCpu, ring3_ret_rsp) == 56);
    assert!(core::mem::offset_of!(PerCpu, ticks_lapic) == 64);
    assert!(core::mem::offset_of!(PerCpu, exception_rdi) == 72);
    assert!(core::mem::offset_of!(PerCpu, cr3_actual) == 80);
};

/// [E3c] ¿Hay otra CPU (distinta de la actual) ejecutando el PID `pid`?
/// [2.2.0] Índice de la CPU que ejecuta ahora al proceso `pid`, si alguna.
pub fn cpu_of_pid(pid: u64) -> Option<usize> {
    for i in 0..MAX_CPUS {
        let b = by_index(i);
        if b.installed.load(Ordering::Relaxed) && b.pid_actual.load(Ordering::SeqCst) == pid { return Some(i); }
    }
    None
}

/// Un proceso `Ready` que todavía figura como actual en otra CPU está a medio
/// bloquear/expropiar en ella y NO puede tomarse (doble ejecución).
pub fn pid_on_other_cpu(pid: u64) -> bool {
    let yo = current_index();
    for i in 0..MAX_CPUS {
        if i == yo { continue; }
        let b = by_index(i);
        if b.installed.load(Ordering::Relaxed) && b.pid_actual.load(Ordering::SeqCst) == pid { return true; }
    }
    false
}

/// [E3c] ¿Alguna otra CPU tiene cargado el CR3 `cr3`? (hilos del mismo proceso
/// corriendo en paralelo: un `munmap`/`mprotect` debe invalidarles el TLB).
pub fn cr3_on_other_cpu(cr3: u64) -> bool {
    let yo = current_index();
    for i in 0..MAX_CPUS {
        if i == yo { continue; }
        let b = by_index(i);
        if b.installed.load(Ordering::Relaxed) && b.cr3_actual.load(Ordering::SeqCst) == cr3 { return true; }
    }
    false
}

/// [E3b] `exception_cs` / `ring3_ret_rsp` de la CPU actual (lectura).
pub fn exception_cs_actual() -> u64 { unsafe { core::ptr::read_volatile(core::ptr::addr_of!(actual().exception_cs)) } }
pub fn ring3_ret_rsp_actual() -> u64 { unsafe { core::ptr::read_volatile(core::ptr::addr_of!(actual().ring3_ret_rsp)) } }

#[inline] pub fn current_index() -> usize { actual().index as usize }
#[inline] pub fn pid_actual() -> u64 { actual().pid_actual.load(Ordering::SeqCst) }
/// Cambio de contexto de esta CPU al proceso `pid` (0 = núcleo sin proceso).
/// [2.2.0] Si el contexto cambia de verdad, cuenta en `ctxt` de /proc/stat.
/// El saliente suma su cambio voluntario o involuntario (`ru_nvcsw`/`ru_nivcsw`).
#[inline] pub fn set_current_pid(pid: u64) {
    let a = actual();
    let pending = a.exit_pending.swap(false, Ordering::SeqCst);
    if a.pid_actual.load(Ordering::SeqCst) != pid {
        crate::process::count_cpu_leave(pending); // aún con el pid saliente
        a.pid_actual.store(pid, Ordering::SeqCst);
        crate::process::cpu_stats::context_switch();
    }
}
/// [2.2.0] El MISMO contexto cambia de identidad (execve desde un hilo: el
/// tid pasa a ser el tgid). No es un cambio de contexto.
#[inline] pub fn rename_current_pid(pid: u64) { actual().pid_actual.store(pid, Ordering::SeqCst) }
#[inline] pub fn set_kernel_stack(top: u64) { actual().kernel_stack.store(top, Ordering::SeqCst) }
