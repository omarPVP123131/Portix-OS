// kernel/src/pit.rs — PORTIX PIT Timer (IRQ0, 100 Hz)
#![allow(dead_code)]

const PIT_CHANNEL0: u16 = 0x40;
const PIT_CMD:      u16 = 0x43;

// 1_193_182 Hz / 100 = 11931 → ~100 Hz
pub const PIT_HZ: u32 = 100;
const PIT_DIVISOR: u16 = 11932;

#[inline(always)]
unsafe fn outb(port: u16, val: u8) {
    core::arch::asm!("out dx, al", in("dx") port, in("al") val, options(nostack, nomem));
}

use core::sync::atomic::{AtomicU64, Ordering};

/// Global tick counter, incremented each IRQ0.  100 ticks = 1 second.
pub static TICKS: AtomicU64 = AtomicU64::new(0);

// ── [85ª, defecto 20] Ticks del PIT perdidos por el BSP ─────────────────────
// Con la planificación SMP encendida el BSP pasa ratos con IF=0 (esperas a un
// AP, cerrojos) y las interrupciones del PIT que caen en ese hueco se pierden
// (el PIC sólo retiene una). Como CLOCK_MONOTONIC/REALTIME salen de `TICKS`,
// el reloj del sistema se atrasaba (medido: 7-8 % con -smp 2 bajo TCG).
// Aquí se mide cada hueco con el TSC y, si el TSC ya está calibrado, se añaden
// los ticks que faltan para que el reloj no mienta; la pérdida se publica
// (`/proc/smp`: `irq0_perdidos`, `irq0_peor_hueco_us`, `irq0_sitio`).
pub static TSC_ULTIMO_TICK: AtomicU64 = AtomicU64::new(0);
pub static IRQ0_PERDIDOS: AtomicU64 = AtomicU64::new(0);
pub static IRQ0_PEOR_HUECO_US: AtomicU64 = AtomicU64::new(0);
/// [2.2.0] Ticks ya contados al compensar un hueco y que aún pueden llegar
/// tarde: con KVM el PIT del núcleo del anfitrión REINYECTA los ticks que el
/// invitado no aceptó (`lost_tick_policy=delay`, lo predeterminado), uno detrás
/// de otro en cuanto se abren las interrupciones. Sin esto cada uno sumaba otra
/// vez: tras un vaciado del disco de 60 ms con IF=0 el reloj adelantaba ~50 ms
/// (en la línea base, 3 ciclos de escribir + `fsync` de 70 ms medían 340 ms en
/// vez de ~230). Sólo la escribe el BSP, en `pit_tick`.
static DEUDA_TICKS: AtomicU64 = AtomicU64::new(0);
/// Ticks que llegaron reinyectados y no se sumaron (diagnóstico, /proc/smp).
pub static IRQ0_REINYECTADOS: AtomicU64 = AtomicU64::new(0);
/// pid<<32 | syscall del BSP en el peor hueco (quién tenía IF=0).
pub static IRQ0_SITIO: AtomicU64 = AtomicU64::new(0);
/// Puesto a 1 por `pit_tick` al detectar el peor hueco; `schedule_tick` (misma
/// IRQ, con el frame a mano) guarda entonces el RIP interrumpido en `IRQ0_SITIO_RIP`.
pub static IRQ0_HUECO_NUEVO: AtomicU64 = AtomicU64::new(0);
pub static IRQ0_SITIO_RIP: AtomicU64 = AtomicU64::new(0);

