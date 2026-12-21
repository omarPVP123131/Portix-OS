// ui/terminal_r3.rs — Consola de texto del núcleo a pantalla completa (VT), T-112.
//
// Desde T-112 el núcleo no tiene ventanas: la pantalla es esta consola, como una VT de Linux.
// Muestra los mensajes de arranque, la consola del núcleo (`PORTIX>`/`root@portix:`, recuperación
// e `install`) y la salida de los programas de usuario. Es lo que queda cuando el escritorio
// (portix-wm, un programa de Ring 3) no está o no arranca.
//
//   * El intérprete es `ui/vt.rs` (VT100/xterm, el mismo que usa la Terminal de portix-wm):
//     cursor, borrado, regiones de desplazamiento, SGR de 16/256/24 bits, pantalla alterna...
//     Es lo que necesitan readline (bash) y ncurses (nano) con TERM=xterm-256color.
//   * Escriben en ella `Terminal::write_line` (la consola del núcleo, con su color como SGR),
//     el eco de lo tecleado y sys_write(1|2) de los programas, además del puerto serie, que es
//     lo que sigue leyendo la suite.
//   * No se pinta byte a byte: `ui/pantalla_vt.rs` dice qué celdas cambiaron y se pintan como
//     mucho cada `PINTAR_CADA` ticks durante una ráfaga (y en cuanto el proceso espera), o al
//     momento en una sesión interactiva.
//   * Paso a gráficos: el proceso que mapea el framebuffer (sys_mmap_device) se queda con la
//     pantalla y la consola deja de pintar; cuando sale, la consola se repinta entera.
//   * Sesión interactiva (`sesion`, Ctrl+Alt+T): un programa en primer plano (bash) recibe el
//     teclado PS/2 como secuencias xterm y la disciplina canónica la aplica syscall/mod.rs.
//     TIOCGWINSZ devuelve el tamaño real de la rejilla. La sesión es bloqueante, como `run`.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::arch::spinlock::Spinlock;
use crate::graphics::driver::framebuffer::{Color, Console};
use super::vt_screen::{Op, Screen};
use super::vt::{Cell, Vt, FG_DEF, BG_DEF, MAX_COLS, MAX_ROWS};

pub const CEL_W: usize = 8;
pub const CEL_H: usize = 16;
pub const BAR_H: usize = 16;

const BAR_BG: u32 = 0x0024_3B55;
const BAR_FG: u32 = 0x00FF_FFFF;

/// Ticks (100 Hz) entre dos repintados mientras la salida llega a ráfagas sin sesión interactiva.
const PAINT_EVERY: u64 = 20;

/// Título de la consola. Sin acentos: la fuente del framebuffer es ASCII.
const CONSOLE_TITLE: &str = "Portix OS - consola de texto    Ctrl+Alt+F1 escritorio    Ctrl+Alt+T bash    'ayuda' lista las ordenes";

/// ¿Hay un programa en primer plano con el teclado (sesión de `sesion`)?
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// DECCKM: con el modo «cursor de aplicación» las flechas son ESC O x.
static APP_CURSOR: AtomicBool = AtomicBool::new(false);
/// Hay cambios sin pintar.
static PENDING: AtomicBool = AtomicBool::new(false);
/// Tick del último repintado.
static LAST_PAINT: AtomicU64 = AtomicU64::new(0);
/// Un programa tiene el framebuffer: la consola no pinta.
static GRAPHICS: AtomicBool = AtomicBool::new(false);
/// Veces que la pantalla volvió al texto: la consola lo compara con lo último que vio para
/// repintarse entera aunque no haya pintado nada mientras estaba en gráficos.
static RETURNS_TO_TEXT: AtomicU64 = AtomicU64::new(0);
static STATE: Spinlock<Option<TextConsole>> = Spinlock::new(None);
/// Procesos con el framebuffer mapeado (0: hueco libre).
static OWNERS: Spinlock<[u64; 8]> = Spinlock::new([0; 8]);

