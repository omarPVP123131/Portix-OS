#!/usr/bin/env python3
"""Lee un módulo de Rust con todos sus submódulos, para las pruebas de anfitrión que buscan código.

T-261 partió `process/mod.rs`, `signals.rs` y `scheduler.rs` en submódulos. Las pruebas que buscan una
función o una constante en «el módulo» leen así el módulo entero, esté en el fichero que esté, y no
dependen de cómo se reparta en ficheros.

- `foo/mod.rs`: ese fichero y todos los `.rs` de `foo/` y de sus subcarpetas.
- `foo.rs`: ese fichero y todos los `.rs` de `foo/`, si existe.

El fichero pedido va primero y el resto en orden alfabético de ruta, así que el texto es estable.
"""
from pathlib import Path


def module_files(path: Path) -> list[Path]:
    """Los ficheros del módulo `path`: él primero y después sus submódulos."""
    path = Path(path)
    folder = path.parent if path.name == "mod.rs" else path.with_suffix("")
    children = sorted(f for f in folder.rglob("*.rs") if f != path) if folder.is_dir() else []
    return [path] + children


def read_module(path: Path) -> str:
    """El texto del módulo `path` con sus submódulos, separados por un salto de línea."""
    return "\n".join(f.read_text(encoding="utf-8") for f in module_files(path))
