// kernel/src/ui/window/types.rs — Escritorio de Portix: tipos, estado y ayudas de dibujo

#![allow(dead_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::graphics::driver::framebuffer::{Color, Console};

// ── Helpers de Dibujo Seguro ──────────────────────────────────────────────────

#[inline]
pub(crate) fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r, g, b)
}

#[inline]
pub(crate) fn draw_box(c: &mut Console, x: i32, y: i32, w: usize, h: usize, color: Color) {
    if x >= 0 && y >= 0 {
        c.fill_rect(x as usize, y as usize, w, h, color);
    }
}

#[inline]
pub(crate) fn draw_rounded(c: &mut Console, x: i32, y: i32, w: usize, h: usize, r: usize, color: Color) {
    if x >= 0 && y >= 0 {
        c.fill_rounded(x as usize, y as usize, w, h, r, color);
    }
}

#[inline]
pub(crate) fn draw_outline(c: &mut Console, x: i32, y: i32, w: usize, h: usize, t: usize, color: Color) {
    if x >= 0 && y >= 0 {
        c.draw_rect(x as usize, y as usize, w, h, t, color);
    }
}

#[inline]
pub(crate) fn draw_text(c: &mut Console, text: &str, x: i32, y: i32, color: Color) {
    if x >= 0 && y >= 0 {
        // Sin caja de fondo: el texto se ve igual sobre botones y paneles.
        c.write_at_transparente(text, x as usize, y as usize, color);
    }
}

/// Recorta `s` a `n` caracteres (la fuente es de ancho fijo: 9 px por carácter).
pub(crate) fn recortar(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

#[inline]
pub(crate) fn draw_h_line(c: &mut Console, x: i32, y: i32, len: usize, color: Color) {
    if x >= 0 && y >= 0 {
        c.hline(x as usize, y as usize, len, color);
    }
}

#[inline]
pub(crate) fn draw_v_line(c: &mut Console, x: i32, y: i32, len: usize, color: Color) {
    if x >= 0 && y >= 0 {
        c.vline(x as usize, y as usize, len, color);
    }
}

pub(crate) fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{}.{} MB", bytes / (1024 * 1024), (bytes % (1024 * 1024)) * 10 / (1024 * 1024))
    }
}

// ── Operaciones Reales sobre el Sistema de Archivos VFS / FAT32 ────────────────

#[derive(Clone)]
pub struct ExplorerItem {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

pub fn list_vfs_dir(path: &str) -> Vec<ExplorerItem> {
    let mut items = Vec::new();
    let clean = path.trim();

    // [CICLO 51 / L3] el explorador lista por el contrato SistemaDeFicheros
    // (raiz ext2, ramfs).
    if crate::drivers::storage::vfs::es_ruta_fs(clean) {
        if let Ok(lista) = crate::drivers::storage::vfs::listar_fs_tam(clean) {
            for (name, is_dir, size) in lista {
                if name == "." || name == ".." { continue; }
                items.push(ExplorerItem { name, is_dir, size });
            }
        }
        // Carpetas primero y después por nombre, como cualquier gestor de archivos.
        items.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
        return items;
    }

    // [T-001] Sin raiz montada el explorador muestra el arbol vacio: antes
    // consultaba la FAT y, si no, inventaba un listado fijo de /bin.
    crate::syscall::sin_raiz(clean);

    items
}

pub fn read_vfs_file(path: &str) -> Option<String> {
    let clean = path.trim();
    if crate::drivers::storage::procfs::is_procfs_path(clean) {
        if let Some((ft, is_dir)) = crate::drivers::storage::procfs::resolve_proc_path(clean) {
            if !is_dir {
                let content = crate::drivers::storage::procfs::generate_content(ft);
                if let Ok(s) = core::str::from_utf8(&content) {
                    return Some(String::from(s));
                }
            }
        }
    }
    if let Some(bytes) = crate::elf::read_binary_file(clean) {
        let s = core::str::from_utf8(&bytes).unwrap_or("");
        Some(String::from(s))
    } else {
        None
    }
}

pub fn write_vfs_file(path: &str, data: &[u8]) -> bool {
    let clean = path.trim();
    if clean.is_empty() { return false; }

    // [CICLO 51] ramfs, ext2 (raiz) y cualquier sistema bajo el contrato.
    if crate::drivers::storage::vfs::es_ruta_fs(clean) {
        return crate::drivers::storage::vfs::escribir_fichero_fs(clean, data);
    }

    // [T-001] sin raiz montada no hay donde escribir (rescate FAT podado)
    crate::syscall::sin_raiz(clean);
    false
}

// ── Tipos y estado del escritorio ─────────────────────────────────────────────
//
// [2.1.1] Escritorio «simple y real» (docs/ESCRITORIO.md). Seis aplicaciones y
// nada decorativo: todo lo que se ve sale del sistema en ese momento.

/// Tamaño del framebuffer que fija el cargador (el resto del núcleo lo asume).
pub const ANCHO: i32 = 1024;
pub const ALTO: i32 = 768;
/// Barra superior y barra inferior.
pub const BARRA_SUP: i32 = 28;
pub const BARRA_INF_Y: i32 = 736;
/// Ancho de un carácter de la fuente 8x8 con su separación.
pub const CAR_W: i32 = 9;

/// Índices fijos de las ventanas (los usa también la consola de recuperación).
pub const V_CONSOLA: usize = 0;
pub const V_MONITOR: usize = 1;
pub const V_CALC: usize = 2;
pub const V_ARCHIVOS: usize = 3;
pub const V_EDITOR: usize = 4;
pub const V_AYUDA: usize = 5;
pub const N_VENTANAS: usize = 6;

/// Marca de «la Ayuda ya se mostró una vez» (regla 4: nada se abre solo,
/// salvo la Ayuda en el primer arranque).
pub const MARCA_AYUDA: &str = "/var/lib/portix/ayuda-vista";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    /// Consola de recuperación: la terminal del núcleo (sirve sin raíz).
    Terminal,
    SystemMonitor,
    Calculator,
    Explorer,
    Editor,
    Help,
}

