// kernel/src/drivers/virtio_console.rs — Consola del núcleo por virtio-serial
// (virtio-console por PCI, interfaz legacy 0.9.5 con BAR0 de E/S: el
// `-device virtio-serial-pci` + `-device virtserialport,nr=1` de QEMU,
// transicional por defecto).
//
// Por qué existe: con KVM cada `outb` al UART es una salida de la máquina
// virtual (~20 µs en la CI, que es KVM anidado) y el UART no agrupa bytes; un
// `fork` escribía ~250 bytes de trazas y costaba 4,6 ms. Aquí los bytes se
// acumulan en un búfer y cada línea sale con UNA notificación al dispositivo.
//
// Por qué un virtserialport (puerto 1, con MULTIPORT) y no la virtconsole del
// puerto 0: cuando el anfitrión no puede escribir (su tubería de stdout llena,
// EAGAIN), QEMU DESCARTA en silencio lo que envía una virtconsole
// (hw/char/virtio-console.c, `flush_buf`, QEMU 10.0). Con un virtserialport
// deja de devolver búferes hasta que puede escribir y el núcleo espera, como
// con el UART pero sin su límite de reintentos. Medido: con el anfitrión 6 s
// sin leer, la virtconsole perdió 77 966 de 100 000 líneas de `seq`; el UART,
// 27. La suite lee la consola: perder bytes rompe comprobaciones.
//
// Cómo funciona:
// - Arranque: se negocia MULTIPORT; colas 2/3 (control, recepción y
//   transmisión) y 4/5 (datos del puerto 1). Por la cola de control: el núcleo
//   envía DEVICE_READY, el dispositivo anuncia el puerto 1 (DEVICE_ADD), el
//   núcleo responde PORT_READY y PORT_OPEN, y el dispositivo confirma que el
//   anfitrión está conectado (PORT_OPEN 1). Sólo entonces la consola pasa a
//   virtio. Sin MULTIPORT, sin el puerto 1 o si es una consola, sigue en el UART.
// - Salida: `write_byte` copia el byte en el búfer en curso (un «slot» de la
//   cola de transmisión). El slot se envía al llegar un salto de línea, al
//   llenarse o, si queda una línea a medias (un prompt), en el siguiente tick
//   del temporizador (`flush_pending`, ≤ 10 ms). Sin interrupciones
//   (VRING_AVAIL_F_NO_INTERRUPT): los slots devueltos se recogen al sondear.
// - Entrada: búferes de un byte en la cola de recepción del puerto (ver
//   `RX_SLOT_SIZE`); `rx_ready`/`read_byte` los sondean. Con la consola de QEMU
//   en un chardev `mux` compartido con el UART, la entrada va al virtserialport,
//   así que el núcleo lee de las dos fuentes (ver `serial::read_byte`).
//
// Respaldo: sin dispositivo (hierro, VirtualBox), con un dispositivo sólo
// moderno (sin BAR de E/S), si el dispositivo no devuelve un slot en
// `DEVICE_TIMEOUT_MS`, o tras un pánico, `write_byte` devuelve `false` y la
// consola sigue en el UART.
#![allow(dead_code)]

use crate::drivers::bus::pci::{PciBus, PciDevice};
use crate::drivers::net::pio::{self, inb, inl, inw, outb, outl, outw};
use crate::mem::paging;
use crate::time::pit::{read_tsc_now as read_tsc, tsc_deadline_after_ms as deadline_after_ms};
use core::sync::atomic::{fence, AtomicBool, AtomicU32, AtomicU64, Ordering};

// ── Registros legacy de virtio-pci (desplazamientos en BAR0) ─────────────────
const REG_DEVICE_FEATURES: u16 = 0x00;
const REG_GUEST_FEATURES: u16 = 0x04;
const REG_QUEUE_PFN: u16 = 0x08;
const REG_QUEUE_SIZE: u16 = 0x0C;
const REG_QUEUE_SELECT: u16 = 0x0E;
const REG_QUEUE_NOTIFY: u16 = 0x10;
const REG_DEVICE_STATUS: u16 = 0x12;
const REG_ISR_STATUS: u16 = 0x13;
/// Configuración del dispositivo (sin MSI-X): cols u16, rows u16, max_nr_ports u32.
const REG_CONFIG_MAX_NR_PORTS: u16 = 0x18;

const STATUS_ACKNOWLEDGE: u8 = 1;
const STATUS_DRIVER: u8 = 2;
const STATUS_DRIVER_OK: u8 = 4;
const STATUS_FAILED: u8 = 128;

const VIRTIO_VENDOR_ID: u16 = 0x1AF4;
/// virtio-console transicional (con la interfaz legacy).
const DEVICE_ID_TRANSITIONAL: u16 = 0x1003;
/// virtio-console sólo moderno (virtio 1.0, sin BAR de E/S): no se admite.
const DEVICE_ID_MODERN: u16 = 0x1043;

/// VIRTIO_CONSOLE_F_MULTIPORT: cola de control y puertos además del 0.
const FEATURE_MULTIPORT: u32 = 1 << 1;

