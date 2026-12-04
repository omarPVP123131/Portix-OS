// kernel/src/drivers/virtio_console.rs — Consola del núcleo por virtio-console
// (virtio-serial por PCI, interfaz legacy 0.9.5 con BAR0 de E/S: el
// `-device virtio-serial-pci` + `-device virtconsole` de QEMU, transicional
// por defecto).
//
// Por qué existe: con KVM cada `outb` al UART es una salida de la máquina
// virtual (~20 µs en la CI, que es KVM anidado) y el UART no agrupa bytes; un
// `fork` escribía ~250 bytes de trazas y costaba 4,6 ms. Aquí los bytes se
// acumulan en un búfer y cada línea sale con UNA notificación al dispositivo.
//
// Cómo funciona:
// - Salida: `write_byte` copia el byte en el búfer en curso (un «slot» de la
//   cola de transmisión). El slot se envía al llegar un salto de línea, al
//   llenarse o, si queda una línea a medias (un prompt), en el siguiente tick
//   del temporizador (`flush_pending`, ≤ 10 ms). Sin interrupciones
//   (VRING_AVAIL_F_NO_INTERRUPT): los slots devueltos se recogen al sondear.
// - Entrada: búferes de la cola de recepción ofrecidos al dispositivo;
//   `rx_ready`/`read_byte` los sondean. Con la consola de QEMU en un chardev
//   `mux` compartido con el UART, la entrada va a la virtconsole, así que el
//   núcleo lee de las dos fuentes (ver `serial::read_byte`).
// - Sin MULTIPORT: el puerto 0 usa la cola 0 (recepción) y la 1 (transmisión),
//   y QEMU lo da por conectado al llegar DRIVER_OK.
//
// Respaldo: sin dispositivo (hierro, VirtualBox), con un dispositivo sólo
// moderno (sin BAR de E/S), si el dispositivo deja de devolver búferes, o tras
// un pánico, `write_byte` devuelve `false` y la consola sigue en el UART.
#![allow(dead_code)]

use crate::drivers::bus::pci::{PciBus, PciDevice};
use crate::drivers::net::pio::{self, inb, inl, inw, outb, outl, outw};
use crate::mem::paging;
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

const STATUS_ACKNOWLEDGE: u8 = 1;
const STATUS_DRIVER: u8 = 2;
const STATUS_DRIVER_OK: u8 = 4;
const STATUS_FAILED: u8 = 128;

const VIRTIO_VENDOR_ID: u16 = 0x1AF4;
/// virtio-console transicional (con la interfaz legacy).
const DEVICE_ID_TRANSITIONAL: u16 = 0x1003;
/// virtio-console sólo moderno (virtio 1.0, sin BAR de E/S): no se admite.
const DEVICE_ID_MODERN: u16 = 0x1043;

const RECEIVE_QUEUE: u16 = 0;
const TRANSMIT_QUEUE: u16 = 1;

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

/// Vueltas de espera activa antes de rendirse (cerrojo de otra CPU o slot que
/// el dispositivo no devuelve): decenas de milisegundos. Nunca colgar la consola.
const SPIN_LIMIT: u32 = 20_000_000;
const NO_OWNER: u32 = u32::MAX;

#[repr(C, align(4096))]
struct QueueMemory([u8; QUEUE_BYTES]);

#[repr(C, align(4096))]
struct TxSlots([[u8; TX_SLOT_SIZE]; TX_SLOT_COUNT]);

#[repr(C, align(4096))]
struct RxSlots([[u8; RX_SLOT_SIZE]; RX_SLOT_COUNT]);

static mut RX_QUEUE_MEMORY: QueueMemory = QueueMemory([0; QUEUE_BYTES]);
static mut TX_QUEUE_MEMORY: QueueMemory = QueueMemory([0; QUEUE_BYTES]);
static mut TX_SLOTS: TxSlots = TxSlots([[0; TX_SLOT_SIZE]; TX_SLOT_COUNT]);
static mut RX_SLOTS: RxSlots = RxSlots([[0; RX_SLOT_SIZE]; RX_SLOT_COUNT]);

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
    tx_slot_count: usize,
    tx_busy: [bool; TX_SLOT_COUNT],
    /// Slot que se está llenando y bytes que lleva.
    tx_current: usize,
    tx_fill: usize,
    rx_slot_count: usize,
}

