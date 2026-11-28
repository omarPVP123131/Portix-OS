// ui/terminal_r3.rs — Terminal REAL del escritorio para programas Ring 3.
//
// [TERM-R3] Hasta v2.0.0 la ventana «Terminal» del escritorio era una consola
// simulada dentro del núcleo (terminal_exec.rs): no ejecutaba ELF y la salida
// de los programas de usuario (fd 1/2) sólo llegaba al puerto serie. Este
// módulo convierte el framebuffer en un terminal tipo xterm mientras un
// programa de usuario lanzado desde el escritorio está en primer plano:
//
//   * sys_write(1|2) entrega los bytes a `escribir()` (además del serie, que
//     la suite sigue leyendo) y aquí se interpretan como VT100/xterm: CSI de
//     cursor, borrado, regiones de desplazamiento, SGR de 16/256/24 bits,
//     pantalla alternativa (?1049), REP, juego de líneas DEC, OSC ignorado.
//     Es lo que necesitan readline (bash) y ncurses (nano) con
//     TERM=xterm-256color, que es el TERM del entorno de arranque.
//   * El teclado PS/2 llega por el camino de siempre (IRQ1 → anillo Ring 3 →
//     sys_read_stdin); con la sesión activa las teclas especiales se traducen
//     a secuencias xterm (flechas, Inicio/Fin, Supr, RePág/AvPág, F1–F4) y la
//     disciplina canónica (eco, borrado, ^C/^Z/^D) la aplica syscall/mod.rs.
//   * TIOCGWINSZ devuelve el tamaño real de la rejilla.
//
// La sesión es bloqueante, igual que `run` en la consola del núcleo: el bucle
// del escritorio queda detenido dentro de `sesion()` hasta que el proceso
// termina (`exit` en bash) y entonces se repinta el escritorio entero.

use alloc::vec;
use alloc::vec::Vec;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::arch::spinlock::Spinlock;
use crate::graphics::driver::framebuffer::{Color, Console};

const CEL_W: usize = 8;
const CEL_H: usize = 16;
const BARRA_H: usize = 16;
const MAX_COLS: usize = 200;
const MAX_FILAS: usize = 80;
const MAX_PARAMS: usize = 16;

const FG_DEF: u32 = 0x00D0_D4DA;
const BG_DEF: u32 = 0x0010_141A;
const BARRA_BG: u32 = 0x0024_3B55;
const BARRA_FG: u32 = 0x00FF_FFFF;

/// Paleta xterm de 16 colores (normal + brillante).
const PALETA16: [u32; 16] = [
    0x000000, 0xCD3131, 0x0DBC79, 0xE5E510, 0x2472C8, 0xBC3FBC, 0x11A8CD, 0xE5E5E5,
    0x666666, 0xF14C4C, 0x23D18B, 0xF5F543, 0x3B8EEA, 0xD670D6, 0x29B8DB, 0xFFFFFF,
];

static ACTIVA: AtomicBool = AtomicBool::new(false);
/// DECCKM: con el modo «cursor de aplicación» las flechas son ESC O x.
static CURSOR_APLICACION: AtomicBool = AtomicBool::new(false);
static ESTADO: Spinlock<Option<Vt>> = Spinlock::new(None);

#[derive(Clone, Copy, PartialEq)]
struct Celda { ch: u8, fg: u32, bg: u32 }

impl Celda {
    const fn vacia(bg: u32) -> Self { Celda { ch: b' ', fg: FG_DEF, bg } }
}

#[derive(Clone, Copy, PartialEq)]
enum Modo { Normal, Esc, Csi, Osc, OscEsc, Charset, Utf8(u8) }

struct Vt {
    consola: *mut Console,
    cols: usize,
    filas: usize,
    origen_y: usize,
    celdas: Vec<Celda>,
    alterna: Option<(Vec<Celda>, usize, usize)>,
    x: usize,
    y: usize,
    ajuste_pendiente: bool,
    guardado: (usize, usize, u32, u32, bool, bool),
    arriba: usize,
    abajo: usize,
    fg: u32,
    bg: u32,
    negrita: bool,
    inverso: bool,
    cursor_visible: bool,
    autoajuste: bool,
    lineas_dec: bool,
    ultimo: u8,
    modo: Modo,
    params: [u16; MAX_PARAMS],
    nparams: usize,
    privado: bool,
    cursor_pintado: Option<(usize, usize)>,
    titulo: String,
    sucio_total: bool,
    onlcr: bool,
}

unsafe impl Send for Vt {}

// ── API pública ─────────────────────────────────────────────────────────────