struct TextConsole {
    console: *mut Console,
    vt: Vt,
    screen: Screen,
    title: String,
    bar_dirty: bool,
    /// OPOST|ONLCR del termios de la consola: un LF también vuelve al margen.
    onlcr: bool,
    /// `VUELTAS_AL_TEXTO` en el último repintado.
    returns: u64,
}

// SAFETY: el puntero apunta a la `Console` de `kernel_main`, que vive mientras corre el núcleo;
// solo se usa con el cerrojo ESTADO tomado.
unsafe impl Send for TextConsole {}

// ── API pública ─────────────────────────────────────────────────────────────

/// Crea la consola sobre la pantalla entera. La llama `kernel_main` en cuanto hay framebuffer.
pub fn start_console(c: &mut Console) {
    let (w, h) = (c.width(), c.height());
    let cols = (w / CEL_W).clamp(20, MAX_COLS);
    let rows = (h.saturating_sub(BAR_H) / CEL_H).clamp(5, MAX_ROWS);
    let mut vt = Vt::new(rows, cols);
    vt.count_lines = false;
    let screen = Screen::new(&vt);
    c.fill_rect(0, 0, w, h, Color(BG_DEF));
    let mut conn = TextConsole {
        console: c as *mut Console, vt, screen,
        title: String::from(CONSOLE_TITLE), bar_dirty: true, onlcr: true,
        returns: RETURNS_TO_TEXT.load(Ordering::Acquire),
    };
    conn.paint();
    c.present_full();
    *STATE.lock() = Some(conn);
    crate::drivers::serial::write_str("[CONSOLA] consola de texto a pantalla completa: ");
    crate::drivers::serial::write_usize(cols);
    crate::drivers::serial::write_str("x");
    crate::drivers::serial::write_usize(rows);
    crate::drivers::serial::write_str(" celdas\n");
}

/// ¿Hay un programa de usuario en primer plano con el teclado (sesión interactiva)?
#[inline]
pub fn active() -> bool { ACTIVE.load(Ordering::Acquire) }

pub fn app_cursor() -> bool { APP_CURSOR.load(Ordering::Relaxed) }

/// Tamaño de la rejilla (filas, columnas) para TIOCGWINSZ, sólo con una sesión interactiva.
pub fn size() -> Option<(u16, u16)> {
    if !active() { return None; }
    let g = STATE.lock();
    g.as_ref().map(|c| (c.vt.rows as u16, c.vt.cols as u16))
}

/// Salida para la pantalla: sys_write(1|2), el eco de la disciplina de línea y la consola del
/// núcleo. Se pinta al momento en una sesión interactiva; si no, como mucho cada `PINTAR_CADA`.
pub fn write(bytes: &[u8]) {
    if bytes.is_empty() { return; }
    let reply = {
        let mut g = STATE.lock();
        let Some(conn) = g.as_mut() else { return };
        conn.feed(bytes);
        let now = crate::time::pit::ticks();
        if active() || now.wrapping_sub(LAST_PAINT.load(Ordering::Relaxed)) >= PAINT_EVERY {
            conn.paint();
        } else {
            PENDING.store(true, Ordering::Release);
        }
        conn.vt.take_reply()
    };
    // Fuera del cerrojo: inyectar toma el de stdin, que el eco del teclado tiene antes que éste.
    if !reply.is_empty() && active() { crate::syscall::inject_stdin(&reply); }
}

/// Igual que `escribir`, pero sin esperar: desde la IRQ del temporizador (eco de ^C mientras
/// corre `sleep`). Devuelve `false` si la consola estaba ocupada y hay que reintentar.
pub fn write_if_free(bytes: &[u8]) -> bool {
    if !active() { return true; }
    let Some(mut g) = STATE.try_lock() else { return false };
    if let Some(conn) = g.as_mut() {
        conn.feed(bytes);
        conn.paint();
    }
    true
}