// ── [T-026] Ventanas con IF=0: ¿el hueco lo causó el núcleo o el anfitrión? ──
// Cada syscall corre con IF=0 (la puerta limpia IF y no se vuelve a poner hasta
// regresar a Ring 3; los puntos de respiro `sti;hlt;cli` son la excepción). Por
// eso un hueco del PIT SÓLO es culpa del núcleo si cayó entero dentro de una de
// estas ventanas. Si la ventana estaba cerrada, el invitado no tenía IF=0: el
// vCPU simplemente no recibió CPU del anfitrión (bajo TCG, con el host cargado,
// esto es medible y no se arregla dentro del kernel). Antes esto no se podía
// distinguir: `irq0_sitio` mezclaba el pid actual con la ÚLTIMA syscall de la
// CPU, que podía ser de otro proceso y de otro momento.
const MAX_CPU_VENTANA: usize = crate::arch::percpu::MAX_CPUS;
/// [2.2.0] Los campos de la ventana de cada CPU, juntos en una línea de caché
/// propia. Antes eran 7 arrays indexados por CPU: las entradas de la CPU 0 y
/// la 1 compartían línea y cada syscall de una invalidaba la de la otra.
#[repr(C, align(64))]
struct VentanaCpu {
    tsc: AtomicU64,
    rip: AtomicU64,
    pid: AtomicU64,
    /// nr | (abi << 32): abi 0 = nativa (`int 0x80`), 1 = Linux (`syscall`).
    nr: AtomicU64,
    a1: AtomicU64,
    a2: AtomicU64,
    a3: AtomicU64,
}
static V_ENTRADA: [VentanaCpu; MAX_CPU_VENTANA] = [const { VentanaCpu {
    tsc: AtomicU64::new(0), rip: AtomicU64::new(0), pid: AtomicU64::new(0), nr: AtomicU64::new(0),
    a1: AtomicU64::new(0), a2: AtomicU64::new(0), a3: AtomicU64::new(0),
} }; MAX_CPU_VENTANA];

pub static VENTANAS_TOTAL: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static VENTANA_PEOR_US: AtomicU64 = AtomicU64::new(0);
pub static VENTANA_PEOR_PID: AtomicU64 = AtomicU64::new(0);
pub static VENTANA_PEOR_NR: AtomicU64 = AtomicU64::new(0);
pub static VENTANA_PEOR_RIP_IN: AtomicU64 = AtomicU64::new(0);
pub static VENTANA_PEOR_RIP_OUT: AtomicU64 = AtomicU64::new(0);
pub static VENTANA_PEOR_CPU: AtomicU64 = AtomicU64::new(0);
/// Argumentos (a1, a2, a3) de la peor ventana: sin ellos se sabe QUÉ syscall
/// fue pero no sobre qué (un `mmap` de 2 MB no es lo mismo que uno de 128 MB).
pub static VENTANA_PEOR_A1: AtomicU64 = AtomicU64::new(0);
pub static VENTANA_PEOR_A2: AtomicU64 = AtomicU64::new(0);
pub static VENTANA_PEOR_A3: AtomicU64 = AtomicU64::new(0);
/// 1 = el peor hueco del PIT cayó DENTRO de un syscall con IF=0 (culpa del
/// núcleo); 0 = fuera (modo usuario o `hlt`: el anfitrión no dio CPU).
pub static IRQ0_HUECO_DENTRO: AtomicU64 = AtomicU64::new(u64::MAX);
/// Cuánto llevaba abierta la ventana cuando llegó el tick (µs).
pub static IRQ0_HUECO_VENTANA_US: AtomicU64 = AtomicU64::new(0);
/// Tick (uptime × 100 Hz) en el que ocurrió el peor hueco: sirve para situarlo
/// en el log de la consola.
pub static IRQ0_HUECO_TICK: AtomicU64 = AtomicU64::new(0);

#[inline(always)]
fn cpu_ventana() -> usize {
    crate::arch::percpu::indice_actual().min(MAX_CPU_VENTANA - 1)
}

/// Dirección de la instrucción siguiente (para saber DÓNDE se abrió/cerró).
#[inline(always)]
pub fn rip_actual() -> u64 {
    let rip: u64;
    unsafe { core::arch::asm!("lea {}, [rip + 0]", out(reg) rip, options(nomem, nostack)) };
    rip
}

/// Ventana con IF=0 abierta por una syscall. Al soltarse (Drop) se cierra y,
/// si ha sido la más larga, se publica en `/proc/smp`.
pub struct VentanaIf0 {
    cpu: usize,
    activa: bool,
}

/// ¿Están las interrupciones abiertas AHORA en esta CPU?
#[inline(always)]
pub fn if_abierto() -> bool {
    let rf: u64;
    unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rf, options(nomem, preserves_flags)); }
    rf & (1 << 9) != 0
}

