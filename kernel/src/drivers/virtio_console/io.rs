//! Envío y recepción de bytes, vaciado y el informe de `/proc`.
//!
//! Separado de `drivers/virtio_console.rs` sin cambios en el código (T-263).

use super::*;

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
