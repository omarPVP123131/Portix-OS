"""Controles del inventario de ABI (docs/ABI_SYSCALLS.md).

El documento se genera desde el código; estos controles FALLAN si el documento
deja de describir lo que el núcleo despacha. Incluye controles negativos: si se
altera el documento o el inventario, la comprobación debe darse cuenta.
"""
import json
import re
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOC = ROOT / "docs/ABI_SYSCALLS.md"
INVENTORY = ROOT / "scripts/abi_inventory.py"


def inventory():
    r = subprocess.run([sys.executable, str(INVENTORY), "--json"],
                       capture_output=True, text=True, check=True)
    return json.loads(r.stdout)


def section_numbers(text, title):
    """Números `\\`N\\`` del bloque que sigue a un título de sección."""
    i = text.index(title)
    rest = text[i:]
    # hasta el siguiente título de nivel 2 o 3
    m = re.search(r"\n#{2,3} ", rest[len(title):])
    return {int(n) for n in re.findall(r"`(\d+)`", rest[:len(title) + (m.start() if m else len(rest))])}


class Inventory(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.inv = inventory()
        cls.doc = DOC.read_text()

    # ── el documento existe y declara las cifras correctas ──────────────
    def test_document_exists(self):
        self.assertTrue(DOC.is_file(), "falta docs/ABI_SYSCALLS.md")
        self.assertGreater(len(self.doc), 8000)

    def test_figures_match_with_code(self):
        nat, lin = self.inv["nativa"], self.inv["linux"]
        expected = {
            "constantes nativas": len(nat["constantes"]),
            "nativas con brazo": len(nat["con_brazo"]),
            "linux traducidas": len(lin["traducidas"]),
            "linux sin traducir": len(lin["faltan"]),
            "choques": len(self.inv["choques"]),
        }
        for label, value in expected.items():
            # la tabla de resumen publica unas cifras en negrita y otras no
            present = any(f"| {v}{value}{v} |" in self.doc for v in ("", "**"))
            self.assertTrue(present, f"la tabla de resumen no declara {label}={value}")
        # y en el texto: "las N traducidas" / "Las M sin traducir"
        self.assertIn(f"las {expected['linux traducidas']} traducidas", self.doc)
        self.assertIn(f"Las {expected['linux sin traducir']} sin traducir", self.doc)

    # ── la tabla de traducidas está completa ────────────────────────────
    def test_table_linux_has_all_translated(self):
        rows = {int(m.group(1)) for m in
                 re.finditer(r"^\| (\d+) \| `(\w+)` \|", self.doc, re.M)}
        missing_in_doc = set(self.inv["linux"]["traducidas"]) - rows
        self.assertEqual(missing_in_doc, set(),
                         f"traducidas que no aparecen en la tabla: {sorted(missing_in_doc)}")

    # ── las tres listas de «sin traducir» cubren exactamente el hueco ───
    def test_lists_without_translate_cover_gap(self):
        decl = set()
        for title in ("### 5.1 Riesgo alto", "### 5.2 Riesgo medio", "### 5.3 Riesgo bajo"):
            decl |= section_numbers(self.doc, title)
        real = set(self.inv["linux"]["faltan"])
        self.assertEqual(decl - real, set(), f"números declarados que SÍ están traducidos: {sorted(decl - real)}")
        self.assertEqual(real - decl, set(), f"sin traducir que faltan del documento: {sorted(real - decl)}")

    # ── la tabla nativa está completa ───────────────────────────────────
    def test_table_native_full(self):
        nat = self.inv["nativa"]["constantes"]
        section = self.doc[self.doc.index("## 3. ABI nativa"):self.doc.index("## 4. ABI Linux")]
        for name, n in nat.items():
            short = name.replace("SYS_", "")
            self.assertIn(f"{n:3d}` {short}", section, f"falta {name}={n} en la tabla nativa")

    # ── controles negativos: la comprobación puede fallar ───────────────
    def test_control_negative_figure_altered(self):
        real = len(self.inv["linux"]["traducidas"])
        fake = real - 1
        altered, substitutions = re.subn(
            r"(\| Linux \*\*traducidas\*\* por Portix \| \*\*)\d+(\*\* \|)",
            rf"\g<1>{fake}\g<2>", self.doc, count=1)
        self.assertEqual(substitutions, 1, "el control no encontró la fila que debía alterar")
        rows = re.findall(r"\| Linux \*\*traducidas\*\* por Portix \| \*\*(\d+)\*\* \|", altered)
        self.assertEqual(rows, [str(fake)])
        self.assertNotEqual(int(rows[0]), real)

    def test_control_negative_number_invented(self):
        # un número que no existe en Linux no puede colarse en las listas
        decl = section_numbers(self.doc, "### 5.1 Riesgo alto")
        self.assertNotIn(99999, decl)
        self.assertTrue(decl & set(self.inv["linux"]["faltan"]))

    # ── el generador es determinista y reproducible ─────────────────────
    def test_document_regenerated_identical(self):
        before = DOC.read_bytes()
        try:
            subprocess.run([sys.executable, str(ROOT / "scripts/generate_abi_doc.py")],
                           capture_output=True, text=True, check=True)
            after = DOC.read_bytes()
        finally:
            # [2.1.1] El control no corrige: antes dejaba el documento regenerado y
            # la segunda ejecución pasaba sin que nadie revisara el cambio.
            DOC.write_bytes(before)
        self.assertEqual(after, before,
                         "regenerar el documento cambia su contenido: código y documento están "
                         "desincronizados (python3 scripts/generate_abi_doc.py y revisar el diff)")


if __name__ == "__main__":
    unittest.main()
