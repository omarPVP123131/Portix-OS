//! Multiprocesamiento simétrico (SMP) REAL — T-025 (ROADMAP 5b), entrega 1.
//!
//! Qué hace de verdad este módulo (y qué se puede comprobar desde fuera):
//!
//! 1. Localiza la RSDP (tabla de firmware entregada por el cargador UEFI o
//!    búsqueda en EBDA / 0xE0000-0xFFFFF en BIOS), valida sumas de control,
//!    recorre la XSDT/RSDT y lee la **MADT**. Sólo cuenta los procesadores
//!    cuyas entradas LAPIC están habilitadas u "online capable". Si no hay
//!    MADT, **no se inventa nada**: se sigue con un núcleo y se declara el
//!    motivo por serie (`[SMP] 1 nucleo: <motivo>`).
//! 2. Programa la LAPIC del BSP (base leída de la MADT), copia el trampolín
//!    de `smp_trampolin.asm` a 0x8000 y arranca cada AP con INIT-SIPI-SIPI
//!    escribiendo el ICR real. El AP recorre modo real → protegido → largo,
//!    carga la GDT/IDT del núcleo, habilita su LAPIC y queda en `hlt` con
//!    interrupciones activas.
//! 3. Cada AP en línea se verifica con una IPI (vector 0xF0) cuyo manejador
//!    corre **en el AP** e incrementa un contador atómico que el BSP lee.
//!    `/proc/smp` repite esa prueba a demanda y puede fallar.
//!
//! Lo que todavía NO hace (entregas 2 y 3 de T-025): los AP no ejecutan
//! procesos; `cpu_count()` sigue devolviendo los núcleos *planificables* (1)
//! para no mentir a `nproc`/`sysconf`. `nucleos_en_linea()` da los núcleos
//! realmente arrancados.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use crate::arch::spinlock::Spinlock;
use crate::drivers::serial;
use crate::mem::paging;

// Submódulos separados de este fichero (T-262); se reexportan enteros.
mod acpi;
mod ap;
mod tlb;
mod ipi;
mod boot;
mod idle;
use acpi::*;
pub use ap::*;
pub use tlb::*;
pub use ipi::*;
pub use boot::*;
pub use idle::*;

// ── Registros de la LAPIC (offsets sobre la base MMIO) ──────────────────────
pub const LAPIC_DEFAULT_BASE: u64 = 0xFEE0_0000;
pub const LAPIC_ID: u32 = 0x0020;
pub const LAPIC_VERSION: u32 = 0x0030;
pub const LAPIC_TPR: u32 = 0x0080;
pub const LAPIC_EOI: u32 = 0x00B0;
pub const LAPIC_SVR: u32 = 0x00F0;
pub const LAPIC_ESR: u32 = 0x0280;
pub const LAPIC_ICR_LOW: u32 = 0x0300;
pub const LAPIC_ICR_HIGH: u32 = 0x0310;
pub const LAPIC_LVT_TIMER: u32 = 0x0320;
pub const LAPIC_LVT_LINT0: u32 = 0x0350;
pub const LAPIC_LVT_LINT1: u32 = 0x0360;
pub const LAPIC_LVT_ERROR: u32 = 0x0370;
pub const LAPIC_TIMER_INIT: u32 = 0x0380;
pub const LAPIC_TIMER_CURR: u32 = 0x0390;
pub const LAPIC_TIMER_DIV: u32 = 0x03E0;

// ── Campos del ICR ──────────────────────────────────────────────────────────
pub const ICR_FIXED: u32 = 0x0000_0000;
pub const ICR_INIT: u32 = 0x0000_0500;
pub const ICR_STARTUP: u32 = 0x0000_0600;
pub const ICR_LEVEL_ASSERT: u32 = 0x0000_4000;
pub const ICR_TRIGGER_LEVEL: u32 = 0x0000_8000;
pub const ICR_DELIVERY_PENDING: u32 = 0x0000_1000;
pub const ICR_DEST_ALL_EXCLUDING_SELF: u32 = 0x000C_0000;

