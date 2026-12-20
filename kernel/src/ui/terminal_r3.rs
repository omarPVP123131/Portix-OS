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
use super::pantalla_vt::{Op, Pantalla};
use super::vt::{Celda, Vt, FG_DEF, BG_DEF, MAX_COLS, MAX_FILAS};

pub const CEL_W: usize = 8;
pub const CEL_H: usize = 16;
pub const BARRA_H: usize = 16;

const BARRA_BG: u32 = 0x0024_3B55;
const BARRA_FG: u32 = 0x00FF_FFFF;

/// Ticks (100 Hz) entre dos repintados mientras la salida llega a ráfagas sin sesión interactiva.
const PINTAR_CADA: u64 = 20;

/// Título de la consola. Sin acentos: la fuente del framebuffer es ASCII.
const TITULO_CONSOLA: &str = "Portix OS - consola de texto    Ctrl+Alt+F1 escritorio    Ctrl+Alt+T bash    'ayuda' lista las ordenes";

/// ¿Hay un programa en primer plano con el teclado (sesión de `sesion`)?
static ACTIVA: AtomicBool = AtomicBool::new(false);
/// DECCKM: con el modo «cursor de aplicación» las flechas son ESC O x.
static CURSOR_APLICACION: AtomicBool = AtomicBool::new(false);
/// Hay cambios sin pintar.
static PENDIENTE: AtomicBool = AtomicBool::new(false);
/// Tick del último repintado.
static ULTIMO_PINTADO: AtomicU64 = AtomicU64::new(0);
/// Un programa tiene el framebuffer: la consola no pinta.
static GRAFICO: AtomicBool = AtomicBool::new(false);
/// Veces que la pantalla volvió al texto: la consola lo compara con lo último que vio para
/// repintarse entera aunque no haya pintado nada mientras estaba en gráficos.
static VUELTAS_AL_TEXTO: AtomicU64 = AtomicU64::new(0);
static ESTADO: Spinlock<Option<Consola>> = Spinlock::new(None);
/// Procesos con el framebuffer mapeado (0: hueco libre).
static DUENOS: Spinlock<[u64; 8]> = Spinlock::new([0; 8]);

struct Consola {
    consola: *mut Console,
    vt: Vt,
    pantalla: Pantalla,
    titulo: String,
    barra_sucia: bool,
    /// OPOST|ONLCR del termios de la consola: un LF también vuelve al margen.
    onlcr: bool,
    /// `VUELTAS_AL_TEXTO` en el último repintado.
    vueltas: u64,
}

// SAFETY: el puntero apunta a la `Console` de `kernel_main`, que vive mientras corre el núcleo;
// solo se usa con el cerrojo ESTADO tomado.
unsafe impl Send for Consola {}

// ── API pública ─────────────────────────────────────────────────────────────

/// Crea la consola sobre la pantalla entera. La llama `kernel_main` en cuanto hay framebuffer.
pub fn iniciar_consola(c: &mut Console) {
    let (w, h) = (c.width(), c.height());
    let cols = (w / CEL_W).clamp(20, MAX_COLS);
    let filas = (h.saturating_sub(BARRA_H) / CEL_H).clamp(5, MAX_FILAS);
    let mut vt = Vt::nuevo(filas, cols);
    vt.contar_lineas = false;
    let pantalla = Pantalla::nueva(&vt);
    c.fill_rect(0, 0, w, h, Color(BG_DEF));
    let mut con = Consola {
        consola: c as *mut Console, vt, pantalla,
        titulo: String::from(TITULO_CONSOLA), barra_sucia: true, onlcr: true,
        vueltas: VUELTAS_AL_TEXTO.load(Ordering::Acquire),
    };
    con.pintar();
    c.present_full();
    *ESTADO.lock() = Some(con);
    crate::drivers::serial::write_str("[CONSOLA] consola de texto a pantalla completa: ");
    crate::drivers::serial::write_usize(cols);
    crate::drivers::serial::write_str("x");
    crate::drivers::serial::write_usize(filas);
    crate::drivers::serial::write_str(" celdas\n");
}

