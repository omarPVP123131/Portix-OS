//! La ventana del escritorio: estado, pintado y datos reales (/proc y VFS) que muestra.
//!
//! Separado de `main.rs` sin cambios en el código (T-268).

use super::*;

#[derive(Clone)]
pub(super) struct Window {
    pub(super) id: usize,
    /// Posición, tamaño, foco, apilamiento y estado (window_logic.rs, probado en el anfitrión).
    e: window_logic::WindowState,
    pub(super) title: &'static str,
    pub(super) dynamic_title: Option<alloc::string::String>,
    // Interactive tabs / mode
    pub(super) tab_idx: usize,
    pub(super) metric_refresh_cnt: usize,
    /// Directorio que muestra Archivos (ventana 5).
    pub(super) path: alloc::string::String,
    /// Contenido leído del sistema (monitor, archivos, visor): texto y color.
    lines: alloc::vec::Vec<(alloc::string::String, u32)>,
    /// Entradas de Archivos: nombre y si es directorio.
    pub(super) entries: alloc::vec::Vec<(alloc::string::String, bool)>,
    /// Memoria usada en % (pestaña Memoria del monitor).
    pct_mem: usize,
}

impl core::ops::Deref for Window {
    type Target = window_logic::WindowState;
    fn deref(&self) -> &window_logic::WindowState {
        &self.e
    }
}

impl core::ops::DerefMut for Window {
    fn deref_mut(&mut self) -> &mut window_logic::WindowState {
        &mut self.e
    }
}

impl AsRef<window_logic::WindowState> for Window {
    fn as_ref(&self) -> &window_logic::WindowState {
        &self.e
    }
}

impl AsMut<window_logic::WindowState> for Window {
    fn as_mut(&mut self) -> &mut window_logic::WindowState {
        &mut self.e
    }
}

impl Window {
    pub(super) fn new(id: usize, x: usize, y: usize, width: usize, height: usize, title: &'static str, active: bool, workspace: usize) -> Self {
        Self {
            id,
            e: window_logic::WindowState::new(x, y, width, height, workspace, id, active),
            title,
            dynamic_title: None,
            tab_idx: 0,
            metric_refresh_cnt: 1,
            path: alloc::string::String::from("/"),
            lines: alloc::vec::Vec::new(),
            entries: alloc::vec::Vec::new(),
            pct_mem: 0,
        }
    }

    pub(super) fn draw(&self, fb: &Framebuffer, calc: &Calculator, sessions: &Sessions, store: &Store) {
        if !self.visible { return; }

        // Sombra volumétrica difusa (3D Ambient Occlusion Elevation)
        draw_soft_shadow(fb, self.x, self.y, self.width, self.height);

        // Fondo de ventana oscuro moderno
        fb.fill_rect(self.x, self.y, self.width, self.height, 0x161927);

        // Barra de título con altura de 28 px
        let title_bg = if self.active { 0x242b3d } else { 0x1a1e2b };
        fb.fill_rect(self.x, self.y, self.width, 28, title_bg);
        // Resplandor superior en la barra de título
        fb.fill_rect(self.x + 1, self.y + 1, self.width - 2, 1, if self.active { 0x38bdf8 } else { 0x475569 });

        // Botones de control a la derecha, como en cualquier escritorio: minimizar,
        // maximizar y cerrar dibujados con líneas (T-297). Fuera el semáforo
        // decorativo de la izquierda (tres círculos de colores sin semántica en
        // Portix) y la segunda X de rescate: un solo sitio para cerrar, y es el
        // mismo que espera window_logic (from_right 90/62/34, 26×20).
        let btn_w = 26usize;
        let close_x = self.x + self.width - 34;
        let max_x = self.x + self.width - 62;
        let min_x = self.x + self.width - 90;
        let (btn_bg, btn_border, glyph) = if self.active {
            (0x2e3a56, 0x475569, 0xf1f5f9)
        } else {
            (0x232b40, 0x2e3a56, 0x8b98b8)
        };
        for bx in [min_x, max_x] {
            fb.fill_rect(bx, self.y + 4, btn_w, 20, btn_bg);
            fb.draw_rect(bx, self.y + 4, btn_w, 20, btn_border);
        }
        // Cerrar destacado en rojo solo en la ventana activa.
        fb.fill_rect(close_x, self.y + 4, btn_w, 20, if self.active { 0x991b1b } else { btn_bg });
        fb.draw_rect(close_x, self.y + 4, btn_w, 20, if self.active { 0xef4444 } else { btn_border });
        fb.fill_rect(min_x + 8, self.y + 13, 10, 2, glyph);
        fb.draw_rect(max_x + 9, self.y + 9, 9, 9, glyph);
        let x_col = if self.active { 0xffffff } else { glyph };
        draw_line(fb, close_x + 8, self.y + 8, close_x + 18, self.y + 18, x_col);
        draw_line(fb, close_x + 18, self.y + 8, close_x + 8, self.y + 18, x_col);

        // Título a la izquierda, con «…» si no cabe junto a los botones (antes:
        // centrado, y los botones de la izquierda quedaban pegados al texto).
        let title_str = self.dynamic_title.as_deref().unwrap_or(self.title);
        let avail = self.width.saturating_sub(112) / font::cell_w().max(1);
        let title_cut: alloc::string::String = if title_str.chars().count() > avail && avail >= 2 {
            let head: alloc::string::String = title_str.chars().take(avail - 1).collect();
            alloc::format!("{}…", head)
        } else {
            alloc::string::String::from(title_str)
        };
        let title_fg = if self.active { 0xf8fafc } else { 0x94a3b8 };
        font::draw_str(fb, self.x + 13, self.y + 11, &title_cut, 0x0b0e14);
        font::draw_str(fb, self.x + 12, self.y + 10, &title_cut, title_fg);

        // Window Body Content based on window id
        match self.id {
            1 => self.draw_system_monitor(fb),
            2 | 7 | 8 => self.draw_vt(fb, sessions.for_window(self.id)),
            3 => self.draw_calculator(fb, calc),
            5 => self.draw_files_explorer(fb),
            6 => self.draw_text_editor(fb),
            9 => store.draw(fb, self.x, self.y, self.width, self.height),
            15 => self.draw_help(fb),
            _ => {}
        }
    }

