// kernel/src/ui/window/render.rs — Pintado del escritorio
//
// Regla 1 de docs/ESCRITORIO.md: todo lo que se ve sale del sistema en ese
// momento. Si un dato no se puede medir, no se muestra.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use crate::time::pit;
use crate::graphics::driver::framebuffer::{Color, Console, Layout};
use crate::arch::hardware::HardwareInfo;
use super::types::*;

// Paleta (pocos colores, contraste alto).
const FONDO: Color = Color::new(24, 32, 46);
const BARRA: Color = Color::new(12, 16, 24);
const BORDE: Color = Color::new(51, 65, 85);
const PANEL: Color = Color::new(15, 23, 42);
const PANEL2: Color = Color::new(30, 41, 59);
const ACENTO: Color = Color::new(37, 99, 235);
const TEXTO: Color = Color::new(226, 232, 240);
const TENUE: Color = Color::new(148, 163, 184);
const CIAN: Color = Color::new(56, 189, 248);
const VERDE: Color = Color::new(52, 211, 153);
const AMBAR: Color = Color::new(245, 158, 11);
const ROJO: Color = Color::new(239, 68, 68);

/// Línea de texto en las ventanas.
pub const LINEA_H: i32 = 14;

// Muestra anterior de la carga de CPU (ticks totales, ocupados, tick del PIT) y
// último porcentaje calculado; se recalcula como mucho una vez por segundo.
static CARGA_T: AtomicU64 = AtomicU64::new(0);
static CARGA_O: AtomicU64 = AtomicU64::new(0);
static CARGA_TICK: AtomicU64 = AtomicU64::new(0);
static CARGA_PCT: AtomicU64 = AtomicU64::new(u64::MAX);

/// Porcentaje de ticks de reloj que encontraron un proceso en ejecución desde
/// la muestra anterior. `None` hasta tener dos muestras separadas >= 1 s.
pub fn carga_cpu() -> Option<u64> {
    let ahora = pit::ticks();
    let prev = CARGA_TICK.load(Ordering::Relaxed);
    if prev == 0 || ahora.wrapping_sub(prev) >= 100 {
        let (t, o) = crate::process::scheduler::ticks_cpu();
        let (pt, po) = (CARGA_T.load(Ordering::Relaxed), CARGA_O.load(Ordering::Relaxed));
        if prev != 0 && t > pt {
            CARGA_PCT.store(((o.saturating_sub(po)) * 100 / (t - pt)).min(100), Ordering::Relaxed);
        }
        CARGA_T.store(t, Ordering::Relaxed);
        CARGA_O.store(o, Ordering::Relaxed);
        CARGA_TICK.store(ahora.max(1), Ordering::Relaxed);
    }
    match CARGA_PCT.load(Ordering::Relaxed) { u64::MAX => None, p => Some(p) }
}

/// Hora de la barra superior a partir de segundos desde 1970 (UTC).
pub fn texto_reloj(epoch: i64) -> String {
    let (y, mo, d, h, mi, _) = crate::time::rtc::civil_from_epoch(epoch);
    format!("{:02}-{:02}-{}  {:02}:{:02} UTC", d, mo, y, h, mi)
}

/// Texto del estado de red para la barra superior.
pub fn estado_red() -> String {
    use crate::drivers::net::nic;
    if nic::tarjeta() == nic::Tarjeta::Ninguna {
        return String::from("Sin tarjeta de red");
    }
    if !nic::is_active() {
        return String::from("Sin red");
    }
    let ip = crate::net::get_ip();
    if ip == [0, 0, 0, 0] {
        return String::from("Sin red");
    }
    format!("Red: {}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3])
}

fn ip_txt(ip: [u8; 4]) -> String { format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]) }

fn barra_progreso(c: &mut Console, x: i32, y: i32, w: usize, pct: u64, col: Color) {
    draw_box(c, x, y, w, 12, PANEL2);
    let lleno = (w as u64 * pct.min(100) / 100) as usize;
    if lleno > 0 { draw_box(c, x, y, lleno, 12, col); }
}

