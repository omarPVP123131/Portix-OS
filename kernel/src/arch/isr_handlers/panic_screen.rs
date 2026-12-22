//! Pantalla de pánico del núcleo.
//!
//! Separado de `arch/isr_handlers.rs` sin cambios en el código (T-262).

use super::*;

pub(super) mod pal {
    use crate::graphics::driver::framebuffer::Color;
    pub const PANIC_BG:      Color = Color::new(0x0A, 0x00, 0x00);
    pub const PANIC_BG2:     Color = Color::new(0x18, 0x00, 0x02);
    pub const PANIC_RED:     Color = Color::new(0xBB, 0x00, 0x10);
    pub const PANIC_CRIMSON: Color = Color::new(0xFF, 0x20, 0x20);
    pub const PANIC_ORANGE:  Color = Color::new(0xFF, 0x88, 0x00);
    pub const PANIC_DIM:     Color = Color::new(0x28, 0x00, 0x05);
    pub const PANIC_PANEL:   Color = Color::new(0x14, 0x00, 0x02);
    pub const PANIC_HINT:    Color = Color::new(0xFF, 0xCC, 0x88);
    pub const PF_BG_L:       Color = Color::new(0x00, 0x04, 0x16);
    pub const PF_BG_R:       Color = Color::new(0x02, 0x07, 0x1E);
    pub const PF_GOLD:       Color = Color::new(0xFF, 0xD7, 0x00);
    pub const PF_GOLD_DIM:   Color = Color::new(0x60, 0x50, 0x00);
    pub const PF_OUTLINE:    Color = Color::new(0x06, 0x1A, 0x55);
    pub const PF_GRID:       Color = Color::new(0x04, 0x0E, 0x30);
    pub const PF_GREEN:      Color = Color::new(0x00, 0xFF, 0x88);
    pub const PF_GRAY:       Color = Color::new(0x22, 0x30, 0x40);
    pub const PF_BLUE:       Color = Color::new(0x44, 0xAA, 0xFF);
    pub const GP_BG:         Color = Color::new(0x08, 0x00, 0x14);
    pub const GP_BG2:        Color = Color::new(0x10, 0x00, 0x22);
    pub const GP_VIOLET:     Color = Color::new(0xAA, 0x00, 0xFF);
    pub const GP_MAGENTA:    Color = Color::new(0xFF, 0x00, 0xCC);
    pub const GP_PINK:       Color = Color::new(0xFF, 0x88, 0xEE);
    pub const GP_DIM:        Color = Color::new(0x22, 0x00, 0x38);
    pub const GP_YELLOW:     Color = Color::new(0xFF, 0xEE, 0x00);
    pub const DF_BG:         Color = Color::new(0x00, 0x06, 0x01);
    pub const DF_GREEN:      Color = Color::new(0x00, 0xFF, 0x44);
    pub const WHITE:         Color = Color::WHITE;
    pub const LIGHT:         Color = Color::new(0xCC, 0xDD, 0xEE);
    pub const MID:           Color = Color::new(0x66, 0x77, 0x88);
    pub const AMBER:         Color = Color::new(0xFF, 0xAA, 0x00);
    pub const REG_BG:        Color = Color::new(0x08, 0x08, 0x12);
    pub const REG_BORDER:    Color = Color::new(0x22, 0x22, 0x36);
}

// ═══════════════════════════════════════════════════════════════════════════════
//  PRIMITIVAS GRÁFICAS
// ═══════════════════════════════════════════════════════════════════════════════

pub(super) fn grad_v(c: &mut Console, top: Color, bot: Color) {
    let (w, h) = (c.width(), c.height());
    for y in 0..h {
        let t = (y as u32 * 255 / h.max(1) as u32) as u8;
        c.fill_rect(0, y, w, 1, top.blend(bot, 255 - t));
    }
}

