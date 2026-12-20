//! Arranque del dispositivo: colas, mensajes de control y negociación.
//!
//! Separado de `drivers/virtio_console.rs` sin cambios en el código (T-263).

use super::*;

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
pub(super) unsafe fn process_control_messages(st: &mut ConsoleState) {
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
