// kernel/src/ui/window/input.rs — Teclado y ratón del escritorio

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::arch::hardware::HardwareInfo;
use crate::drivers::input::keyboard::Key;
use crate::time::pit;
use super::render::{calc_tecla, filas_editor, filas_explorador, lugares, CALC_TECLAS};
use super::types::*;

/// Directorios cuyos ficheros se ejecutan (en la terminal real) en vez de abrirse.
const DIRS_PROGRAMAS: [&str; 6] = ["/bin", "/usr/bin", "/sbin", "/usr/sbin", "/usr/local/bin", "/portix/bin"];
/// Lo que el Editor acepta abrir (todo el fichero vive en memoria).
const EDITOR_MAX_BYTES: u64 = 512 * 1024;

fn unir(dir: &str, nombre: &str) -> String {
    if dir == "/" { format!("/{}", nombre) } else { format!("{}/{}", dir, nombre) }
}

fn byte_de_col(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map(|(i, _)| i).unwrap_or(s.len())
}

impl WindowManager {
    // ── Teclado ───────────────────────────────────────────────────────────

    pub fn handle_key_char(&mut self, ch: u8) -> bool {
        let Some(idx) = self.enfocada() else { return false };
        match self.windows[idx].kind {
            WindowKind::Terminal => {
                if (32..=126).contains(&ch) {
                    self.term_input.push(ch as char);
                    return true;
                }
            }
            WindowKind::Calculator => return self.calc_tecla(ch),
            WindowKind::Editor => {
                if ch == 0x13 { // Ctrl+S
                    self.editor_save_file();
                    return true;
                }
                if (32..=126).contains(&ch) {
                    self.editor_insertar(ch as char);
                    return true;
                }
            }
            WindowKind::SystemMonitor => {
                if (b'1'..=b'4').contains(&ch) {
                    self.monitor_tab = (ch - b'1') as usize;
                    return true;
                }
            }
            WindowKind::Explorer | WindowKind::Help => {}
        }
        false
    }

    pub fn handle_backspace(&mut self) -> bool {
        let Some(idx) = self.enfocada() else { return false };
        match self.windows[idx].kind {
            WindowKind::Terminal => self.term_input.pop().is_some(),
            WindowKind::Calculator => {
                self.calc_display.pop();
                if self.calc_display.is_empty() || self.calc_display == "-" {
                    self.calc_display = String::from("0");
                }
                true
            }
            WindowKind::Editor => { self.editor_borrar(); true }
            WindowKind::Explorer => { self.explorer_subir(); true }
            _ => false,
        }
    }

    pub fn handle_enter(&mut self, hw: &HardwareInfo) -> bool {
        let Some(idx) = self.enfocada() else { return false };
        match self.windows[idx].kind {
            WindowKind::Terminal => {
                let cmd = String::from(self.term_input.trim());
                self.term_input.clear();
                if !cmd.is_empty() {
                    self.term_history.push(cmd.clone());
                    self.term_hist_idx = self.term_history.len();
                }
                self.execute_term_command(&cmd, hw);
                true
            }
            WindowKind::Calculator => self.calc_tecla(b'='),
            WindowKind::Editor => {
                let row = self.editor_cursor_row.min(self.editor_lines.len() - 1);
                let b = byte_de_col(&self.editor_lines[row], self.editor_cursor_col);
                let resto = self.editor_lines[row].split_off(b);
                self.editor_lines.insert(row + 1, resto);
                self.editor_cursor_row = row + 1;
                self.editor_cursor_col = 0;
                self.editor_tocado();
                true
            }
            WindowKind::Explorer => { self.explorer_open_selected(); true }
            _ => false,
        }
    }

    /// Tab: en el editor inserta cuatro espacios; fuera, cambia de ventana.
    pub fn handle_tab(&mut self) -> bool {
        if let Some(idx) = self.enfocada() {
            if self.windows[idx].kind == WindowKind::Editor {
                for _ in 0..4 { self.editor_insertar(' '); }
                return true;
            }
        }
        self.cycle_focus();
        true
    }