impl VentanaIf0 {
    /// Sólo abre ventana si esta CPU entra con IF=0 (la ABI Linux entra así por
    /// FMASK; la nativa hace `sti` en la puerta y corre con IF=1). Medir lo que
    /// no es IF=0 fue justo el error que hacía inútil `irq0_sitio`.
    #[inline(always)]
    pub fn abrir_si_if0(nr: u64, abi: u64, a1: u64, a2: u64, a3: u64) -> Self {
        if if_abierto() {
            return VentanaIf0 { cpu: MAX_CPU_VENTANA, activa: false };
        }
        Self::abrir_args(nr, abi, a1, a2, a3)
    }

    #[inline(always)]
    pub fn abrir(nr: u64, abi: u64) -> Self {
        Self::abrir_args(nr, abi, 0, 0, 0)
    }

    #[inline(always)]
    pub fn abrir_args(nr: u64, abi: u64, a1: u64, a2: u64, a3: u64) -> Self {
        let cpu = cpu_ventana();
        V_ENTRADA[cpu].a1.store(a1, Ordering::Relaxed);
        V_ENTRADA[cpu].a2.store(a2, Ordering::Relaxed);
        V_ENTRADA[cpu].a3.store(a3, Ordering::Relaxed);
        V_ENTRADA[cpu].nr.store((nr & 0xFFFF_FFFF) | ((abi & 0xF) << 32), Ordering::Relaxed);
        V_ENTRADA[cpu].pid.store(crate::arch::percpu::pid_actual(), Ordering::Relaxed);
        V_ENTRADA[cpu].rip.store(rip_actual(), Ordering::Relaxed);
        // El TSC se escribe AL FINAL: mientras valga 0 la ventana no cuenta, así
        // un tick que llegue a mitad de los `store` no lee un registro a medias.
        V_ENTRADA[cpu].tsc.store(unsafe { core::arch::x86_64::_rdtsc() }, Ordering::Relaxed);
        VENTANAS_TOTAL.sumar();
        VentanaIf0 { cpu, activa: true }
    }
}

impl Drop for VentanaIf0 {
    fn drop(&mut self) {
        if !self.activa {
            return;
        }
        // [2.2.0] Sin `swap` (un `xchg` es una barrera completa): sólo esta
        // CPU escribe su ventana, y un tick entre la lectura y la escritura la
        // ve abierta, que es justo lo que está.
        let v = &V_ENTRADA[self.cpu];
        let t = v.tsc.load(Ordering::Relaxed);
        v.tsc.store(0, Ordering::Relaxed);
        if t == 0 {
            return;
        }
        let hz = TSC_HZ.load(Ordering::Relaxed);
        if hz == 0 {
            return;
        }
        // [2.2.0] Se compara en ciclos (sin dividir en cada syscall):
        // c / tpu > peor  <=>  c >= (peor + 1) * tpu.
        let tpu = (hz / 1_000_000).max(1);
        let ciclos = unsafe { core::arch::x86_64::_rdtsc() }.wrapping_sub(t);
        if ciclos >= VENTANA_PEOR_US.load(Ordering::Relaxed).saturating_add(1).saturating_mul(tpu) {
            let us = ciclos / tpu;
            let rip_out = rip_actual();
            VENTANA_PEOR_RIP_OUT.store(rip_out, Ordering::Relaxed);
            VENTANA_PEOR_RIP_IN.store(V_ENTRADA[self.cpu].rip.load(Ordering::Relaxed), Ordering::Relaxed);
            VENTANA_PEOR_PID.store(V_ENTRADA[self.cpu].pid.load(Ordering::Relaxed), Ordering::Relaxed);
            VENTANA_PEOR_NR.store(V_ENTRADA[self.cpu].nr.load(Ordering::Relaxed), Ordering::Relaxed);
            VENTANA_PEOR_CPU.store(self.cpu as u64, Ordering::Relaxed);
            VENTANA_PEOR_A1.store(V_ENTRADA[self.cpu].a1.load(Ordering::Relaxed), Ordering::Relaxed);
            VENTANA_PEOR_A2.store(V_ENTRADA[self.cpu].a2.load(Ordering::Relaxed), Ordering::Relaxed);
            VENTANA_PEOR_A3.store(V_ENTRADA[self.cpu].a3.load(Ordering::Relaxed), Ordering::Relaxed);
            VENTANA_PEOR_US.store(us, Ordering::Relaxed); // último: da validez al resto
        }
    }
}

