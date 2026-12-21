//! El mando PS/2 (8042) al arrancar: vacía su FIFO y deja el teclado y el ratón con reloj,
//! traducción e interrupciones.
//!
//! Separado de `main.rs` sin cambios en el código (T-266).

/// Vacía el FIFO del 8042 y configura el mando (0x43) y el teclado (0xF4).
// ── Drenar FIFO PS/2 ──────────────────────────────────────────────
// Los bytes basura en el FIFO del 8042 (p.ej. BAT completion del
// teclado durante el boot) bloquean la generacion de nuevas IRQs: el
// 8042 solo genera IRQ1/IRQ12 en la transicion vacio→no-vacio.
// Si el FIFO contiene bytes viejos, las IRQs nunca se disparan.
pub fn start() {
    // SAFETY: puertos de E/S 0x60/0x64/0x80 del 8042 en el arranque, con una sola CPU y antes de
    // que nadie más use el mando; `in`/`out` no tocan memoria.
    unsafe {
        let mut drained = 0u32;
        for _ in 0..256 {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack));
            if st & 0x01 == 0 { break; }
            let _byte: u8;
            core::arch::asm!("in al, dx", out("al") _byte, in("dx") 0x60u16, options(nostack));
            drained += 1;
        }
        if drained > 0 {
            crate::drivers::serial::write_str("[PS2] drained ");
            crate::drivers::serial::write_usize(drained as usize);
            crate::drivers::serial::write_str(" stale bytes\n");
        }

        // Segunda fase: habilitar reloj del teclado (bit4=0) + traduccion (bit6=1)
        // La primera fase en mouse.rs deshabilito el reloj para evitar interferencia.
        loop {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack));
            if st & 0x02 == 0 { break; }
            core::arch::asm!("out 0x80, al", in("al") 0u8, options(nostack, nomem));
        }
        core::arch::asm!("out dx, al", in("dx") 0x64u16, in("al") 0x60u8, options(nostack));
        core::arch::asm!("out 0x80, al", in("al") 0u8, options(nostack, nomem));
        loop {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack));
            if st & 0x02 == 0 { break; }
            core::arch::asm!("out 0x80, al", in("al") 0u8, options(nostack, nomem));
        }
        // 0x43 = IRQ1+IRQ12+translation ON, keyboard+mouse clock enabled
        core::arch::asm!("out dx, al", in("dx") 0x60u16, in("al") 0x43u8, options(nostack));
        crate::drivers::serial::log("PS2", "config 0x43 (kbd clock + translation ON)");

        // Habilitar scanning del teclado (0xF4)
        // El ACK (0xFA) llega via IRQ1 → SCANCODE_BUF (se ignora)
        loop {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack));
            if st & 0x02 == 0 { break; }
            core::arch::asm!("out 0x80, al", in("al") 0u8, options(nostack, nomem));
        }
        core::arch::asm!("out dx, al", in("dx") 0x60u16, in("al") 0xF4u8, options(nostack, nomem));
        crate::drivers::serial::log("KBD", "enable cmd sent (0xF4)");
    }
}
