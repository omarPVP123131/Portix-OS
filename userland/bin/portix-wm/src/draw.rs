//! Pintado del escritorio: fondo, iconos, menú de inicio, mosaico, barra de tareas y cursor.
//!
//! Separado de `main.rs` sin cambios en el código (T-268).

use super::*;

// ── Desktop Layout Rendering ────────────────────────────────────────────────
// ── Desktop Layout Rendering ────────────────────────────────────────────────
#[inline(always)]
fn blend_pixel(fb: &Framebuffer, x: usize, y: usize, color: u32, alpha: u8) {
    if x < fb.width && y < fb.height {
        let dst = fb.get_pixel(x, y);
        let blended = portix_rt::alpha_blend(color, dst, alpha);
        fb.put_pixel(x, y, blended);
    }
}

pub(super) fn draw_soft_shadow(fb: &Framebuffer, x: usize, y: usize, w: usize, h: usize) {
    // Sombra volumétrica multicapa con atenuación cuadrática (Ambient Occlusion)
    let layers: [(usize, u8); 4] = [(2, 130), (4, 80), (6, 45), (8, 20)];
    for &(offset, alpha) in &layers {
        let y_bot = y + h + offset - 1;
        let x_start = x + offset;
        let x_end = (x + w + offset).min(fb.width);
        if y_bot < fb.height {
            for px in x_start..x_end {
                blend_pixel(fb, px, y_bot, 0x000000, alpha);
            }
        }
        let x_right = x + w + offset - 1;
        let y_start = y + offset;
        let y_end = (y + h + offset).min(fb.height);
        if x_right < fb.width {
            for py in y_start..y_end {
                blend_pixel(fb, x_right, py, 0x000000, alpha);
            }
        }
    }
}

pub(super) fn draw_circle(fb: &Framebuffer, cx: usize, cy: usize, radius: usize, fill_color: u32, border_color: u32) {
    let r_sq = (radius * radius) as isize;
    let r_inner_sq = ((radius.saturating_sub(1)) * (radius.saturating_sub(1))) as isize;
    for dy in -(radius as isize)..=(radius as isize) {
        for dx in -(radius as isize)..=(radius as isize) {
            let d_sq = dx * dx + dy * dy;
            let px = (cx as isize + dx) as usize;
            let py = (cy as isize + dy) as usize;
            if d_sq <= r_sq && px < fb.width && py < fb.height {
                let col = if d_sq > r_inner_sq { border_color } else { fill_color };
                fb.put_pixel(px, py, col);
            }
        }
    }
}

/// Línea de un píxel (Bresenham) para los pictogramas de los iconos y los
/// botones de la barra de título (T-297).
pub(super) fn draw_line(fb: &Framebuffer, x0: usize, y0: usize, x1: usize, y1: usize, color: u32) {
    let (mut x, mut y) = (x0 as isize, y0 as isize);
    let dx = (x1 as isize - x0 as isize).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 as isize - y0 as isize).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        if x >= 0 && y >= 0 && (x as usize) < fb.width && (y as usize) < fb.height {
            fb.put_pixel(x as usize, y as usize, color);
        }
        if x == x1 as isize && y == y1 as isize { break; }
        let e2 = 2 * err;
        if e2 >= dy { err += dy; x += sx; }
        if e2 <= dx { err += dx; y += sy; }
    }
}

pub(super) fn draw_wallpaper(fb: &Framebuffer) {
    // Fondo «zafiro nocturno»: degradado diagonal índigo (#070b16 → #17143c) con un
    // resplandor radial centrado en la pantalla (antes fijo en 512,320: a 1920 el
    // brillo quedaba descentrado). Sin tarjeta central ni marca de agua: el
    // escritorio limpio es la foto y las explicaciones viven en Ayuda (T-297).
    let cx = (fb.width / 2) as isize;
    let cy = (fb.height * 2 / 5) as isize;
    let ref2 = (cx * cx + cy * cy).max(1) as usize;
    for y in 0..fb.height {
        let y_ratio = (y * 255) / fb.height.max(1);
        let dy = y as isize - cy;
        for x in 0..fb.width {
            let x_ratio = (x * 255) / fb.width.max(1);
            let diag = (x_ratio + y_ratio) / 2;
            let r = (7 + (diag * 17) / 255) as u32;
            let g = (11 + (diag * 13) / 255) as u32;
            let b = (22 + (diag * 48) / 255) as u32;
            let dx = x as isize - cx;
            let d2 = (dx * dx + dy * dy) as usize;
            let glow = if d2 < ref2 { ((ref2 - d2) * 26) / ref2 } else { 0 } as u32;
            let col = ((r + glow).min(255) << 16) | ((g + (glow * 3) / 4).min(255) << 8) | (b + glow * 2).min(255);
            fb.put_pixel(x, y, col);
        }
    }
}

