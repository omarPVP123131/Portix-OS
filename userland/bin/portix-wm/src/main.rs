#![no_std]
#![no_main]

use portix_rt::{println, getpid, yield_now, Framebuffer, get_mouse};

/// [T-112] Pausa corta de la sesión cuando una vuelta del bucle no tuvo trabajo.
fn idle_pause() {
    let req = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 5_000_000 };
    let _ = portix_rt::process::nanosleep(&req, None);
}
use portix_rt::gfx::{poll_tecla, teclas};

extern crate alloc;

mod font;
mod sesion;
mod store;
mod ventanas;
// [T-112] Un solo intérprete VT: el de la consola del núcleo, que la Terminal comparte.
// `tomar_subidas` es de la consola del núcleo (repintado por diferencias); aquí no se usa.
#[allow(dead_code)]
#[path = "../../../../kernel/src/ui/vt.rs"]
mod vt;
#[path = "../../portix-wl/src/real.rs"]
mod wayland;
use store::{Store, StoreHit};

// ── State for Interactive Calculator ─────────────────────────────────────────
#[derive(Clone, Copy)]
enum CalcOp {
    None,
    Add,
    Sub,
    Mul,
    Div,
}

struct Calculator {
    display: [u8; 16],
    disp_len: usize,
    prev_val: i64,
    op: CalcOp,
    clear_on_next: bool,
}

impl Calculator {
    fn new() -> Self {
        let mut c = Self {
            display: [0u8; 16],
            disp_len: 1,
            prev_val: 0,
            op: CalcOp::None,
            clear_on_next: false,
        };
        c.display[0] = b'0';
        c
    }

    fn get_val(&self) -> i64 {
        let mut val = 0i64;
        let mut neg = false;
        let mut i = 0;
        if self.disp_len > 0 && self.display[0] == b'-' {
            neg = true;
            i = 1;
        }
        while i < self.disp_len {
            let b = self.display[i];
            if b >= b'0' && b <= b'9' {
                val = val.saturating_mul(10).saturating_add((b - b'0') as i64);
            }
            i += 1;
        }
        if neg { -val } else { val }
    }

    fn set_val(&mut self, mut val: i64) {
        if val == 0 {
            self.display[0] = b'0';
            self.disp_len = 1;
            return;
        }
        let mut buf = [0u8; 16];
        let mut len = 0;
        let neg = val < 0;
        if neg { val = -val; }
        while val > 0 && len < 14 {
            buf[len] = b'0' + (val % 10) as u8;
            val /= 10;
            len += 1;
        }
        let mut idx = 0;
        if neg {
            self.display[idx] = b'-';
            idx += 1;
        }
        while len > 0 {
            len -= 1;
            self.display[idx] = buf[len];
            idx += 1;
        }
        self.disp_len = idx;
    }

    fn click_btn(&mut self, label: &str) {
        if label == "C" {
            self.display[0] = b'0';
            self.disp_len = 1;
            self.prev_val = 0;
            self.op = CalcOp::None;
            self.clear_on_next = false;
            return;
        }
        if label >= "0" && label <= "9" {
            let digit = label.as_bytes()[0];
            if self.clear_on_next || (self.disp_len == 1 && self.display[0] == b'0') {
                self.display[0] = digit;
                self.disp_len = 1;
                self.clear_on_next = false;
            } else if self.disp_len < 14 {
                self.display[self.disp_len] = digit;
                self.disp_len += 1;
            }
            return;
        }
        if label == "+" || label == "-" || label == "*" || label == "/" {
            self.prev_val = self.get_val();
            self.op = match label {
                "+" => CalcOp::Add,
                "-" => CalcOp::Sub,
                "*" => CalcOp::Mul,
                "/" => CalcOp::Div,
                _ => CalcOp::None,
            };
            self.clear_on_next = true;
            return;
        }
        if label == "=" {
            let cur = self.get_val();
            let res = match self.op {
                CalcOp::Add => self.prev_val.saturating_add(cur),
                CalcOp::Sub => self.prev_val.saturating_sub(cur),
                CalcOp::Mul => self.prev_val.saturating_mul(cur),
                CalcOp::Div => if cur != 0 { self.prev_val / cur } else { 0 },
                CalcOp::None => cur,
            };
            self.set_val(res);
            self.op = CalcOp::None;
            self.clear_on_next = true;
        }
    }

    fn display_str(&self) -> &str {
        core::str::from_utf8(&self.display[..self.disp_len]).unwrap_or("0")
    }
}

// ── Terminal y Editor de texto: programas reales en un pty (T-111 L2) ──────────
/// Alto de una celda de la rejilla en píxeles (fuente de 8x8 y 4 px de interlineado).
pub const CEL_H: usize = 12;

/// La Terminal (bash) y el Editor de texto (nano): cada uno en su pty (sesion.rs, vt.rs).
struct Sesiones {
    terminal: Option<sesion::Sesion>,
    editor: Option<sesion::Sesion>,
    /// [T-111 L3] /bin/recuperacion (consola o asistente de instalación).
    recuperacion: Option<sesion::Sesion>,
    /// Entorno del gestor, que heredan bash y nano.
    envp: *const *const u8,
}

impl Sesiones {
    /// Abre bash en la Terminal si no hay uno vivo.
    fn abrir_terminal(&mut self, win: &Window) {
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
    fn abrir_editor(&mut self, win: &Window, ruta: Option<&str>) {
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
    fn abrir_recuperacion(&mut self, win: &Window, instalar: bool) {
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

    fn de_ventana(&self, id: usize) -> Option<&sesion::Sesion> {
        match id { 2 => self.terminal.as_ref(), 7 => self.editor.as_ref(), 8 => self.recuperacion.as_ref(), _ => None }
    }
}


/// Filas y columnas de la rejilla que caben en el área de cliente de una ventana.
fn rejilla(win: &Window) -> (usize, usize) {
    let (x0, y0, w, h) = area_vt(win);
    let _ = (x0, y0);
    ((h / CEL_H).max(2), (w / 8).max(10))
}

/// Área de la rejilla dentro de la ventana: bajo la barra de título, con 6 px de margen.
fn area_vt(win: &Window) -> (usize, usize, usize, usize) {
    (win.x + 6, win.y + 32, win.width.saturating_sub(12), win.height.saturating_sub(38))
}

// ── Window Definition ────────────────────────────────────────────────────────
// Posiciones en `wins` (el `id` de cada ventana no cambia).
// [T-107] La ventana «Cliente externo» (id 4, índice 3) se retiró el 2026-12-07: solo contaba
// clics y aparecía si `winclient` dejaba un fichero en /tmp/wm. Los índices bajaron uno.
const IDX_ARCHIVOS: usize = 3;
const IDX_VISOR: usize = 4;
const IDX_STORE: usize = 5;
const IDX_WL0: usize = 6; // primera de las cuatro ranuras Wayland (ids 11-14)
const IDX_TERMINAL: usize = 1;
/// [T-111 L2] Editor de texto (id 7): nano en su pty. Va detrás de las ranuras Wayland.
const IDX_EDITOR: usize = 10;
/// [T-111 L3] Consola de recuperación (id 8): /bin/recuperacion en su pty (/dev/recuperacion).
const IDX_RECUPERACION: usize = 11;
/// Fila del menú que abre la recuperación con el asistente de instalación.
const MENU_INSTALAR: &str = "Instalar en un disco";
/// [T-112] La Ayuda (ventana 15), que antes era del escritorio del núcleo.
const IDX_AYUDA: usize = 12;
/// Existe en cuanto se cierra la Ayuda: desde entonces no vuelve a abrirse sola.
const MARCA_AYUDA: &str = "/var/lib/portix/ayuda-vista";

/// Texto de la Ayuda (una pantalla). Solo ASCII: la fuente no tiene acentos.
const AYUDA: &[&str] = &[
    "BIENVENIDO A PORTIX",
    "",
    "La terminal",
    "  Boton PORTIX OS > Terminal: GNU bash en una ventana.",
    "  Editor de texto abre nano: Ctrl+O guarda y Ctrl+X sale.",
    "",
    "Instalar programas (en la terminal, con red)",
    "  pkg deb-update            descarga el indice de Debian 13",
    "  pkg deb-add tcc           instala un paquete y sus dependencias",
    "",
    "Donde estan tus ficheros",
    "  /home/user es tu carpeta. Abrela con Archivos;",
    "  los ficheros de texto se abren en el Editor de texto.",
    "",
    "Instalar Portix en un disco",
    "  Boton PORTIX OS > Instalar en un disco: eliges el disco y,",
    "  si escribes confirmar, se BORRA y se instala Portix en el.",
    "",
    "Si algo falla",
    "  Boton PORTIX OS > Consola de recuperacion. Si el escritorio no",
    "  arranca, queda la consola de texto del sistema.",
    "  Informa del fallo en github.com/omarPVP123131/Portix-OS/issues",
    "",
    "Cierra esta ventana con la x; no volvera a abrirse sola.",
    "Para verla otra vez: Boton PORTIX OS > Ayuda.",
];

/// [T-112 L2] La sesión volvió de la consola (SIGCONT): la pantalla la pintó la consola.
static REANUDADO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

extern "C" fn al_reanudar(_senal: u64) {
    REANUDADO.store(true, core::sync::atomic::Ordering::Release);
}

/// ¿Se abre sola la Ayuda? Sólo en la sesión que lanza `init` (`--sesion`), si nunca se cerró
/// (la marca no existe) y hay un /var donde dejarla. Un `run portix-wm` de la suite o con
/// clientes Wayland no la abre: taparía la Terminal a la que se teclea.
fn ayuda_primer_arranque(sesion: bool) -> bool {
    sesion && !existe(MARCA_AYUDA.as_bytes(), 0) && existe(b"/var", 0)
}

/// Cerrar la Ayuda la da por vista (como hacía el escritorio del núcleo).
fn marcar_ayuda_vista() {
    for d in ["/var/lib", "/var/lib/portix"] { let _ = portix_rt::fs::mkdir(d, 0o755); }
    use portix_rt::fs::{File, O_WRONLY, O_CREAT};
    match File::open(MARCA_AYUDA, O_WRONLY | O_CREAT) {
        Ok(f) => {
            let _ = f.write(b"1\n");
            println!("[PORTIX-WM] Ayuda vista: {} (no vuelve a abrirse sola)", MARCA_AYUDA);
        }
        Err(e) => println!("[PORTIX-WM] no se pudo crear {} rc={}", MARCA_AYUDA, e),
    }
}

// ── [T-226] DOOM de Debian (RFC-0016) ─────────────────────────────────────────
// No viene en la imagen: se instala dentro de Portix con `pkg deb-add chocolate-doom freedoom`
// (decisión del usuario). El icono lo lanza como cliente Wayland si está; si no, dice cómo.
const DOOM_BIN: &[u8] = b"/usr/games/chocolate-doom";
/// Freedoom: fase 1 (episodios, como el DOOM original) y, si no está, la fase 2.
const DOOM_WADS: [&[u8]; 2] = [
    b"/usr/share/games/doom/freedoom1.wad",
    b"/usr/share/games/doom/freedoom2.wad",
];
const DOOM_INSTALAR: &str = "pkg deb-add chocolate-doom freedoom";
/// SDL2 por Wayland no tiene framebuffer por software: incluso su renderer «software» sube la
/// imagen con una textura de GL (EGL de Mesa, llvmpipe, como el EGL/GLES2 que mide T-109).
/// chocolate-doom no depende de esas bibliotecas; sin ellas, `SDL_RecreateWindow` destruye la
/// ventana, no carga GL y la vuelve a destruir: #PF en `Wayland_DestroyWindow` (CR2=0x80,
/// run 49623144315). Se exigen antes de lanzar y se instalan con la segunda orden.
const DOOM_INSTALAR_GL: &str = "pkg deb-add libegl1 libgles2 libopengl0";
const DOOM_LIBS_GL: [&[u8]; 3] = [
    b"/usr/lib/x86_64-linux-gnu/libEGL.so.1",
    b"/usr/lib/x86_64-linux-gnu/libGLESv2.so.2",
    b"/usr/lib/x86_64-linux-gnu/libOpenGL.so.0",
];
/// Entorno extra de DOOM: el renderer GLES2 de SDL primero (el camino EGL probado); si fallara,
/// SDL sigue con los demás, y `libopengl0` evita que el de GL de escritorio tropiece al cargar.
const DOOM_ENTORNO: [&[u8]; 1] = [b"SDL_RENDER_DRIVER=opengles2\0"];

/// Entorno extra para un cliente Wayland: el de DOOM si es DOOM (icono y `--wayland-exec`
/// lanzan lo mismo), ninguno para los demás.
fn entorno_de(ruta: &[u8]) -> &'static [&'static [u8]] {
    if ruta == DOOM_BIN { &DOOM_ENTORNO } else { &[] }
}

/// `true` si `ruta` existe con permiso `modo` (`access(2)`: 0 = existe, 1 = ejecutable).
fn existe(ruta: &[u8], modo: i32) -> bool {
    let mut c = [0u8; 96];
    if ruta.len() >= c.len() { return false; }
    c[..ruta.len()].copy_from_slice(ruta);
    portix_rt::syscall::sys_access(c.as_ptr(), modo) == 0
}

/// IWAD de Freedoom instalado, o `None` si falta el motor o los datos.
fn doom_iwad() -> Option<&'static [u8]> {
    if !existe(DOOM_BIN, 1) { return None; }
    DOOM_WADS.iter().copied().find(|w| existe(w, 0))
}

/// Primera biblioteca de GL que falta para DOOM, o `None` si están todas.
fn doom_falta_gl() -> Option<&'static [u8]> {
    DOOM_LIBS_GL.iter().copied().find(|l| !existe(l, 0))
}

