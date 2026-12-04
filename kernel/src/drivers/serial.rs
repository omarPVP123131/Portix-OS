// kernel/src/drivers/serial.rs — PORTIX COM1 Serial Debug Port
// Nivel kernel-grade: log levels, hex dump, loopback self-test.
#![allow(dead_code)]

use core::sync::atomic::{AtomicBool, Ordering};

const COM1: u16 = 0x3F8;

static SERIAL_OK: AtomicBool = AtomicBool::new(false);

// [T-023] Diagnósticos voluminosos ([SYS]/[RAMFS]/SCHED:) desactivados por
// defecto. Es independiente del trazador TSC de /proc/syscalls.
static TRACE_ENABLED: AtomicBool = AtomicBool::new(false);

#[inline(always)]
pub fn trace_enabled() -> bool {
    TRACE_ENABLED.load(Ordering::Relaxed)
}

pub fn set_trace(enabled: bool) {
    TRACE_ENABLED.store(enabled, Ordering::Relaxed);
}

// [2.2.0] /proc/sys/portix/process_traces: las trazas del ciclo de vida de
// los procesos (`[FORK]`, `PROC: exit`, `[R3] SYS_EXIT`, `SCHED[`, `[SYMS]`,
// `[T-005]`). Encendidas (1) por defecto: la suite las lee por la serie. Con 0
// no se pierden: siguen en el registro del núcleo (dmesg), sólo no salen por
// el UART. Con KVM cada byte por el UART es una salida de la VM (~20 µs en la
// CI): un `fork` escribe ~280 bytes, un hilo ~400.
static PROCESS_TRACES: AtomicBool = AtomicBool::new(true);
/// CPUs (bit = índice) que están escribiendo una traza de proceso con el
/// interruptor apagado: sus bytes sólo van al registro del núcleo.
static KMSG_ONLY_CPUS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Bytes de trazas de proceso que se quedaron sólo en el registro del núcleo.
static KMSG_ONLY_BYTES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

#[inline(always)]
pub fn process_traces_enabled() -> bool {
    PROCESS_TRACES.load(Ordering::Relaxed)
}

pub fn set_process_traces(on: bool) {
    PROCESS_TRACES.store(on, Ordering::Relaxed);
}

/// Bytes de trazas de proceso que no salieron por el UART (sí están en dmesg).
pub fn kmsg_only_bytes() -> u64 {
    KMSG_ONLY_BYTES.load(Ordering::Relaxed)
}

// ── I/O primitivos ────────────────────────────────────────────────────────────

#[inline(always)]
unsafe fn outb(port: u16, val: u8) {
    core::arch::asm!(
        "out dx, al",
        in("dx") port, in("al") val,
        options(nostack, nomem)
    );
}

#[inline(always)]
unsafe fn inb(port: u16) -> u8 {
    let v: u8;
    core::arch::asm!(
        "in al, dx",
        out("al") v, in("dx") port,
        options(nostack, nomem)
    );
    v
}

// ── Inicialización + loopback test ────────────────────────────────────────────

/// Inicializa COM1 a 115200 8N1.
/// Hace un loopback test; si falla, el puerto queda marcado como no-disponible
/// y write_byte() se convierte en no-op para no colgar el kernel.
pub fn init() {
    unsafe {
        outb(COM1 + 1, 0x00); // Deshabilitar interrupciones
        outb(COM1 + 3, 0x80); // Habilitar DLAB
        // [2.2.0] 115200 (antes 38400): en hardware real cada byte tarda un
        // tercio. En QEMU/KVM la velocidad no se emula y no cambia nada.
        outb(COM1 + 0, 0x01); // Divisor lo → 115200 baud
        outb(COM1 + 1, 0x00); // Divisor hi
        outb(COM1 + 3, 0x03); // 8 bits, sin paridad, 1 stop (8N1)
        outb(COM1 + 2, 0xC7); // Habilitar FIFO, limpiar, umbral 14 bytes
        outb(COM1 + 4, 0x1E); // Modo loopback para autotest

        // Loopback test: enviar 0xAE, esperar eco
        outb(COM1 + 0, 0xAE);
        let loopback = inb(COM1 + 0);

        if loopback != 0xAE {
            // Hardware no responde — serial deshabilitado silenciosamente
            SERIAL_OK.store(false, Ordering::Release);
            return;
        }

        // Hardware OK → modo normal
        outb(COM1 + 4, 0x0B); // RTS/DSR activos
        // [2.1.1] ¿FIFO de 16 bytes operativa? (16550A: IIR bits 7:6 = 11 tras FCR).
        // Con ella, THRE=1 significa FIFO de transmisión vacía: caben 16 bytes.
        let fifo = inb(COM1 + 2) & 0xC0 == 0xC0;
        TX_HUECOS_FIFO.store(if fifo { 16 } else { 1 }, Ordering::Relaxed);
        TX_CREDITO.store(0, Ordering::Relaxed);
        SERIAL_OK.store(true, Ordering::Release);
    }

log_level(Level::Ok, "SERIAL", "COM1 listo @ 115200 8N1");
}

