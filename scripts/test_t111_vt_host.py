#!/usr/bin/env python3
"""T-111 L2: pruebas en el anfitrión del emulador de terminal de portix-wm.

Compila `kernel/src/ui/vt.rs` (el mismo fichero que usan la Terminal del gestor y, desde T-112, la
consola del núcleo) con
un arnés de `#[test]`. Cubre lo que piden bash (readline) y nano (ncurses) con
TERM=xterm-256color: texto y saltos, autoajuste, cursor y borrado, región de desplazamiento,
pantalla alterna, colores SGR, informes de cursor, teclas (flechas con y sin DECCKM, Intro,
Retroceso, F1-F12), cambio de tamaño y la cuenta de líneas que la Terminal repite por la serie.
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_anfitrion  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]
VT = RAIZ / "kernel/src/ui/vt.rs"

PRUEBAS = r'''
fn texto(vt: &Vt, y: usize) -> String { String::from_utf8(vt.texto_fila(y)).unwrap() }
fn lineas(vt: &mut Vt) -> Vec<String> { vt.tomar_lineas().into_iter().map(|l| String::from_utf8(l).unwrap()).collect() }

#[test]
fn texto_y_saltos_de_linea() {
    let mut vt = Vt::nuevo(5, 20);
    vt.alimentar(b"hola\r\nmundo");
    assert_eq!(texto(&vt, 0), "hola");
    assert_eq!(texto(&vt, 1), "mundo");
    assert_eq!((vt.x, vt.y), (5, 1));
    // LF sin CR baja sin volver a la columna 0 (ONLCR es del pty, no del terminal).
    vt.alimentar(b"\nX");
    assert_eq!(&texto(&vt, 2), "     X");
    assert_eq!(lineas(&mut vt), vec!["hola", "mundo"], "cada LF cierra la línea de la fila del cursor");
}

#[test]
fn retroceso_tabulador_y_desplazamiento() {
    let mut vt = Vt::nuevo(3, 20);
    vt.alimentar(b"abc\x08\x08X\tY");
    assert_eq!(texto(&vt, 0), "aXc     Y");
    vt.alimentar(b"\r\n1\r\n2\r\n3");
    assert_eq!((texto(&vt, 0), texto(&vt, 1), texto(&vt, 2)), ("1".into(), "2".into(), "3".into()),
               "al llegar abajo la pantalla sube una fila");
}

#[test]
fn autoajuste_y_linea_partida_entera() {
    let mut vt = Vt::nuevo(4, 10);
    vt.alimentar(b"Portix 0123456789 x86_64\r\n");
    assert_eq!(texto(&vt, 0), "Portix 012");
    assert_eq!(texto(&vt, 1), "3456789 x8");
    assert_eq!(texto(&vt, 2), "6_64");
    assert_eq!(lineas(&mut vt), vec!["Portix 0123456789 x86_64"], "la serie ve la línea entera, no su último trozo");
    // Llenar la fila justo: el salto que sigue no deja una fila vacía de más.
    let mut vt = Vt::nuevo(4, 4);
    vt.alimentar(b"abcd\r\nef");
    assert_eq!((texto(&vt, 0), texto(&vt, 1)), ("abcd".into(), "ef".into()));
    // Con ?7l no hay autoajuste: se sobrescribe la última columna.
    let mut vt = Vt::nuevo(2, 4);
    vt.alimentar(b"\x1b[?7labcdef");
    assert_eq!((texto(&vt, 0), texto(&vt, 1)), ("abcf".into(), "".into()));
}

#[test]
fn cursor_y_borrado() {
    let mut vt = Vt::nuevo(5, 10);
    vt.alimentar(b"0123456789\r\nabcdefghij\r\nABCDEFGHIJ");
    vt.alimentar(b"\x1b[2;4H\x1b[K");
    assert_eq!(texto(&vt, 1), "abc", "CSI H es 1-based (fila;columna) y CSI K borra hasta el final");
    vt.alimentar(b"\x1b[1;5H\x1b[1K");
    assert_eq!(texto(&vt, 0), "     56789", "CSI 1K borra hasta el cursor incluido");
    vt.alimentar(b"\x1b[3;3H\x1b[2P");
    assert_eq!(texto(&vt, 2), "ABEFGHIJ", "CSI P borra celdas y arrastra el resto");
    vt.alimentar(b"\x1b[2@");
    assert_eq!(texto(&vt, 2), "AB  EFGHIJ", "CSI @ inserta en blanco");
    vt.alimentar(b"\x1b[5G*\x1b[2C+\x1b[3D-");
    assert_eq!(texto(&vt, 2), "AB  *-G+IJ");
    vt.alimentar(b"\x1b[2J");
    assert!((0..5).all(|y| texto(&vt, y).is_empty()), "CSI 2J limpia la pantalla");
    vt.alimentar(b"\x1b[99;99Hz");
    assert_eq!((vt.x, vt.y), (9, 4), "el cursor no sale de la rejilla");
}

#[test]
fn region_de_desplazamiento() {
    // nano fija la región entre la cabecera y la barra de ayuda.
    let mut vt = Vt::nuevo(5, 6);
    vt.alimentar(b"cab\r\nl1\r\nl2\r\nl3\r\npie");
    vt.alimentar(b"\x1b[2;4r\x1b[4;1H\n");
    assert_eq!((0..5).map(|y| texto(&vt, y)).collect::<Vec<_>>(), vec!["cab", "l2", "l3", "", "pie"],
               "LF en el borde de la región sube solo la región");
    vt.alimentar(b"\x1b[2;1H\x1bM");
    assert_eq!((0..5).map(|y| texto(&vt, y)).collect::<Vec<_>>(), vec!["cab", "", "l2", "l3", "pie"],
               "ESC M en el borde de arriba la baja");
    vt.alimentar(b"\x1b[r");
    vt.alimentar(b"\x1b[5;1H\n");
    assert_eq!(texto(&vt, 0), "", "sin región vuelve a subir la pantalla entera");
}

#[test]
fn pantalla_alterna() {
    let mut vt = Vt::nuevo(4, 10);
    vt.alimentar(b"$ nano\r\n");
    lineas(&mut vt);
    vt.alimentar(b"\x1b[?1049h");
    assert!(vt.en_alterna());
    assert!((0..4).all(|y| texto(&vt, y).is_empty()), "la alterna empieza en blanco");
    vt.alimentar(b"\x1b[1;1HGNU nano\r\nhola\r\n");
    assert!(lineas(&mut vt).is_empty(), "lo que pinta nano no es salida de bash: no va a la serie");
    vt.alimentar(b"\x1b[?1049l");
    assert!(!vt.en_alterna());
    assert_eq!((texto(&vt, 0), vt.y), ("$ nano".into(), 1), "al salir vuelven la pantalla y el cursor de antes");
}

#[test]
fn colores_sgr() {
    let mut vt = Vt::nuevo(2, 10);
    vt.alimentar(b"\x1b[31ma\x1b[1mb\x1b[0;7mc\x1b[27;38;5;196;48;2;1;2;3md\x1b[0me");
    assert_eq!(vt.celda(0, 0).fg, PALETA16[1]);
    assert_eq!(vt.celda(1, 0).fg, PALETA16[9], "negrita sobre un color básico da el brillante");
    assert_eq!((vt.celda(2, 0).fg, vt.celda(2, 0).bg), (BG_DEF, FG_DEF), "inverso intercambia");
    assert_eq!((vt.celda(3, 0).fg, vt.celda(3, 0).bg), (color256(196), 0x010203));
    assert_eq!(color256(196), 0xff0000);
    assert_eq!((vt.celda(4, 0).fg, vt.celda(4, 0).bg), (FG_DEF, BG_DEF));
}

#[test]
fn informes_y_secuencias_ignoradas() {
    let mut vt = Vt::nuevo(5, 10);
    vt.alimentar(b"\x1b[3;4H\x1b[6n\x1b[5n\x1b[c");
    assert_eq!(vt.tomar_respuesta(), b"\x1b[3;4R\x1b[0n\x1b[?62;22c".to_vec());
    assert!(vt.tomar_respuesta().is_empty());
    let mut vt = Vt::nuevo(2, 10);
    vt.alimentar(b"\x1b]0;root@portix: ~\x07a\x1b]2;t\x1b\\b\x1b(0q\x1b(Bq");
    assert_eq!(texto(&vt, 0), "ab-q", "OSC (título) no pinta; líneas DEC se ven como ASCII");
    vt.alimentar("\r\x1b[Kñ€!→\u{1F600}".as_bytes());
    // [T-227] Cada carácter UTF-8 ocupa una celda con su byte de Windows-1252; el que no cabe, '?'.
    assert_eq!(vt.texto_fila(0), vec![0xF1, 0x80, b'!', b'?', b'?'], "un carácter UTF-8 ocupa una celda");
    assert_eq!((vt::cp1252_char(0xF1), vt::cp1252_char(0x80), vt::cp1252_char(0x93), vt::cp1252_char(0x81)), ('ñ', '€', '“', '?'));
    assert_eq!((vt::cp1252_byte(0xE1), vt::cp1252_byte(0x2014), vt::cp1252_byte(0x2190), vt::cp1252_byte(0)), (Some(0xE1), Some(0x97), None, None));
}

#[test]
fn teclas_como_xterm() {
    let t = |c: u32, app: bool| { let mut v = Vec::new(); tecla(c, app, &mut v); v };
    assert_eq!(t(teclas::ARRIBA, false), b"\x1b[A");
    assert_eq!(t(teclas::ARRIBA, true), b"\x1bOA", "con DECCKM (?1h) las flechas van con SS3");
    assert_eq!(t(teclas::IZQUIERDA, false), b"\x1b[D");
    assert_eq!(t(teclas::SUPRIMIR, false), b"\x1b[3~");
    assert_eq!(t(teclas::AVPAG, true), b"\x1b[6~");
    assert_eq!(t(teclas::F1, false), b"\x1bOP");
    assert_eq!(t(teclas::F12, false), b"\x1b[24~");
    assert_eq!(t(b'\n' as u32, false), b"\r", "Intro manda CR, como un terminal");
    assert_eq!(t(0x08, false), b"\x7f", "Retroceso manda DEL (VERASE)");
    assert_eq!(t(b'q' as u32, false), b"q");
    assert_eq!(t(0x0f, false), b"\x0f", "Ctrl+O llega tal cual a nano");
    assert_eq!(t(0xF1, false), "ñ".as_bytes(), "[T-229] Latin-1 (ñ) en UTF-8");
    let mut vt = Vt::nuevo(2, 4);
    vt.alimentar(b"\x1b[?1h");
    assert!(vt.cursor_aplicacion);
    vt.alimentar(b"\x1bc");
    assert!(!vt.cursor_aplicacion, "RIS lo apaga");
}

#[test]
fn cambio_de_tamano() {
    let mut vt = Vt::nuevo(4, 10);
    vt.alimentar(b"a\r\nb\r\nc\r\n$ ");
    vt.redimensionar(2, 5);
    assert_eq!((vt.filas, vt.cols), (2, 5));
    assert_eq!((texto(&vt, 0), texto(&vt, 1)), ("c".into(), "$".into()), "se pierden las filas de arriba, no el prompt");
    assert_eq!((vt.x, vt.y), (2, 1));
    vt.redimensionar(6, 12);
    assert_eq!(texto(&vt, 0), "c");
    assert_eq!(vt.celdas.len(), 6 * 12);
    vt.alimentar(b"\x1b[6;12Hz");
    assert_eq!(vt.celda(11, 5).ch, b'z', "la rejilla nueva se usa entera");
    let mut vt = Vt::nuevo(3, 4);
    vt.alimentar(b"\x1b[?1049h");
    vt.redimensionar(5, 8);
    vt.alimentar(b"\x1b[?1049l");
    assert_eq!(vt.celdas.len(), 5 * 8, "la pantalla normal guardada también cambia de tamaño");
}
'''

PRUEBAS_RUST = ["texto_y_saltos_de_linea", "retroceso_tabulador_y_desplazamiento", "autoajuste_y_linea_partida_entera",
                "cursor_y_borrado", "region_de_desplazamiento", "pantalla_alterna", "colores_sgr",
                "informes_y_secuencias_ignoradas", "teclas_como_xterm", "cambio_de_tamano"]


def arnes() -> str:
    ruta = str(VT.resolve()).replace("\\", "/")
    return f'#![allow(dead_code)]\nextern crate alloc;\n#[path = "{ruta}"]\nmod vt;\nuse vt::*;\n' + PRUEBAS


class EmuladorDeTerminal(unittest.TestCase):
    def test_cada_prueba_esta_en_la_lista(self):
        import re
        self.assertEqual(sorted(re.findall(r"#\[test\]\nfn (\w+)", PRUEBAS)), sorted(PRUEBAS_RUST))

    def test_vt_de_portix_wm(self):
        salida = rust_anfitrion.correr(self, "t111_vt_host", arnes())
        self.assertIn(f"test result: ok. {len(PRUEBAS_RUST)} passed", salida)


if __name__ == "__main__":
    unittest.main()