static mut STATE: ConsoleState = ConsoleState {
    io_base: 0,
    pci_location: (0, 0, 0),
    rx: Vring::empty(),
    tx: Vring::empty(),
    tx_slot_count: 0,
    tx_busy: [false; TX_SLOT_COUNT],
    tx_current: 0,
    tx_fill: 0,
    rx_slot_count: 0,
};

/// La consola sale por virtio (si no, por el UART).
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Hay bytes en el slot en curso sin enviar (una línea a medias).
static TX_PENDING: AtomicBool = AtomicBool::new(false);
/// El dispositivo dejó de devolver slots y la consola volvió al UART.
static STALLED: AtomicBool = AtomicBool::new(false);
/// CPU que tiene el estado (índice) o `NO_OWNER`.
static OWNER: AtomicU32 = AtomicU32::new(NO_OWNER);

static TX_NOTIFICATIONS: AtomicU64 = AtomicU64::new(0);
static TX_BYTES: AtomicU64 = AtomicU64::new(0);
static RX_BYTES: AtomicU64 = AtomicU64::new(0);
/// Bytes que fueron al UART con la consola virtio activa (reentrada en la
/// misma CPU, por ejemplo una excepción en mitad de una escritura).
static UART_FALLBACK_BYTES: AtomicU64 = AtomicU64::new(0);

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
/// suelta en `spin_limit` vueltas.
fn lock_state(spin_limit: u32) -> Option<StateGuard> {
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
    let mut spins = 0u32;
    while OWNER.compare_exchange_weak(NO_OWNER, me, Ordering::Acquire, Ordering::Relaxed).is_err() {
        spins += 1;
        if spins > spin_limit {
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

/// Busca un virtio-console en el bus PCI y, si lo hay, pasa la consola del
/// núcleo a él. Se llama una vez, antes de arrancar los AP (sólo escribe esta
/// CPU durante el cambio). Devuelve si la consola quedó en virtio.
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
    let Some(_guard) = lock_state(SPIN_LIMIT) else { return false; };
    let st = state();
    unsafe {
        outb(io + REG_DEVICE_STATUS, 0); // reinicio
        outb(io + REG_DEVICE_STATUS, STATUS_ACKNOWLEDGE);
        outb(io + REG_DEVICE_STATUS, STATUS_ACKNOWLEDGE | STATUS_DRIVER);
        let _offered = inl(io + REG_DEVICE_FEATURES);
        // Ni MULTIPORT ni SIZE ni EMERG_WRITE: un único puerto, el 0.
        outl(io + REG_GUEST_FEATURES, 0);
        let rx_memory = core::ptr::addr_of_mut!(RX_QUEUE_MEMORY) as usize;
        let tx_memory = core::ptr::addr_of_mut!(TX_QUEUE_MEMORY) as usize;
        let (Some(rx), Some(tx)) = (setup_queue(io, RECEIVE_QUEUE, rx_memory), setup_queue(io, TRANSMIT_QUEUE, tx_memory)) else {
            outb(io + REG_DEVICE_STATUS, STATUS_FAILED);
            drop(_guard);
            serial::write_str("[VIRTIO-CONSOLE] colas no admitidas: la consola sigue en el UART\n");
            return false;
        };
        st.io_base = io;
        st.pci_location = location;
        st.rx = rx;
        st.tx = tx;
        st.tx_slot_count = TX_SLOT_COUNT.min(st.tx.size);
        st.rx_slot_count = RX_SLOT_COUNT.min(st.rx.size);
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
        st.tx_current = 0;
        st.tx_fill = 0;
        outb(io + REG_DEVICE_STATUS, STATUS_ACKNOWLEDGE | STATUS_DRIVER | STATUS_DRIVER_OK);
        // Avisa de los búferes de recepción: QEMU entrega lo que tenga retenido.
        outw(io + REG_QUEUE_NOTIFY, RECEIVE_QUEUE);
        let _ = inb(io + REG_ISR_STATUS); // limpia una interrupción pendiente, si la hubiera
    }
    let (tx_size, rx_size) = (st.tx.size, st.rx.size);
    drop(_guard);
    // Última línea por el UART; desde aquí, todo por virtio.
    serial::write_str("[VIRTIO-CONSOLE] virtio-serial en PCI ");
    write_pci_location(location);
    serial::write_str(": la consola del nucleo pasa a virtio (el UART queda de respaldo)\n");
    ACTIVE.store(true, Ordering::Release);
    serial::write_str("[VIRTIO-CONSOLE] activa: una notificacion por linea; cola de transmision ");
    serial::write_usize(tx_size);
    serial::write_str(", de recepcion ");
    serial::write_usize(rx_size);
    serial::write_str("\n");
    true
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
/// dispositivo no devuelve ningún slot, la consola vuelve al UART.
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
    st.tx_busy[slot] = true;
    TX_NOTIFICATIONS.fetch_add(1, Ordering::Relaxed);
    TX_BYTES.fetch_add(len as u64, Ordering::Relaxed);
    st.tx_fill = 0;
    TX_PENDING.store(false, Ordering::Relaxed);
    st.tx_current = (slot + 1) % st.tx_slot_count;
    // El siguiente slot tiene que estar libre antes de escribir en él. Con KVM
    // QEMU atiende la notificación en su hilo (ioeventfd) y lo normal es que
    // ya lo esté; con TCG la atiende en el acto.
    let mut spins = 0u32;
    loop {
        reclaim_transmitted(st);
        if !st.tx_busy[st.tx_current] {
            return;
        }
        spins += 1;
        if spins > SPIN_LIMIT {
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
    let Some(_guard) = lock_state(SPIN_LIMIT) else {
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
    if byte == b'\n' || st.tx_fill == TX_SLOT_SIZE {
        submit_current(st);
    } else {
        TX_PENDING.store(true, Ordering::Relaxed);
    }
    true
}

/// Envía una línea a medias (un prompt, el eco de una tecla). La llama el
/// tick del temporizador: sin espera por el cerrojo, si está ocupado lo
/// enviará quien lo tiene o el siguiente tick.
pub fn flush_pending() {
    if !TX_PENDING.load(Ordering::Relaxed) || !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let Some(_guard) = lock_state(0) else { return; };
    if ACTIVE.load(Ordering::Acquire) {
        submit_current(state());
    }
}

/// Antes de escribir un pánico: envía lo pendiente si se puede y deja la
/// consola en el UART, que no depende de colas ni de cerrojos.
pub fn release_for_panic() {
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    if let Some(_guard) = lock_state(1_000_000) {
        submit_current(state());
    }
    ACTIVE.store(false, Ordering::Release);
}

/// Hay entrada sin leer en la cola de recepción.
pub fn rx_ready() -> bool {
    if !ACTIVE.load(Ordering::Relaxed) {
        return false;
    }
    let Some(_guard) = lock_state(SPIN_LIMIT) else { return false; };
    unsafe { state().rx.has_used() }
}

/// Siguiente byte de entrada. Su búfer (de un byte) vuelve en el acto al
/// dispositivo, con aviso: QEMU entrega entonces lo que tenga retenido.
pub fn read_byte() -> Option<u8> {
    if !ACTIVE.load(Ordering::Relaxed) {
        return None;
    }
    let _guard = lock_state(SPIN_LIMIT)?;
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
        let _ = writeln!(s, "tx_queue_size {}", st.tx.size);
        let _ = writeln!(s, "rx_queue_size {}", st.rx.size);
    }
    let _ = writeln!(s, "tx_notifications {}", TX_NOTIFICATIONS.load(Ordering::Relaxed));
    let _ = writeln!(s, "tx_bytes {}", TX_BYTES.load(Ordering::Relaxed));
    let _ = writeln!(s, "rx_bytes {}", RX_BYTES.load(Ordering::Relaxed));
    let _ = writeln!(s, "uart_fallback_bytes {}", UART_FALLBACK_BYTES.load(Ordering::Relaxed));
    let _ = writeln!(s, "stalled {}", if STALLED.load(Ordering::Relaxed) { 1 } else { 0 });
    s
}
