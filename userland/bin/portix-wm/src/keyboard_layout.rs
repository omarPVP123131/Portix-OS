//! [T-229] La distribución del teclado en la barra: un botón (US, ES o LA) a la izquierda del
//! reloj. Cada clic pasa a la siguiente (us → es → latam → us), la escribe en
//! `/proc/sys/portix/keyboard` y la guarda en `/etc/portix/keyboard`, que `init` aplica al
//! arrancar (`init --keyboard` hace solo ese paso).

use core::sync::atomic::{AtomicUsize, Ordering};

use portix_rt::fs::{File, O_CREAT, O_RDONLY, O_TRUNC, O_WRONLY};
use portix_rt::{println, Framebuffer};

use super::font;

pub(super) const NODE: &str = "/proc/sys/portix/keyboard";
pub(super) const SAVED: &str = "/etc/portix/keyboard";

/// Nombres que entiende el núcleo, en el orden en que rota el botón, y su etiqueta.
const LAYOUTS: [(&str, &str); 3] = [("us", "US"), ("es", "ES"), ("latam", "LA")];

/// El botón: de `bar_x + bar_w - BUTTON_RIGHT` y `BUTTON_W` de ancho, a la altura de TILE.
pub(super) const BUTTON_RIGHT: usize = 172;
pub(super) const BUTTON_W: usize = 40;

/// Índice en `LAYOUTS` de la distribución que se pinta (se lee del núcleo al arrancar).
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

/// Índice de un nombre (con o sin salto de línea), o `None` si no es una distribución.
pub(super) fn index_of(text: &[u8]) -> Option<usize> {
    let name = core::str::from_utf8(text).ok()?.trim();
    LAYOUTS.iter().position(|(n, _)| *n == name)
}

pub(super) fn next(index: usize) -> usize {
    (index + 1) % LAYOUTS.len()
}

pub(super) fn label(index: usize) -> &'static str {
    LAYOUTS[index % LAYOUTS.len()].1
}

pub(super) fn hit(mx: usize, bar_x: usize, bar_w: usize) -> bool {
    let x = bar_x + bar_w - BUTTON_RIGHT;
    mx >= x && mx < x + BUTTON_W
}

/// Lee la distribución que tiene el núcleo.
pub(super) fn load() {
    let mut buf = [0u8; 16];
    let n = File::open(NODE, O_RDONLY).and_then(|f| f.read(&mut buf)).unwrap_or(0);
    ACTIVE.store(index_of(&buf[..n]).unwrap_or(0), Ordering::Relaxed);
}

/// Clic en el botón: siguiente distribución, al núcleo y guardada para el próximo arranque.
pub(super) fn cycle() {
    let index = next(ACTIVE.load(Ordering::Relaxed));
    let name = LAYOUTS[index].0;
    let applied = File::open(NODE, O_WRONLY).and_then(|f| f.write(name.as_bytes())).is_ok();
    if applied {
        ACTIVE.store(index, Ordering::Relaxed);
    }
    let _ = portix_rt::fs::mkdir("/etc/portix", 0o755);
    let saved = File::open(SAVED, O_WRONLY | O_CREAT | O_TRUNC)
        .and_then(|f| f.write(alloc::format!("{}\n", name).as_bytes()))
        .is_ok();
    println!("[WM-KEYBOARD] distribucion={} aplicada={} guardada={}", name,
             if applied { "si" } else { "no" }, if saved { "si" } else { "no" });
}

pub(super) fn draw(fb: &Framebuffer, bar_x: usize, bar_y: usize, bar_w: usize) {
    let x = bar_x + bar_w - BUTTON_RIGHT;
    fb.fill_rect(x, bar_y + 6, BUTTON_W, 30, 0x1e293b);
    fb.draw_rect(x, bar_y + 6, BUTTON_W, 30, 0x334155);
    font::draw_str(fb, x + 12, bar_y + 16, label(ACTIVE.load(Ordering::Relaxed)), 0xf8fafc);
}
