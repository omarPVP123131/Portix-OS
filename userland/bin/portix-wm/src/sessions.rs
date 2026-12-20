//! Las sesiones en pty de la Terminal, el Editor de texto y la recuperación, y su rejilla.
//!
//! Separado de `main.rs` sin cambios en el código (T-268).

use super::*;

// ── Terminal y Editor de texto: programas reales en un pty (T-111 L2) ──────────
/// Alto de una celda de la rejilla en píxeles: [T-227] la altura de línea de DejaVu Sans Mono a
/// 13,3 px (ascendente 12,3 + descendente 3,1), redondeada.
pub const CEL_H: usize = 16;
/// Del borde de arriba de la celda al `y` de `font::draw_char`: la línea base queda a 12 px.
pub const CEL_TEXT_Y: usize = 4;

/// La Terminal (bash) y el Editor de texto (nano): cada uno en su pty (pty_session.rs, vt.rs).
pub(super) struct Sessions {
    pub(super) terminal: Option<pty_session::PtySession>,
    pub(super) editor: Option<pty_session::PtySession>,
    /// [T-111 L3] /bin/recuperacion (consola o asistente de instalación).
    pub(super) recovery: Option<pty_session::PtySession>,
    /// Entorno del gestor, que heredan bash y nano.
    pub(super) envp: *const *const u8,
}

impl Sessions {
    /// Abre bash en la Terminal si no hay uno vivo.
    pub(super) fn open_terminal(&mut self, win: &Window) {
        if self.terminal.as_ref().map(|s| s.alive).unwrap_or(false) { return; }
        if let Some(mut old) = self.terminal.take() { old.terminate(); }
        let (rows, cols) = grid_size(win);
        let (path, arg, name, fallback) = pty_session::terminal_program();  // [T-248] /bin/sh sin bash
        match pty_session::PtySession::spawn("WM-PTY", name, &[path, arg][..if fallback { 1 } else { 2 }], self.envp, rows, cols) {
            Ok(mut s) => { if fallback { pty_session::announce_without_bash(&mut s); } self.terminal = Some(s) }
            Err(e) => println!("[WM-PTY] no se pudo abrir {}: {}", name, e),
        }
    }

    /// Abre nano en el Editor de texto, con `path` si se da. Con un nano abierto no lanza otro.
    pub(super) fn open_editor(&mut self, win: &Window, path: Option<&str>) {
        if self.editor.as_ref().map(|s| s.alive).unwrap_or(false) {
            println!("[WM-EDITOR] ya hay un nano abierto: se muestra ese");
            return;
        }
        if let Some(mut old) = self.editor.take() { old.terminate(); }
        let (rows, cols) = grid_size(win);
        let Some(nano) = pty_session::nano_path() else { return println!("[WM-EDITOR] nano no esta instalado: {}", pty_session::INSTALL_BASE) };
        let args: [&[u8]; 2] = [nano, path.map(|r| r.as_bytes()).unwrap_or(b"")];
        let n = if path.is_some() { 2 } else { 1 };
        match pty_session::PtySession::spawn("WM-EDITOR", "nano", &args[..n], self.envp, rows, cols) {
            Ok(s) => self.editor = Some(s),
            Err(e) => println!("[WM-EDITOR] no se pudo abrir nano: {}", e),
        }
    }

    /// Abre /bin/recuperacion en su ventana: la consola o, con `instalar`, el asistente. Con una
    /// abierta no lanza otra (la instalación en marcha no se corta).
    pub(super) fn open_recovery(&mut self, win: &Window, install: bool) {
        if let Some(s) = self.recovery.as_mut().filter(|s| s.alive) {
            println!("[WM-RECUPERACION] ya hay una abierta: se muestra esa");
            if install { s.notice("Ya hay una consola de recuperacion abierta: escribe instalar en ella."); }
            return;
        }
        if let Some(mut old) = self.recovery.take() { old.terminate(); }
        let (rows, cols) = grid_size(win);
        let args: [&[u8]; 2] = [b"/bin/recuperacion\0", b"instalar"];
        let n = if install { 2 } else { 1 };
        let name = if install { "asistente de instalacion" } else { "consola de recuperacion" };
        match pty_session::PtySession::spawn("WM-RECUPERACION", name, &args[..n], self.envp, rows, cols) {
            Ok(s) => self.recovery = Some(s),
            Err(e) => println!("[WM-RECUPERACION] no se pudo abrir: {}", e),
        }
    }

    pub(super) fn for_window(&self, id: usize) -> Option<&pty_session::PtySession> {
        match id { 2 => self.terminal.as_ref(), 7 => self.editor.as_ref(), 8 => self.recovery.as_ref(), _ => None }
    }
}


/// Filas y columnas de la rejilla que caben en el área de cliente de una ventana.
pub(super) fn grid_size(win: &Window) -> (usize, usize) {
    let (x0, y0, w, h) = area_vt(win);
    let _ = (x0, y0);
    ((h / CEL_H).max(2), (w / font::cell_w()).max(10))
}

/// Área de la rejilla dentro de la ventana: bajo la barra de título, con 6 px de margen.
pub(super) fn area_vt(win: &Window) -> (usize, usize, usize, usize) {
    (win.x + 6, win.y + 32, win.width.saturating_sub(12), win.height.saturating_sub(38))
}