fn grad_h_bar(c: &mut Console, x: usize, y: usize, w: usize, h: usize, l: Color, r: Color) {
    for i in 0..w {
        let t = (i as u32 * 255 / w.max(1) as u32) as u8;
        c.fill_rect(x + i, y, 1, h, l.blend(r, 255 - t));
    }
}

pub(super) fn dot_grid(c: &mut Console, sx: usize, sy: usize, ex: usize, ey: usize, step: usize, col: Color) {
    let mut y = sy;
    while y < ey {
        let mut x = sx;
        while x < ex { c.fill_rect(x, y, 1, 1, col); x += step; }
        y += step;
    }
}

pub(super) fn watermark(c: &mut Console, s: &str, col: Color) {
    let (w, h) = (c.width(), c.height());
    let sw = s.len() * 9 + 40;
    let mut row = 0usize;
    let mut base_y = 0i32;
    while base_y < h as i32 {
        let ox = if row % 2 == 0 { 0 } else { (sw / 2) as i32 };
        let mut x = ox;
        while x < w as i32 {
            if x >= 0 { c.write_at(s, x as usize, base_y as usize, col); }
            x += sw as i32;
        }
        base_y += 32; row += 1;
    }
}

fn panel(c: &mut Console, x: usize, y: usize, w: usize, h: usize, bg: Color, border: Color) {
    c.fill_rect(x, y, w, h, bg);
    c.fill_rect(x, y, w, 1, border);
    c.fill_rect(x, y + h - 1, w, 1, border);
    c.fill_rect(x, y, 1, h, border);
    c.fill_rect(x + w - 1, y, 1, h, border);
}

fn accent_bar(c: &mut Console, x: usize, y: usize, h: usize, col: Color) {
    c.fill_rect(x, y, 2, h, col);
    c.fill_rect(x + 2, y, 1, h, col.dim(80));
}

pub(super) fn badge(c: &mut Console, s: &str, x: usize, y: usize, fg: Color, bg: Color) {
    let bw = s.len() * 9 + 14;
    c.fill_rounded(x, y, bw, 16, 3, bg);
    c.write_at(s, x + 7, y + 4, fg);
}

pub(super) fn write_glow(c: &mut Console, s: &str, x: usize, y: usize, fg: Color, glow: Color) {
    for dy in 0usize..=2 { for dx in 0usize..=2 {
        if dx == 1 && dy == 1 { continue; }
        c.write_at(s, x.saturating_add(dx).saturating_sub(1),
                      y.saturating_add(dy).saturating_sub(1), glow);
    }}
    c.write_at(s, x, y, fg);
}

pub(super) fn write_glow_tall(c: &mut Console, s: &str, x: usize, y: usize, fg: Color, glow: Color) {
    for dy in 0usize..=4 { for dx in 0usize..=4 {
        if dx == 2 && dy == 2 { continue; }
        c.write_at_tall(s, x.saturating_add(dx).saturating_sub(2),
                           y.saturating_add(dy).saturating_sub(2), glow);
    }}
    c.write_at_tall(s, x, y, fg);
}

pub(super) fn diamond_sep(c: &mut Console, y: usize, col: Color) {
    let w = c.width();
    c.fill_rect(0, y, w, 1, col.dim(40));
    let mut x = 20usize;
    while x + 5 < w {
        c.fill_rect(x+2, y.saturating_sub(2), 1, 1, col.dim(180));
        c.fill_rect(x+1, y.saturating_sub(1), 3, 1, col.dim(180));
        c.fill_rect(x,   y,                   5, 1, col);
        c.fill_rect(x+1, y+1,                 3, 1, col.dim(180));
        c.fill_rect(x+2, y+2,                 1, 1, col.dim(180));
        x += 48;
    }
}

