//! DOOM de Debian (T-226): binario, IWAD, configuración inicial y argumentos del icono.
//!
//! Separado de `main.rs` sin cambios en el código (T-268).

use super::*;

// ── [T-226] DOOM de Debian (RFC-0016) ─────────────────────────────────────────
// No viene en la imagen: se instala dentro de Portix con `pkg deb-add chocolate-doom freedoom`
// (decisión del usuario). El icono lo lanza como cliente Wayland si está; si no, dice cómo.
pub(super) const DOOM_BIN: &[u8] = b"/usr/games/chocolate-doom";
/// Freedoom: fase 1 (episodios, como el DOOM original) y, si no está, la fase 2.
const DOOM_WADS: [&[u8]; 2] = [
    b"/usr/share/games/doom/freedoom1.wad",
    b"/usr/share/games/doom/freedoom2.wad",
];
pub(super) const DOOM_INSTALAR: &str = "pkg deb-add chocolate-doom freedoom";
/// SDL2 por Wayland no tiene framebuffer por software: incluso su renderer «software» sube la
/// imagen con una textura de GL (EGL de Mesa, llvmpipe, como el EGL/GLES2 que mide T-109).
/// chocolate-doom no depende de esas bibliotecas; sin ellas, `SDL_RecreateWindow` destruye la
/// ventana, no carga GL y la vuelve a destruir: #PF en `Wayland_DestroyWindow` (CR2=0x80,
/// run 49623144315). Se exigen antes de lanzar y se instalan con la segunda orden.
pub(super) const DOOM_INSTALAR_GL: &str = "pkg deb-add libegl1 libgles2 libopengl0";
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
pub(super) fn entorno_de(ruta: &[u8]) -> &'static [&'static [u8]] {
    if ruta == DOOM_BIN { &DOOM_ENTORNO } else { &[] }
}

/// `true` si `ruta` existe con permiso `modo` (`access(2)`: 0 = existe, 1 = ejecutable).
pub(super) fn existe(ruta: &[u8], modo: i32) -> bool {
    let mut c = [0u8; 96];
    if ruta.len() >= c.len() { return false; }
    c[..ruta.len()].copy_from_slice(ruta);
    portix_rt::syscall::sys_access(c.as_ptr(), modo) == 0
}

/// IWAD de Freedoom instalado, o `None` si falta el motor o los datos.
pub(super) fn doom_iwad() -> Option<&'static [u8]> {
    if !existe(DOOM_BIN, 1) { return None; }
    DOOM_WADS.iter().copied().find(|w| existe(w, 0))
}

/// Primera biblioteca de GL que falta para DOOM, o `None` si están todas.
pub(super) fn doom_falta_gl() -> Option<&'static [u8]> {
    DOOM_LIBS_GL.iter().copied().find(|l| !existe(l, 0))
}

/// Configuración inicial de chocolate-doom en `$HOME` (`HOME=/root`, lo pone `launch_exec`):
/// sin la pantalla ENDOOM al salir, que abre una segunda ventana de texto y espera una tecla.
/// Solo si no existe: lo que el usuario cambie dentro del juego se respeta (chocolate-doom
/// reescribe el fichero completo al salir).
const DOOM_CFG_DIRS: [&str; 3] = ["/root/.local", "/root/.local/share", "/root/.local/share/chocolate-doom"];
const DOOM_CFG: &str = "/root/.local/share/chocolate-doom/chocolate-doom.cfg";

pub(super) fn doom_preparar_config() {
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
pub(super) fn doom_argumentos(iwad: &'static [u8]) -> [&'static [u8]; 9] {
    [DOOM_BIN, b"-iwad", iwad, b"-window", b"-geometry", b"640x480", b"-nosound", b"-nogui", b"-nograbmouse"]
}
