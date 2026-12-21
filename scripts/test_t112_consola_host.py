#!/usr/bin/env python3
"""T-112 L1: pruebas en el anfitrión de la consola de texto del núcleo.

Compila `kernel/src/ui/vt.rs` (el intérprete VT de la consola, el mismo que usa la Terminal de
portix-wm) y `kernel/src/ui/vt_screen.rs` (qué celdas pintar y el paso entre gráficos y texto)
con un arnés de `#[test]`. Son las cuatro pruebas que T-105 L6 borró porque solo eran un título
(TICKETS.md, T-112) y que aquí comprueban de verdad:

  * 3181  Paso limpio de la consola gráfica a la de texto.
  * 4021  Colores SGR 30-37 y 40-47.
  * 4023  Posición del cursor `CSI fila;col H` y movimientos relativos.
  * 4024  Borrado de pantalla `CSI 2J` y de línea `CSI K`.

Y el repintado por diferencias del que depende que la consola no frene la salida de los programas.
`test_consola`, en el núcleo, repite lo esencial sobre la consola que está en la pantalla.
"""
from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_anfitrion  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]
VT = RAIZ / "kernel/src/ui/vt.rs"
PANTALLA = RAIZ / "kernel/src/ui/vt_screen.rs"

PRUEBAS = r'''
fn text(vt: &Vt, y: usize) -> String { String::from_utf8(vt.row_text(y)).unwrap() }

// ── 4021 · Colores SGR 30-37 y 40-47 ─────────────────────────────────────────

#[test]
fn t4021_colores_sgr_30_37_y_40_47() {
    let mut vt = Vt::new(4, 40);
    for n in 0..8u8 {
        vt.feed(format!("\x1b[3{}m\x1b[4{}m{}", n, 7 - n, (b'A' + n) as char).as_bytes());
    }
    for n in 0..8usize {
        let c = vt.cell(n, 0);
        assert_eq!(c.ch, b'A' + n as u8);
        assert_eq!(c.fg, PALETTE16[n], "SGR 3{} es el color {} de la paleta", n, n);
        assert_eq!(c.bg, PALETTE16[7 - n], "SGR 4{} es el fondo {} de la paleta", 7 - n, 7 - n);
    }
    // 39 y 49 vuelven a los de siempre por separado; 0 los dos.
    vt.feed(b"\x1b[31;42m\x1b[39mx\x1b[49my\x1b[33;44m\x1b[0mz");
    assert_eq!((vt.cell(8, 0).fg, vt.cell(8, 0).bg), (FG_DEF, PALETTE16[2]));
    assert_eq!((vt.cell(9, 0).fg, vt.cell(9, 0).bg), (FG_DEF, BG_DEF));
    assert_eq!((vt.cell(10, 0).fg, vt.cell(10, 0).bg), (FG_DEF, BG_DEF));
    // La negrita aclara los 8 colores normales; el inverso cambia texto y fondo.
    vt.feed(b"\r\n\x1b[1;34mN\x1b[0m\x1b[7;32;40mI");
    assert_eq!(vt.cell(0, 1).fg, PALETTE16[4 + 8]);
    assert_eq!((vt.cell(1, 1).fg, vt.cell(1, 1).bg), (PALETTE16[0], PALETTE16[2]));
    // Un parámetro fuera de rango no cambia nada ni rompe el intérprete.
    vt.feed(b"\x1b[0m\x1b[38m\x1b[99mq");
    assert_eq!((vt.cell(2, 1).ch, vt.cell(2, 1).fg), (b'q', FG_DEF));
}

// ── 4023 · Cursor: CSI fila;col H y movimientos relativos ────────────────────

#[test]
fn t4023_cursor_csi_fila_col_h_y_movimientos_relativos() {
    let mut vt = Vt::new(10, 40);
    vt.feed(b"\x1b[3;10H");
    assert_eq!((vt.x, vt.y), (9, 2), "fila y columna empiezan en 1");
    vt.feed(b"X");
    assert_eq!(vt.cell(9, 2).ch, b'X');
    vt.feed(b"\x1b[H");
    assert_eq!((vt.x, vt.y), (0, 0), "sin parámetros es el origen");
    vt.feed(b"\x1b[5;7f");
    assert_eq!((vt.x, vt.y), (6, 4), "f es lo mismo que H");
    vt.feed(b"\x1b[2B\x1b[5C\x1b[A\x1b[3D");
    assert_eq!((vt.x, vt.y), (8, 5));
    vt.feed(b"\x1b[B\x1b[C");
    assert_eq!((vt.x, vt.y), (9, 6), "sin número mueve 1");
    vt.feed(b"\x1b[99A\x1b[99D");
    assert_eq!((vt.x, vt.y), (0, 0), "con tope arriba y a la izquierda");
    vt.feed(b"\x1b[99B\x1b[99C");
    assert_eq!((vt.x, vt.y), (39, 9), "con tope abajo y a la derecha");
    vt.feed(b"\x1b[99;99H");
    assert_eq!((vt.x, vt.y), (39, 9));
    vt.feed(b"\x1b[4G\x1b[2d");
    assert_eq!((vt.x, vt.y), (3, 1), "G columna y d fila absolutas");
    vt.feed(b"\x1b[2E");
    assert_eq!((vt.x, vt.y), (0, 3), "E baja y vuelve al margen");
    vt.feed(b"\x1b[5C\x1b[F");
    assert_eq!((vt.x, vt.y), (0, 2), "F sube y vuelve al margen");
    vt.feed(b"\x1b[3;3H\x1b7\x1b[9;9H\x1b8");
    assert_eq!((vt.x, vt.y), (2, 2), "ESC 7 / ESC 8 guardan y devuelven el cursor");
}

// ── 4024 · Borrado: CSI 2J y CSI K ────────────────────────────────────────────

#[test]
fn t4024_borrado_csi_2j_y_csi_k() {
    let mut vt = Vt::new(4, 12);
    vt.feed(b"abcdefgh\r\nijklmnop\r\nqrstuvwx");
    vt.feed(b"\x1b[1;4H\x1b[K");
    assert_eq!(text(&vt, 0), "abc", "CSI K (0) borra del cursor al final");
    vt.feed(b"\x1b[2;4H\x1b[1K");
    assert_eq!(text(&vt, 1), "    mnop", "CSI 1K borra del principio al cursor, incluido");
    vt.feed(b"\x1b[3;4H\x1b[2K");
    assert_eq!(text(&vt, 2), "", "CSI 2K borra la línea entera");
    assert_eq!((vt.x, vt.y), (3, 2), "borrar no mueve el cursor");
    vt.feed(b"\x1b[H111\r\n222\r\n333\r\n444\x1b[2;2H\x1b[J");
    assert_eq!((text(&vt, 0), text(&vt, 1), text(&vt, 2)), ("111".into(), "2".into(), "".into()),
               "CSI J (0) borra del cursor al final de la pantalla");
    vt.feed(b"\x1b[H111\r\n222\r\n333\x1b[2;2H\x1b[1J");
    assert_eq!((text(&vt, 0), text(&vt, 1), text(&vt, 2)), ("".into(), "  2".into(), "333".into()),
               "CSI 1J borra del principio de la pantalla al cursor");
    vt.feed(b"\x1b[44m\x1b[2J");
    for y in 0..4 { assert_eq!(text(&vt, y), "", "CSI 2J deja la pantalla vacía"); }
    assert_eq!(vt.cell(5, 3).bg, PALETTE16[4], "lo borrado toma el fondo actual, como xterm");
    assert_eq!((vt.x, vt.y), (1, 1), "CSI 2J no mueve el cursor");
}

// ── 3181 · Paso entre gráficos y texto ────────────────────────────────────────

fn celdas_pintadas(ops: &[Op]) -> usize { ops.iter().filter(|o| matches!(o, Op::Cell { cursor: false, .. })).count() }

#[test]
fn t3181_paso_limpio_entre_graficos_y_texto() {
    let mut vt = Vt::new(4, 10);
    let mut p = Screen::new(&vt);
    vt.feed(b"consola");
    let ops = p.changes(&mut vt);
    assert_eq!(celdas_pintadas(&ops), 40, "la primera vez se pinta todo");
    assert!(p.up_to_date(&vt));
    // Un programa se queda con el framebuffer: la consola sigue al día pero no pinta.
    p.graphics_mode(true);
    assert!(p.in_graphics());
    vt.feed(b"\r\nmientras\r\n1\r\n2\r\n3");
    assert!(p.changes(&mut vt).is_empty(), "en gráficos no se pinta nada, ni el cursor");
    assert!(p.changes(&mut vt).is_empty());
    // Vuelve al texto: la pantalla era del programa, así que se pinta entera, con lo escrito mientras.
    p.graphics_mode(false);
    let ops = p.changes(&mut vt);
    assert!(!ops.iter().any(|o| matches!(o, Op::ScrollUp(_))), "nada que mover: lo pintado no vale");
    assert_eq!(celdas_pintadas(&ops), 40);
    assert_eq!(ops.iter().filter(|o| matches!(o, Op::Cell { cursor: true, .. })).count(), 1);
    assert!(p.up_to_date(&vt));
    assert_eq!(text(&vt, 0), "mientras");
    assert_eq!(text(&vt, 3), "3");
    // Sin cambios no hay nada que pintar (ni el cursor, que sigue donde estaba).
    assert!(p.changes(&mut vt).is_empty());
    // Pedir el mismo modo dos veces no repinta nada de más.
    p.graphics_mode(false);
    assert_eq!(celdas_pintadas(&p.changes(&mut vt)), 0);
    // `invalidar` (el editor del núcleo tapó la consola) repinta todo otra vez.
    p.invalidate();
    assert_eq!(celdas_pintadas(&p.changes(&mut vt)), 40);
}

// ── Repintado por diferencias ─────────────────────────────────────────────────

#[test]
fn repintado_por_diferencias_y_subida_de_pixeles() {
    let mut vt = Vt::new(5, 20);
    let mut p = Screen::new(&vt);
    vt.feed(b"1\r\n2\r\n3\r\n4\r\n5");
    let _ = p.changes(&mut vt);
    vt.feed(b"6");
    let ops = p.changes(&mut vt);
    // La celda del '6' (donde estaba el cursor) y el cursor nuevo.
    assert_eq!(celdas_pintadas(&ops), 1);
    assert_eq!(ops.len(), 2);
    // Una línea más con la pantalla llena: se mueven los píxeles una fila.
    vt.feed(b"\r\nseis");
    let ops = p.changes(&mut vt);
    assert_eq!(ops.first(), Some(&Op::ScrollUp(1)));
    assert!(celdas_pintadas(&ops) <= 20 + 1, "la fila nueva y la celda del cursor viejo: {}", celdas_pintadas(&ops));
    assert!(p.up_to_date(&vt));
    // Una ráfaga de dos líneas: una sola subida de 2.
    vt.feed(b"\r\na\r\nb");
    let ops = p.changes(&mut vt);
    assert_eq!(ops.first(), Some(&Op::ScrollUp(2)));
    assert!(p.up_to_date(&vt));
    // Más líneas que filas: no hay nada que mover, se pinta todo lo que cambió.
    for i in 0..12 { vt.feed(format!("\r\nlinea {}", i).as_bytes()); }
    let ops = p.changes(&mut vt);
    assert!(!ops.iter().any(|o| matches!(o, Op::ScrollUp(_))));
    assert!(p.up_to_date(&vt));
    assert_eq!(text(&vt, 4), "linea 11");
}

#[test]
fn el_cursor_se_borra_al_moverse_y_el_oculto_no_se_pinta() {
    let mut vt = Vt::new(3, 10);
    let mut p = Screen::new(&vt);
    let _ = p.changes(&mut vt);
    vt.feed(b"\x1b[2;5H");
    let ops = p.changes(&mut vt);
    assert!(ops.contains(&Op::Cell { x: 0, y: 0, cel: vt.cell(0, 0), cursor: false }), "la celda del cursor viejo vuelve a ser normal");
    assert_eq!(ops.last(), Some(&Op::Cell { x: 4, y: 1, cel: vt.cell(4, 1), cursor: true }));
    vt.feed(b"\x1b[?25l");
    let ops = p.changes(&mut vt);
    assert!(!ops.iter().any(|o| matches!(o, Op::Cell { cursor: true, .. })), "?25l oculta el cursor");
}

#[test]
fn un_cambio_de_tamano_repinta_entera() {
    let mut vt = Vt::new(3, 10);
    let mut p = Screen::new(&vt);
    let _ = p.changes(&mut vt);
    vt.redimensionar(4, 12);
    assert_eq!(celdas_pintadas(&p.changes(&mut vt)), 48);
    assert!(p.up_to_date(&vt));
}
'''