// ── Niveles de log ────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
pub enum Level {
    Debug,
    Info,
    Ok,
    Warn,
    Error,
}

impl Level {
    fn prefix(self) -> &'static str {
        match self {
            Level::Debug => "[ DBG ]",
            Level::Info  => "[ INF ]",
            Level::Ok    => "[  OK ]",
            Level::Warn  => "[ WRN ]",
            Level::Error => "[ ERR ]",
        }
    }
}

// ── Escritura y Lectura ────────────────────────────────────────────────────────

#[inline(always)]
fn tx_ready() -> bool {
    unsafe { inb(COM1 + 5) & 0x20 != 0 }
}

#[inline(always)]
fn uart_rx_ready() -> bool {
    unsafe { inb(COM1 + 5) & 0x01 != 0 }
}

/// [2.2.0] Tick en que el UART dijo por última vez «sin datos» con el
/// virtio-console activo; `u64::MAX` = nunca.
static UART_RX_EMPTY_TICK: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(u64::MAX);

/// [2.2.0] ¿Hay un byte en el UART? Sin virtio-console, se pregunta siempre.
/// Con él, la entrada llega por virtio y cada lectura del LSR es una salida de
/// la VM (~20 µs con KVM en la CI): los bucles de lectura y el núcleo ocioso la
/// pagaban en cada vuelta, también en `fork`, los hilos y las tuberías. Ahora,
/// cuando el UART dice «vacío», no se le vuelve a preguntar hasta el siguiente
/// tick; mientras tenga datos, se sigue leyendo sin límite. Así se sigue
/// atendiendo la entrada por el UART (otra consola de QEMU, hierro) con un coste
/// acotado a una lectura por tick.
///
/// [2.2.0] En reposo, una lectura por tick seguían siendo 118 salidas por
/// segundo con la máquina parada. Si el UART no ha traído nada en el último
/// segundo, se le pregunta cada `UART_IDLE_POLL_TICKS`; en cuanto trae un byte,
/// otra vez en cada tick. No se pierde entrada: QEMU retiene lo que el UART no
/// ha leído (su FIFO no desborda), y en hierro, sin virtio, se pregunta siempre.
fn uart_rx_ready_polled() -> bool {
    if !crate::drivers::virtio_console::is_active() {
        return uart_rx_ready();
    }
    let now = crate::time::pit::ticks();
    let empty = UART_RX_EMPTY_TICK.load(Ordering::Relaxed);
    if empty != u64::MAX {
        let last_byte = UART_LAST_BYTE_TICK.load(Ordering::Relaxed);
        let recent = last_byte != u64::MAX && now.wrapping_sub(last_byte) < UART_FAST_WINDOW_TICKS;
        let interval = if recent { 1 } else { UART_IDLE_POLL_TICKS };
        if now.wrapping_sub(empty) < interval {
            return false;
        }
    }
    let ready = uart_rx_ready();
    if ready {
        UART_LAST_BYTE_TICK.store(now, Ordering::Relaxed);
    } else {
        UART_RX_EMPTY_TICK.store(now, Ordering::Relaxed);
    }
    ready
}

/// [2.2.0] Último tick en que el UART tenía un byte (`u64::MAX` = nunca).
static UART_LAST_BYTE_TICK: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(u64::MAX);
const UART_FAST_WINDOW_TICKS: u64 = 100;
const UART_IDLE_POLL_TICKS: u64 = 25;

/// [2.2.0] Entrada de la consola: la cola de recepción del virtio-console (si
/// lo hay) y el UART. Con la consola de QEMU en un chardev `mux`, la entrada
/// llega por el virtserialport; en hierro y sin virtio, por el UART.
#[inline(always)]
pub fn rx_ready() -> bool {
    crate::drivers::virtio_console::rx_ready() || (SERIAL_OK.load(Ordering::Relaxed) && uart_rx_ready_polled())
}