/// Puerto que se usa: el 1 (en QEMU el 0 queda reservado a la virtconsole).
const CONSOLE_PORT_ID: u32 = 1;
const CONTROL_RECEIVE_QUEUE: u16 = 2;
const CONTROL_TRANSMIT_QUEUE: u16 = 3;
/// Colas del puerto n ≥ 1: recepción 2n + 2, transmisión 2n + 3.
const RECEIVE_QUEUE: u16 = 2 * CONSOLE_PORT_ID as u16 + 2;
const TRANSMIT_QUEUE: u16 = 2 * CONSOLE_PORT_ID as u16 + 3;

// Mensajes de control (virtio 1.x, 5.3.6.2): { id: u32, event: u16, value: u16 }.
const EVENT_DEVICE_READY: u16 = 0;
const EVENT_DEVICE_ADD: u16 = 1;
const EVENT_DEVICE_REMOVE: u16 = 2;
const EVENT_PORT_READY: u16 = 3;
const EVENT_CONSOLE_PORT: u16 = 4;
const EVENT_RESIZE: u16 = 5;
const EVENT_PORT_OPEN: u16 = 6;
const EVENT_PORT_NAME: u16 = 7;
const CONTROL_MESSAGE_LEN: usize = 8;

const DESC_F_WRITE: u16 = 2;
const AVAIL_F_NO_INTERRUPT: u16 = 1;

const PAGE_SIZE: usize = 4096;
const MAX_QUEUE_SIZE: usize = 1024;
/// Vring legacy de hasta 1024 entradas: 16384 + 2054 → 20480 + 8198 bytes.
const QUEUE_BYTES: usize = 8 * PAGE_SIZE;

/// Slots de transmisión en vuelo como mucho. Cada uno cabe en una página
/// (512 divide a 4096), así que su dirección física es contigua.
const TX_SLOT_COUNT: usize = 32;
const TX_SLOT_SIZE: usize = 512;
/// Recepción en búferes de UN byte. El chardev `mux` de QEMU entrega la
/// entrada byte a byte (un búfer virtio por byte), pero el frontend anuncia
/// como capacidad los BYTES libres de sus búferes. Con búferes grandes, si
/// QEMU sondea entre que se republica un búfer y se notifica, con su anillo
/// de 32 bytes lleno lee de stdin lo anunciado y lo sobrescribe: se perdían
/// trozos de una orden y otros se repetían (chardev/char-mux.c, QEMU 10.0;
/// 1 de cada 5 órdenes en TCG). Con un byte por búfer lo anunciado es justo
/// lo que cabe y no puede desbordarse. 256 bytes de margen entre drenados.
const RX_SLOT_COUNT: usize = 256;
const RX_SLOT_SIZE: usize = 1;
/// Búferes para los mensajes del dispositivo (PORT_NAME lleva el nombre).
const CONTROL_RX_SLOT_COUNT: usize = 8;
const CONTROL_RX_SLOT_SIZE: usize = 64;

/// Plazo para que el dispositivo devuelva un slot o para tomar el cerrojo. Con
/// un virtserialport, QEMU retiene los slots mientras el anfitrión no lee su
/// stdout; esperar es lo correcto (volver al UART desordenaría la salida
/// respecto a lo que aún está en la cola). Pasado el plazo se da por atascado.
const DEVICE_TIMEOUT_MS: u64 = crate::drivers::serial::OUTPUT_BLOCKED_TIMEOUT_MS;
/// Plazo del saludo de arranque por la cola de control.
const HANDSHAKE_TIMEOUT_MS: u64 = 2_000;
const NO_OWNER: u32 = u32::MAX;

#[repr(C, align(4096))]
struct QueueMemory([u8; QUEUE_BYTES]);

#[repr(C, align(4096))]
struct TxSlots([[u8; TX_SLOT_SIZE]; TX_SLOT_COUNT]);

#[repr(C, align(4096))]
struct RxSlots([[u8; RX_SLOT_SIZE]; RX_SLOT_COUNT]);

#[repr(C, align(4096))]
struct ControlSlots {
    rx: [[u8; CONTROL_RX_SLOT_SIZE]; CONTROL_RX_SLOT_COUNT],
    tx: [u8; CONTROL_MESSAGE_LEN],
}

static mut RX_QUEUE_MEMORY: QueueMemory = QueueMemory([0; QUEUE_BYTES]);
static mut TX_QUEUE_MEMORY: QueueMemory = QueueMemory([0; QUEUE_BYTES]);
static mut CONTROL_RX_QUEUE_MEMORY: QueueMemory = QueueMemory([0; QUEUE_BYTES]);
static mut CONTROL_TX_QUEUE_MEMORY: QueueMemory = QueueMemory([0; QUEUE_BYTES]);
static mut TX_SLOTS: TxSlots = TxSlots([[0; TX_SLOT_SIZE]; TX_SLOT_COUNT]);
static mut RX_SLOTS: RxSlots = RxSlots([[0; RX_SLOT_SIZE]; RX_SLOT_COUNT]);
static mut CONTROL_SLOTS: ControlSlots = ControlSlots {
    rx: [[0; CONTROL_RX_SLOT_SIZE]; CONTROL_RX_SLOT_COUNT],
    tx: [0; CONTROL_MESSAGE_LEN],
};