/// Configuración inicial de chocolate-doom en `$HOME` (`HOME=/root`, lo pone `launch_exec`):
/// sin la pantalla ENDOOM al salir, que abre una segunda ventana de texto y espera una tecla.
/// Solo si no existe: lo que el usuario cambie dentro del juego se respeta (chocolate-doom
/// reescribe el fichero completo al salir).
const DOOM_CFG_DIRS: [&str; 3] = ["/root/.local", "/root/.local/share", "/root/.local/share/chocolate-doom"];
const DOOM_CFG: &str = "/root/.local/share/chocolate-doom/chocolate-doom.cfg";

fn doom_preparar_config() {
    if existe(DOOM_CFG.as_bytes(), 0) { return; }
    for d in DOOM_CFG_DIRS { let _ = portix_rt::fs::mkdir(d, 0o755); }
    use portix_rt::fs::{File, O_WRONLY, O_CREAT};
    match File::open(DOOM_CFG, O_WRONLY | O_CREAT) {
        Ok(f) => {
            let _ = f.write(b"show_endoom                   0\n"); // `File` se cierra al soltarse
            println!("[WM-DOOM] configuracion inicial {} (sin ENDOOM)", DOOM_CFG);
        }
        Err(e) => println!("[WM-DOOM] no se pudo crear {} rc={}", DOOM_CFG, e),
    }
}

/// Argumentos de chocolate-doom: ventana de 640x480 (escala 2x de 320x200 con la corrección de
/// aspecto), sin sonido porque `/dev/dsp` todavía descarta las muestras (T-184, T-231) y sin el
/// cuadro de diálogo de SDL al salir con error (`-nogui`; el mensaje va igualmente a la salida).
fn doom_argumentos(iwad: &'static [u8]) -> [&'static [u8]; 9] {
    [DOOM_BIN, b"-iwad", iwad, b"-window", b"-geometry", b"640x480", b"-nosound", b"-nogui", b"-nograbmouse"]
}

/// Aplicaciones del menú de inicio, en orden, con el índice de su ventana en `wins`.
const MENU_APPS: [(&str, u32, usize); 10] = [
    ("Terminal", 0x60a5fa, IDX_TERMINAL),
    ("Archivos", 0xfbbf24, IDX_ARCHIVOS),
    ("Editor de texto", 0xf0abfc, IDX_EDITOR),
    ("Portix-Store", 0x34d399, IDX_STORE),
    ("Visor de texto", 0x818cf8, IDX_VISOR),
    ("Calculadora", 0xa3e635, 2),
    ("Monitor del Sistema", 0x93c5fd, 0),
    // [T-111 L3] Las dos abren la ventana de recuperación: la consola, o el asistente de `install`.
    ("Consola de recuperación", 0xfb923c, IDX_RECUPERACION),
    (MENU_INSTALAR, 0xf43f5e, IDX_RECUPERACION),
    ("Ayuda", 0x22d3ee, IDX_AYUDA),
];

#[derive(Clone)]
struct Window {
    id: usize,
    /// Posición, tamaño, foco, apilamiento y estado (ventanas.rs, probado en el anfitrión).
    e: ventanas::Estado,
    title: &'static str,
    dynamic_title: Option<alloc::string::String>,
    // Interactive tabs / mode
    tab_idx: usize,
    metric_refresh_cnt: usize,
    /// Directorio que muestra Archivos (ventana 5).
    ruta: alloc::string::String,
    /// Contenido leído del sistema (monitor, archivos, visor): texto y color.
    lineas: alloc::vec::Vec<(alloc::string::String, u32)>,
    /// Entradas de Archivos: nombre y si es directorio.
    entradas: alloc::vec::Vec<(alloc::string::String, bool)>,
    /// Memoria usada en % (pestaña Memoria del monitor).
    pct_mem: usize,
}

impl core::ops::Deref for Window {
    type Target = ventanas::Estado;
    fn deref(&self) -> &ventanas::Estado {
        &self.e
    }
}

impl core::ops::DerefMut for Window {
    fn deref_mut(&mut self) -> &mut ventanas::Estado {
        &mut self.e
    }
}

impl AsRef<ventanas::Estado> for Window {
    fn as_ref(&self) -> &ventanas::Estado {
        &self.e
    }
}

impl AsMut<ventanas::Estado> for Window {
    fn as_mut(&mut self) -> &mut ventanas::Estado {
        &mut self.e
    }
}

impl Window {
    fn new(id: usize, x: usize, y: usize, width: usize, height: usize, title: &'static str, active: bool, workspace: usize) -> Self {
        Self {
            id,
            e: ventanas::Estado::nuevo(x, y, width, height, workspace, id, active),
            title,
            dynamic_title: None,
            tab_idx: 0,
            metric_refresh_cnt: 1,
            ruta: alloc::string::String::from("/"),
            lineas: alloc::vec::Vec::new(),
            entradas: alloc::vec::Vec::new(),
            pct_mem: 0,
        }
    }

    fn draw(&self, fb: &Framebuffer, calc: &Calculator, sesiones: &Sesiones, store: &Store) {
        if !self.visible { return; }

        // Sombra volumétrica difusa (3D Ambient Occlusion Elevation)
        draw_soft_shadow(fb, self.x, self.y, self.width, self.height);

        // Fondo de ventana oscuro moderno
        fb.fill_rect(self.x, self.y, self.width, self.height, 0x161927);

        // Barra de título con altura de 28 px
        let title_bg = if self.active { 0x242b3d } else { 0x1a1e2b };
        fb.fill_rect(self.x, self.y, self.width, 28, title_bg);
        // Resplandor superior en la barra de título
        fb.fill_rect(self.x + 1, self.y + 1, self.width - 2, 1, if self.active { 0x38bdf8 } else { 0x475569 });

        // Botones de control estilo semáforo circular (macOS Traffic Light Buttons)
        draw_circle(fb, self.x + 16, self.y + 14, 5, 0xff5f56, 0xe0443e); // Cerrar (Rojo)
        draw_circle(fb, self.x + 30, self.y + 14, 5, 0xffbd2e, 0xdea125); // Minimizar (Amarillo)
        draw_circle(fb, self.x + 44, self.y + 14, 5, 0x27c93f, 0x1aab29); // Maximizar (Verde)

        // Borde doble de ventana: exterior iluminado si está activa
        let border_outer = if self.active { 0x38bdf8 } else { 0x334155 };
        fb.draw_rect(self.x, self.y, self.width, self.height, border_outer);
        fb.draw_rect(self.x + 1, self.y + 1, self.width - 2, self.height - 2, 0x0f172a);

        // Divisor inferior de la barra de título
        fb.fill_rect(self.x + 1, self.y + 28, self.width - 2, 1, if self.active { 0x38bdf8 } else { 0x334155 });

        // Botón clásico de rescate [X] a la derecha
        fb.fill_rect(self.x + self.width - 24, self.y + 6, 18, 16, 0xef4444);
        font::draw_str(fb, self.x + self.width - 19, self.y + 10, "x", 0xffffff);

        // Título de ventana centrado con sombra tipográfica
        let title_str = self.dynamic_title.as_deref().unwrap_or(self.title);
        let title_len = title_str.chars().count();
        let title_x = self.x + (self.width.saturating_sub(title_len * 8)) / 2;
        let title_fg = if self.active { 0xf8fafc } else { 0x94a3b8 };
        font::draw_str(fb, title_x + 1, self.y + 11, title_str, 0x0b0e14);
        font::draw_str(fb, title_x, self.y + 10, title_str, title_fg);

        // Window Body Content based on window id
        match self.id {
            1 => self.draw_system_monitor(fb),
            2 | 7 | 8 => self.draw_vt(fb, sesiones.de_ventana(self.id)),
            3 => self.draw_calculator(fb, calc),
            5 => self.draw_files_explorer(fb),
            6 => self.draw_text_editor(fb),
            9 => store.draw(fb, self.x, self.y, self.width, self.height),
            15 => self.draw_ayuda(fb),
            _ => {}
        }
    }

