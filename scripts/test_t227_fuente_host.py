#!/usr/bin/env python3
"""T-227: pruebas en el anfitrión del lector TrueType y el rasterizador de `portix-wm`.

Compila `userland/bin/portix-wm/src/truetype.rs` (el mismo fichero que usa el WM) con un arnés
de `#[test]` y la fuente que va en la imagen (`assets/DejaVuSansMono-Latin1.ttf`). Comprueba la
tabla de caracteres (ASCII, Latin-1 y un carácter que no está), los glifos compuestos (la «á» es
la «a» más el acento, más alta que la «a»), el espacio y el avance fijo de una fuente monoespaciada.
Después compara cada glifo con FreeType (Pillow), la referencia, pintada a 16 veces el tamaño para quitar el *hinting*:
la tinta total tiene que coincidir (un 6 %; da menos del 4 %) y la caja, con lo que permite
el muestreo, a 13 y a 20 píxeles.
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_anfitrion  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
MODULE = ROOT / "userland/bin/portix-wm/src/truetype.rs"
FONT = ROOT / "userland/bin/portix-wm/assets/DejaVuSansMono-Latin1.ttf"
# Los caracteres que se comparan con FreeType: letras, cifras, signos y los de español.
SAMPLE = "aAgjmMW0@#%&?{}áéíóúüñÑÁÉ¿¡çÇ€"
SIZES = (13, 20)

HARNESS = r'''
extern crate alloc;
#[path = "MODULE"]
mod truetype;
use truetype::Font;

static DATA: &[u8] = include_bytes!("FONT");

fn font() -> Font<'static> { Font::parse(DATA).expect("la fuente se lee") }

fn ink(ch: char, px: f32) -> u32 { font().rasterize(ch, px).coverage.iter().map(|&c| c as u32).sum() }

#[test]
fn reads_the_tables() {
    let f = font();
    assert_eq!(f.units_per_em, 2048);
    assert!(f.ascent > 0 && f.descent < 0);
    for ch in ['a', 'Z', '0', '~', 'á', 'ñ', 'Ñ', '¿', '¡', 'ü', '€'] {
        assert_ne!(f.glyph_index(ch), 0, "falta {ch}");
    }
    assert_eq!(f.glyph_index('\u{4E00}'), 0);
    assert_eq!(f.glyph_index('\u{1F600}'), 0);
    assert!(Font::parse(&DATA[..100]).is_none());
}

#[test]
fn monospaced_advance() {
    let f = font();
    let a = f.advance(f.glyph_index('a'));
    for ch in ['i', 'W', 'ñ', 'á', ' ', '@'] { assert_eq!(f.advance(f.glyph_index(ch)), a, "{ch}"); }
    assert_eq!(f.rasterize('m', 13.3).advance, 8);
}

#[test]
fn space_is_empty() {
    let g = font().rasterize(' ', 16.0);
    assert_eq!(g.coverage.len(), 0);
    assert!(g.advance > 0);
}

#[test]
fn composite_accent_sits_above() {
    let f = font();
    let (a, aa) = (f.rasterize('a', 20.0), f.rasterize('á', 20.0));
    assert!(aa.top > a.top + 2, "á.top={} a.top={}", aa.top, a.top);
    assert!(ink('á', 20.0) > ink('a', 20.0));
    let (n, nn) = (f.rasterize('N', 20.0), f.rasterize('Ñ', 20.0));
    assert!(nn.top > n.top && nn.height > n.height);
}

#[test]
fn coverage_is_smooth_and_solid() {
    // Un trazo vertical grueso tiene píxeles llenos, y los bordes, valores intermedios (suavizado).
    let g = font().rasterize('l', 20.0);
    assert!(g.coverage.iter().any(|&c| c == 255));
    assert!(g.coverage.iter().any(|&c| c > 20 && c < 235));
    // Coberturas fuera de rango darían basura: el glifo «o» es cerrado y su interior queda vacío.
    let o = font().rasterize('o', 20.0);
    let mid = (o.height / 2) * o.width + o.width / 2;
    assert!(o.coverage[mid] < 40, "centro de la o = {}", o.coverage[mid]);
}

#[test]
fn dump() {
    // Para la comparación con FreeType: CHARS y SIZES llegan por el entorno.
    let chars = std::env::var("T227_CHARS").unwrap_or_default();
    let sizes = std::env::var("T227_SIZES").unwrap_or_default();
    for px in sizes.split(',').filter(|s| !s.is_empty()) {
        let px: f32 = px.parse().unwrap();
        for ch in chars.chars() {
            let g = font().rasterize(ch, px);
            let total: u32 = g.coverage.iter().map(|&c| c as u32).sum();
            // Filas y columnas con algo más que el borde suavizado (cobertura > 12 %).
            let rows: Vec<usize> = (0..g.height).filter(|y| g.coverage[y * g.width..(y + 1) * g.width].iter().any(|&c| c > 32)).collect();
            let cols: Vec<usize> = (0..g.width).filter(|x| (0..g.height).any(|y| g.coverage[y * g.width + x] > 32)).collect();
            println!("GLYPH {} {} {} {} {}", px, ch as u32, total, rows.len(), cols.len());
        }
    }
}
'''


# FreeType se pinta a 16 veces el tamaño y se reduce: Pillow no deja quitar el *hinting*, que a
# 13 px engorda los trazos y aplasta los acentos; a 208 px mueve un trazo de 20 px medio píxel como mucho (2,5 %). Así la referencia es la
# cobertura exacta del contorno, que es lo que calcula truetype.rs.
ZOOM = 16


def freetype_glyph(ch: str, px: int) -> tuple[float, float, float]:
    """Tinta total, filas y columnas con tinta del glifo según FreeType, a `px` píxeles."""
    from PIL import ImageFont
    mask = ImageFont.truetype(str(FONT), size=px * ZOOM).getmask(ch, mode="L")
    w, h = mask.size
    data = bytes(mask)
    rows = sum(1 for y in range(h) if any(data[y * w:(y + 1) * w]))
    cols = sum(1 for x in range(w) if any(data[y * w + x] for y in range(h)))
    return sum(data) / ZOOM ** 2, rows / ZOOM, cols / ZOOM


class Truetype(unittest.TestCase):
    def run_harness(self, *args: str) -> str:
        source = HARNESS.replace("MODULE", str(MODULE)).replace("FONT", str(FONT))
        return rust_anfitrion.correr(self, "t227_fuente", fuente=source, args=args)

    def test_reader_and_raster(self):
        out = self.run_harness("--test-threads=1")
        self.assertIn("6 passed; 0 failed", out)

    def test_matches_freetype(self):
        try:
            import PIL  # noqa: F401
        except ImportError:
            if rust_anfitrion.EN_CI:
                self.fail("la CI no tiene Pillow: la comparación con FreeType no corre")
            self.skipTest("sin Pillow")
        import os
        os.environ["T227_CHARS"] = SAMPLE
        os.environ["T227_SIZES"] = ",".join(str(s) for s in SIZES)
        try:
            out = self.run_harness("dump", "--exact", "--nocapture")
        finally:
            del os.environ["T227_CHARS"], os.environ["T227_SIZES"]
        glyphs = [line.split()[1:] for line in out.splitlines() if line.startswith("GLYPH ")]
        self.assertEqual(len(glyphs), len(SAMPLE) * len(SIZES))
        for px, code, total, rows, cols in glyphs:
            ch, px = chr(int(code)), int(float(px))
            ref_total, ref_rows, ref_cols = freetype_glyph(ch, px)
            with self.subTest(ch=ch, px=px):
                self.assertLess(abs(int(total) - ref_total) / ref_total, 0.06,
                                f"tinta {total} frente a {ref_total:.0f} de FreeType")
                # Un trazo que mide 12,2 px puede tocar 14 filas si sus dos extremos caen a medias en
                # un píxel: cada pieza suma hasta casi 2, y el acento es otra pieza. Menos no puede dar.
                self.assertTrue(-1 <= int(rows) - ref_rows <= 3, f"filas {rows} frente a {ref_rows:.1f}")
                self.assertTrue(-1 <= int(cols) - ref_cols <= 2, f"columnas {cols} frente a {ref_cols:.1f}")


if __name__ == "__main__":
    unittest.main()