/// Texto de ayuda (una pantalla). Sólo ASCII: la fuente del framebuffer no
/// tiene acentos.
pub const AYUDA: &[&str] = &[
    "BIENVENIDO A PORTIX",
    "",
    "Abrir la terminal",
    "  Icono Terminal o Ctrl+Alt+T: GNU bash a pantalla completa.",
    "  Para volver al escritorio: exit (o Ctrl+D).",
    "",
    "Instalar programas (en la terminal, con red)",
    "  pkg deb-update            descarga el indice de Debian 13",
    "  pkg deb-add tcc           instala un paquete y sus dependencias",
    "  ayuda                     guia rapida de la terminal",
    "",
    "Donde estan tus ficheros",
    "  /home/user es tu carpeta. Abrela con el icono Archivos;",
    "  los ficheros de texto se abren en el Editor.",
    "",
    "Instalar Portix en un disco",
    "  Menu Portix > Consola de recuperacion > install",
    "  (lista los discos; 'install N confirmar' BORRA el disco N).",
    "",
    "Si algo falla",
    "  La Consola de recuperacion funciona aunque la raiz no monte.",
    "  Informa del fallo en github.com/omarPVP123131/Portix-OS/issues",
    "",
    "Cierra esta ventana con la x; no volvera a abrirse sola.",
];

impl WindowManager {
    pub fn draw(&self, c: &mut Console, _lay: &Layout, hw: &HardwareInfo) {
        draw_box(c, 0, BARRA_SUP, ANCHO as usize, (BARRA_INF_Y - BARRA_SUP) as usize, FONDO);
        self.draw_desktop_icons(c);
        for &w_idx in &self.z_order {
            let w = &self.windows[w_idx];
            if w.visible && !w.is_minimized {
                self.draw_window(c, w, hw);
            }
        }
        self.draw_top_bar(c);
        self.draw_bottom_bar(c);
        if self.start_menu_open {
            self.draw_start_menu(c);
        }
        if self.toast_visible && pit::ticks().saturating_sub(self.toast_ticks) < 400 {
            self.draw_toast(c);
        }
    }

    fn draw_top_bar(&self, c: &mut Console) {
        draw_box(c, 0, 0, ANCHO as usize, BARRA_SUP as usize, BARRA);
        draw_h_line(c, 0, BARRA_SUP - 1, ANCHO as usize, BORDE);
        let bg = if self.start_menu_open && !self.menu_abajo { ACENTO } else { PANEL2 };
        draw_rounded(c, 6, 4, 84, 20, 4, bg);
        draw_text(c, "Portix", 21, 10, TEXTO);

        // Hora del RTC (UTC: Portix no tiene zona horaria configurada).
        let reloj = texto_reloj(crate::time::rtc::now_epoch());
        draw_text(c, &reloj, (ANCHO - reloj.len() as i32 * CAR_W) / 2, 10, TEXTO);

        let teclado = "Teclado: US";
        let red = estado_red();
        let x_tec = ANCHO - 10 - teclado.len() as i32 * CAR_W;
        let x_red = x_tec - 24 - red.len() as i32 * CAR_W;
        let col_red = if red.starts_with("Red:") { VERDE } else { AMBAR };
        draw_text(c, &red, x_red, 10, col_red);
        draw_text(c, teclado, x_tec, 10, TENUE);
    }

    fn draw_bottom_bar(&self, c: &mut Console) {
        draw_box(c, 0, BARRA_INF_Y, ANCHO as usize, (ALTO - BARRA_INF_Y) as usize, BARRA);
        draw_h_line(c, 0, BARRA_INF_Y, ANCHO as usize, BORDE);
        let bg = if self.start_menu_open && self.menu_abajo { ACENTO } else { PANEL2 };
        draw_rounded(c, 6, BARRA_INF_Y + 5, 84, 22, 4, bg);
        draw_text(c, "Portix", 21, BARRA_INF_Y + 12, TEXTO);
        for (pos, idx) in self.ventanas_en_barra().into_iter().enumerate() {
            let w = &self.windows[idx];
            let x = 100 + pos as i32 * 160;
            let (bg, fg) = if w.is_focused { (ACENTO, TEXTO) }
                else if w.is_minimized { (PANEL, TENUE) } else { (PANEL2, TEXTO) };
            draw_rounded(c, x, BARRA_INF_Y + 5, 152, 22, 4, bg);
            draw_text(c, recortar(w.title, 15), x + 8, BARRA_INF_Y + 12, fg);
        }
    }

