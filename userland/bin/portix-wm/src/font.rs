//! [T-227] Texto de portix-wm con una fuente TrueType suavizada: DejaVu Sans Mono (licencia en
//! `assets/LICENSE-DejaVu.txt`), recortada a ASCII, Latin-1 y unos pocos signos (comillas, rayas,
//! €, flechas). Sustituye a la fuente de 8×8 píxeles, que solo tenía ASCII: «recuperación» se
//! pintaba «recuperacion» y la ñ que llegaba del teclado (T-229) se veía como «n».
//!
//! Los glifos se rasterizan una vez al arrancar (`init`, con `truetype.rs`) y se guardan: pintar
//! un carácter es mezclar su cobertura con lo que ya hay en el framebuffer. La fuente es
//! monoespaciada, así que todas las letras ocupan una celda de `cell_w()` píxeles y la rejilla de
//! la Terminal sigue siendo una rejilla.
//!
//! `draw_str(x, y)` conserva lo que significaba con la fuente vieja: `y` es el borde de arriba de
//! una línea de 8 px. La línea base queda en `y + baseline` para que las mayúsculas ocupen el
//! mismo sitio; los acentos de las mayúsculas y los rabos (g, j, p) sobresalen un poco.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicPtr, Ordering};

use crate::truetype::{Font, GlyphBitmap};

static FONT_DATA: &[u8] = include_bytes!("../assets/DejaVuSansMono-Latin1.ttf");

/// Caracteres de fuera de Latin-1 que tiene la fuente recortada.
const EXTRA_CHARS: [char; 13] = ['–', '—', '‘', '’', '“', '”', '•', '…', '€', '←', '↑', '→', '↓'];

/// Tamaño del texto para una resolución.
#[derive(Clone, Copy)]
struct Size {
    /// Píxeles por em. 13,3 px son 10 puntos a 96 ppp, el tamaño normal de un terminal.
    px: f32,
    /// Ancho de la celda: `init` pone el avance de la fuente a ese tamaño, redondeado.
    cell_w: usize,
    /// Distancia del `y` de `draw_str` a la línea base.
    baseline: usize,
}

const SIZE_NORMAL: Size = Size { px: 13.3, cell_w: 8, baseline: 8 };
/// 1920x1080 y mayores: 11 puntos a 96 ppp (celda de 9 px).
const SIZE_LARGE: Size = Size { px: 14.7, cell_w: 9, baseline: 8 };

/// Glifos ya rasterizados: Latin-1 por su código y los de `EXTRA_CHARS` aparte.
struct Glyphs {
    size: Size,
    latin1: Vec<GlyphBitmap>,
    extra: Vec<GlyphBitmap>,
    /// Cobertura corregida: el suavizado lineal deja los trazos finos grises sobre fondo oscuro.
    contrast: [u8; 256],
}

static GLYPHS: AtomicPtr<Glyphs> = AtomicPtr::new(core::ptr::null_mut());

/// Rasteriza los glifos al tamaño de la pantalla. Se llama una vez, antes de pintar nada.
pub fn init(width: usize, height: usize) -> bool {
    let Some(font) = Font::parse(FONT_DATA) else {
        portix_rt::println!("[PORTIX-WM] [T-227] la fuente DejaVu Sans Mono no se puede leer");
        return false;
    };
    let mut size = if width >= 1600 && height >= 900 { SIZE_LARGE } else { SIZE_NORMAL };
    let latin1: Vec<GlyphBitmap> = (0u32..256).map(|c| font.rasterize(char::from_u32(c).unwrap_or(' '), size.px)).collect();
    // La celda es el avance de la fuente (monoespaciada: el de la «M» vale para todas).
    size.cell_w = latin1[b'M' as usize].advance.max(1) as usize;
    let line = (font.ascent as i32 - font.descent as i32) as f32 * size.px / font.units_per_em as f32;
    let extra = EXTRA_CHARS.iter().map(|&c| font.rasterize(c, size.px)).collect();
    let mut contrast = [0u8; 256];
    for (a, out) in contrast.iter_mut().enumerate() {
        // Media entre la cobertura y su raíz (≈ gamma 1/1,4), sin coma flotante de `std`.
        let root = isqrt(a as u32 * 255);
        *out = ((a as u32 + root) / 2).min(255) as u8;
    }
    let glyphs = Box::new(Glyphs { size, latin1, extra, contrast });
    GLYPHS.store(Box::into_raw(glyphs), Ordering::Release);
    portix_rt::println!("[PORTIX-WM] [T-227] fuente DejaVu Sans Mono a {} px: celda de {} px, línea de {} px, pantalla {}x{}",
                        size.px, size.cell_w, line as u32, width, height);
    true
}

fn glyphs() -> Option<&'static Glyphs> {
    let p = GLYPHS.load(Ordering::Acquire);
    // SAFETY: `init` guarda un `Box` filtrado que nunca se libera ni se cambia después; el
    // puntero o es nulo o apunta a esos glifos para toda la vida del proceso.
    unsafe { p.as_ref() }
}

fn isqrt(n: u32) -> u32 {
    let mut r = 0u32;
    while (r + 1) * (r + 1) <= n { r += 1; }
    r
}

/// Ancho de una letra (todas miden lo mismo).
pub fn cell_w() -> usize { glyphs().map_or(8, |g| g.size.cell_w) }

/// Ancho en píxeles de un texto de una línea.
pub fn text_width(text: &str) -> usize { text.chars().count() * cell_w() }

/// Pinta un carácter con su `y` en el borde de arriba de la línea.
pub fn draw_char(fb: &portix_rt::Framebuffer, x: usize, y: usize, c: char, fg: u32) {
    let Some(g) = glyphs() else { return };
    let code = c as u32;
    let glyph = if code < 256 {
        &g.latin1[code as usize]
    } else if let Some(i) = EXTRA_CHARS.iter().position(|&e| e == c) {
        &g.extra[i]
    } else {
        &g.latin1[b'?' as usize]
    };
    let ox = x as i32 + glyph.left;
    let oy = (y + g.size.baseline) as i32 - glyph.top;
    for row in 0..glyph.height {
        let py = oy + row as i32;
        if py < 0 { continue; }
        for col in 0..glyph.width {
            let a = glyph.coverage[row * glyph.width + col];
            if a == 0 { continue; }
            let px = ox + col as i32;
            if px < 0 { continue; }
            let (px, py) = (px as usize, py as usize);
            let a = g.contrast[a as usize];
            if a == 255 {
                fb.put_pixel(px, py, fg);
            } else {
                fb.put_pixel(px, py, portix_rt::gfx::alpha_blend(fg, fb.get_pixel(px, py), a));
            }
        }
    }
}

/// Pinta una línea de texto; cada carácter ocupa una celda.
pub fn draw_str(fb: &portix_rt::Framebuffer, x: usize, y: usize, text: &str, fg: u32) {
    let w = cell_w();
    let mut cur_x = x;
    for c in text.chars() {
        if c == '\n' { continue; }
        if c != ' ' { draw_char(fb, cur_x, y, c, fg); }
        cur_x += w;
    }
}