/// ¿Hay un programa de usuario en primer plano sobre el terminal del escritorio?
#[inline]
pub fn activa() -> bool { ACTIVA.load(Ordering::Acquire) }

pub fn cursor_aplicacion() -> bool { CURSOR_APLICACION.load(Ordering::Relaxed) }

/// Tamaño de la rejilla (filas, columnas) para TIOCGWINSZ.
pub fn tamano() -> Option<(u16, u16)> {
    if !activa() { return None; }
    let g = ESTADO.lock();
    g.as_ref().map(|vt| (vt.filas as u16, vt.cols as u16))
}

/// Entrada de sys_write(1|2) y del eco de la disciplina de línea.
pub fn escribir(bytes: &[u8]) {
    if !activa() { return; }
    let mut g = ESTADO.lock();
    if let Some(vt) = g.as_mut() {
        for &b in bytes { vt.byte(b); }
        vt.presentar();
    }
}

/// Igual que `escribir`, pero sin esperar: desde la IRQ del temporizador
/// (eco de ^C mientras corre `sleep`). Devuelve `false` si el terminal estaba
/// ocupado y el llamante debe reintentar más tarde.
pub fn escribir_si_libre(bytes: &[u8]) -> bool {
    if !activa() { return true; }
    let Some(mut g) = ESTADO.try_lock() else { return false };
    if let Some(vt) = g.as_mut() {
        for &b in bytes { vt.byte(b); }
        vt.presentar();
    }
    true
}

/// Lanza `comando` (p. ej. "bash" o "nano /root/hola.c") en Ring 3 con el
/// framebuffer como terminal. Bloquea hasta que el proceso termina.
/// Devuelve `false` si el ejecutable no existe en /bin, /usr/bin ni /usr/local/bin.
pub fn sesion(c: &mut Console, comando: &str, cwd: &str) -> bool {
    let comando = comando.trim();
    let nombre = comando.split_whitespace().next().unwrap_or("");
    if nombre.is_empty() { return false; }
    let pid = if nombre.starts_with('/') {
        crate::elf::elf_load_from_path_and_create_args(nombre, nombre.rsplit('/').next().unwrap_or(nombre), comando)
    } else {
        ["/bin/", "/usr/bin/", "/usr/local/bin/"].iter().find_map(|dir| {
            let ruta = alloc::format!("{}{}", dir, nombre);
            if !crate::drivers::storage::vfs::es_ruta_fs(&ruta) { return None; }
            crate::elf::elf_load_from_path_and_create_args(&ruta, nombre, comando)
        })
    };
    let Some(pid) = pid else {
        crate::drivers::serial::write_str("[TERM-R3] no se encontro el ejecutable: ");
        crate::drivers::serial::write_str(nombre);
        crate::drivers::serial::write_str("\n");
        return false;
    };

    crate::process::with_process_mut(pid, |p| {
        let b = cwd.as_bytes();
        let l = b.len().min(p.cwd.len());
        p.cwd[..l].copy_from_slice(&b[..l]);
        p.cwd_len = l;
    });

    iniciar(c, comando);
    crate::drivers::serial::write_str("[TERM-R3] sesion de escritorio: '");
    crate::drivers::serial::write_str(comando);
    crate::drivers::serial::write_str("' PID ");
    crate::drivers::serial::write_usize(pid as usize);
    crate::drivers::serial::write_str("\n");

    crate::process::set_current(pid);
    crate::process::set_fg_pgid(pid);
    let d_cgn = crate::arch::bkl::soltar_todo();
    unsafe { crate::arch::ring3::enter_ring3_asm(); }
    crate::arch::bkl::retomar(d_cgn);
    crate::process::set_fg_pgid(0);

    terminar();
    crate::drivers::serial::write_str("[TERM-R3] sesion terminada; de vuelta al escritorio\n");
    let _ = crate::drivers::storage::vfs::con_fs("/", |fs| fs.sincronizar());
    true
}

// ── Ciclo de vida ───────────────────────────────────────────────────────────