PRUEBAS_RUST = re.findall(r"#\[test\]\nfn (\w+)\(\)", PRUEBAS)

# Los 4 títulos que T-105 L6 borró porque nombraban la consola de texto sin probarla (T-112).
# Vuelven con su número y las pruebas de arriba que los respaldan: la suite (headless_runner,
# sección de la consola de texto) los cuenta y cada uno pasa solo si pasan todas las suyas.
TITULOS = [
    ("TEST 3181: la consola de texto pasa a graficos y vuelve repintandose entera (anfitrion)",
     ["t3181_paso_limpio_entre_graficos_y_texto", "un_cambio_de_tamano_repinta_entera"]),
    ("TEST 4021: la consola de texto pinta los colores SGR 30-37 y 40-47 (anfitrion)",
     ["t4021_colores_sgr_30_37_y_40_47"]),
    ("TEST 4023: la consola de texto coloca el cursor con CSI fila;col H y movimientos relativos (anfitrion)",
     ["t4023_cursor_csi_fila_col_h_y_movimientos_relativos", "el_cursor_se_borra_al_moverse_y_el_oculto_no_se_pinta"]),
    ("TEST 4024: la consola de texto borra con CSI 2J y CSI K y repinta solo lo que cambia (anfitrion)",
     ["t4024_borrado_csi_2j_y_csi_k", "repintado_por_diferencias_y_subida_de_pixeles"]),
]


