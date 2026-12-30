#!/usr/bin/env python3
"""Pruebas de scripts/generate_web.py: la web se genera desde estado y la release."""
from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import generate_web as g  # noqa: E402

# La versión publicada se lee del estado, no se escribe: escrita parecería un sello viejo
# para bump_version.py, y caducaría en la siguiente release.
PUB = json.loads((Path(__file__).resolve().parent.parent / "docs" / "estado.json")
                 .read_text(encoding="utf-8"))["version_published"]

CTX = {
    "published": PUB,
    "development": "2.2.0-alpha.19",
    "certification": {"total": 3335, "failures": 0, "date": "2026-12-29",
                      "commit": "6de31c478346dc84e1fe9031a2a5816074cca59b"},
    "hashes": {
        "portix.iso": "a" * 64,
        f"portix-os-{PUB}-src.tar.gz": "b" * 64,
    },
    "sizes": {"portix.iso": "125.6 MB", f"portix-os-{PUB}-src.tar.gz": "9.1 MB"},
    "tokens": {"styles.css": "0123456789ab"},
}


class ParseTest(unittest.TestCase):
    def test_sha256sums(self):
        text = "a" * 64 + "  portix.iso\n" + "b" * 64 + " portix.vdi\nbasura\n"
        self.assertEqual(g.parse_sha256sums(text),
                         {"portix.iso": "a" * 64, "portix.vdi": "b" * 64})

    def test_leeme_sizes(self):
        text = "| `portix.iso` | 125.6 MB | Uso |\n| portix.vdi | 79.0 MB | Uso |\n"
        self.assertEqual(g.parse_leeme_sizes(text),
                         {"portix.iso": "125.6 MB", "portix.vdi": "79.0 MB"})


class CertDateTest(unittest.TestCase):
    def test_cert_date_format(self):
        self.assertEqual(g.cert_date_es("2026-12-29"), "29 dic 2026")
        self.assertEqual(g.cert_date_es("2026-01-05"), "5 ene 2026")

    def test_cert_date_invalid(self):
        self.assertEqual(g.cert_date_es(""), "")
        self.assertEqual(g.cert_date_es("2026-13-01"), "")
        self.assertEqual(g.cert_date_es("ayer"), "")


class RenderTest(unittest.TestCase):
    def test_versions_cert_and_token(self):
        html = ('<span>v9.9.9</span><p>Portix OS 9.9.9</p><strong>1111/1111/9</strong>'
                '<p>sin fallos en el commit 0123456.</p><strong>9.9.9-alpha.3</strong>'
                '<link href="/x/styles.css?v=deadbeef0000">')
        out = g.render(html, CTX)
        self.assertIn(f"<span>v{PUB}</span>", out)
        self.assertIn(f"Portix OS {PUB}", out)
        self.assertIn("3335/3335/0", out)
        self.assertIn("en el commit 6de31c4 (29 dic 2026).", out)
        self.assertIn("<strong>2.2.0-alpha.19</strong>", out)
        self.assertNotIn(f"{PUB}-alpha", out)
        self.assertIn("Terminal · Portix OS 2.2.0-alpha.19",
                      g.render("<figcaption>Terminal · Portix OS 2.2.0-alpha.3</figcaption>", CTX))
        self.assertIn("styles.css?v=0123456789ab", out)

    def test_artifact_card(self):
        html = ('<article class="artifact-card" data-artifact="portix.iso">'
                '<span class="note-label">Tamaño publicado · 1.0 MB</span><h3>viejo.iso</h3>'
                '<code class="hash-value">' + "0" * 64 + '</code>'
                '<button data-copy="' + "0" * 64 + '">Copiar</button></article>')
        out = g.render(html, CTX)
        self.assertIn("Tamaño publicado · 125.6 MB", out)
        self.assertIn("<h3>portix.iso</h3>", out)
        self.assertIn("a" * 64, out)
        self.assertNotIn("0" * 64, out)

    def test_source_name_version_placeholder(self):
        html = ('<article class="artifact-card" data-artifact="portix-os-{version}-src.tar.gz">'
                '<span class="note-label">Tamaño publicado · 1.0 MB</span><h3>portix-os-9.9.9-src.tar.gz</h3>'
                '<code class="hash-value">' + "0" * 64 + "</code></article>")
        out = g.render(html, CTX)
        self.assertIn("<h3>portix-os-2.1.1-src.tar.gz</h3>", out)
        self.assertIn("b" * 64, out)


if __name__ == "__main__":
    unittest.main()