fn iniciar(c: &mut Console, comando: &str) {
    let w = c.width();
    let h = c.height();
    let cols = (w / CEL_W).clamp(20, MAX_COLS);
    let filas = (h.saturating_sub(BARRA_H) / CEL_H).clamp(5, MAX_FILAS);
    let mut vt = Vt {
        consola: c as *mut Console,
        cols, filas,
        origen_y: BARRA_H,
        celdas: vec![Celda::vacia(BG_DEF); cols * filas],
        alterna: None,
        x: 0, y: 0,
        ajuste_pendiente: false,
        guardado: (0, 0, FG_DEF, BG_DEF, false, false),
        arriba: 0, abajo: filas - 1,
        fg: FG_DEF, bg: BG_DEF,
        negrita: false, inverso: false,
        cursor_visible: true, autoajuste: true, lineas_dec: false,
        ultimo: b' ',
        modo: Modo::Normal,
        params: [0; MAX_PARAMS], nparams: 0, privado: false,
        cursor_pintado: None,
        titulo: alloc::format!("Portix OS  |  {}  |  escribe 'exit' para volver al escritorio", comando),
        sucio_total: true,
        onlcr: crate::syscall::consola_onlcr(),
    };
    c.fill_rect(0, 0, w, h, Color(BG_DEF));
    vt.pintar_barra();
    vt.presentar();
    *ESTADO.lock() = Some(vt);
    CURSOR_APLICACION.store(false, Ordering::Relaxed);
    // El anillo Ring 3 acumula TODO lo tecleado en el escritorio: se descarta
    // para que bash no reciba como orden lo que se escribió antes.
    crate::syscall::vaciar_stdin();
    ACTIVA.store(true, Ordering::Release);
}

fn terminar() {
    ACTIVA.store(false, Ordering::Release);
    CURSOR_APLICACION.store(false, Ordering::Relaxed);
    *ESTADO.lock() = None;
    // Lo tecleado durante la sesión también quedó en el anillo del escritorio.
    while crate::arch::isr_handlers::pop_scancode().is_some() {}
    crate::syscall::vaciar_stdin();
}

// ── Intérprete VT ───────────────────────────────────────────────────────────

impl Vt {
    #[inline]
    fn c(&mut self) -> &mut Console { unsafe { &mut *self.consola } }

    fn idx(&self, x: usize, y: usize) -> usize { y * self.cols + x }

    fn byte(&mut self, b: u8) {
        match self.modo {
            Modo::Normal => self.normal(b),
            Modo::Esc => self.esc(b),
            Modo::Csi => self.csi(b),
            Modo::Osc => {
                if b == 0x07 { self.modo = Modo::Normal; }
                else if b == 0x1B { self.modo = Modo::OscEsc; }
            }
            Modo::OscEsc => { self.modo = if b == b'\\' { Modo::Normal } else { Modo::Osc }; }
            Modo::Charset => { self.lineas_dec = b == b'0'; self.modo = Modo::Normal; }
            Modo::Utf8(resto) => {
                if b & 0xC0 != 0x80 { self.modo = Modo::Normal; self.normal(b); return; }
                if resto <= 1 { self.modo = Modo::Normal; self.imprimir(b'?'); }
                else { self.modo = Modo::Utf8(resto - 1); }
            }
        }
    }

