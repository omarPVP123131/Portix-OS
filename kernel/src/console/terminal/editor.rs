// console/terminal/editor.rs — PORTIX Kernel v0.7.5
//
// Editor dual: hex (raw sector) y texto (tipo nano).
//
// ┌─ Modo HEX ─────────────────────────────────────────────────────────────────┐
// │  Flechas / RePág / AvPág / Inicio / Fin → mover cursor                    │
// │  0-9 / A-F → editar nibble activo (alto → bajo → avanza)                  │
// │  S → guardar sector raw en disco                                           │
// │  Esc → pide confirmación si hay cambios; 2.º Esc sale                      │
// └────────────────────────────────────────────────────────────────────────────┘
// ┌─ Modo TEXTO (nano-like) ───────────────────────────────────────────────────┐
// │  Flechas → mover cursor                                                    │
// │  Ctrl+S (s)  → guardar archivo FAT32                                       │
// │  Ctrl+X (Esc)→ salir (pide confirmación si hay cambios)                    │
// │  Enter → nueva línea                                                       │
// │  Backspace → borrar carácter anterior                                      │
// │  Caracteres imprimibles → insertar                                         │
// └────────────────────────────────────────────────────────────────────────────┘

#![allow(dead_code)]

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::drivers::input::keyboard::Key;
use crate::drivers::storage::ata::{DriveId, DriveInfo};
use crate::drivers::storage::fat32::{Fat32Volume, DirEntryInfo};
use crate::drivers::storage::registry;
use crate::graphics::driver::framebuffer::{Color, Console, Layout};
use alloc::boxed::Box;
use alloc::vec;
use crate::util::fmt as kfmt;

// Submódulos separados de este fichero (T-266); se reexportan enteros.
mod render;
pub use render::*;

// ── Límites ───────────────────────────────────────────────────────────────────

/// Máximo de bytes editables en modo texto (32 KiB).
pub const EDITOR_MAX_BYTES: usize = 32768;
/// Máximo de líneas lógicas en el editor de texto.
const TEXT_MAX_LINES: usize = 512;
/// Máximo de bytes por línea en el editor de texto.
const TEXT_LINE_MAX: usize = 256;
/// Filas visibles en el editor hex.
const HEX_VISIBLE_ROWS: usize = 16;
/// Total de filas en un sector (512 / 16).
const HEX_TOTAL_ROWS: usize = 32;
/// Filas visibles en el editor de texto.
const TEXT_VISIBLE_ROWS: usize = 24;

// ── Paleta ────────────────────────────────────────────────────────────────────

pub struct EdPalette;
impl EdPalette {
    pub const HEADER:     Color = Color::new(0x10, 0x80, 0xFF);
    pub const HEADER_TXT: Color = Color::WHITE;
    pub const ROW_EVEN:   Color = Color::new(0x12, 0x12, 0x1A);
    pub const ROW_ODD:    Color = Color::new(0x0D, 0x0D, 0x14);
    pub const CURSOR_BG:  Color = Color::new(0xFF, 0xB0, 0x00);
    pub const CURSOR_FG:  Color = Color::new(0x00, 0x00, 0x00);
    pub const OFFSET_FG:  Color = Color::new(0x60, 0x60, 0x80);
    pub const MSG_WARN:   Color = Color::new(0xFF, 0xCC, 0x00);
    pub const MSG_ERR:    Color = Color::new(0xFF, 0x44, 0x44);
    pub const MSG_OK:     Color = Color::new(0x44, 0xFF, 0x88);
    pub const BORDER:     Color = Color::new(0x30, 0x30, 0x50);
    pub const WHITE:      Color = Color::WHITE;
    // Texto modo nano
    pub const TEXT_BG:    Color = Color::new(0x10, 0x10, 0x18);
    pub const TEXT_FG:    Color = Color::WHITE;
    pub const LINE_NUM:   Color = Color::new(0x44, 0x44, 0x66);
    pub const CUR_LINE:   Color = Color::new(0x1A, 0x1A, 0x28);
    pub const STATUS_BAR: Color = Color::new(0x00, 0x55, 0xAA);
    pub const SHORTCUT:   Color = Color::new(0xAA, 0xCC, 0xFF);
}

