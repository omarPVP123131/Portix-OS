//! Las sesiones en pty de la Terminal, el Editor de texto y la recuperación, y su rejilla.
//!
//! Separado de `main.rs` sin cambios en el código (T-268).

use super::*;

// ── Terminal y Editor de texto: programas reales en un pty (T-111 L2) ──────────
/// Alto de una celda de la rejilla en píxeles (fuente de 8x8 y 4 px de interlineado).
pub const CEL_H: usize = 12;

/// La Terminal (bash) y el Editor de texto (nano): cada uno en su pty (sesion.rs, vt.rs).
pub(super) struct Sesiones {
    pub(super) terminal: Option<sesion::Sesion>,
    pub(super) editor: Option<sesion::Sesion>,
    /// [T-111 L3] /bin/recuperacion (consola o asistente de instalación).
    pub(super) recuperacion: Option<sesion::Sesion>,
    /// Entorno del gestor, que heredan bash y nano.
    pub(super) envp: *const *const u8,
}

impl Sesiones {
    /// Abre bash en la Terminal si no hay uno vivo.
    pub(super) fn abrir_terminal(&mut self, win: &Window) {
        if self.terminal.as_ref().map(|s| s.viva).unwrap_or(false) { return; }
        if let Some(mut viejo) = self.terminal.take() { viejo.terminar(); }
        let (filas, cols) = rejilla(win);
        let (path, arg, name, fallback) = sesion::terminal_program();  // [T-248] /bin/sh sin bash
        match sesion::Sesion::lanzar("WM-PTY", name, &[path, arg][..if fallback { 1 } else { 2 }], self.envp, filas, cols) {
            Ok(mut s) => { if fallback { sesion::announce_without_bash(&mut s); } self.terminal = Some(s) }
            Err(e) => println!("[WM-PTY] no se pudo abrir {}: {}", name, e),
        }
    }

    /// Abre nano en el Editor de texto, con `ruta` si se da. Con un nano abierto no lanza otro.
    pub(super) fn abrir_editor(&mut self, win: &Window, ruta: Option<&str>) {
        if self.editor.as_ref().map(|s| s.viva).unwrap_or(false) {
            println!("[WM-EDITOR] ya hay un nano abierto: se muestra ese");
            return;
        }
        if let Some(mut viejo) = self.editor.take() { viejo.terminar(); }
        let (filas, cols) = rejilla(win);
        let Some(nano) = sesion::nano_path() else { return println!("[WM-EDITOR] nano no esta instalado: {}", sesion::INSTALL_BASE) };
        let args: [&[u8]; 2] = [nano, ruta.map(|r| r.as_bytes()).unwrap_or(b"")];
        let n = if ruta.is_some() { 2 } else { 1 };
        match sesion::Sesion::lanzar("WM-EDITOR", "nano", &args[..n], self.envp, filas, cols) {
            Ok(s) => self.editor = Some(s),
            Err(e) => println!("[WM-EDITOR] no se pudo abrir nano: {}", e),
        }
    }

    /// Abre /bin/recuperacion en su ventana: la consola o, con `instalar`, el asistente. Con una
    /// abierta no lanza otra (la instalación en marcha no se corta).
    pub(super) fn abrir_recuperacion(&mut self, win: &Window, instalar: bool) {
        if let Some(s) = self.recuperacion.as_mut().filter(|s| s.viva) {
            println!("[WM-RECUPERACION] ya hay una abierta: se muestra esa");
            if instalar { s.aviso("Ya hay una consola de recuperacion abierta: escribe instalar en ella."); }
            return;
        }
        if let Some(mut viejo) = self.recuperacion.take() { viejo.terminar(); }
        let (filas, cols) = rejilla(win);
        let args: [&[u8]; 2] = [b"/bin/recuperacion\0", b"instalar"];
        let n = if instalar { 2 } else { 1 };
        let nombre = if instalar { "asistente de instalacion" } else { "consola de recuperacion" };
        match sesion::Sesion::lanzar("WM-RECUPERACION", nombre, &args[..n], self.envp, filas, cols) {
            Ok(s) => self.recuperacion = Some(s),
            Err(e) => println!("[WM-RECUPERACION] no se pudo abrir: {}", e),
        }
    }

    pub(super) fn de_ventana(&self, id: usize) -> Option<&sesion::Sesion> {
        match id { 2 => self.terminal.as_ref(), 7 => self.editor.as_ref(), 8 => self.recuperacion.as_ref(), _ => None }
    }
}


/// Filas y columnas de la rejilla que caben en el área de cliente de una ventana.
pub(super) fn rejilla(win: &Window) -> (usize, usize) {
    let (x0, y0, w, h) = area_vt(win);
    let _ = (x0, y0);
    ((h / CEL_H).max(2), (w / 8).max(10))
}

/// Área de la rejilla dentro de la ventana: bajo la barra de título, con 6 px de margen.
pub(super) fn area_vt(win: &Window) -> (usize, usize, usize, usize) {
    (win.x + 6, win.y + 32, win.width.saturating_sub(12), win.height.saturating_sub(38))
}