    pub fn handle_key_special(&mut self, key: Key) -> bool {
        if key == Key::Escape {
            if self.start_menu_open { self.start_menu_open = false; return true; }
            return false;
        }
        let Some(idx) = self.enfocada() else { return false };
        match self.windows[idx].kind {
            WindowKind::Terminal => match key {
                Key::Up if self.term_hist_idx > 0 => {
                    self.term_hist_idx -= 1;
                    self.term_input = self.term_history[self.term_hist_idx].clone();
                    true
                }
                Key::Down if self.term_hist_idx < self.term_history.len() => {
                    self.term_hist_idx += 1;
                    self.term_input = self.term_history.get(self.term_hist_idx).cloned().unwrap_or_default();
                    true
                }
                _ => false,
            },
            WindowKind::Explorer => match key {
                Key::Up if self.explorer_selected > 0 => { self.explorer_selected -= 1; self.explorer_visible(); true }
                Key::Down if self.explorer_selected + 1 < self.explorer_items.len() => {
                    self.explorer_selected += 1; self.explorer_visible(); true
                }
                _ => false,
            },
            WindowKind::Editor => {
                let n = self.editor_lines.len();
                let largo = |wm: &Self, r: usize| wm.editor_lines[r].chars().count();
                match key {
                    Key::Up if self.editor_cursor_row > 0 => self.editor_cursor_row -= 1,
                    Key::Down if self.editor_cursor_row + 1 < n => self.editor_cursor_row += 1,
                    Key::Left => {
                        if self.editor_cursor_col > 0 { self.editor_cursor_col -= 1; }
                        else if self.editor_cursor_row > 0 {
                            self.editor_cursor_row -= 1;
                            self.editor_cursor_col = largo(self, self.editor_cursor_row);
                        }
                    }
                    Key::Right => {
                        if self.editor_cursor_col < largo(self, self.editor_cursor_row) { self.editor_cursor_col += 1; }
                        else if self.editor_cursor_row + 1 < n { self.editor_cursor_row += 1; self.editor_cursor_col = 0; }
                    }
                    _ => return false,
                }
                self.editor_cursor_col = self.editor_cursor_col.min(largo(self, self.editor_cursor_row));
                self.editor_visible();
                true
            }
            WindowKind::SystemMonitor => match key {
                Key::Left if self.monitor_tab > 0 => { self.monitor_tab -= 1; true }
                Key::Right if self.monitor_tab < 3 => { self.monitor_tab += 1; true }
                _ => false,
            },
            _ => false,
        }
    }

    pub fn handle_scroll(&mut self, delta: i32) -> bool {
        let Some(idx) = self.enfocada() else { return false };
        match self.windows[idx].kind {
            WindowKind::Explorer => {
                let filas = filas_explorador(self.windows[idx].h - 36);
                let max = self.explorer_items.len().saturating_sub(filas);
                self.explorer_scroll = if delta > 0 { self.explorer_scroll.saturating_sub(3) }
                    else { (self.explorer_scroll + 3).min(max) };
                true
            }
            WindowKind::Editor => {
                let filas = filas_editor(self.windows[idx].h - 36);
                let max = self.editor_lines.len().saturating_sub(filas);
                self.editor_scroll = if delta > 0 { self.editor_scroll.saturating_sub(3) }
                    else { (self.editor_scroll + 3).min(max) };
                true
            }
            _ => false,
        }
    }

    // ── Ratón ─────────────────────────────────────────────────────────────

    /// Sin menú contextual: el escritorio tiene un único menú (Portix).
    pub fn handle_right_click(&mut self, _mx: i32, _my: i32) -> bool { false }