// ── Modo del editor ───────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
pub enum EditorMode {
    /// Editor hexadecimal de sectores raw.
    Hex,
    /// Editor de texto tipo nano para archivos FAT32.
    Text,
}

// ── Tipo de mensaje ───────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
pub enum MsgKind { Normal, Warn, Error, Ok }

// ── Estado del editor ─────────────────────────────────────────────────────────

pub struct EditorState {
    pub mode: EditorMode,

    // ── Modo Hex ──────────────────────────────────────────────────────────────
    /// Buffer del sector (512 bytes) en modo hex.
    pub buf:          [u8; 512],
    /// LBA del sector en modo hex.
    pub lba:          u64,
    /// Info del drive para modo hex.
    pub drive_info:   DriveInfo,
    /// ID del dispositivo en el DeviceRegistry.
    pub device_id:    usize,
    /// Cursor en modo hex (índice de byte 0-511).
    pub cursor:       usize,
    /// Nibble alto (true) o bajo (false) en modo hex.
    pub hi_nibble:    bool,
    /// Primera fila visible en modo hex.
    pub scroll:       usize,

    // ── Modo Texto ────────────────────────────────────────────────────────────
    /// Buffer de texto (hasta EDITOR_MAX_BYTES).
    pub text_buf:     Box<[u8; EDITOR_MAX_BYTES]>,
    /// Bytes válidos en text_buf.
    pub text_len:     usize,
    /// Línea actual del cursor (fila lógica 0-based).
    pub text_row:     usize,
    /// Columna actual del cursor (columna lógica 0-based).
    pub text_col:     usize,
    /// Primera línea visible (scroll).
    pub text_scroll:  usize,
    /// Entrada FAT32 del archivo en edición.
    pub fat_entry:    Option<DirEntryInfo>,
    /// Ruta del archivo (para el título).
    pub file_path:    [u8; 256],
    pub file_path_len: usize,

    // ── Común ─────────────────────────────────────────────────────────────────
    pub dirty:        bool,
    pub confirm_exit: bool,
    pub exit:         bool,
    pub msg:          [u8; 80],
    pub msg_len:      usize,
    pub msg_kind:     MsgKind,
}

impl EditorState {
    // ── Constructores ─────────────────────────────────────────────────────────

    pub fn new_hex(buf: [u8; 512], lba: u64, drive_info: DriveInfo, device_id: usize) -> Self {
        let mut ed = Self::base(drive_info);
        ed.device_id = device_id;
        ed.mode   = EditorMode::Hex;
        ed.buf    = buf;
        ed.lba    = lba;
        ed.set_msg(
            b"[S]=Guardar  [Esc]=Salir  [Flechas]=Mover  [0-9/A-F]=Editar nibble",
            MsgKind::Normal,
        );
        ed
    }

    pub fn new_text(
        content: Box<[u8; EDITOR_MAX_BYTES]>,
        content_len: usize,
        entry: DirEntryInfo,
        drive_info: DriveInfo,
        device_id: usize,
        path: &[u8],
    ) -> Self {
        let mut ed = Self::base(drive_info);
        ed.device_id = device_id;
        ed.mode = EditorMode::Text;
        ed.text_buf   = content;
        ed.text_len   = content_len;
        ed.fat_entry  = Some(entry);
        let pl = path.len().min(256);
        ed.file_path[..pl].copy_from_slice(&path[..pl]);
        ed.file_path_len = pl;
      ed.set_msg(
    b"  Ctrl+S = Guardar   |   Ctrl+X o Esc = Salir   |   Flechas = Mover cursor",
    MsgKind::Normal,
);
        ed
    }