pub fn read_byte() -> Option<u8> {
    if let Some(b) = crate::drivers::virtio_console::read_byte() {
        return Some(b);
    }
    if !SERIAL_OK.load(Ordering::Relaxed) {
        return None;
    }
    if uart_rx_ready_polled() {
        Some(unsafe { inb(COM1) })
    } else {
        None
    }
}

// ── [2.1.0] Registro del núcleo en memoria (dmesg) ─────────────────────────
// Todo lo que el núcleo escribe en el puerto serie queda también en este anillo
// de 128 KiB, AUNQUE NO HAYA PUERTO SERIE (VirtualBox sin COM1, portátiles):
// `dmesg` en la terminal lo muestra y /var/log/dmesg lo guarda al terminar el
// arranque. Antes, sin cable serie no había forma de ver el log de arranque.
const KMSG_TAM: usize = 128 * 1024;
static mut KMSG: [u8; KMSG_TAM] = [0; KMSG_TAM];
/// Bytes escritos desde el arranque (la posición en el anillo es `% KMSG_TAM`).
static KMSG_POS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

#[inline(always)]
fn kmsg_guardar(b: u8) {
    if b == b'\r' { return; }
    let p = KMSG_POS.fetch_add(1, Ordering::Relaxed);
    unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!(KMSG).cast::<u8>().add(p % KMSG_TAM), b); }
}

/// Copia del registro del núcleo (como mucho los últimos 128 KiB), en orden.
pub fn kmsg_copia() -> alloc::vec::Vec<u8> {
    let fin = KMSG_POS.load(Ordering::Acquire);
    let ini = fin.saturating_sub(KMSG_TAM);
    let mut v = alloc::vec::Vec::with_capacity(fin - ini);
    let base = core::ptr::addr_of!(KMSG).cast::<u8>();
    for i in ini..fin {
        v.push(unsafe { core::ptr::read_volatile(base.add(i % KMSG_TAM)) });
    }
    v
}

/// [2.2.0] Capacidad del anillo (lo que `syslog(SYSLOG_ACTION_SIZE_BUFFER)` devuelve).
pub const KMSG_CAPACIDAD: usize = KMSG_TAM;

/// [2.2.0] Bytes del registro entre las posiciones absolutas `ini..fin` (las de
/// `kmsg_estado().0`), recortadas a lo que sigue en el anillo. Para `syslog(2)`.
pub fn kmsg_rango(ini: usize, fin: usize) -> (usize, alloc::vec::Vec<u8>) {
    let escrito = KMSG_POS.load(Ordering::Acquire);
    let fin = fin.min(escrito);
    let ini = ini.max(escrito.saturating_sub(KMSG_TAM)).min(fin);
    let mut v = alloc::vec::Vec::with_capacity(fin - ini);
    let base = core::ptr::addr_of!(KMSG).cast::<u8>();
    for i in ini..fin {
        v.push(unsafe { core::ptr::read_volatile(base.add(i % KMSG_TAM)) });
    }
    (ini, v)
}

/// Bytes escritos desde el arranque y cuántos se perdieron por el tamaño del anillo.
pub fn kmsg_estado() -> (usize, usize) {
    let fin = KMSG_POS.load(Ordering::Relaxed);
    (fin, fin.saturating_sub(KMSG_TAM))
}

/// [2.1.1] Bytes que aún caben en la FIFO de transmisión desde la última vez que
/// se vio THRE=1. Antes se leía el LSR dos veces por byte: con KVM o VirtualBox
/// cada lectura es una salida de la máquina virtual (~2 por carácter escrito).
/// Ahora se pregunta una vez cada 16 bytes (o cada byte si no hay FIFO).
static TX_CREDITO: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static TX_HUECOS_FIFO: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);

/// [2.2.0] Plazo de la consola cuando el anfitrión no lee (stdout de QEMU
/// lleno: el UART no vacía su FIFO y el virtserialport retiene los búferes).
/// Antes el UART descartaba CADA byte tras 1M lecturas del LSR (~35 ms en
/// TCG): con el anfitrión 6 s sin leer se perdieron 26 líneas de 100 000 de
/// `seq` y, con ellas, a veces la línea que la suite buscaba. Ahora se espera
/// por tiempo; pasado el plazo la consola se da por atascada y no espera más
/// (descarta, contando, hasta que el UART vuelva a aceptar bytes).
pub const OUTPUT_BLOCKED_TIMEOUT_MS: u64 = 60_000;

