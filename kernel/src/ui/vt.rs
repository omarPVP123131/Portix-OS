// vt.rs — Emulador de terminal (VT100/xterm) sin pantalla ni llamadas al sistema: solo datos.
//
// Lo usan los dos terminales de Portix (T-112):
//   * la consola de texto del núcleo a pantalla completa (`ui/terminal_r3.rs`), que pinta la
//     rejilla en el framebuffer con `ui/pantalla_vt.rs`;
//   * la Terminal de portix-wm (`userland/bin/portix-wm/src/sesion.rs`, que incluye este fichero
//     con `#[path]`): lee el maestro del pty, pasa los bytes a `Vt::alimentar` y pinta `celdas`;
//     las teclas pasan por `tecla` antes de escribirse en el maestro.
// scripts/test_t111_vt_host.py y scripts/test_t112_consola_host.py compilan este mismo fichero en
// el anfitrión y lo prueban. Nació como el intérprete de terminal_r3.rs (T-111 L2 lo sacó a
// portix-wm; T-112 lo devuelve al núcleo y deja uno solo).
//
// Lo que entiende es lo que piden readline (bash) y ncurses (nano) con TERM=xterm-256color:
//   * Control: CR, LF/VT/FF, BS, TAB; ESC 7/8, D, E, M, c; juegos de caracteres (líneas DEC).
//   * CSI: cursor (A B C D E F G H f d `), borrado (J K X), insertar y borrar (@ P L M), desplazar
//     (S T), región de desplazamiento (r), guardar/restaurar (s u), REP (b), SGR de 16/256/24 bits,
//     modos privados (?1 teclas de cursor, ?7 autoajuste, ?25 cursor, ?47/?1047/?1049 pantalla
//     alterna) e informes (CSI 5n, 6n, c), cuya respuesta queda en `respuesta` para el maestro.
//   * OSC (título) y DCS se consumen sin efecto. [T-227] UTF-8 se decodifica y la celda guarda
//     el byte de Windows-1252 (Latin-1 más €, comillas tipográficas, rayas, … y •, en 0x80-0x9F);
//     lo que no cabe se ve como '?'. `cp1252_char` lo devuelve a carácter para pintarlo.
//
// Un LF sin CR baja sin volver a la columna 0: ONLCR es cosa del pty (o de la consola del núcleo,
// que lo aplica antes de alimentar).
//
// Además lleva la cuenta de las líneas que terminan en la pantalla normal (`tomar_lineas`, si
// `contar_lineas`): portix-wm las repite por la serie como «[WM-PTY] > …», que es lo que comprueba
// la suite. Una línea que el autoajuste partió en varias filas sale entera. Y cuenta cuántas veces
// subió la pantalla entera (`tomar_subidas`): la consola mueve esos píxeles en vez de repintarlos.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use alloc::vec;
use alloc::vec::Vec;

const MAX_PARAMS: usize = 16;
pub const MAX_COLS: usize = 240;
pub const MAX_ROWS: usize = 120;

pub const FG_DEF: u32 = 0x00c0_caf5;
pub const BG_DEF: u32 = 0x0016_161e;

/// Paleta xterm de 16 colores (normal + brillante).
pub const PALETTE16: [u32; 16] = [
    0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5,
    0x666666, 0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: u8,
    pub fg: u32,
    pub bg: u32,
}