    /// [CICLO 51 / L3] editor de texto sobre un fichero servido por el
    /// contrato `FileSystem` (raiz ext2 o ramfs); sin entrada FAT.
    pub fn new_text_contract(
        content: Box<[u8; EDITOR_MAX_BYTES]>,
        content_len: usize,
        drive_info: DriveInfo,
        path: &[u8],
    ) -> Self {
        let mut ed = Self::base(drive_info);
        ed.mode = EditorMode::Text;
        ed.text_buf = content;
        ed.text_len = content_len;
        ed.fat_entry = None;
        let pl = path.len().min(256);
        ed.file_path[..pl].copy_from_slice(&path[..pl]);
        ed.file_path_len = pl;
        ed.set_msg(b"  Ctrl+S = Guardar   |   Ctrl+X o Esc = Salir   |   Flechas = Mover cursor", MsgKind::Normal);
        ed
    }

    fn base(drive_info: DriveInfo) -> Self {
        EditorState {
            mode:          EditorMode::Hex,
            buf:           [0u8; 512],
            lba:           0,
            drive_info,
            device_id:     0,
            cursor:        0,
            hi_nibble:     true,
            scroll:        0,
            text_buf:      vec![0u8; EDITOR_MAX_BYTES].try_into().unwrap_or_else(|_| alloc::boxed::Box::new([0u8; EDITOR_MAX_BYTES])),
            text_len:      0,
            text_row:      0,
            text_col:      0,
            text_scroll:   0,
            fat_entry:     None,
            file_path:     [0u8; 256],
            file_path_len: 0,
            dirty:         false,
            confirm_exit:  false,
            exit:          false,
            msg:           [0u8; 80],
            msg_len:       0,
            msg_kind:      MsgKind::Normal,
        }
    }

    pub fn new(buf: [u8; 512], lba: u64, drive_info: DriveInfo, device_id: usize) -> Self {
        Self::new_hex(buf, lba, drive_info, device_id)
    }

    // ── Mensajes ─────────────────────────────────────────────────────────────

    pub fn set_msg(&mut self, m: &[u8], kind: MsgKind) {
        let l = m.len().min(80);
        self.msg[..l].copy_from_slice(&m[..l]);
        for b in &mut self.msg[l..] { *b = 0; }
        self.msg_len  = l;
        self.msg_kind = kind;
    }

    // ── Procesado de teclas ───────────────────────────────────────────────────

    /// Retorna `true` si la pantalla necesita redibujar.
pub fn handle_key(&mut self, key: Key, ctrl: bool) -> bool {
    match self.mode {
        EditorMode::Hex  => self.handle_key_hex(key),
        EditorMode::Text => self.handle_key_text(key, ctrl),
    }
}

    // ─────────────────────────────────────────────────────────────────────────
    // Teclas en modo HEX
    // ─────────────────────────────────────────────────────────────────────────