/// Pinta lo pendiente. La llaman el bucle de la consola y las esperas del núcleo
/// (`wait_hlt_preemptible`): la última línea de una ráfaga no se queda sin pintar mientras el
/// programa espera. Nunca espera al cerrojo.
pub fn paint_pending() {
    if !PENDING.load(Ordering::Acquire) { return; }
    let Some(mut g) = STATE.try_lock() else { return };
    if let Some(conn) = g.as_mut() { conn.paint(); }
}

/// Repinta la consola entera (p. ej. al cerrar el editor del núcleo, que la tapaba).
pub fn invalidate() {
    let mut g = STATE.lock();
    if let Some(conn) = g.as_mut() {
        conn.screen.invalidate();
        conn.bar_dirty = true;
        PENDING.store(true, Ordering::Release);
    }
}

/// Un proceso mapeó el framebuffer: es suyo y la consola deja de pintar.
pub fn hand_over_screen(pid: u64) {
    if pid == 0 { return; }
    let mut d = OWNERS.lock();
    if d.contains(&pid) { return; }
    match d.iter_mut().find(|p| **p == 0) {
        Some(gap) => *gap = pid,
        None => d[0] = pid,
    }
    if !GRAPHICS.swap(true, Ordering::AcqRel) {
        crate::drivers::serial::write_str("[CONSOLA] pantalla en modo grafico (pid ");
        crate::drivers::serial::write_usize(pid as usize);
        crate::drivers::serial::write_str(")\n");
    }
}

/// Lo llama `process_exit`: si `pid` tenía el framebuffer y era el último, la pantalla vuelve a
/// la consola, que se repinta entera en el siguiente `pintar_pendiente`.
pub fn release_screen(pid: u64) {
    if pid == 0 { return; }
    let remaining = {
        let mut d = OWNERS.lock();
        let Some(p) = d.iter_mut().find(|p| **p == pid) else { return };
        *p = 0;
        d.iter().any(|&p| p != 0)
    };
    if !remaining && GRAPHICS.swap(false, Ordering::AcqRel) {
        RETURNS_TO_TEXT.fetch_add(1, Ordering::AcqRel);
        PENDING.store(true, Ordering::Release);
        crate::drivers::serial::write_str("[CONSOLA] pantalla de vuelta en modo texto\n");
    }
}

/// ¿Tiene un programa la pantalla en modo gráfico?
pub fn in_graphics_mode() -> bool { GRAPHICS.load(Ordering::Acquire) }

/// Lectura del estado de la consola para `test_consola` (rejilla, cursor y lo pintado).
pub fn with_state<R>(f: impl FnOnce(&Vt, &Screen) -> R) -> Option<R> {
    let g = STATE.lock();
    g.as_ref().map(|c| f(&c.vt, &c.screen))
}

/// Tamaño de la pantalla en píxeles que cubre la consola (ancho, alto).
pub fn pixels() -> Option<(usize, usize)> {
    let g = STATE.lock();
    // SAFETY: ver `unsafe impl Send for Consola`; con el cerrojo tomado.
    g.as_ref().map(|c| unsafe { ((*c.console).width(), (*c.console).height()) })
}