/// Esperas en curso por un anfitrión que no lee. Mientras haya alguna, las
/// demás CPU que piden el turno de la serie esperan en vez de abandonar su
/// línea: el dueño no está colgado, el anfitrión está frenando la salida.
static OUTPUT_BLOCKED: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
pub struct OutputBlocked(());
impl OutputBlocked {
    pub fn begin() -> Self {
        OUTPUT_BLOCKED.fetch_add(1, Ordering::Relaxed);
        OutputBlocked(())
    }
}
impl Drop for OutputBlocked {
    fn drop(&mut self) {
        OUTPUT_BLOCKED.fetch_sub(1, Ordering::Relaxed);
    }
}
fn output_blocked() -> bool {
    OUTPUT_BLOCKED.load(Ordering::Relaxed) != 0
}

/// El UART no vació su FIFO en `OUTPUT_BLOCKED_TIMEOUT_MS`: hasta que vuelva a
/// aceptar bytes, cada byte se comprueba una vez y, si no cabe, se descarta.
static UART_STALLED: AtomicBool = AtomicBool::new(false);
static UART_WAITS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static UART_DROPPED_BYTES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Espera a que el UART acepte un byte. `false` si no lo hará (atascado).
fn wait_uart_tx_ready() -> bool {
    if tx_ready() {
        UART_STALLED.store(false, Ordering::Relaxed);
        return true;
    }
    if UART_STALLED.load(Ordering::Relaxed) {
        UART_DROPPED_BYTES.fetch_add(1, Ordering::Relaxed);
        return false;
    }
    // Lo normal en hierro: el FIFO se vacía en ≤ 16 bytes × 87 µs a 115200.
    for _ in 0..1_000 {
        if tx_ready() {
            return true;
        }
    }
    UART_WAITS.fetch_add(1, Ordering::Relaxed);
    let _blocked = OutputBlocked::begin();
    let deadline = crate::time::pit::tsc_deadline_after_ms(OUTPUT_BLOCKED_TIMEOUT_MS);
    while crate::time::pit::read_tsc_now() <= deadline {
        if tx_ready() {
            return true;
        }
        core::hint::spin_loop();
    }
    UART_STALLED.store(true, Ordering::Relaxed);
    UART_DROPPED_BYTES.fetch_add(1, Ordering::Relaxed);
    false
}

/// Esperas largas del UART y bytes descartados (para /proc/virtio_console).
pub fn uart_wait_stats() -> (u64, u64) {
    (UART_WAITS.load(Ordering::Relaxed), UART_DROPPED_BYTES.load(Ordering::Relaxed))
}

pub fn write_byte(b: u8) {
    kmsg_guardar(b);
    let kmsg_only_mask = KMSG_ONLY_CPUS.load(Ordering::Relaxed);
    if kmsg_only_mask != 0 && kmsg_only_mask & (1u64 << (crate::arch::percpu::indice_actual() & 63)) != 0 {
        KMSG_ONLY_BYTES.fetch_add(1, Ordering::Relaxed);
        return;
    }
    // [2.2.0] Con un virtio-console, la consola sale por él: una notificación
    // por línea en vez de una salida de la VM por byte. Si no lo acepta
    // (no hay dispositivo, reentrada, pánico), sigue por el UART.
    if crate::drivers::virtio_console::write_byte(b) {
        return;
    }
    if !SERIAL_OK.load(Ordering::Relaxed) {
        return;
    }
    let credito = TX_CREDITO.load(Ordering::Relaxed);
    if credito == 0 {
        if !wait_uart_tx_ready() { return; }
        TX_CREDITO.store(TX_HUECOS_FIFO.load(Ordering::Relaxed) - 1, Ordering::Relaxed);
    } else {
        TX_CREDITO.store(credito - 1, Ordering::Relaxed);
    }
    unsafe { outb(COM1, b); }
}

// ── [T-025 E3a] Cerrojo de la consola serie entre CPUs ─────────────────────
// Dueño = índice de CPU; reentrante en la misma CPU (una ISR o un pánico que
// escriban mientras el hilo de esa CPU tiene el cerrojo no se bloquean, como
// hasta ahora). Entre CPUs distintas serializa cada llamada completa, de modo
// que las líneas no se mezclan byte a byte. Nunca espera más de ~50 ms.
const SIN_DUENO: u32 = u32::MAX;
static DUENO: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(SIN_DUENO);
static ANIDAMIENTO: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

