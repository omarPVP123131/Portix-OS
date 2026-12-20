#!/usr/bin/env python3
"""Preversiones publicadas por la CI (T-232): el job `release` de build.yml.

Comprueba que la publicación automática sigue atada a la certificación completa, que solo
etiqueta alphas y rc de master, y que nunca mueve un tag que ya existe en otro commit.
"""
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKFLOW = (ROOT / ".github/workflows/build.yml").read_text(encoding="utf-8")
RELEASE = WORKFLOW[WORKFLOW.index("\n  release:"):]


class AutoAlpha(unittest.TestCase):
    def test_release_waits_for_certification(self):
        self.assertIn("needs: [repositorio, imagenes, certificacion, iso, sin-base]", RELEASE)

    def test_only_master_with_full_suite(self):
        auto = next(line for line in WORKFLOW.splitlines() if line.strip().startswith("ALPHA_AUTO:"))
        self.assertIn("github.ref == 'refs/heads/master'", auto)
        self.assertIn("[suite completa]", auto)
        self.assertIn("inputs.tag == ''", auto)
        self.assertNotIn("pull_request", auto)

    def test_only_prereleases_are_tagged(self):
        step = RELEASE[RELEASE.index("id: tag"):RELEASE.index("Crear o actualizar el GitHub Release")]
        self.assertIn("*-alpha.*|*-rc.*)", step)
        self.assertIn("versión final", step)
        # El tag se crea en el commit certificado, y uno que ya existe en otro commit no se toca.
        self.assertIn('object="$GITHUB_SHA"', step)
        self.assertIn('[ "$EXISTE" = "$GITHUB_SHA" ]', step)
        self.assertIn("ya está publicada", step)

    def test_publish_uses_the_chosen_tag(self):
        self.assertIn("if: steps.tag.outputs.tag != ''", RELEASE)
        self.assertIn('TAG="${{ steps.tag.outputs.tag }}"', RELEASE)
        self.assertIn("--verify-tag $PRE", RELEASE)


if __name__ == "__main__":
    unittest.main()