    fn draw_files_explorer(&self, fb: &Framebuffer) {
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, self.height - 46, 0x1a1b26);
        font::draw_str(fb, self.x + 18, self.y + 42, &self.ruta, 0x7aa2f7);
        // Boton Subir (al directorio padre)
        let btn_x = self.x + self.width - 90;
        fb.fill_rect(btn_x, self.y + 38, 76, 20, 0x3b82f6);
        font::draw_str(fb, btn_x + 14, self.y + 42, "Subir", 0xffffff);
        fb.fill_rect(self.x + 18, self.y + 60, self.width - 36, 1, 0x3b4261);
        if self.entradas.is_empty() {
            font::draw_str(fb, self.x + 24, self.y + 70, "(directorio vacio o ilegible)", 0x565f89);
        }
        let filas = (self.height.saturating_sub(80)) / 18;
        for (i, (nombre, es_dir)) in self.entradas.iter().take(filas).enumerate() {
            let row_y = self.y + 66 + i * 18;
            if i % 2 == 0 {
                fb.fill_rect(self.x + 18, row_y - 2, self.width - 36, 18, 0x1f2335);
            }
            let (pre, col) = if *es_dir { ("[DIR]  ", 0x7dcfff) } else { ("       ", 0xc0caf5) };
            font::draw_str(fb, self.x + 24, row_y + 1, pre, col);
            font::draw_str(fb, self.x + 24 + 7 * 8, row_y + 1, nombre, col);
        }
        if self.entradas.len() > filas {
            let mas = alloc::format!("... y {} mas", self.entradas.len() - filas);
            font::draw_str(fb, self.x + 24, self.y + self.height - 18, &mas, 0x565f89);
        }
    }

    fn draw_ayuda(&self, fb: &Framebuffer) {
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, self.height - 46, 0x1a1b26);
        let max_c = (self.width.saturating_sub(40)) / 8;
        let filas = (self.height.saturating_sub(56)) / 16;
        let without_bash = sesion::terminal_program().3;  // [T-248]
        for (i, l) in AYUDA.iter().map(|l| sesion::help_line(l, without_bash)).take(filas).enumerate() {
            let col = if i == 0 { 0x22d3ee } else if !l.starts_with(' ') { 0xfbbf24 } else { 0xc0caf5 };
            let fin = l.char_indices().nth(max_c).map(|(k, _)| k).unwrap_or(l.len());
            font::draw_str(fb, self.x + 20, self.y + 44 + i * 16, &l[..fin], col);
        }
    }

    fn draw_text_editor(&self, fb: &Framebuffer) {
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, self.height - 46, 0x1a1b26);
        fb.fill_rect(self.x + 10, self.y + 36, self.width - 20, 24, 0x24283b);
        let cab = alloc::format!("{} (solo lectura)", self.ruta);
        font::draw_str(fb, self.x + 20, self.y + 42, &cab, 0x7aa2f7);
        let max_c = (self.width.saturating_sub(40)) / 8;
        let filas = (self.height.saturating_sub(80)) / 18;
        for (i, (linea, col)) in self.lineas.iter().take(filas).enumerate() {
            let fin = linea.char_indices().nth(max_c).map(|(k, _)| k).unwrap_or(linea.len());
            font::draw_str(fb, self.x + 20, self.y + 68 + i * 18, &linea[..fin], *col);
        }
    }

    fn draw_system_monitor(&self, fb: &Framebuffer) {
        // Tab buttons inside window
        let tabs = ["Sistema", "Memoria", "Procesos", "Red"];
        for (i, &t) in tabs.iter().enumerate() {
            let bx = self.x + 12 + i * 86;
            let by = self.y + 32;
            let active = i == self.tab_idx;
            let bg = if active { 0x7aa2f7 } else { 0x1f2335 };
            let fg = if active { 0x1a1b26 } else { 0xc0caf5 };
            fb.fill_rect(bx, by, 80, 22, bg);
            fb.draw_rect(bx, by, 80, 22, 0x414868);
            font::draw_str(fb, bx + 6, by + 5, t, fg);
        }

        // Action button [Refrescar]
        let r_btn_x = self.x + self.width - 100;
        let r_btn_y = self.y + 32;
        fb.fill_rect(r_btn_x, r_btn_y, 88, 22, 0x9ece6a);
        font::draw_str(fb, r_btn_x + 8, r_btn_y + 5, "Refrescar", 0x1a1b26);

        // Inner panel
        let panel_y = self.y + 60;
        fb.fill_rect(self.x + 12, panel_y, self.width - 24, self.height - 72, 0x1a1b26);
        fb.draw_rect(self.x + 12, panel_y, self.width - 24, self.height - 72, 0x24283b);

        let max_c = (self.width.saturating_sub(48)) / 8;
        let mut y = panel_y + 14;
        for (linea, col) in self.lineas.iter() {
            if y + 16 > panel_y + self.height - 72 { break; }
            let fin = linea.char_indices().nth(max_c).map(|(k, _)| k).unwrap_or(linea.len());
            font::draw_str(fb, self.x + 24, y, &linea[..fin], *col);
            y += 20;
        }
        if self.tab_idx == 0 {
            let res = alloc::format!("Pantalla: {}x{} a {} bpp", fb.width, fb.height, fb.bpp);
            font::draw_str(fb, self.x + 24, y, &res, 0xe0af68);
        }
        if self.tab_idx == 1 {
            // Barra de memoria usada, proporcional al dato leido.
            let bw = 360usize.min(self.width.saturating_sub(60));
            fb.fill_rect(self.x + 24, y + 6, bw, 20, 0x16161e);
            fb.fill_rect(self.x + 24, y + 6, bw * self.pct_mem.min(100) / 100, 20, 0x7aa2f7);
            fb.draw_rect(self.x + 24, y + 6, bw, 20, 0x3b4261);
        }
    }

    /// La rejilla del emulador de una sesión (Terminal o Editor), celda a celda.
    fn draw_vt(&self, fb: &Framebuffer, sesion: Option<&sesion::Sesion>) {
        let (x0, y0, w, h) = area_vt(self);
        fb.fill_rect(x0, y0, w, h, vt::BG_DEF);
        let Some(s) = sesion else {
            let texto = if self.id == 2 { "La terminal no esta abierta: pulsa Intro" } else if sesion::nano_path().is_none() {
                "nano no esta instalado. En la Terminal, con red: pkg deb-add bash nano" } else { "nano no esta abierto" };
            font::draw_str(fb, x0 + 8, y0 + 8, texto, 0xe0af68);
            return;
        };
        let v = &s.vt;
        for y in 0..v.filas.min(h / CEL_H) {
            for x in 0..v.cols.min(w / 8) {
                let c = v.celda(x, y);
                let (px, py) = (x0 + x * 8, y0 + y * CEL_H);
                if c.bg != vt::BG_DEF { fb.fill_rect(px, py, 8, CEL_H, c.bg); }
                if c.ch > b' ' && c.ch < 0x7F { font::draw_char(fb, px, py + 2, c.ch as char, c.fg); }
            }
        }
        if s.viva && v.cursor_visible && self.active && v.x < v.cols && v.y < v.filas {
            let c = v.celda(v.x, v.y);
            let (px, py) = (x0 + v.x * 8, y0 + v.y * CEL_H);
            fb.fill_rect(px, py, 8, CEL_H, vt::FG_DEF);
            if c.ch > b' ' && c.ch < 0x7F { font::draw_char(fb, px, py + 2, c.ch as char, vt::BG_DEF); }
        }
    }

    fn draw_calculator(&self, fb: &Framebuffer, calc: &Calculator) {
        // LCD Display
        let lcd_x = self.x + 20;
        let lcd_y = self.y + 36;
        let lcd_w = self.width - 40;
        fb.fill_rect(lcd_x, lcd_y, lcd_w, 36, 0x16161e);
        fb.draw_rect(lcd_x, lcd_y, lcd_w, 36, 0x414868);

        let disp_text = calc.display_str();
        let disp_x = lcd_x + lcd_w - 16 - disp_text.len() * 8;
        font::draw_str(fb, disp_x, lcd_y + 10, disp_text, 0x73daca);

        // 4x4 Calculator Buttons
        let grid = [
            ["7", "8", "9", "/"],
            ["4", "5", "6", "*"],
            ["1", "2", "3", "-"],
            ["C", "0", "=", "+"],
        ];

        let start_y = lcd_y + 46;
        let btn_w = (lcd_w - 24) / 4;
        let btn_h = 30;

        for (row_idx, row) in grid.iter().enumerate() {
            for (col_idx, &label) in row.iter().enumerate() {
                let bx = lcd_x + col_idx * (btn_w + 8);
                let by = start_y + row_idx * (btn_h + 8);
                let is_op = label == "+" || label == "-" || label == "*" || label == "/" || label == "=";
                let is_c = label == "C";
                let bg = if is_c { 0xf7768e } else if is_op { 0x7aa2f7 } else { 0x24283b };
                let fg = if is_c || is_op { 0x1a1b26 } else { 0xc0caf5 };

                fb.fill_rect(bx, by, btn_w, btn_h, bg);
                fb.draw_rect(bx, by, btn_w, btn_h, 0x3b4261);
                font::draw_str(fb, bx + btn_w / 2 - 4, by + 9, label, fg);
            }
        }
    }
}

// ── Datos reales para el monitor, Archivos y el visor ────────────────────────
// [2.2.0 etapa 2] Antes estas ventanas pintaban cifras y listados fijos
// («64 MB», «14 Transmitidos / 18 Recibidos», «/bin/pbox 68 KB»...). Ahora todo
// sale de /proc y del VFS en el momento de abrir, cambiar de pestaña o refrescar.
use alloc::string::String;
use alloc::vec::Vec;

fn leer_texto(ruta: &str) -> String {
    portix_rt::fs::read_to_string(ruta).unwrap_or_default()
}

/// Entradas de un directorio (nombre, es_directorio), directorios primero.
fn listar(ruta: &str) -> Vec<(String, bool)> {
    let mut c = Vec::with_capacity(ruta.len() + 1);
    c.extend_from_slice(ruta.as_bytes());
    c.push(0);
    let mut buf = alloc::vec![0u8; 32 * 1024];
    let n = portix_rt::syscall::sys_getdents(c.as_ptr(), buf.as_mut_ptr(), buf.len());
    let mut v: Vec<(String, bool)> = Vec::new();
    if n <= 0 { return v; }
    let n = n as usize;
    let mut pos = 0usize;
    while pos + 19 < n {
        let rl = u16::from_le_bytes([buf[pos + 16], buf[pos + 17]]) as usize;
        if rl == 0 || pos + rl > n { break; }
        let nb = &buf[pos + 19..pos + rl];
        let l = nb.iter().position(|&b| b == 0).unwrap_or(nb.len());
        if let Ok(nombre) = core::str::from_utf8(&nb[..l]) {
            if !nombre.is_empty() && nombre != "." && nombre != ".." {
                v.push((String::from(nombre), buf[pos + 18] == 2));
            }
        }
        pos += rl;
    }
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

fn campo_kb(texto: &str, clave: &str) -> u64 {
    texto.lines().find(|l| l.starts_with(clave))
        .and_then(|l| l[clave.len()..].split_whitespace().next())
        .and_then(|x| x.parse().ok()).unwrap_or(0)
}

fn cstr(b: &[u8]) -> &str {
    let l = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    core::str::from_utf8(&b[..l]).unwrap_or("?")
}

impl Window {
    /// Vuelve a leer del sistema lo que muestra la ventana.
    fn refrescar(&mut self) {
        match self.id {
            1 => self.refrescar_monitor(),
            5 => self.entradas = listar(&self.ruta),
            6 => {
                let t = leer_texto(&self.ruta);
                self.lineas = if t.is_empty() {
                    alloc::vec![(alloc::format!("No se pudo leer {}", self.ruta), 0xf7768e)]
                } else {
                    t.lines().map(|l| (String::from(l), 0xc0caf5)).collect()
                };
            }
            _ => {}
        }
    }

    fn refrescar_monitor(&mut self) {
        let mut v: Vec<(String, u32)> = Vec::new();
        match self.tab_idx {
            0 => {
                let mut u = portix_rt::syscall::UtsName { sysname: [0; 65], nodename: [0; 65], release: [0; 65], version: [0; 65], machine: [0; 65], domainname: [0; 65] };
                if portix_rt::uname(&mut u) == 0 {
                    v.push((alloc::format!("{} {} ({})", cstr(&u.sysname), cstr(&u.release), cstr(&u.machine)), 0x7aa2f7));
                    v.push((alloc::format!("Equipo: {}", cstr(&u.nodename)), 0xc0caf5));
                }
                let cpu = leer_texto("/proc/cpuinfo");
                let n = cpu.lines().filter(|l| l.starts_with("processor")).count();
                let modelo = cpu.lines().find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split(':').nth(1)).map(|x| x.trim()).unwrap_or("?");
                v.push((alloc::format!("CPU: {} x {}", n, modelo), 0x9ece6a));
                let up: f64 = leer_texto("/proc/uptime").split_whitespace().next()
                    .and_then(|x| x.parse().ok()).unwrap_or(0.0);
                let s = up as u64;
                v.push((alloc::format!("Encendido: {} h {} min {} s", s / 3600, (s / 60) % 60, s % 60), 0xbb9af7));
            }
            1 => {
                let m = leer_texto("/proc/meminfo");
                let total = campo_kb(&m, "MemTotal:");
                let libre = campo_kb(&m, "MemAvailable:").max(campo_kb(&m, "MemFree:"));
                let usada = total.saturating_sub(libre);
                self.pct_mem = if total > 0 { (usada * 100 / total) as usize } else { 0 };
                v.push((String::from("Leido de /proc/meminfo:"), 0x7aa2f7));
                v.push((alloc::format!("Total:  {} KiB ({} MiB)", total, total / 1024), 0xc0caf5));
                v.push((alloc::format!("Usada:  {} KiB ({} %)", usada, self.pct_mem), 0xe0af68));
                v.push((alloc::format!("Libre:  {} KiB", libre), 0x9ece6a));
            }
            2 => {
                v.push((String::from("  PID  EST  RSS(KiB)  NOMBRE"), 0x7aa2f7));
                let mut pids: Vec<u64> = listar("/proc").into_iter()
                    .filter(|(n, d)| *d && n.bytes().all(|b| b.is_ascii_digit()))
                    .filter_map(|(n, _)| n.parse().ok()).collect();
                pids.sort();
                for pid in pids {
                    let st = leer_texto(&alloc::format!("/proc/{}/status", pid));
                    if st.is_empty() { continue; }
                    let campo = |k: &str| st.lines().find(|l| l.starts_with(k)).map(|l| l[k.len()..].trim()).unwrap_or("");
                    let est = campo("State:").chars().next().unwrap_or('?');
                    v.push((alloc::format!("{:5}   {}   {:8}  {}", pid, est, campo_kb(&st, "VmRSS:"), campo("Name:")), 0xc0caf5));
                }
            }
            _ => {
                let d = leer_texto("/proc/net/dev");
                v.push((String::from("Leido de /proc/net/dev:"), 0x7aa2f7));
                for l in d.lines().skip(2) {
                    let mut it = l.split(':');
                    let (Some(nom), Some(resto)) = (it.next(), it.next()) else { continue };
                    let c: Vec<u64> = resto.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                    if c.len() >= 10 {
                        v.push((alloc::format!("{}: RX {} paquetes ({} B)", nom.trim(), c[1], c[0]), 0x9ece6a));
                        v.push((alloc::format!("{}  TX {} paquetes ({} B)", " ".repeat(nom.trim().len()), c[9], c[8]), 0xe0af68));
                    }
                }
                let tcp = leer_texto("/proc/net/tcp").lines().skip(1).filter(|l| !l.trim().is_empty()).count();
                v.push((alloc::format!("Conexiones TCP (/proc/net/tcp): {}", tcp), 0xc0caf5));
            }
        }
        self.lineas = v;
    }
}

// ── Desktop Layout Rendering ────────────────────────────────────────────────
// ── Desktop Layout Rendering ────────────────────────────────────────────────
#[inline(always)]
fn blend_pixel(fb: &Framebuffer, x: usize, y: usize, color: u32, alpha: u8) {
    if x < fb.width && y < fb.height {
        let dst = fb.get_pixel(x, y);
        let blended = portix_rt::alpha_blend(color, dst, alpha);
        fb.put_pixel(x, y, blended);
    }
}

