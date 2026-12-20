#!/usr/bin/env python3
"""T-229: pruebas en el anfitrión de las distribuciones de teclado `es` y `latam`.

Compila `kernel/src/drivers/input/keymap.rs` y `keyboard.rs` (los mismos ficheros que usa el
núcleo) con un arnés de `#[test]` que les da scancodes del conjunto 1, como la IRQ1. Cubre las
tablas (ñ, ¿, ¡, AltGr), las teclas muertas (á, ü, ^ solo, ´ y luego una letra que no se compone),
Ctrl+letra igual en las tres distribuciones (Ctrl+Alt+T abre bash), el UTF-8 que llega a Ring 3 y
el nodo /proc/sys/portix/teclado.
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_anfitrion  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
INPUT = ROOT / "kernel/src/drivers/input"

TESTS = r'''
use input::keyboard::{Key, KeyboardState};
use input::keymap::{self, Layout};
use std::sync::Mutex;

// La distribución activa es global: las pruebas que la cambian no corren a la vez.
static ACTIVE: Mutex<()> = Mutex::new(());

const SHIFT: u8 = 0x2A;

/// Teclea: cada scancode se pulsa y se suelta; `ALTGR` y `SHIFT` quedan pulsados hasta el
/// siguiente scancode normal. Devuelve los caracteres, como `next_ring3_key`.
fn type_keys(layout: Layout, codes: &[u8]) -> Vec<u8> {
    keymap::set_active(layout);
    let mut kbd = KeyboardState::new();
    let mut out = Vec::new();
    let mut held: Vec<&[u8]> = Vec::new();
    let mut feed = |kbd: &mut KeyboardState, b: u8, out: &mut Vec<u8>| {
        if let Some(Key::Char(c)) = kbd.feed_byte(b) { out.push(c); }
        while let Some(Key::Char(c)) = kbd.take_pending() { out.push(c); }
    };
    for &sc in codes {
        match sc {
            SHIFT => { feed(&mut kbd, SHIFT, &mut out); held.push(&[0xAA]); }
            ALTGR => { feed(&mut kbd, 0xE0, &mut out); feed(&mut kbd, 0x38, &mut out); held.push(&[0xE0, 0xB8]); }
            _ => {
                feed(&mut kbd, sc, &mut out);
                feed(&mut kbd, sc | 0x80, &mut out);
                for r in held.drain(..) { for &b in r { feed(&mut kbd, b, &mut out); } }
            }
        }
    }
    out
}

const ALTGR: u8 = 0xFE; // marcador del arnés (no es un scancode)

fn text(v: &[u8]) -> String { v.iter().map(|&c| c as char).collect() }

#[test]
fn us_unchanged() {
    let _g = ACTIVE.lock().unwrap();
    assert_eq!(text(&type_keys(Layout::Us, &[0x23, 0x18, 0x26, 0x1E, 0x27, 0x28, 0x1A])), "hola;'[");
    assert_eq!(text(&type_keys(Layout::Us, &[SHIFT, 0x02, SHIFT, 0x03, SHIFT, 0x35])), "!@?");
}

#[test]
fn spanish_plain_keys() {
    let _g = ACTIVE.lock().unwrap();
    // n ñ Ñ ¡ ¿ ' ? ç
    assert_eq!(text(&type_keys(Layout::Es, &[0x31, 0x27, SHIFT, 0x27, 0x0D, SHIFT, 0x0D, 0x0C, SHIFT, 0x0C, 0x2B])),
               "nñÑ¡¿'?ç");
    // AltGr: @ # [ ] { } \ ; Mayúsculas: " / ( ) = ; -
    assert_eq!(text(&type_keys(Layout::Es, &[ALTGR, 0x03, ALTGR, 0x04, ALTGR, 0x1A, ALTGR, 0x1B, ALTGR, 0x28,
                                           ALTGR, 0x2B, ALTGR, 0x29])), "@#[]{}\\");
    assert_eq!(text(&type_keys(Layout::Es, &[SHIFT, 0x03, SHIFT, 0x08, SHIFT, 0x09, SHIFT, 0x0A, SHIFT, 0x0B, 0x35])),
               "\"/()=-");
}

#[test]
fn spanish_dead_keys() {
    let _g = ACTIVE.lock().unwrap();
    // ´a ´e ´i ´o ´u, ´A con Mayúsculas, ¨u, `a, ^e
    assert_eq!(text(&type_keys(Layout::Es, &[0x28, 0x1E, 0x28, 0x12, 0x28, 0x17, 0x28, 0x18, 0x28, 0x16])), "áéíóú");
    assert_eq!(text(&type_keys(Layout::Es, &[0x28, SHIFT, 0x1E, SHIFT, 0x28, 0x16, 0x1A, 0x1E, SHIFT, 0x1A, 0x12])),
               "Áüàê");
    // La muerta sola: con espacio, dos veces, o delante de una letra que no se compone.
    assert_eq!(text(&type_keys(Layout::Es, &[0x28, 0x39])), "´");
    assert_eq!(text(&type_keys(Layout::Es, &[SHIFT, 0x1A, 0x39])), "^");
    assert_eq!(text(&type_keys(Layout::Es, &[0x28, 0x28])), "´", "dos veces: una sola");
    assert_eq!(text(&type_keys(Layout::Es, &[0x28, 0x2D])), "´x", "la letra no se pierde");
    assert_eq!(text(&type_keys(Layout::Es, &[0x28, 0x1A, 0x1E])), "´à", "otra muerta: sale la primera");
    // Intro en medio olvida el acento.
    assert_eq!(text(&type_keys(Layout::Es, &[0x28, 0x1C, 0x1E])), "a");
}

#[test]
fn latin_american() {
    let _g = ACTIVE.lock().unwrap();
    // ñ ¿ ¡ { [ } ] | °, AltGr+Q = @
    assert_eq!(text(&type_keys(Layout::Latam, &[0x27, 0x0D, SHIFT, 0x0D, 0x28, SHIFT, 0x28, 0x2B, SHIFT, 0x2B,
                                              0x29, SHIFT, 0x29, ALTGR, 0x10])), "ñ¿¡{[}]|°@");
    // ´ en la tecla de [ ; ¨ con Mayúsculas; ^ con AltGr+{
    assert_eq!(text(&type_keys(Layout::Latam, &[0x1A, 0x12, SHIFT, 0x1A, 0x16, ALTGR, 0x28, 0x18, 0x1A, 0x39])),
               "éüô´");
}

#[test]
fn control_same_in_all() {
    let _g = ACTIVE.lock().unwrap();
    for layout in [Layout::Us, Layout::Es, Layout::Latam] {
        keymap::set_active(layout);
        let mut kbd = KeyboardState::new();
        let mut out = Vec::new();
        for b in [0x1D, 0x38, 0x14, 0x94, 0x2E, 0xAE, 0xB8, 0x9D] {
            if let Some(Key::Char(c)) = kbd.feed_byte(b) { out.push(c); }
        }
        assert_eq!(out, vec![0x14, 0x03], "Ctrl+Alt+T y Ctrl+C con {}", layout.name());
    }
}

#[test]
fn caps_lock_and_latin1_letters() {
    let _g = ACTIVE.lock().unwrap();
    keymap::set_active(Layout::Es);
    let mut kbd = KeyboardState::new();
    let mut out = Vec::new();
    for b in [0x3A, 0xBA, 0x27, 0xA7, 0x1E, 0x9E, 0x2A, 0x27, 0xA7, 0xAA, 0x02, 0x82] {
        if let Some(Key::Char(c)) = kbd.feed_byte(b) { out.push(c); }
    }
    assert_eq!(text(&out), "ÑAñ1", "Bloq Mayús cambia la ñ, no los números");
}

#[test]
fn utf8_for_ring3() {
    assert_eq!(keymap::utf8(b'a'), ([b'a', 0], 1));
    for c in ["ñ", "Á", "¿", "¡", "ü", "´", "ª"] {
        let ch = c.chars().next().unwrap() as u32;
        let (b, n) = keymap::utf8(ch as u8);
        assert_eq!(&b[..n], c.as_bytes());
    }
}

#[test]
fn proc_node() {
    let _g = ACTIVE.lock().unwrap();
    assert_eq!(keymap::proc_write(b"latam\n"), 6);
    assert_eq!(keymap::active(), Layout::Latam);
    assert_eq!(keymap::proc_write(b"fr"), -22);
    assert_eq!(keymap::active(), Layout::Latam, "un nombre malo no la cambia");
    assert_eq!(keymap::proc_write(b"es"), 2);
    assert!(keymap::proc_text().starts_with("es"), "{}", keymap::proc_text());
    assert_eq!(keymap::proc_write(b"us"), 2);
}
'''

RUST_TESTS = ["us_unchanged", "spanish_plain_keys", "spanish_dead_keys", "latin_american",
                "control_same_in_all", "caps_lock_and_latin1_letters", "utf8_for_ring3", "proc_node"]


def harness() -> str:
    def path(f: str) -> str:
        return str((INPUT / f).resolve()).replace("\\", "/")
    return ('#![allow(dead_code)]\nmod input {\n'
            f'    #[path = "{path("keymap.rs")}"]\n    pub mod keymap;\n'
            f'    #[path = "{path("keyboard.rs")}"]\n    pub mod keyboard;\n}}\n' + TESTS)


class KeyboardLayouts(unittest.TestCase):
    def test_every_test_is_listed(self):
        import re
        self.assertEqual(sorted(re.findall(r"#\[test\]\nfn (\w+)", TESTS)), sorted(RUST_TESTS))

    def test_es_and_latam_layouts(self):
        output = rust_anfitrion.correr(self, "t229_teclado_host", harness())
        self.assertIn(f"test result: ok. {len(RUST_TESTS)} passed", output)


if __name__ == "__main__":
    unittest.main()