struct GuardSerie(bool);
/// [T-045] Si no se consigue el turno se devuelve `None` y **no se escribe**.
/// Antes se devolvía un guarda «falso» y el llamador escribía igual: cuando otra
/// CPU sostenía el cerrojo (por ejemplo inundando la consola), las dos series se
/// entrelazaban byte a byte, se perdían los dígitos de las líneas del depurador
/// y las pruebas que buscan una cadena literal fallaban por el transporte, no
/// por el núcleo. Es preferible perder una línea entera (se cuenta y se anuncia)
/// que corromper las de todo el mundo.
fn tomar() -> Option<GuardSerie> {
    let yo = crate::arch::percpu::indice_actual() as u32;
    if DUENO.load(Ordering::Acquire) == yo {
        ANIDAMIENTO.fetch_add(1, Ordering::Relaxed);
        return Some(GuardSerie(false));
    }
    let mut intentos = 0u32;
    while DUENO.compare_exchange_weak(SIN_DUENO, yo, Ordering::Acquire, Ordering::Relaxed).is_err() {
        core::hint::spin_loop();
        intentos += 1;
        // [2.2.0] Si el dueño espera a un anfitrión que no lee, se le espera
        // (su espera ya tiene plazo): abandonar la línea la perdería entera.
        if output_blocked() { intentos = 0; }
        if intentos > 5_000_000 { return None; } // nunca colgar la consola
    }
    Some(GuardSerie(true))
}

/// Escrituras abandonadas por falta de turno (se anuncian, nunca se ocultan).
static PERDIDAS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static PERDIDAS_ANUNCIADAS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Ya con el turno en la mano: deja constancia de las escrituras perdidas.
fn anunciar_perdidas() {
    let p = PERDIDAS.load(Ordering::Relaxed);
    if p != PERDIDAS_ANUNCIADAS.load(Ordering::Relaxed) {
        PERDIDAS_ANUNCIADAS.store(p, Ordering::Relaxed);
        for &b in b"[SERIE-SIN-TURNO] escrituras perdidas=" { write_byte(b); }
        write_num(p as u64);
        write_byte(b'\n');
    }
}
impl Drop for GuardSerie {
    fn drop(&mut self) {
        if self.0 { DUENO.store(SIN_DUENO, Ordering::Release); }
        else if ANIDAMIENTO.load(Ordering::Relaxed) > 0 { ANIDAMIENTO.fetch_sub(1, Ordering::Relaxed); }
    }
}

/// [2.2.0] Turno de la serie para una traza escrita en varias llamadas
/// (`write_str` + `write_hex` + …). Mientras vive, las escrituras de esta CPU
/// reentran en el cerrojo y las de otra CPU esperan, así que la línea sale
/// entera: la suite busca muchas de estas trazas literalmente. Si no hay turno,
/// cada trozo lo intenta por su cuenta, como antes. Debe vivir sólo lo que dura
/// la línea: con el turno tomado durante otro trabajo, las demás CPU acabarían
/// descartando sus escrituras.
///
/// Además corta las interrupciones de ESTA CPU mientras dura (una vez con el
/// turno: la espera se hace con IF como estuviera). El cerrojo es reentrante en
/// la misma CPU, así que sin esto el `SCHED[...]` del temporizador se colaba en
/// mitad de la línea igual que antes lo hacía la otra CPU.
pub struct Bloque { turno: Option<GuardSerie>, if_previo: bool, kmsg_only: bool }
#[must_use = "el turno se suelta al salir del bloque; guárdalo en una variable"]
pub fn bloque() -> Bloque {
    let turno = tomar();
    let flags: u64;
    unsafe {
        core::arch::asm!("pushfq", "pop {}", "cli", out(reg) flags, options(preserves_flags));
    }
    Bloque { turno, if_previo: flags & 0x200 != 0, kmsg_only: false }
}