/// Vectores de IPI (definidos junto a la IDT; aquí sólo alias).
pub const IPI_VECTOR_PRUEBA: u8 = crate::arch::idt::VECTOR_IPI_PRUEBA;
pub const IPI_VECTOR_TLB_FLUSH: u8 = crate::arch::idt::VECTOR_IPI_TLB;
pub const IPI_VECTOR_RESCHEDULE: u8 = crate::arch::idt::VECTOR_IPI_REPLANIFICAR;

/// Dirección física del trampolín (página libre < 1 MiB una vez arrancado el
/// núcleo: stage2 vivía ahí y ya terminó; reservada en `ZONAS_IDENTIDAD_RESERVADAS`).
pub const TRAMPOLIN_BASE: usize = 0x8000;
const TRAMPOLIN_BIN: &[u8] = include_bytes!("../../../build/smp_trampolin.bin");
const D_CR3: usize = 0xF00;
const D_PILA: usize = 0xF08;
const D_ENTRADA: usize = 0xF10;
const D_INDICE: usize = 0xF18;
const D_CR4: usize = 0xF20;
const D_EFER: usize = 0xF28;
const D_SELLO: usize = 0xF30;
const PILA_AP_BYTES: usize = 64 * 1024;

pub const MAX_CORES: usize = 16;
pub const MAX_CPUS: usize = MAX_CORES;

// ── Estado por núcleo (todo atómico: lo escriben BSP y AP a la vez) ─────────
pub struct NucleoEstado {
    /// APIC ID leído de la MADT (y confirmado por el propio AP al arrancar).
    pub apic_id: AtomicU32,
    /// APIC ID que el AP leyó de SU LAPIC al entrar en Rust (prueba de que es él).
    pub apic_id_visto: AtomicU32,
    pub presente_madt: AtomicBool,
    pub en_linea: AtomicBool,
    pub es_bsp: AtomicBool,
    /// IPI atendidas por este núcleo (incrementa el manejador que corre en él).
    pub ipi_recibidas: AtomicU64,
    pub ipi_prueba: AtomicU64,
    pub ipi_tlb: AtomicU64,
    pub ipi_replanificar: AtomicU64,
    /// [E3b] cuenta inicial del temporizador LAPIC (divisor 16) para 10 ms; 0 = no calibrado.
    pub lapic_periodo: AtomicU64,
    /// [E3b] ticks del PIT (BSP) cuando arrancó el temporizador LAPIC de este AP.
    pub pit_al_arrancar: AtomicU64,
    /// [85ª] TSC al arrancar el temporizador: tercera referencia para saber si
    /// el que se desvía es el LAPIC del AP o el PIT del BSP (ticks perdidos con IF=0).
    pub tsc_al_arrancar: AtomicU64,
    /// [E3c] cima de la pila propia del AP (para volver al bucle ocioso).
    pub pila_top: AtomicU64,
    /// [E3c] procesos arrancados en este núcleo desde su bucle ocioso.
    pub procesos_arrancados: AtomicU64,
    /// [E3c] veces que un proceso salió/bloqueó aquí y el núcleo volvió a ocioso.
    pub vueltas_ocioso: AtomicU64,
    /// Contador de tareas asignadas (compatibilidad con la telemetría de la UI).
    pub tareas: AtomicUsize,
    /// [E2] Tarea de núcleo encargada por el BSP: fn(arg) -> u64. Estado:
    /// 0 libre, 1 pendiente, 2 ejecutando, 3 terminada (resultado válido).
    pub tarea_fn: AtomicUsize,
    pub tarea_arg: AtomicUsize,
    pub tarea_estado: AtomicU32,
    pub tarea_resultado: AtomicU64,
    pub tareas_ejecutadas: AtomicU64,
}