impl Cell {
    pub const fn blank(bg: u32) -> Self { Cell { ch: b' ', fg: FG_DEF, bg } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// `Utf8(quedan, punto)`: bytes de continuación que faltan y el punto de código acumulado.
enum Mode { Normal, Esc, Csi, Osc, OscEsc, Charset, Utf8(u8, u32) }

/// Teclas que no son un byte (códigos ≥ 0x100 de `portix_rt::gfx::poll_tecla`).
pub mod keys {
    pub const UP: u32 = 0x101;
    pub const DOWN: u32 = 0x102;
    pub const LEFT: u32 = 0x103;
    pub const RIGHT: u32 = 0x104;
    pub const HOME: u32 = 0x105;
    pub const END: u32 = 0x106;
    pub const REPAG: u32 = 0x107;
    pub const AVPAG: u32 = 0x108;
    pub const INSERT: u32 = 0x109;
    pub const DELETE: u32 = 0x10A;
    /// F1 = 0x111 … F12 = 0x11C.
    pub const F1: u32 = 0x111;
    pub const F12: u32 = 0x11C;
}

/// Bytes que una tecla manda al maestro del pty, como xterm. `cursor_aplicacion` es el modo
/// DECCKM (?1h): con él las flechas van como `ESC O A` en vez de `ESC [ A`. Intro manda CR (el
/// pty lo convierte en LF con ICRNL; nano lo quiere así) y Retroceso manda DEL (VERASE).
pub fn key(code: u32, app_cursor: bool, sal: &mut Vec<u8>) {
    use keys::*;
    let csi_o = |sal: &mut Vec<u8>, letter: u8| {
        sal.extend_from_slice(if app_cursor { b"\x1bO" } else { b"\x1b[" });
        sal.push(letter);
    };
    match code {
        0x0A | 0x0D => sal.push(b'\r'),
        0x08 => sal.push(0x7F),
        0..=0x7F => sal.push(code as u8),
        // [T-229] á, ñ, ¿… (Latin-1, como en Unicode): al programa le llegan en UTF-8.
        0x80..=0xFF => sal.extend_from_slice(&[0xC0 | (code >> 6) as u8, 0x80 | (code & 0x3F) as u8]),
        UP => csi_o(sal, b'A'),
        DOWN => csi_o(sal, b'B'),
        RIGHT => csi_o(sal, b'C'),
        LEFT => csi_o(sal, b'D'),
        HOME => csi_o(sal, b'H'),
        END => csi_o(sal, b'F'),
        INSERT => sal.extend_from_slice(b"\x1b[2~"),
        DELETE => sal.extend_from_slice(b"\x1b[3~"),
        REPAG => sal.extend_from_slice(b"\x1b[5~"),
        AVPAG => sal.extend_from_slice(b"\x1b[6~"),
        F1..=F12 => {
            const SEC: [&[u8]; 12] = [
                b"\x1bOP", b"\x1bOQ", b"\x1bOR", b"\x1bOS", b"\x1b[15~", b"\x1b[17~",
                b"\x1b[18~", b"\x1b[19~", b"\x1b[20~", b"\x1b[21~", b"\x1b[23~", b"\x1b[24~",
            ];
            sal.extend_from_slice(SEC[(code - F1) as usize]);
        }
        _ => {}
    }
}

pub struct Vt {
    pub cols: usize,
    pub rows: usize,
    /// Rejilla visible, fila a fila (`filas * cols`).
    pub cells: Vec<Cell>,
    /// Con la pantalla alterna activa: la normal guardada y su cursor.
    alternate: Option<(Vec<Cell>, usize, usize)>,
    /// Fila partida por el autoajuste (su texto sigue en la siguiente).
    wrapped: Vec<bool>,
    pub x: usize,
    pub y: usize,
    wrap_pending: bool,
    up: usize,
    down: usize,
    saved: (usize, usize, u32, u32, bool, bool),
    fg: u32,
    bg: u32,
    bold: bool,
    reverse: bool,
    pub cursor_visible: bool,
    /// DECCKM (?1h): las flechas van como `ESC O x`.
    pub app_cursor: bool,
    autoajuste: bool,
    dec_graphics: bool,
    last: u8,
    mode: Mode,
    params: [u16; MAX_PARAMS],
    nparams: usize,
    private: bool,
    /// Respuestas a los informes (CSI 6n…): el gestor las escribe en el maestro.
    reply: Vec<u8>,
    /// Líneas terminadas en la pantalla normal, sin espacios finales.
    lines: Vec<Vec<u8>>,
    /// Sube con cada cambio de la rejilla: el gestor repinta cuando cambia.
    pub version: u64,
    /// Si es false no se guardan las líneas terminadas (la consola del núcleo no las lee).
    pub count_lines: bool,
    /// Veces que subió la pantalla entera (región completa) desde el último `tomar_subidas`.
    scrolled: usize,
}

impl Vt {
    pub fn new(rows: usize, cols: usize) -> Self {
        let rows = rows.clamp(1, MAX_ROWS);
        let cols = cols.clamp(2, MAX_COLS);
        Vt {
            cols, rows,
            cells: vec![Cell::blank(BG_DEF); rows * cols],
            alternate: None,
            wrapped: vec![false; rows],
            x: 0, y: 0, wrap_pending: false,
            up: 0, down: rows - 1,
            saved: (0, 0, FG_DEF, BG_DEF, false, false),
            fg: FG_DEF, bg: BG_DEF, bold: false, reverse: false,
            cursor_visible: true, app_cursor: false, autoajuste: true, dec_graphics: false,
            last: b' ', mode: Mode::Normal, params: [0; MAX_PARAMS], nparams: 0, private: false,
            reply: Vec::new(), lines: Vec::new(), version: 0,
            count_lines: true, scrolled: 0,
        }
    }

    /// ¿Está activa la pantalla alterna (nano, less, vi)?
    pub fn in_alternate(&self) -> bool { self.alternate.is_some() }

    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes { self.byte(b); }
        self.version = self.version.wrapping_add(1);
    }

    pub fn take_reply(&mut self) -> Vec<u8> { core::mem::take(&mut self.reply) }

    pub fn take_lines(&mut self) -> Vec<Vec<u8>> { core::mem::take(&mut self.lines) }

    /// Cuántas veces subió la pantalla entera desde la última llamada (y vuelve a 0).
    pub fn take_scrolled(&mut self) -> usize { core::mem::take(&mut self.scrolled) }

    pub fn cell(&self, x: usize, y: usize) -> Cell { self.cells[y * self.cols + x] }

    /// Texto de la fila `y`, sin espacios finales.
    pub fn row_text(&self, y: usize) -> Vec<u8> {
        let mut v: Vec<u8> = self.cells[y * self.cols..(y + 1) * self.cols].iter().map(|c| c.ch).collect();
        while v.last() == Some(&b' ') { v.pop(); }
        v
    }

    /// Cambia el tamaño de la rejilla conservando lo que cabe, anclado abajo como xterm: si
    /// sobran filas por arriba se pierden las más viejas y el cursor sigue en su línea.
    pub fn redimensionar(&mut self, rows: usize, cols: usize) {
        let rows = rows.clamp(1, MAX_ROWS);
        let cols = cols.clamp(2, MAX_COLS);
        if rows == self.rows && cols == self.cols { return; }
        let clip = (self.y + 1).saturating_sub(rows);
        let copy_cells = |old_cells: &Vec<Cell>, fv: usize, cv: usize| {
            let mut fresh = vec![Cell::blank(BG_DEF); rows * cols];
            for y in 0..rows.min(fv.saturating_sub(clip)) {
                for x in 0..cols.min(cv) { fresh[y * cols + x] = old_cells[(y + clip) * cv + x]; }
            }
            fresh
        };
        self.cells = copy_cells(&self.cells, self.rows, self.cols);
        if let Some((normal, x, y)) = self.alternate.take() {
            let n = copy_cells(&normal, self.rows, self.cols);
            self.alternate = Some((n, x.min(cols - 1), y.saturating_sub(clip).min(rows - 1)));
        }
        self.wrapped = vec![false; rows];
        self.rows = rows;
        self.cols = cols;
        self.y = self.y.saturating_sub(clip).min(rows - 1);
        self.x = self.x.min(cols - 1);
        self.up = 0;
        self.down = rows - 1;
        self.wrap_pending = false;
        self.version = self.version.wrapping_add(1);
    }

    fn idx(&self, x: usize, y: usize) -> usize { y * self.cols + x }

    fn byte(&mut self, b: u8) {
        match self.mode {
            Mode::Normal => self.normal(b),
            Mode::Esc => self.esc(b),
            Mode::Csi => self.csi(b),
            Mode::Osc => {
                if b == 0x07 { self.mode = Mode::Normal; } else if b == 0x1B { self.mode = Mode::OscEsc; }
            }
            Mode::OscEsc => { self.mode = if b == b'\\' { Mode::Normal } else { Mode::Osc }; }
            Mode::Charset => { self.dec_graphics = b == b'0'; self.mode = Mode::Normal; }
            Mode::Utf8(rest, code) => {
                if b & 0xC0 != 0x80 { self.mode = Mode::Normal; self.normal(b); return; }
                let code = (code << 6) | (b & 0x3F) as u32;
                if rest <= 1 {
                    self.mode = Mode::Normal;
                    // [T-227] La rejilla guarda bytes: los de Windows-1252, y '?' lo que no cabe.
                    self.print(cp1252_byte(code).unwrap_or(b'?'));
                } else {
                    self.mode = Mode::Utf8(rest - 1, code);
                }
            }
        }
    }

    fn normal(&mut self, b: u8) {
        match b {
            0x1B => self.mode = Mode::Esc,
            b'\r' => { self.x = 0; self.wrap_pending = false; }
            b'\n' | 0x0B | 0x0C => {
                // La línea termina aquí: la cuenta de la serie la recoge entera (con las filas
                // que el autoajuste partió) antes de bajar.
                if self.alternate.is_none() && self.count_lines { self.collect_line(); }
                self.wrap_pending = false;
                self.newline();
            }
            0x08 => {
                if self.wrap_pending { self.wrap_pending = false; } else if self.x > 0 { self.x -= 1; }
            }
            b'\t' => { let n = ((self.x / 8) + 1) * 8; self.x = n.min(self.cols - 1); }
            0x07 | 0x00 | 0x0E | 0x0F | 0x7F => {}
            0x20..=0x7E => self.print(b),
            0xC0..=0xDF => self.mode = Mode::Utf8(1, (b & 0x1F) as u32),
            0xE0..=0xEF => self.mode = Mode::Utf8(2, (b & 0x0F) as u32),
            0xF0..=0xF7 => self.mode = Mode::Utf8(3, (b & 0x07) as u32),
            _ => {}
        }
    }

    fn collect_line(&mut self) {
        let mut from = self.y;
        while from > 0 && self.wrapped[from - 1] { from -= 1; }
        let mut line = Vec::new();
        for f in from..=self.y {
            let mut t: Vec<u8> = self.cells[f * self.cols..(f + 1) * self.cols].iter().map(|c| c.ch).collect();
            if f < self.y {
                line.extend_from_slice(&t);
            } else {
                while t.last() == Some(&b' ') { t.pop(); }
                line.extend_from_slice(&t);
            }
            self.wrapped[f] = false;
        }
        self.lines.push(line);
    }

    fn esc(&mut self, b: u8) {
        self.mode = Mode::Normal;
        match b {
            b'[' => { self.mode = Mode::Csi; self.nparams = 0; self.params = [0; MAX_PARAMS]; self.private = false; }
            b']' | b'P' | b'_' | b'^' => self.mode = Mode::Osc,
            b'(' | b')' | b'*' | b'+' => self.mode = Mode::Charset,
            b'7' => self.save(),
            b'8' => self.restore(),
            b'D' => self.newline(),
            b'E' => { self.x = 0; self.newline(); }
            b'M' => self.reverse_index(),
            b'c' => self.reset(),
            _ => {} // '=' '>' (teclado numérico), '\\' (ST suelto)...
        }
    }

    fn param(&self, i: usize, def: usize) -> usize {
        if i < self.nparams && self.params[i] != 0 { self.params[i] as usize } else { def }
    }

    fn csi(&mut self, b: u8) {
        match b {
            b'0'..=b'9' => {
                if self.nparams == 0 { self.nparams = 1; }
                let i = self.nparams - 1;
                self.params[i] = self.params[i].saturating_mul(10).saturating_add((b - b'0') as u16);
                return;
            }
            b';' | b':' => {
                if self.nparams == 0 { self.nparams = 1; }
                if self.nparams < MAX_PARAMS { self.nparams += 1; }
                return;
            }
            b'?' | b'>' | b'=' | b'<' => { self.private = true; return; }
            0x20..=0x2F => return, // intermedios (p. ej. «CSI ! p»)
            _ => {}
        }
        self.mode = Mode::Normal;
        self.wrap_pending = false;
        let (cols, rows) = (self.cols, self.rows);
        match b {
            b'A' => { let n = self.param(0, 1); self.y = self.y.saturating_sub(n).max(if self.y >= self.up { self.up } else { 0 }); }
            b'B' => { let n = self.param(0, 1); let lim = if self.y <= self.down { self.down } else { rows - 1 }; self.y = (self.y + n).min(lim); }
            b'C' => { let n = self.param(0, 1); self.x = (self.x + n).min(cols - 1); }
            b'D' => { let n = self.param(0, 1); self.x = self.x.saturating_sub(n); }
            b'E' => { let n = self.param(0, 1); self.y = (self.y + n).min(rows - 1); self.x = 0; }
            b'F' => { let n = self.param(0, 1); self.y = self.y.saturating_sub(n); self.x = 0; }
            b'G' | b'`' => { self.x = (self.param(0, 1) - 1).min(cols - 1); }
            b'd' => { self.y = (self.param(0, 1) - 1).min(rows - 1); }
            b'H' | b'f' => {
                self.y = (self.param(0, 1) - 1).min(rows - 1);
                self.x = (self.param(1, 1) - 1).min(cols - 1);
            }
            b'J' => match if self.nparams > 0 { self.params[0] } else { 0 } {
                0 => { self.erase_line(self.y, self.x, cols); for f in self.y + 1..rows { self.erase_line(f, 0, cols); } }
                1 => { for f in 0..self.y { self.erase_line(f, 0, cols); } self.erase_line(self.y, 0, self.x + 1); }
                _ => { for f in 0..rows { self.erase_line(f, 0, cols); } }
            },
            b'K' => match if self.nparams > 0 { self.params[0] } else { 0 } {
                0 => self.erase_line(self.y, self.x, cols),
                1 => self.erase_line(self.y, 0, self.x + 1),
                _ => self.erase_line(self.y, 0, cols),
            },
            b'X' => { let n = self.param(0, 1); let x = self.x; self.erase_line(self.y, x, (x + n).min(cols)); }
            b'@' => { let n = self.param(0, 1); self.insert_cells(n); }
            b'P' => { let n = self.param(0, 1); self.erase_cells(n); }
            b'L' => { let n = self.param(0, 1); if self.y >= self.up && self.y <= self.down { for _ in 0..n.min(rows) { self.scroll_down(self.y, self.down); } } }
            b'M' => { let n = self.param(0, 1); if self.y >= self.up && self.y <= self.down { for _ in 0..n.min(rows) { self.scroll_up(self.y, self.down); } } }
            b'S' => { let n = self.param(0, 1); for _ in 0..n.min(rows) { self.scroll_up(self.up, self.down); } }
            b'T' => { if !self.private { let n = self.param(0, 1); for _ in 0..n.min(rows) { self.scroll_down(self.up, self.down); } } }
            b'b' => { let n = self.param(0, 1).min(cols * rows); let ch = self.last; for _ in 0..n { self.print(ch); } }
            b'm' => if !self.private { self.sgr() },
            b'r' => if !self.private {
                let a = self.param(0, 1) - 1;
                let z = self.param(1, rows) - 1;
                if a < z && z < rows { self.up = a; self.down = z; } else { self.up = 0; self.down = rows - 1; }
                self.x = 0; self.y = 0;
            },
            b's' => self.save(),
            b'u' => self.restore(),
            b'h' | b'l' => if self.private { self.private_modes(b == b'h') },
            b'n' => if !self.private && self.param(0, 0) == 6 {
                let r = alloc::format!("\x1b[{};{}R", self.y + 1, self.x + 1);
                self.reply.extend_from_slice(r.as_bytes());
            } else if !self.private && self.param(0, 0) == 5 {
                self.reply.extend_from_slice(b"\x1b[0n");
            },
            b'c' => if !self.private { self.reply.extend_from_slice(b"\x1b[?62;22c"); },
            _ => {} // 't' (ventana), 'q' (cursor), 'p'...
        }
    }

    fn private_modes(&mut self, activate: bool) {
        for i in 0..self.nparams.max(1) {
            match self.params[i] {
                1 => self.app_cursor = activate,
                7 => self.autoajuste = activate,
                25 => self.cursor_visible = activate,
                47 | 1047 | 1049 => self.alternate_screen(activate),
                _ => {}
            }
        }
    }

    fn alternate_screen(&mut self, activate: bool) {
        if activate {
            if self.alternate.is_none() {
                let copy = core::mem::replace(&mut self.cells, vec![Cell::blank(BG_DEF); self.rows * self.cols]);
                self.alternate = Some((copy, self.x, self.y));
            }
        } else if let Some((cel, x, y)) = self.alternate.take() {
            self.cells = cel;
            self.x = x.min(self.cols - 1);
            self.y = y.min(self.rows - 1);
        }
        for p in self.wrapped.iter_mut() { *p = false; }
    }

    fn sgr(&mut self) {
        if self.nparams == 0 { self.fg = FG_DEF; self.bg = BG_DEF; self.bold = false; self.reverse = false; return; }
        let mut i = 0;
        while i < self.nparams {
            let p = self.params[i];
            match p {
                0 => { self.fg = FG_DEF; self.bg = BG_DEF; self.bold = false; self.reverse = false; }
                1 => self.bold = true,
                22 => self.bold = false,
                7 => self.reverse = true,
                27 => self.reverse = false,
                30..=37 => self.fg = PALETTE16[(p - 30) as usize],
                39 => self.fg = FG_DEF,
                40..=47 => self.bg = PALETTE16[(p - 40) as usize],
                49 => self.bg = BG_DEF,
                90..=97 => self.fg = PALETTE16[(p - 90 + 8) as usize],
                100..=107 => self.bg = PALETTE16[(p - 100 + 8) as usize],
                38 | 48 => {
                    let sig = |k: usize| if i + k < self.nparams { self.params[i + k] } else { 0 };
                    let color = if sig(1) == 5 {
                        let c = color256(sig(2));
                        i += 2; c
                    } else if sig(1) == 2 {
                        let (r, g, b) = (sig(2).min(255) as u32, sig(3).min(255) as u32, sig(4).min(255) as u32);
                        i += 4; (r << 16) | (g << 8) | b
                    } else if p == 38 { FG_DEF } else { BG_DEF };
                    if p == 38 { self.fg = color; } else { self.bg = color; }
                }
                _ => {}
            }
            i += 1;
        }
    }

    fn colors(&self) -> (u32, u32) {
        let mut fg = self.fg;
        if self.bold {
            if let Some(i) = PALETTE16[..8].iter().position(|&c| c == fg) { fg = PALETTE16[i + 8]; }
            else if fg == FG_DEF { fg = 0xFFFFFF; }
        }
        if self.reverse { (self.bg, fg) } else { (fg, self.bg) }
    }

    fn print(&mut self, mut b: u8) {
        if self.dec_graphics {
            b = match b {
                b'q' => b'-', b'x' => b'|',
                b'j' | b'k' | b'l' | b'm' | b'n' | b't' | b'u' | b'v' | b'w' => b'+',
                b'a' => b'#', b'`' => b'*', b'~' => b'o',
                other => other,
            };
        }
        if self.wrap_pending && self.autoajuste {
            self.wrap_pending = false;
            self.wrapped[self.y] = true;
            self.x = 0;
            self.newline();
        }
        let (fg, bg) = self.colors();
        let i = self.idx(self.x, self.y);
        self.cells[i] = Cell { ch: b, fg, bg };
        self.last = b;
        if self.x + 1 >= self.cols { self.wrap_pending = true; } else { self.x += 1; }
    }

    fn newline(&mut self) {
        if self.y == self.down { self.scroll_up(self.up, self.down); } else if self.y + 1 < self.rows { self.y += 1; }
    }

    fn reverse_index(&mut self) {
        if self.y == self.up { self.scroll_down(self.up, self.down); } else if self.y > 0 { self.y -= 1; }
    }

    fn scroll_up(&mut self, from: usize, until: usize) {
        let (cols, bg) = (self.cols, self.bg);
        if from == 0 && until + 1 == self.rows { self.scrolled = self.scrolled.saturating_add(1); }
        self.cells.copy_within((from + 1) * cols..(until + 1) * cols, from * cols);
        for c in &mut self.cells[until * cols..(until + 1) * cols] { *c = Cell::blank(bg); }
        self.wrapped.copy_within(from + 1..until + 1, from);
        self.wrapped[until] = false;
    }

    fn scroll_down(&mut self, from: usize, until: usize) {
        let (cols, bg) = (self.cols, self.bg);
        self.cells.copy_within(from * cols..until * cols, (from + 1) * cols);
        for c in &mut self.cells[from * cols..(from + 1) * cols] { *c = Cell::blank(bg); }
        self.wrapped.copy_within(from..until, from + 1);
        self.wrapped[from] = false;
    }

    fn erase_line(&mut self, y: usize, x0: usize, x1: usize) {
        let bg = self.bg;
        for x in x0..x1.min(self.cols) {
            let i = self.idx(x, y);
            self.cells[i] = Cell::blank(bg);
        }
        if x1 >= self.cols { self.wrapped[y] = false; }
    }

    fn insert_cells(&mut self, n: usize) {
        let (y, x, cols, bg) = (self.y, self.x, self.cols, self.bg);
        let n = n.min(cols - x);
        let row = y * cols;
        self.cells.copy_within(row + x..row + cols - n, row + x + n);
        for c in &mut self.cells[row + x..row + x + n] { *c = Cell::blank(bg); }
    }

    fn erase_cells(&mut self, n: usize) {
        let (y, x, cols, bg) = (self.y, self.x, self.cols, self.bg);
        let n = n.min(cols - x);
        let row = y * cols;
        self.cells.copy_within(row + x + n..row + cols, row + x);
        for c in &mut self.cells[row + cols - n..row + cols] { *c = Cell::blank(bg); }
    }

    fn save(&mut self) {
        self.saved = (self.x, self.y, self.fg, self.bg, self.bold, self.reverse);
    }

    fn restore(&mut self) {
        let (x, y, fg, bg, n, inv) = self.saved;
        self.x = x.min(self.cols - 1);
        self.y = y.min(self.rows - 1);
        self.fg = fg; self.bg = bg; self.bold = n; self.reverse = inv;
        self.wrap_pending = false;
    }

    fn reset(&mut self) {
        self.fg = FG_DEF; self.bg = BG_DEF; self.bold = false; self.reverse = false;
        self.x = 0; self.y = 0; self.up = 0; self.down = self.rows - 1;
        self.autoajuste = true; self.cursor_visible = true; self.dec_graphics = false; self.app_cursor = false;
        for c in self.cells.iter_mut() { *c = Cell::blank(BG_DEF); }
        for p in self.wrapped.iter_mut() { *p = false; }
    }
}

/// [T-227] Caracteres de Windows-1252 en 0x80-0x9F (los huecos de la tabla, sin carácter).
const CP1252_HIGH: [char; 32] = [
    '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0',
    '\0', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
];

/// [T-227] El byte de Windows-1252 de un punto de código imprimible, si lo tiene.
pub fn cp1252_byte(code: u32) -> Option<u8> {
    if (0xA0..=0xFF).contains(&code) { return Some(code as u8); }
    let c = char::from_u32(code)?;
    if c == '\0' { return None; }
    CP1252_HIGH.iter().position(|&h| h == c).map(|i| 0x80 + i as u8)
}

/// [T-227] El carácter que guarda una celda (Windows-1252; ASCII y Latin-1 son el mismo código).
pub fn cp1252_char(b: u8) -> char {
    match b {
        0x80..=0x9F => match CP1252_HIGH[(b - 0x80) as usize] { '\0' => '?', c => c },
        _ => b as char,
    }
}

pub fn color256(n: u16) -> u32 {
    let n = n.min(255) as u32;
    match n {
        0..=15 => PALETTE16[n as usize],
        16..=231 => {
            let v = n - 16;
            let level = |k: u32| if k == 0 { 0 } else { 55 + 40 * k };
            (level(v / 36) << 16) | (level((v / 6) % 6) << 8) | level(v % 6)
        }
        _ => { let g = 8 + 10 * (n - 232); (g << 16) | (g << 8) | g }
    }
}
