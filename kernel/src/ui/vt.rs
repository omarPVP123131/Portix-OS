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
pub const MAX_FILAS: usize = 120;

pub const FG_DEF: u32 = 0x00c0_caf5;
pub const BG_DEF: u32 = 0x0016_161e;

/// Paleta xterm de 16 colores (normal + brillante).
pub const PALETA16: [u32; 16] = [
    0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5,
    0x666666, 0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Celda {
    pub ch: u8,
    pub fg: u32,
    pub bg: u32,
}

impl Celda {
    pub const fn vacia(bg: u32) -> Self { Celda { ch: b' ', fg: FG_DEF, bg } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// `Utf8(quedan, punto)`: bytes de continuación que faltan y el punto de código acumulado.
enum Modo { Normal, Esc, Csi, Osc, OscEsc, Charset, Utf8(u8, u32) }

/// Teclas que no son un byte (códigos ≥ 0x100 de `portix_rt::gfx::poll_tecla`).
pub mod teclas {
    pub const ARRIBA: u32 = 0x101;
    pub const ABAJO: u32 = 0x102;
    pub const IZQUIERDA: u32 = 0x103;
    pub const DERECHA: u32 = 0x104;
    pub const INICIO: u32 = 0x105;
    pub const FIN: u32 = 0x106;
    pub const REPAG: u32 = 0x107;
    pub const AVPAG: u32 = 0x108;
    pub const INSERTAR: u32 = 0x109;
    pub const SUPRIMIR: u32 = 0x10A;
    /// F1 = 0x111 … F12 = 0x11C.
    pub const F1: u32 = 0x111;
    pub const F12: u32 = 0x11C;
}

/// Bytes que una tecla manda al maestro del pty, como xterm. `cursor_aplicacion` es el modo
/// DECCKM (?1h): con él las flechas van como `ESC O A` en vez de `ESC [ A`. Intro manda CR (el
/// pty lo convierte en LF con ICRNL; nano lo quiere así) y Retroceso manda DEL (VERASE).
pub fn tecla(codigo: u32, cursor_aplicacion: bool, sal: &mut Vec<u8>) {
    use teclas::*;
    let csi_o = |sal: &mut Vec<u8>, letra: u8| {
        sal.extend_from_slice(if cursor_aplicacion { b"\x1bO" } else { b"\x1b[" });
        sal.push(letra);
    };
    match codigo {
        0x0A | 0x0D => sal.push(b'\r'),
        0x08 => sal.push(0x7F),
        0..=0x7F => sal.push(codigo as u8),
        // [T-229] á, ñ, ¿… (Latin-1, como en Unicode): al programa le llegan en UTF-8.
        0x80..=0xFF => sal.extend_from_slice(&[0xC0 | (codigo >> 6) as u8, 0x80 | (codigo & 0x3F) as u8]),
        ARRIBA => csi_o(sal, b'A'),
        ABAJO => csi_o(sal, b'B'),
        DERECHA => csi_o(sal, b'C'),
        IZQUIERDA => csi_o(sal, b'D'),
        INICIO => csi_o(sal, b'H'),
        FIN => csi_o(sal, b'F'),
        INSERTAR => sal.extend_from_slice(b"\x1b[2~"),
        SUPRIMIR => sal.extend_from_slice(b"\x1b[3~"),
        REPAG => sal.extend_from_slice(b"\x1b[5~"),
        AVPAG => sal.extend_from_slice(b"\x1b[6~"),
        F1..=F12 => {
            const SEC: [&[u8]; 12] = [
                b"\x1bOP", b"\x1bOQ", b"\x1bOR", b"\x1bOS", b"\x1b[15~", b"\x1b[17~",
                b"\x1b[18~", b"\x1b[19~", b"\x1b[20~", b"\x1b[21~", b"\x1b[23~", b"\x1b[24~",
            ];
            sal.extend_from_slice(SEC[(codigo - F1) as usize]);
        }
        _ => {}
    }
}

pub struct Vt {
    pub cols: usize,
    pub filas: usize,
    /// Rejilla visible, fila a fila (`filas * cols`).
    pub celdas: Vec<Celda>,
    /// Con la pantalla alterna activa: la normal guardada y su cursor.
    alterna: Option<(Vec<Celda>, usize, usize)>,
    /// Fila partida por el autoajuste (su texto sigue en la siguiente).
    partida: Vec<bool>,
    pub x: usize,
    pub y: usize,
    ajuste_pendiente: bool,
    arriba: usize,
    abajo: usize,
    guardado: (usize, usize, u32, u32, bool, bool),
    fg: u32,
    bg: u32,
    negrita: bool,
    inverso: bool,
    pub cursor_visible: bool,
    /// DECCKM (?1h): las flechas van como `ESC O x`.
    pub cursor_aplicacion: bool,
    autoajuste: bool,
    lineas_dec: bool,
    ultimo: u8,
    modo: Modo,
    params: [u16; MAX_PARAMS],
    nparams: usize,
    privado: bool,
    /// Respuestas a los informes (CSI 6n…): el gestor las escribe en el maestro.
    respuesta: Vec<u8>,
    /// Líneas terminadas en la pantalla normal, sin espacios finales.
    lineas: Vec<Vec<u8>>,
    /// Sube con cada cambio de la rejilla: el gestor repinta cuando cambia.
    pub version: u64,
    /// Si es false no se guardan las líneas terminadas (la consola del núcleo no las lee).
    pub contar_lineas: bool,
    /// Veces que subió la pantalla entera (región completa) desde el último `tomar_subidas`.
    subidas: usize,
}

impl Vt {
    pub fn nuevo(filas: usize, cols: usize) -> Self {
        let filas = filas.clamp(1, MAX_FILAS);
        let cols = cols.clamp(2, MAX_COLS);
        Vt {
            cols, filas,
            celdas: vec![Celda::vacia(BG_DEF); filas * cols],
            alterna: None,
            partida: vec![false; filas],
            x: 0, y: 0, ajuste_pendiente: false,
            arriba: 0, abajo: filas - 1,
            guardado: (0, 0, FG_DEF, BG_DEF, false, false),
            fg: FG_DEF, bg: BG_DEF, negrita: false, inverso: false,
            cursor_visible: true, cursor_aplicacion: false, autoajuste: true, lineas_dec: false,
            ultimo: b' ', modo: Modo::Normal, params: [0; MAX_PARAMS], nparams: 0, privado: false,
            respuesta: Vec::new(), lineas: Vec::new(), version: 0,
            contar_lineas: true, subidas: 0,
        }
    }

    /// ¿Está activa la pantalla alterna (nano, less, vi)?
    pub fn en_alterna(&self) -> bool { self.alterna.is_some() }

    pub fn alimentar(&mut self, bytes: &[u8]) {
        for &b in bytes { self.byte(b); }
        self.version = self.version.wrapping_add(1);
    }

    pub fn tomar_respuesta(&mut self) -> Vec<u8> { core::mem::take(&mut self.respuesta) }

    pub fn tomar_lineas(&mut self) -> Vec<Vec<u8>> { core::mem::take(&mut self.lineas) }

    /// Cuántas veces subió la pantalla entera desde la última llamada (y vuelve a 0).
    pub fn tomar_subidas(&mut self) -> usize { core::mem::take(&mut self.subidas) }

    pub fn celda(&self, x: usize, y: usize) -> Celda { self.celdas[y * self.cols + x] }

    /// Texto de la fila `y`, sin espacios finales.
    pub fn texto_fila(&self, y: usize) -> Vec<u8> {
        let mut v: Vec<u8> = self.celdas[y * self.cols..(y + 1) * self.cols].iter().map(|c| c.ch).collect();
        while v.last() == Some(&b' ') { v.pop(); }
        v
    }

    /// Cambia el tamaño de la rejilla conservando lo que cabe, anclado abajo como xterm: si
    /// sobran filas por arriba se pierden las más viejas y el cursor sigue en su línea.
    pub fn redimensionar(&mut self, filas: usize, cols: usize) {
        let filas = filas.clamp(1, MAX_FILAS);
        let cols = cols.clamp(2, MAX_COLS);
        if filas == self.filas && cols == self.cols { return; }
        let recorte = (self.y + 1).saturating_sub(filas);
        let copiar = |viejas: &Vec<Celda>, fv: usize, cv: usize| {
            let mut nuevas = vec![Celda::vacia(BG_DEF); filas * cols];
            for y in 0..filas.min(fv.saturating_sub(recorte)) {
                for x in 0..cols.min(cv) { nuevas[y * cols + x] = viejas[(y + recorte) * cv + x]; }
            }
            nuevas
        };
        self.celdas = copiar(&self.celdas, self.filas, self.cols);
        if let Some((normal, x, y)) = self.alterna.take() {
            let n = copiar(&normal, self.filas, self.cols);
            self.alterna = Some((n, x.min(cols - 1), y.saturating_sub(recorte).min(filas - 1)));
        }
        self.partida = vec![false; filas];
        self.filas = filas;
        self.cols = cols;
        self.y = self.y.saturating_sub(recorte).min(filas - 1);
        self.x = self.x.min(cols - 1);
        self.arriba = 0;
        self.abajo = filas - 1;
        self.ajuste_pendiente = false;
        self.version = self.version.wrapping_add(1);
    }

    fn idx(&self, x: usize, y: usize) -> usize { y * self.cols + x }

    fn byte(&mut self, b: u8) {
        match self.modo {
            Modo::Normal => self.normal(b),
            Modo::Esc => self.esc(b),
            Modo::Csi => self.csi(b),
            Modo::Osc => {
                if b == 0x07 { self.modo = Modo::Normal; } else if b == 0x1B { self.modo = Modo::OscEsc; }
            }
            Modo::OscEsc => { self.modo = if b == b'\\' { Modo::Normal } else { Modo::Osc }; }
            Modo::Charset => { self.lineas_dec = b == b'0'; self.modo = Modo::Normal; }
            Modo::Utf8(resto, code) => {
                if b & 0xC0 != 0x80 { self.modo = Modo::Normal; self.normal(b); return; }
                let code = (code << 6) | (b & 0x3F) as u32;
                if resto <= 1 {
                    self.modo = Modo::Normal;
                    // [T-227] La rejilla guarda bytes: los de Windows-1252, y '?' lo que no cabe.
                    self.imprimir(cp1252_byte(code).unwrap_or(b'?'));
                } else {
                    self.modo = Modo::Utf8(resto - 1, code);
                }
            }
        }
    }

    fn normal(&mut self, b: u8) {
        match b {
            0x1B => self.modo = Modo::Esc,
            b'\r' => { self.x = 0; self.ajuste_pendiente = false; }
            b'\n' | 0x0B | 0x0C => {
                // La línea termina aquí: la cuenta de la serie la recoge entera (con las filas
                // que el autoajuste partió) antes de bajar.
                if self.alterna.is_none() && self.contar_lineas { self.recoger_linea(); }
                self.ajuste_pendiente = false;
                self.salto_linea();
            }
            0x08 => {
                if self.ajuste_pendiente { self.ajuste_pendiente = false; } else if self.x > 0 { self.x -= 1; }
            }
            b'\t' => { let n = ((self.x / 8) + 1) * 8; self.x = n.min(self.cols - 1); }
            0x07 | 0x00 | 0x0E | 0x0F | 0x7F => {}
            0x20..=0x7E => self.imprimir(b),
            0xC0..=0xDF => self.modo = Modo::Utf8(1, (b & 0x1F) as u32),
            0xE0..=0xEF => self.modo = Modo::Utf8(2, (b & 0x0F) as u32),
            0xF0..=0xF7 => self.modo = Modo::Utf8(3, (b & 0x07) as u32),
            _ => {}
        }
    }

    fn recoger_linea(&mut self) {
        let mut desde = self.y;
        while desde > 0 && self.partida[desde - 1] { desde -= 1; }
        let mut linea = Vec::new();
        for f in desde..=self.y {
            let mut t: Vec<u8> = self.celdas[f * self.cols..(f + 1) * self.cols].iter().map(|c| c.ch).collect();
            if f < self.y {
                linea.extend_from_slice(&t);
            } else {
                while t.last() == Some(&b' ') { t.pop(); }
                linea.extend_from_slice(&t);
            }
            self.partida[f] = false;
        }
        self.lineas.push(linea);
    }

    fn esc(&mut self, b: u8) {
        self.modo = Modo::Normal;
        match b {
            b'[' => { self.modo = Modo::Csi; self.nparams = 0; self.params = [0; MAX_PARAMS]; self.privado = false; }
            b']' | b'P' | b'_' | b'^' => self.modo = Modo::Osc,
            b'(' | b')' | b'*' | b'+' => self.modo = Modo::Charset,
            b'7' => self.guardar(),
            b'8' => self.restaurar(),
            b'D' => self.salto_linea(),
            b'E' => { self.x = 0; self.salto_linea(); }
            b'M' => self.indice_inverso(),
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
            b'?' | b'>' | b'=' | b'<' => { self.privado = true; return; }
            0x20..=0x2F => return, // intermedios (p. ej. «CSI ! p»)
            _ => {}
        }
        self.modo = Modo::Normal;
        self.ajuste_pendiente = false;
        let (cols, filas) = (self.cols, self.filas);
        match b {
            b'A' => { let n = self.param(0, 1); self.y = self.y.saturating_sub(n).max(if self.y >= self.arriba { self.arriba } else { 0 }); }
            b'B' => { let n = self.param(0, 1); let lim = if self.y <= self.abajo { self.abajo } else { filas - 1 }; self.y = (self.y + n).min(lim); }
            b'C' => { let n = self.param(0, 1); self.x = (self.x + n).min(cols - 1); }
            b'D' => { let n = self.param(0, 1); self.x = self.x.saturating_sub(n); }
            b'E' => { let n = self.param(0, 1); self.y = (self.y + n).min(filas - 1); self.x = 0; }
            b'F' => { let n = self.param(0, 1); self.y = self.y.saturating_sub(n); self.x = 0; }
            b'G' | b'`' => { self.x = (self.param(0, 1) - 1).min(cols - 1); }
            b'd' => { self.y = (self.param(0, 1) - 1).min(filas - 1); }
            b'H' | b'f' => {
                self.y = (self.param(0, 1) - 1).min(filas - 1);
                self.x = (self.param(1, 1) - 1).min(cols - 1);
            }
            b'J' => match if self.nparams > 0 { self.params[0] } else { 0 } {
                0 => { self.borrar_linea(self.y, self.x, cols); for f in self.y + 1..filas { self.borrar_linea(f, 0, cols); } }
                1 => { for f in 0..self.y { self.borrar_linea(f, 0, cols); } self.borrar_linea(self.y, 0, self.x + 1); }
                _ => { for f in 0..filas { self.borrar_linea(f, 0, cols); } }
            },
            b'K' => match if self.nparams > 0 { self.params[0] } else { 0 } {
                0 => self.borrar_linea(self.y, self.x, cols),
                1 => self.borrar_linea(self.y, 0, self.x + 1),
                _ => self.borrar_linea(self.y, 0, cols),
            },
            b'X' => { let n = self.param(0, 1); let x = self.x; self.borrar_linea(self.y, x, (x + n).min(cols)); }
            b'@' => { let n = self.param(0, 1); self.insertar_celdas(n); }
            b'P' => { let n = self.param(0, 1); self.borrar_celdas(n); }
            b'L' => { let n = self.param(0, 1); if self.y >= self.arriba && self.y <= self.abajo { for _ in 0..n.min(filas) { self.desplazar_abajo(self.y, self.abajo); } } }
            b'M' => { let n = self.param(0, 1); if self.y >= self.arriba && self.y <= self.abajo { for _ in 0..n.min(filas) { self.desplazar_arriba(self.y, self.abajo); } } }
            b'S' => { let n = self.param(0, 1); for _ in 0..n.min(filas) { self.desplazar_arriba(self.arriba, self.abajo); } }
            b'T' => { if !self.privado { let n = self.param(0, 1); for _ in 0..n.min(filas) { self.desplazar_abajo(self.arriba, self.abajo); } } }
            b'b' => { let n = self.param(0, 1).min(cols * filas); let ch = self.ultimo; for _ in 0..n { self.imprimir(ch); } }
            b'm' => if !self.privado { self.sgr() },
            b'r' => if !self.privado {
                let a = self.param(0, 1) - 1;
                let z = self.param(1, filas) - 1;
                if a < z && z < filas { self.arriba = a; self.abajo = z; } else { self.arriba = 0; self.abajo = filas - 1; }
                self.x = 0; self.y = 0;
            },
            b's' => self.guardar(),
            b'u' => self.restaurar(),
            b'h' | b'l' => if self.privado { self.modos_privados(b == b'h') },
            b'n' => if !self.privado && self.param(0, 0) == 6 {
                let r = alloc::format!("\x1b[{};{}R", self.y + 1, self.x + 1);
                self.respuesta.extend_from_slice(r.as_bytes());
            } else if !self.privado && self.param(0, 0) == 5 {
                self.respuesta.extend_from_slice(b"\x1b[0n");
            },
            b'c' => if !self.privado { self.respuesta.extend_from_slice(b"\x1b[?62;22c"); },
            _ => {} // 't' (ventana), 'q' (cursor), 'p'...
        }
    }

    fn modos_privados(&mut self, activar: bool) {
        for i in 0..self.nparams.max(1) {
            match self.params[i] {
                1 => self.cursor_aplicacion = activar,
                7 => self.autoajuste = activar,
                25 => self.cursor_visible = activar,
                47 | 1047 | 1049 => self.pantalla_alterna(activar),
                _ => {}
            }
        }
    }

    fn pantalla_alterna(&mut self, activar: bool) {
        if activar {
            if self.alterna.is_none() {
                let copia = core::mem::replace(&mut self.celdas, vec![Celda::vacia(BG_DEF); self.filas * self.cols]);
                self.alterna = Some((copia, self.x, self.y));
            }
        } else if let Some((cel, x, y)) = self.alterna.take() {
            self.celdas = cel;
            self.x = x.min(self.cols - 1);
            self.y = y.min(self.filas - 1);
        }
        for p in self.partida.iter_mut() { *p = false; }
    }

    fn sgr(&mut self) {
        if self.nparams == 0 { self.fg = FG_DEF; self.bg = BG_DEF; self.negrita = false; self.inverso = false; return; }
        let mut i = 0;
        while i < self.nparams {
            let p = self.params[i];
            match p {
                0 => { self.fg = FG_DEF; self.bg = BG_DEF; self.negrita = false; self.inverso = false; }
                1 => self.negrita = true,
                22 => self.negrita = false,
                7 => self.inverso = true,
                27 => self.inverso = false,
                30..=37 => self.fg = PALETA16[(p - 30) as usize],
                39 => self.fg = FG_DEF,
                40..=47 => self.bg = PALETA16[(p - 40) as usize],
                49 => self.bg = BG_DEF,
                90..=97 => self.fg = PALETA16[(p - 90 + 8) as usize],
                100..=107 => self.bg = PALETA16[(p - 100 + 8) as usize],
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

    fn colores(&self) -> (u32, u32) {
        let mut fg = self.fg;
        if self.negrita {
            if let Some(i) = PALETA16[..8].iter().position(|&c| c == fg) { fg = PALETA16[i + 8]; }
            else if fg == FG_DEF { fg = 0xFFFFFF; }
        }
        if self.inverso { (self.bg, fg) } else { (fg, self.bg) }
    }

    fn imprimir(&mut self, mut b: u8) {
        if self.lineas_dec {
            b = match b {
                b'q' => b'-', b'x' => b'|',
                b'j' | b'k' | b'l' | b'm' | b'n' | b't' | b'u' | b'v' | b'w' => b'+',
                b'a' => b'#', b'`' => b'*', b'~' => b'o',
                otro => otro,
            };
        }
        if self.ajuste_pendiente && self.autoajuste {
            self.ajuste_pendiente = false;
            self.partida[self.y] = true;
            self.x = 0;
            self.salto_linea();
        }
        let (fg, bg) = self.colores();
        let i = self.idx(self.x, self.y);
        self.celdas[i] = Celda { ch: b, fg, bg };
        self.ultimo = b;
        if self.x + 1 >= self.cols { self.ajuste_pendiente = true; } else { self.x += 1; }
    }

    fn salto_linea(&mut self) {
        if self.y == self.abajo { self.desplazar_arriba(self.arriba, self.abajo); } else if self.y + 1 < self.filas { self.y += 1; }
    }

    fn indice_inverso(&mut self) {
        if self.y == self.arriba { self.desplazar_abajo(self.arriba, self.abajo); } else if self.y > 0 { self.y -= 1; }
    }

    fn desplazar_arriba(&mut self, desde: usize, hasta: usize) {
        let (cols, bg) = (self.cols, self.bg);
        if desde == 0 && hasta + 1 == self.filas { self.subidas = self.subidas.saturating_add(1); }
        self.celdas.copy_within((desde + 1) * cols..(hasta + 1) * cols, desde * cols);
        for c in &mut self.celdas[hasta * cols..(hasta + 1) * cols] { *c = Celda::vacia(bg); }
        self.partida.copy_within(desde + 1..hasta + 1, desde);
        self.partida[hasta] = false;
    }

    fn desplazar_abajo(&mut self, desde: usize, hasta: usize) {
        let (cols, bg) = (self.cols, self.bg);
        self.celdas.copy_within(desde * cols..hasta * cols, (desde + 1) * cols);
        for c in &mut self.celdas[desde * cols..(desde + 1) * cols] { *c = Celda::vacia(bg); }
        self.partida.copy_within(desde..hasta, desde + 1);
        self.partida[desde] = false;
    }

    fn borrar_linea(&mut self, y: usize, x0: usize, x1: usize) {
        let bg = self.bg;
        for x in x0..x1.min(self.cols) {
            let i = self.idx(x, y);
            self.celdas[i] = Celda::vacia(bg);
        }
        if x1 >= self.cols { self.partida[y] = false; }
    }

    fn insertar_celdas(&mut self, n: usize) {
        let (y, x, cols, bg) = (self.y, self.x, self.cols, self.bg);
        let n = n.min(cols - x);
        let fila = y * cols;
        self.celdas.copy_within(fila + x..fila + cols - n, fila + x + n);
        for c in &mut self.celdas[fila + x..fila + x + n] { *c = Celda::vacia(bg); }
    }

    fn borrar_celdas(&mut self, n: usize) {
        let (y, x, cols, bg) = (self.y, self.x, self.cols, self.bg);
        let n = n.min(cols - x);
        let fila = y * cols;
        self.celdas.copy_within(fila + x + n..fila + cols, fila + x);
        for c in &mut self.celdas[fila + cols - n..fila + cols] { *c = Celda::vacia(bg); }
    }

    fn guardar(&mut self) {
        self.guardado = (self.x, self.y, self.fg, self.bg, self.negrita, self.inverso);
    }

    fn restaurar(&mut self) {
        let (x, y, fg, bg, n, inv) = self.guardado;
        self.x = x.min(self.cols - 1);
        self.y = y.min(self.filas - 1);
        self.fg = fg; self.bg = bg; self.negrita = n; self.inverso = inv;
        self.ajuste_pendiente = false;
    }

    fn reset(&mut self) {
        self.fg = FG_DEF; self.bg = BG_DEF; self.negrita = false; self.inverso = false;
        self.x = 0; self.y = 0; self.arriba = 0; self.abajo = self.filas - 1;
        self.autoajuste = true; self.cursor_visible = true; self.lineas_dec = false; self.cursor_aplicacion = false;
        for c in self.celdas.iter_mut() { *c = Celda::vacia(BG_DEF); }
        for p in self.partida.iter_mut() { *p = false; }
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
        0..=15 => PALETA16[n as usize],
        16..=231 => {
            let v = n - 16;
            let nivel = |k: u32| if k == 0 { 0 } else { 55 + 40 * k };
            (nivel(v / 36) << 16) | (nivel((v / 6) % 6) << 8) | nivel(v % 6)
        }
        _ => { let g = 8 + 10 * (n - 232); (g << 16) | (g << 8) | g }
    }
}