/// ¿La ventana de esta CPU estaba abierta antes del tick anterior?
/// Devuelve (dentro, µs_abierta, nr|abi<<32, pid).
fn ventana_cubre(cpu: usize, tsc_tick_anterior: u64, ahora: u64) -> (bool, u64, u64, u64) {
    let entrada = V_ENTRADA[cpu].tsc.load(Ordering::Relaxed);
    if entrada == 0 {
        return (false, 0, 0, 0);
    }
    // [2.2.0] Una ventana de otro proceso es rancia: `exit`/`exit_group` no vuelven,
    // su guardia nunca se suelta y la entrada seguía «abierta» hasta la siguiente
    // syscall con IF=0 en esta CPU. Cualquier retraso posterior (el anfitrión, la
    // CPU ociosa) se atribuía al `exit_group` de un proceso ya muerto: así falló
    // T-026 en el run 46985516480 (hueco de 298 ms «dentro» del exit_group del
    // pid 27, cuando la peor ventana medida fue de 27 ms). Mientras el proceso que
    // sale sigue limpiando con IF=0 el pid coincide y el hueco sí se le atribuye.
    if V_ENTRADA[cpu].pid.load(Ordering::Relaxed) != crate::arch::percpu::pid_actual() {
        return (false, 0, 0, 0);
    }
    // La ventana tiene que haberse abierto ANTES del tick anterior para que el
    // hueco entero haya ocurrido con IF=0.
    let dentro = (tsc_tick_anterior.wrapping_sub(entrada) as i64) >= 0;
    let hz = TSC_HZ.load(Ordering::Relaxed);
    let us = if hz == 0 { 0 } else { ahora.wrapping_sub(entrada) / (hz / 1_000_000).max(1) };
    (dentro, us, V_ENTRADA[cpu].nr.load(Ordering::Relaxed), V_ENTRADA[cpu].pid.load(Ordering::Relaxed))
}