/// ¿Hay un programa de usuario en primer plano con el teclado (sesión interactiva)?
#[inline]
pub fn activa() -> bool { ACTIVA.load(Ordering::Acquire) }

pub fn cursor_aplicacion() -> bool { CURSOR_APLICACION.load(Ordering::Relaxed) }

/// Tamaño de la rejilla (filas, columnas) para TIOCGWINSZ, sólo con una sesión interactiva.
pub fn tamano() -> Option<(u16, u16)> {
    if !activa() { return None; }
    let g = ESTADO.lock();
    g.as_ref().map(|c| (c.vt.filas as u16, c.vt.cols as u16))
}

/// Salida para la pantalla: sys_write(1|2), el eco de la disciplina de línea y la consola del
/// núcleo. Se pinta al momento en una sesión interactiva; si no, como mucho cada `PINTAR_CADA`.
pub fn escribir(bytes: &[u8]) {
    if bytes.is_empty() { return; }
    let respuesta = {
        let mut g = ESTADO.lock();
        let Some(con) = g.as_mut() else { return };
        con.alimentar(bytes);
        let ahora = crate::time::pit::ticks();
        if activa() || ahora.wrapping_sub(ULTIMO_PINTADO.load(Ordering::Relaxed)) >= PINTAR_CADA {
            con.pintar();
        } else {
            PENDIENTE.store(true, Ordering::Release);
        }
        con.vt.tomar_respuesta()
    };
    // Fuera del cerrojo: inyectar toma el de stdin, que el eco del teclado tiene antes que éste.
    if !respuesta.is_empty() && activa() { crate::syscall::inject_stdin(&respuesta); }
}

/// Igual que `escribir`, pero sin esperar: desde la IRQ del temporizador (eco de ^C mientras
/// corre `sleep`). Devuelve `false` si la consola estaba ocupada y hay que reintentar.
pub fn escribir_si_libre(bytes: &[u8]) -> bool {
    if !activa() { return true; }
    let Some(mut g) = ESTADO.try_lock() else { return false };
    if let Some(con) = g.as_mut() {
        con.alimentar(bytes);
        con.pintar();
    }
    true
}

/// Pinta lo pendiente. La llaman el bucle de la consola y las esperas del núcleo
/// (`wait_hlt_preemptible`): la última línea de una ráfaga no se queda sin pintar mientras el
/// programa espera. Nunca espera al cerrojo.
pub fn pintar_pendiente() {
    if !PENDIENTE.load(Ordering::Acquire) { return; }
    let Some(mut g) = ESTADO.try_lock() else { return };
    if let Some(con) = g.as_mut() { con.pintar(); }
}

/// Repinta la consola entera (p. ej. al cerrar el editor del núcleo, que la tapaba).
pub fn invalidar() {
    let mut g = ESTADO.lock();
    if let Some(con) = g.as_mut() {
        con.pantalla.invalidar();
        con.barra_sucia = true;
        PENDIENTE.store(true, Ordering::Release);
    }
}

/// Un proceso mapeó el framebuffer: es suyo y la consola deja de pintar.
pub fn ceder_pantalla(pid: u64) {
    if pid == 0 { return; }
    let mut d = DUENOS.lock();
    if d.contains(&pid) { return; }
    match d.iter_mut().find(|p| **p == 0) {
        Some(hueco) => *hueco = pid,
        None => d[0] = pid,
    }
    if !GRAFICO.swap(true, Ordering::AcqRel) {
        crate::drivers::serial::write_str("[CONSOLA] pantalla en modo grafico (pid ");
        crate::drivers::serial::write_usize(pid as usize);
        crate::drivers::serial::write_str(")\n");
    }
}

/// Lo llama `process_exit`: si `pid` tenía el framebuffer y era el último, la pantalla vuelve a
/// la consola, que se repinta entera en el siguiente `pintar_pendiente`.
pub fn soltar_pantalla(pid: u64) {
    if pid == 0 { return; }
    let quedan = {
        let mut d = DUENOS.lock();
        let Some(p) = d.iter_mut().find(|p| **p == pid) else { return };
        *p = 0;
        d.iter().any(|&p| p != 0)
    };
    if !quedan && GRAFICO.swap(false, Ordering::AcqRel) {
        VUELTAS_AL_TEXTO.fetch_add(1, Ordering::AcqRel);
        PENDIENTE.store(true, Ordering::Release);
        crate::drivers::serial::write_str("[CONSOLA] pantalla de vuelta en modo texto\n");
    }
}