    pub fn handle_mouse_down(&mut self, mx: i32, my: i32, hw: &HardwareInfo) -> bool {
        // 1. Menú abierto: una entrada, o cerrarlo y seguir con el clic.
        if self.start_menu_open {
            let (x, y, alto) = self.rect_menu();
            if mx >= x && mx < x + MENU_W && my >= y && my < y + alto {
                let mut iy = y + 4;
                for e in MENU.iter() {
                    let h = if e.is_some() { MENU_ITEM_H } else { MENU_SEP_H };
                    if my >= iy && my < iy + h {
                        if let Some((_, accion)) = e {
                            let energia = matches!(accion, Accion::Reiniciar | Accion::Apagar);
                            self.ejecutar_accion(*accion);
                            // Reiniciar/Apagar: el menú sigue abierto para el segundo clic.
                            if !energia { self.start_menu_open = false; }
                        }
                        return true;
                    }
                    iy += h;
                }
                return true;
            }
            self.start_menu_open = false;
            self.confirmar_energia = None;
            if (my < BARRA_SUP || my >= BARRA_INF_Y) && mx >= 6 && mx <= 90 {
                return true; // el mismo botón lo cierra
            }
        }

        // 2. Barra superior.
        if my < BARRA_SUP {
            if mx >= 6 && mx <= 90 {
                self.start_menu_open = true;
                self.menu_abajo = false;
            } else if mx > ANCHO / 2 + 140 {
                // Estado de red y teclado: el detalle está en Monitor > Red.
                self.monitor_tab = 3;
                self.restore_window(V_MONITOR);
            }
            return true;
        }

        // 3. Barra inferior: menú y ventanas abiertas.
        if my >= BARRA_INF_Y {
            if mx >= 6 && mx <= 90 {
                self.start_menu_open = true;
                self.menu_abajo = true;
                return true;
            }
            if mx >= 100 {
                let pos = ((mx - 100) / 160) as usize;
                if let Some(&idx) = self.ventanas_en_barra().get(pos) {
                    if (mx - 100) % 160 < 152 {
                        let w = &self.windows[idx];
                        if w.is_focused && !w.is_minimized { self.minimize_window(idx); }
                        else { self.restore_window(idx); }
                    }
                }
            }
            return true;
        }

        // 4. Ventanas, de delante hacia atrás.
        for &w_idx in self.z_order.iter().rev() {
            let w = &self.windows[w_idx];
            if !w.visible || w.is_minimized { continue; }
            let (wx, wy, ww, wh) = (w.x, w.y, w.w as i32, w.h as i32);
            if mx < wx || mx > wx + ww || my < wy || my > wy + wh { continue; }
            self.bring_to_front(w_idx);
            if mx >= wx + ww - 14 && my >= wy + wh - 14 {
                self.resizing_window = Some(w_idx);
                self.resize_ox = mx;
                self.resize_oy = my;
                self.resize_initial_w = self.windows[w_idx].w;
                self.resize_initial_h = self.windows[w_idx].h;
                return true;
            }
            if my <= wy + 26 {
                let close_x = wx + ww - 24;
                let max_x = close_x - 22;
                let min_x = max_x - 22;
                if mx >= close_x && mx < close_x + 20 { self.close_window(w_idx); }
                else if mx >= max_x && mx < max_x + 20 { self.toggle_maximize(w_idx); }
                else if mx >= min_x && mx < min_x + 20 { self.minimize_window(w_idx); }
                else if mx < min_x {
                    if self.windows[w_idx].is_maximized { self.toggle_maximize(w_idx); }
                    self.dragging_window = Some(w_idx);
                    self.drag_ox = mx - self.windows[w_idx].x;
                    self.drag_oy = my - self.windows[w_idx].y;
                }
                return true;
            }
            let (cx, cy, cw, ch) = (wx + 6, wy + 30, ww - 12, wh - 36);
            match self.windows[w_idx].kind {
                WindowKind::Calculator => { self.handle_calc_click(mx, my, cx, cy, cw, ch); }
                WindowKind::SystemMonitor => { self.handle_monitor_click(mx, my, cx, cy); }
                WindowKind::Explorer => { self.handle_explorer_click(mx, my, cx, cy, cw); }
                WindowKind::Editor => { self.handle_editor_click(mx, my, cx, cy, ch); }
                WindowKind::Terminal | WindowKind::Help => {}
            }
            let _ = hw;
            return true;
        }

        // 5. Iconos del escritorio (un clic abre; el segundo de un doble clic no relanza).
        for i in 0..self.icons.len() {
            let ic = self.icons[i];
            if mx >= ic.x && mx < ic.x + ICONO_W && my >= ic.y && my < ic.y + ICONO_H {
                let ahora = pit::ticks();
                if let Some((j, t)) = self.ultimo_icono {
                    if j == i && ahora.wrapping_sub(t) < 40 { return true; }
                }
                self.ultimo_icono = Some((i, ahora));
                self.ejecutar_accion(ic.accion);
                return true;
            }
        }
        false
    }

