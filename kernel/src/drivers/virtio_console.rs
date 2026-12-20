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

// Submódulos separados de este fichero (T-263); se reexportan enteros.
mod device;
mod io;
pub use device::*;
pub use io::*;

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
    let me = crate::arch::percpu::current_index() as u32;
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