/// ¿Tiene un programa la pantalla en modo gráfico?
pub fn en_modo_grafico() -> bool { GRAFICO.load(Ordering::Acquire) }

/// Lectura del estado de la consola para `test_consola` (rejilla, cursor y lo pintado).
pub fn con_estado<R>(f: impl FnOnce(&Vt, &Pantalla) -> R) -> Option<R> {
    let g = ESTADO.lock();
    g.as_ref().map(|c| f(&c.vt, &c.pantalla))
}

/// Tamaño de la pantalla en píxeles que cubre la consola (ancho, alto).
pub fn pixeles() -> Option<(usize, usize)> {
    let g = ESTADO.lock();
    // SAFETY: ver `unsafe impl Send for Consola`; con el cerrojo tomado.
    g.as_ref().map(|c| unsafe { ((*c.consola).width(), (*c.consola).height()) })
}

/// Lanza `comando` (p. ej. "bash" o "nano /root/hola.c") en Ring 3 en primer plano sobre la
/// consola. Bloquea hasta que el proceso termina.
/// Devuelve `false` si el ejecutable no existe en /bin, /usr/bin ni /usr/local/bin.
pub fn sesion(comando: &str, cwd: &str) -> bool {
    let comando = comando.trim();
    let nombre = comando.split_whitespace().next().unwrap_or("");
    if nombre.is_empty() { return false; }
    let pid = if nombre.starts_with('/') {
        crate::elf::elf_load_from_path_and_create_args(nombre, nombre.rsplit('/').next().unwrap_or(nombre), comando)
    } else {
        ["/bin/", "/usr/bin/", "/usr/local/bin/"].iter().find_map(|dir| {
            let ruta = alloc::format!("{}{}", dir, nombre);
            if !crate::drivers::storage::vfs::is_fs_path(&ruta) { return None; }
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

    iniciar_sesion(comando);
    crate::drivers::serial::write_str("[TERM-R3] sesion en la consola: '");
    crate::drivers::serial::write_str(comando);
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

    terminar_sesion();
    crate::drivers::serial::write_str("[TERM-R3] sesion terminada; de vuelta a la consola\n");
    let _ = crate::drivers::storage::vfs::sync_all();
    true
}

// ── Ciclo de una sesión ─────────────────────────────────────────────────────

fn iniciar_sesion(comando: &str) {
    {
        let mut g = ESTADO.lock();
        if let Some(con) = g.as_mut() {
            con.titulo = alloc::format!("Portix OS - {} - escribe 'exit' para volver a la consola", comando);
            con.barra_sucia = true;
            con.onlcr = crate::syscall::console_onlcr();
            // La línea del prompt del núcleo se borra: el programa escribe el suyo.
            con.alimentar(b"\r\x1b[K");
            con.pintar();
        }
    }
    CURSOR_APLICACION.store(false, Ordering::Relaxed);
    // El anillo Ring 3 acumula lo tecleado en la consola: se descarta para que bash no reciba
    // como orden lo que se escribió antes.
    crate::syscall::flush_stdin();
    ACTIVA.store(true, Ordering::Release);
}

fn terminar_sesion() {
    ACTIVA.store(false, Ordering::Release);
    CURSOR_APLICACION.store(false, Ordering::Relaxed);
    {
        let mut g = ESTADO.lock();
        if let Some(con) = g.as_mut() {
            // Lo que el programa dejara puesto no sigue en la consola: colores, región de
            // desplazamiento (guardando el cursor, que `CSI r` lleva al origen), pantalla alterna,
            // cursor visible, teclas normales y autoajuste.
            con.alimentar(b"\x1b[?1049l\x1b7\x1b[r\x1b8\x1b[0m\x1b[?25h\x1b[?1l\x1b[?7h");
            con.vt.cursor_aplicacion = false;
            if con.vt.x > 0 { con.alimentar(b"\r\n"); }
            con.titulo = String::from(TITULO_CONSOLA);
            con.barra_sucia = true;
            con.onlcr = true;
            con.pintar();
        }
    }
    // Lo tecleado durante la sesión también quedó en el anillo de la consola.
    while crate::arch::isr_handlers::pop_scancode().is_some() {}
    crate::syscall::flush_stdin();
}

// ── Pintado ─────────────────────────────────────────────────────────────────

impl Consola {
    #[inline]
    fn c(&mut self) -> &mut Console {
        // SAFETY: ver `unsafe impl Send for Consola`; `&mut self` viene del cerrojo ESTADO.
        unsafe { &mut *self.consola }
    }

    /// Alimenta el intérprete aplicando ONLCR (aquí no hay pty que lo haga).
    fn alimentar(&mut self, bytes: &[u8]) {
        if !self.onlcr {
            self.vt.alimentar(bytes);
        } else {
            for trozo in bytes.split_inclusive(|&b| b == b'\n') {
                match trozo.split_last() {
                    Some((b'\n', resto)) => { self.vt.alimentar(resto); self.vt.alimentar(b"\r\n"); }
                    _ => self.vt.alimentar(trozo),
                }
            }
        }
        CURSOR_APLICACION.store(self.vt.cursor_aplicacion, Ordering::Relaxed);
    }

    fn pintar(&mut self) {
        PENDIENTE.store(false, Ordering::Release);
        ULTIMO_PINTADO.store(crate::time::pit::ticks(), Ordering::Relaxed);
        let grafico = GRAFICO.load(Ordering::Acquire);
        let vueltas = VUELTAS_AL_TEXTO.load(Ordering::Acquire);
        if self.pantalla.en_grafico() != grafico || self.vueltas != vueltas {
            // Un paso por los gráficos (aunque esta consola no pintara nada mientras tanto): lo
            // pintado ya no vale.
            self.pantalla.invalidar();
            self.pantalla.modo_grafico(grafico);
            self.barra_sucia = true;
            if !grafico {
                self.vueltas = vueltas;
                // De vuelta al texto: lo que dejó el programa gráfico fuera de la rejilla también se va.
                let c = self.c();
                let (w, h) = (c.width(), c.height());
                c.fill_rect(0, 0, w, h, Color(BG_DEF));
            }
        }
        let ops = self.pantalla.cambios(&mut self.vt);
        if grafico { return; }
        let barra = core::mem::replace(&mut self.barra_sucia, false);
        if ops.is_empty() && !barra { return; }
        if barra { self.pintar_barra(); }
        let ancho = self.vt.cols * CEL_W;
        let alto = self.vt.filas * CEL_H;
        for op in ops {
            match op {
                Op::Subir(n) => {
                    let c = self.c();
                    c.scroll_region_up(0, BARRA_H, ancho, alto, n * CEL_H, Color(BG_DEF));
                }
                Op::Celda { x, y, cel, cursor } => self.dibujar(x, y, cel, cursor),
            }
        }
        self.c().present();
    }

    fn dibujar(&mut self, x: usize, y: usize, cel: Celda, cursor: bool) {
        let px = x * CEL_W;
        let py = BARRA_H + y * CEL_H;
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

    fn pintar_barra(&mut self) {
        let titulo = core::mem::take(&mut self.titulo);
        {
            let c = self.c();
            let w = c.width();
            c.fill_rect(0, 0, w, BARRA_H, Color(BARRA_BG));
            let mut px = 8;
            for ch in titulo.chars() {
                if px + CEL_W > w { break; }
                let ch = if (ch as u32) < 0x80 { ch } else { '-' };
                c.draw_char_tall(px, 0, ch, Color(BARRA_FG), Color(BARRA_BG));
                px += CEL_W;
            }
            c.fb_mut().dirty.mark(0, 0, w, BARRA_H);
        }
        self.titulo = titulo;
    }
}
