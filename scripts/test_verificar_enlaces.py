#!/usr/bin/env python3
"""Controles del validador de enlaces e imágenes Markdown."""
from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

if __package__:
    from . import verificar_enlaces as v
else:
    import verificar_enlaces as v


class EnlacesEImagenes(unittest.TestCase):
    def documento(self, texto: str) -> Path:
        tmp = tempfile.TemporaryDirectory(prefix="portix-test-enlaces-", dir=v.RAIZ)
        self.addCleanup(tmp.cleanup)
        documento = Path(tmp.name) / "prueba.md"
        documento.write_text(texto, encoding="utf-8")
        return documento

    def test_imagen_local_ausente_falla(self):
        documento = self.documento("![captura](imagen-que-no-existe.png)\n")
        errores = v.errores_en_documento(documento)
        self.assertTrue(any("imagen-que-no-existe.png" in e for e in errores), errores)

    def test_imagen_local_presente_y_externa_aceptadas(self):
        documento = self.documento(
            "![captura](captura.png)\n"
            "![externa](https://example.invalid/captura.png)\n"
        )
        (documento.parent / "captura.png").write_bytes(b"fixture")
        self.assertEqual(v.errores_en_documento(documento), [])


if __name__ == "__main__":
    unittest.main()