    /// Ventanas abiertas (también las minimizadas), en orden fijo.
    pub fn ventanas_en_barra(&self) -> Vec<usize> {
        (0..N_VENTANAS).filter(|&i| self.windows[i].visible).collect()
    }

    /// Rectángulo del menú: (x, y, alto).
    pub fn rect_menu(&self) -> (i32, i32, i32) {
        let alto: i32 = MENU.iter().map(|e| if e.is_some() { MENU_ITEM_H } else { MENU_SEP_H }).sum::<i32>() + 8;
        let y = if self.menu_abajo { BARRA_INF_Y - 2 - alto } else { BARRA_SUP + 2 };
        (6, y, alto)
    }

    fn draw_start_menu(&self, c: &mut Console) {
        let (x, y, alto) = self.rect_menu();
        draw_rounded(c, x, y, MENU_W as usize, alto as usize, 6, PANEL);
        draw_outline(c, x, y, MENU_W as usize, alto as usize, 1, ACENTO);
        let mut iy = y + 4;
        for e in MENU.iter() {
            match e {
                Some((txt, accion)) => {
                    let pendiente = matches!(self.confirmar_energia, Some((a, t))
                        if a == *accion && pit::ticks().wrapping_sub(t) < 500);
                    let col = if pendiente { AMBAR } else { TEXTO };
                    draw_text(c, txt, x + 14, iy + 9, col);
                    if pendiente { draw_text(c, "(otra vez)", x + MENU_W - 104, iy + 9, AMBAR); }
                    iy += MENU_ITEM_H;
                }
                None => {
                    draw_h_line(c, x + 10, iy + MENU_SEP_H / 2, (MENU_W - 20) as usize, BORDE);
                    iy += MENU_SEP_H;
                }
            }
        }
    }

    fn draw_desktop_icons(&self, c: &mut Console) {
        for (i, icon) in self.icons.iter().enumerate() {
            let sel = matches!(self.ultimo_icono, Some((j, t)) if j == i && pit::ticks().wrapping_sub(t) < 30);
            draw_rounded(c, icon.x, icon.y, ICONO_W as usize, ICONO_H as usize, 6,
                if sel { ACENTO } else { Color::new(32, 43, 60) });
            let (gx, gy) = (icon.x + ICONO_W / 2 - 16, icon.y + 8);
            match i {
                0 => { // Terminal
                    draw_box(c, gx, gy, 32, 26, Color::new(5, 7, 12));
                    draw_outline(c, gx, gy, 32, 26, 1, TENUE);
                    draw_text(c, ">_", gx + 6, gy + 9, VERDE);
                }
                1 => { // Archivos: carpeta
                    draw_box(c, gx, gy + 2, 14, 6, AMBAR);
                    draw_box(c, gx, gy + 6, 32, 20, AMBAR);
                    draw_box(c, gx + 2, gy + 10, 28, 14, Color::new(251, 191, 36));
                }
                2 => { // Editor: hoja con líneas
                    draw_box(c, gx + 4, gy, 24, 26, TEXTO);
                    for k in 0..4 { draw_h_line(c, gx + 8, gy + 6 + k * 5, 16, TENUE); }
                }
                3 => { // Calculadora
                    draw_box(c, gx + 4, gy, 24, 26, PANEL2);
                    draw_box(c, gx + 7, gy + 3, 18, 5, VERDE);
                    for r in 0..3 { for k in 0..3 { draw_box(c, gx + 7 + k * 6, gy + 11 + r * 5, 4, 3, TEXTO); } }
                }
                4 => { // Monitor: barras
                    draw_box(c, gx, gy, 32, 26, PANEL);
                    for (k, hgt) in [8, 16, 12, 20].iter().enumerate() {
                        draw_box(c, gx + 4 + k as i32 * 7, gy + 24 - hgt, 5, *hgt as usize, CIAN);
                    }
                }
                _ => { // Ayuda
                    c.fill_circle(gx + 16, gy + 13, 13, ACENTO);
                    draw_text(c, "?", gx + 13, gy + 9, TEXTO);
                }
            }
            let lx = icon.x + (ICONO_W - icon.label.len() as i32 * CAR_W) / 2;
            draw_text(c, icon.label, lx, icon.y + 46, TEXTO);
        }
    }