/// Lanza `comando` (p. ej. "bash" o "nano /root/hola.c") en Ring 3 en primer plano sobre la
/// consola. Bloquea hasta que el proceso termina.
/// Devuelve `false` si el ejecutable no existe en /bin, /usr/bin ni /usr/local/bin.
pub fn session(command: &str, cwd: &str) -> bool {
    let command = command.trim();
    let name = command.split_whitespace().next().unwrap_or("");
    if name.is_empty() { return false; }
    let pid = if name.starts_with('/') {
        crate::elf::elf_load_from_path_and_create_args(name, name.rsplit('/').next().unwrap_or(name), command)
    } else {
        ["/bin/", "/usr/bin/", "/usr/local/bin/"].iter().find_map(|dir| {
            let path = alloc::format!("{}{}", dir, name);
            if !crate::drivers::storage::vfs::is_fs_path(&path) { return None; }
            crate::elf::elf_load_from_path_and_create_args(&path, name, command)
        })
    };
    let Some(pid) = pid else {
        crate::drivers::serial::write_str("[TERM-R3] no se encontro el ejecutable: ");
        crate::drivers::serial::write_str(name);
        crate::drivers::serial::write_str("\n");
        return false;
    };

    crate::process::with_process_mut(pid, |p| {
        let b = cwd.as_bytes();
        let l = b.len().min(p.cwd.len());
        p.cwd[..l].copy_from_slice(&b[..l]);
        p.cwd_len = l;
    });

    start_session(command);
    crate::drivers::serial::write_str("[TERM-R3] sesion en la consola: '");
    crate::drivers::serial::write_str(command);
    crate::drivers::serial::write_str("' PID ");
    crate::drivers::serial::write_usize(pid as usize);
    crate::drivers::serial::write_str("\n");

    crate::process::set_current(pid);
    crate::process::set_fg_pgid(pid);
    let d_cgn = crate::arch::bkl::release_all();
    // SAFETY: igual que `run` en la consola: el proceso recién creado es el actual y la
    // continuación vuelve aquí cuando termina.
    unsafe { crate::arch::ring3::enter_ring3_asm(); }
    crate::arch::bkl::reacquire(d_cgn);
    crate::process::set_fg_pgid(0);
    // Lo tecleado para el programa no es de la consola.
    crate::arch::isr_handlers::drain_console_scancodes();

    end_session();
    crate::drivers::serial::write_str("[TERM-R3] sesion terminada; de vuelta a la consola\n");
    let _ = crate::drivers::storage::vfs::sync_all();
    true
}

// ── Ciclo de una sesión ─────────────────────────────────────────────────────

fn start_session(command: &str) {
    {
        let mut g = STATE.lock();
        if let Some(conn) = g.as_mut() {
            conn.title = alloc::format!("Portix OS - {} - escribe 'exit' para volver a la consola", command);
            conn.bar_dirty = true;
            conn.onlcr = crate::syscall::console_onlcr();
            // La línea del prompt del núcleo se borra: el programa escribe el suyo.
            conn.feed(b"\r\x1b[K");
            conn.paint();
        }
    }
    APP_CURSOR.store(false, Ordering::Relaxed);
    // El anillo Ring 3 acumula lo tecleado en la consola: se descarta para que bash no reciba
    // como orden lo que se escribió antes.
    crate::syscall::flush_stdin();
    ACTIVE.store(true, Ordering::Release);
}

fn end_session() {
    ACTIVE.store(false, Ordering::Release);
    APP_CURSOR.store(false, Ordering::Relaxed);
    {
        let mut g = STATE.lock();
        if let Some(conn) = g.as_mut() {
            // Lo que el programa dejara puesto no sigue en la consola: colores, región de
            // desplazamiento (guardando el cursor, que `CSI r` lleva al origen), pantalla alterna,
            // cursor visible, teclas normales y autoajuste.
            conn.feed(b"\x1b[?1049l\x1b7\x1b[r\x1b8\x1b[0m\x1b[?25h\x1b[?1l\x1b[?7h");
            conn.vt.app_cursor = false;
            if conn.vt.x > 0 { conn.feed(b"\r\n"); }
            conn.title = String::from(CONSOLE_TITLE);
            conn.bar_dirty = true;
            conn.onlcr = true;
            conn.paint();
        }
    }
    // Lo tecleado durante la sesión también quedó en el anillo de la consola.
    while crate::arch::isr_handlers::pop_scancode().is_some() {}
    crate::syscall::flush_stdin();
}

// ── Pintado ─────────────────────────────────────────────────────────────────