def arnes() -> str:
    vt = str(VT.resolve()).replace("\\", "/")
    pantalla = str(PANTALLA.resolve()).replace("\\", "/")
    return (f'#![allow(dead_code)]\nextern crate alloc;\n#[path = "{vt}"]\nmod vt;\n'
            f'#[path = "{pantalla}"]\nmod vt_screen;\nuse vt::*;\nuse vt_screen::*;\n' + PRUEBAS)


def resultados() -> tuple[dict[str, bool] | None, str]:
    """Compila y corre el arnés. Devuelve ({prueba: pasó}, salida); None si no hay rustc o no compila."""
    import subprocess
    import tempfile
    import toolchain
    compilador = rust_anfitrion.rustc()
    if not compilador:
        return None, "sin rustc en el anfitrion"
    with tempfile.TemporaryDirectory() as tmp:
        fuente = Path(tmp) / "t112_consola_host.rs"
        binario = Path(tmp) / "t112_consola_host"
        fuente.write_text(arnes(), encoding="utf-8")
        r = subprocess.run([compilador, toolchain.mas(RAIZ), "--edition=2021", "--test", str(fuente),
                            "-o", str(binario)], cwd=RAIZ, capture_output=True, text=True, timeout=300)
        if r.returncode:
            return None, "no compila\n" + r.stderr[-3000:]
        r = subprocess.run([str(binario), "--test-threads=1"], capture_output=True, text=True, timeout=120)
    salida = r.stdout + r.stderr
    estado = {n: e == "ok" for n, e in re.findall(r"^test (\w+) \.\.\. (ok|FAILED)$", r.stdout, re.M)}
    return estado, salida


