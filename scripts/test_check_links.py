#!/usr/bin/env python3
"""Controles del validador de enlaces e imágenes Markdown."""
from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

if __package__:
    from . import check_links as v
else:
    import check_links as v


class LinksAndImages(unittest.TestCase):
    def document(self, text: str) -> Path:
        tmp = tempfile.TemporaryDirectory(prefix="portix-test-enlaces-", dir=v.ROOT)
        self.addCleanup(tmp.cleanup)
        document = Path(tmp.name) / "prueba.md"
        document.write_text(text, encoding="utf-8")
        return document

    def test_image_local_absent_fails(self):
        document = self.document("![captura](imagen-que-no-existe.png)\n")
        errors = v.errors_in_document(document)
        self.assertTrue(any("imagen-que-no-existe.png" in e for e in errors), errors)

    def test_image_local_present_and_external_accepted(self):
        document = self.document(
            "![captura](captura.png)\n"
            "![externa](https://example.invalid/captura.png)\n"
        )
        (document.parent / "captura.png").write_bytes(b"fixture")
        self.assertEqual(v.errors_in_document(document), [])


if __name__ == "__main__":
    unittest.main()