fn draw_soft_shadow(fb: &Framebuffer, x: usize, y: usize, w: usize, h: usize) {
    // Sombra volumétrica multicapa con atenuación cuadrática (Ambient Occlusion)
    let layers: [(usize, u8); 4] = [(2, 130), (4, 80), (6, 45), (8, 20)];
    for &(offset, alpha) in &layers {
        let y_bot = y + h + offset - 1;
        let x_start = x + offset;
        let x_end = (x + w + offset).min(fb.width);
        if y_bot < fb.height {
            for px in x_start..x_end {
                blend_pixel(fb, px, y_bot, 0x000000, alpha);
            }
        }
        let x_right = x + w + offset - 1;
        let y_start = y + offset;
        let y_end = (y + h + offset).min(fb.height);
        if x_right < fb.width {
            for py in y_start..y_end {
                blend_pixel(fb, x_right, py, 0x000000, alpha);
            }
        }
    }
}

fn draw_circle(fb: &Framebuffer, cx: usize, cy: usize, radius: usize, fill_color: u32, border_color: u32) {
    let r_sq = (radius * radius) as isize;
    let r_inner_sq = ((radius.saturating_sub(1)) * (radius.saturating_sub(1))) as isize;
    for dy in -(radius as isize)..=(radius as isize) {
        for dx in -(radius as isize)..=(radius as isize) {
            let d_sq = dx * dx + dy * dy;
            let px = (cx as isize + dx) as usize;
            let py = (cy as isize + dy) as usize;
            if d_sq <= r_sq && px < fb.width && py < fb.height {
                let col = if d_sq > r_inner_sq { border_color } else { fill_color };
                fb.put_pixel(px, py, col);
            }
        }
    }
}

fn draw_wallpaper(fb: &Framebuffer) {
    // Gradiente diagonal celestial: Zafiro nocturno (#080c18) a Índigo profundo (#1e1b4b)
    for y in 0..fb.height {
        let y_ratio = (y * 256) / fb.height;
        for x in 0..fb.width {
            let x_ratio = (x * 256) / fb.width;
            let diag = (x_ratio + y_ratio) / 2;
            let r = (8 + (diag * 20) / 255) as u32;
            let g = (12 + (diag * 14) / 255) as u32;
            let b = (24 + (diag * 52) / 255) as u32;
            let mut col = (r << 16) | (g << 8) | b;

            // Resplandor radial ambiental (centro 512, 320)
            let dx = (x as isize - 512).abs();
            let dy = (y as isize - 320).abs();
            let dist = (dx * dx + dy * dy) as usize;
            if dist < 140_000 {
                let glow = ((140_000 - dist) * 32) / 140_000;
                let gr = (r + glow as u32).min(255);
                let gg = (g + (glow as u32 * 3) / 4).min(255);
                let gb = (b + glow as u32 * 2).min(255);
                col = (gr << 16) | (gg << 8) | gb;
            }

            // Puntos de matriz geométrica sutil cada 48 píxeles
            if x % 48 == 0 && y % 48 == 0 {
                col = portix_rt::alpha_blend(0x38bdf8, col, 70);
            }

            fb.put_pixel(x, y, col);
        }
    }

    // Tarjeta del Asistente en el centro del fondo de pantalla
    let ac_x = 240;
    let ac_y = 120;
    let ac_w = 544;
    let ac_h = 240;
    draw_soft_shadow(fb, ac_x, ac_y, ac_w, ac_h);
    fb.fill_rect(ac_x, ac_y, ac_w, ac_h, 0x0f172a);
    fb.draw_rect(ac_x, ac_y, ac_w, ac_h, 0x38bdf8);
    fb.fill_rect(ac_x + 1, ac_y + 1, ac_w - 2, 28, 0x1e293b);

    draw_circle(fb, ac_x + 18, ac_y + 14, 8, 0x2563eb, 0x38bdf8);
    font::draw_str(fb, ac_x + 14, ac_y + 10, "*", 0xffffff);
    font::draw_str(fb, ac_x + 34, ac_y + 10, "PORTIX-WM -- COMO SE USA", 0x38bdf8);

    font::draw_str(fb, ac_x + 16, ac_y + 38, "Gestor de ventanas en Ring 3. Lo que muestra se lee del sistema.", 0xf8fafc);
    font::draw_str(fb, ac_x + 16, ac_y + 54, "Clientes Wayland reales: portix-wm --wayland-exec <programa>", 0x94a3b8);

    let tiles = [
        // [T-111 L3] Lo que hace hoy cada cosa (antes: /bin/sh -c, «ws 4» y «q sale», de antes de L2).
        ("Terminal", "bash en un pty; nano guarda", 0x38bdf8),
        ("Archivos", "Navega; abre ficheros en nano", 0x10b981),
        ("Recuperacion", "Menu: consola e instalar", 0xfb923c),
        ("Portix-Store", "F8: instala con /bin/pkg", 0xa855f7),
    ];

    for (i, (t_title, t_desc, col)) in tiles.iter().enumerate() {
        let tx = ac_x + 16 + (i % 2) * 260;
        let ty = ac_y + 78 + (i / 2) * 58;
        fb.fill_rect(tx, ty, 248, 50, 0x1e293b);
        fb.draw_rect(tx, ty, 248, 50, *col);
        font::draw_str(fb, tx + 10, ty + 8, t_title, *col);
        font::draw_str(fb, tx + 10, ty + 26, t_desc, 0xc0caf5);
    }

    fb.fill_rect(ac_x + 12, ac_y + 200, ac_w - 24, 28, 0x16161e);
    fb.draw_rect(ac_x + 12, ac_y + 200, ac_w - 24, 28, 0x334155);
    font::draw_str(fb, ac_x + 20, ac_y + 208, "F5-F8 escritorios - F9 mosaico - F11 otra ventana - F12 sale", 0x38bdf8);

    let brand = "PORTIX OS";
    let sub = "Nucleo en Rust con ABI propia y compatibilidad con Linux";
    let bx = (fb.width.saturating_sub(brand.len() * 8)) / 2;
    let by = 375;
    font::draw_str(fb, bx + 1, by + 1, brand, 0x050810);
    font::draw_str(fb, bx, by, brand, 0x38bdf8);
    let sx = (fb.width.saturating_sub(sub.len() * 8)) / 2;
    font::draw_str(fb, sx + 1, by + 19, sub, 0x050810);
    font::draw_str(fb, sx, by + 18, sub, 0x64748b);
}

fn draw_desktop_icons(fb: &Framebuffer) {
    let icons = [
        ("Terminal ", ">_", 0x38bdf8),
        ("Archivos ", "FL", 0xf59e0b),
        ("Calculad ", "+-", 0x10b981),
        ("Visor    ", "TX", 0x818cf8),
        ("Monitor  ", "CPU", 0xec4899),
        ("DOOM     ", "DM", 0xef4444), // [T-226]
    ];

    for (i, &(name, glyph, col)) in icons.iter().enumerate() {
        let ix = 24;
        let iy = 32 + i * 68;

        draw_soft_shadow(fb, ix, iy, 48, 44);
        fb.fill_rect(ix, iy, 48, 44, 0x1e293b);
        fb.draw_rect(ix, iy, 48, 44, col);
        fb.fill_rect(ix + 2, iy + 2, 44, 1, 0x475569);

        font::draw_str(fb, ix + 14, iy + 18, glyph, col);

        let lx = ix.saturating_sub(10);
        fb.fill_rect(lx, iy + 48, 68, 16, 0x0f172a);
        fb.draw_rect(lx, iy + 48, 68, 16, 0x334155);
        font::draw_str(fb, lx + 4, iy + 52, name, 0xf8fafc);
    }
}

fn draw_start_menu(fb: &Framebuffer, is_open: bool) {
    if !is_open { return; }
    let m = ventanas::menu_inicio(fb.height);
    let (sm_x, sm_y, sm_w, sm_h) = (m.x, m.y, m.w, m.h);

    draw_soft_shadow(fb, sm_x, sm_y, sm_w, sm_h);

    fb.fill_rect(sm_x, sm_y, sm_w, sm_h, 0x0f172a);
    fb.draw_rect(sm_x, sm_y, sm_w, sm_h, 0x38bdf8);
    fb.fill_rect(sm_x + 1, sm_y + 1, sm_w - 2, 1, 0x60a5fa);

    draw_circle(fb, sm_x + 24, sm_y + 24, 12, 0x2563eb, 0x60a5fa);
    font::draw_str(fb, sm_x + 18, sm_y + 20, "PX", 0xffffff);
    font::draw_str(fb, sm_x + 44, sm_y + 16, "root (Administrador)", 0xf8fafc);
    font::draw_str(fb, sm_x + 44, sm_y + 28, "Portix - escritorio portix-wm", 0x38bdf8);

    fb.fill_rect(sm_x + 12, sm_y + 44, sm_w - 24, 20, 0x1e293b);
    fb.draw_rect(sm_x + 12, sm_y + 44, sm_w - 24, 20, 0x475569);
    font::draw_str(fb, sm_x + 20, sm_y + 50, "Aplicaciones", 0x94a3b8);

    fb.fill_rect(sm_x + 12, sm_y + 70, sm_w - 24, 1, 0x334155);

    for (i, &(name, col, _)) in MENU_APPS.iter().enumerate() {
        let ay = sm_y + 78 + i * 22;
        fb.fill_rect(sm_x + 14, ay + 3, 6, 6, col);
        font::draw_str(fb, sm_x + 26, ay + 2, name, 0xf1f5f9);
    }

    fb.fill_rect(sm_x + 12, sm_y + 296, sm_w - 24, 1, 0x334155);
    font::draw_str(fb, sm_x + 16, sm_y + 304, "Salir al Shell [F12]", 0xf43f5e);
}

fn apply_tiling_layout(wins: &mut [Window], current_ws: usize, screen_w: usize, screen_h: usize) {
    ventanas::aplicar_mosaico(wins, current_ws, screen_w, screen_h);
}

fn draw_taskbar(fb: &Framebuffer, wins: &[Window], start_open: bool, current_ws: usize, tiling: bool) {
    let bar_h = 42;
    let bar_y = fb.height - bar_h - 4;
    let bar_x = 8;
    let bar_w = fb.width - 16;

    draw_soft_shadow(fb, bar_x, bar_y, bar_w, bar_h);

    fb.fill_rect(bar_x, bar_y, bar_w, bar_h, 0x0f172a);
    fb.draw_rect(bar_x, bar_y, bar_w, bar_h, 0x1e293b);
    fb.fill_rect(bar_x + 1, bar_y, bar_w - 2, 1, 0x38bdf8);

    // Botón Start
    let start_bg = if start_open { 0x10b981 } else { 0x2563eb };
    let start_border = if start_open { 0x34d399 } else { 0x60a5fa };
    fb.fill_rect(bar_x + 8, bar_y + 5, 110, 32, start_bg);
    fb.draw_rect(bar_x + 8, bar_y + 5, 110, 32, start_border);
    font::draw_str(fb, bar_x + 14, bar_y + 17, "PORTIX OS", 0xffffff);

    // Selector de Espacios de Trabajo [1] [2] [3] [4]
    let ws_start_x = bar_x + 124;
    let ws_labels = ["1", "2", "3", "4"];
    for (i, label) in ws_labels.iter().enumerate() {
        let bx = ws_start_x + i * 26;
        let is_cur = (i + 1) == current_ws;
        let bg = if is_cur { 0x0284c7 } else { 0x1e293b };
        let fg = if is_cur { 0xffffff } else { 0x94a3b8 };
        let border = if is_cur { 0x38bdf8 } else { 0x334155 };
        fb.fill_rect(bx, bar_y + 6, 22, 30, bg);
        fb.draw_rect(bx, bar_y + 6, 22, 30, border);
        font::draw_str(fb, bx + 7, bar_y + 16, label, fg);
    }

    // Botón TILE / FLOAT
    let tile_btn_x = ws_start_x + 4 * 26 + 4;
    let (t_bg, t_border, t_text) = if tiling {
        (0x059669, 0x34d399, "TILE")
    } else {
        (0x334155, 0x64748b, "FLOAT")
    };
    fb.fill_rect(tile_btn_x, bar_y + 6, 48, 30, t_bg);
    fb.draw_rect(tile_btn_x, bar_y + 6, 48, 30, t_border);
    font::draw_str(fb, tile_btn_x + 6, bar_y + 16, t_text, 0xffffff);

    // Pestañas del escritorio: visibles y minimizadas (ventanas::pestanas, lo mismo que el clic).
    for (i, tab_x) in ventanas::pestanas(wins, current_ws, bar_x, bar_w) {
        let win = &wins[i];
        let bg = if win.active { 0x334155 } else { 0x1e293b };
        let fg = if win.active { 0xffffff } else if win.minimizada { 0x64748b } else { 0x94a3b8 };
        let border = if win.active { 0x38bdf8 } else { 0x475569 };

        fb.fill_rect(tab_x, bar_y + 5, ventanas::PESTANA_ANCHO, 32, bg);
        fb.draw_rect(tab_x, bar_y + 5, ventanas::PESTANA_ANCHO, 32, border);
        let full_title = win.dynamic_title.as_deref().unwrap_or(win.title);
        let cut_end = full_title.char_indices().nth(11).map(|(i, _)| i).unwrap_or(full_title.len());
        let title_cut = &full_title[..cut_end];
        font::draw_str(fb, tab_x + 10, bar_y + 14, title_cut, fg);

        // Raya bajo el título: activa en azul, abierta en gris; minimizada, sin raya.
        if !win.minimizada {
            let dot_col = if win.active { 0x38bdf8 } else { 0x64748b };
            fb.fill_rect(tab_x + 52, bar_y + 32, 10, 2, dot_col);
        }
    }

    let tray_x = bar_x + bar_w - 430;
    // Reloj del RTC (CLOCK_REALTIME, UTC). Antes: iconos de Wi-Fi 7, camara,
    // volumen y S0ix que no existen, y la hora fija «20:50».
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    if portix_rt::clock_gettime(0, &mut ts).is_ok() && ts.tv_sec > 0 {
        let d = ts.tv_sec as u64 % 86400;
        let hora = alloc::format!("{:02}:{:02} UTC", d / 3600, (d / 60) % 60);
        font::draw_str(fb, tray_x + 304, bar_y + 16, &hora, 0xf8fafc);
    }
    fb.fill_rect(bar_x + bar_w - 48, bar_y + 6, 40, 30, 0xef4444);
    font::draw_str(fb, bar_x + bar_w - 38, bar_y + 16, "OFF", 0xffffff);
}