/// Called from the IRQ0 stub in isr.asm. [2.2.0] Devuelve 0 si el tick era
/// uno reinyectado que ya se había contado: el stub no llama entonces a
/// `schedule_tick` (no es tiempo nuevo para la rodaja ni para utime/stime).
#[no_mangle]
pub extern "C" fn pit_tick() -> u64 {
    // [2.2.0] Secuencia impar mientras TICKS y TSC_ULTIMO_TICK no concuerdan
    // (lo que lee `monotonic_ns` desde otra CPU).
    RELOJ_SEQ.fetch_add(1, Ordering::AcqRel);
    let ahora = unsafe { core::arch::x86_64::_rdtsc() };
    let antes = TSC_ULTIMO_TICK.swap(ahora, Ordering::Relaxed);
    let hz = TSC_HZ.load(Ordering::Relaxed);
    let mut sumar = 1u64;
    if antes != 0 && hz > 0 {
        let por_tick = (hz / PIT_HZ as u64).max(1);
        let hueco = ahora.wrapping_sub(antes);
        let deuda = DEUDA_TICKS.load(Ordering::Relaxed);
        if hueco * 2 < por_tick && deuda > 0 {
            // [2.2.0] Menos de medio tick tras el anterior y con ticks ya
            // compensados: es uno de ellos, reinyectado. No suma, y la base de
            // la interpolación se queda en el tick que compensó (si se moviera
            // aquí, el reloj se pararía hasta recuperar lo que ya llevaba).
            DEUDA_TICKS.store(deuda - 1, Ordering::Relaxed);
            IRQ0_REINYECTADOS.fetch_add(1, Ordering::Relaxed);
            TSC_ULTIMO_TICK.store(antes, Ordering::Relaxed);
            RELOJ_SEQ.fetch_add(1, Ordering::AcqRel);
            crate::process::cpu_stats::irq(0);
            return 0;
        }
        // Un tick a su hora: los reinyectados llegan seguidos tras el que
        // compensó, así que lo que quede de deuda ya no va a llegar.
        if deuda > 0 { DEUDA_TICKS.store(0, Ordering::Relaxed); }
        // ≥ 1,5 ticks desde el anterior: se perdieron interrupciones.
        if hueco * 2 >= por_tick * 3 {
            let perdidos = (hueco / por_tick).saturating_sub(1).min(1_000_000);
            if perdidos > 0 {
                IRQ0_PERDIDOS.fetch_add(perdidos, Ordering::Relaxed);
                DEUDA_TICKS.store(perdidos, Ordering::Relaxed);
                sumar += perdidos;
                let us = hueco / (hz / 1_000_000).max(1);
                if us > IRQ0_PEOR_HUECO_US.load(Ordering::Relaxed) {
                    IRQ0_PEOR_HUECO_US.store(us, Ordering::Relaxed);
                    // [T-026] ¿Estaba el BSP dentro de un syscall (IF=0) o fuera?
                    let cpu = cpu_ventana();
                    let (dentro, abierta_us, nr_abi, pid_ventana) = ventana_cubre(cpu, antes, ahora);
                    IRQ0_HUECO_DENTRO.store(if dentro { 1 } else { 0 }, Ordering::Relaxed);
                    IRQ0_HUECO_VENTANA_US.store(abierta_us, Ordering::Relaxed);
                    if dentro {
                        // El sitio ES la ventana: mismo pid y misma syscall.
                        IRQ0_SITIO.store((pid_ventana << 32) | (nr_abi & 0xFFFF_FFFF), Ordering::Relaxed);
                    } else {
                        let (nr, _) = crate::syscall::ultima_syscall(crate::arch::percpu::indice_actual());
                        IRQ0_SITIO.store((crate::arch::percpu::pid_actual() << 32) | nr as u64, Ordering::Relaxed);
                    }
                    IRQ0_HUECO_NUEVO.store(1, Ordering::Relaxed);
                    IRQ0_HUECO_TICK.store(TICKS.load(Ordering::Relaxed), Ordering::Relaxed);
                    // [T-026] Traza INMEDIATA cuando el hueco es grande: la
                    // posición de esta línea en el log de la consola dice qué
                    // estaba haciendo el sistema en ese preciso instante.
                    if us >= 150_000 {
                        let s = crate::drivers::serial::write_str;
                        let n = crate::drivers::serial::write_usize;
                        s("[IRQ0-HUECO] us="); n(us as usize);
                        s(" perdidos="); n(perdidos as usize);
                        s(" dentro_if0="); s(if dentro { "1" } else { "0" });
                        s(" pid="); n(pid_ventana as usize);
                        s(" nr="); n((nr_abi & 0xFFFF_FFFF) as usize);
                        s(" abi="); s(if (nr_abi >> 32) & 0xF == 1 { "linux" } else { "nativa" });
                        s(" ventana_us="); n(abierta_us as usize);
                        s(" tsc="); n(ahora as usize);
                        s("\n");
                    }
                }
            }
        }
    }
    let ahora_ticks = TICKS.fetch_add(sumar, Ordering::Relaxed) + sumar;
    // [2.2.0] Lo mismo para el vDSO (clock_gettime sin syscall).
    crate::time::vdso::publish(ahora_ticks, ahora, hz, TSC_NS_MULT.load(Ordering::Relaxed));
    RELOJ_SEQ.fetch_add(1, Ordering::AcqRel);
    // [2.2.0] `intr` de /proc/stat y muestra de la carga media cada 5 s.
    crate::process::cpu_stats::irq(0);
    crate::process::cpu_stats::tick_bsp(ahora_ticks);
    // [FIX EXIT-DEADLOCK-3] El BSP vigila el latido de los AP y los reanima
    // con un IPI si su temporizador dejó de entregar (ver `vigilar_ap_inactivos`).
    crate::arch::smp::vigilar_ap_inactivos();
    // [2.2.0] Una línea a medias en la consola virtio (un prompt) sale en el
    // siguiente tick como mucho.
    crate::drivers::virtio_console::flush_pending();
    1
}

/// Atomically read current tick count.
#[inline(always)]
pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

// ── [2.2.0] Reloj monótono con resolución de nanosegundos ──────────────────
// Antes CLOCK_MONOTONIC/REALTIME eran los ticks del PIT: el tiempo se quedaba
// quieto 10 ms y luego saltaba (la línea base midió un paso real de 10 ms
// mientras `clock_getres` decía 1 ns). Ahora el tick sigue siendo la base —así
// el reloj no se separa de las esperas, que vencen en ticks— y dentro del tick
// se interpola con el TSC, ya calibrado contra el PIT. La interpolación se
// recorta a [0, 10 ms): si el tick se retrasa el reloj se para en el borde, no
// adelanta al siguiente. `ULTIMO_NS` garantiza que nunca va hacia atrás, ni
// entre CPUs cuyo TSC no coincida del todo.