    fn draw_files_explorer(&self, fb: &Framebuffer) {
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, self.height - 46, 0x1a1b26);
        font::draw_str(fb, self.x + 18, self.y + 42, &self.path, 0x7aa2f7);
        // Boton Subir (al directorio padre)
        let btn_x = self.x + self.width - 90;
        fb.fill_rect(btn_x, self.y + 38, 76, 20, 0x3b82f6);
        font::draw_str(fb, btn_x + 14, self.y + 42, "Subir", 0xffffff);
        fb.fill_rect(self.x + 18, self.y + 60, self.width - 36, 1, 0x3b4261);
        if self.entries.is_empty() {
            font::draw_str(fb, self.x + 24, self.y + 70, "(directorio vacío o ilegible)", 0x565f89);
        }
        let rows = (self.height.saturating_sub(80)) / 18;
        for (i, (name, es_dir)) in self.entries.iter().take(rows).enumerate() {
            let row_y = self.y + 66 + i * 18;
            if i % 2 == 0 {
                fb.fill_rect(self.x + 18, row_y - 2, self.width - 36, 18, 0x1f2335);
            }
            let (pre, col) = if *es_dir { ("[DIR]  ", 0x7dcfff) } else { ("       ", 0xc0caf5) };
            font::draw_str(fb, self.x + 24, row_y + 1, pre, col);
            font::draw_str(fb, self.x + 24 + 7 * font::cell_w(), row_y + 1, name, col);
        }
        if self.entries.len() > rows {
            let more = alloc::format!("... y {} mas", self.entries.len() - rows);
            font::draw_str(fb, self.x + 24, self.y + self.height - 18, &more, 0x565f89);
        }
    }

    fn draw_help(&self, fb: &Framebuffer) {
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, self.height - 46, 0x1a1b26);
        let max_c = (self.width.saturating_sub(40)) / font::cell_w();
        let rows = (self.height.saturating_sub(56)) / 16;
        let without_bash = pty_session::terminal_program().3;  // [T-248]
        for (i, l) in HELP_TEXT.iter().map(|l| pty_session::help_line(l, without_bash)).take(rows).enumerate() {
            let col = if i == 0 { 0x22d3ee } else if !l.starts_with(' ') { 0xfbbf24 } else { 0xc0caf5 };
            let end = l.char_indices().nth(max_c).map(|(k, _)| k).unwrap_or(l.len());
            font::draw_str(fb, self.x + 20, self.y + 44 + i * 16, &l[..end], col);
        }
    }

    fn draw_text_editor(&self, fb: &Framebuffer) {
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, self.height - 46, 0x1a1b26);
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, 24, 0x24283b);
        let cab = alloc::format!("{} (solo lectura)", self.path);
        font::draw_str(fb, self.x + 20, self.y + 42, &cab, 0x7aa2f7);
        let max_c = (self.width.saturating_sub(40)) / font::cell_w();
        let rows = (self.height.saturating_sub(80)) / 18;
        for (i, (line, col)) in self.lines.iter().take(rows).enumerate() {
            let end = line.char_indices().nth(max_c).map(|(k, _)| k).unwrap_or(line.len());
            font::draw_str(fb, self.x + 20, self.y + 68 + i * 18, &line[..end], *col);
        }
    }

    fn draw_system_monitor(&self, fb: &Framebuffer) {
        // Tab buttons inside window
        let tabs = ["Sistema", "Memoria", "Procesos", "Red"];
        for (i, &t) in tabs.iter().enumerate() {
            let bx = self.x + 12 + i * 86;
            let by = self.y + 32;
            let active = i == self.tab_idx;
            let bg = if active { 0x7aa2f7 } else { 0x1f2335 };
            let fg = if active { 0x1a1b26 } else { 0xc0caf5 };
            fb.fill_rect(bx, by, 80, 22, bg);
            fb.draw_rect(bx, by, 80, 22, 0x414868);
            font::draw_str(fb, bx + 6, by + 5, t, fg);
        }

        // Action button [Refrescar]
        let r_btn_x = self.x + self.width - 100;
        let r_btn_y = self.y + 32;
        fb.fill_rect(r_btn_x, r_btn_y, 88, 22, 0x9ece6a);
        font::draw_str(fb, r_btn_x + 8, r_btn_y + 5, "Refrescar", 0x1a1b26);

        // Inner panel
        let panel_y = self.y + 60;
        fb.fill_rect(self.x + 12, panel_y, self.width - 24, self.height - 72, 0x1a1b26);
        fb.draw_rect(self.x + 12, panel_y, self.width - 24, self.height - 72, 0x24283b);

        let max_c = (self.width.saturating_sub(48)) / font::cell_w();
        let mut y = panel_y + 14;
        for (line, col) in self.lines.iter() {
            if y + 16 > panel_y + self.height - 72 { break; }
            let end = line.char_indices().nth(max_c).map(|(k, _)| k).unwrap_or(line.len());
            font::draw_str(fb, self.x + 24, y, &line[..end], *col);
            y += 20;
        }
        if self.tab_idx == 0 {
            let res = alloc::format!("Pantalla: {}x{} a {} bpp", fb.width, fb.height, fb.bpp);
            font::draw_str(fb, self.x + 24, y, &res, 0xe0af68);
        }
        if self.tab_idx == 1 {
            // Barra de memoria usada, proporcional al dato leido.
            let bw = 360usize.min(self.width.saturating_sub(60));
            fb.fill_rect(self.x + 24, y + 6, bw, 20, 0x16161e);
            fb.fill_rect(self.x + 24, y + 6, bw * self.pct_mem.min(100) / 100, 20, 0x7aa2f7);
            fb.draw_rect(self.x + 24, y + 6, bw, 20, 0x3b4261);
        }
    }

    /// La rejilla del emulador de una sesión (Terminal o Editor), celda a celda.
    fn draw_vt(&self, fb: &Framebuffer, session: Option<&pty_session::PtySession>) {
        let (x0, y0, w, h) = area_vt(self);
        fb.fill_rect(x0, y0, w, h, vt::BG_DEF);
        let Some(s) = session else {
            let text = if self.id == 2 { "La terminal no está abierta: pulsa Intro" } else if pty_session::nano_path().is_none() {
                "nano no está instalado. En la Terminal, con red: pkg deb-add bash nano" } else { "nano no está abierto" };
            font::draw_str(fb, x0 + 8, y0 + 8, text, 0xe0af68);
            return;
        };
        let v = &s.vt;
        // [T-227] Celdas de la fuente monoespaciada; cada una guarda un byte de Windows-1252.
        let cw = font::cell_w();
        let visible = |ch: u8| ch > b' ' && ch != 0x7F && ch != 0xA0;
        for y in 0..v.rows.min(h / CEL_H) {
            for x in 0..v.cols.min(w / cw) {
                let c = v.cell(x, y);
                let (px, py) = (x0 + x * cw, y0 + y * CEL_H);
                if c.bg != vt::BG_DEF { fb.fill_rect(px, py, cw, CEL_H, c.bg); }
                if visible(c.ch) { font::draw_char(fb, px, py + CEL_TEXT_Y, vt::cp1252_char(c.ch), c.fg); }
            }
        }
        if s.alive && v.cursor_visible && self.active && v.x < v.cols && v.y < v.rows {
            let c = v.cell(v.x, v.y);
            let (px, py) = (x0 + v.x * cw, y0 + v.y * CEL_H);
            fb.fill_rect(px, py, cw, CEL_H, vt::FG_DEF);
            if visible(c.ch) { font::draw_char(fb, px, py + CEL_TEXT_Y, vt::cp1252_char(c.ch), vt::BG_DEF); }
        }
    }

    fn draw_calculator(&self, fb: &Framebuffer, calc: &Calculator) {
        // LCD Display
        let lcd_x = self.x + 20;
        let lcd_y = self.y + 36;
        let lcd_w = self.width - 40;
        fb.fill_rect(lcd_x, lcd_y, lcd_w, 36, 0x16161e);
        fb.draw_rect(lcd_x, lcd_y, lcd_w, 36, 0x414868);

        let disp_text = calc.display_str();
        let disp_x = lcd_x + lcd_w - 16 - font::text_width(disp_text);
        font::draw_str(fb, disp_x, lcd_y + 10, disp_text, 0x73daca);

        // 4x4 Calculator Buttons
        let grid = [
            ["7", "8", "9", "/"],
            ["4", "5", "6", "*"],
            ["1", "2", "3", "-"],
            ["C", "0", "=", "+"],
        ];

        let start_y = lcd_y + 46;
        let btn_w = (lcd_w - 24) / 4;
        let btn_h = 30;

        for (row_idx, row) in grid.iter().enumerate() {
            for (col_idx, &label) in row.iter().enumerate() {
                let bx = lcd_x + col_idx * (btn_w + 8);
                let by = start_y + row_idx * (btn_h + 8);
                let is_op = label == "+" || label == "-" || label == "*" || label == "/" || label == "=";
                let is_c = label == "C";
                let bg = if is_c { 0xf7768e } else if is_op { 0x7aa2f7 } else { 0x24283b };
                let fg = if is_c || is_op { 0x1a1b26 } else { 0xc0caf5 };

                fb.fill_rect(bx, by, btn_w, btn_h, bg);
                fb.draw_rect(bx, by, btn_w, btn_h, 0x3b4261);
                font::draw_str(fb, bx + btn_w / 2 - 4, by + 9, label, fg);
            }
        }
    }
}