/// Lo que se hace con una ventana tras recorrerlas todas (cambia el foco de las demás).
#[derive(Clone, Copy)]
enum Accion {
    Cerrar,
    Minimizar,
    Maximizar,
}

/// Una ventana Wayland dibuja su contenido al tamaño que elige el cliente: tras maximizar o
/// restaurar se le pide el nuevo (xdg_toplevel.configure). El marco sigue después a la superficie.
fn pedir_tamano_al_cliente(win: &Window, wayland: Option<&mut wayland::WaylandServer>) {
    if !(11..=14).contains(&win.id) {
        println!("[WM-RESIZE] ventana={} maximizada={} {}x{}", win.id, win.maximizada, win.width, win.height);
        return;
    }
    let slot = win.id - 11;
    let cw = win.width.saturating_sub(4) as u32;
    let ch = win.height.saturating_sub(32) as u32;
    match wayland.map(|server| server.request_resize_slot(slot, cw, ch)) {
        Some(Ok(true)) => println!("[WM-RESIZE] slot={} -> {}x{} maximizada={}", slot, cw, ch, win.maximizada),
        Some(Ok(false)) | None => println!("[WM-RESIZE] slot={} sin cliente", slot),
        Some(Err(e)) => println!("[WM-RESIZE] slot={} rc={}", slot, e),
    }
}

/// Índices de ventana ordenados de abajo arriba según `z` (orden de pintado).
fn z_order(wins: &[Window]) -> alloc::vec::Vec<usize> {
    ventanas::orden_z(wins)
}

/// Ventana visible más alta (mayor `z`) del workspace que contiene el punto.
fn top_window_at(wins: &[Window], ws: usize, px: usize, py: usize) -> Option<usize> {
    ventanas::ventana_en(wins, ws, px, py)
}

fn draw_cursor(fb: &Framebuffer, mx: usize, my: usize) {
    const CURSOR: [&str; 15] = [
        "X              ",
        "XX             ",
        "X.X            ",
        "X..X           ",
        "X...X          ",
        "X....X         ",
        "X.....X        ",
        "X......X       ",
        "X.....XXXX     ",
        "X..X..X        ",
        "X.X X..X       ",
        "XX   X..X      ",
        "X     X..X     ",
        "       XX      ",
        "               ",
    ];

    // Sombra suave proyectada desplazada (+1, +1)
    for (cy, row) in CURSOR.iter().enumerate() {
        for (cx, ch) in row.chars().enumerate() {
            let px = mx + cx + 1;
            let py = my + cy + 1;
            if px < fb.width && py < fb.height && ch != ' ' {
                blend_pixel(fb, px, py, 0x000000, 110);
            }
        }
    }

    for (cy, row) in CURSOR.iter().enumerate() {
        for (cx, ch) in row.chars().enumerate() {
            let px = mx + cx;
            let py = my + cy;
            if px < fb.width && py < fb.height {
                if ch == 'X' {
                    fb.put_pixel(px, py, 0x0f172a);
                } else if ch == '.' {
                    fb.put_pixel(px, py, 0xffffff);
                }
            }
        }
    }
}

fn argument_present(argc: i32, argv: *const *const u8, expected: &[u8]) -> bool {
    if argc <= 1 || argv.is_null() { return false; }
    for i in 1..argc as usize {
        let arg = unsafe { *argv.add(i) };
        if arg.is_null() { continue; }
        let mut len = 0usize;
        while len < 256 && unsafe { *arg.add(len) } != 0 { len += 1; }
        if len == expected.len() {
            let bytes = unsafe { core::slice::from_raw_parts(arg, len) };
            if bytes == expected { return true; }
        }
    }
    false
}

fn argument_exec_slice<'a>(argc: i32, argv: *const *const u8) -> alloc::vec::Vec<&'a [u8]> {
    argument_exec_multi(argc, argv).into_iter().next().unwrap_or_default()
}

// [HITO2] Todos los comandos tras cada --wayland-exec (multiventana).
fn argument_exec_multi<'a>(argc: i32, argv: *const *const u8) -> alloc::vec::Vec<alloc::vec::Vec<&'a [u8]>> {
    let mut grupos: alloc::vec::Vec<alloc::vec::Vec<&'a [u8]>> = alloc::vec::Vec::new();
    if argc <= 1 || argv.is_null() { return grupos; }
    let mut i = 1usize;
    while i < argc as usize {
        let arg = unsafe { *argv.add(i) };
        if arg.is_null() { i += 1; continue; }
        let mut len = 0usize;
        while len < 512 && unsafe { *arg.add(len) } != 0 { len += 1; }
        let bytes = unsafe { core::slice::from_raw_parts(arg, len) };
        if bytes == b"--wayland-exec" {
            let mut grupo: alloc::vec::Vec<&'a [u8]> = alloc::vec::Vec::new();
            i += 1;
            while i < argc as usize {
                let sub = unsafe { *argv.add(i) };
                if sub.is_null() { i += 1; continue; }
                let mut slen = 0usize;
                while slen < 512 && unsafe { *sub.add(slen) } != 0 { slen += 1; }
                let sb = unsafe { core::slice::from_raw_parts(sub, slen) };
                if sb == b"--wayland-exec" { break; }
                grupo.push(sb);
                i += 1;
            }
            if !grupo.is_empty() { grupos.push(grupo); }
            continue;
        }
        i += 1;
    }
    grupos
}