impl NucleoEstado {
    const fn nuevo() -> Self {
        Self {
            apic_id: AtomicU32::new(u32::MAX),
            apic_id_visto: AtomicU32::new(u32::MAX),
            presente_madt: AtomicBool::new(false),
            en_linea: AtomicBool::new(false),
            es_bsp: AtomicBool::new(false),
            ipi_recibidas: AtomicU64::new(0),
            ipi_prueba: AtomicU64::new(0),
            ipi_tlb: AtomicU64::new(0),
            ipi_replanificar: AtomicU64::new(0),
            lapic_periodo: AtomicU64::new(0),
            pit_al_arrancar: AtomicU64::new(0),
            tsc_al_arrancar: AtomicU64::new(0),
            pila_top: AtomicU64::new(0),
            procesos_arrancados: AtomicU64::new(0),
            vueltas_ocioso: AtomicU64::new(0),
            tareas: AtomicUsize::new(0),
            tarea_fn: AtomicUsize::new(0),
            tarea_arg: AtomicUsize::new(0),
            tarea_estado: AtomicU32::new(0),
            tarea_resultado: AtomicU64::new(0),
            tareas_ejecutadas: AtomicU64::new(0),
        }
    }
}

macro_rules! nucleos_vacios {
    () => { [
        NucleoEstado::nuevo(), NucleoEstado::nuevo(), NucleoEstado::nuevo(), NucleoEstado::nuevo(),
        NucleoEstado::nuevo(), NucleoEstado::nuevo(), NucleoEstado::nuevo(), NucleoEstado::nuevo(),
        NucleoEstado::nuevo(), NucleoEstado::nuevo(), NucleoEstado::nuevo(), NucleoEstado::nuevo(),
        NucleoEstado::nuevo(), NucleoEstado::nuevo(), NucleoEstado::nuevo(), NucleoEstado::nuevo(),
    ] };
}

pub static NUCLEOS: [NucleoEstado; MAX_CORES] = nucleos_vacios!();
/// Núcleos listados en la MADT (habilitados u online-capable). 0 = sin MADT.
static N_MADT: AtomicUsize = AtomicUsize::new(0);
/// Núcleos realmente en línea (BSP incluido).
static N_EN_LINEA: AtomicUsize = AtomicUsize::new(1);
static LAPIC_BASE: AtomicU64 = AtomicU64::new(0);
static MADT_PHYS: AtomicUsize = AtomicUsize::new(0);
static APIC_ID_BSP: AtomicU32 = AtomicU32::new(0);
static INICIALIZADO: AtomicBool = AtomicBool::new(false);
/// Motivo (texto fijo) por el que se sigue con un solo núcleo; vacío si hay AP.
static MOTIVO_UN_NUCLEO: Spinlock<&'static str> = Spinlock::new("");
/// Serializa el uso del ICR (y del bloque de datos del trampolín).
static ICR_LOCK: Spinlock<()> = Spinlock::new(());

// ── Acceso MMIO a la LAPIC ──────────────────────────────────────────────────
#[inline]
fn lapic_base() -> usize {
    let b = LAPIC_BASE.load(Ordering::Relaxed);
    (if b == 0 { LAPIC_DEFAULT_BASE } else { b }) as usize
}

#[inline]
pub fn lapic_leer(reg: u32) -> u32 {
    unsafe { core::ptr::read_volatile((lapic_base() + reg as usize) as *const u32) }
}

#[inline]
pub fn lapic_escribir(reg: u32, val: u32) {
    unsafe { core::ptr::write_volatile((lapic_base() + reg as usize) as *mut u32, val) }
}

/// APIC ID del núcleo que ejecuta esta función (registro de SU LAPIC).
#[inline]
pub fn apic_id_actual() -> u32 {
    lapic_leer(LAPIC_ID) >> 24
}

/// Asegura que la página MMIO de la LAPIC esté mapeada (identidad, sin caché)
/// en el PML4 maestro. Devuelve `false` si no se pudo.
fn asegurar_mapeo_lapic(base: u64) -> bool {
    let cr3 = paging::KERNEL_CR3.load(Ordering::SeqCst);
    if cr3 == 0 { return false; }
    if paging::translate(cr3, base as usize).is_some() { return true; }
    let flags = paging::PRESENT | paging::WRITABLE | paging::CACHE_DISABLE
        | paging::WRITE_THROUGH | paging::nx_bit();
    match paging::map_page(cr3, base as usize, base as usize, flags) {
        Ok(()) => {
            unsafe { core::arch::asm!("invlpg [{}]", in(reg) base as usize, options(nostack)); }
            true
        }
        Err(_) => false,
    }
}