    fn handle_key_hex(&mut self, key: Key) -> bool {
        match key {
            Key::Escape => {
                if self.dirty && !self.confirm_exit {
                    self.confirm_exit = true;
                    self.set_msg(
                        b"Cambios sin guardar! Pulsa Esc de nuevo para salir o S para guardar.",
                        MsgKind::Warn,
                    );
                } else {
                    self.exit = true;
                }
            }
            Key::Char(b's') | Key::Char(b'S') => {
                self.confirm_exit = false;
                self.save_hex();
            }
            Key::Left     => { self.hex_move(-1); }
            Key::Right    => { self.hex_move( 1); }
            Key::Up       => { self.hex_move(-16); }
            Key::Down     => { self.hex_move( 16); }
            Key::Home     => {
                self.cursor    = (self.cursor / 16) * 16;
                self.hi_nibble = true;
                self.hex_ensure_visible();
            }
            Key::End      => {
                self.cursor    = (self.cursor / 16) * 16 + 15;
                self.hi_nibble = true;
                self.hex_ensure_visible();
            }
            Key::PageUp   => { self.hex_move(-((HEX_VISIBLE_ROWS * 16) as isize)); }
            Key::PageDown => { self.hex_move( (HEX_VISIBLE_ROWS * 16) as isize); }
            Key::Char(c) => {
                if let Some(nibble) = hex_nibble(c) {
                    self.confirm_exit = false;
                    let byte = &mut self.buf[self.cursor];
                    if self.hi_nibble {
                        *byte = (*byte & 0x0F) | (nibble << 4);
                        self.hi_nibble = false;
                    } else {
                        *byte = (*byte & 0xF0) | nibble;
                        self.hi_nibble = true;
                        if self.cursor < 511 {
                            self.cursor += 1;
                            self.hex_ensure_visible();
                        }
                    }
                    self.dirty = true;
                    self.set_msg(b"Modificado. [S] para guardar en disco.", MsgKind::Warn);
                }
            }
            _ => return false,
        }
        true
    }

    fn hex_move(&mut self, delta: isize) {
        let new = (self.cursor as isize + delta).max(0).min(511) as usize;
        self.cursor    = new;
        self.hi_nibble = true;
        self.hex_ensure_visible();
    }

    fn hex_ensure_visible(&mut self) {
        let row = self.cursor / 16;
        if row < self.scroll {
            self.scroll = row;
        } else if row >= self.scroll + HEX_VISIBLE_ROWS {
            self.scroll = row + 1 - HEX_VISIBLE_ROWS;
        }
    }