def por_titulo(estado: dict[str, bool] | None) -> list[tuple[str, bool, str]]:
    """(título, pasó, detalle) para los 4 títulos; una prueba que no corrió cuenta como fallo."""
    filas = []
    for titulo, pruebas in TITULOS:
        if estado is None:
            filas.append((titulo, False, "el arnes no corrio"))
            continue
        malas = [p for p in pruebas if not estado.get(p, False)]
        filas.append((titulo, not malas, ("fallan: " + ", ".join(malas)) if malas else ", ".join(pruebas)))
    return filas


class ConsolaDeTexto(unittest.TestCase):
    def test_cada_titulo_tiene_sus_pruebas(self):
        respaldadas = [p for _, ps in TITULOS for p in ps]
        self.assertEqual([t.split(":")[0] for t, _ in TITULOS],
                         ["TEST 3181", "TEST 4021", "TEST 4023", "TEST 4024"], "los cuatro que borró T-105 L6")
        self.assertEqual(sorted(respaldadas), sorted(PRUEBAS_RUST),
                         "cada prueba respalda un título y cada título nombra pruebas que existen")

    def test_un_fallo_tumba_su_titulo(self):
        estado = {p: True for p in PRUEBAS_RUST}
        estado["t4024_borrado_csi_2j_y_csi_k"] = False
        filas = por_titulo(estado)
        self.assertEqual([b for _, b, _ in filas], [True, True, True, False])
        self.assertEqual([b for _, b, _ in por_titulo(None)], [False] * 4)

    def test_consola_del_nucleo(self):
        salida = rust_anfitrion.correr(self, "t112_consola_host", arnes())
        self.assertIn(f"test result: ok. {len(PRUEBAS_RUST)} passed", salida)


if __name__ == "__main__":
    unittest.main()