// ── Esperas cortas (TSC calibrado contra el PIT) ────────────────────────────
fn tsc_hz() -> u64 {
    let hz = crate::time::pit::tsc_hz_cacheado();
    if hz != 0 { return hz; }
    // tsc_hz_estimate hace sti/hlt/cli: conservar el estado de IF del llamante.
    let rflags: u64;
    unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rflags, options(nomem)); }
    let hz = crate::time::pit::tsc_hz_estimate();
    if rflags & (1 << 9) != 0 { unsafe { core::arch::asm!("sti", options(nomem, nostack)); } }
    if hz == 0 { 2_000_000_000 } else { hz }
}

fn esperar_us(us: u64) {
    let hz = tsc_hz();
    let ciclos = hz / 1_000_000 * us;
    let t0 = unsafe { core::arch::x86_64::_rdtsc() };
    while unsafe { core::arch::x86_64::_rdtsc() }.wrapping_sub(t0) < ciclos {
        core::hint::spin_loop();
    }
}

/// Núcleos en los que se PLANIFICAN procesos: 1 mientras la planificación SMP
/// esté apagada (los AP están en línea pero ociosos y mentir aquí haría que
/// `nproc`/`sysconf` prometieran un paralelismo que no existe: T-011), y los
/// núcleos en línea cuando está encendida (E3c).
pub fn cpu_count() -> usize {
    if SMP_PLANIFICAR.load(Ordering::SeqCst) { nucleos_en_linea().max(1) } else { 1 }
}

/// Núcleos realmente arrancados (BSP + AP que llegaron a Rust).
pub fn nucleos_en_linea() -> usize { N_EN_LINEA.load(Ordering::SeqCst) }
/// [E3d] APIC ID del núcleo `idx` (u32::MAX si no existe).
pub fn apic_id_de(idx: usize) -> u32 { NUCLEOS[idx.min(MAX_CORES - 1)].apic_id.load(Ordering::SeqCst) }
/// Procesadores que lista la MADT (0 si no hay MADT).
pub fn nucleos_madt() -> usize { N_MADT.load(Ordering::SeqCst) }
pub fn madt_phys() -> usize { MADT_PHYS.load(Ordering::SeqCst) }
pub fn lapic_base_fisica() -> u64 { LAPIC_BASE.load(Ordering::SeqCst) }
pub fn motivo_un_nucleo() -> &'static str { *MOTIVO_UN_NUCLEO.lock() }
pub fn apic_id_bsp() -> u32 { APIC_ID_BSP.load(Ordering::SeqCst) }

/// Consulta si el núcleo actual es el procesador de arranque (BSP).
pub fn is_bsp() -> bool { current_cpu_id() as u32 == APIC_ID_BSP.load(Ordering::Relaxed) }

/// APIC ID inicial del procesador actual (CPUID.1:EBX[31:24]).
/// [2.2.0] Leído del bloque por CPU (lo guarda `percpu::instalar` con el de
/// CPUID): con KVM cada `CPUID` sale de la VM, y esto lo llamaban el
/// planificador en cada elección, cada tick y cada vuelta ociosa (`is_bsp`).
/// En el perfil de la CI eran 252 000 de las 292 000 salidas de `test_posix` y
/// 10,6 por ida y vuelta de una tubería. Antes de instalar el bloque, CPUID.
#[inline]
pub fn current_cpu_id() -> u8 {
    if let Some(a) = crate::arch::percpu::installed_apic_id() { return a as u8; }
    let cpuid = core::arch::x86_64::__cpuid(1);
    (cpuid.ebx >> 24) as u8
}

#[derive(Clone, Copy, Debug)]
pub struct CpuCoreInfo {
    pub processor_id: u8,
    pub apic_id: u8,
    pub is_bsp: bool,
    pub is_enabled: bool,
}