/// Una cola virtio legacy (descriptores, anillo disponible y anillo usado).
struct Vring {
    base: usize,
    size: usize,
    last_used: u16,
    avail_idx: u16,
}

impl Vring {
    const fn empty() -> Self {
        Vring { base: 0, size: 0, last_used: 0, avail_idx: 0 }
    }
    fn descriptor(&self, i: usize) -> *mut u8 {
        (self.base + 16 * i) as *mut u8
    }
    fn avail_ring(&self) -> usize {
        self.base + 16 * self.size
    }
    fn used_ring(&self) -> usize {
        (self.avail_ring() + 6 + 2 * self.size + PAGE_SIZE - 1) & !(PAGE_SIZE - 1)
    }
    unsafe fn set_descriptor(&self, i: usize, addr: u64, len: u32, flags: u16) {
        let d = self.descriptor(i);
        core::ptr::write_volatile(d as *mut u64, addr);
        core::ptr::write_volatile(d.add(8) as *mut u32, len);
        core::ptr::write_volatile(d.add(12) as *mut u16, flags);
        core::ptr::write_volatile(d.add(14) as *mut u16, 0);
    }
    unsafe fn set_descriptor_len(&self, i: usize, len: u32) {
        core::ptr::write_volatile(self.descriptor(i).add(8) as *mut u32, len);
    }
    /// Ofrece la cadena que empieza en `head` al dispositivo.
    unsafe fn publish(&mut self, head: u16) {
        let a = self.avail_ring();
        core::ptr::write_volatile((a + 4 + 2 * (self.avail_idx as usize % self.size)) as *mut u16, head);
        fence(Ordering::SeqCst);
        self.avail_idx = self.avail_idx.wrapping_add(1);
        core::ptr::write_volatile((a + 2) as *mut u16, self.avail_idx);
        fence(Ordering::SeqCst);
    }
    unsafe fn has_used(&self) -> bool {
        core::ptr::read_volatile((self.used_ring() + 2) as *const u16) != self.last_used
    }
    /// Siguiente elemento devuelto por el dispositivo: (cabeza, bytes escritos).
    unsafe fn pop_used(&mut self) -> Option<(u16, u32)> {
        let u = self.used_ring();
        let idx = core::ptr::read_volatile((u + 2) as *const u16);
        if idx == self.last_used {
            return None;
        }
        fence(Ordering::SeqCst);
        let e = u + 4 + 8 * (self.last_used as usize % self.size);
        let id = core::ptr::read_volatile(e as *const u32) as u16;
        let len = core::ptr::read_volatile((e + 4) as *const u32);
        self.last_used = self.last_used.wrapping_add(1);
        Some((id, len))
    }
}

struct ConsoleState {
    io_base: u16,
    pci_location: (u8, u8, u8),
    rx: Vring,
    tx: Vring,
    control_rx: Vring,
    control_tx: Vring,
    tx_slot_count: usize,
    tx_busy: [bool; TX_SLOT_COUNT],
    /// Slot que se está llenando y bytes que lleva.
    tx_current: usize,
    tx_fill: usize,
    rx_slot_count: usize,
    control_rx_slot_count: usize,
    /// Estado del saludo por la cola de control.
    port_added: bool,
    port_is_console: bool,
    host_connected: bool,
}

static mut STATE: ConsoleState = ConsoleState {
    io_base: 0,
    pci_location: (0, 0, 0),
    rx: Vring::empty(),
    tx: Vring::empty(),
    control_rx: Vring::empty(),
    control_tx: Vring::empty(),
    tx_slot_count: 0,
    tx_busy: [false; TX_SLOT_COUNT],
    tx_current: 0,
    tx_fill: 0,
    rx_slot_count: 0,
    control_rx_slot_count: 0,
    port_added: false,
    port_is_console: false,
    host_connected: false,
};

/// La consola sale por virtio (si no, por el UART).
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Hay bytes en el slot en curso sin enviar (una línea a medias).
static TX_PENDING: AtomicBool = AtomicBool::new(false);
/// El dispositivo dejó de devolver slots y la consola volvió al UART.
static STALLED: AtomicBool = AtomicBool::new(false);
/// El anfitrión está conectado al puerto (último PORT_OPEN del dispositivo).
static HOST_CONNECTED: AtomicBool = AtomicBool::new(false);
/// CPU que tiene el estado (índice) o `NO_OWNER`.
static OWNER: AtomicU32 = AtomicU32::new(NO_OWNER);

static TX_NOTIFICATIONS: AtomicU64 = AtomicU64::new(0);
static TX_BYTES: AtomicU64 = AtomicU64::new(0);
static RX_BYTES: AtomicU64 = AtomicU64::new(0);
/// Esperas por un slot que el dispositivo retenía (el anfitrión no leía).
static TX_WAITS: AtomicU64 = AtomicU64::new(0);
/// Bytes que fueron al UART con la consola virtio activa (reentrada en la
/// misma CPU, por ejemplo una excepción en mitad de una escritura).
static UART_FALLBACK_BYTES: AtomicU64 = AtomicU64::new(0);