pub(super) fn draw_desktop_icons(fb: &Framebuffer) {
    // Pictogramas dibujados, no glifos de texto («FL», «TX» no se entendían en una
    // captura: T-297). La retícula de clics no cambia (24, 32 + i*68, la espera
    // main.rs): solo cambia el dibujo; la etiqueta va sin placa, con sombra.
    let icons = [
        ("Terminal", 0x38bdf8),
        ("Archivos", 0xf59e0b),
        ("Calculadora", 0x10b981),
        ("Visor", 0x818cf8),
        ("Monitor", 0xec4899),
        ("DOOM", 0xef4444), // [T-226]
    ];

    for (i, &(name, col)) in icons.iter().enumerate() {
        let ix = 24;
        let iy = 32 + i * 68;

        draw_soft_shadow(fb, ix, iy, 48, 44);
        fb.fill_rect(ix, iy, 48, 44, 0x1e293b);
        fb.draw_rect(ix, iy, 48, 44, col);
        fb.fill_rect(ix + 1, iy + 1, 46, 1, 0x475569);
        fb.fill_rect(ix, iy + 41, 48, 3, col);

        match i {
            0 => { // Terminal: pantalla oscura, cheurón y cursor
                fb.fill_rect(ix + 7, iy + 9, 34, 26, 0x0b1120);
                fb.draw_rect(ix + 7, iy + 9, 34, 26, col);
                draw_line(fb, ix + 13, iy + 17, ix + 20, iy + 22, 0x34d399);
                draw_line(fb, ix + 20, iy + 22, ix + 13, iy + 27, 0x34d399);
                fb.fill_rect(ix + 24, iy + 26, 9, 2, 0xf8fafc);
            }
            1 => { // Archivos: carpeta ámbar con solapa
                fb.fill_rect(ix + 9, iy + 11, 15, 5, 0xb45309);
                fb.fill_rect(ix + 6, iy + 15, 36, 23, 0xf59e0b);
                fb.fill_rect(ix + 6, iy + 21, 36, 17, 0xfbbf24);
                fb.fill_rect(ix + 11, iy + 27, 26, 3, 0x92400e);
            }
            2 => { // Calculadora: visor y teclado de teclas
                fb.fill_rect(ix + 10, iy + 6, 28, 32, 0x334155);
                fb.fill_rect(ix + 14, iy + 10, 20, 6, 0x0f172a);
                for row in 0..3 {
                    for k in 0..3 {
                        let key = if row == 2 && k == 2 { col } else { 0xcbd5e1 };
                        fb.fill_rect(ix + 14 + k * 8, iy + 20 + row * 6, 6, 4, key);
                    }
                }
            }
            3 => { // Visor: foto con sol y montañas
                fb.fill_rect(ix + 6, iy + 8, 36, 28, 0xf1f5f9);
                fb.fill_rect(ix + 9, iy + 11, 30, 22, 0x38bdf8);
                draw_circle(fb, ix + 31, iy + 16, 3, 0xfde047, 0xfde047);
                for r in 0..9usize {
                    fb.fill_rect(ix + 18 - r, iy + 32 - r, 1 + 2 * r, 1, 0x059669);
                    if r < 6 {
                        fb.fill_rect(ix + 30 - r, iy + 32 - r, 1 + 2 * r, 1, 0x64748b);
                    }
                }
            }
            4 => { // Monitor: pantalla con el pulso de la CPU y su pie
                fb.fill_rect(ix + 6, iy + 9, 36, 24, 0x0b1120);
                fb.draw_rect(ix + 6, iy + 9, 36, 24, col);
                fb.fill_rect(ix + 20, iy + 33, 8, 3, col);
                fb.fill_rect(ix + 14, iy + 36, 20, 2, col);
                let pulse = [(10usize, 21usize), (18, 21), (21, 14), (25, 27), (28, 21), (38, 21)];
                for w in pulse.windows(2) {
                    draw_line(fb, ix + w[0].0, iy + w[0].1, ix + w[1].0, iy + w[1].1, col);
                }
            }
            _ => { // DOOM: calavera blanca con ojos y dientes
                fb.fill_rect(ix + 13, iy + 7, 22, 18, 0xf8fafc);
                fb.fill_rect(ix + 17, iy + 25, 14, 8, 0xf8fafc);
                fb.fill_rect(ix + 17, iy + 14, 5, 6, 0x0f172a);
                fb.fill_rect(ix + 26, iy + 14, 5, 6, 0x0f172a);
                fb.fill_rect(ix + 22, iy + 21, 4, 3, 0x0f172a);
                for t in [21usize, 24, 27] {
                    fb.fill_rect(ix + t, iy + 28, 1, 4, 0x0f172a);
                }
            }
        }

        let lx = (ix + 24).saturating_sub(font::text_width(name) / 2);
        font::draw_str(fb, lx + 1, iy + 52, name, 0x020617);
        font::draw_str(fb, lx, iy + 51, name, 0xf8fafc);
    }
}

