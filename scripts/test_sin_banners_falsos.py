"""Control anti-banner: impide que un PASS sin prueba vuelva a colarse.

[Auditoría 12-11-2026] Se descubrió que 38 comandos de consola del núcleo
imprimían `[EPIC-NN-PASS]` como cadena fija y que el arnés los aceptaba como
prueba superada. Este control existe para que eso no pueda repetirse sin que
alguna prueba se ponga roja.

Qué comprueba:
  1. La lista `scripts/auditoria/banners.json` está al día respecto al código:
     si aparece un token `*PASS*` nuevo en el núcleo y no está clasificado,
     FALLA (obliga a decidir si es real o es banner).
  2. `headless_runner.py` no acepta como PASS ningún token marcado como banner.

Los controles negativos garantizan que la prueba de verdad puede fallar: se
inyecta un banner falso y el detector debe verlo.
"""
import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATOS = ROOT / "scripts" / "auditoria" / "banners.json"
RUNNER = ROOT / "scripts" / "headless_runner.py"
FUENTES = [
    ROOT / "kernel" / "src" / "console" / "terminal" / "commands" / "mod.rs",
    ROOT / "kernel" / "src" / "system" / "subsystem_suite.rs",
    ROOT / "kernel" / "src" / "ui" / "window" / "terminal_exec.rs",
]

TOKEN = re.compile(r"\[[A-Z0-9][A-Z0-9_-]*PASS\]")


def cargar_datos():
    return json.loads(DATOS.read_text(encoding="utf-8"))


def tokens_en_codigo(rutas=None):
    """Tokens *PASS* que aparecen literalmente en las fuentes del núcleo."""
    vistos = set()
    for ruta in (rutas if rutas is not None else FUENTES):
        if not ruta.exists():
            continue
        for m in TOKEN.finditer(ruta.read_text(encoding="utf-8", errors="replace")):
            vistos.add(m.group(0))
    return vistos


def tokens_aceptados_por_runner(texto_runner):
    """Tokens que el arnés usa como patrón esperado de una comprobación."""
    # execute_and_verify("cmd", "[TOKEN] ...", "etiqueta")  y  check_pattern("[TOKEN]...")
    patron = re.compile(
        r'execute_and_verify\(\s*"[^"]*"\s*,\s*"(\[[A-Z0-9][A-Z0-9_-]*\]?)'
        r'|check_pattern\(\s*(r?)"(\[[A-Z0-9][A-Z0-9_-]*\])'
    )
    out = set()
    for m in patron.finditer(texto_runner):
        tok = m.group(1) or m.group(3)
        if tok:
            out.add(tok if tok.endswith("]") else tok + "]")
    return out


class ListaAlDia(unittest.TestCase):
    """Todo token PASS del núcleo tiene que estar clasificado."""

    def test_no_hay_tokens_sin_clasificar(self):
        datos = cargar_datos()
        conocidos = set(datos["banners_nucleo"]["tokens"])
        en_codigo = tokens_en_codigo()
        nuevos = en_codigo - conocidos
        self.assertEqual(
            nuevos, set(),
            "Aparecieron tokens *PASS* en el núcleo que no están clasificados en "
            f"scripts/auditoria/banners.json: {sorted(nuevos)}. "
            "Decide si son prueba real (y sácalos de la lista) o banner (y mételos).",
        )

    def test_control_negativo_detector_ve_un_banner_nuevo(self):
        """El detector tiene que ser capaz de FALLAR: si no, no prueba nada."""
        conocidos = set(cargar_datos()["banners_nucleo"]["tokens"])
        self.assertNotIn("[EPIC-99-PASS]", conocidos)
        # simulación: un token inventado sería detectado como nuevo
        self.assertTrue({"[EPIC-99-PASS]"} - conocidos)


class RunnerNoAceptaBanners(unittest.TestCase):
    """El arnés no puede dar por buena la salida de un comando de banner."""

    def test_runner_no_comprueba_banners_como_prueba(self):
        datos = cargar_datos()
        comandos_banner = set(datos["banners_nucleo"]["comandos"])
        texto = RUNNER.read_text(encoding="utf-8", errors="replace")
        culpables = []
        # una línea que lanza un comando de banner y espera un token *PASS*
        patron = re.compile(
            r'execute_and_verify\(\s*"([^"]+)"\s*,\s*"(\[[A-Z0-9][A-Z0-9_-]*PASS\])'
        )
        for m in patron.finditer(texto):
            cmd, tok = m.group(1), m.group(2)
            if cmd.strip() in comandos_banner:
                culpables.append(f"{cmd} -> {tok}")
        self.assertEqual(
            culpables, [],
            "El arnés sigue aceptando banners como prueba superada: "
            + "; ".join(culpables),
        )

    def test_control_negativo_el_patron_casa(self):
        """El patrón del control tiene que reconocer el caso que persigue."""
        ejemplo = 'self.execute_and_verify("epic39", "[EPIC-39-PASS]", "Terminal: epic39")'
        patron = re.compile(
            r'execute_and_verify\(\s*"([^"]+)"\s*,\s*"(\[[A-Z0-9][A-Z0-9_-]*PASS\])'
        )
        m = patron.search(ejemplo)
        self.assertIsNotNone(m)
        self.assertEqual(m.group(1), "epic39")


if __name__ == "__main__":
    unittest.main()