/// [2.2.0] Agrupación de avisos. Con KVM cada aviso al dispositivo es una
/// salida de la VM (varios µs en la CI, que es KVM anidado), y las trazas de
/// procesos escriben varias líneas por `fork` y una por cambio de contexto:
/// con trazas, un hilo costaba 105 µs y sin ellas 22. Una línea completa se
/// avisa en el acto sólo si el último aviso fue hace más de `BATCH_US`; si no,
/// espera en el slot al siguiente tick (10 ms como mucho) o a que el slot se
/// llene. Una línea suelta (un marcador, una respuesta) sale igual que antes;
/// una ráfaga sale en un aviso. 0 = un aviso por línea, como antes.
/// Ajustable en /proc/sys/portix/console_batch_us.
pub static BATCH_US: AtomicU64 = AtomicU64::new(1000);
/// TSC del último aviso de transmisión.
static LAST_NOTIFY_TSC: AtomicU64 = AtomicU64::new(0);
/// Líneas completas que esperaron al tick o al slot lleno en vez de avisar.
static TX_DEFERRED_LINES: AtomicU64 = AtomicU64::new(0);

/// Acceso exclusivo al estado, con las interrupciones de esta CPU cortadas.
struct StateGuard {
    interrupts_were_enabled: bool,
}

impl Drop for StateGuard {
    fn drop(&mut self) {
        OWNER.store(NO_OWNER, Ordering::Release);
        if self.interrupts_were_enabled {
            unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
        }
    }
}


/// Toma el estado. `None` si esta CPU ya lo tiene (reentrada desde una
/// excepción o un NMI: el llamador escribe por el UART) o si otra CPU no lo
/// suelta en `timeout_ms` (0 = sin esperar). El plazo sólo se calcula si hay
/// que esperar.
fn lock_state(timeout_ms: u64) -> Option<StateGuard> {
    let flags: u64;
    unsafe {
        core::arch::asm!("pushfq", "pop {}", "cli", out(reg) flags, options(preserves_flags));
    }
    let interrupts_were_enabled = flags & 0x200 != 0;
    let restore = || {
        if interrupts_were_enabled {
            unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
        }
    };
    let me = crate::arch::percpu::indice_actual() as u32;
    if OWNER.load(Ordering::Acquire) == me {
        restore();
        return None;
    }
    let mut deadline = 0u64;
    while OWNER.compare_exchange_weak(NO_OWNER, me, Ordering::Acquire, Ordering::Relaxed).is_err() {
        if timeout_ms == 0 {
            restore();
            return None;
        }
        if deadline == 0 {
            deadline = deadline_after_ms(timeout_ms);
        } else if read_tsc() > deadline {
            restore();
            return None;
        }
        core::hint::spin_loop();
    }
    Some(StateGuard { interrupts_were_enabled })
}

#[inline(always)]
fn state() -> &'static mut ConsoleState {
    // Sólo con `StateGuard` tomado.
    unsafe { &mut *core::ptr::addr_of_mut!(STATE) }
}

fn physical(addr: usize) -> u64 {
    paging::virt_to_phys(addr) as u64
}

fn is_console_device(dev: &PciDevice) -> bool {
    dev.vendor_id == VIRTIO_VENDOR_ID
        && matches!(dev.device_id, DEVICE_ID_TRANSITIONAL | DEVICE_ID_MODERN)
}

/// Configura la cola `queue` sobre `memory`. Devuelve la cola o `None`.
unsafe fn setup_queue(io: u16, queue: u16, memory: usize) -> Option<Vring> {
    outw(io + REG_QUEUE_SELECT, queue);
    let size = inw(io + REG_QUEUE_SIZE) as usize;
    if size == 0 || size > MAX_QUEUE_SIZE || !size.is_power_of_two() {
        return None;
    }
    core::ptr::write_bytes(memory as *mut u8, 0, QUEUE_BYTES);
    let ring = Vring { base: memory, size, last_used: 0, avail_idx: 0 };
    // Sin interrupciones: se sondea. Con INTx compartida, una interrupción que
    // nadie reconoce se repetiría sin fin.
    core::ptr::write_volatile(ring.avail_ring() as *mut u16, AVAIL_F_NO_INTERRUPT);
    let phys = physical(memory);
    if phys >> 44 != 0 {
        return None;
    }
    outl(io + REG_QUEUE_PFN, (phys / PAGE_SIZE as u64) as u32);
    Some(ring)
}

/// Envía un mensaje de control y espera a que el dispositivo lo recoja.
unsafe fn send_control(st: &mut ConsoleState, id: u32, event: u16, value: u16) -> bool {
    let slots = core::ptr::addr_of_mut!(CONTROL_SLOTS);
    let message = core::ptr::addr_of_mut!((*slots).tx) as *mut u8;
    core::ptr::write_volatile(message as *mut u32, id);
    core::ptr::write_volatile(message.add(4) as *mut u16, event);
    core::ptr::write_volatile(message.add(6) as *mut u16, value);
    st.control_tx.set_descriptor(0, physical(message as usize), CONTROL_MESSAGE_LEN as u32, 0);
    st.control_tx.publish(0);
    outw(st.io_base + REG_QUEUE_NOTIFY, CONTROL_TRANSMIT_QUEUE);
    let deadline = deadline_after_ms(HANDSHAKE_TIMEOUT_MS);
    loop {
        if st.control_tx.pop_used().is_some() {
            return true;
        }
        if read_tsc() > deadline {
            return false;
        }
        core::hint::spin_loop();
    }
}