    fn draw_window(&self, c: &mut Console, w: &Window, hw: &HardwareInfo) {
        let (wx, wy, ww, wh) = (w.x, w.y, w.w, w.h);
        draw_box(c, wx, wy, ww, wh, PANEL);
        draw_outline(c, wx, wy, ww, wh, 1, if w.is_focused { ACENTO } else { BORDE });
        draw_box(c, wx + 1, wy + 1, ww - 2, 25, if w.is_focused { PANEL2 } else { BARRA });
        draw_text(c, recortar(w.title, (ww.saturating_sub(90) / 9).max(4)), wx + 10, wy + 10,
            if w.is_focused { TEXTO } else { TENUE });

        // Botones: minimizar, maximizar y cerrar (zonas en input.rs).
        let close_x = wx + ww as i32 - 24;
        let max_x = close_x - 22;
        let min_x = max_x - 22;
        draw_rounded(c, min_x, wy + 4, 20, 18, 3, BORDE);
        draw_h_line(c, min_x + 6, wy + 16, 8, TEXTO);
        draw_rounded(c, max_x, wy + 4, 20, 18, 3, BORDE);
        draw_outline(c, max_x + 5, wy + 8, 10, 9, 1, TEXTO);
        draw_rounded(c, close_x, wy + 4, 20, 18, 3, ROJO);
        draw_text(c, "x", close_x + 6, wy + 9, TEXTO);

        // Asa de redimensionar.
        let (rx, ry) = (wx + ww as i32 - 10, wy + wh as i32 - 10);
        draw_box(c, rx + 4, ry, 2, 8, BORDE);
        draw_box(c, rx, ry + 4, 8, 2, BORDE);

        let (cx, cy, cw, ch) = (wx + 6, wy + 30, ww - 12, wh - 36);
        match w.kind {
            WindowKind::Terminal => self.draw_terminal_window(c, cx, cy, cw, ch),
            WindowKind::SystemMonitor => self.draw_monitor_window(c, cx, cy, cw, ch, hw),
            WindowKind::Calculator => self.draw_calc_window(c, cx, cy, cw, ch),
            WindowKind::Explorer => self.draw_explorer_window(c, cx, cy, cw, ch),
            WindowKind::Editor => self.draw_editor_window(c, cx, cy, cw, ch),
            WindowKind::Help => self.draw_help_window(c, cx, cy, cw, ch),
        }
    }