fn energy_bars(c: &mut Console, x: usize, y: usize, col: Color) {
    let widths = [220usize, 160, 100, 55, 24];
    for (i, &w) in widths.iter().enumerate() {
        let by = y + i * 7;
        c.fill_rect(x, by, w, 4, col.dim(20));
        for px in 0..w {
            let a = 230u8.saturating_sub((px as u32 * 190 / w.max(1) as u32) as u8);
            c.fill_rect(x + px, by, 1, 4, col.dim(a));
        }
    }
}

pub(super) fn section_title(c: &mut Console, s: &str, x: usize, y: usize, col: Color) {
    c.write_at(s, x, y, col);
    c.fill_rect(x, y + 11, s.len() * 9 + 16, 1, col.dim(55));
}

fn reg_row_w(c: &mut Console, reg: &str, val: u64,
             x: usize, y: usize, col_w: usize, ph: usize,
             accent: Color, label_col: Color, val_col: Color) {
    c.fill_rect(x, y, col_w, ph, pal::REG_BG);
    c.fill_rect(x, y, col_w, 1, pal::REG_BORDER);
    c.fill_rect(x, y + ph - 1, col_w, 1, pal::REG_BORDER);
    accent_bar(c, x, y, ph, accent);
    c.write_at(reg, x + 6, y + 2, label_col);
    let mut buf = [0u8; 18];
    c.write_at(fmt_hex(val, &mut buf), x + 46, y + 2, val_col);
}

pub(super) fn reg_grid_ncol(c: &mut Console, regs: &[(&str, u64)],
                 x: usize, y: usize, cols: usize,
                 col_w: usize, row_h: usize, accent: Color) {
    let ph = row_h - 2;
    for (i, (name, val)) in regs.iter().enumerate() {
        reg_row_w(c, name, *val,
                  x + (i % cols) * (col_w + 4), y + (i / cols) * row_h,
                  col_w, ph, accent, pal::MID, pal::WHITE);
    }
}

pub(super) fn draw_top_bar(c: &mut Console, l: Color, r: Color) {
    let w = c.width();
    grad_h_bar(c, 0, 0, w, 6, l, r);
    grad_h_bar(c, 0, 6, w, 2, l.dim(100), Color::new(0,0,0));
    grad_h_bar(c, 0, 8, w, 1, l.dim(35),  Color::new(0,0,0));
}

pub(super) fn draw_bottom_bar(c: &mut Console, l: Color, r: Color, label: &str) {
    let (w, h) = (c.width(), c.height());
    let by = h.saturating_sub(20);
    c.fill_rect(0, by, w, 20, Color::new(0x04, 0x04, 0x07));
    c.fill_rect(0, by, w, 1, l.dim(60));
    c.fill_rect(8,  by + 6, 7, 7, l);
    c.fill_rect(20, by + 6, 7, 7, r.dim(160));
    c.fill_rect(32, by + 6, 7, 7, pal::MID);
    c.write_at(label, 48, by + 6, pal::MID);
    c.write_at("PORTIX-OS  v2.2.0-alpha.19", w.saturating_sub(155), by + 6, pal::MID.dim(90));
}

pub(super) fn draw_corner_rip(c: &mut Console, rip: u64, valid: u8) {
    let w = c.width();
    let col = if valid != 0 { pal::PANIC_CRIMSON } else { pal::MID };
    c.write_at("RIP", w.saturating_sub(155), 12, col.dim(140));
    let mut buf = [0u8; 18];
    c.write_at(fmt_hex(rip, &mut buf), w.saturating_sub(120), 12, col);
}

