"""T-109: la sonda del ecosistema gráfico (Qt6, GTK4, SDL2, EGL) corre en la CI.

La sonda (scripts/sonda_ecosistema_gui_linux.py) compila Qt6 dentro del
invitado y necesita KVM: sólo se puede repetir en la CI. Estas pruebas vigilan
que siga lanzándose y que lo que deja sirva:

- el workflow `.github/workflows/sonda-gui.yml` existe, se lanza a mano, con
  «[sonda gui]» en el commit y una vez por semana, y sube las capturas como
  artefacto;
- `scripts/ci_sonda_gui.sh` falla si la sonda falla o si una captura no
  muestra nada (captura_png.MIN_COLORES);
- las capturas que hace la sonda son las de captura_png.CAPTURAS;
- cada marcador que espera la sonda lo sigue emitiendo algún programa de
  Portix (portix-wm limpio, portix-wl, los Studio de linux-gui, el núcleo);
- una captura de un solo color, o un fichero que no es PNG, no vale.

    cd scripts && python3 -m unittest test_sonda_gui_ci
"""
from __future__ import annotations

import ast
import contextlib
import io
import os
from pathlib import Path
import re
import struct
import sys
import tempfile
import unittest
import zlib

RAIZ = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(RAIZ / "scripts"))

FLUJO = RAIZ / ".github" / "workflows" / "sonda-gui.yml"
GUION = RAIZ / "scripts" / "ci_sonda_gui.sh"
SONDA = RAIZ / "scripts" / "sonda_ecosistema_gui_linux.py"
LEEME = RAIZ / "docs" / "evidencias" / "ecosistema-gui-linux" / "LEEME.md"
EMISORES = (RAIZ / "userland", RAIZ / "kernel" / "src")
EXTENSIONES = {".rs", ".c", ".cpp", ".h", ".sh"}
# Versión de las capturas que se quedan en el repositorio ([2.0.0], mención histórica
# para scripts/subir_version.py: no es un sello de la versión actual).
VERSION_CAPTURAS = "2.0.0"  # [2.0.0]


def png(ancho: int, alto: int, pixel) -> bytes:
    """PNG RGB de 8 bits; `pixel(x, y)` da (r, g, b). Filas con filtro 1 y 2."""
    crudo = bytearray()
    previa = bytes(ancho * 3)
    for y in range(alto):
        fila = bytes(c for x in range(ancho) for c in pixel(x, y))
        if y % 2:  # filtro 2 (arriba)
            crudo.append(2)
            crudo += bytes((fila[i] - previa[i]) & 0xFF for i in range(len(fila)))
        else:      # filtro 1 (izquierda)
            crudo.append(1)
            crudo += bytes((fila[i] - (fila[i - 3] if i >= 3 else 0)) & 0xFF for i in range(len(fila)))
        previa = fila

    def trozo(tipo: bytes, cuerpo: bytes) -> bytes:
        return struct.pack(">I", len(cuerpo)) + tipo + cuerpo + struct.pack(">I", zlib.crc32(tipo + cuerpo))

    return (b"\x89PNG\r\n\x1a\n" + trozo(b"IHDR", struct.pack(">IIBBBBB", ancho, alto, 8, 2, 0, 0, 0))
            + trozo(b"IDAT", zlib.compress(bytes(crudo))) + trozo(b"IEND", b""))


def esperados_por_la_sonda() -> list[str]:
    """Textos que la sonda espera en el serie: wait_for_pattern y `"[...]" in t`."""
    arbol = ast.parse(SONDA.read_text(encoding="utf-8"))
    textos = []
    for nodo in ast.walk(arbol):
        arg = None
        if isinstance(nodo, ast.Call) and getattr(nodo.func, "attr", "") == "wait_for_pattern" and nodo.args:
            arg = nodo.args[0]
        elif isinstance(nodo, ast.Compare) and len(nodo.ops) == 1 and isinstance(nodo.ops[0], (ast.In, ast.NotIn)):
            arg = nodo.left
        if isinstance(arg, ast.Constant) and isinstance(arg.value, str):
            textos.append(arg.value)
        elif isinstance(arg, ast.JoinedStr):
            textos.append("".join(v.value if isinstance(v, ast.Constant) else "{}" for v in arg.values))
    return textos


def parte_fija(texto: str) -> str | None:
    """«[TAG] texto fijo» hasta el primer valor (`=`, `{`) o None si no es un rótulo."""
    m = re.match(r"(\[[A-Z0-9][A-Z0-9_-]*\][^={]*)", texto)
    return m.group(1).rstrip() if m else None


class FlujoDeLaCI(unittest.TestCase):
    def test_workflow_existe_y_se_lanza_a_mano_con_marca_y_cada_semana(self):
        self.assertTrue(FLUJO.is_file(), f"falta {FLUJO.relative_to(RAIZ)}")
        t = FLUJO.read_text(encoding="utf-8")
        self.assertIn("workflow_dispatch", t)
        self.assertRegex(t, r"schedule:\s*\n\s*-\s*cron:\s*\"\d+ \d+ \* \* [0-6]\"",
                         "la ejecución programada debe ser semanal (un día de la semana fijo)")
        self.assertNotRegex(t, r"cron:\s*\"0 ", "nunca en el minuto 0: GitHub descarta esos schedule con carga")
        self.assertIn("[sonda gui]", t)
        self.assertIn("./.github/actions/preparar", t, "la imagen se construye como en la suite")
        self.assertIn("scripts/ci_sonda_gui.sh", t)
        self.assertIn("timeout-minutes", t)

    def test_workflow_sube_las_capturas_como_artefacto(self):
        self.assertTrue(FLUJO.is_file())
        t = FLUJO.read_text(encoding="utf-8")
        self.assertIn("actions/upload-artifact", t)
        self.assertIn("build/sonda-gui", t)
        self.assertRegex(t, r"if:\s*always\(\)", "las capturas se suben también si la sonda falla")

    def test_un_push_no_cancela_la_sonda(self):
        self.assertTrue(FLUJO.is_file())
        t = FLUJO.read_text(encoding="utf-8")
        self.assertRegex(t, r"cancel-in-progress:\s*false",
                         "la sonda tarda horas: el commit de registro no debe cancelarla")

    def test_guion_falla_si_falla_la_sonda_o_una_captura(self):
        self.assertTrue(GUION.is_file(), f"falta {GUION.relative_to(RAIZ)}")
        self.assertTrue(os.access(GUION, os.X_OK), "ci_sonda_gui.sh debe ser ejecutable")
        t = GUION.read_text(encoding="utf-8")
        self.assertIn("sonda_ecosistema_gui_linux.py", t)
        self.assertIn("--evidencias build/sonda-gui", t)
        self.assertIn("captura_png.py build/sonda-gui", t)
        self.assertIn("exit", t)