    pub fn handle_mouse_move(&mut self, mx: i32, my: i32) -> bool {
        if let Some(idx) = self.dragging_window {
            let w = &mut self.windows[idx];
            w.x = (mx - self.drag_ox).clamp(-(w.w as i32) + 80, ANCHO - 80);
            w.y = (my - self.drag_oy).clamp(BARRA_SUP, BARRA_INF_Y - 30);
            return true;
        }
        if let Some(idx) = self.resizing_window {
            let w = &mut self.windows[idx];
            w.w = (self.resize_initial_w as i32 + mx - self.resize_ox).clamp(260, ANCHO) as usize;
            w.h = (self.resize_initial_h as i32 + my - self.resize_oy).clamp(180, BARRA_INF_Y - BARRA_SUP) as usize;
            return true;
        }
        false
    }

    pub fn handle_mouse_up(&mut self) -> bool {
        let habia = self.dragging_window.is_some() || self.resizing_window.is_some();
        self.dragging_window = None;
        self.resizing_window = None;
        habia
    }

    // ── Calculadora ───────────────────────────────────────────────────────

    pub(crate) fn calc_tecla(&mut self, ch: u8) -> bool {
        match ch {
            b'0'..=b'9' => {
                if self.calc_clear_on_next || self.calc_display == "0" {
                    self.calc_display = String::from(ch as char);
                    self.calc_clear_on_next = false;
                } else if self.calc_display.len() < 15 {
                    self.calc_display.push(ch as char);
                }
            }
            b'+' | b'-' | b'*' | b'/' => {
                if self.calc_op.is_some() && !self.calc_clear_on_next { self.calc_igual(); }
                self.calc_operand = self.calc_display.parse::<i64>().unwrap_or(0);
                self.calc_op = Some(ch as char);
                self.calc_clear_on_next = true;
            }
            b'=' => self.calc_igual(),
            b'c' | b'C' => {
                self.calc_display = String::from("0");
                self.calc_operand = 0;
                self.calc_op = None;
                self.calc_clear_on_next = false;
            }
            _ => return false,
        }
        true
    }

    fn calc_igual(&mut self) {
        let Some(op) = self.calc_op else { return };
        let b = self.calc_display.parse::<i64>().unwrap_or(0);
        let a = self.calc_operand;
        self.calc_display = match op {
            '+' => format!("{}", a.saturating_add(b)),
            '-' => format!("{}", a.saturating_sub(b)),
            '*' => format!("{}", a.saturating_mul(b)),
            '/' if b == 0 => String::from("Error: division por 0"),
            '/' => format!("{}", a / b),
            _ => format!("{}", a),
        };
        self.calc_op = None;
        self.calc_clear_on_next = true;
    }

    pub(crate) fn handle_calc_click(&mut self, mx: i32, my: i32, cx: i32, cy: i32, cw: i32, ch: i32) -> bool {
        let (kw, kh) = calc_tecla(cw as usize, ch as usize);
        for (r, fila) in CALC_TECLAS.iter().enumerate() {
            for (k, t) in fila.iter().enumerate() {
                let kx = cx + 4 + k as i32 * (kw + 6);
                let ky = cy + 44 + r as i32 * (kh + 6);
                if mx >= kx && mx < kx + kw && my >= ky && my < ky + kh {
                    return self.calc_tecla(t.as_bytes()[0]);
                }
            }
        }
        false
    }

    // ── Monitor ───────────────────────────────────────────────────────────

    pub(crate) fn handle_monitor_click(&mut self, mx: i32, my: i32, cx: i32, cy: i32) -> bool {
        if my >= cy && my < cy + 22 && mx >= cx {
            let t = ((mx - cx) / 112) as usize;
            if t < 4 && (mx - cx) % 112 < 106 { self.monitor_tab = t; return true; }
        }
        false
    }

    // ── Archivos ──────────────────────────────────────────────────────────

