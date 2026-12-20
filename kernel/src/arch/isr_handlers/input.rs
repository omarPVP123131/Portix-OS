//! Colas de teclado y ratón, espera de stdin e IRQ 1 y 12.
//!
//! Separado de `arch/isr_handlers.rs` sin cambios en el código (T-262).

use super::*;

// ── Input ring buffers ─────────────────────────────────────────────────────
// SCANCODE_BUF  → kernel UI (main loop)
// RING3_SCANCODE_BUF → ring-3 stdin (syscall)
// MOUSE_BUF     → mouse bytes via IRQ12

pub const SCANCODE_BUF_SIZE: usize = 1024;
pub const RING3_BUF_SIZE: usize = 256;
pub const MOUSE_BUF_SIZE: usize = 128;

static mut SCANCODE_BUF: [u8; SCANCODE_BUF_SIZE] = [0u8; SCANCODE_BUF_SIZE];
static SCANCODE_HEAD: AtomicU32 = AtomicU32::new(0);
static SCANCODE_TAIL: AtomicU32 = AtomicU32::new(0);

static mut RING3_SCANCODE_BUF: [u8; RING3_BUF_SIZE] = [0u8; RING3_BUF_SIZE];
static RING3_HEAD: AtomicU32 = AtomicU32::new(0);
static RING3_TAIL: AtomicU32 = AtomicU32::new(0);

static mut MOUSE_BUF: [u8; MOUSE_BUF_SIZE] = [0u8; MOUSE_BUF_SIZE];
static MOUSE_HEAD: AtomicU32 = AtomicU32::new(0);
static MOUSE_TAIL: AtomicU32 = AtomicU32::new(0);

fn push_ring(buf: &mut [u8], head: &AtomicU32, tail: &AtomicU32, size: u32, byte: u8) {
    let h = head.load(Ordering::Relaxed);
    let t = tail.load(Ordering::Relaxed);
    let next = (h + 1) % size;
    if next == t {
        tail.store((t + 1) % size, Ordering::Relaxed);
    }
    buf[h as usize] = byte;
    head.store(next, Ordering::Relaxed);
}

fn pop_ring(head: &AtomicU32, tail: &AtomicU32, buf: &[u8], size: u32) -> Option<u8> {
    let h = head.load(Ordering::Relaxed);
    let t = tail.load(Ordering::Relaxed);
    if h == t { return None; }
    let byte = unsafe { *buf.as_ptr().add(t as usize) };
    tail.store((t + 1) % size, Ordering::Relaxed);
    Some(byte)
}

pub fn push_scancode(sc: u8) {
    unsafe {
        push_ring(&mut SCANCODE_BUF, &SCANCODE_HEAD, &SCANCODE_TAIL, SCANCODE_BUF_SIZE as u32, sc);
        push_ring(&mut RING3_SCANCODE_BUF, &RING3_HEAD, &RING3_TAIL, RING3_BUF_SIZE as u32, sc);
    }
}

pub fn pop_scancode() -> Option<u8> {
    pop_ring(&SCANCODE_HEAD, &SCANCODE_TAIL, unsafe { &SCANCODE_BUF }, SCANCODE_BUF_SIZE as u32)
}

/// [T-112] Las teclas se copian a los dos anillos, pero el de la consola solo vale mientras la
/// consola está en primer plano: lo tecleado para un programa (`run`, la sesión de bash o
/// portix-wm, que las lee del anillo de Ring 3) no debe aparecer en la línea de la consola al
/// volver. Se llama al terminar cada programa en primer plano; `tomar_vaciado` avisa al bucle
/// principal de que reinicie el estado del teclado (Mayúsculas o Ctrl pulsadas a medias).
pub fn vaciar_scancodes_consola() {
    while pop_scancode().is_some() {}
    VACIADO_CONSOLA.store(true, Ordering::Release);
}

static VACIADO_CONSOLA: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// ¿Se vació el anillo de la consola desde la última vez? (Y lo olvida.)
pub fn tomar_vaciado() -> bool {
    VACIADO_CONSOLA.swap(false, Ordering::AcqRel)
}

pub fn pop_ring3_scancode() -> Option<u8> {
    pop_ring(&RING3_HEAD, &RING3_TAIL, unsafe { &RING3_SCANCODE_BUF }, RING3_BUF_SIZE as u32)
}

pub fn push_mouse_byte(byte: u8) {
    unsafe {
        push_ring(&mut MOUSE_BUF, &MOUSE_HEAD, &MOUSE_TAIL, MOUSE_BUF_SIZE as u32, byte);
    }
}

pub fn pop_mouse_byte() -> Option<u8> {
    pop_ring(&MOUSE_HEAD, &MOUSE_TAIL, unsafe { &MOUSE_BUF }, MOUSE_BUF_SIZE as u32)
}

// Process blocked on stdin — AtomicU64 para acceso seguro desde IRQ1
static BLOCKED_STDIN_PID: AtomicU64 = AtomicU64::new(0);

pub fn set_stdin_blocked(pid: u64) {
    BLOCKED_STDIN_PID.store(pid, Ordering::Release);
}

pub fn clear_stdin_blocked() {
    BLOCKED_STDIN_PID.store(0, Ordering::Release);
}