#[derive(Clone)]
pub struct Window {
    pub kind: WindowKind,
    pub title: &'static str,
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
    pub orig_x: i32,
    pub orig_y: i32,
    pub orig_w: usize,
    pub orig_h: usize,
    pub is_focused: bool,
    pub is_minimized: bool,
    pub is_maximized: bool,
    pub visible: bool,
}

/// Qué abre cada icono y cada entrada del menú.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Accion {
    /// GNU bash a pantalla completa (terminal real).
    Terminal,
    Ventana(usize),
    Reiniciar,
    Apagar,
}

#[derive(Clone, Copy)]
pub struct DesktopIcon {
    pub label: &'static str,
    pub accion: Accion,
    pub x: i32,
    pub y: i32,
}
pub const ICONO_W: i32 = 104;
pub const ICONO_H: i32 = 66;

/// Entradas del menú Portix (`None` = separador).
pub const MENU: [Option<(&str, Accion)>; 10] = [
    Some(("Terminal", Accion::Terminal)),
    Some(("Archivos", Accion::Ventana(V_ARCHIVOS))),
    Some(("Editor", Accion::Ventana(V_EDITOR))),
    Some(("Calculadora", Accion::Ventana(V_CALC))),
    Some(("Monitor", Accion::Ventana(V_MONITOR))),
    Some(("Ayuda", Accion::Ventana(V_AYUDA))),
    None,
    Some(("Consola de recuperacion", Accion::Ventana(V_CONSOLA))),
    Some(("Reiniciar", Accion::Reiniciar)),
    Some(("Apagar", Accion::Apagar)),
];
pub const MENU_W: i32 = 250;
pub const MENU_ITEM_H: i32 = 26;
pub const MENU_SEP_H: i32 = 10;

pub struct WindowManager {
    pub windows: [Window; N_VENTANAS],
    /// Orden de pintado: el último es la ventana de delante.
    pub z_order: [usize; N_VENTANAS],
    pub dragging_window: Option<usize>,
    pub drag_ox: i32,
    pub drag_oy: i32,
    pub resizing_window: Option<usize>,
    pub resize_ox: i32,
    pub resize_oy: i32,
    pub resize_initial_w: usize,
    pub resize_initial_h: usize,

    pub icons: [DesktopIcon; 6],
    /// Último icono activado y su tick: el segundo clic de un doble clic no relanza.
    pub ultimo_icono: Option<(usize, u64)>,

    /// Menú Portix abierto y desde qué barra (true = la inferior).
    pub start_menu_open: bool,
    pub menu_abajo: bool,
    /// Reiniciar/Apagar piden un segundo clic en 5 s (tick del primero).
    pub confirmar_energia: Option<(Accion, u64)>,

    /// [TERM-R3] Programa pendiente de abrir en el terminal real (main.rs).
    pub pending_exec: Option<String>,
    /// false en la verificación de `test_ui`: no escribe la marca de la Ayuda.
    pub persistir: bool,

    // Calculadora
    pub calc_display: String,
    pub calc_operand: i64,
    pub calc_op: Option<char>,
    pub calc_clear_on_next: bool,

    // Monitor
    pub monitor_tab: usize, // 0 CPU, 1 Memoria, 2 Procesos, 3 Red

    // Consola de recuperación
    pub term_lines: Vec<String>,
    pub term_input: String,
    pub term_cwd: String,
    pub term_history: Vec<String>,
    pub term_hist_idx: usize,

    // Editor de texto
    pub editor_lines: Vec<String>,
    pub editor_path: String,
    pub editor_modified: bool,
    pub editor_status: String,
    pub editor_cursor_row: usize,
    pub editor_cursor_col: usize,
    pub editor_scroll: usize,

    // Archivos
    pub explorer_path: String,
    pub explorer_selected: usize,
    pub explorer_scroll: usize,
    pub explorer_items: Vec<ExplorerItem>,
    pub explorer_history: Vec<String>,
    pub explorer_status: String,
    /// Tick del último clic en la lista (el segundo clic sobre la misma fila abre).
    pub explorer_ultimo_clic: u64,

    // Aviso breve en pantalla (resultado de una acción)
    pub toast_title: String,
    pub toast_msg: String,
    pub toast_visible: bool,
    pub toast_ticks: u64,
}