/// Atiende los mensajes del dispositivo que haya en la cola de control.
unsafe fn process_control_messages(st: &mut ConsoleState) {
    while let Some((id, len)) = st.control_rx.pop_used() {
        let slot = id as usize;
        if slot >= st.control_rx_slot_count {
            continue;
        }
        if len as usize >= CONTROL_MESSAGE_LEN {
            let slots = core::ptr::addr_of!(CONTROL_SLOTS);
            let message = core::ptr::addr_of!((*slots).rx[slot]) as *const u8;
            let port = core::ptr::read_volatile(message as *const u32);
            let event = core::ptr::read_volatile(message.add(4) as *const u16);
            let value = core::ptr::read_volatile(message.add(6) as *const u16);
            if port == CONSOLE_PORT_ID {
                match event {
                    EVENT_DEVICE_ADD => {
                        st.port_added = true;
                        // Listo, y abierto por el invitado: sin PORT_OPEN, QEMU
                        // no entrega la entrada del anfitrión.
                        send_control(st, CONSOLE_PORT_ID, EVENT_PORT_READY, 1);
                        send_control(st, CONSOLE_PORT_ID, EVENT_PORT_OPEN, 1);
                    }
                    EVENT_CONSOLE_PORT => st.port_is_console = true,
                    EVENT_PORT_OPEN => {
                        st.host_connected = value != 0;
                        HOST_CONNECTED.store(value != 0, Ordering::Relaxed);
                    }
                    EVENT_DEVICE_REMOVE => {
                        st.port_added = false;
                        st.host_connected = false;
                        HOST_CONNECTED.store(false, Ordering::Relaxed);
                    }
                    _ => {} // PORT_NAME, RESIZE: nada que hacer
                }
            } else if event == EVENT_DEVICE_ADD {
                // Otro puerto: no se usa.
                send_control(st, port, EVENT_PORT_READY, 0);
            }
        }
        st.control_rx.publish(slot as u16);
        outw(st.io_base + REG_QUEUE_NOTIFY, CONTROL_RECEIVE_QUEUE);
    }
}

/// Busca un virtio-console con el puerto 1 en el bus PCI y, si lo hay, pasa la
/// consola del núcleo a él. Se llama una vez, antes de arrancar los AP (sólo
/// escribe esta CPU durante el cambio). Devuelve si la consola quedó en virtio.
pub fn init(bus: &PciBus) -> bool {
    use crate::drivers::serial;
    let Some(dev) = bus.devices[..bus.count].iter().find(|d| is_console_device(d)) else {
        return false; // lo normal en hierro y en VirtualBox: la consola sigue en el UART
    };
    let location = (dev.bus, dev.device, dev.function);
    if dev.device_id == DEVICE_ID_MODERN {
        serial::write_str("[VIRTIO-CONSOLE] dispositivo solo moderno (sin BAR de E/S): la consola sigue en el UART\n");
        return false;
    }
    let Some(io) = pio::bar0_io(dev) else {
        serial::write_str("[VIRTIO-CONSOLE] BAR0 no es de E/S: la consola sigue en el UART\n");
        return false;
    };
    let Some(guard) = lock_state(HANDSHAKE_TIMEOUT_MS) else { return false; };
    let st = state();
    st.io_base = io;
    st.pci_location = location;
    let failure = unsafe { start_device(st) };
    let (tx_size, rx_size) = (st.tx.size, st.rx.size);
    drop(guard);
    if let Some(reason) = failure {
        serial::write_str("[VIRTIO-CONSOLE] virtio-serial en PCI ");
        write_pci_location(location);
        serial::write_str(": ");
        serial::write_str(reason);
        serial::write_str("; la consola sigue en el UART\n");
        return false;
    }
    // Última línea por el UART; desde aquí, todo por virtio.
    serial::write_str("[VIRTIO-CONSOLE] virtio-serial en PCI ");
    write_pci_location(location);
    serial::write_str(", puerto 1: la consola del nucleo pasa a virtio (el UART queda de respaldo)\n");
    ACTIVE.store(true, Ordering::Release);
    serial::write_str("[VIRTIO-CONSOLE] activa: una notificacion por linea; cola de transmision ");
    serial::write_usize(tx_size);
    serial::write_str(", de recepcion ");
    serial::write_usize(rx_size);
    serial::write_str("\n");
    true
}

