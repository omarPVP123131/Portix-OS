//! La ventana del escritorio: estado, pintado y datos reales (/proc y VFS) que muestra.
//!
//! Separado de `main.rs` sin cambios en el código (T-268).

use super::*;

#[derive(Clone)]
pub(super) struct Window {
    pub(super) id: usize,
    /// Posición, tamaño, foco, apilamiento y estado (ventanas.rs, probado en el anfitrión).
    e: ventanas::Estado,
    pub(super) title: &'static str,
    pub(super) dynamic_title: Option<alloc::string::String>,
    // Interactive tabs / mode
    pub(super) tab_idx: usize,
    pub(super) metric_refresh_cnt: usize,
    /// Directorio que muestra Archivos (ventana 5).
    pub(super) ruta: alloc::string::String,
    /// Contenido leído del sistema (monitor, archivos, visor): texto y color.
    lineas: alloc::vec::Vec<(alloc::string::String, u32)>,
    /// Entradas de Archivos: nombre y si es directorio.
    pub(super) entradas: alloc::vec::Vec<(alloc::string::String, bool)>,
    /// Memoria usada en % (pestaña Memoria del monitor).
    pct_mem: usize,
}

impl core::ops::Deref for Window {
    type Target = ventanas::Estado;
    fn deref(&self) -> &ventanas::Estado {
        &self.e
    }
}

impl core::ops::DerefMut for Window {
    fn deref_mut(&mut self) -> &mut ventanas::Estado {
        &mut self.e
    }
}

impl AsRef<ventanas::Estado> for Window {
    fn as_ref(&self) -> &ventanas::Estado {
        &self.e
    }
}

impl AsMut<ventanas::Estado> for Window {
    fn as_mut(&mut self) -> &mut ventanas::Estado {
        &mut self.e
    }
}

impl Window {
    pub(super) fn new(id: usize, x: usize, y: usize, width: usize, height: usize, title: &'static str, active: bool, workspace: usize) -> Self {
        Self {
            id,
            e: ventanas::Estado::nuevo(x, y, width, height, workspace, id, active),
            title,
            dynamic_title: None,
            tab_idx: 0,
            metric_refresh_cnt: 1,
            ruta: alloc::string::String::from("/"),
            lineas: alloc::vec::Vec::new(),
            entradas: alloc::vec::Vec::new(),
            pct_mem: 0,
        }
    }

    pub(super) fn draw(&self, fb: &Framebuffer, calc: &Calculator, sesiones: &Sesiones, store: &Store) {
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

        // Botones de control estilo semáforo circular (macOS Traffic Light Buttons)
        draw_circle(fb, self.x + 16, self.y + 14, 5, 0xff5f56, 0xe0443e); // Cerrar (Rojo)
        draw_circle(fb, self.x + 30, self.y + 14, 5, 0xffbd2e, 0xdea125); // Minimizar (Amarillo)
        draw_circle(fb, self.x + 44, self.y + 14, 5, 0x27c93f, 0x1aab29); // Maximizar (Verde)

        // Borde doble de ventana: exterior iluminado si está activa
        let border_outer = if self.active { 0x38bdf8 } else { 0x334155 };
        fb.draw_rect(self.x, self.y, self.width, self.height, border_outer);
        fb.draw_rect(self.x + 1, self.y + 1, self.width - 2, self.height - 2, 0x0f172a);

        // Divisor inferior de la barra de título
        fb.fill_rect(self.x + 1, self.y + 28, self.width - 2, 1, if self.active { 0x38bdf8 } else { 0x334155 });

        // Botón clásico de rescate [X] a la derecha
        fb.fill_rect(self.x + self.width - 24, self.y + 6, 18, 16, 0xef4444);
        font::draw_str(fb, self.x + self.width - 19, self.y + 10, "x", 0xffffff);

        // Título de ventana centrado con sombra tipográfica
        let title_str = self.dynamic_title.as_deref().unwrap_or(self.title);
        let title_len = title_str.chars().count();
        let title_x = self.x + (self.width.saturating_sub(title_len * 8)) / 2;
        let title_fg = if self.active { 0xf8fafc } else { 0x94a3b8 };
        font::draw_str(fb, title_x + 1, self.y + 11, title_str, 0x0b0e14);
        font::draw_str(fb, title_x, self.y + 10, title_str, title_fg);

        // Window Body Content based on window id
        match self.id {
            1 => self.draw_system_monitor(fb),
            2 | 7 | 8 => self.draw_vt(fb, sesiones.de_ventana(self.id)),
            3 => self.draw_calculator(fb, calc),
            5 => self.draw_files_explorer(fb),
            6 => self.draw_text_editor(fb),
            9 => store.draw(fb, self.x, self.y, self.width, self.height),
            15 => self.draw_ayuda(fb),
            _ => {}
        }
    }

