"""Los conversores de glibc (`gconv`) que deja la raíz (T-237).

`base_packages.prune_gconv` deja en la raíz solo los módulos que nombra `gconv-modules` (el
conjunto base del propio glibc) y quita `gconv-modules.d/` y `gconv-modules.cache`, que
nombrarían los demás. Aquí se comprueba sobre un directorio de prueba:

- que quedan exactamente los módulos declarados y el directorio es coherente;
- que si `gconv-modules` deja de declarar UTF-16 o ISO-8859-1 (o falta su módulo), se para;
- que las líneas `alias` y los comentarios no cuentan como módulos.

Que iconv convierte de verdad con lo que queda lo prueba la suite dentro de Portix
(`scripts/guest_probes/t237_iconv.c`, sección T-004 de `headless_runner.py`).
"""
from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import base_packages  # noqa: E402

BASE_CONFIG = """# comentario: module FALSO// INTERNAL FALSO 1
alias\tLATIN1//\t\tISO-8859-1//
module\tISO-8859-1//\t\tINTERNAL\t\tISO8859-1\t1
module\tINTERNAL\t\tISO-8859-1//\t\tISO8859-1\t1
alias\tUTF16//\t\t\tUTF-16//
module\tUTF-16//\t\tINTERNAL\t\tUTF-16\t\t1
module\tINTERNAL\t\tUTF-16//\t\tUTF-16\t\t1
module\tUTF-16LE//\t\tINTERNAL\t\tUTF-16\t\t1   # comentario al final
"""
EXTRA_CONFIG = "module\tIBM037//\tINTERNAL\tIBM037\t1\nmodule\tBIG5//\tINTERNAL\tBIG5\t1\n"
DEFAULT_MODULES = ("ISO8859-1", "UTF-16", "IBM037", "BIG5", "libJIS")
MODULE_SIZE = 1004


class PruneGconvTest(unittest.TestCase):
    def make_root(self, base_config: str = BASE_CONFIG, modules=DEFAULT_MODULES) -> Path:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        gconv_dir = root / base_packages.GCONV_DIR
        (gconv_dir / "gconv-modules.d").mkdir(parents=True)
        (gconv_dir / "gconv-modules").write_text(base_config)
        (gconv_dir / "gconv-modules.d" / "gconv-modules-extra.conf").write_text(EXTRA_CONFIG)
        (gconv_dir / "gconv-modules.cache").write_bytes(b"\0" * 100)
        for module in modules:
            (gconv_dir / f"{module}.so").write_bytes(b"\x7fELF" + b"\0" * (MODULE_SIZE - 4))
        return root

    def test_keeps_only_declared_modules(self):
        root = self.make_root()
        result = base_packages.prune_gconv(root)
        gconv_dir = root / base_packages.GCONV_DIR
        self.assertEqual(result.kept_modules, ["ISO8859-1", "UTF-16"])
        self.assertEqual(sorted(f.name for f in gconv_dir.iterdir()),
                         ["ISO8859-1.so", "UTF-16.so", "gconv-modules"])
        self.assertEqual(result.kept_bytes, 2 * MODULE_SIZE + len(BASE_CONFIG.encode()))
        self.assertEqual(result.removed_bytes, 3 * MODULE_SIZE + len(EXTRA_CONFIG.encode()) + 100)

    def test_comments_and_aliases_are_not_modules(self):
        self.assertEqual(base_packages.declared_gconv_modules(BASE_CONFIG), {"ISO8859-1", "UTF-16"})

    def test_stops_without_utf16_declared(self):
        config = "\n".join(line for line in BASE_CONFIG.splitlines() if "UTF-16" not in line)
        with self.assertRaises(SystemExit):
            base_packages.prune_gconv(self.make_root(base_config=config))

    def test_stops_without_required_module_file(self):
        with self.assertRaises(SystemExit):
            base_packages.prune_gconv(self.make_root(modules=("UTF-16", "IBM037")))

    def test_stops_when_declared_module_is_missing(self):
        config = BASE_CONFIG + "module\tCP1252//\t\tINTERNAL\t\tCP1252\t\t1\n"
        with self.assertRaises(SystemExit):
            base_packages.prune_gconv(self.make_root(base_config=config))


if __name__ == "__main__":
    unittest.main()