/// [T-190, RFC-0025] Borra el registro sólo si sigue siendo `pid`: el lector
/// al que una señal saca de la espera (EINTR) deja de ser «el bloqueado en
/// stdin»; si no, una tecla posterior despertaría a ese pid en otra espera (o
/// a otro proceso que heredara el pid tras un SIGKILL).
pub fn clear_stdin_blocked_si(pid: u64) {
    let _ = BLOCKED_STDIN_PID.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Relaxed);
}

/// PID bloqueado en stdin (0 = ninguno), para despertarlo sin tomar cerrojos bloqueantes.
pub fn stdin_blocked_pid() -> u64 { BLOCKED_STDIN_PID.load(Ordering::Acquire) }

/// [T-191] Despertar del lector del teclado aplazado (tabla ocupada).
static DESPERTAR_STDIN_PENDIENTE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// [T-191, RFC-0025] Despierta al proceso bloqueado leyendo el teclado SIN
/// esperar por la tabla de procesos: la llaman la IRQ 1 y el bombeo del
/// terminal desde el tick, donde un `lock()` giraría para siempre con IF=0 si
/// la CPU interrumpida ya tenía la tabla (antes buscaba el pid con
/// `process_by_pid`, que la toma con espera). Con la tabla ocupada lo deja al
/// tick (`despertar_stdin_desde_tick`), que reintenta hasta lograrlo: el
/// despertar no se pierde y se retrasa como mucho un tick.
pub fn wake_stdin_blocked() {
    if !intentar_despertar_stdin() {
        DESPERTARES_STDIN_APLAZADOS.fetch_add(1, Ordering::Relaxed);
        DESPERTAR_STDIN_PENDIENTE.store(true, Ordering::Release);
    }
}

/// true si no queda nada por hacer; false si la tabla estaba ocupada.
fn intentar_despertar_stdin() -> bool {
    let pid = BLOCKED_STDIN_PID.load(Ordering::Acquire);
    if pid == 0 { return true; }
    match crate::process::wake_blocked_without_wait(pid) {
        None => false,
        Some(desperto) => {
            // Sólo si sigue siendo el mismo lector (otro pudo registrarse ya).
            if desperto { let _ = BLOCKED_STDIN_PID.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Relaxed); }
            true
        }
    }
}

/// [T-191] Lo llama el tick del planificador en cada CPU: reintenta el
/// despertar aplazado con `try_lock` (si la tabla sigue ocupada, al siguiente).
pub fn despertar_stdin_desde_tick() {
    if !DESPERTAR_STDIN_PENDIENTE.load(Ordering::Acquire) { return; }
    if !DESPERTAR_STDIN_PENDIENTE.swap(false, Ordering::AcqRel) { return; }
    if !intentar_despertar_stdin() { DESPERTAR_STDIN_PENDIENTE.store(true, Ordering::Release); }
}

/// [T-191] Manejadores de la IRQ 1 terminados (gancho «irq1_con_tabla» de
/// /proc/ipc: sabe así que la IRQ acabó, no sólo que entró).
pub static IRQ1_TERMINADAS: AtomicU64 = AtomicU64::new(0);
/// [T-191] Despertares del lector del teclado que la IRQ (o el bombeo del
/// tick) no pudo hacer porque la tabla de procesos estaba ocupada y dejó al
/// tick (`despertares_teclado_aplazados` de /proc/ipc).
pub static DESPERTARES_STDIN_APLAZADOS: AtomicU64 = AtomicU64::new(0);

#[no_mangle]
extern "C" fn irq1_handler_rust(scancode: u8) {
    // [T-191] Todo el manejador cuenta como aviso de IRQ: una toma con espera
    // aquí sube `cerrojos_con_espera_en_aviso_irq` de /proc/ipc.
    let _marca = crate::arch::spinlock::entrar_aviso_irq();
    if crate::ipc::irq_routed(1) != 0 { // [2.2.0] sin volver a contar la IRQ (ya la contó el stub)
        crate::ipc::notify_irq(1);
    }
    push_scancode(scancode);
    wake_stdin_blocked();
    IRQ1_TERMINADAS.fetch_add(1, Ordering::Release);
}

static IRQ12_COUNT: AtomicU64 = AtomicU64::new(0);
/// Tick when IRQ12 last fired (for polling timeout in main loop).
static IRQ12_LAST_TICK: AtomicU64 = AtomicU64::new(0);
pub fn mouse_irq_count() -> u64 { IRQ12_COUNT.load(core::sync::atomic::Ordering::Relaxed) }
pub fn mouse_last_irq_tick() -> u64 { IRQ12_LAST_TICK.load(core::sync::atomic::Ordering::Relaxed) }

#[no_mangle]
extern "C" fn irq12_handler_rust(byte: u8) {
    let _marca = crate::arch::spinlock::entrar_aviso_irq(); // [T-191]
    IRQ12_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    IRQ12_LAST_TICK.store(crate::time::pit::ticks(), core::sync::atomic::Ordering::Relaxed);
    if crate::ipc::irq_routed(12) != 0 {
        crate::ipc::notify_irq(12);
    }
    push_mouse_byte(byte);
}