// ── Main Entry Point ────────────────────────────────────────────────────────
#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, envp: *const *const u8) -> i32 {
    let pid = getpid();
    println!("==========================================================");
    println!(" [PORTIX-WM] Iniciando Servidor de Ventanas Interactivo   ");
    println!(" [PORTIX-WM] PID: {} | Espacio de Usuario (Ring 3 Rust)   ", pid);
    println!("==========================================================");

    let fb = match Framebuffer::acquire() {
        Some(fb) => fb,
        None => {
            println!("[PORTIX-WM] Error: No se pudo mapear el framebuffer");
            return 1;
        }
    };

    println!("[PORTIX-WM] Framebuffer mapeado: {}x{}x{} pitch={} (modo real via SYS_FB_INFO)", fb.width, fb.height, fb.bpp, fb.pitch);

    let mut wayland = match wayland::WaylandServer::new() {
        Ok(server) => Some(server),
        Err(e) => {
            println!("[T006-WM-FAIL] socket Wayland rc={}", e);
            None
        }
    };
    let mut wayland_child = -1i32;
    let mut wayland_children: alloc::vec::Vec<i32> = alloc::vec::Vec::new();
    // [T-226] DOOM lanzado desde el icono: la sesión no se cierra por inactividad mientras viva
    // (un timedemo, o jugar solo con el teclado del cliente), y se recoge al terminar.
    let mut doom_pid = -1i32;
    let exec_grupos = argument_exec_multi(argc, argv);
    let exec_cmd = argument_exec_slice(argc, argv);
    let launch_exec = !exec_cmd.is_empty();
    let launch_simple = argument_present(argc, argv, b"--wayland-client");
    let launch_terminal = argument_present(argc, argv, b"--wayland-terminal");
    let launch_gtk4 = argument_present(argc, argv, b"--wayland-gtk4");
    let wayland_gl = argument_present(argc, argv, b"--wayland-gl");
    if launch_exec || launch_simple || launch_terminal || launch_gtk4 {
        if let Some(server) = wayland.as_ref() {
            // [HITO2] Un hijo por cada --wayland-exec (slots 0..3 del servidor).
            if launch_exec && exec_grupos.len() > 1 {
                for grupo in &exec_grupos {
                    match server.launch_exec_env(grupo[0], &grupo[..], entorno_de(grupo[0])) {
                        Ok(pid) => {
                            wayland_children.push(pid);
                            let nombre = core::str::from_utf8(grupo[0]).unwrap_or("exec");
                            println!("[T006-WM-CLIENT] Linux {} pid={}", nombre, pid);
                        }
                        Err(e) => println!("[T006-WM-FAIL] fork cliente rc={}", e),
                    }
                }
            }
            let launched = if wayland_gl && launch_exec && exec_grupos.len() <= 1 {
                server.launch_exec_gl(exec_cmd[0], &exec_cmd[..])
            } else if launch_exec && exec_grupos.len() > 1 {
                Ok(wayland_children.first().copied().unwrap_or(-1))
            } else if launch_exec {
                server.launch_exec_env(exec_cmd[0], &exec_cmd[..], entorno_de(exec_cmd[0]))
            } else if launch_terminal {
                server.launch_debian_terminal()
            } else if launch_gtk4 {
                server.launch_gtk4()
            } else {
                server.launch_debian_client()
            };
            match launched {
                Ok(pid) => {
                    wayland_child = pid;
                    if pid > 0 && wayland_children.is_empty() { wayland_children.push(pid); }
                    if launch_exec {
                        let nombre = core::str::from_utf8(exec_cmd[0]).unwrap_or("exec");
                        println!("[T006-WM-CLIENT] Linux {} pid={}", nombre, pid);
                    } else {
                        let nombre = if launch_terminal {
                            "weston-terminal"
                        } else if launch_gtk4 {
                            "gtk4-widget-factory"
                        } else {
                            "weston-simple-shm"
                        };
                        println!("[T006-WM-CLIENT] Debian {} pid={}", nombre, pid);
                    }
                }
                Err(e) => println!("[T006-WM-FAIL] fork cliente rc={}", e),
            }
        }
    }

    // [T-111 L2] Terminal y Editor de texto: 80x32 celdas si caben (8x12 px cada una).
    let ancho_vt = (80 * 8 + 12).min(fb.width.saturating_sub(24));
    let alto_vt = (32 * CEL_H + 38).min(fb.height.saturating_sub(100));
    let mut wins = [
        Window::new(1, 60, 45, 460, 310, "Monitor del Sistema (Ring 3)", false, 1),
        Window::new(2, fb.width.saturating_sub(ancho_vt + 12), 40, ancho_vt, alto_vt, "Terminal", true, 1),
        Window::new(3, 60, 370, 420, 290, "Calculadora Nativa en Rust (Ring 3)", true, 1),
        Window::new(5, 70, 50, 480, 320, "Archivos", true, 2),
        Window::new(6, 560, 50, 440, 320, "Visor de texto", false, 2),
        Window::new(9, 20, 60, 470, 340, "Portix-Store (pkg real: HTTPS + SHA-256)", true, 4),
        Window::new(11, 340, 190, 254, 282, "Cliente Wayland (wl_shm)", true, 1),
        Window::new(12, 620, 210, 254, 282, "Cliente Wayland 2 (wl_shm)", false, 1),
        Window::new(13, 60, 420, 254, 282, "Cliente Wayland 3 (wl_shm)", false, 1),
        Window::new(14, 620, 420, 254, 282, "Cliente Wayland 4 (wl_shm)", false, 1),
        Window::new(7, 80, 60, ancho_vt, alto_vt, "Editor de texto", false, 1),
        Window::new(8, 100, 70, ancho_vt, alto_vt, "Consola de recuperación", false, 1),
        Window::new(15, 120, 60, (68 * 8 + 40).min(fb.width.saturating_sub(24)), (AYUDA.len() * 16 + 60).min(fb.height.saturating_sub(100)), "Ayuda", false, 1),
    ];
    for w in wins.iter_mut().skip(IDX_WL0) { w.visible = false; }
    wins[IDX_VISOR].ruta = alloc::string::String::from("/etc/os-release");
    for w in wins.iter_mut() { w.refrescar(); }
    // [HITO2] Con clientes Wayland (--wayland-exec y afines) el escritorio
    // arranca SIN las ventanas demo builtin: solapaban los marcos de los
    // slots (la Terminal en (530,45,470,310) cubria todo el slot 1) y los
    // clics de titulo/X caian en las builtin segun el z-order, impidiendo
    // enfocar o cerrar los clientes reales (sondas 5b/5d/6).
    if launch_exec || launch_simple || launch_terminal || launch_gtk4 {
        for w in wins.iter_mut().take(IDX_WL0) { w.visible = false; }
    }
    {
        let mut menu = alloc::string::String::new();
        for (i, &(name, _, _)) in MENU_APPS.iter().enumerate() {
            if i > 0 { menu.push_str(", "); }
            menu.push_str(name);
        }
        println!("[PORTIX-WM] Menu de inicio: {}", menu);
    }

    let mut current_workspace = 1usize;
    let mut tiling_mode = false;

    let mut calc = Calculator::new();
    let mut sesiones = Sesiones { terminal: None, editor: None, recuperacion: None, envp };
    // La Terminal abierta al empezar es bash de verdad (sin clientes Wayland, que la ocultan).
    if wins[IDX_TERMINAL].visible { sesiones.abrir_terminal(&wins[IDX_TERMINAL]); }
    let mut store = Store::new();
    println!("[PORTIX-WM] Portix-Store: {} paquetes en el indice ({}), {} instalados", store.pkgs.len(), store.index_source, store.pkgs.iter().filter(|p| p.installed).count());
    let mut start_menu_open = false;

    // Initial Desktop Rendering
    draw_wallpaper(&fb);
    draw_desktop_icons(&fb);
    for i in z_order(&wins) {
        let win = &wins[i];
        if win.workspace == current_workspace {
            win.draw(&fb, &calc, &sesiones, &store);
            if (11..=14).contains(&win.id) && win.visible {
                if let Some(server) = wayland.as_ref() {
                    server.composite_slot_at(win.id - 11, &fb, win.x + 2, win.y + 30);
                }
            }
        }
    }
    draw_taskbar(&fb, &wins, start_menu_open, current_workspace, tiling_mode);

    println!("[PORTIX-WM] Escritorio y ventanas interactivas renderizadas con exito.");
    println!("[PORTIX-WM] Servidor de ventanas listo para interaccion de usuario.");

    let mut prev_mx = 512usize;
    let mut prev_my = 384usize;
    draw_cursor(&fb, prev_mx, prev_my);

    let mut idle_ticks = 0usize;
    let mut prev_lbtn = false;
    let mut prev_rbtn = false;
    let mut z_counter: usize = wins.len() + 1;
    // Una sola ventana activa al empezar, y encima: la Terminal (si se ve; con clientes Wayland
    // las propias están ocultas y el foco lo toma el primer cliente que pinta).
    for w in wins.iter_mut() { w.active = false; }
    if wins[1].visible { ventanas::enfocar(&mut wins, 1, &mut z_counter); }
    // [T-112] La Ayuda del primer arranque, encima de todo (la única que se abre sola).
    // [T-112 L2] `--sesion`: lo lanza init. No se cierra por inactividad, no lee la serie (eso lo
    // decide el núcleo) y, cuando vuelve de la consola (Ctrl+Alt+F1, SIGCONT), se repinta entero.
    let es_sesion = argument_present(argc, argv, b"--sesion");
    if es_sesion {
        if portix_rt::process::install_handler(portix_rt::syscall::SIGCONT, al_reanudar).is_err() {
            println!("[PORTIX-WM] aviso: sin manejador de SIGCONT; al volver de la consola no se repintara");
        }
        println!("[PORTIX-WM] sesion de escritorio de init (Ctrl+Alt+F2: consola de texto)");
    }
    if !(launch_exec || launch_simple || launch_terminal || launch_gtk4) && ayuda_primer_arranque(es_sesion) {
        ventanas::abrir(&mut wins, IDX_AYUDA, &mut z_counter);
        println!("[PORTIX-WM] Ayuda de primer arranque abierta ({} no existe)", MARCA_AYUDA);
    }
    let wayland_had_frame = false;
    let wayland_pass_pending = false;
    // [HITO2] Estado por slot (ventanas 11..14 = indices 10..13).
    let mut slot_had_frame = [false; 4];
    let mut slot_pass_pending = [false; 4];
    // [HITO2] Doble clic en barra de titulo de ventana Wayland = resize.
    let mut last_title_click_ms = 0u64;
    let mut last_title_click_win = 0usize;
    // [FRENTE B-3] La sesion se cierra tras IDLE_EXIT_MS reales sin entrada
    // (CLOCK_MONOTONIC), no tras N vueltas de bucle: asi un operador (o la
    // suite por serial) tiene tiempo real para interactuar con Portix-Store.
    const IDLE_EXIT_MS: u64 = 8000;
    fn mono_ms() -> u64 {
        let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let _ = portix_rt::clock_gettime(1, &mut ts);
        (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
    }
    let mut last_input_ms = mono_ms();
    // [2.2.0] Contabilidad de la entrada, para que una prueba que no ve su
    // orden diga por qué: no llegó nada, llegó sin el salto de línea, o llegó
    // con el foco en otra ventana (y se descartó).
    let mut teclas_recibidas = 0usize;
    let mut teclas_a_terminal = 0usize;
    let mut teclas_sin_destino = 0usize;

    loop {
        let mut user_active = false;
        let mut needs_redraw = REANUDADO.swap(false, core::sync::atomic::Ordering::AcqRel);

        if doom_pid > 0 {
            let mut st = 0i32;
            // WNOHANG: el bucle del compositor no espera nunca al juego.
            if portix_rt::syscall::sys_waitpid(doom_pid, &mut st as *mut i32, 1) == doom_pid as i64 {
                println!("[WM-DOOM] terminado pid={} status={}", doom_pid, st);
                doom_pid = -1;
                needs_redraw = true;
            }
        }

        if let Some(server) = wayland.as_mut() {
            match server.poll(&fb) {
                Ok(changed) => { if changed { needs_redraw = true; } }
                Err(e) => {
                    println!("[T006-WM-FAIL] protocolo Wayland rc={}", e);
                    needs_redraw = true;
                }
            }
        }
        // [HITO2] Estado por slot: ventana 11+slot por cliente simultaneo.
        let mut slot_frames = [false; 4];
        if let Some(server) = wayland.as_ref() {
            for slot in 0..4usize {
                let wi = IDX_WL0 + slot;
                slot_frames[slot] = server.slot_has_frame(slot);
                if slot_frames[slot] {
                    if let Some((cw, ch)) = server.slot_size(slot) {
                        let target_w = (cw + 4).max(160).min(fb.width.saturating_sub(wins[wi].x));
                        let target_h = (ch + 32).max(120).min(fb.height.saturating_sub(wins[wi].y));
                        if wins[wi].width != target_w || wins[wi].height != target_h {
                            wins[wi].width = target_w;
                            wins[wi].height = target_h;
                            // Maximizada o en mosaico, orig_* guarda el tamaño flotante al que volver.
                            if !wins[wi].maximizada && !tiling_mode {
                                wins[wi].orig_width = target_w;
                                wins[wi].orig_height = target_h;
                            }
                            println!("[WM-SLOT] slot={} ventana={} x={} y={} w={} h={}", slot, wins[wi].id, wins[wi].x, wins[wi].y, target_w, target_h);
                            needs_redraw = true;
                        }
                    }
                    if let Some(t) = server.slot_title(slot) {
                        if wins[wi].dynamic_title.as_deref() != Some(t) {
                            wins[wi].dynamic_title = Some(alloc::string::String::from(t));
                            needs_redraw = true;
                        }
                    }
                }
                if slot_frames[slot] != slot_had_frame[slot] {
                    slot_had_frame[slot] = slot_frames[slot];
                    wins[wi].visible = slot_frames[slot];
                    if slot_frames[slot] {
                        ventanas::abrir(&mut wins, wi, &mut z_counter);
                        slot_pass_pending[slot] = true;
                        // Always announce the geometry when a slot maps its
                        // first frame: a surface whose size equals the slot's
                        // default (254x282) would otherwise never be reported
                        // (the size-change branch above stays silent) and the
                        // test harness could not see the window at all.
                        println!("[WM-SLOT] slot={} ventana={} x={} y={} w={} h={}", slot, wins[wi].id, wins[wi].x, wins[wi].y, wins[wi].width, wins[wi].height);
                    }
                    needs_redraw = true;
                }
            }
        }
        let _wayland_frame_now = slot_frames.iter().any(|f| *f);
        let _ = wayland_had_frame; let _ = wayland_pass_pending;
        let focused_slot = (0..4usize).find(|&slot| wins[IDX_WL0 + slot].active && wins[IDX_WL0 + slot].visible && wins[IDX_WL0 + slot].workspace == current_workspace);
        let wayland_focused = focused_slot.is_some();
        if let Some(server) = wayland.as_mut() {
            for slot in 0..4usize {
                let activo = focused_slot == Some(slot);
                if let Err(e) = server.set_slot_focus(slot, activo) {
                    println!("[T006-WM-FAIL] foco Wayland rc={}", e);
                }
            }
        }

        // [T-111 L2] Lo que escriben bash y nano: al emulador (y se repinta). No cuenta como
        // actividad del usuario: la sesión se cierra igual por inactividad.
        if let Some(s) = sesiones.terminal.as_mut() {
            let viva = s.viva;
            if s.leer() { needs_redraw = true; }
            if viva && !s.viva { s.aviso("bash ha terminado. Pulsa Intro para abrir otro."); }
        }
        if let Some(s) = sesiones.editor.as_mut() {
            if s.leer() { needs_redraw = true; }
            if !s.viva {
                // Al salir nano (Ctrl+X) se cierra su ventana.
                s.terminar();
                sesiones.editor = None;
                ventanas::cerrar_ventana(&mut wins, IDX_EDITOR);
                needs_redraw = true;
            }
        }
        if let Some(s) = sesiones.recuperacion.as_mut() {
            let viva = s.viva;
            if s.leer() { needs_redraw = true; }
            // La ventana se queda abierta: el resultado de la instalación sigue a la vista.
            if viva && !s.viva { s.aviso("La recuperacion ha terminado. Pulsa Intro para abrir la consola."); }
        }
        // La rejilla sigue al tamaño de la ventana (maximizar, mosaico): TIOCSWINSZ y SIGWINCH.
        for (idx, s) in [(IDX_TERMINAL, sesiones.terminal.as_mut()), (IDX_EDITOR, sesiones.editor.as_mut()),
                         (IDX_RECUPERACION, sesiones.recuperacion.as_mut())] {
            if let Some(s) = s {
                let (f, c) = rejilla(&wins[idx]);
                if (f, c) != (s.vt.filas, s.vt.cols) { s.redimensionar(f, c); needs_redraw = true; }
            }
        }

        // 1. Teclado. Atajos del escritorio (con cualquier ventana delante, también la Terminal):
        //    F5-F8 escritorio 1-4, F9 mosaico, F11 siguiente ventana, F12 salir al shell. Con la
        //    Terminal o el Editor delante, todas las demás teclas (Tab, q, Esc, flechas, Ctrl+…)
        //    son de bash o nano. Varias teclas por vuelta mientras vayan a una sesión.
        let mut salir = false;
        for _ in 0..32 {
            let Some(cod) = poll_tecla() else { break };
            user_active = true;
            teclas_recibidas += 1;
            let mut cambiar_esc = None;
            match cod {
                c if c == teclas::F1 + 11 => { salir = true; break; } // F12
                c if c == teclas::F1 + 10 => { // F11
                    if ventanas::tab(&mut wins, current_workspace, &mut z_counter).is_some() { needs_redraw = true; }
                    break;
                }
                c if c == teclas::F1 + 8 => { // F9
                    tiling_mode = !tiling_mode;
                    if tiling_mode { ventanas::entrar_mosaico(&mut wins, current_workspace, fb.width, fb.height); }
                    else { ventanas::salir_mosaico(&mut wins); }
                    needs_redraw = true;
                    break;
                }
                c if c >= teclas::F1 + 4 && c <= teclas::F1 + 7 => cambiar_esc = Some((c - teclas::F1 - 3) as usize),
                _ => {}
            }
            if let Some(n) = cambiar_esc {
                current_workspace = n;
                ventanas::cambiar_escritorio(&mut wins, current_workspace);
                if tiling_mode { apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height); }
                println!("[WM-ESCRITORIO] {}", n);
                needs_redraw = true;
                break;
            }
            let delante = |i: usize| wins[i].active && wins[i].visible && wins[i].workspace == current_workspace;
            if delante(IDX_TERMINAL) {
                teclas_a_terminal += 1;
                match sesiones.terminal.as_mut() {
                    Some(s) if s.viva => s.tecla(cod),
                    _ => if cod == 0x0A || cod == 0x0D { sesiones.abrir_terminal(&wins[IDX_TERMINAL]); needs_redraw = true; },
                }
                continue;
            }
            if delante(IDX_EDITOR) {
                if let Some(s) = sesiones.editor.as_mut() { if s.viva { s.tecla(cod); } }
                continue;
            }
            if delante(IDX_RECUPERACION) {
                match sesiones.recuperacion.as_mut() {
                    Some(s) if s.viva => s.tecla(cod),
                    _ => if cod == 0x0A || cod == 0x0D { sesiones.abrir_recuperacion(&wins[IDX_RECUPERACION], false); needs_redraw = true; },
                }
                continue;
            }
            if cod >= 0x100 { teclas_sin_destino += 1; break; }
            let ch = cod as u8 as char;
            if ch == '\t' {
                // Tab, fuera de la Terminal y el Editor, es del WM: deja el foco Wayland y sale con q.
                // La ventana enfocada sube encima: el teclado va a una ventana que se ve.
                if ventanas::tab(&mut wins, current_workspace, &mut z_counter).is_some() {
                    needs_redraw = true;
                }
            } else if wayland_focused {
                if let Some(server) = wayland.as_mut() {
                    match server.slot_key_char(focused_slot.unwrap_or(0), ch) {
                        Ok(true) => needs_redraw = true,
                        Ok(false) => {}
                        Err(e) => println!("[T006-WM-FAIL] tecla Wayland rc={}", e),
                    }
                }
            } else {
                if ch == 'q' || ch == 'Q' || ch == '\x1B' {
                    salir = true;
                    break;
                }
                // Teclado hacia Portix-Store (ventana 9) cuando esta visible y activa
                if delante(IDX_STORE) {
                    if ch == 'u' { store.update(); needs_redraw = true; }
                    else if let Some(d) = ch.to_digit(10) { if d >= 1 { store.toggle((d - 1) as usize); needs_redraw = true; } }
                } else {
                    teclas_sin_destino += 1;
                }
            }
            break;
        }
        if salir { break; }

        // 2. Process Mouse input
        if let Some(mouse) = get_mouse() {
            let (mx, my) = ventanas::limitar_puntero(mouse.x, mouse.y, fb.width, fb.height);
            let lbtn = mouse.buttons & 0x01 != 0;
            let lclick = lbtn && !prev_lbtn;
            let mut wayland_consumed = false;
            let mut consumed_slot: Option<usize> = None;
            if mx != prev_mx || my != prev_my || lbtn != prev_lbtn {
                for slot in 0..4usize {
                    let wi = IDX_WL0 + slot;
                    if !wins[wi].visible || wins[wi].workspace != current_workspace { continue; }
                    let x0 = wins[wi].x + 2;
                    let y0 = wins[wi].y + 30;
                if let Some(server) = wayland.as_mut() {
                    match server.slot_pointer_input(slot, mx as i32, my as i32, x0 as i32, y0 as i32, lbtn, true) {
                        Ok(consumed) => {
                            if consumed {
                                if !wayland_consumed { consumed_slot = Some(slot); }
                                wayland_consumed = true;
                            }
                        }
                        Err(e) => println!("[T006-WM-FAIL] puntero Wayland rc={}", e),
                    }
                }
                // SIN break: el evento debe llegar a TODOS los slots para que
                // cada cliente actualice su estado de puntero (enter/leave).
                // Cortar en el primer consumidor dejaba al cliente anterior
                // con pointer_inside=true para siempre y sus clics futuros se
                // descartaban por la region/estado obsoleto.
                }
            }
            if wayland_consumed && lclick {
                let wi = IDX_WL0 + consumed_slot.unwrap_or(0);
                ventanas::clic_ventana(&mut wins, wi, &mut z_counter);
                needs_redraw = true;
            }
            // Z-order: sólo la ventana visible más alta bajo el puntero recibe el clic.
            // [T-111 L3] Ni la barra de tareas ni el menú abierto pasan el clic a la ventana de debajo.
            let para_ventanas = ventanas::clic_para_ventanas(mx, my, fb.height, start_menu_open, fb.height.saturating_sub(46));
            let top_hit = if lclick && !wayland_consumed && para_ventanas { top_window_at(&wins, current_workspace, mx, my) } else { None };
            if lclick {
                let mut det = [0u32; 20];
                let mut n = 0usize;
                for w in wins.iter() {
                    if (11..=14).contains(&w.id) && w.visible && n + 4 <= det.len() {
                        det[n] = w.id as u32; det[n+1] = w.x as u32;
                        det[n+2] = w.y as u32; det[n+3] = (w.width as u32) << 16 | w.height as u32;
                        n += 4;
                    }
                }
                println!("[WM-CLICK] x={} y={} ws={} consumido={} top={:?} slots={:x?}",
                         mx, my, current_workspace, wayland_consumed, top_hit, &det[..n]);
            }
            // Boton derecho: informa la posicion real del puntero (sin accion en el escritorio).
            let rbtn = mouse.buttons & 0x02 != 0;
            if rbtn && !prev_rbtn { println!("[WM-POINTER] x={} y={}", mx, my); }
            prev_rbtn = rbtn;

            if mx != prev_mx || my != prev_my || lbtn {
                user_active = true;
            }

            // A. Check Taskbar & Start Menu Clicks
            let bar_h = 42;
            let bar_y = fb.height - bar_h - 4;
            let bar_x = 8;
            let bar_w = fb.width - 16;
            if lclick && !wayland_consumed && my >= bar_y {
                // Click on Start Button
                if mx >= bar_x + 8 && mx <= bar_x + 118 {
                    start_menu_open = !start_menu_open;
                    println!("[WM-MENU] {}", if start_menu_open { "abierto" } else { "cerrado" });
                    needs_redraw = true;
                } else if mx >= bar_x + bar_w - 48 && mx < bar_x + bar_w - 8 {
                    // Click on OFF / Exit button
                    break;
                } else if mx >= bar_x + 124 && mx < bar_x + 124 + 4 * 26 {
                    // Click on Workspace buttons [1] [2] [3] [4]
                    let target_ws = 1 + (mx - (bar_x + 124)) / 26;
                    if target_ws >= 1 && target_ws <= 4 {
                        current_workspace = target_ws;
                        ventanas::cambiar_escritorio(&mut wins, current_workspace);
                        if tiling_mode {
                            apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height);
                        }
                        needs_redraw = true;
                    }
                } else if mx >= bar_x + 124 + 4 * 26 + 4 && mx < bar_x + 124 + 4 * 26 + 52 {
                    // Click on TILE / FLOAT toggle button
                    tiling_mode = !tiling_mode;
                    if tiling_mode {
                        ventanas::entrar_mosaico(&mut wins, current_workspace, fb.width, fb.height);
                    } else {
                        ventanas::salir_mosaico(&mut wins);
                    }
                    needs_redraw = true;
                } else {
                    // Pestañas: la misma lista que se dibuja (no hay clics detrás del reloj).
                    if let Some(i) = ventanas::pestana_en(&wins, current_workspace, bar_x, bar_w, mx) {
                        ventanas::clic_barra_tareas(&mut wins, i, &mut z_counter);
                        if tiling_mode {
                            apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height);
                        }
                        needs_redraw = true;
                    }
                }
            }

            // B. Check Start Menu Item Clicks
            if lclick && !wayland_consumed && start_menu_open {
                // Mismo orden que draw_start_menu (ventanas::clic_menu).
                match ventanas::clic_menu(mx, my, fb.height, MENU_APPS.len(), bar_y) {
                    ventanas::ClicMenu::Abrir(fila) => {
                        let t_idx = MENU_APPS[fila].2;
                        if t_idx == IDX_EDITOR || t_idx == IDX_RECUPERACION { wins[t_idx].workspace = current_workspace; }
                        current_workspace = wins[t_idx].workspace;
                        ventanas::abrir(&mut wins, t_idx, &mut z_counter);
                        if t_idx == IDX_TERMINAL { sesiones.abrir_terminal(&wins[IDX_TERMINAL]); }
                        if t_idx == IDX_EDITOR { sesiones.abrir_editor(&wins[IDX_EDITOR], None); }
                        if t_idx == IDX_RECUPERACION {
                            sesiones.abrir_recuperacion(&wins[IDX_RECUPERACION], MENU_APPS[fila].0 == MENU_INSTALAR);
                        }
                        println!("[WM-MENU] {}", MENU_APPS[fila].0);
                        if tiling_mode {
                            apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height);
                        }
                        start_menu_open = false;
                        needs_redraw = true;
                    }
                    ventanas::ClicMenu::Salir => break,
                    ventanas::ClicMenu::Cerrar => {
                        start_menu_open = false;
                        needs_redraw = true;
                    }
                    ventanas::ClicMenu::Nada => {}
                }
            }

            // C. Check Desktop Icon Clicks
            if lclick && !wayland_consumed && !start_menu_open && mx >= 16 && mx <= 92 && my >= 32 && my < 32 + 6 * 68 {
                let icon_idx = (my - 32) / 68;
                if icon_idx == 5 && doom_pid > 0 {
                    println!("[WM-DOOM] ya en marcha pid={}", doom_pid);
                } else if icon_idx == 5 {
                    // [T-226] DOOM: cliente Wayland en una ranura libre, o cómo instalarlo.
                    match doom_iwad().filter(|_| doom_falta_gl().is_none()) {
                        Some(iwad) => {
                            doom_preparar_config();
                            let args = doom_argumentos(iwad);
                            let lanzado = match wayland.as_ref() {
                                Some(server) => server.launch_exec_env(DOOM_BIN, &args, entorno_de(DOOM_BIN)),
                                None => Err(-1),
                            };
                            match lanzado {
                                Ok(pid) => {
                                    doom_pid = pid;
                                    println!("[WM-DOOM] lanzado pid={} iwad={}", pid,
                                             core::str::from_utf8(iwad).unwrap_or("?"));
                                }
                                Err(e) => {
                                    println!("[WM-DOOM] no se pudo lanzar rc={}", e);
                                    if let Some(s) = sesiones.terminal.as_mut() { s.aviso("DOOM: no se pudo lanzar (ver la consola)."); }
                                }
                            }
                        }
                        None => {
                            let falta = if doom_iwad().is_none() { DOOM_BIN } else { doom_falta_gl().unwrap_or(b"?") };
                            println!("[WM-DOOM] no instalado: falta {} (motor, IWAD de Freedoom o GL); {} && {}",
                                     core::str::from_utf8(falta).unwrap_or("?"), DOOM_INSTALAR, DOOM_INSTALAR_GL);
                            current_workspace = wins[IDX_TERMINAL].workspace;
                            ventanas::abrir(&mut wins, IDX_TERMINAL, &mut z_counter);
                            sesiones.abrir_terminal(&wins[IDX_TERMINAL]);
                            if let Some(s) = sesiones.terminal.as_mut() {
                                s.aviso(&alloc::format!("DOOM no esta instalado. Con red: {} && {}", DOOM_INSTALAR, DOOM_INSTALAR_GL));
                            }
                        }
                    }
                    needs_redraw = true;
                }
                let target_win = match icon_idx {
                    0 => Some(IDX_TERMINAL),
                    1 => Some(IDX_ARCHIVOS),
                    2 => Some(2), // Calculadora
                    3 => Some(IDX_VISOR),
                    4 => Some(0), // Monitor
                    _ => None,
                };
                if let Some(t_idx) = target_win {
                    current_workspace = wins[t_idx].workspace;
                    ventanas::abrir(&mut wins, t_idx, &mut z_counter);
                    if t_idx == IDX_TERMINAL { sesiones.abrir_terminal(&wins[IDX_TERMINAL]); }
                    if tiling_mode {
                        apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height);
                    }
                    needs_redraw = true;
                }
            }

            // D. Window Dragging & Client Area Interaction
            let mut clicked_win_idx = None;
            let mut need_tiling_recalc = false;
            // Cerrar, minimizar y maximizar se aplican tras el bucle: cambian el foco de todas.
            let mut accion: Option<(usize, Accion)> = None;
            let mut abrir_en_editor: Option<alloc::string::String> = None;

            for (w_idx, win) in wins.iter_mut().enumerate() {
                if !win.visible || win.workspace != current_workspace { continue; }
                let lclick = lclick && top_hit == Some(w_idx);

                if lclick {
                    println!("[WM-DBG] clic w_idx={} id={} close={} px={} py={} win=({},{}) top_hit={:?}",
                             w_idx, win.id, win.en_cerrar(mx, my), mx, my, win.x, win.y, top_hit);
                    if win.en_cerrar(mx, my) {
                        if (11..=14).contains(&win.id) {
                            if let Some(server) = wayland.as_mut() {
                                match server.request_close_slot(win.id - 11) {
                                    Ok(sent) => println!("[WM-DBG] request_close_slot({}) -> {}", win.id - 11, sent),
                                    Err(e) => println!("[WM-DBG] request_close_slot({}) rc={}", win.id - 11, e),
                                }
                            }
                        }
                        // Marcador estable que las sondas usan como veredicto
                        // del cierre por la boton X de la barra de titulo.
                        println!("[WM-CLOSE] slot={} visible=false", win.id.saturating_sub(11));
                        accion = Some((w_idx, Accion::Cerrar));
                        needs_redraw = true;
                        continue;
                    } else if win.en_minimizar(mx, my) {
                        println!("[WM-MIN] ventana={}", win.id);
                        accion = Some((w_idx, Accion::Minimizar));
                        needs_redraw = true;
                        continue;
                    } else if win.en_maximizar(mx, my) {
                        accion = Some((w_idx, Accion::Maximizar));
                        needs_redraw = true;
                        continue;
                    } else if win.en_barra(mx, my) {
                        // Doble clic en la barra: maximizar o restaurar (como el botón verde).
                        // En una ventana Wayland se pide el tamaño al cliente (xdg_toplevel.configure).
                        let ahora = mono_ms();
                        if ahora.saturating_sub(last_title_click_ms) < 600 && last_title_click_win == win.id {
                            last_title_click_ms = 0;
                            accion = Some((w_idx, Accion::Maximizar));
                            needs_redraw = true;
                            continue;
                        }
                        last_title_click_ms = ahora;
                        last_title_click_win = win.id;
                        if !tiling_mode {
                            win.empezar_arrastre(mx, my);
                        }
                        clicked_win_idx = Some(w_idx);
                        needs_redraw = true;
                        continue;
                    } else if win.en_cliente(mx, my) {
                        clicked_win_idx = Some(w_idx);

                        // ── Interaction with Window 1: Monitor Tabs & Refresh ──
                        if win.id == 1 {
                            // Check tab clicks
                            let tabs_y = win.y + 32;
                            if my >= tabs_y && my < tabs_y + 22 {
                                for i in 0..4 {
                                    let bx = win.x + 12 + i * 86;
                                    if mx >= bx && mx < bx + 80 {
                                        win.tab_idx = i;
                                        win.refrescar();
                                        needs_redraw = true;
                                        break;
                                    }
                                }
                                // Check refresh button
                                let r_btn_x = win.x + win.width - 100;
                                if mx >= r_btn_x && mx < r_btn_x + 88 {
                                    win.metric_refresh_cnt += 1;
                                    win.refrescar();
                                    needs_redraw = true;
                                }
                            }
                        }

                        // ── Interaction with Window 3: Calculator Buttons ──────
                        if win.id == 3 {
                            let lcd_x = win.x + 20;
                            let lcd_y = win.y + 36;
                            let lcd_w = win.width - 40;
                            let start_y = lcd_y + 46;
                            let btn_w = (lcd_w - 24) / 4;
                            let btn_h = 30;

                            let grid = [
                                ["7", "8", "9", "/"],
                                ["4", "5", "6", "*"],
                                ["1", "2", "3", "-"],
                                ["C", "0", "=", "+"],
                            ];

                            for (row_idx, row) in grid.iter().enumerate() {
                                for (col_idx, &label) in row.iter().enumerate() {
                                    let bx = lcd_x + col_idx * (btn_w + 8);
                                    let by = start_y + row_idx * (btn_h + 8);
                                    if mx >= bx && mx < bx + btn_w && my >= by && my < by + btn_h {
                                        calc.click_btn(label);
                                        needs_redraw = true;
                                    }
                                }
                            }
                        }

                        // ── Ventana 5: Archivos (Subir y entrar en directorios) ──
                        if win.id == 5 {
                            let btn_x = win.x + win.width - 90;
                            if mx >= btn_x && mx < btn_x + 76 && my >= win.y + 38 && my < win.y + 58 {
                                let r = win.ruta.trim_end_matches('/');
                                let padre = match r.rfind('/') { Some(0) | None => "/", Some(k) => &r[..k] };
                                win.ruta = alloc::string::String::from(padre);
                                win.refrescar();
                                needs_redraw = true;
                            } else if my >= win.y + 64 {
                                let fila = (my - win.y - 64) / 18;
                                match win.entradas.get(fila).cloned() {
                                    Some((nombre, true)) => {
                                        let base = win.ruta.trim_end_matches('/');
                                        win.ruta = alloc::format!("{}/{}", base, nombre);
                                        win.refrescar();
                                        needs_redraw = true;
                                    }
                                    // [T-111 L2] Un fichero se abre con nano en el Editor de texto.
                                    Some((nombre, false)) => {
                                        let base = win.ruta.trim_end_matches('/');
                                        abrir_en_editor = Some(alloc::format!("{}/{}", base, nombre));
                                    }
                                    None => {}
                                }
                            }
                        }

                        // ── Interaccion con la ventana 9: Portix-Store (acciones reales via /bin/pkg) ──
                        if win.id == 9 && mx >= win.x && my >= win.y {
                            match store.hit(mx - win.x, my - win.y, win.width) {
                                Some(StoreHit::Update) => { store.update(); needs_redraw = true; }
                                Some(StoreHit::Row(i)) => { store.toggle(i); needs_redraw = true; }
                                None => {}
                            }
                        }
                    }
                } else if lbtn && win.dragging && !tiling_mode {
                    // Umbral de arrastre (ventanas::UMBRAL_ARRASTRE): un clic quieto en la barra
                    // no mueve la ventana (la calibración del puntero PS/2 del siguiente clic la
                    // arrastraba y los clics de la sonda perdían su objetivo).
                    if win.arrastrar(mx, my, fb.width, fb.height) {
                        needs_redraw = true;
                    }
                } else if !lbtn && win.soltar() {
                    needs_redraw = true;
                }
            }

            if let Some(ruta) = abrir_en_editor {
                wins[IDX_EDITOR].workspace = current_workspace;
                ventanas::abrir(&mut wins, IDX_EDITOR, &mut z_counter);
                println!("[WM-EDITOR] abrir {}", ruta);
                sesiones.abrir_editor(&wins[IDX_EDITOR], Some(&ruta));
                needs_redraw = true;
            }

            if let Some((w_idx, a)) = accion {
                match a {
                    Accion::Cerrar => {
                        // Cerrar la Terminal o el Editor cierra su programa (SIGHUP), como en Linux.
                        if w_idx == IDX_TERMINAL { if let Some(mut t) = sesiones.terminal.take() { t.terminar(); } }
                        if w_idx == IDX_EDITOR { if let Some(mut t) = sesiones.editor.take() { t.terminar(); } }
                        if w_idx == IDX_RECUPERACION { if let Some(mut t) = sesiones.recuperacion.take() { t.terminar(); } }
                        if w_idx == IDX_AYUDA { marcar_ayuda_vista(); }
                        ventanas::cerrar_ventana(&mut wins, w_idx);
                        need_tiling_recalc = true;
                    }
                    Accion::Minimizar => {
                        ventanas::minimizar_ventana(&mut wins, w_idx);
                        need_tiling_recalc = true;
                    }
                    Accion::Maximizar => {
                        ventanas::clic_ventana(&mut wins, w_idx, &mut z_counter);
                        if tiling_mode {
                            // En mosaico las posiciones las pone el mosaico: no se maximiza.
                            println!("[WM-RESIZE] ventana={} en mosaico: sin cambios", wins[w_idx].id);
                        } else {
                            wins[w_idx].alternar_maximizar(fb.width, fb.height);
                            pedir_tamano_al_cliente(&wins[w_idx], wayland.as_mut());
                        }
                    }
                }
            }

            if need_tiling_recalc && tiling_mode {
                apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height);
            }

            // Bring clicked window to active/front
            if let Some(w_idx) = clicked_win_idx {
                ventanas::clic_ventana(&mut wins, w_idx, &mut z_counter);
                needs_redraw = true;
            }

            // Portix-Store: recoger (sin bloquear) el /bin/pkg en curso.
            if store.poll() { needs_redraw = true; }
            if store.busy { user_active = true; }
            // [T-111 L3] Con la recuperación abierta el escritorio no se cierra por inactividad: el
            // cierre mandaría SIGHUP a `recuperacion` a mitad de una instalación (como la Store con pkg).
            if sesiones.recuperacion.as_ref().map(|s| s.viva).unwrap_or(false) { user_active = true; }

            // [2.2.0 etapa 2] Fuera la «auto-interaccion demostrativa»: cada vez
            // que el raton se quedaba quieto tecleaba `uptime`, pulsaba 7*6 en la
            // calculadora y forzaba la pestaña Memoria, pisando lo que el usuario
            // habia elegido. Sin entrada sólo cuenta el tiempo para la salida por
            // inactividad (la suite cierra así la sesion de una pasada).
            if !user_active {
                idle_ticks += 1;
                // Los clientes interactivos permanecen abiertos también mientras
                // cargan, antes de aceptar su conexión; simple-shm conserva el
                // cierre por inactividad usado por la regresión de una pasada.
                if !es_sesion && idle_ticks >= 60 && !((launch_terminal || launch_gtk4 || launch_exec) && wayland_child > 0) && doom_pid <= 0 &&
                        mono_ms().wrapping_sub(last_input_ms) >= IDLE_EXIT_MS {
                    break;
                }
            } else {
                idle_ticks = 0;
                last_input_ms = mono_ms();
            }

            // Repaint Desktop if anything changed or mouse moved
            if needs_redraw || mx != prev_mx || my != prev_my {
                draw_wallpaper(&fb);
                draw_desktop_icons(&fb);
                for i in z_order(&wins) {
                    let win = &wins[i];
                    if win.workspace == current_workspace {
                        win.draw(&fb, &calc, &sesiones, &store);
                        if (11..=14).contains(&win.id) && win.visible {
                            let slot = win.id - 11;
                            if let Some(server) = wayland.as_ref() {
                                if server.composite_slot_at(slot, &fb, win.x + 2, win.y + 30) && slot_pass_pending[slot] {
                                    println!("[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm slot={}", slot);
                                    slot_pass_pending[slot] = false;
                                }
                            }
                        }
                    }
                }
                draw_start_menu(&fb, start_menu_open);
                draw_taskbar(&fb, &wins, start_menu_open, current_workspace, tiling_mode);
                draw_cursor(&fb, mx, my);
                prev_mx = mx;
                prev_my = my;
            }

            prev_lbtn = lbtn;
        }

        // [T-112] La sesión que lanza init se queda encendida todo el rato: si la vuelta no
        // trajo nada (ni entrada ni nada que pintar) duerme 5 ms en vez de ceder y volver a
        // girar. Con solo `yield_now` el escritorio ocupaba una CPU entera y un proceso
        // despertado en esa CPU esperaba al tick (TEST 4937: 998 ms en vez de 15).
        if es_sesion && !user_active && !needs_redraw {
            idle_pause();
        } else {
            yield_now();
        }
    }

    if let Some(server) = wayland.as_ref() {
        println!("[T006-INPUT] teclas_enviadas={} botones_enviados={}", server.keys_sent(), server.buttons_sent());
    }
    {
        let foco = wins.iter().find(|w| w.active).map(|w| w.id).unwrap_or(0);
        let pendiente = sesiones.terminal.as_ref().map(|s| s.pendiente.as_str()).unwrap_or("");
        println!("[WM-ENTRADA] teclas={} a_terminal={} sin_destino={} foco={} linea_pendiente='{}'",
                 teclas_recibidas, teclas_a_terminal, teclas_sin_destino, foco, pendiente);
    }
    if wayland_child > 0 {
        let status = wayland::stop_child(wayland_child);
        println!("[T006-WM-CLIENT] finalizado status={}", status);
    }
    if doom_pid > 0 {
        let status = wayland::stop_child(doom_pid);
        println!("[WM-DOOM] detenido al cerrar la sesion status={}", status);
    }
    // [T-111 L2] bash y nano reciben SIGHUP y se recogen: no quedan procesos sueltos.
    if let Some(mut s) = sesiones.editor.take() { s.terminar(); }
    if let Some(mut s) = sesiones.recuperacion.take() { s.terminar(); }
    if let Some(mut s) = sesiones.terminal.take() { s.terminar(); }
    if let Some(server) = wayland.as_mut() { server.shutdown(); }
    println!("[PORTIX-WM] Sesion grafica finalizada con exito.");
    0
}