// ── Datos reales para el monitor, Archivos y el visor ────────────────────────
// [2.2.0 etapa 2] Antes estas ventanas pintaban cifras y listados fijos
// («64 MB», «14 Transmitidos / 18 Recibidos», «/bin/pbox 68 KB»...). Ahora todo
// sale de /proc y del VFS en el momento de abrir, cambiar de pestaña o refrescar.

fn read_text_file(path: &str) -> String {
    portix_rt::fs::read_to_string(path).unwrap_or_default()
}

/// Entradas de un directorio (nombre, es_directorio), directorios primero.
fn list_dir(path: &str) -> Vec<(String, bool)> {
    let mut c = Vec::with_capacity(path.len() + 1);
    c.extend_from_slice(path.as_bytes());
    c.push(0);
    let mut buf = alloc::vec![0u8; 32 * 1024];
    let n = portix_rt::syscall::sys_getdents(c.as_ptr(), buf.as_mut_ptr(), buf.len());
    let mut v: Vec<(String, bool)> = Vec::new();
    if n <= 0 { return v; }
    let n = n as usize;
    let mut pos = 0usize;
    while pos + 19 < n {
        let rl = u16::from_le_bytes([buf[pos + 16], buf[pos + 17]]) as usize;
        if rl == 0 || pos + rl > n { break; }
        let nb = &buf[pos + 19..pos + rl];
        let l = nb.iter().position(|&b| b == 0).unwrap_or(nb.len());
        if let Ok(name) = core::str::from_utf8(&nb[..l]) {
            if !name.is_empty() && name != "." && name != ".." {
                v.push((String::from(name), buf[pos + 18] == 2));
            }
        }
        pos += rl;
    }
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

fn field_kb(text: &str, key: &str) -> u64 {
    text.lines().find(|l| l.starts_with(key))
        .and_then(|l| l[key.len()..].split_whitespace().next())
        .and_then(|x| x.parse().ok()).unwrap_or(0)
}

fn cstr(b: &[u8]) -> &str {
    let l = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    core::str::from_utf8(&b[..l]).unwrap_or("?")
}

impl Window {
    /// Vuelve a leer del sistema lo que muestra la ventana.
    pub(super) fn refresh(&mut self) {
        match self.id {
            1 => self.refresh_monitor(),
            5 => self.entries = list_dir(&self.path),
            6 => {
                let t = read_text_file(&self.path);
                self.lines = if t.is_empty() {
                    alloc::vec![(alloc::format!("No se pudo leer {}", self.path), 0xf7768e)]
                } else {
                    t.lines().map(|l| (String::from(l), 0xc0caf5)).collect()
                };
            }
            _ => {}
        }
    }

    fn refresh_monitor(&mut self) {
        let mut v: Vec<(String, u32)> = Vec::new();
        match self.tab_idx {
            0 => {
                let mut u = portix_rt::syscall::UtsName { sysname: [0; 65], nodename: [0; 65], release: [0; 65], version: [0; 65], machine: [0; 65], domainname: [0; 65] };
                if portix_rt::uname(&mut u) == 0 {
                    v.push((alloc::format!("{} {} ({})", cstr(&u.sysname), cstr(&u.release), cstr(&u.machine)), 0x7aa2f7));
                    v.push((alloc::format!("Equipo: {}", cstr(&u.nodename)), 0xc0caf5));
                }
                let cpu = read_text_file("/proc/cpuinfo");
                let n = cpu.lines().filter(|l| l.starts_with("processor")).count();
                let model = cpu.lines().find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split(':').nth(1)).map(|x| x.trim()).unwrap_or("?");
                v.push((alloc::format!("CPU: {} x {}", n, model), 0x9ece6a));
                let up: f64 = read_text_file("/proc/uptime").split_whitespace().next()
                    .and_then(|x| x.parse().ok()).unwrap_or(0.0);
                let s = up as u64;
                v.push((alloc::format!("Encendido: {} h {} min {} s", s / 3600, (s / 60) % 60, s % 60), 0xbb9af7));
            }
            1 => {
                let m = read_text_file("/proc/meminfo");
                let total = field_kb(&m, "MemTotal:");
                let available = field_kb(&m, "MemAvailable:").max(field_kb(&m, "MemFree:"));
                let used = total.saturating_sub(available);
                self.pct_mem = if total > 0 { (used * 100 / total) as usize } else { 0 };
                v.push((String::from("Leido de /proc/meminfo:"), 0x7aa2f7));
                v.push((alloc::format!("Total:  {} KiB ({} MiB)", total, total / 1024), 0xc0caf5));
                v.push((alloc::format!("Usada:  {} KiB ({} %)", used, self.pct_mem), 0xe0af68));
                v.push((alloc::format!("Libre:  {} KiB", available), 0x9ece6a));
            }
            2 => {
                v.push((String::from("  PID  EST  RSS(KiB)  ABI     NOMBRE"), 0x7aa2f7)); // [T-058] personalidad
                let mut pids: Vec<u64> = list_dir("/proc").into_iter()
                    .filter(|(n, d)| *d && n.bytes().all(|b| b.is_ascii_digit()))
                    .filter_map(|(n, _)| n.parse().ok()).collect();
                pids.sort();
                for pid in pids {
                    let st = read_text_file(&alloc::format!("/proc/{}/status", pid));
                    if st.is_empty() { continue; }
                    let field = |k: &str| st.lines().find(|l| l.starts_with(k)).map(|l| l[k.len()..].trim()).unwrap_or("");
                    let est = field("State:").chars().next().unwrap_or('?');
                    v.push((alloc::format!("{:5}   {}   {:8}  {:6}  {}", pid, est, field_kb(&st, "VmRSS:"), field("Abi:"), field("Name:")), 0xc0caf5));
                }
            }
            _ => {
                let d = read_text_file("/proc/net/dev");
                v.push((String::from("Leido de /proc/net/dev:"), 0x7aa2f7));
                for l in d.lines().skip(2) {
                    let mut it = l.split(':');
                    let (Some(nom), Some(rest)) = (it.next(), it.next()) else { continue };
                    let c: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                    if c.len() >= 10 {
                        v.push((alloc::format!("{}: RX {} paquetes ({} B)", nom.trim(), c[1], c[0]), 0x9ece6a));
                        v.push((alloc::format!("{}  TX {} paquetes ({} B)", " ".repeat(nom.trim().len()), c[9], c[8]), 0xe0af68));
                    }
                }
                let tcp = read_text_file("/proc/net/tcp").lines().skip(1).filter(|l| !l.trim().is_empty()).count();
                v.push((alloc::format!("Conexiones TCP (/proc/net/tcp): {}", tcp), 0xc0caf5));
            }
        }
        self.lines = v;
    }
}