pub(super) fn draw_start_menu(fb: &Framebuffer, is_open: bool) {
    if !is_open { return; }
    let m = window_logic::start_menu_rect(fb.height);
    let (sm_x, sm_y, sm_w, sm_h) = (m.x, m.y, m.w, m.h);

    draw_soft_shadow(fb, sm_x, sm_y, sm_w, sm_h);

    fb.fill_rect(sm_x, sm_y, sm_w, sm_h, 0x0f172a);
    fb.draw_rect(sm_x, sm_y, sm_w, sm_h, 0x38bdf8);
    fb.fill_rect(sm_x + 1, sm_y + 1, sm_w - 2, 1, 0x60a5fa);

    draw_circle(fb, sm_x + 24, sm_y + 24, 12, 0x2563eb, 0x60a5fa);
    font::draw_str(fb, sm_x + 21, sm_y + 20, "P", 0xffffff);
    // [T-227] Dos líneas de la fuente TrueType: 14 px entre líneas base (antes 12, con la de 8x8).
    font::draw_str(fb, sm_x + 44, sm_y + 15, "root (Administrador)", 0xf8fafc);
    font::draw_str(fb, sm_x + 44, sm_y + 29, "Escritorio portix-wm", 0x38bdf8);

    fb.fill_rect(sm_x + 12, sm_y + 44, sm_w - 24, 20, 0x1e293b);
    fb.draw_rect(sm_x + 12, sm_y + 44, sm_w - 24, 20, 0x475569);
    font::draw_str(fb, sm_x + 20, sm_y + 50, "Aplicaciones", 0x94a3b8);

    fb.fill_rect(sm_x + 12, sm_y + 70, sm_w - 24, 1, 0x334155);

    for (i, &(name, col, _)) in MENU_APPS.iter().enumerate() {
        let ay = sm_y + 78 + i * 22;
        fb.fill_rect(sm_x + 14, ay + 3, 6, 6, col);
        font::draw_str(fb, sm_x + 26, ay + 2, name, 0xf1f5f9);
    }

    fb.fill_rect(sm_x + 12, sm_y + 296, sm_w - 24, 1, 0x334155);
    font::draw_str(fb, sm_x + 16, sm_y + 304, "Salir al Shell [F12]", 0xf43f5e);
}

pub(super) fn apply_tiling_layout(wins: &mut [Window], current_ws: usize, screen_w: usize, screen_h: usize) {
    window_logic::apply_tiling(wins, current_ws, screen_w, screen_h);
}