/// Reinicia y configura el dispositivo y hace el saludo por la cola de
/// control. `None` si el puerto 1 quedó listo y conectado; si no, el motivo.
unsafe fn start_device(st: &mut ConsoleState) -> Option<&'static str> {
    let io = st.io_base;
    outb(io + REG_DEVICE_STATUS, 0); // reinicio
    outb(io + REG_DEVICE_STATUS, STATUS_ACKNOWLEDGE);
    outb(io + REG_DEVICE_STATUS, STATUS_ACKNOWLEDGE | STATUS_DRIVER);
    let offered = inl(io + REG_DEVICE_FEATURES);
    if offered & FEATURE_MULTIPORT == 0 {
        outb(io + REG_DEVICE_STATUS, STATUS_FAILED);
        return Some("sin MULTIPORT (sólo la virtconsole, que pierde datos si el anfitrión no lee)");
    }
    outl(io + REG_GUEST_FEATURES, FEATURE_MULTIPORT);
    if inl(io + REG_CONFIG_MAX_NR_PORTS) <= CONSOLE_PORT_ID {
        outb(io + REG_DEVICE_STATUS, STATUS_FAILED);
        return Some("menos de 2 puertos");
    }
    let memory = |m: *mut QueueMemory| m as usize;
    let queues = (
        setup_queue(io, RECEIVE_QUEUE, memory(core::ptr::addr_of_mut!(RX_QUEUE_MEMORY))),
        setup_queue(io, TRANSMIT_QUEUE, memory(core::ptr::addr_of_mut!(TX_QUEUE_MEMORY))),
        setup_queue(io, CONTROL_RECEIVE_QUEUE, memory(core::ptr::addr_of_mut!(CONTROL_RX_QUEUE_MEMORY))),
        setup_queue(io, CONTROL_TRANSMIT_QUEUE, memory(core::ptr::addr_of_mut!(CONTROL_TX_QUEUE_MEMORY))),
    );
    let (Some(rx), Some(tx), Some(control_rx), Some(control_tx)) = queues else {
        outb(io + REG_DEVICE_STATUS, STATUS_FAILED);
        return Some("colas no admitidas");
    };
    st.rx = rx;
    st.tx = tx;
    st.control_rx = control_rx;
    st.control_tx = control_tx;
    st.tx_slot_count = TX_SLOT_COUNT.min(st.tx.size);
    st.rx_slot_count = RX_SLOT_COUNT.min(st.rx.size);
    st.control_rx_slot_count = CONTROL_RX_SLOT_COUNT.min(st.control_rx.size);
    let tx_slots = core::ptr::addr_of_mut!(TX_SLOTS) as *mut [u8; TX_SLOT_SIZE];
    for i in 0..st.tx_slot_count {
        st.tx.set_descriptor(i, physical(tx_slots.add(i) as usize), 0, 0);
        st.tx_busy[i] = false;
    }
    let rx_slots = core::ptr::addr_of_mut!(RX_SLOTS) as *mut [u8; RX_SLOT_SIZE];
    for i in 0..st.rx_slot_count {
        st.rx.set_descriptor(i, physical(rx_slots.add(i) as usize), RX_SLOT_SIZE as u32, DESC_F_WRITE);
        st.rx.publish(i as u16);
    }
    let control = core::ptr::addr_of_mut!(CONTROL_SLOTS);
    for i in 0..st.control_rx_slot_count {
        let slot = core::ptr::addr_of_mut!((*control).rx[i]) as usize;
        st.control_rx.set_descriptor(i, physical(slot), CONTROL_RX_SLOT_SIZE as u32, DESC_F_WRITE);
        st.control_rx.publish(i as u16);
    }
    st.tx_current = 0;
    st.tx_fill = 0;
    st.port_added = false;
    st.port_is_console = false;
    st.host_connected = false;
    outb(io + REG_DEVICE_STATUS, STATUS_ACKNOWLEDGE | STATUS_DRIVER | STATUS_DRIVER_OK);
    outw(io + REG_QUEUE_NOTIFY, CONTROL_RECEIVE_QUEUE);
    outw(io + REG_QUEUE_NOTIFY, RECEIVE_QUEUE);
    let _ = inb(io + REG_ISR_STATUS); // limpia una interrupción pendiente, si la hubiera
    if !send_control(st, 0, EVENT_DEVICE_READY, 1) {
        outb(io + REG_DEVICE_STATUS, STATUS_FAILED);
        return Some("el dispositivo no recoge los mensajes de control");
    }
    // DEVICE_ADD del puerto 1 y, si el anfitrión está conectado, su PORT_OPEN.
    let deadline = deadline_after_ms(HANDSHAKE_TIMEOUT_MS);
    while !(st.port_added && st.host_connected) && read_tsc() <= deadline {
        process_control_messages(st);
        core::hint::spin_loop();
    }
    if !st.port_added {
        return Some("sin puerto 1 (falta -device virtserialport,nr=1)");
    }
    if st.port_is_console {
        return Some("el puerto 1 es una consola (pierde datos si el anfitrión no lee)");
    }
    if !st.host_connected {
        return Some("el anfitrión no está conectado al puerto 1");
    }
    None
}

fn write_pci_location((bus, device, function): (u8, u8, u8)) {
    use crate::drivers::serial;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let text = [
        HEX[(bus >> 4) as usize], HEX[(bus & 0xF) as usize], b':',
        HEX[(device >> 4) as usize], HEX[(device & 0xF) as usize], b'.',
        HEX[(function & 0xF) as usize],
    ];
    serial::write_str(core::str::from_utf8(&text).unwrap_or("??:??.?"));
}

