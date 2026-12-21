"""Las fuentes de /bin/test_posix, en el orden en que corren (T-270).

`test_posix` era un solo `main.rs`; desde T-270 está partido en `src/main.rs`, `src/suite/` (las
pruebas, en el orden en que `main` las llama, que es el de `suite/mod.rs`) y `src/helpers/` (las
sondas y los datos que comparten). Los guiones que leían `main.rs` entero leen ahora `text()`: los
ficheros seguidos en ese orden, que es el código de antes con la cabecera de cada fichero nuevo.
`locate()` traduce una línea del texto unido a su fichero y su línea.
"""
import re
from functools import lru_cache
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SRC_REL = Path("userland/bin/test_posix/src")


def _declared(mod_rs: Path) -> list[str]:
    text = mod_rs.read_text(encoding="utf-8")
    return re.findall(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;", text, re.M)


def files(root: Path = ROOT) -> list[Path]:
    """main.rs, las pruebas en el orden de `suite/mod.rs` y las sondas en el de `helpers/mod.rs`."""
    src = Path(root) / SRC_REL
    out = [src / "main.rs"]
    for sub in ("suite", "helpers"):
        mod_rs = src / sub / "mod.rs"
        if mod_rs.exists():
            out += [src / sub / f"{name}.rs" for name in _declared(mod_rs)]
    return out


def text(root: Path = ROOT) -> str:
    """Todas las fuentes seguidas, separadas por un salto de línea."""
    return "\n".join(p.read_text(encoding="utf-8", errors="replace").rstrip("\n") for p in files(root)) + "\n"


@lru_cache(maxsize=4)
def _sizes(root: str) -> tuple[tuple[Path, int], ...]:
    return tuple((p.relative_to(Path(root)), len(p.read_text(encoding="utf-8", errors="replace").rstrip("\n").split("\n")))
                 for p in files(Path(root)))


def locate(line: int, root: Path = ROOT) -> tuple[Path, int]:
    """(fichero relativo a la raíz, línea) de la línea `line` (desde 1) de `text()`."""
    rest = line
    for rel, n in _sizes(str(root)):
        if rest <= n:
            return rel, rest
        rest -= n
    raise ValueError(f"línea {line} fuera de las fuentes de test_posix")