pub(super) fn draw_taskbar(fb: &Framebuffer, wins: &[Window], start_open: bool, current_ws: usize, tiling: bool) {
    let bar_h = 42;
    let bar_y = fb.height - bar_h - 4;
    let bar_x = 8;
    let bar_w = fb.width - 16;

    draw_soft_shadow(fb, bar_x, bar_y, bar_w, bar_h);

    fb.fill_rect(bar_x, bar_y, bar_w, bar_h, 0x0f172a);
    fb.draw_rect(bar_x, bar_y, bar_w, bar_h, 0x1e293b);
    fb.fill_rect(bar_x + 1, bar_y, bar_w - 2, 1, 0x38bdf8);

    // Botón Start
    let start_bg = if start_open { 0x10b981 } else { 0x2563eb };
    let start_border = if start_open { 0x34d399 } else { 0x60a5fa };
    fb.fill_rect(bar_x + 8, bar_y + 5, 110, 32, start_bg);
    fb.draw_rect(bar_x + 8, bar_y + 5, 110, 32, start_border);
    font::draw_str(fb, bar_x + 14, bar_y + 17, "PORTIX OS", 0xffffff);

    // Selector de Espacios de Trabajo [1] [2] [3] [4]
    let ws_start_x = bar_x + 124;
    let ws_labels = ["1", "2", "3", "4"];
    for (i, label) in ws_labels.iter().enumerate() {
        let bx = ws_start_x + i * 26;
        let is_cur = (i + 1) == current_ws;
        let bg = if is_cur { 0x0284c7 } else { 0x1e293b };
        let fg = if is_cur { 0xffffff } else { 0x94a3b8 };
        let border = if is_cur { 0x38bdf8 } else { 0x334155 };
        fb.fill_rect(bx, bar_y + 6, 22, 30, bg);
        fb.draw_rect(bx, bar_y + 6, 22, 30, border);
        font::draw_str(fb, bx + 7, bar_y + 16, label, fg);
    }

    // Botón TILE / FLOAT
    let tile_btn_x = ws_start_x + 4 * 26 + 4;
    let (t_bg, t_border, t_text) = if tiling {
        (0x059669, 0x34d399, "TILE")
    } else {
        (0x334155, 0x64748b, "FLOAT")
    };
    fb.fill_rect(tile_btn_x, bar_y + 6, 48, 30, t_bg);
    fb.draw_rect(tile_btn_x, bar_y + 6, 48, 30, t_border);
    font::draw_str(fb, tile_btn_x + 6, bar_y + 16, t_text, 0xffffff);

    // Pestañas del escritorio: visibles y minimizadas (window_logic::tabs, lo mismo que el clic).
    for (i, tab_x) in window_logic::tabs(wins, current_ws, bar_x, bar_w) {
        let win = &wins[i];
        let bg = if win.active { 0x334155 } else { 0x1e293b };
        let fg = if win.active { 0xffffff } else if win.minimized { 0x64748b } else { 0x94a3b8 };
        let border = if win.active { 0x38bdf8 } else { 0x475569 };

        fb.fill_rect(tab_x, bar_y + 5, window_logic::TAB_WIDTH, 32, bg);
        fb.draw_rect(tab_x, bar_y + 5, window_logic::TAB_WIDTH, 32, border);
        let full_title = win.dynamic_title.as_deref().unwrap_or(win.title);
        // Sin cortar a media palabra: «…» si no cabe (antes: 11 caracteres secos).
        let max_chars = (window_logic::TAB_WIDTH - 18) / font::cell_w().max(1);
        let title_cut: alloc::string::String = if full_title.chars().count() > max_chars {
            let head: alloc::string::String = full_title.chars().take(max_chars.saturating_sub(1)).collect();
            alloc::format!("{}…", head)
        } else {
            alloc::string::String::from(full_title)
        };
        font::draw_str(fb, tab_x + 10, bar_y + 14, &title_cut, fg);

        // Raya bajo el título: activa en azul, abierta en gris; minimizada, sin raya.
        if !win.minimized {
            let dot_col = if win.active { 0x38bdf8 } else { 0x64748b };
            fb.fill_rect(tab_x + 10, bar_y + 32, 10, 2, dot_col);
        }
    }

    // Reloj del RTC (CLOCK_REALTIME, UTC), pegado a la izquierda del botón de
    // teclado (keyboard_layout::BUTTON_RIGHT = 172). Antes se dibujaba encima
    // de su zona; y antes aún: iconos de Wi-Fi 7, cámara, volumen y S0ix que no
    // existen, y la hora fija «20:50» (T-297 lo recoloca, igual que TAB_RESERVED).
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    if portix_rt::clock_gettime(0, &mut ts).is_ok() && ts.tv_sec > 0 {
        let d = ts.tv_sec as u64 % 86400;
        let clock = alloc::format!("{:02}:{:02} UTC", d / 3600, (d / 60) % 60);
        let cx = (bar_x + bar_w - 172 - 12).saturating_sub(font::text_width(&clock));
        font::draw_str(fb, cx, bar_y + 16, &clock, 0xf8fafc);
    }
    keyboard_layout::draw(fb, bar_x, bar_y, bar_w); // [T-229]
    fb.fill_rect(bar_x + bar_w - 48, bar_y + 6, 40, 30, 0xef4444);
    font::draw_str(fb, bar_x + bar_w - 38, bar_y + 16, "OFF", 0xffffff);
}

pub(super) fn draw_cursor(fb: &Framebuffer, mx: usize, my: usize) {
    const CURSOR: [&str; 15] = [
        "X              ",
        "XX             ",
        "X.X            ",
        "X..X           ",
        "X...X          ",
        "X....X         ",
        "X.....X        ",
        "X......X       ",
        "X.....XXXX     ",
        "X..X..X        ",
        "X.X X..X       ",
        "XX   X..X      ",
        "X     X..X     ",
        "       XX      ",
        "               ",
    ];

    // Sombra suave proyectada desplazada (+1, +1)
    for (cy, row) in CURSOR.iter().enumerate() {
        for (cx, ch) in row.chars().enumerate() {
            let px = mx + cx + 1;
            let py = my + cy + 1;
            if px < fb.width && py < fb.height && ch != ' ' {
                blend_pixel(fb, px, py, 0x000000, 110);
            }
        }
    }

    for (cy, row) in CURSOR.iter().enumerate() {
        for (cx, ch) in row.chars().enumerate() {
            let px = mx + cx;
            let py = my + cy;
            if px < fb.width && py < fb.height {
                if ch == 'X' {
                    fb.put_pixel(px, py, 0x0f172a);
                } else if ch == '.' {
                    fb.put_pixel(px, py, 0xffffff);
                }
            }
        }
    }
}