pub fn get_core(idx: usize) -> Option<CpuCoreInfo> {
    if idx >= MAX_CORES || !NUCLEOS[idx].presente_madt.load(Ordering::SeqCst)
        && !NUCLEOS[idx].es_bsp.load(Ordering::SeqCst) { return None; }
    Some(CpuCoreInfo {
        processor_id: idx as u8,
        apic_id: NUCLEOS[idx].apic_id.load(Ordering::SeqCst) as u8,
        is_bsp: NUCLEOS[idx].es_bsp.load(Ordering::SeqCst),
        is_enabled: NUCLEOS[idx].en_linea.load(Ordering::SeqCst),
    })
}

/// Máscara de afinidad de CPU (usada por sched_setaffinity en E3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuAffinityMask(pub u64);

impl CpuAffinityMask {
    pub const fn all() -> Self { Self(u64::MAX) }
    pub const fn single(cpu_id: u8) -> Self { Self(1u64 << (cpu_id as u64 & 63)) }
    pub fn is_allowed(&self, cpu_id: u8) -> bool { cpu_id < 64 && (self.0 >> cpu_id) & 1 == 1 }
    pub fn set_allowed(&mut self, cpu_id: u8, allowed: bool) {
        if cpu_id < 64 {
            if allowed { self.0 |= 1u64 << cpu_id; } else { self.0 &= !(1u64 << cpu_id); }
        }
    }
}

/// TLB shootdown real: IPI 0xF1 a todos los AP en línea (cada uno recarga CR3).
pub fn trigger_tlb_shootdown() -> usize { broadcast_ipi(IPI_VECTOR_TLB_FLUSH) }

/// Pide replanificar al núcleo lógico `cpu_id` (índice en `NUCLEOS`).
pub fn notify_reschedule(cpu_id: u8) -> bool {
    let idx = cpu_id as usize;
    if idx >= MAX_CORES || !NUCLEOS[idx].en_linea.load(Ordering::SeqCst) { return false; }
    send_ipi(NUCLEOS[idx].apic_id.load(Ordering::SeqCst) as u8, IPI_VECTOR_RESCHEDULE)
}

// ── Telemetría por núcleo (datos reales; compatibilidad con la UI) ──────────
#[derive(Clone, Copy, Debug)]
pub struct PerCpuData {
    pub core_id: u8,
    pub apic_id: u8,
    pub is_online: bool,
    pub is_bsp: bool,
    pub current_pid: u32,
    pub task_count: usize,
    pub ticks: u64,
    pub ipi_count: u64,
    pub load_percent: u8,
}

pub fn smp_online_count() -> usize { nucleos_en_linea() }

/// Núcleo en línea con menos tareas asignadas (BSP si sólo hay uno).
pub fn smp_least_loaded_core() -> u8 {
    let mut mejor = 0u8;
    let mut min = usize::MAX;
    for (i, n) in NUCLEOS.iter().enumerate() {
        if n.en_linea.load(Ordering::SeqCst) {
            let t = n.tareas.load(Ordering::SeqCst);
            if t < min { min = t; mejor = i as u8; }
        }
    }
    mejor
}

pub fn smp_assign_task(cpu_id: u8, _pid: u32) {
    let idx = cpu_id as usize;
    if idx < MAX_CORES && NUCLEOS[idx].en_linea.load(Ordering::SeqCst) {
        NUCLEOS[idx].tareas.fetch_add(1, Ordering::SeqCst);
    }
}

pub fn smp_get_core_telemetry(cpu_id: u8) -> Option<PerCpuData> {
    let idx = cpu_id as usize;
    if idx >= MAX_CORES || !NUCLEOS[idx].en_linea.load(Ordering::SeqCst) { return None; }
    let n = &NUCLEOS[idx];
    let es_bsp = n.es_bsp.load(Ordering::SeqCst);
    Some(PerCpuData {
        core_id: cpu_id,
        apic_id: n.apic_id.load(Ordering::SeqCst) as u8,
        is_online: true,
        is_bsp: es_bsp,
        current_pid: if es_bsp { crate::process::current_pid() as u32 } else { 0 },
        task_count: n.tareas.load(Ordering::SeqCst),
        ticks: if es_bsp { crate::time::pit::ticks() } else { 0 },
        ipi_count: n.ipi_recibidas.load(Ordering::SeqCst),
        load_percent: 0,
    })
}