#[inline(always)]
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Recoge los slots de transmisión que el dispositivo ya devolvió.
fn reclaim_transmitted(st: &mut ConsoleState) {
    unsafe {
        while let Some((id, _)) = st.tx.pop_used() {
            let slot = id as usize;
            if slot < st.tx_slot_count {
                st.tx_busy[slot] = false;
            }
        }
    }
}

/// Envía el slot en curso con una notificación y prepara el siguiente. Si el
/// dispositivo no devuelve el siguiente slot en `DEVICE_TIMEOUT_MS`, la
/// consola vuelve al UART.
fn submit_current(st: &mut ConsoleState) {
    if st.tx_fill == 0 {
        return;
    }
    let slot = st.tx_current;
    let len = st.tx_fill;
    unsafe {
        st.tx.set_descriptor_len(slot, len as u32);
        st.tx.publish(slot as u16);
        outw(st.io_base + REG_QUEUE_NOTIFY, TRANSMIT_QUEUE);
    }
    LAST_NOTIFY_TSC.store(read_tsc(), Ordering::Relaxed);
    st.tx_busy[slot] = true;
    TX_NOTIFICATIONS.fetch_add(1, Ordering::Relaxed);
    TX_BYTES.fetch_add(len as u64, Ordering::Relaxed);
    st.tx_fill = 0;
    TX_PENDING.store(false, Ordering::Relaxed);
    st.tx_current = (slot + 1) % st.tx_slot_count;
    // El siguiente slot tiene que estar libre antes de escribir en él. Con KVM
    // QEMU atiende la notificación en su hilo (ioeventfd) y lo normal es que
    // ya lo esté; con TCG la atiende en el acto. Si el anfitrión no lee su
    // stdout, QEMU retiene los slots: se espera, como con el UART.
    reclaim_transmitted(st);
    if !st.tx_busy[st.tx_current] {
        return;
    }
    TX_WAITS.fetch_add(1, Ordering::Relaxed);
    let _blocked = crate::drivers::serial::OutputBlocked::begin();
    let deadline = deadline_after_ms(DEVICE_TIMEOUT_MS);
    loop {
        reclaim_transmitted(st);
        if !st.tx_busy[st.tx_current] {
            return;
        }
        if read_tsc() > deadline {
            STALLED.store(true, Ordering::Relaxed);
            ACTIVE.store(false, Ordering::Release);
            return;
        }
        core::hint::spin_loop();
    }
}

/// Escribe un byte en la consola virtio. `false` si no lo aceptó (inactiva,
/// reentrada en esta CPU o dispositivo sin respuesta): el llamador usa el UART.
pub fn write_byte(byte: u8) -> bool {
    if !ACTIVE.load(Ordering::Acquire) {
        return false;
    }
    let Some(_guard) = lock_state(DEVICE_TIMEOUT_MS) else {
        UART_FALLBACK_BYTES.fetch_add(1, Ordering::Relaxed);
        return false;
    };
    if !ACTIVE.load(Ordering::Acquire) {
        return false;
    }
    let st = state();
    unsafe {
        let slots = core::ptr::addr_of_mut!(TX_SLOTS) as *mut [u8; TX_SLOT_SIZE];
        (*slots.add(st.tx_current))[st.tx_fill] = byte;
    }
    st.tx_fill += 1;
    if st.tx_fill == TX_SLOT_SIZE || (byte == b'\n' && notify_due()) {
        submit_current(st);
    } else {
        if byte == b'\n' {
            TX_DEFERRED_LINES.fetch_add(1, Ordering::Relaxed);
        }
        TX_PENDING.store(true, Ordering::Relaxed);
    }
    true
}

/// ¿Toca avisar ya de una línea completa? (ver `BATCH_US`).
fn notify_due() -> bool {
    let window_us = BATCH_US.load(Ordering::Relaxed);
    let hz = crate::time::pit::tsc_hz_cacheado();
    if window_us == 0 || hz == 0 {
        return true;
    }
    read_tsc().wrapping_sub(LAST_NOTIFY_TSC.load(Ordering::Relaxed)) >= hz / 1_000_000 * window_us
}

/// [2.2.0] Respaldo desde el tick de un AP: si hay salida pendiente y el BSP
/// lleva más de 3 ticks sin avisar (colgado con las interrupciones cortadas),
/// la envía esta CPU. Normalmente no hace nada: lo hace `flush_pending` en el
/// tick del BSP.
pub fn flush_if_stale() {
    if !TX_PENDING.load(Ordering::Relaxed) || !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let hz = crate::time::pit::tsc_hz_cacheado();
    if hz == 0 {
        return;
    }
    let stale = hz / crate::time::pit::PIT_HZ as u64 * 3;
    if read_tsc().wrapping_sub(LAST_NOTIFY_TSC.load(Ordering::Relaxed)) >= stale {
        flush_pending();
    }
}

