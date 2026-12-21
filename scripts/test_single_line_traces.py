"""[2.1.1] Las trazas que la suite busca enteras se escriben de una vez.

Una traza hecha con varias llamadas (`serial::write_str` + `write_usize` + …)
toma el turno de la serie en cada trozo: con dos CPU reales (KVM) la otra CPU
mete líneas enteras entre medias o retiene el turno y un trozo se pierde. Así
fallaron en la CI `[SYS] MMAP perezoso … off=` (T1b) y `[TCP-7323] el par
acepta escalado de ventana …` (RFC 7323) aunque el núcleo hacía lo correcto.

Esta prueba busca en el núcleo los `serial::write_str("[ETIQUETA] …")` que no
terminan la línea y falla si `headless_runner.py` espera un texto que empieza
por ese trozo y sigue después: esa traza tiene que ir con `serial::line`.
"""
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from headless.source import suite_source  # noqa: E402  [T-272] el runner es un paquete

RAIZ = Path(__file__).resolve().parents[1]


def trazas_partidas_que_la_suite_busca():
    runner = suite_source()
    literales = {m.group(1) for m in re.finditer(r'"((?:[^"\\]|\\.){6,})"', runner)}
    literales |= {m.group(1) for m in re.finditer(r"'((?:[^'\\]|\\.){6,})'", runner)}
    malas = []
    for f in sorted((RAIZ / "kernel/src").rglob("*.rs")):
        for i, linea in enumerate(f.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            m = re.search(r'serial::write_str\("(\[[A-Z][A-Z0-9_\-]{1,30}\][^"]*)"\)', linea)
            if not m or m.group(1).endswith("\\n"):
                continue
            trozo = m.group(1)
            if any(x.startswith(trozo) and len(x) > len(trozo) for x in literales):
                malas.append(f"{f.relative_to(RAIZ)}:{i}: {trozo}")
    return malas


class TrazasDeUnaLinea(unittest.TestCase):
    def test_trazas_buscadas_enteras_van_con_serial_linea(self):
        malas = trazas_partidas_que_la_suite_busca()
        self.assertEqual(malas, [], "trazas en varios trozos que la suite busca enteras "
                         "(usar serial::line):\n" + "\n".join(malas))


if __name__ == "__main__":
    unittest.main()
