"""T-109: la sonda del ecosistema gráfico (Qt6, GTK4, SDL2, EGL) corre en la CI.

La sonda (scripts/probe_gui_linux_ecosystem.py) compila Qt6 dentro del
invitado y necesita KVM: sólo se puede repetir en la CI. Estas pruebas vigilan
que siga lanzándose y que lo que deja sirva:

- el workflow `.github/workflows/gui-probe.yml` existe, se lanza a mano, con
  «[gui probe]» en el commit y una vez por semana, y sube las capturas como
  artefacto;
- `scripts/ci_gui_probe.sh` falla si la sonda falla o si una captura no
  muestra nada (capture_png.MIN_COLORS);
- las capturas que hace la sonda son las de capture_png.CAPTURES;
- cada marcador que espera la sonda lo sigue emitiendo algún programa de
  Portix (portix-wm limpio, portix-wl, los Studio de linux-gui, el núcleo);
- una captura de un solo color, o un fichero que no es PNG, no vale.

    cd scripts && python3 -m unittest test_probe_gui_ci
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

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

FLOW = ROOT / ".github" / "workflows" / "gui-probe.yml"
SCRIPT = ROOT / "scripts" / "ci_gui_probe.sh"
PROBE = ROOT / "scripts" / "probe_gui_linux_ecosystem.py"
LEEME = ROOT / "docs" / "evidencias" / "ecosistema-gui-linux" / "LEEME.md"
EMITTERS = (ROOT / "userland", ROOT / "kernel" / "src")
EXTENSIONS = {".rs", ".c", ".cpp", ".h", ".sh"}
# Versión de las capturas que se quedan en el repositorio ([2.0.0], mención histórica
# para scripts/bump_version.py: no es un sello de la versión actual).
VERSION_CAPTURES = "2.0.0"  # [2.0.0]


def png(width: int, high: int, pixel) -> bytes:
    """PNG RGB de 8 bits; `pixel(x, y)` da (r, g, b). Filas con filtro 1 y 2."""
    raw = bytearray()
    previous = bytes(width * 3)
    for y in range(high):
        row = bytes(c for x in range(width) for c in pixel(x, y))
        if y % 2:  # filtro 2 (arriba)
            raw.append(2)
            raw += bytes((row[i] - previous[i]) & 0xFF for i in range(len(row)))
        else:      # filtro 1 (izquierda)
            raw.append(1)
            raw += bytes((row[i] - (row[i - 3] if i >= 3 else 0)) & 0xFF for i in range(len(row)))
        previous = row

    def chunk(kind: bytes, body: bytes) -> bytes:
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, high, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(raw))) + chunk(b"IEND", b""))


def expected_by_probe() -> list[str]:
    """Textos que la sonda espera en el serie: wait_for_pattern y `"[...]" in t`."""
    tree = ast.parse(PROBE.read_text(encoding="utf-8"))
    texts = []
    for node in ast.walk(tree):
        arg = None
        if isinstance(node, ast.Call) and getattr(node.func, "attr", "") == "wait_for_pattern" and node.args:
            arg = node.args[0]
        elif isinstance(node, ast.Compare) and len(node.ops) == 1 and isinstance(node.ops[0], (ast.In, ast.NotIn)):
            arg = node.left
        if isinstance(arg, ast.Constant) and isinstance(arg.value, str):
            texts.append(arg.value)
        elif isinstance(arg, ast.JoinedStr):
            texts.append("".join(v.value if isinstance(v, ast.Constant) else "{}" for v in arg.values))
    return texts


def fixed_part(text: str) -> str | None:
    """«[TAG] texto fijo» hasta el primer valor (`=`, `{`) o None si no es un rótulo."""
    m = re.match(r"(\[[A-Z0-9][A-Z0-9_-]*\][^={]*)", text)
    return m.group(1).rstrip() if m else None


class CIFlow(unittest.TestCase):
    def test_workflow_exists_and_launches_to_hand_with_mark_and_each_week(self):
        self.assertTrue(FLOW.is_file(), f"falta {FLOW.relative_to(ROOT)}")
        t = FLOW.read_text(encoding="utf-8")
        self.assertIn("workflow_dispatch", t)
        self.assertRegex(t, r"schedule:\s*\n\s*-\s*cron:\s*\"\d+ \d+ \* \* [0-6]\"",
                         "la ejecución programada debe ser semanal (un día de la semana fijo)")
        self.assertNotRegex(t, r"cron:\s*\"0 ", "nunca en el minuto 0: GitHub descarta esos schedule con carga")
        self.assertIn("[gui probe]", t)
        self.assertIn("./.github/actions/setup", t, "la imagen se construye como en la suite")
        self.assertIn("scripts/ci_gui_probe.sh", t)
        self.assertIn("timeout-minutes", t)

    def test_workflow_uploads_captures_as_artifact(self):
        self.assertTrue(FLOW.is_file())
        t = FLOW.read_text(encoding="utf-8")
        self.assertIn("actions/upload-artifact", t)
        self.assertIn("build/sonda-gui", t)
        self.assertRegex(t, r"if:\s*always\(\)", "las capturas se suben también si la sonda falla")

    def test_push_no_cancels_probe(self):
        self.assertTrue(FLOW.is_file())
        t = FLOW.read_text(encoding="utf-8")
        self.assertRegex(t, r"cancel-in-progress:\s*false",
                         "la sonda tarda horas: el commit de registro no debe cancelarla")

    def test_script_fails_if_fails_probe_or_capture(self):
        self.assertTrue(SCRIPT.is_file(), f"falta {SCRIPT.relative_to(ROOT)}")
        self.assertTrue(os.access(SCRIPT, os.X_OK), "ci_gui_probe.sh debe ser ejecutable")
        t = SCRIPT.read_text(encoding="utf-8")
        self.assertIn("probe_gui_linux_ecosystem.py", t)
        self.assertIn("--evidence build/sonda-gui", t)
        self.assertIn("capture_png.py build/sonda-gui", t)
        self.assertIn("exit", t)


class Captures(unittest.TestCase):
    def test_probe_does_captures_of_list(self):
        import capture_png
        done = re.findall(r'evid_dir\s*/\s*"([^"]+\.png)"', PROBE.read_text(encoding="utf-8"))
        self.assertEqual(tuple(done), capture_png.CAPTURES)

    def test_capture_png_requires_capture_valid(self):
        source = (ROOT / "scripts" / "probe_compile_gui_linux.py").read_text(encoding="utf-8")
        body = source.split("def capture_png", 1)[1].split("\ndef ", 1)[0]
        self.assertIn("valid_capture(", body, "capture_png sólo miraba que el fichero no estuviera vacío")

    def test_only_color_no_is_valid(self):
        import capture_png
        with tempfile.TemporaryDirectory() as d:
            black = Path(d) / "negra.png"
            black.write_bytes(png(64, 48, lambda x, y: (0, 0, 0)))
            self.assertEqual(capture_png.different_colors(black), 1)
            self.assertEqual(capture_png.valid_capture(black), (False, 1))

    def test_few_colors_no_are_valid(self):
        import capture_png
        with tempfile.TemporaryDirectory() as d:
            stripes = Path(d) / "franjas.png"
            stripes.write_bytes(png(64, 48, lambda x, y: (0, 0, 0) if x < 32 else (40, 90, 200)))
            self.assertEqual(capture_png.valid_capture(stripes), (False, 2))

    def test_image_with_content_is_valid(self):
        import capture_png
        with tempfile.TemporaryDirectory() as d:
            window = Path(d) / "ventana.png"
            window.write_bytes(png(64, 48, lambda x, y: (x * 4, y * 5, (x ^ y) & 0xFF)))
            ok, n = capture_png.valid_capture(window)
            self.assertTrue(ok)
            self.assertEqual(n, 64 * 48)

    def test_that_no_is_png_no_is_valid(self):
        import capture_png
        with tempfile.TemporaryDirectory() as d:
            garbage = Path(d) / "basura.png"
            garbage.write_bytes(b"P6\n1 1\n255\n\x00\x00\x00")
            self.assertEqual(capture_png.valid_capture(garbage), (False, None))
            self.assertEqual(capture_png.valid_capture(Path(d) / "no-existe.png"), (False, None))

    def test_missing_capture_and_script_fails(self):
        import capture_png
        with tempfile.TemporaryDirectory() as d:
            for name in capture_png.CAPTURES[:-1]:
                (Path(d) / name).write_bytes(png(32, 32, lambda x, y: (x * 8, y * 8, 7)))
            with contextlib.redirect_stdout(io.StringIO()) as output:
                self.assertEqual(capture_png.main(["capture_png.py", d]), 1)
            self.assertIn(f"[CAPTURE] {capture_png.CAPTURES[-1]} FALLO colores=ilegible", output.getvalue())
            (Path(d) / capture_png.CAPTURES[-1]).write_bytes(png(32, 32, lambda x, y: (x * 8, y * 8, 9)))
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(capture_png.main(["capture_png.py", d]), 0)


class ProbeMarkers(unittest.TestCase):
    def test_each_label_that_wait_probe_has_emitter(self):
        sources = []
        for base in EMITTERS:
            for p in base.rglob("*"):
                if p.suffix in EXTENSIONS and "target" not in p.parts and p.is_file():
                    sources.append(p.read_text(encoding="utf-8", errors="replace"))
        everything = "\n".join(sources)
        fixed = sorted({f for f in map(fixed_part, expected_by_probe()) if f})
        self.assertGreaterEqual(len(fixed), 15, f"la extracción encontró muy pocos rótulos: {fixed}")
        without_emitter = [f for f in fixed if f not in everything and not f.startswith(("[PHASE-A]", "[+]"))]
        self.assertEqual(without_emitter, [], "la sonda espera rótulos que ya nadie imprime")


class WmSessions(unittest.TestCase):
    """Sonda de f6dfa29: Qt6 abortaba sin plugin `wayland` y, sin ventana ni
    segundo slot, la sonda no cerraba portix-wm; las órdenes siguientes (el
    `cat` de estado, SDL2, EGL) caían en el GUI como pulsaciones."""

    class Runner:
        def __init__(self, log: str, returns: bool):
            import threading
            self.log = log
            self.log_lock = threading.Lock()
            self.returns = returns
            self.sent: list[str] = []

        def qmp(self, command, args):
            self.sent.append(args["command-line"])

        def send_raw(self, text):
            self.sent.append(text)

        def wait_for_pattern(self, patron, start_idx=0, timeout=0):
            if self.returns:
                self.log += patron + "\n"
            return (patron in self.log[start_idx:], None)

    def setUp(self):
        import probe_gui_linux_ecosystem as probe
        self.probe = probe
        self.sleep = probe.time.sleep
        probe.time.sleep = lambda s: None

    def tearDown(self):
        self.probe.time.sleep = self.sleep

    def test_no_types_nothing_if_wm_already_returned_to_console(self):
        r = self.Runner("run portix-wm\n[RUN] de vuelta en la consola\n", returns=False)
        self.assertTrue(self.probe.close_session_wm(r, 0))
        self.assertEqual(r.sent, [])

    def test_closes_wm_alive_and_wait_console(self):
        r = self.Runner("run portix-wm\n[T006-WM-READY]\n", returns=True)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertTrue(self.probe.close_session_wm(r, 0))
        self.assertEqual(r.sent, ["sendkey q", "sendkey f12"])  # T-111 L2: Tab y q son de bash

    def test_each_session_of_wm_closes_without_condition(self):
        """Tras cada `run portix-wm`, antes de la orden siguiente, hay un
        close_session_wm al mismo nivel (no dentro de un if)."""
        lines = PROBE.read_text(encoding="utf-8").splitlines()
        sessions = 0
        for i, l in enumerate(lines):
            if 'send_command("run portix-wm' not in l:
                continue
            sessions += 1
            sangria = len(l) - len(l.lstrip())
            closed = False
            for m in lines[i + 1:]:
                if "send_command(" in m or "run_wait(" in m:
                    break
                if (m.strip().startswith("close_session_wm(")
                        and len(m) - len(m.lstrip()) == sangria):
                    closed = True
                    break
            self.assertTrue(closed, f"sesion sin cerrar: linea {i + 1}: {l.strip()}")
        self.assertGreaterEqual(sessions, 5)

    def test_sdk_qt6_brings_plugin_wayland(self):
        self.assertIn("qt6-wayland", self.probe.PKGS_ECO_QT6.split())


class Documentation(unittest.TestCase):
    def test_readme_mark_captures_as_historical(self):
        self.assertTrue(LEEME.is_file(), f"falta {LEEME.relative_to(ROOT)}")
        t = LEEME.read_text(encoding="utf-8")
        self.assertIn(f"v{VERSION_CAPTURES}", t)
        self.assertIn("gui-probe.yml", t)
        self.assertIn("artefacto", t)


if __name__ == "__main__":
    unittest.main()