// ═══════════════════════════════════════════════════════════════════════════════
//  KERNEL PANIC
// ═══════════════════════════════════════════════════════════════════════════════

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    use crate::drivers::serial;
    // [2.2.0] El pánico sale por el UART, sin colas ni cerrojos de por medio.
    crate::drivers::virtio_console::release_for_panic();
    serial::write_str("\n\n=== KERNEL PANIC ===\n");
    if let Some(loc) = info.location() {
        serial::write_str("  at ");
        serial::write_str(loc.file());
        serial::write_byte(b':');
        serial::write_usize(loc.line() as usize);
        serial::write_byte(b':');
        serial::write_usize(loc.column() as usize);
        serial::write_byte(b'\n');
    }
    struct SerialWriter;
    impl core::fmt::Write for SerialWriter {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            crate::drivers::serial::write_str(s);
            Ok(())
        }
    }
    use core::fmt::Write;
    let _ = write!(SerialWriter, "  msg: {}\n", info.message());
    // [T-225] La syscall en curso en esta CPU. Sin ella, todo pánico por una
    // reserva imposible sale en alloc.rs y el fuzzer de syscalls no distingue
    // qué llamada lo provocó (bit 31 = ABI nativa; fase 1 = dentro).
    let cpu = crate::arch::percpu::current_index();
    let (nr, phase) = crate::syscall::last_syscall(cpu);
    let _ = write!(
        SerialWriter,
        "  syscall: {} {} pid={} cpu={} ({})\n",
        if nr & 0x8000_0000 != 0 { "native" } else { "linux" },
        nr & 0x7FFF_FFFF,
        crate::arch::percpu::pid_actual(),
        cpu,
        if phase == 1 { "inside" } else { "exited" },
    );
    serial::write_str("=====================\n");

    unsafe { inline_capture_frame(); }
    let f = frame();
    let gpr = [
        f.rax, f.rbx, f.rcx, f.rdx,
        f.rsi, f.rdi, f.rbp,
        f.r8, f.r9, f.r10, f.r11,
        f.r12, f.r13, f.r14, f.r15,
    ];
    serial::dump_regs("PANIC", f.rip, f.rsp, f.cr3, &gpr);
    serial::write_str("RFLAGS=");
    serial::write_hex(f.rflags as usize);
    serial::write_str("\n");

    // [FIX-GP-DF] El panic handler siempre tiene un contexto válido de Rust
    // (no viene de un ISR en cascada), así que puede llamar Console::new()
    // directamente. Aun así comprobamos valid como medida de seguridad.
