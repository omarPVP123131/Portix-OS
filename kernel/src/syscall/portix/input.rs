//! Ratón, teclado sin bloqueo y datos del framebuffer para los programas nativos.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_GET_MOUSE & SYS_POLL_KEY ─────────────────────────────────────────

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct UserMouseEvent {
        pub x: i32,
        pub y: i32,
        pub buttons: u8,
        // [T-224] Relleno explícito (el que antes ponía el compilador): `Plain` no admite huecos.
        pub _pad0: [u8; 3],
        pub scroll_delta: i32,
    }
}

/// [T-171, RFC-0004] El ratón y el teclado globales son hardware: solo root,
/// como IOPORT y el resto (opción (a) de RFC-0004; la concesión por dispositivo
/// de T-139 lo afinará). Antes cualquier proceso leía lo que tecleaba otro
/// usuario. Se comprueba antes de tocar el búfer.
pub(in crate::syscall) fn sys_get_mouse(ptr: usize) -> i64 {
    // [T-139] Concesión del dispositivo de entrada (la que init da al
    // escritorio y la consola a lo que el usuario lanza); root sin ella, no.
    if !has_device_grant(process::types::DEV_KIND_INPUT, 0, 0) { return -1; } // -EPERM
    if !verify_user_buffer(ptr, core::mem::size_of::<UserMouseEvent>()) {
        return -14;
    }
    crate::drivers::input::mouse::poll_global_mouse();
    let guard = crate::drivers::input::mouse::GLOBAL_MOUSE.lock();
    let ev = UserMouseEvent {
        x: guard.x,
        y: guard.y,
        buttons: guard.buttons,
        _pad0: [0; 3],
        scroll_delta: guard.scroll_delta,
    };
    drop(guard);

    let bytes = crate::mem::plain::as_bytes(&ev);
    if paging::copy_to_user(ptr, bytes).is_err() {
        return -14;
    }
    0
}

crate::mem::plain::plain_struct! {
    /// SYS_FB_INFO: copia a Ring 3 el modo REAL del LFB (leído del hardware VBE/VESA).
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct UserFbInfo { pub phys: u64, pub width: u32, pub height: u32, pub bpp: u32, pub pitch: u32 }
}

pub(in crate::syscall) fn sys_fb_info(ptr: usize) -> i64 {
    if !verify_user_buffer(ptr, core::mem::size_of::<UserFbInfo>()) { return -14; }
    let m = *crate::graphics::driver::framebuffer::FB_MODE.lock();
    if m.width == 0 { return -19; } // ENODEV: sin framebuffer lineal
    let info = UserFbInfo { phys: m.phys, width: m.width as u32, height: m.height as u32, bpp: m.bpp as u32, pitch: m.pitch as u32 };
    let bytes = crate::mem::plain::as_bytes(&info);
    if paging::copy_to_user(ptr, bytes).is_err() { return -14; }
    0
}

pub(in crate::syscall) fn sys_poll_key() -> i64 {
    // Devuelve el byte leido o -1 como centinela de "sin tecla" (no es errno; la prueba 2296 lo exige exacto).
    // [T-171, RFC-0004] Solo root, como GET_MOUSE. Sin euid 0, EACCES y no
    // EPERM: EPERM es -1, el centinela de «sin tecla» (decisión del 2026-12-08).
    // Se comprueba antes de leer: un proceso sin root no consume la tecla.
    // [T-139] Concesión del dispositivo de entrada, como GET_MOUSE.
    if !has_device_grant(process::types::DEV_KIND_INPUT, 0, 0) { return -13; } // -EACCES
    // 1. Check serial COM1. [T-112 L2] Salvo la sesión de escritorio que lanza init: corre en
    // segundo plano y se quedaría con las órdenes que llegan por la serie para la consola.
    if process::current_pid() != crate::ui::desktop::session() {
        if let Some(b) = crate::process::tty_read_byte() {
            let ch = if b == b'\r' { b'\n' } else { b };
            return ch as i64;
        }
    }
    // 2. Anillo del teclado: [T-247] quien lo lee se queda con él hasta que
    // sale, y con otro dueño vivo no hay tecla para este proceso.
    if !claim_keyboard(process::current_pid()) { return -1; }
    while let Some(translated) = next_ring3_key() {
        let code: i64 = match translated {
            // [T-229] Punto de código Latin-1: con `es` o `latam`, también á, ñ, ¿… (0xA0..=0xFF).
            Some(Key::Char(c)) => c as i64,
            Some(Key::Enter) => b'\n' as i64,
            Some(Key::Backspace) => 0x08,
            Some(Key::Tab) => b'\t' as i64,
            Some(Key::Escape) => 0x1B,
            // [T-111] Las teclas que no son un byte se entregan con códigos ≥ 0x100 (antes se
            // perdían): la Terminal de portix-wm las traduce a secuencias xterm para bash y nano.
            // `portix_rt::gfx::poll_key` las salta; `poll_tecla` las da.
            Some(k) => special_key(k),
            None => 0,
        };
        if code != 0 { return code; }
    }
    -1
}

/// [T-111] Código ≥ 0x100 de una tecla especial para `sys_poll_key` (la tabla está en
/// `portix_rt::gfx::teclas`, y la usa `kernel/src/ui/vt.rs` en la Terminal de portix-wm).
fn special_key(k: Key) -> i64 {
    match k {
        Key::Up => 0x101, Key::Down => 0x102, Key::Left => 0x103, Key::Right => 0x104,
        Key::Home => 0x105, Key::End => 0x106, Key::PageUp => 0x107, Key::PageDown => 0x108,
        Key::Insert => 0x109, Key::Delete => 0x10A,
        Key::F1 => 0x111, Key::F2 => 0x112, Key::F3 => 0x113, Key::F4 => 0x114,
        Key::F5 => 0x115, Key::F6 => 0x116, Key::F7 => 0x117, Key::F8 => 0x118,
        Key::F9 => 0x119, Key::F10 => 0x11A, Key::F11 => 0x11B, Key::F12 => 0x11C,
        _ => 0,
    }
}