impl TextConsole {
    #[inline]
    fn c(&mut self) -> &mut Console {
        // SAFETY: ver `unsafe impl Send for Consola`; `&mut self` viene del cerrojo ESTADO.
        unsafe { &mut *self.console }
    }

    /// Alimenta el intérprete aplicando ONLCR (aquí no hay pty que lo haga).
    fn feed(&mut self, bytes: &[u8]) {
        if !self.onlcr {
            self.vt.feed(bytes);
        } else {
            for chunk in bytes.split_inclusive(|&b| b == b'\n') {
                match chunk.split_last() {
                    Some((b'\n', rest)) => { self.vt.feed(rest); self.vt.feed(b"\r\n"); }
                    _ => self.vt.feed(chunk),
                }
            }
        }
        APP_CURSOR.store(self.vt.app_cursor, Ordering::Relaxed);
    }

    fn paint(&mut self) {
        PENDING.store(false, Ordering::Release);
        LAST_PAINT.store(crate::time::pit::ticks(), Ordering::Relaxed);
        let graphics = GRAPHICS.load(Ordering::Acquire);
        let returns = RETURNS_TO_TEXT.load(Ordering::Acquire);
        if self.screen.in_graphics() != graphics || self.returns != returns {
            // Un paso por los gráficos (aunque esta consola no pintara nada mientras tanto): lo
            // pintado ya no vale.
            self.screen.invalidate();
            self.screen.graphics_mode(graphics);
            self.bar_dirty = true;
            if !graphics {
                self.returns = returns;
                // De vuelta al texto: lo que dejó el programa gráfico fuera de la rejilla también se va.
                let c = self.c();
                let (w, h) = (c.width(), c.height());
                c.fill_rect(0, 0, w, h, Color(BG_DEF));
            }
        }
        let ops = self.screen.changes(&mut self.vt);
        if graphics { return; }
        let bar = core::mem::replace(&mut self.bar_dirty, false);
        if ops.is_empty() && !bar { return; }
        if bar { self.paint_bar(); }
        let width = self.vt.cols * CEL_W;
        let height = self.vt.rows * CEL_H;
        for op in ops {
            match op {
                Op::ScrollUp(n) => {
                    let c = self.c();
                    c.scroll_region_up(0, BAR_H, width, height, n * CEL_H, Color(BG_DEF));
                }
                Op::Cell { x, y, cel, cursor } => self.draw(x, y, cel, cursor),
            }
        }
        self.c().present();
    }

    fn draw(&mut self, x: usize, y: usize, cel: Cell, cursor: bool) {
        let px = x * CEL_W;
        let py = BAR_H + y * CEL_H;
        let (fg, bg) = if cursor { (cel.bg, if cel.fg == cel.bg { FG_DEF } else { cel.fg }) } else { (cel.fg, cel.bg) };
        let c = self.c();
        c.fill_rect(px, py, CEL_W, CEL_H, Color(bg));
        if cel.ch > b' ' && cel.ch < 0x7F {
            c.draw_char_tall(px, py, cel.ch as char, Color(fg), Color(bg));
        } else if cel.ch >= 0x80 {
            // [T-227] Windows-1252 en la celda; la fuente de la consola del núcleo es ASCII.
            c.draw_char_tall(px, py, '?', Color(fg), Color(bg));
        }
        c.fb_mut().dirty.mark(px, py, CEL_W, CEL_H);
    }

    fn paint_bar(&mut self) {
        let title = core::mem::take(&mut self.title);
        {
            let c = self.c();
            let w = c.width();
            c.fill_rect(0, 0, w, BAR_H, Color(BAR_BG));
            let mut px = 8;
            for ch in title.chars() {
                if px + CEL_W > w { break; }
                let ch = if (ch as u32) < 0x80 { ch } else { '-' };
                c.draw_char_tall(px, 0, ch, Color(BAR_FG), Color(BAR_BG));
                px += CEL_W;
            }
            c.fb_mut().dirty.mark(0, 0, w, BAR_H);
        }
        self.title = title;
    }
}