    fn normal(&mut self, b: u8) {
        match b {
            0x1B => { self.modo = Modo::Esc; }
            b'\r' => { self.x = 0; self.ajuste_pendiente = false; }
            b'\n' | 0x0B | 0x0C => {
                if self.onlcr { self.x = 0; }
                self.ajuste_pendiente = false;
                self.salto_linea();
            }
            0x08 => {
                if self.ajuste_pendiente { self.ajuste_pendiente = false; }
                else if self.x > 0 { self.x -= 1; }
            }
            b'\t' => {
                let n = ((self.x / 8) + 1) * 8;
                self.x = n.min(self.cols - 1);
            }
            0x07 | 0x00 | 0x0E | 0x0F | 0x7F => {}
            0x20..=0x7E => self.imprimir(b),
            0xC0..=0xDF => self.modo = Modo::Utf8(1),
            0xE0..=0xEF => self.modo = Modo::Utf8(2),
            0xF0..=0xF7 => self.modo = Modo::Utf8(3),
            _ => {}
        }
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
            b'L' => { let n = self.param(0, 1); if self.y >= self.arriba && self.y <= self.abajo { for _ in 0..n { self.desplazar_abajo(self.y, self.abajo); } } }
            b'M' => { let n = self.param(0, 1); if self.y >= self.arriba && self.y <= self.abajo { for _ in 0..n { self.desplazar_arriba(self.y, self.abajo); } } }
            b'S' => { let n = self.param(0, 1); for _ in 0..n { self.desplazar_arriba(self.arriba, self.abajo); } }
            b'T' => { if !self.privado { let n = self.param(0, 1); for _ in 0..n { self.desplazar_abajo(self.arriba, self.abajo); } } }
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
                crate::syscall::inyectar_stdin(r.as_bytes());
            } else if !self.privado && self.param(0, 0) == 5 {
                crate::syscall::inyectar_stdin(b"\x1b[0n");
            },
            b'c' => if !self.privado { crate::syscall::inyectar_stdin(b"\x1b[?62;22c"); },
            _ => {} // 't' (ventana), 'q' (cursor), 'p'...
        }
    }

    fn modos_privados(&mut self, activar: bool) {
        for i in 0..self.nparams.max(1) {
            match self.params[i] {
                1 => CURSOR_APLICACION.store(activar, Ordering::Relaxed),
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
                let copia = self.celdas.clone();
                self.alterna = Some((copia, self.x, self.y));
                let bg = BG_DEF;
                for c in self.celdas.iter_mut() { *c = Celda::vacia(bg); }
                self.sucio_total = true;
            }
        } else if let Some((cel, x, y)) = self.alterna.take() {
            self.celdas = cel;
            self.x = x; self.y = y;
            self.sucio_total = true;
        }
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
                    let color = if i + 2 < self.nparams + 1 && self.params.get(i + 1) == Some(&5) {
                        let c = color256(self.params.get(i + 2).copied().unwrap_or(0));
                        i += 2; c
                    } else if self.params.get(i + 1) == Some(&2) {
                        let r = self.params.get(i + 2).copied().unwrap_or(0).min(255) as u32;
                        let g = self.params.get(i + 3).copied().unwrap_or(0).min(255) as u32;
                        let b = self.params.get(i + 4).copied().unwrap_or(0).min(255) as u32;
                        i += 4; (r << 16) | (g << 8) | b
                    } else { if p == 38 { FG_DEF } else { BG_DEF } };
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
            self.x = 0;
            self.salto_linea();
        }
        let (fg, bg) = self.colores();
        let (x, y) = (self.x, self.y);
        let i = self.idx(x, y);
        self.celdas[i] = Celda { ch: b, fg, bg };
        self.pintar_celda(x, y);
        self.ultimo = b;
        if self.x + 1 >= self.cols { self.ajuste_pendiente = true; } else { self.x += 1; }
    }

    fn salto_linea(&mut self) {
        if self.y == self.abajo { self.desplazar_arriba(self.arriba, self.abajo); }
        else if self.y + 1 < self.filas { self.y += 1; }
    }

    fn indice_inverso(&mut self) {
        if self.y == self.arriba { self.desplazar_abajo(self.arriba, self.abajo); }
        else if self.y > 0 { self.y -= 1; }
    }

    fn desplazar_arriba(&mut self, desde: usize, hasta: usize) {
        let cols = self.cols;
        let bg = self.bg;
        // El cursor pintado se borra ANTES de mover píxeles: si no, su imagen
        // subiría una fila junto con el texto.
        if !self.sucio_total {
            if let Some((cx, cy)) = self.cursor_pintado.take() {
                if cx < cols && cy < self.filas {
                    let cel = self.celdas[self.idx(cx, cy)];
                    self.dibujar(cx, cy, cel, false);
                }
            }
        }
        self.celdas.copy_within((desde + 1) * cols..(hasta + 1) * cols, desde * cols);
        for c in &mut self.celdas[hasta * cols..(hasta + 1) * cols] { *c = Celda::vacia(bg); }
        if self.sucio_total { return; }
        // Camino rápido (bash: salida que avanza línea a línea): mover los
        // píxeles del backbuffer en vez de repintar cada celda.
        let y0 = self.origen_y + desde * CEL_H;
        let alto = (hasta - desde + 1) * CEL_H;
        let ancho = cols * CEL_W;
        let c = self.c();
        c.scroll_region_up(0, y0, ancho, alto, CEL_H, Color(bg));
        c.fill_rect(0, y0 + alto - CEL_H, ancho, CEL_H, Color(bg));
        c.fb_mut().dirty.mark(0, y0, ancho, alto);
    }

    fn desplazar_abajo(&mut self, desde: usize, hasta: usize) {
        let cols = self.cols;
        let bg = self.bg;
        self.celdas.copy_within(desde * cols..hasta * cols, (desde + 1) * cols);
        for c in &mut self.celdas[desde * cols..(desde + 1) * cols] { *c = Celda::vacia(bg); }
        self.sucio_total = true;
    }

    fn borrar_linea(&mut self, y: usize, x0: usize, x1: usize) {
        let bg = self.bg;
        for x in x0..x1.min(self.cols) {
            let i = self.idx(x, y);
            self.celdas[i] = Celda::vacia(bg);
            if !self.sucio_total { self.pintar_celda(x, y); }
        }
    }

    fn insertar_celdas(&mut self, n: usize) {
        let (y, x, cols, bg) = (self.y, self.x, self.cols, self.bg);
        let n = n.min(cols - x);
        let fila = y * cols;
        self.celdas.copy_within(fila + x..fila + cols - n, fila + x + n);
        for c in &mut self.celdas[fila + x..fila + x + n] { *c = Celda::vacia(bg); }
        for xx in x..cols { self.pintar_celda(xx, y); }
    }

    fn borrar_celdas(&mut self, n: usize) {
        let (y, x, cols, bg) = (self.y, self.x, self.cols, self.bg);
        let n = n.min(cols - x);
        let fila = y * cols;
        self.celdas.copy_within(fila + x + n..fila + cols, fila + x);
        for c in &mut self.celdas[fila + cols - n..fila + cols] { *c = Celda::vacia(bg); }
        for xx in x..cols { self.pintar_celda(xx, y); }
    }

    fn guardar(&mut self) {
        self.guardado = (self.x, self.y, self.fg, self.bg, self.negrita, self.inverso);
    }

    fn restaurar(&mut self) {
        let (x, y, fg, bg, n, inv) = self.guardado;
        self.x = x.min(self.cols - 1); self.y = y.min(self.filas - 1);
        self.fg = fg; self.bg = bg; self.negrita = n; self.inverso = inv;
        self.ajuste_pendiente = false;
    }

    fn reset(&mut self) {
        self.fg = FG_DEF; self.bg = BG_DEF; self.negrita = false; self.inverso = false;
        self.x = 0; self.y = 0; self.arriba = 0; self.abajo = self.filas - 1;
        self.autoajuste = true; self.cursor_visible = true; self.lineas_dec = false;
        for c in self.celdas.iter_mut() { *c = Celda::vacia(BG_DEF); }
        self.sucio_total = true;
    }

    // ── Pintado ─────────────────────────────────────────────────────────────

    fn pintar_celda(&mut self, x: usize, y: usize) {
        if self.sucio_total { return; }
        let cel = self.celdas[self.idx(x, y)];
        self.dibujar(x, y, cel, false);
    }

    fn dibujar(&mut self, x: usize, y: usize, cel: Celda, cursor: bool) {
        let px = x * CEL_W;
        let py = self.origen_y + y * CEL_H;
        let (fg, bg) = if cursor { (cel.bg, if cel.fg == cel.bg { FG_DEF } else { cel.fg }) } else { (cel.fg, cel.bg) };
        let c = self.c();
        c.fill_rect(px, py, CEL_W, CEL_H, Color(bg));
        if cel.ch > b' ' && cel.ch < 0x7F {
            c.draw_char_tall(px, py, cel.ch as char, Color(fg), Color(bg));
        }
        c.fb_mut().dirty.mark(px, py, CEL_W, CEL_H);
    }

    fn pintar_barra(&mut self) {
        let w = self.cols * CEL_W;
        let titulo = core::mem::take(&mut self.titulo);
        {
            let c = self.c();
            c.fill_rect(0, 0, c.width(), BARRA_H, Color(BARRA_BG));
            let mut px = 8;
            for ch in titulo.chars() {
                if px + CEL_W > w { break; }
                let ch = if (ch as u32) < 0x80 { ch } else { '-' };
                c.draw_char_tall(px, 0, ch, Color(BARRA_FG), Color(BARRA_BG));
                px += CEL_W;
            }
            let ancho = c.width();
            c.fb_mut().dirty.mark(0, 0, ancho, BARRA_H);
        }
        self.titulo = titulo;
    }

    fn presentar(&mut self) {
        // Borrar el cursor anterior.
        if let Some((cx, cy)) = self.cursor_pintado.take() {
            if cx < self.cols && cy < self.filas && !self.sucio_total {
                let cel = self.celdas[self.idx(cx, cy)];
                self.dibujar(cx, cy, cel, false);
            }
        }
        if self.sucio_total {
            self.sucio_total = false;
            for y in 0..self.filas {
                for x in 0..self.cols {
                    let cel = self.celdas[self.idx(x, y)];
                    self.dibujar(x, y, cel, false);
                }
            }
        }
        if self.cursor_visible {
            let (x, y) = (self.x.min(self.cols - 1), self.y.min(self.filas - 1));
            let cel = self.celdas[self.idx(x, y)];
            self.dibujar(x, y, cel, true);
            self.cursor_pintado = Some((x, y));
        }
        self.c().present();
    }
}

fn color256(n: u16) -> u32 {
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
