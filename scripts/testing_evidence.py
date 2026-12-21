#!/usr/bin/env python3
"""Utilidades para pruebas que dependen de evidencias históricas opcionales.

Las pruebas unitarias no deben fallar solo porque un clon no contiene registros
de una ejecución antigua. En una auditoría de evidencias se puede exigir su
presencia con ``PORTIX_REQUIRE_EVIDENCE=1``; entonces no se omite nada.
"""
from __future__ import annotations

import os
import unittest
from pathlib import Path


def con_evidencia(ruta: Path):
    """Decora una prueba de registro histórico.

    Por defecto la prueba se omite con un motivo visible si el registro no fue
    publicado. Con ``PORTIX_REQUIRE_EVIDENCE=1`` se ejecuta igualmente y el
    archivo ausente produce un error, como debe ocurrir en una auditoría
    estricta de evidencias.
    """
    if os.environ.get("PORTIX_REQUIRE_EVIDENCE") == "1":
        return lambda funcion: funcion
    return unittest.skipUnless(
        ruta.is_file(),
        f"evidencia histórica no incluida: {ruta.name}; "
        "use PORTIX_REQUIRE_EVIDENCE=1 para exigirla",
    )