    fn save_hex(&mut self) {
        if self.lba < 68 {
            self.set_msg(b"[ERROR] LBA en area de boot (0-67). No se puede guardar.", MsgKind::Error);
            return;
        }

        // [2.2.0] Primero lo que ext2 tiene pendiente (volcado diferido): si no,
        // un volcado posterior de ese bloque pisaría este sector.
        crate::drivers::storage::vfs::flush_pending_now();
        let result = registry::with_device(self.device_id, |d| {
            let drive = match d {
                Some(d) => d,
                None => { return None; }
            };
            drive.write_sectors(self.lba, 1, &self.buf).ok()
        });
        match result {
            Some(()) => {
                self.dirty = false;
                self.set_msg(b"[OK] Sector escrito en disco.", MsgKind::Ok);
            }
            None => {
                self.set_msg(b"[ERROR] No se pudo guardar el sector.", MsgKind::Error);
            }
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Teclas en modo TEXTO
    // ─────────────────────────────────────────────────────────────────────────

fn handle_key_text(&mut self, key: Key, ctrl: bool) -> bool {
        match key {
            // Salir (Ctrl+X = Esc en nuestro keyboard driver)
        Key::Escape | Key::Char(b'x') | Key::Char(b'X') if ctrl || key == Key::Escape => {
                if self.dirty && !self.confirm_exit {
                    self.confirm_exit = true;
                    self.set_msg(
                        b"Cambios sin guardar! Pulsa Esc de nuevo para salir o ^S para guardar.",
                        MsgKind::Warn,
                    );
                } else {
                    self.exit = true;
                }
            }
        // Guardar: Ctrl+S
        Key::Char(b's') | Key::Char(b'S') if ctrl => {
            self.confirm_exit = false;
            self.save_text();
        }
            // Navegación
            Key::Up    => { self.text_move_up(); }
            Key::Down  => { self.text_move_down(); }
            Key::Left  => { self.text_move_left(); }
            Key::Right => { self.text_move_right(); }
            Key::Home  => {
                self.text_col = 0;
            }
            Key::End => {
                let (_, len) = self.get_line_bounds(self.text_row);
                self.text_col = len;
            }
            Key::PageUp => {
                for _ in 0..TEXT_VISIBLE_ROWS {
                    if self.text_row == 0 { break; }
                    self.text_row -= 1;
                }
                self.text_ensure_visible();
            }
            Key::PageDown => {
                let lines = self.count_lines();
                for _ in 0..TEXT_VISIBLE_ROWS {
                    if self.text_row + 1 >= lines { break; }
                    self.text_row += 1;
                }
                self.text_ensure_visible();
            }
            // Edición
            Key::Enter => {
                self.text_insert(b'\n');
                self.dirty        = true;
                self.confirm_exit = false;
                self.set_msg(b"Modificado. ^S para guardar.", MsgKind::Warn);
            }
            Key::Backspace => {
                self.text_backspace();
                self.dirty        = true;
                self.confirm_exit = false;
                self.set_msg(b"Modificado. ^S para guardar.", MsgKind::Warn);
            }
        Key::Char(c) if !ctrl => {
                if c >= 0x20 && c < 0x7F {
                    self.text_insert(c);
                    self.dirty        = true;
                    self.confirm_exit = false;
                    self.set_msg(b"Modificado. ^S para guardar.", MsgKind::Warn);
                }
            }
            _ => return false,
        }
        true
    }

    // ── Helpers de navegación de texto ────────────────────────────────────────

    /// Cuenta el número de líneas lógicas en el buffer.
    fn count_lines(&self) -> usize {
        if self.text_len == 0 { return 1; }
        let mut n = 1usize;
        for i in 0..self.text_len {
            if self.text_buf[i] == b'\n' { n += 1; }
        }
        n
    }

    /// Devuelve (offset_inicio, longitud) de la línea lógica `row`.
    fn get_line_bounds(&self, row: usize) -> (usize, usize) {
        let mut cur_row = 0usize;
        let mut start   = 0usize;
        let mut i       = 0usize;
        while i <= self.text_len {
            let at_nl  = i < self.text_len && self.text_buf[i] == b'\n';
            let at_end = i == self.text_len;
            if at_nl || at_end {
                if cur_row == row {
                    return (start, i - start);
                }
                cur_row += 1;
                start = i + 1;
            }
            i += 1;
        }
        (self.text_len, 0)
    }

    /// Offset en el buffer del cursor actual.
    fn cursor_offset(&self) -> usize {
        let (start, len) = self.get_line_bounds(self.text_row);
        start + self.text_col.min(len)
    }

    fn text_move_up(&mut self) {
        if self.text_row > 0 {
            self.text_row -= 1;
            let (_, len) = self.get_line_bounds(self.text_row);
            if self.text_col > len { self.text_col = len; }
            self.text_ensure_visible();
        }
    }
    fn text_move_down(&mut self) {
        let lines = self.count_lines();
        if self.text_row + 1 < lines {
            self.text_row += 1;
            let (_, len) = self.get_line_bounds(self.text_row);
            if self.text_col > len { self.text_col = len; }
            self.text_ensure_visible();
        }
    }
    fn text_move_left(&mut self) {
        if self.text_col > 0 {
            self.text_col -= 1;
        } else if self.text_row > 0 {
            self.text_row -= 1;
            let (_, len) = self.get_line_bounds(self.text_row);
            self.text_col = len;
            self.text_ensure_visible();
        }
    }
    fn text_move_right(&mut self) {
        let (_, len) = self.get_line_bounds(self.text_row);
        if self.text_col < len {
            self.text_col += 1;
        } else {
            let lines = self.count_lines();
            if self.text_row + 1 < lines {
                self.text_row += 1;
                self.text_col = 0;
                self.text_ensure_visible();
            }
        }
    }

    fn text_ensure_visible(&mut self) {
        if self.text_row < self.text_scroll {
            self.text_scroll = self.text_row;
        } else if self.text_row >= self.text_scroll + TEXT_VISIBLE_ROWS {
            self.text_scroll = self.text_row + 1 - TEXT_VISIBLE_ROWS;
        }
    }

    // ── Inserción y borrado ───────────────────────────────────────────────────

    fn text_insert(&mut self, c: u8) {
        let offset = self.cursor_offset();
        if self.text_len >= EDITOR_MAX_BYTES { return; }
        // Desplazar hacia adelante
        let mut i = self.text_len;
        while i > offset {
            self.text_buf[i] = self.text_buf[i - 1];
            i -= 1;
        }
        self.text_buf[offset] = c;
        self.text_len += 1;

        if c == b'\n' {
            self.text_row += 1;
            self.text_col  = 0;
            self.text_ensure_visible();
        } else {
            self.text_col += 1;
        }
    }

    fn text_backspace(&mut self) {
        let offset = self.cursor_offset();
        if offset == 0 { return; }
        // Determinar si el carácter anterior es '\n'
        let prev = self.text_buf[offset - 1];
        // Desplazar hacia atrás
        let mut i = offset - 1;
        while i < self.text_len - 1 {
            self.text_buf[i] = self.text_buf[i + 1];
            i += 1;
        }
        self.text_len -= 1;

        if prev == b'\n' {
            // Volver a la línea anterior
            if self.text_row > 0 {
                self.text_row -= 1;
                let (_, len) = self.get_line_bounds(self.text_row);
                self.text_col = len;
                self.text_ensure_visible();
            }
        } else if self.text_col > 0 {
            self.text_col -= 1;
        }
    }

    // ── Guardar en FAT32 ─────────────────────────────────────────────────────

    fn save_text(&mut self) {
        // [CICLO 51 / L3] por el contrato si la ruta pertenece a un montaje
        // (raiz ext2, ramfs); la FAT queda como rescate.
        if let Ok(path) = core::str::from_utf8(&self.file_path[..self.file_path_len]) {
            if crate::drivers::storage::vfs::is_fs_path(path) {
                if crate::drivers::storage::vfs::write_file_fs(path, &self.text_buf[..self.text_len]) {
                    self.dirty = false;
                    let mut m = [0u8; 80]; let mut p = 0;
                    let ok = b"[OK] Guardado: ";
                    m[..ok.len()].copy_from_slice(ok); p += ok.len();
                    let nl = self.file_path_len.min(80 - p);
                    m[p..p + nl].copy_from_slice(&self.file_path[..nl]);
                    self.set_msg(&m, MsgKind::Ok);
                } else {
                    self.set_msg(b"[ERROR] No se pudo escribir el archivo.", MsgKind::Error);
                }
                return;
            }
        }
        registry::with_device(self.device_id, |d| {
            let drive = match d {
                Some(d) => d,
                None => {
                    self.set_msg(b"[ERROR] Dispositivo no disponible.", MsgKind::Error);
                    return;
                }
            };
            let mut vol = match Fat32Volume::mount(drive) {
                Ok(v) => v,
                Err(_) => {
                    self.set_msg(b"[ERROR] No se pudo montar el volumen FAT32.", MsgKind::Error);
                    return;
                }
            };

            if let Some(ref mut entry) = self.fat_entry {
                match vol.write_file(entry, &self.text_buf[..self.text_len]) {
                Ok(()) => {
                    self.dirty = false;
                    let mut m = [0u8; 80]; let mut p = 0;
                    let ok = b"[OK] Guardado: ";
                    m[..ok.len()].copy_from_slice(ok); p += ok.len();
                    let nl = self.file_path_len.min(80 - p);
                    m[p..p + nl].copy_from_slice(&self.file_path[..nl]);
                    self.set_msg(&m, MsgKind::Ok);
                }
                Err(_) => {
                    self.set_msg(b"[ERROR] No se pudo escribir el archivo.", MsgKind::Error);
                }
            }
        } else {
            self.set_msg(b"[ERROR] Sin referencia al archivo.", MsgKind::Error);
        }
    });
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn hex_nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}