    pub(crate) fn handle_explorer_click(&mut self, mx: i32, my: i32, cx: i32, cy: i32, cw: i32) -> bool {
        if my >= cy && my < cy + 22 {
            if mx >= cx && mx < cx + 64 { self.explorer_atras(); return true; }
            if mx >= cx + 70 && mx < cx + 134 { self.explorer_subir(); return true; }
            return false;
        }
        let ly = cy + 30;
        if mx >= cx && mx < cx + 150 {
            for (i, (ruta, _)) in lugares().iter().enumerate() {
                let sy = ly + 6 + i as i32 * 24 - 3;
                if my >= sy && my < sy + 20 { self.explorer_navigate(ruta); return true; }
            }
            return false;
        }
        if mx >= cx + 158 && mx < cx + cw && my >= ly + 18 {
            let i = ((my - (ly + 18)) / 20) as usize + self.explorer_scroll;
            if i < self.explorer_items.len() {
                let ahora = pit::ticks();
                let segundo = i == self.explorer_selected && ahora.wrapping_sub(self.explorer_ultimo_clic) < 60;
                self.explorer_selected = i;
                self.explorer_ultimo_clic = ahora;
                if segundo { self.explorer_open_selected(); }
                return true;
            }
        }
        false
    }

    pub fn explorer_navigate(&mut self, new_path: &str) {
        self.explorer_path = String::from(new_path);
        self.explorer_items = list_vfs_dir(new_path);
        self.explorer_selected = 0;
        self.explorer_scroll = 0;
        self.explorer_status.clear();
        if self.explorer_history.last().map(|s| s.as_str()) != Some(new_path) {
            self.explorer_history.push(String::from(new_path));
        }
    }

    fn explorer_atras(&mut self) {
        if self.explorer_history.len() > 1 {
            self.explorer_history.pop();
            let previa = self.explorer_history.last().cloned().unwrap_or_else(|| String::from("/"));
            self.explorer_history.pop();
            self.explorer_navigate(&previa);
        }
    }

    fn explorer_subir(&mut self) {
        if self.explorer_path == "/" { return; }
        let padre = match self.explorer_path.rfind('/') {
            Some(0) | None => String::from("/"),
            Some(p) => String::from(&self.explorer_path[..p]),
        };
        self.explorer_navigate(&padre);
    }

    fn explorer_visible(&mut self) {
        let filas = filas_explorador(self.windows[V_ARCHIVOS].h - 36);
        if self.explorer_selected < self.explorer_scroll { self.explorer_scroll = self.explorer_selected; }
        if self.explorer_selected >= self.explorer_scroll + filas { self.explorer_scroll = self.explorer_selected + 1 - filas; }
    }

    pub fn explorer_open_selected(&mut self) {
        let Some(item) = self.explorer_items.get(self.explorer_selected).cloned() else { return };
        let ruta = unir(&self.explorer_path, &item.name);
        if item.is_dir {
            self.explorer_navigate(&ruta);
            return;
        }
        if DIRS_PROGRAMAS.iter().any(|d| self.explorer_path == *d) {
            // Programas: se ejecutan en la terminal real a pantalla completa.
            let mut lineas = Vec::new();
            self.solicitar_ejecucion(&ruta, &mut lineas);
            self.explorer_status = if self.pending_exec.is_some() {
                format!("Ejecutando {} en la terminal", item.name)
            } else {
                lineas.pop().unwrap_or_default()
            };
            return;
        }
        if item.size > EDITOR_MAX_BYTES {
            self.explorer_status = format!("{} es demasiado grande para el Editor ({}).", item.name, format_bytes(item.size));
            return;
        }
        if self.editor_load_file(&ruta) {
            self.restore_window(V_EDITOR);
        } else {
            self.explorer_status = format!("{}: {}", item.name, self.editor_status);
        }
    }

    // ── Editor ────────────────────────────────────────────────────────────