pub const NS_POR_TICK: u64 = 1_000_000_000 / PIT_HZ as u64;
static RELOJ_SEQ: AtomicU64 = AtomicU64::new(0);
static ULTIMO_NS: AtomicU64 = AtomicU64::new(0);

/// [2.2.0] Nanosegundos por ciclo del TSC en coma fija 32.32: `ns = (d × mult)
/// >> 32` con `d ≤ hz` cabe en 64 bits (hz × mult ≤ 10⁹·2³² < 2⁶²) y evita la
/// división de 128 bits. El vDSO calcula con el mismo multiplicador, así que su
/// lectura y la del núcleo coinciden al nanosegundo.
pub static TSC_NS_MULT: AtomicU64 = AtomicU64::new(0);

/// Multiplicador 32.32 para una frecuencia de TSC dada (0 si no hay frecuencia).
pub fn ns_mult(hz: u64) -> u64 {
    if hz == 0 { return 0; }
    ((1_000_000_000u128 << 32) / hz as u128).min(u64::MAX as u128) as u64
}

/// Nanosegundos que representan `d` ciclos del TSC dentro de un tick: `d` se
/// recorta a `hz` (un segundo) para que el producto no desborde, y el resultado
/// a [0, 10 ms). Lo mismo que hace el vDSO.
#[inline]
pub fn fraccion_tick_ns(d: u64, hz: u64, mult: u64) -> u64 {
    ((d.min(hz).wrapping_mul(mult)) >> 32).min(NS_POR_TICK - 1)
}

/// (tick, nanosegundos dentro del tick) leídos de forma coherente.
fn tick_y_fraccion() -> (u64, u64) {
    let hz = TSC_HZ.load(Ordering::Acquire);
    let mult = TSC_NS_MULT.load(Ordering::Relaxed);
    let mut intentos = 0u32;
    loop {
        intentos += 1;
        // Red: nunca girar sin fin (p. ej. si se leyera desde dentro de pit_tick).
        if intentos > 100_000 { return (TICKS.load(Ordering::Relaxed), 0); }
        let s1 = RELOJ_SEQ.load(Ordering::Acquire);
        if s1 & 1 != 0 { core::hint::spin_loop(); continue; }
        let t = TICKS.load(Ordering::Relaxed);
        let base = TSC_ULTIMO_TICK.load(Ordering::Relaxed);
        let ahora = unsafe { core::arch::x86_64::_rdtsc() };
        if RELOJ_SEQ.load(Ordering::Acquire) != s1 { continue; }
        if hz == 0 || mult == 0 || base == 0 { return (t, 0); }
        let d = ahora.wrapping_sub(base) as i64;
        if d <= 0 { return (t, 0); }
        return (t, fraccion_tick_ns(d as u64, hz, mult));
    }
}

/// Nanosegundos desde el arranque (CLOCK_MONOTONIC). Nunca retrocede.
pub fn monotonic_ns() -> u64 {
    let (t, f) = tick_y_fraccion();
    let v = t.saturating_mul(NS_POR_TICK).saturating_add(f);
    let previo = ULTIMO_NS.fetch_max(v, Ordering::AcqRel);
    v.max(previo)
}

/// Tick absoluto en el que vence un plazo de `ns` contado desde ahora: el
/// primer borde de tick que no llega antes de tiempo. Con el reloj en
/// nanosegundos, `ahora + ceil(ns / 10 ms)` podía vencer hasta 10 ms antes de lo
/// pedido (el trozo de tick ya transcurrido), y ahora eso se ve al medir.
pub fn tick_objetivo(ns: u64) -> u64 {
    if ns == 0 { return ticks(); }
    let fin = monotonic_ns().saturating_add(ns);
    (fin / NS_POR_TICK + u64::from(fin % NS_POR_TICK != 0)).max(ticks() + 1)
}

/// Nanosegundos que faltan para el plazo de un temporizador que vence en el
/// tick `vence` (para `timer_gettime`, `getitimer`, `timerfd_gettime`). El
/// plazo pedido cae dentro del tick anterior a `vence` (`tick_objetivo` redondea
/// hacia arriba): se descuenta ese tick menos 1 ns, así que nunca se informa más
/// de lo que se pidió y el error es menor que un tick. 0 si ya pasó.
pub fn ns_restantes(vence: u64) -> u64 {
    vence.saturating_mul(NS_POR_TICK)
        .saturating_sub(monotonic_ns())
        .saturating_sub(NS_POR_TICK - 1)
}