class Capturas(unittest.TestCase):
    def test_la_sonda_hace_las_capturas_de_la_lista(self):
        import captura_png
        hechas = re.findall(r'evid_dir\s*/\s*"([^"]+\.png)"', SONDA.read_text(encoding="utf-8"))
        self.assertEqual(tuple(hechas), captura_png.CAPTURAS)

    def test_capturar_png_exige_una_captura_valida(self):
        fuente = (RAIZ / "scripts" / "sonda_compilar_gui_linux.py").read_text(encoding="utf-8")
        cuerpo = fuente.split("def capturar_png", 1)[1].split("\ndef ", 1)[0]
        self.assertIn("captura_valida(", cuerpo, "capturar_png sólo miraba que el fichero no estuviera vacío")

    def test_un_solo_color_no_vale(self):
        import captura_png
        with tempfile.TemporaryDirectory() as d:
            negra = Path(d) / "negra.png"
            negra.write_bytes(png(64, 48, lambda x, y: (0, 0, 0)))
            self.assertEqual(captura_png.colores_distintos(negra), 1)
            self.assertEqual(captura_png.captura_valida(negra), (False, 1))

    def test_pocos_colores_no_valen(self):
        import captura_png
        with tempfile.TemporaryDirectory() as d:
            franjas = Path(d) / "franjas.png"
            franjas.write_bytes(png(64, 48, lambda x, y: (0, 0, 0) if x < 32 else (40, 90, 200)))
            self.assertEqual(captura_png.captura_valida(franjas), (False, 2))

    def test_una_imagen_con_contenido_vale(self):
        import captura_png
        with tempfile.TemporaryDirectory() as d:
            ventana = Path(d) / "ventana.png"
            ventana.write_bytes(png(64, 48, lambda x, y: (x * 4, y * 5, (x ^ y) & 0xFF)))
            ok, n = captura_png.captura_valida(ventana)
            self.assertTrue(ok)
            self.assertEqual(n, 64 * 48)

    def test_lo_que_no_es_png_no_vale(self):
        import captura_png
        with tempfile.TemporaryDirectory() as d:
            basura = Path(d) / "basura.png"
            basura.write_bytes(b"P6\n1 1\n255\n\x00\x00\x00")
            self.assertEqual(captura_png.captura_valida(basura), (False, None))
            self.assertEqual(captura_png.captura_valida(Path(d) / "no-existe.png"), (False, None))

    def test_falta_una_captura_y_el_guion_falla(self):
        import captura_png
        with tempfile.TemporaryDirectory() as d:
            for nombre in captura_png.CAPTURAS[:-1]:
                (Path(d) / nombre).write_bytes(png(32, 32, lambda x, y: (x * 8, y * 8, 7)))
            with contextlib.redirect_stdout(io.StringIO()) as salida:
                self.assertEqual(captura_png.main(["captura_png.py", d]), 1)
            self.assertIn(f"[CAPTURA] {captura_png.CAPTURAS[-1]} FALLO colores=ilegible", salida.getvalue())
            (Path(d) / captura_png.CAPTURAS[-1]).write_bytes(png(32, 32, lambda x, y: (x * 8, y * 8, 9)))
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(captura_png.main(["captura_png.py", d]), 0)


class MarcadoresDeLaSonda(unittest.TestCase):
    def test_cada_rotulo_que_espera_la_sonda_tiene_emisor(self):
        fuentes = []
        for base in EMISORES:
            for p in base.rglob("*"):
                if p.suffix in EXTENSIONES and "target" not in p.parts and p.is_file():
                    fuentes.append(p.read_text(encoding="utf-8", errors="replace"))
        todo = "\n".join(fuentes)
        fijos = sorted({f for f in map(parte_fija, esperados_por_la_sonda()) if f})
        self.assertGreaterEqual(len(fijos), 15, f"la extracción encontró muy pocos rótulos: {fijos}")
        sin_emisor = [f for f in fijos if f not in todo and not f.startswith(("[FASE-A]", "[+]"))]
        self.assertEqual(sin_emisor, [], "la sonda espera rótulos que ya nadie imprime")


class Documentacion(unittest.TestCase):
    def test_leeme_marca_las_capturas_como_historicas(self):
        self.assertTrue(LEEME.is_file(), f"falta {LEEME.relative_to(RAIZ)}")
        t = LEEME.read_text(encoding="utf-8")
        self.assertIn(f"v{VERSION_CAPTURAS}", t)
        self.assertIn("sonda-gui.yml", t)
        self.assertIn("artefacto", t)


if __name__ == "__main__":
    unittest.main()