    fn draw_terminal_window(&self, c: &mut Console, cx: i32, cy: i32, cw: usize, ch: usize) {
        let caja_h = ch - 30;
        draw_box(c, cx, cy, cw, caja_h, Color::new(5, 7, 12));
        let max_vis = (caja_h as i32 - 8) / LINEA_H;
        let start = self.term_lines.len().saturating_sub(max_vis as usize);
        let max_chars = (cw / 9).saturating_sub(2);
        for (i, line) in self.term_lines.iter().skip(start).enumerate() {
            let col = if line.starts_with("recuperacion:") || line.starts_with("root@") { CIAN }
                else if line.starts_with("sh:") || line.starts_with("[ERROR]") { ROJO }
                else { TEXTO };
            let limpio: String = line.chars().filter(|&ch| ch != '\x1b').collect();
            draw_text(c, recortar(&limpio, max_chars), cx + 6, cy + 6 + i as i32 * LINEA_H, col);
        }
        let in_y = cy + caja_h as i32 + 4;
        draw_box(c, cx, in_y, cw, 24, PANEL2);
        let prompt = format!("recuperacion:{}# ", self.term_cwd);
        draw_text(c, &prompt, cx + 6, in_y + 8, CIAN);
        let px = cx + 6 + prompt.len() as i32 * CAR_W;
        let cabe = ((cx + cw as i32 - 14 - px) / CAR_W).max(0) as usize;
        let ini = self.term_input.len().saturating_sub(cabe);
        let vis = &self.term_input[ini..];
        draw_text(c, vis, px, in_y + 8, TEXTO);
        if (pit::ticks() / 50) % 2 == 0 {
            draw_box(c, px + vis.len() as i32 * CAR_W, in_y + 6, 8, 12, CIAN);
        }
    }