/// [2.2.0] Antes de apagar o reiniciar: envía lo pendiente y espera a que el
/// dispositivo haya recogido todos los slots (como mucho `DEVICE_TIMEOUT_MS`),
/// para que la última línea llegue al anfitrión antes de que la VM se pare.
pub fn flush_and_drain() {
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let Some(_guard) = lock_state(DEVICE_TIMEOUT_MS) else { return; };
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let st = state();
    submit_current(st);
    let deadline = deadline_after_ms(DEVICE_TIMEOUT_MS);
    loop {
        reclaim_transmitted(st);
        if st.tx_busy[..st.tx_slot_count].iter().all(|b| !*b) || read_tsc() > deadline {
            return;
        }
        core::hint::spin_loop();
    }
}

/// La llama el tick del temporizador: envía una línea a medias (un prompt, el
/// eco de una tecla) y atiende los mensajes de control (el anfitrión se
/// conecta o se desconecta). Sin esperar por el cerrojo: si está ocupado, lo
/// hará el siguiente tick.
pub fn flush_pending() {
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let Some(_guard) = lock_state(0) else { return; };
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let st = state();
    unsafe {
        if st.control_rx.has_used() {
            process_control_messages(st);
        }
    }
    if TX_PENDING.load(Ordering::Relaxed) {
        submit_current(st);
    }
}

/// Antes de escribir un pánico: envía lo pendiente si se puede y deja la
/// consola en el UART, que no depende de colas ni de cerrojos.
pub fn release_for_panic() {
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    if let Some(_guard) = lock_state(100) {
        submit_current(state());
    }
    ACTIVE.store(false, Ordering::Release);
}

/// Hay entrada sin leer en la cola de recepción.
pub fn rx_ready() -> bool {
    if !ACTIVE.load(Ordering::Relaxed) {
        return false;
    }
    let Some(_guard) = lock_state(DEVICE_TIMEOUT_MS) else { return false; };
    unsafe { state().rx.has_used() }
}

/// Siguiente byte de entrada. Su búfer (de un byte) vuelve en el acto al
/// dispositivo, con aviso: QEMU entrega entonces lo que tenga retenido.
pub fn read_byte() -> Option<u8> {
    if !ACTIVE.load(Ordering::Relaxed) {
        return None;
    }
    let _guard = lock_state(DEVICE_TIMEOUT_MS)?;
    let st = state();
    loop {
        let (id, len) = unsafe { st.rx.pop_used()? };
        let slot = id as usize;
        if slot >= st.rx_slot_count {
            continue; // cabeza que no es nuestra: no se republica
        }
        let slots = core::ptr::addr_of!(RX_SLOTS) as *const [u8; RX_SLOT_SIZE];
        let byte = unsafe { core::ptr::read_volatile(&(*slots.add(slot))[0]) };
        unsafe {
            st.rx.publish(slot as u16);
            outw(st.io_base + REG_QUEUE_NOTIFY, RECEIVE_QUEUE);
        }
        if len == 0 {
            continue;
        }
        RX_BYTES.fetch_add(1, Ordering::Relaxed);
        return Some(byte);
    }
}

/// Contenido de /proc/virtio_console.
pub fn proc_report() -> alloc::string::String {
    use core::fmt::Write;
    let mut s = alloc::string::String::new();
    let st = state(); // sólo campos fijados en `init`
    let present = st.io_base != 0;
    let _ = writeln!(s, "active {}", if is_active() { 1 } else { 0 });
    let _ = writeln!(s, "present {}", if present { 1 } else { 0 });
    if present {
        let (b, d, f) = st.pci_location;
        let _ = writeln!(s, "pci {:02x}:{:02x}.{:x}", b, d, f);
        let _ = writeln!(s, "port {}", CONSOLE_PORT_ID);
        let _ = writeln!(s, "tx_queue_size {}", st.tx.size);
        let _ = writeln!(s, "rx_queue_size {}", st.rx.size);
    }
    let _ = writeln!(s, "host_connected {}", if HOST_CONNECTED.load(Ordering::Relaxed) { 1 } else { 0 });
    let _ = writeln!(s, "tx_notifications {}", TX_NOTIFICATIONS.load(Ordering::Relaxed));
    let _ = writeln!(s, "tx_bytes {}", TX_BYTES.load(Ordering::Relaxed));
    let _ = writeln!(s, "tx_waits {}", TX_WAITS.load(Ordering::Relaxed));
    let _ = writeln!(s, "tx_deferred_lines {}", TX_DEFERRED_LINES.load(Ordering::Relaxed));
    let _ = writeln!(s, "batch_us {}", BATCH_US.load(Ordering::Relaxed));
    let _ = writeln!(s, "rx_bytes {}", RX_BYTES.load(Ordering::Relaxed));
    let _ = writeln!(s, "uart_fallback_bytes {}", UART_FALLBACK_BYTES.load(Ordering::Relaxed));
    let _ = writeln!(s, "stalled {}", if STALLED.load(Ordering::Relaxed) { 1 } else { 0 });
    // Esperas largas del UART por un anfitrión que no lee y bytes descartados
    // tras darlo por atascado (ver `serial::OUTPUT_BLOCKED_TIMEOUT_MS`).
    let (uart_waits, uart_dropped) = crate::drivers::serial::uart_wait_stats();
    let _ = writeln!(s, "uart_waits {}", uart_waits);
    let _ = writeln!(s, "uart_dropped_bytes {}", uart_dropped);
    s
}
