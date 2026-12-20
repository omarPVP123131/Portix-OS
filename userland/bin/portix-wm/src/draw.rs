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

pub(super) fn draw_wallpaper(fb: &Framebuffer) {
    // Gradiente diagonal celestial: Zafiro nocturno (#080c18) a Índigo profundo (#1e1b4b)
    for y in 0..fb.height {
        let y_ratio = (y * 256) / fb.height;
        for x in 0..fb.width {
            let x_ratio = (x * 256) / fb.width;
            let diag = (x_ratio + y_ratio) / 2;
            let r = (8 + (diag * 20) / 255) as u32;
            let g = (12 + (diag * 14) / 255) as u32;
            let b = (24 + (diag * 52) / 255) as u32;
            let mut col = (r << 16) | (g << 8) | b;

            // Resplandor radial ambiental (centro 512, 320)
            let dx = (x as isize - 512).abs();
            let dy = (y as isize - 320).abs();
            let dist = (dx * dx + dy * dy) as usize;
            if dist < 140_000 {
                let glow = ((140_000 - dist) * 32) / 140_000;
                let gr = (r + glow as u32).min(255);
                let gg = (g + (glow as u32 * 3) / 4).min(255);
                let gb = (b + glow as u32 * 2).min(255);
                col = (gr << 16) | (gg << 8) | gb;
            }

            // Puntos de matriz geométrica sutil cada 48 píxeles
            if x % 48 == 0 && y % 48 == 0 {
                col = portix_rt::alpha_blend(0x38bdf8, col, 70);
            }

            fb.put_pixel(x, y, col);
        }
    }

    // Tarjeta del Asistente en el centro del fondo de pantalla
    let ac_x = 240;
    let ac_y = 120;
    let ac_w = 544;
    let ac_h = 240;
    draw_soft_shadow(fb, ac_x, ac_y, ac_w, ac_h);
    fb.fill_rect(ac_x, ac_y, ac_w, ac_h, 0x0f172a);
    fb.draw_rect(ac_x, ac_y, ac_w, ac_h, 0x38bdf8);
    fb.fill_rect(ac_x + 1, ac_y + 1, ac_w - 2, 28, 0x1e293b);

    draw_circle(fb, ac_x + 18, ac_y + 14, 8, 0x2563eb, 0x38bdf8);
    font::draw_str(fb, ac_x + 14, ac_y + 10, "*", 0xffffff);
    font::draw_str(fb, ac_x + 34, ac_y + 10, "PORTIX-WM — CÓMO SE USA", 0x38bdf8);

    font::draw_str(fb, ac_x + 16, ac_y + 38, "Gestor de ventanas en Ring 3. Lo que muestra se lee del sistema.", 0xf8fafc);
    font::draw_str(fb, ac_x + 16, ac_y + 54, "Clientes Wayland reales: portix-wm --wayland-exec <programa>", 0x94a3b8);

    let tiles = [
        // [T-111 L3] Lo que hace hoy cada cosa (antes: /bin/sh -c, «ws 4» y «q sale», de antes de L2).
        ("Terminal", "bash en un pty; nano guarda", 0x38bdf8),
        ("Archivos", "Navega; abre ficheros en nano", 0x10b981),
        ("Recuperación", "Menú: consola e instalar", 0xfb923c),
        ("Portix-Store", "F8: instala con /bin/pkg", 0xa855f7),
    ];

    for (i, (t_title, t_desc, col)) in tiles.iter().enumerate() {
        let tx = ac_x + 16 + (i % 2) * 260;
        let ty = ac_y + 78 + (i / 2) * 58;
        fb.fill_rect(tx, ty, 248, 50, 0x1e293b);
        fb.draw_rect(tx, ty, 248, 50, *col);
        font::draw_str(fb, tx + 10, ty + 8, t_title, *col);
        font::draw_str(fb, tx + 10, ty + 26, t_desc, 0xc0caf5);
    }

    fb.fill_rect(ac_x + 12, ac_y + 200, ac_w - 24, 28, 0x16161e);
    fb.draw_rect(ac_x + 12, ac_y + 200, ac_w - 24, 28, 0x334155);
    font::draw_str(fb, ac_x + 20, ac_y + 208, "F5-F8 escritorios · F9 mosaico · F11 otra ventana · F12 sale", 0x38bdf8);

    let brand = "PORTIX OS";
    let sub = "Núcleo en Rust con ABI propia y compatibilidad con Linux";
    let bx = (fb.width.saturating_sub(font::text_width(brand))) / 2;
    let by = 375;
    font::draw_str(fb, bx + 1, by + 1, brand, 0x050810);
    font::draw_str(fb, bx, by, brand, 0x38bdf8);
    let sx = (fb.width.saturating_sub(font::text_width(sub))) / 2;
    font::draw_str(fb, sx + 1, by + 19, sub, 0x050810);
    font::draw_str(fb, sx, by + 18, sub, 0x64748b);
}

pub(super) fn draw_desktop_icons(fb: &Framebuffer) {
    let icons = [
        ("Terminal ", ">_", 0x38bdf8),
        ("Archivos ", "FL", 0xf59e0b),
        ("Calculad ", "+-", 0x10b981),
        ("Visor    ", "TX", 0x818cf8),
        ("Monitor  ", "CPU", 0xec4899),
        ("DOOM     ", "DM", 0xef4444), // [T-226]
    ];

    for (i, &(name, glyph, col)) in icons.iter().enumerate() {
        let ix = 24;
        let iy = 32 + i * 68;

        draw_soft_shadow(fb, ix, iy, 48, 44);
        fb.fill_rect(ix, iy, 48, 44, 0x1e293b);
        fb.draw_rect(ix, iy, 48, 44, col);
        fb.fill_rect(ix + 2, iy + 2, 44, 1, 0x475569);

        font::draw_str(fb, ix + 14, iy + 18, glyph, col);

        let lx = ix.saturating_sub(10);
        fb.fill_rect(lx, iy + 48, 68, 16, 0x0f172a);
        fb.draw_rect(lx, iy + 48, 68, 16, 0x334155);
        font::draw_str(fb, lx + 4, iy + 52, name, 0xf8fafc);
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
    font::draw_str(fb, sm_x + 18, sm_y + 20, "PX", 0xffffff);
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
        let cut_end = full_title.char_indices().nth(11).map(|(i, _)| i).unwrap_or(full_title.len());
        let title_cut = &full_title[..cut_end];
        font::draw_str(fb, tab_x + 10, bar_y + 14, title_cut, fg);

        // Raya bajo el título: activa en azul, abierta en gris; minimizada, sin raya.
        if !win.minimized {
            let dot_col = if win.active { 0x38bdf8 } else { 0x64748b };
            fb.fill_rect(tab_x + 52, bar_y + 32, 10, 2, dot_col);
        }
    }

    let tray_x = bar_x + bar_w - 430;
    // Reloj del RTC (CLOCK_REALTIME, UTC). Antes: iconos de Wi-Fi 7, camara,
    // volumen y S0ix que no existen, y la hora fija «20:50».
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    if portix_rt::clock_gettime(0, &mut ts).is_ok() && ts.tv_sec > 0 {
        let d = ts.tv_sec as u64 % 86400;
        let clock = alloc::format!("{:02}:{:02} UTC", d / 3600, (d / 60) % 60);
        font::draw_str(fb, tray_x + 304, bar_y + 16, &clock, 0xf8fafc);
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