    fn draw_monitor_window(&self, c: &mut Console, cx: i32, cy: i32, cw: usize, ch: usize, hw: &HardwareInfo) {
        for (i, t) in ["1 CPU", "2 Memoria", "3 Procesos", "4 Red"].iter().enumerate() {
            let tx = cx + i as i32 * 112;
            draw_rounded(c, tx, cy, 106, 22, 4, if self.monitor_tab == i { ACENTO } else { PANEL2 });
            draw_text(c, t, tx + 10, cy + 7, TEXTO);
        }
        let my = cy + 32;
        let lx = cx + 8;
        let fila = |n: i32| my + n * 20;
        match self.monitor_tab {
            0 => {
                let n = crate::arch::smp::nucleos_en_linea().max(1);
                let mhz = pit::tsc_hz_cacheado() / 1_000_000;
                draw_text(c, &format!("Procesador:  {}", recortar(hw.cpu.brand_str().trim(), 56)), lx, fila(0), TEXTO);
                draw_text(c, &format!("Nucleos en linea:  {}", n), lx, fila(1), TEXTO);
                if mhz > 0 {
                    draw_text(c, &format!("Frecuencia medida (TSC):  {} MHz", mhz), lx, fila(2), TEXTO);
                }
                match carga_cpu() {
                    Some(p) => {
                        draw_text(c, &format!("Uso de CPU por programas:  {}%", p), lx, fila(3), TEXTO);
                        barra_progreso(c, lx, fila(4), cw - 30, p, if p > 75 { ROJO } else { CIAN });
                    }
                    None => draw_text(c, "Uso de CPU por programas:  midiendo...", lx, fila(3), TENUE),
                }
                let s = pit::ticks() / 100;
                draw_text(c, &format!("Encendido desde hace:  {:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60), lx, fila(6), TEXTO);
                draw_text(c, &format!("Procesos activos:  {}", crate::process::active_process_count()), lx, fila(7), TEXTO);
            }
            1 => {
                let (total, libres, pico, _) = crate::mem::marcos::estadisticas();
                let mb = |marcos: usize| marcos * 4 / 1024;
                let usados = total.saturating_sub(libres);
                let pct = if total > 0 { (usados * 100 / total) as u64 } else { 0 };
                draw_text(c, "Memoria fisica para programas (marcos de 4 KB)", lx, fila(0), TENUE);
                draw_text(c, &format!("Total:   {} MB", mb(total)), lx, fila(1), TEXTO);
                draw_text(c, &format!("En uso:  {} MB ({}%)", mb(usados), pct), lx, fila(2), TEXTO);
                draw_text(c, &format!("Libre:   {} MB", mb(libres)), lx, fila(3), TEXTO);
                barra_progreso(c, lx, fila(4), cw - 30, pct, if pct > 85 { ROJO } else { VERDE });
                draw_text(c, &format!("Maximo usado desde el arranque:  {} MB", mb(pico)), lx, fila(6), TENUE);
            }
            2 => {
                draw_text(c, "PID    PADRE  ESTADO      USUARIO  CPU (s)  NOMBRE", lx, fila(0), CIAN);
                let mut pids = crate::process::get_all_active_pids();
                pids.sort_unstable();
                let caben = ((ch as i32 - 60) / 18).max(1) as usize;
                let total = pids.len();
                for (i, pid) in pids.iter().take(caben).enumerate() {
                    if let Some(p) = crate::process::get_process_snapshot(*pid) {
                        use crate::process::ProcessState as E;
                        let estado = match p.state {
                            E::Running => "en CPU", E::Ready => "listo", E::Blocked => "esperando",
                            E::Zombie => "zombi", E::Stopped => "detenido", E::Dead => "-",
                        };
                        let usuario = if p.uid == 0 { String::from("root") } else { format!("{}", p.uid) };
                        let nombre = core::str::from_utf8(&p.name[..p.name_len.min(32)]).unwrap_or("?");
                        let row = format!("{:<6} {:<6} {:<11} {:<8} {:>7}  {}",
                            p.pid, p.ppid, estado, usuario, format!("{}.{}", p.cpu_ticks / 100, (p.cpu_ticks % 100) / 10), nombre);
                        draw_text(c, recortar(&row, cw / 9 - 2), lx, my + 20 + i as i32 * 18, TEXTO);
                    }
                }
                if total > caben {
                    draw_text(c, &format!("... y {} mas", total - caben), lx, my + 20 + caben as i32 * 18, TENUE);
                }
            }
            _ => {
                use crate::drivers::net::nic;
                if nic::tarjeta() == nic::Tarjeta::Ninguna {
                    draw_text(c, "No hay ninguna tarjeta de red compatible.", lx, fila(0), AMBAR);
                    draw_text(c, "Portix reconoce:", lx, fila(1), TENUE);
                    draw_text(c, "  Intel PRO/1000 (82540EM, 82545EM, 82574L),", lx, fila(2), TEXTO);
                    draw_text(c, "  AMD PCnet y virtio-net.", lx, fila(3), TEXTO);
                } else {
                    let mac = nic::get_mac();
                    let (rx, tx) = nic::get_stats();
                    draw_text(c, &format!("Tarjeta:    {}", nic::nombre()), lx, fila(0), TEXTO);
                    let (est, col) = if nic::is_active() { ("activa", VERDE) } else { ("inactiva", AMBAR) };
                    draw_text(c, &format!("Estado:     {}", est), lx, fila(1), col);
                    draw_text(c, &format!("MAC:        {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                        mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]), lx, fila(2), TEXTO);
                    draw_text(c, &format!("IP:         {}", ip_txt(crate::net::get_ip())), lx, fila(3), TEXTO);
                    draw_text(c, &format!("Mascara:    {}", ip_txt(crate::net::get_netmask())), lx, fila(4), TEXTO);
                    draw_text(c, &format!("Pasarela:   {}", ip_txt(crate::net::get_gateway())), lx, fila(5), TEXTO);
                    draw_text(c, &format!("DNS:        {}", ip_txt(crate::net::get_dns())), lx, fila(6), TEXTO);
                    let cfg = if crate::net::dhcp::is_bound() { "DHCP" } else { "fija (sin respuesta DHCP)" };
                    draw_text(c, &format!("Direccion:  {}", cfg), lx, fila(7), TEXTO);
                    draw_text(c, &format!("Paquetes:   {} recibidos, {} enviados", rx, tx), lx, fila(8), TEXTO);
                }
            }
        }
    }

    fn draw_calc_window(&self, c: &mut Console, cx: i32, cy: i32, cw: usize, ch: usize) {
        draw_box(c, cx + 4, cy + 2, cw - 8, 34, Color::new(5, 7, 12));
        let op = match self.calc_op { Some(o) => format!("{} {}", self.calc_operand, o), None => String::new() };
        draw_text(c, &op, cx + 12, cy + 6, TENUE);
        let dx = cx + cw as i32 - 14 - self.calc_display.len() as i32 * CAR_W;
        draw_text(c, &self.calc_display, dx, cy + 20, VERDE);
        let (kw, kh) = calc_tecla(cw, ch);
        for (r, fila) in CALC_TECLAS.iter().enumerate() {
            for (k, t) in fila.iter().enumerate() {
                let kx = cx + 4 + k as i32 * (kw + 6);
                let ky = cy + 44 + r as i32 * (kh + 6);
                let bg = match *t { "C" => ROJO, "=" => ACENTO, "+" | "-" | "*" | "/" => BORDE, _ => PANEL2 };
                draw_rounded(c, kx, ky, kw as usize, kh as usize, 4, bg);
                draw_text(c, t, kx + kw / 2 - 4, ky + kh / 2 - 4, TEXTO);
            }
        }
    }

    fn draw_explorer_window(&self, c: &mut Console, cx: i32, cy: i32, cw: usize, ch: usize) {
        // Barra: Atrás, Subir y la ruta.
        draw_rounded(c, cx, cy, 64, 22, 4, PANEL2);
        draw_text(c, "Atras", cx + 10, cy + 7, if self.explorer_history.len() > 1 { TEXTO } else { TENUE });
        draw_rounded(c, cx + 70, cy, 64, 22, 4, PANEL2);
        draw_text(c, "Subir", cx + 80, cy + 7, if self.explorer_path != "/" { TEXTO } else { TENUE });
        draw_box(c, cx + 142, cy, cw - 142, 22, Color::new(5, 7, 12));
        draw_text(c, recortar(&self.explorer_path, (cw - 160) / 9), cx + 150, cy + 7, CIAN);

        // Lugares.
        let ly = cy + 30;
        draw_box(c, cx, ly, 150, ch - 30, PANEL2);
        for (i, (ruta, nombre)) in lugares().iter().enumerate() {
            let sy = ly + 6 + i as i32 * 24;
            if self.explorer_path == *ruta { draw_box(c, cx + 2, sy - 3, 146, 20, ACENTO); }
            draw_text(c, nombre, cx + 10, sy + 3, TEXTO);
        }

        // Lista.
        let tx = cx + 158;
        let tw = cw - 158;
        draw_text(c, "Nombre", tx + 6, ly + 4, TENUE);
        draw_text(c, "Tipo", tx + tw as i32 - 200, ly + 4, TENUE);
        draw_text(c, "Tamano", tx + tw as i32 - 100, ly + 4, TENUE);
        let filas = filas_explorador(ch);
        for (i, item) in self.explorer_items.iter().skip(self.explorer_scroll).take(filas).enumerate() {
            let iy = ly + 20 + i as i32 * 20;
            let idx = self.explorer_scroll + i;
            if idx == self.explorer_selected { draw_box(c, tx, iy - 2, tw, 18, ACENTO); }
            let max_nombre = (tw.saturating_sub(220) / 9).max(6);
            let nombre = if item.is_dir { format!("{}/", item.name) } else { item.name.clone() };
            draw_text(c, recortar(&nombre, max_nombre), tx + 6, iy + 3, if item.is_dir { AMBAR } else { TEXTO });
            draw_text(c, if item.is_dir { "Carpeta" } else { "Archivo" }, tx + tw as i32 - 200, iy + 3, TENUE);
            if !item.is_dir {
                draw_text(c, &format_bytes(item.size), tx + tw as i32 - 100, iy + 3, TENUE);
            }
        }
        let estado = if !self.explorer_status.is_empty() { self.explorer_status.clone() }
            else if self.explorer_items.is_empty() { String::from("Carpeta vacia o sin acceso") }
            else { format!("{} elementos. Doble clic o Intro abre.", self.explorer_items.len()) };
        draw_text(c, recortar(&estado, tw / 9), tx + 6, cy + ch as i32 - 12, TENUE);
    }

    fn draw_editor_window(&self, c: &mut Console, cx: i32, cy: i32, cw: usize, ch: usize) {
        draw_rounded(c, cx, cy, 80, 22, 4, ACENTO);
        draw_text(c, "Guardar", cx + 9, cy + 7, TEXTO);
        draw_rounded(c, cx + 86, cy, 64, 22, 4, PANEL2);
        draw_text(c, "Nuevo", cx + 96, cy + 7, TEXTO);
        let marca = if self.editor_modified { " *" } else { "" };
        let ruta = format!("{}{}", self.editor_path, marca);
        draw_text(c, recortar(&ruta, (cw - 170) / 9), cx + 160, cy + 7, CIAN);

        let ty = cy + 28;
        let th = ch - 28 - 20;
        draw_box(c, cx, ty, cw, th, Color::new(5, 7, 12));
        let filas = filas_editor(ch);
        let max_chars = (cw.saturating_sub(56) / 9).max(4);
        for (i, line) in self.editor_lines.iter().skip(self.editor_scroll).take(filas).enumerate() {
            let n = self.editor_scroll + i;
            let ly = ty + 4 + i as i32 * 16;
            draw_text(c, &format!("{:>4}", n + 1), cx + 2, ly + 4, BORDE);
            draw_text(c, recortar(line, max_chars), cx + 46, ly + 4, TEXTO);
            if n == self.editor_cursor_row && (pit::ticks() / 50) % 2 == 0 {
                let col = self.editor_cursor_col.min(max_chars) as i32;
                draw_box(c, cx + 46 + col * CAR_W, ly + 2, 2, 12, CIAN);
            }
        }
        let st = format!("Linea {}, col {}  |  {}", self.editor_cursor_row + 1, self.editor_cursor_col + 1, self.editor_status);
        draw_text(c, recortar(&st, cw / 9), cx + 2, cy + ch as i32 - 12, TENUE);
    }

    fn draw_help_window(&self, c: &mut Console, cx: i32, cy: i32, cw: usize, _ch: usize) {
        for (i, l) in AYUDA.iter().enumerate() {
            let col = if i == 0 { CIAN } else if !l.starts_with(' ') { AMBAR } else { TEXTO };
            draw_text(c, recortar(l, cw / 9), cx + 10, cy + 6 + i as i32 * 18, col);
        }
    }

    fn draw_toast(&self, c: &mut Console) {
        let (w, h) = (420, 46);
        let (x, y) = (ANCHO - w - 12, BARRA_INF_Y - h - 10);
        draw_rounded(c, x, y, w as usize, h as usize, 6, PANEL2);
        draw_outline(c, x, y, w as usize, h as usize, 1, ACENTO);
        draw_text(c, recortar(&self.toast_title, 44), x + 12, y + 10, CIAN);
        draw_text(c, recortar(&self.toast_msg, 44), x + 12, y + 28, TEXTO);
    }
}

pub const CALC_TECLAS: [[&str; 4]; 4] = [
    ["7", "8", "9", "/"],
    ["4", "5", "6", "*"],
    ["1", "2", "3", "-"],
    ["C", "0", "=", "+"],
];

/// Ancho y alto de una tecla de la calculadora.
pub fn calc_tecla(cw: usize, ch: usize) -> (i32, i32) {
    let kw = ((cw as i32 - 8 - 18) / 4).max(20);
    let kh = ((ch as i32 - 44 - 18) / 4).max(16);
    (kw, kh)
}

/// Filas visibles de la lista de Archivos y del editor.
pub fn filas_explorador(ch: usize) -> usize { ((ch as i32 - 30 - 20 - 20) / 20).max(1) as usize }
pub fn filas_editor(ch: usize) -> usize { ((ch as i32 - 28 - 20 - 8) / 16).max(1) as usize }

/// Lugares de la barra lateral de Archivos (sólo los que existen).
pub fn lugares() -> Vec<(&'static str, &'static str)> {
    let mut v = Vec::new();
    for (ruta, nombre) in [("/home/user", "Carpeta personal"), ("/", "Raiz del sistema"),
                           ("/tmp", "Temporales"), ("/portix/bin", "Programas Portix")] {
        if ruta == "/" || crate::drivers::storage::vfs::es_dir_fs(ruta) { v.push((ruta, nombre)); }
    }
    v
}