    pub(crate) fn handle_editor_click(&mut self, mx: i32, my: i32, cx: i32, cy: i32, ch: i32) -> bool {
        if my >= cy && my < cy + 22 {
            if mx >= cx && mx < cx + 80 { self.editor_save_file(); return true; }
            if mx >= cx + 86 && mx < cx + 150 { self.editor_nuevo(); return true; }
            return false;
        }
        let ty = cy + 28;
        if my >= ty + 4 && my < cy + ch - 20 {
            let fila = ((my - ty - 4) / 16) as usize + self.editor_scroll;
            self.editor_cursor_row = fila.min(self.editor_lines.len() - 1);
            let col = ((mx - (cx + 46)).max(0) / CAR_W) as usize;
            self.editor_cursor_col = col.min(self.editor_lines[self.editor_cursor_row].chars().count());
            return true;
        }
        false
    }

    fn editor_tocado(&mut self) {
        if !self.editor_modified {
            self.editor_modified = true;
            self.editor_status = String::from("Sin guardar. Ctrl+S guarda.");
        }
        self.editor_visible();
    }

    fn editor_visible(&mut self) {
        let filas = filas_editor(self.windows[V_EDITOR].h - 36);
        if self.editor_cursor_row < self.editor_scroll { self.editor_scroll = self.editor_cursor_row; }
        if self.editor_cursor_row >= self.editor_scroll + filas { self.editor_scroll = self.editor_cursor_row + 1 - filas; }
    }

    fn editor_insertar(&mut self, c: char) {
        let row = self.editor_cursor_row.min(self.editor_lines.len() - 1);
        let b = byte_de_col(&self.editor_lines[row], self.editor_cursor_col);
        self.editor_lines[row].insert(b, c);
        self.editor_cursor_col += 1;
        self.editor_tocado();
    }

    fn editor_borrar(&mut self) {
        let row = self.editor_cursor_row.min(self.editor_lines.len() - 1);
        if self.editor_cursor_col > 0 {
            let b = byte_de_col(&self.editor_lines[row], self.editor_cursor_col - 1);
            self.editor_lines[row].remove(b);
            self.editor_cursor_col -= 1;
        } else if row > 0 {
            let linea = self.editor_lines.remove(row);
            self.editor_cursor_row = row - 1;
            self.editor_cursor_col = self.editor_lines[row - 1].chars().count();
            self.editor_lines[row - 1].push_str(&linea);
        } else {
            return;
        }
        self.editor_tocado();
    }

    pub fn editor_nuevo(&mut self) {
        self.editor_lines = alloc::vec![String::new()];
        self.editor_path = String::from("/home/user/nota.txt");
        self.editor_modified = false;
        self.editor_cursor_row = 0;
        self.editor_cursor_col = 0;
        self.editor_scroll = 0;
        self.editor_status = String::from("Fichero nuevo. Ctrl+S guarda.");
    }

    /// Carga `path` en el Editor. Devuelve false (y el motivo en el estado) si
    /// no existe o no es texto.
    pub fn editor_load_file(&mut self, path: &str) -> bool {
        let Some(bytes) = crate::elf::read_binary_file(path) else {
            self.editor_status = String::from("no se pudo leer");
            return false;
        };
        if bytes.contains(&0) {
            self.editor_status = String::from("no es un fichero de texto");
            return false;
        }
        let texto = String::from_utf8_lossy(&bytes);
        self.editor_lines = texto.lines().map(String::from).collect();
        if self.editor_lines.is_empty() { self.editor_lines.push(String::new()); }
        self.editor_path = String::from(path);
        self.editor_modified = false;
        self.editor_cursor_row = 0;
        self.editor_cursor_col = 0;
        self.editor_scroll = 0;
        self.editor_status = format!("{} lineas", self.editor_lines.len());
        true
    }

    pub fn editor_save_file(&mut self) {
        let mut data = Vec::new();
        for line in &self.editor_lines {
            data.extend_from_slice(line.as_bytes());
            data.push(b'\n');
        }
        if self.editor_lines.len() == 1 && self.editor_lines[0].is_empty() { data.clear(); }
        if write_vfs_file(&self.editor_path, &data) {
            self.editor_modified = false;
            self.editor_status = format!("Guardado ({} bytes)", data.len());
        } else {
            self.editor_status = String::from("No se pudo guardar (sin raiz o sin permiso)");
        }
    }
}