/// [2.2.0] `bloque()` para una traza del ciclo de vida de los procesos: si
/// `/proc/sys/portix/process_traces` está a 0, la línea va sólo al registro
/// del núcleo (dmesg) y no al UART. Con las interrupciones cortadas la tarea no
/// cambia de CPU ni otra traza de esta CPU se cuela en el modo «sólo dmesg».
#[must_use = "el turno se suelta al salir del bloque; guárdalo en una variable"]
pub fn process_line_block() -> Bloque {
    let mut b = bloque();
    if !process_traces_enabled() {
        KMSG_ONLY_CPUS.fetch_or(1u64 << (crate::arch::percpu::indice_actual() & 63), Ordering::Relaxed);
        b.kmsg_only = true;
    }
    b
}
impl Drop for Bloque {
    fn drop(&mut self) {
        if self.kmsg_only {
            KMSG_ONLY_CPUS.fetch_and(!(1u64 << (crate::arch::percpu::indice_actual() & 63)), Ordering::Relaxed);
        }
        drop(self.turno.take());
        if self.if_previo { unsafe { core::arch::asm!("sti", options(nomem, nostack)); } }
    }
}

pub fn write_str(s: &str) {
    let _g = match tomar() { Some(g) => g, None => { PERDIDAS.fetch_add(1, Ordering::Relaxed); return; } };
    anunciar_perdidas();
    for b in s.bytes() {
        if b == b'\n' {
            write_byte(b'\r');
        }
        write_byte(b);
    }
}

#[track_caller]
pub fn write_bytes_raw(s: &[u8]) {
    // [T-045 DIAGNOSTICO] Cualquier escritura >= 256 B deja su rastro: tamaño,
    // pid y punto de llamada. Sirve para identificar quién inunda la consola
    // con memoria cruda (ceros, rodata del núcleo) y rompe las pruebas de texto.
    if s.len() >= 256 {
        static VISTOS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
        if VISTOS.fetch_add(1, Ordering::Relaxed) < 60 {
            let loc = core::panic::Location::caller();
            let _g = match tomar() { Some(g) => g, None => GuardSerie(false) };
            for &b in b"[SERIE-BULTO] n=" { write_byte(b); }
            write_num(s.len() as u64);
            for &b in b" pid=" { write_byte(b); }
            write_num(crate::arch::percpu::pid_actual() as u64);
            for &b in b" en " { write_byte(b); }
            for &b in loc.file().as_bytes() { write_byte(b); }
            write_byte(b':');
            write_num(loc.line() as u64);
            write_byte(b'\n');
        }
    }
    let _g = match tomar() { Some(g) => g, None => { PERDIDAS.fetch_add(1, Ordering::Relaxed); return; } };
    anunciar_perdidas();
    for &b in s {
        write_byte(b);
    }
}

/// [2.1.1] Salida de procesos (stdout, stderr y /dev/tty) hacia la serie.
/// Antes `write`/`writev` llamaban a `write_byte` byte a byte sin el cerrojo y,
/// con dos CPU reales (KVM), las trazas de la otra CPU se intercalaban carácter
/// a carácter con la salida del programa (`ClassCastExcepti` + `SCHED[1]`), lo
/// que rompía T-022, T010 y T-004c sólo en la CI. Toma el turno por bloque y,
/// a diferencia de `write_bytes_raw`, sin el rastro `[SERIE-BULTO]` (un bloque
/// de usuario de 256 B es normal) y sin descartar nunca los datos: si no hay
/// turno se escribe igual, porque perder salida de usuario es peor.
pub fn write_bytes_usuario(s: &[u8]) {
    let _g = tomar();
    if _g.is_some() { anunciar_perdidas(); } else { PERDIDAS.fetch_add(1, Ordering::Relaxed); }
    for &b in s {
        write_byte(b);
    }
}

/// [T-045] Escribe datos de usuario en la consola sustituyendo lo no imprimible
/// por `.`, con la misma política que el hexdump y el resto de la consola.
///
/// El defecto del ticket era que `sendfile` hacia stdout copiaba los bytes del
/// llamador tal cual al UART: un programa podía inundar la serie con ceros y
/// punteros (`0x7effffff…`), y entonces cualquier comprobación que buscase una
/// cadena con dígitos fallaba aunque el sistema hubiera hecho lo correcto.
///
/// Se conservan tabulador, salto de línea, retorno de carro y ESC (las
/// secuencias de color que el runner interpreta); todo lo demás por debajo de
/// 0x20, el 0x7F y los bytes >= 0x80 se sustituyen por `.`. No es una pérdida
/// silenciosa: la prueba de T-045 exige que la serie no lleve NUL.
pub fn write_bytes_texto(s: &[u8]) {
    let mut buf = [0u8; 128];
    let mut n = 0usize;
    for &b in s {
        let visible = b == b'\t' || b == b'\n' || b == b'\r' || b == 0x1B
            || (0x20..0x7F).contains(&b);
        buf[n] = if visible { b } else { b'.' };
        n += 1;
        if n == buf.len() {
            write_bytes_raw(&buf[..n]);
            n = 0;
        }
    }
    if n > 0 {
        write_bytes_raw(&buf[..n]);
    }
}