    fn draw_files_explorer(&self, fb: &Framebuffer) {
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, self.height - 46, 0x1a1b26);
        font::draw_str(fb, self.x + 18, self.y + 42, &self.ruta, 0x7aa2f7);
        // Boton Subir (al directorio padre)
        let btn_x = self.x + self.width - 90;
        fb.fill_rect(btn_x, self.y + 38, 76, 20, 0x3b82f6);
        font::draw_str(fb, btn_x + 14, self.y + 42, "Subir", 0xffffff);
        fb.fill_rect(self.x + 18, self.y + 60, self.width - 36, 1, 0x3b4261);
        if self.entradas.is_empty() {
            font::draw_str(fb, self.x + 24, self.y + 70, "(directorio vacio o ilegible)", 0x565f89);
        }
        let filas = (self.height.saturating_sub(80)) / 18;
        for (i, (nombre, es_dir)) in self.entradas.iter().take(filas).enumerate() {
            let row_y = self.y + 66 + i * 18;
            if i % 2 == 0 {
                fb.fill_rect(self.x + 18, row_y - 2, self.width - 36, 18, 0x1f2335);
            }
            let (pre, col) = if *es_dir { ("[DIR]  ", 0x7dcfff) } else { ("       ", 0xc0caf5) };
            font::draw_str(fb, self.x + 24, row_y + 1, pre, col);
            font::draw_str(fb, self.x + 24 + 7 * 8, row_y + 1, nombre, col);
        }
        if self.entradas.len() > filas {
            let mas = alloc::format!("... y {} mas", self.entradas.len() - filas);
            font::draw_str(fb, self.x + 24, self.y + self.height - 18, &mas, 0x565f89);
        }
    }

    fn draw_ayuda(&self, fb: &Framebuffer) {
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, self.height - 46, 0x1a1b26);
        let max_c = (self.width.saturating_sub(40)) / 8;
        let filas = (self.height.saturating_sub(56)) / 16;
        let without_bash = sesion::terminal_program().3;  // [T-248]
        for (i, l) in AYUDA.iter().map(|l| sesion::help_line(l, without_bash)).take(filas).enumerate() {
            let col = if i == 0 { 0x22d3ee } else if !l.starts_with(' ') { 0xfbbf24 } else { 0xc0caf5 };
            let fin = l.char_indices().nth(max_c).map(|(k, _)| k).unwrap_or(l.len());
            font::draw_str(fb, self.x + 20, self.y + 44 + i * 16, &l[..fin], col);
        }
    }

    fn draw_text_editor(&self, fb: &Framebuffer) {
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, self.height - 46, 0x1a1b26);
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, 24, 0x24283b);
        let cab = alloc::format!("{} (solo lectura)", self.ruta);
        font::draw_str(fb, self.x + 20, self.y + 42, &cab, 0x7aa2f7);
        let max_c = (self.width.saturating_sub(40)) / 8;
        let filas = (self.height.saturating_sub(80)) / 18;
        for (i, (linea, col)) in self.lineas.iter().take(filas).enumerate() {
            let fin = linea.char_indices().nth(max_c).map(|(k, _)| k).unwrap_or(linea.len());
            font::draw_str(fb, self.x + 20, self.y + 68 + i * 18, &linea[..fin], *col);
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

        let max_c = (self.width.saturating_sub(48)) / 8;
        let mut y = panel_y + 14;
        for (linea, col) in self.lineas.iter() {
            if y + 16 > panel_y + self.height - 72 { break; }
            let fin = linea.char_indices().nth(max_c).map(|(k, _)| k).unwrap_or(linea.len());
            font::draw_str(fb, self.x + 24, y, &linea[..fin], *col);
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
    fn draw_vt(&self, fb: &Framebuffer, sesion: Option<&sesion::Sesion>) {
        let (x0, y0, w, h) = area_vt(self);
        fb.fill_rect(x0, y0, w, h, vt::BG_DEF);
        let Some(s) = sesion else {
            let texto = if self.id == 2 { "La terminal no esta abierta: pulsa Intro" } else if sesion::nano_path().is_none() {
                "nano no esta instalado. En la Terminal, con red: pkg deb-add bash nano" } else { "nano no esta abierto" };
            font::draw_str(fb, x0 + 8, y0 + 8, texto, 0xe0af68);
            return;
        };
        let v = &s.vt;
        for y in 0..v.filas.min(h / CEL_H) {
            for x in 0..v.cols.min(w / 8) {
                let c = v.celda(x, y);
                let (px, py) = (x0 + x * 8, y0 + y * CEL_H);
                if c.bg != vt::BG_DEF { fb.fill_rect(px, py, 8, CEL_H, c.bg); }
                if c.ch > b' ' && c.ch < 0x7F { font::draw_char(fb, px, py + 2, c.ch as char, c.fg); }
            }
        }
        if s.viva && v.cursor_visible && self.active && v.x < v.cols && v.y < v.filas {
            let c = v.celda(v.x, v.y);
            let (px, py) = (x0 + v.x * 8, y0 + v.y * CEL_H);
            fb.fill_rect(px, py, 8, CEL_H, vt::FG_DEF);
            if c.ch > b' ' && c.ch < 0x7F { font::draw_char(fb, px, py + 2, c.ch as char, vt::BG_DEF); }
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
        let disp_x = lcd_x + lcd_w - 16 - disp_text.len() * 8;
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

fn leer_texto(ruta: &str) -> String {
    portix_rt::fs::read_to_string(ruta).unwrap_or_default()
}

/// Entradas de un directorio (nombre, es_directorio), directorios primero.
fn listar(ruta: &str) -> Vec<(String, bool)> {
    let mut c = Vec::with_capacity(ruta.len() + 1);
    c.extend_from_slice(ruta.as_bytes());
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
        if let Ok(nombre) = core::str::from_utf8(&nb[..l]) {
            if !nombre.is_empty() && nombre != "." && nombre != ".." {
                v.push((String::from(nombre), buf[pos + 18] == 2));
            }
        }
        pos += rl;
    }
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

fn campo_kb(texto: &str, clave: &str) -> u64 {
    texto.lines().find(|l| l.starts_with(clave))
        .and_then(|l| l[clave.len()..].split_whitespace().next())
        .and_then(|x| x.parse().ok()).unwrap_or(0)
}

fn cstr(b: &[u8]) -> &str {
    let l = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    core::str::from_utf8(&b[..l]).unwrap_or("?")
}

impl Window {
    /// Vuelve a leer del sistema lo que muestra la ventana.
    pub(super) fn refrescar(&mut self) {
        match self.id {
            1 => self.refrescar_monitor(),
            5 => self.entradas = listar(&self.ruta),
            6 => {
                let t = leer_texto(&self.ruta);
                self.lineas = if t.is_empty() {
                    alloc::vec![(alloc::format!("No se pudo leer {}", self.ruta), 0xf7768e)]
                } else {
                    t.lines().map(|l| (String::from(l), 0xc0caf5)).collect()
                };
            }
            _ => {}
        }
    }

    fn refrescar_monitor(&mut self) {
        let mut v: Vec<(String, u32)> = Vec::new();
        match self.tab_idx {
            0 => {
                let mut u = portix_rt::syscall::UtsName { sysname: [0; 65], nodename: [0; 65], release: [0; 65], version: [0; 65], machine: [0; 65], domainname: [0; 65] };
                if portix_rt::uname(&mut u) == 0 {
                    v.push((alloc::format!("{} {} ({})", cstr(&u.sysname), cstr(&u.release), cstr(&u.machine)), 0x7aa2f7));
                    v.push((alloc::format!("Equipo: {}", cstr(&u.nodename)), 0xc0caf5));
                }
                let cpu = leer_texto("/proc/cpuinfo");
                let n = cpu.lines().filter(|l| l.starts_with("processor")).count();
                let modelo = cpu.lines().find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split(':').nth(1)).map(|x| x.trim()).unwrap_or("?");
                v.push((alloc::format!("CPU: {} x {}", n, modelo), 0x9ece6a));
                let up: f64 = leer_texto("/proc/uptime").split_whitespace().next()
                    .and_then(|x| x.parse().ok()).unwrap_or(0.0);
                let s = up as u64;
                v.push((alloc::format!("Encendido: {} h {} min {} s", s / 3600, (s / 60) % 60, s % 60), 0xbb9af7));
            }
            1 => {
                let m = leer_texto("/proc/meminfo");
                let total = campo_kb(&m, "MemTotal:");
                let libre = campo_kb(&m, "MemAvailable:").max(campo_kb(&m, "MemFree:"));
                let usada = total.saturating_sub(libre);
                self.pct_mem = if total > 0 { (usada * 100 / total) as usize } else { 0 };
                v.push((String::from("Leido de /proc/meminfo:"), 0x7aa2f7));
                v.push((alloc::format!("Total:  {} KiB ({} MiB)", total, total / 1024), 0xc0caf5));
                v.push((alloc::format!("Usada:  {} KiB ({} %)", usada, self.pct_mem), 0xe0af68));
                v.push((alloc::format!("Libre:  {} KiB", libre), 0x9ece6a));
            }
            2 => {
                v.push((String::from("  PID  EST  RSS(KiB)  NOMBRE"), 0x7aa2f7));
                let mut pids: Vec<u64> = listar("/proc").into_iter()
                    .filter(|(n, d)| *d && n.bytes().all(|b| b.is_ascii_digit()))
                    .filter_map(|(n, _)| n.parse().ok()).collect();
                pids.sort();
                for pid in pids {
                    let st = leer_texto(&alloc::format!("/proc/{}/status", pid));
                    if st.is_empty() { continue; }
                    let campo = |k: &str| st.lines().find(|l| l.starts_with(k)).map(|l| l[k.len()..].trim()).unwrap_or("");
                    let est = campo("State:").chars().next().unwrap_or('?');
                    v.push((alloc::format!("{:5}   {}   {:8}  {}", pid, est, campo_kb(&st, "VmRSS:"), campo("Name:")), 0xc0caf5));
                }
            }
            _ => {
                let d = leer_texto("/proc/net/dev");
                v.push((String::from("Leido de /proc/net/dev:"), 0x7aa2f7));
                for l in d.lines().skip(2) {
                    let mut it = l.split(':');
                    let (Some(nom), Some(resto)) = (it.next(), it.next()) else { continue };
                    let c: Vec<u64> = resto.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                    if c.len() >= 10 {
                        v.push((alloc::format!("{}: RX {} paquetes ({} B)", nom.trim(), c[1], c[0]), 0x9ece6a));
                        v.push((alloc::format!("{}  TX {} paquetes ({} B)", " ".repeat(nom.trim().len()), c[9], c[8]), 0xe0af68));
                    }
                }
                let tcp = leer_texto("/proc/net/tcp").lines().skip(1).filter(|l| !l.trim().is_empty()).count();
                v.push((alloc::format!("Conexiones TCP (/proc/net/tcp): {}", tcp), 0xc0caf5));
            }
        }
        self.lineas = v;
    }
}