/// Lo mismo, en ticks relativos a un `ticks()` leído DESPUÉS de esta llamada
/// (si entretanto pasa un tick, la espera sólo se alarga).
pub fn ticks_relativos(ns: u64) -> u64 {
    if ns == 0 { return 0; }
    let t0 = ticks();
    tick_objetivo(ns).saturating_sub(t0).max(1)
}

/// Uptime in full seconds.
#[inline(always)]
pub fn uptime_secs() -> u64 { ticks() / PIT_HZ as u64 }

/// Uptime decomposed for display.
pub fn uptime_hms() -> (u32, u32, u32) {
    let s = uptime_secs() as u32;
    (s / 3600, (s % 3600) / 60, s % 60)
}

/// Program channel 0, mode 3 (square wave), 100 Hz.
pub fn init() {
    unsafe {
        // Channel 0 | access lo/hi | mode 3 | binary
        outb(PIT_CMD, 0x36);
        outb(PIT_CHANNEL0, (PIT_DIVISOR & 0xFF) as u8);
        outb(PIT_CHANNEL0, (PIT_DIVISOR >> 8) as u8);
    }
}
/// [CIERRE RED] Estimación de la frecuencia del TSC calibrada contra el PIT:
/// se mide una sola vez (TSC transcurrido durante 10 ticks = 100 ms) y se
/// cachea. 0 si aún no se pudo calibrar (interrupciones deshabilitadas).
pub static TSC_HZ: AtomicU64 = AtomicU64::new(0);
/// Frecuencia del TSC ya calibrada (0 si aún no), sin bloquear.
pub fn tsc_hz_cacheado() -> u64 { TSC_HZ.load(Ordering::Relaxed) }
/// [2.2.0] Lectura del TSC en el instante en que se cumplen `ms` milisegundos,
/// sin bloquear ni depender de interrupciones (lo usan las esperas de la
/// consola, que corren con IF=0). Sin calibrar se supone un TSC de 4 GHz: el
/// plazo sale más largo en una CPU más lenta, nunca peligrosamente corto.
pub fn tsc_deadline_after_ms(ms: u64) -> u64 {
    let hz = match tsc_hz_cacheado() {
        0 => 4_000_000_000,
        hz => hz,
    };
    read_tsc_now().saturating_add(hz / 1000 * ms)
}
#[inline(always)]
pub fn read_tsc_now() -> u64 {
    // SAFETY: `rdtsc` solo lee el contador de ciclos; no toca memoria. [T-224] Es el único
    // sitio de `mem/` y `syscall/` que lo usa: los demás llaman a esta función.
    unsafe { core::arch::x86_64::_rdtsc() }
}
pub fn tsc_hz_estimate() -> u64 {
    let v = TSC_HZ.load(Ordering::Relaxed);
    if v != 0 { return v; }
    // [85ª, defecto 20] Empezar a contar en un FLANCO del PIT: antes `t0` caía en
    // un punto cualquiera del periodo y los "10 ticks" duraban entre 90 y 100 ms
    // (hasta un 10 % de error sistemático que heredaban `esperar_us`, el
    // temporizador LAPIC de los AP y la medida `reloj` de /proc/smp). Ahora se
    // espera al primer flanco y se miden 20 ticks (200 ms) desde él.
    let mut guard = 0u64;
    let t_ini = ticks();
    while ticks() == t_ini {
        unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); }
        guard += 1; if guard > 1_000_000 { return 0; }
    }
    let t0 = ticks();
    let c0 = unsafe { core::arch::x86_64::_rdtsc() };
    while ticks().wrapping_sub(t0) < 20 {
        unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); }
        guard += 1; if guard > 1_000_000 { return 0; }
    }
    let c1 = unsafe { core::arch::x86_64::_rdtsc() };
    let hz = c1.wrapping_sub(c0) * (PIT_HZ as u64 / 20);
    // El multiplicador antes que los Hz: quien ve Hz != 0 ve ya el multiplicador.
    TSC_NS_MULT.store(ns_mult(hz), Ordering::Release);
    TSC_HZ.store(hz, Ordering::Release);
    hz
}