if f.valid == 0 {
        unsafe {
            vga_error(
                b"  PORTIX-OS  #GP GENERAL PROTECTION FAULT  |  Sistema detenido",
                b"  (crash_frame.valid=0 - ISR sin frame capturado). EC puede ser 0.",
            );
        }
        halt_loop()
    }

    let mut c = Console::new();
    let (w, h) = (c.width(), c.height());

    grad_v(&mut c, pal::PANIC_BG, pal::PANIC_BG2);
    watermark(&mut c, "PORTIX  PANIC", Color::new(0x1C, 0x00, 0x03));
    dot_grid(&mut c, 0, 0, w, h, 22, Color::new(0x22, 0x00, 0x05));
    draw_top_bar(&mut c, pal::PANIC_CRIMSON, pal::PANIC_RED);
    draw_corner_rip(&mut c, f.rip, f.valid);

    // Triángulo de alerta
    let ix = 44usize; let iy = 36usize;
    for row in 0..22usize {
        let half = (row / 2 + 1).min(11);
        let cx = ix + 11;
        c.fill_rect(cx.saturating_sub(half), iy + row, half * 2, 1,
                   pal::PANIC_ORANGE.dim((70 + row as u32 * 8).min(255) as u8));
    }
    c.fill_rect(ix + 10, iy + 5,  2, 10, Color::new(0x10, 0x00, 0x00));
    c.fill_rect(ix + 10, iy + 16, 2, 3,  Color::new(0x10, 0x00, 0x00));

    let tx = 80usize; let ty = 34usize;
    write_glow_tall(&mut c, "KERNEL  PANIC", tx, ty, pal::PANIC_CRIMSON, pal::PANIC_RED.dim(35));
    badge(&mut c, "EXCEPCION NO RECUPERABLE", tx, ty + 30, pal::WHITE, pal::PANIC_DIM);
    diamond_sep(&mut c, ty + 52, pal::PANIC_RED);

    // ── Mensaje ───────────────────────────────────────────────────────────────
    let msg_y = ty + 62;
    section_title(&mut c, "MENSAJE DEL PANIC", 44, msg_y, pal::PANIC_ORANGE.dim(190));

    let mut msg_buf = [0u8; 192];
    let mut msg_len = 0usize;
    {
        struct BufWriter<'a> { buf: &'a mut [u8], pos: &'a mut usize }
        impl<'a> core::fmt::Write for BufWriter<'a> {
            fn write_str(&mut self, s: &str) -> core::fmt::Result {
                for b in s.bytes() {
                    if *self.pos < self.buf.len() {
                        self.buf[*self.pos] = if b > 31 && b < 128 { b } else { b'?' };
                        *self.pos += 1;
                    }
                }
                Ok(())
            }
        }
        use core::fmt::Write;
        let mut bw = BufWriter { buf: &mut msg_buf, pos: &mut msg_len };
        let _ = write!(bw, "{}", info.message());
    }
    let msg_str = core::str::from_utf8(&msg_buf[..msg_len]).unwrap_or("(no disponible)");
    let line1 = if msg_str.len() > 90 { &msg_str[..90] } else { msg_str };
    let line2 = if msg_str.len() > 90 { &msg_str[90..msg_str.len().min(180)] } else { "" };

    let mp_y = msg_y + 16;
    let mp_h = if line2.is_empty() { 22usize } else { 38 };
    c.fill_rect(44, mp_y, w.saturating_sub(90), mp_h, Color::new(0x18, 0x00, 0x03));
    accent_bar(&mut c, 44, mp_y, mp_h, pal::PANIC_CRIMSON);
    c.write_at_tall(line1, 54, mp_y + 2, pal::WHITE);
    if !line2.is_empty() { c.write_at(line2, 54, mp_y + 24, pal::LIGHT); }

    // ── Paneles: ubicación + CPU ───────────────────────────────────────────────
    let panels_y = mp_y + mp_h + 12;
    let panel_h  = 92usize;
    let lw = (w / 2).saturating_sub(54);
    let rx = 44 + lw + 14;
    let rw = w.saturating_sub(rx + 20);

    panel(&mut c, 44, panels_y, lw, panel_h, pal::PANIC_PANEL, pal::PANIC_RED.dim(70));
    accent_bar(&mut c, 44, panels_y, panel_h, pal::PANIC_ORANGE);
    section_title(&mut c, "UBICACION DEL PANIC", 54, panels_y + 8, pal::PANIC_ORANGE.dim(200));

    if let Some(loc) = info.location() {
        let file = loc.file();
        let fd = if file.len() > 46 { &file[file.len()-46..] } else { file };
        c.write_at("ARCHIVO:", 54, panels_y + 28, pal::MID);
        c.write_at(fd,        130, panels_y + 28, pal::PANIC_ORANGE);
        let mut lb = [0u8;16]; let mut cb = [0u8;16];
        c.write_at("LINEA:", 54, panels_y + 46, pal::MID);
        c.write_at(fmt_u32(loc.line(), &mut lb),   110, panels_y + 46, pal::PANIC_CRIMSON);
        c.write_at("COLUMNA:",   54, panels_y + 62, pal::MID);
        c.write_at(fmt_u32(loc.column(), &mut cb), 130, panels_y + 62, pal::PANIC_CRIMSON);
    } else {
        c.write_at("(ubicacion no disponible)", 54, panels_y + 38, pal::MID);
    }

    panel(&mut c, rx, panels_y, rw, panel_h, pal::PANIC_PANEL, pal::PANIC_RED.dim(70));
    accent_bar(&mut c, rx, panels_y, panel_h, pal::PANIC_CRIMSON);
    section_title(&mut c, "CPU AL MOMENTO DEL PANIC", rx + 10, panels_y + 8, pal::PANIC_ORANGE.dim(200));

    let cw2 = (rw.saturating_sub(30)) / 2;
    let crit: &[(&str, u64)] = &[
        ("RIP ", f.rip),   ("RSP ", f.rsp),
        ("RFLG", f.rflags),("CR3 ", f.cr3),
    ];
    for (i, (name, val)) in crit.iter().enumerate() {
        reg_row_w(&mut c, name, *val,
                  rx + 10 + (i % 2) * (cw2 + 4), panels_y + 26 + (i / 2) * 18,
                  cw2, 15, pal::PANIC_RED, pal::MID, pal::WHITE);
    }

    // ── GPR 3 columnas ────────────────────────────────────────────────────────
    let gpr_y = panels_y + panel_h + 14;
    section_title(&mut c, "REGISTROS DE PROPOSITO GENERAL", 44, gpr_y, pal::MID.dim(180));

    let all_regs: &[(&str, u64)] = &[
        ("RAX", f.rax), ("RBX", f.rbx), ("RCX", f.rcx),
        ("RDX", f.rdx), ("RSI", f.rsi), ("RDI", f.rdi),
        ("RBP", f.rbp), ("R8 ", f.r8),  ("R9 ", f.r9),
        ("R10", f.r10), ("R11", f.r11), ("R12", f.r12),
        ("R13", f.r13), ("R14", f.r14), ("R15", f.r15),
    ];
    let col_w3 = (w.saturating_sub(88 + 16)) / 3;
    reg_grid_ncol(&mut c, all_regs, 44, gpr_y + 16, 3, col_w3, 16, pal::PANIC_RED.dim(120));

    // ── Hints dinámicos ───────────────────────────────────────────────────────
    let rows_3 = (all_regs.len() + 2) / 3;
    let hint_y = gpr_y + 16 + rows_3 * 16 + 10;
    if hint_y + 38 < h.saturating_sub(26) {
        section_title(&mut c, "POSIBLES CAUSAS", 44, hint_y, pal::PANIC_HINT.dim(150));
        let (h1, h2) = if msg_str.contains("zero") {
            ("►  Division por cero: el divisor era 0 en DIV/IDIV o en Rust /",
             "►  Verificar denominadores antes de dividir (if divisor != 0)")
        } else if msg_str.contains("index") || msg_str.contains("out of bounds") {
            ("►  Indice fuera de rango: acceso a slice/array mas alla de su longitud",
             "►  Verificar .len() antes de indexar, o usar .get() con Option")
        } else if msg_str.contains("unwrap") || msg_str.contains("None") {
            ("►  unwrap() sobre None: la Option estaba vacia inesperadamente",
             "►  Usar if let / match en lugar de unwrap(); revisar flujo de datos")
        } else if msg_str.contains("overflow") || msg_str.contains("arithmetic") {
            ("►  Desbordamiento aritmetico (debug): operacion supero el tipo",
             "►  Usar wrapping_add/sub/mul o checked_* para evitar panics")
        } else {
            ("►  unwrap()/expect() sobre None/Err    ►  assert!() fallido",
             "►  Desbordamiento aritmetico (debug)   ►  Indice fuera de rango")
        };
        c.write_at(h1, 44, hint_y + 16, pal::PANIC_HINT.dim(120));
        c.write_at(h2, 44, hint_y + 28, pal::PANIC_HINT.dim(100));
    }

    energy_bars(&mut c, 44, h.saturating_sub(56), pal::PANIC_RED);
    draw_bottom_bar(&mut c, pal::PANIC_CRIMSON, pal::PANIC_RED,
                   "KERNEL PANIC  |  INTERRUPTS DISABLED  |  SISTEMA DETENIDO");
    c.present();
    halt_loop()
}

// ── Helpers para ring-3 exception recovery ───────────────────────────────