/// Decimal sin tomar el cerrojo (para diagnósticos que ya lo tienen).
fn write_num(mut n: u64) {
    if n == 0 { write_byte(b'0'); return; }
    let mut buf = [0u8; 20];
    let mut i = 0usize;
    while n > 0 { buf[i] = b'0' + (n % 10) as u8; n /= 10; i += 1; }
    buf[..i].reverse();
    for &b in &buf[..i] { write_byte(b); }
}

pub fn write_u32(mut n: u32) {
    if n == 0 {
        write_byte(b'0');
        return;
    }
    let mut buf = [0u8; 10];
    let mut i = 0usize;
    while n > 0 {
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        i += 1;
    }
    buf[..i].reverse();
    write_bytes_raw(&buf[..i]);
}

pub fn write_usize(n: usize) {
    if n == 0 {
        write_byte(b'0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut i = 0usize;
    let mut m = n;
    while m > 0 {
        buf[i] = b'0' + (m % 10) as u8;
        m /= 10;
        i += 1;
    }
    buf[..i].reverse();
    write_bytes_raw(&buf[..i]);
}

/// Imprime un `usize` como `0xDEADBEEF` (64-bit completo en x86_64).
/// Escribe un carácter ASCII (diagnóstico).
/// Escribe un entero de 64 bits en decimal (contadores de silicio: bloques,
/// bytes transferidos, comandos completados).
pub fn write_u64(mut n: u64) {
    if n == 0 {
        write_byte(b'0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut i = 0;
    while n > 0 && i < buf.len() {
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        i += 1;
    }
    while i > 0 {
        i -= 1;
        write_byte(buf[i]);
    }
}

pub fn write_char(c: char) {
    write_byte(c as u8);
}

pub fn write_hex(n: usize) {
    const HEX: &[u8] = b"0123456789ABCDEF";
    write_str("0x");
    for shift in (0..16).rev() {
        let nibble = (n >> (shift * 4)) & 0xF;
        write_byte(HEX[nibble]);
    }
}

/// [2.1.1] Una línea de traza entera de una vez. Una traza hecha con varias
/// llamadas (`write_str` + `write_hex` + …) toma el turno en cada trozo: con
/// dos CPU reales (KVM) otra CPU se cuela entre medias y, si el turno está
/// ocupado, el trozo se descarta. La suite busca algunas trazas literalmente
/// (T1b `[SYS] MMAP perezoso … off=`) y fallaba de vez en cuando sólo en la CI.
/// Formatea en la pila (hasta 192 bytes, sin montículo) y escribe sin perder.
pub fn linea(args: core::fmt::Arguments) {
    // 256 B en la pila; si la línea no cabe se corta pero conserva el salto
    // final (si no, la siguiente traza quedaría pegada a ésta).
    struct Buf { b: [u8; 256], n: usize, cortada: bool, salto: bool }
    impl core::fmt::Write for Buf {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            for &c in s.as_bytes() {
                if self.n + 4 > self.b.len() { self.cortada = true; break; }
                if c == b'\n' { self.b[self.n] = b'\r'; self.n += 1; }
                self.b[self.n] = c; self.n += 1;
                self.salto = c == b'\n';
            }
            Ok(())
        }
    }
    let mut buf = Buf { b: [0; 256], n: 0, cortada: false, salto: false };
    let _ = core::fmt::write(&mut buf, args);
    if buf.cortada && !buf.salto {
        buf.b[buf.n] = b'\r'; buf.b[buf.n + 1] = b'\n'; buf.n += 2;
    }
    write_bytes_usuario(&buf.b[..buf.n]);
}

/// Mensaje simple — compatibilidad con el código existente: log("TAG", "msg")
pub fn log(tag: &str, msg: &str) {
    write_str("[ INF ] ");
    write_str(tag);
    write_str("  ");
    write_str(msg);
    write_byte(b'\n');
}

/// Mensaje con nivel explícito — uso nuevo: log_level(Level::Ok, "TAG", "msg")
pub fn log_level(level: Level, tag: &str, msg: &str) {
    write_str(level.prefix());
    write_byte(b' ');
    write_str(tag);
    write_str("  ");
    write_str(msg);
    write_byte(b'\n');
}

/// kprintln! — Log con nivel, tag, y archivo:línea automáticos.
/// Uso: kprintln!(Info, "TAG", "mensaje {}", arg);
///      kprintln!(Error, "TAG", "fallo en x={}", val);
#[macro_export]
macro_rules! kprintln {
    ($lvl:ident, $tag:expr, $msg:expr $(, $arg:expr)* $(,)?) => {{
        $crate::drivers::serial::log_level(
            $crate::drivers::serial::Level::$lvl,
            $tag,
            core::concat!(
                $msg,
                " [",
                core::file!(),
                ":",
                core::stringify!(core::line!()),
                "]"
            ),
        );
        $( $crate::drivers::serial::write_str("  arg=");
           $crate::drivers::serial::write_hex($arg as usize);
           $crate::drivers::serial::write_byte(b'\n'); )*
    }};
}

/// kassert! — Assert que logea ubicación antes de panic.
/// Uso: kassert!(condición, "mensaje opcional");
#[macro_export]
macro_rules! kassert {
    ($cond:expr $(, $msg:expr)? $(,)?) => {
        if !$cond {
            $crate::kprintln!(Error, "ASSERT",
                core::concat!("FAIL: ", core::stringify!($cond) $(, ": ", $msg)?));
            panic!(core::concat!("ASSERT FAIL: ", core::stringify!($cond)
                $(, ": ", $msg)?));
        }
    };
}

/// kassert_eq! — Assert con igualdad que logea ubicación.
#[macro_export]
macro_rules! kassert_eq {
    ($left:expr, $right:expr $(,)?) => {
        if $left != $right {
            $crate::kprintln!(Error, "ASSERT_EQ",
                core::concat!(
                    "FAIL: ", core::stringify!($left), " != ", core::stringify!($right)
                ));
            panic!(core::concat!(
                "ASSERT_EQ FAIL: ", core::stringify!($left), " != ", core::stringify!($right)
            ));
        }
    };
}

/// hexdump — Imprime `len` bytes de `data` en formato hex+ASCII por serial.
pub fn hexdump(tag: &str, data: &[u8], len: usize) {
    let n = len.min(data.len());
    let mut off = 0usize;
    while off < n {
        let row_end = (off + 16).min(n);
        write_str(tag);
        write_str("  ");
        write_hex(off);
        write_str("  ");
        for i in off..row_end {
            let b = data[i];
            const H: &[u8] = b"0123456789ABCDEF";
            write_byte(H[(b >> 4) as usize]);
            write_byte(H[(b & 0xF) as usize]);
            write_byte(b' ');
        }
        for _ in row_end..off + 16 { write_str("   "); }
        write_str(" |");
        for i in off..row_end {
            let b = data[i];
            write_byte(if b >= 0x20 && b < 0x7F { b } else { b'.' });
        }
        write_str("|\n");
        off = row_end;
    }
}

/// dump_regs — Imprime registros en formato grid para debugging.
pub fn dump_regs(tag: &str, rip: u64, rsp: u64, cr3: u64, gpr: &[u64; 15]) {
    write_str("[ ");
    write_str(tag);
    write_str(" ] ");
    write_str("RIP=");
    write_hex(rip as usize);
    write_str("  RSP=");
    write_hex(rsp as usize);
    write_str("  CR3=");
    write_hex(cr3 as usize);
    write_byte(b'\n');
    write_str("  RAX="); write_hex(gpr[0] as usize);
    write_str("  RBX="); write_hex(gpr[1] as usize);
    write_str("  RCX="); write_hex(gpr[2] as usize);
    write_str("  RDX="); write_hex(gpr[3] as usize);
    write_byte(b'\n');
    write_str("  RSI="); write_hex(gpr[4] as usize);
    write_str("  RDI="); write_hex(gpr[5] as usize);
    write_str("  RBP="); write_hex(gpr[6] as usize);
    write_str("  R08="); write_hex(gpr[7] as usize);
    write_byte(b'\n');
    write_str("  R09="); write_hex(gpr[8] as usize);
    write_str("  R10="); write_hex(gpr[9] as usize);
    write_str("  R11="); write_hex(gpr[10] as usize);
    write_str("  R12="); write_hex(gpr[11] as usize);
    write_byte(b'\n');
    write_str("  R13="); write_hex(gpr[12] as usize);
    write_str("  R14="); write_hex(gpr[13] as usize);
    write_str("  R15="); write_hex(gpr[14] as usize);
    write_byte(b'\n');
}