#!/usr/bin/env python3
"""Lo que no corre en la CI se borra (RFC-0024, regla 11; T-222).

Tres comprobaciones, sin compilar nada:

1. **Rust:** cada `.rs` dentro de un crate (un directorio con `Cargo.toml`) lo alcanza su árbol de
   módulos: desde `src/main.rs`, `src/lib.rs`, `src/bin/*.rs`, `build.rs` y los `path` de
   `[[bin]]`/`[lib]`, siguiendo `mod x;` (con `#[path = "…"]`) e `include!("…")`. Un `.rs` que
   ningún `mod` declara no se compila: falla.
2. **Guiones y fuentes** (`.py`, `.sh`, `.ps1`, `.c`, `.cpp`, `.java`, `.asm`, `.gdb`, `.rs`
   sueltos, `Makefile`): cada uno lo alcanza la CI. Las raíces son los workflows de
   `.github/workflows/`; de cada fichero alcanzado se siguen, sin sus comentarios, las rutas y los
   nombres de fichero que cita y los `import` de los módulos de `scripts/`. `check_repo.py` lanza
   `unittest discover -s scripts -p test_*.py`: alcanzado él, lo están las pruebas de `scripts/`.
   Lo que nada alcanza falla, salvo que esté en `scripts/live_code_exceptions.txt` con su
   motivo (una excepción `.py` tiene que compilar al menos). Un documento que nombra un fichero no
   lo ejecuta (los `.md` no propagan), y los inventarios (`INVENTORIES`) tampoco.
3. **Pruebas que corren:** cada `scripts/test_*.py` define al menos una clase de `unittest.TestCase`.
   `unittest discover` importa el fichero y corre sus clases; uno sin clases no corre nada aunque
   lo «alcance» la CI (así estaban tres pruebas de T-033 hasta T-217, con su `main()` que nadie
   llamaba, y una cuarta que compilaba al importarse).

Fuera de las dos: `legacy/` (archivo, con su README), `userland/linux-gui/` (código de terceros) y
`docs/` (evidencias: reproducen una medida citada en un documento; no son código del sistema).

Uso: python3 scripts/live_code.py             # comprueba (en check_repo.py)
     python3 scripts/live_code.py --report   # además, qué alcanza qué
"""
from __future__ import annotations

import ast
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXCEPTIONS = ROOT / "scripts" / "live_code_exceptions.txt"

# Fuera de las comprobaciones, con su motivo.
OUTSIDE = {
    "legacy/": "archivo histórico con README; nada lo compila (regla 11)",
    "userland/linux-gui/": "código de terceros (pregunta 3 de RFC-0024)",
    "docs/": "evidencias de tickets: reproducen una medida citada; no son código del sistema",
}

EXT_SCRIPT = {".py", ".sh", ".ps1", ".c", ".cpp", ".java", ".asm", ".gdb", ".rs", ".S", ".s"}
NAMES_SCRIPT = {"Makefile"}
# Solo propaga lo que se ejecuta o lo lee un guion como configuración: un documento que nombra
# un fichero no lo ejecuta.
EXT_PROPAGATES = EXT_SCRIPT | {".yml", ".yaml", ".toml", ".json"}
# Inventarios: nombran ficheros para comprobarlos, no los usan (repo_c compila cada .c solo
# para ver sus avisos; esa compilación no hace que el .c corra en ninguna parte).
INVENTORIES = {"scripts/repo_c.py", "scripts/test_repo_c.py", "scripts/live_code.py"}


def files() -> list[str]:
    output = subprocess.run(["git", "ls-files"], cwd=ROOT, capture_output=True, text=True,
                            check=True).stdout.splitlines()
    return [f for f in output if (ROOT / f).is_file()]


def outside(f: str) -> bool:
    return any(f.startswith(p) for p in OUTSIDE)


# ── 1. Rust: árbol de módulos ─────────────────────────────────────────────────────────

RE_MOD = re.compile(r"((?:#\[[^\]]*\]\s*)*)(?<![\w#])(?:pub(?:\([^)]*\))?\s+)?mod\s+(?:r#)?(\w+)\s*;")
RE_INCLUDE = re.compile(r"include!\s*\(\s*(?:concat!\s*\([^)]*\)|\"([^\"]+)\")")
RE_PATH_ATTR = re.compile(r"#\[path\s*=\s*\"([^\"]+)\"\]")


def _without_comments_rs(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def _mods(text: str):
    """(nombre, path) de cada `mod x;`, también varios en una línea; sus atributos (`#[path]`,
    `#[cfg]`) pueden ir delante, en la misma línea o en las anteriores."""
    for m in RE_MOD.finditer(_without_comments_rs(text)):
        pm = RE_PATH_ATTR.search(m.group(1) or "")
        yield m.group(2), (pm.group(1) if pm else None)


def _roots_crate(cargo: Path) -> list[Path]:
    d = cargo.parent
    roots = [d / "src" / "main.rs", d / "src" / "lib.rs", d / "build.rs"]
    roots += sorted((d / "src" / "bin").glob("*.rs")) if (d / "src" / "bin").is_dir() else []
    text = cargo.read_text(encoding="utf-8", errors="replace")
    for m in re.finditer(r"^\s*path\s*=\s*\"([^\"]+\.rs)\"", text, re.M):
        roots.append(d / m.group(1))
    m = re.search(r"^\s*build\s*=\s*\"([^\"]+)\"", text, re.M)
    if m:
        roots.append(d / m.group(1))
    return [r for r in roots if r.is_file()]


def reached_rust(cargo: Path) -> set[Path]:
    seen: set[Path] = set()
    pending = _roots_crate(cargo)
    while pending:
        f = pending.pop().resolve()
        if f in seen or not f.is_file():
            continue
        seen.add(f)
        text = f.read_text(encoding="utf-8", errors="replace")
        # Directorio de los submódulos: el del fichero si es main/lib/mod.rs o una raíz;
        # si no, uno con el nombre del fichero (foo.rs -> foo/).
        is_root = f.name in ("main.rs", "lib.rs", "mod.rs", "build.rs") or f.parent.name == "bin"
        base = f.parent if is_root else f.parent / f.stem
        for name, path in _mods(text):
            if path:
                pending.append(f.parent / path)
                continue
            for c in (base / f"{name}.rs", base / name / "mod.rs"):
                if c.is_file():
                    pending.append(c)
                    break
        for m in RE_INCLUDE.finditer(_without_comments_rs(text)):
            if m.group(1):
                pending.append(f.parent / m.group(1))
    return seen


def check_rust(all_items: list[str]) -> tuple[list[str], dict[str, str]]:
    """(.rs de un crate que nada declara, {crate: Cargo.toml} de cada .rs alcanzado)."""
    charges = sorted(ROOT / f for f in all_items if f.endswith("Cargo.toml") and not outside(f))
    inside: dict[str, Path] = {}
    reached: set[Path] = set()
    for cargo in charges:
        reached |= reached_rust(cargo)
        d = cargo.parent
        for f in all_items:
            if f.endswith(".rs") and (ROOT / f).resolve().is_relative_to(d.resolve()):
                # El crate más interno manda (un crate dentro de otro).
                prev = inside.get(f)
                if prev is None or len(str(d)) > len(str(prev)):
                    inside[f] = d
    orphans = sorted(f for f, d in inside.items()
                       if not outside(f) and (ROOT / f).resolve() not in reached)
    return orphans, {f: str(d.relative_to(ROOT)) for f, d in inside.items()}


# ── 2. Guiones: lo que alcanza la CI ─────────────────────────────────────────────────

def _without_comments(f: str, text: str) -> str:
    suf = Path(f).suffix
    if suf in (".py", ".sh", ".yml", ".yaml", ".ps1", ".toml") or Path(f).name == "Makefile":
        lines = []
        for line in text.splitlines():
            s = line.lstrip()
            if s.startswith("#") and not s.startswith("#!"):
                continue
            # Comentario al final de la línea (aproximado: ` #` fuera de comillas simples).
            cut = re.search(r"\s#\s", line)
            if cut and line[:cut.start()].count('"') % 2 == 0 and line[:cut.start()].count("'") % 2 == 0:
                line = line[:cut.start()]
            lines.append(line)
        return "\n".join(lines)
    if suf in (".rs", ".c", ".cpp", ".java", ".h"):
        return _without_comments_rs(text)
    return text


RE_FROM = re.compile(r"^\s*from\s+([\w.]+)\s+import\s+(\([^)]*\)|[^\n]+)", re.M)
RE_IMPORT = re.compile(r"^\s*import\s+([^\n]+)", re.M)


def _imported_modules(text: str) -> set[str]:
    """Primer nombre de cada módulo importado; con el paquete `scripts` (`from scripts import a`,
    `import scripts.a`) también el módulo de dentro, que es el fichero `scripts/a.py`."""
    mods: set[str] = set()

    def names(items: str) -> list[str]:
        items = items.strip().strip("()")
        return [n.split()[0] for n in re.split(r"[,\n]", items) if n.split() and n.split()[0] != "\\"]

    for m in RE_FROM.finditer(text):
        parts = m.group(1).split(".")
        mods.add(parts[0])
        if parts[0] == "scripts":
            if len(parts) > 1:
                mods.add(parts[1])
            else:
                mods.update(names(m.group(2)))
    for m in RE_IMPORT.finditer(text):
        for n in names(m.group(1)):
            parts = n.split(".")
            mods.add(parts[0])
            if parts[0] == "scripts" and len(parts) > 1:
                mods.add(parts[1])
    return mods


def _package_files(f: str, text: str, known: set[str]) -> set[str]:
    """Ficheros de los paquetes de `scripts/` que importa `f` (T-271): `from .config import x`,
    `from . import state`, `from ..image_paths import y` y `from builder import cli`."""
    try:
        tree = ast.parse(text)
    except SyntaxError:
        return set()
    found: set[str] = set()

    def descend(parts: list[str], start: Path) -> Path | None:
        """Sigue `a.b.c` desde `start`: añade cada `__init__.py` y el módulo final; devuelve el
        directorio del último paquete (None si acabó en un módulo o no existe)."""
        directory = start
        for part in parts:
            module, package = directory / f"{part}.py", directory / part / "__init__.py"
            if module.as_posix() in known:
                found.add(module.as_posix())
                return None
            if package.as_posix() not in known:
                return None
            found.add(package.as_posix())
            directory = directory / part
        return directory

    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                parts = alias.name.split(".")
                descend(parts[1:] if parts[0] == "scripts" else parts, Path("scripts"))
        elif isinstance(node, ast.ImportFrom):
            parts = node.module.split(".") if node.module else []
            start = Path(f).parent
            for _ in range(max(node.level - 1, 0)):
                start = start.parent
            if not node.level:
                start = Path("scripts")
                parts = parts[1:] if parts[:1] == ["scripts"] else parts
            package = descend(parts, start) if parts else start
            if package is not None:
                for alias in node.names:
                    module = package / f"{alias.name}.py"
                    if module.as_posix() in known:
                        found.add(module.as_posix())
    return found


def reached_scripts(all_items: list[str]) -> tuple[set[str], dict[str, str]]:
    by_name: dict[str, list[str]] = {}
    for f in all_items:
        by_name.setdefault(Path(f).name, []).append(f)
    modules_py = {Path(f).stem: f for f in all_items
                  if f.startswith("scripts/") and f.endswith(".py") and f.count("/") == 1}
    roots = [f for f in all_items if f.startswith(".github/workflows/")]
    known_files = set(all_items)
    reached: dict[str, str] = {f: "raíz" for f in roots}
    pending = list(roots)
    re_path = re.compile(r"[A-Za-z0-9_.\-/]+")
    while pending:
        f = pending.pop()
        if (Path(f).suffix not in EXT_PROPAGATES and Path(f).name not in NAMES_SCRIPT) or f in INVENTORIES:
            continue
        try:
            text = _without_comments(f, (ROOT / f).read_text(encoding="utf-8", errors="replace"))
        except OSError:
            continue
        new: set[str] = set()
        for tok in set(re_path.findall(text)):
            tok = tok.strip("./") if tok.startswith("./") else tok
            if tok in reached:
                continue
            if "/" in tok:
                # Ruta: exacta desde la raíz o desde el directorio del fichero.
                for c in (tok, str((Path(f).parent / tok)).replace("\\", "/")):
                    c = str(Path(c))
                    if c in by_name.get(Path(c).name, []):
                        new.add(c)
                # Sufijo de ruta (p. ej. "guest_probes/t005_threads.c").
                for c in by_name.get(Path(tok).name, []):
                    if c.endswith("/" + tok) or c == tok:
                        new.add(c)
            elif "." in tok and tok in by_name:
                # Nombre de fichero suelto: vale si es único en el repo o está junto al que lo cita.
                cands = by_name[tok]
                near = [c for c in cands if Path(c).parent == Path(f).parent]
                if len(cands) == 1:
                    new.add(cands[0])
                elif near:
                    new.update(near)
        if f.endswith(".py"):
            for mod in _imported_modules(text):
                if mod == "scripts" and "scripts/__init__.py" in by_name.get("__init__.py", []):
                    new.add("scripts/__init__.py")
                elif mod in modules_py:
                    new.add(modules_py[mod])
            new |= _package_files(f, (ROOT / f).read_text(encoding="utf-8", errors="replace"), known_files)
            if "unittest" in text and "discover" in text and "test_*.py" in text:
                new.update(c for c in all_items if re.fullmatch(r"scripts/test_[^/]*\.py", c))
        for n in new:
            if n not in reached:
                reached[n] = f
                pending.append(n)
    return set(reached), reached


def is_script(f: str) -> bool:
    return Path(f).suffix in EXT_SCRIPT or Path(f).name in NAMES_SCRIPT


def read_exceptions() -> dict[str, str]:
    exc: dict[str, str] = {}
    if not EXCEPTIONS.is_file():
        return exc
    for n, line in enumerate(EXCEPTIONS.read_text(encoding="utf-8").splitlines(), 1):
        s = line.strip()
        if not s or s.startswith("#"):
            continue
        path, _, reason = s.partition(" ")
        exc[path] = reason.strip()
    return exc


def tests_without_cases(all_items: list[str]) -> list[str]:
    """Los `scripts/test_*.py` sin ninguna clase que herede (directa o indirectamente, dentro del
    fichero) de algo llamado `…TestCase`: `unittest discover` los importa y no corre nada."""
    res = []
    for f in all_items:
        if not re.fullmatch(r"scripts/test_[^/]*\.py", f):
            continue
        try:
            tree = ast.parse((ROOT / f).read_text(encoding="utf-8"), f)
        except SyntaxError:
            res.append(f)
            continue
        classes = {c.name: c for c in ast.walk(tree) if isinstance(c, ast.ClassDef)}

        def is_case(c, seen=()):
            for b in c.bases:
                name = b.attr if isinstance(b, ast.Attribute) else getattr(b, "id", "")
                if name.endswith("TestCase"):
                    return True
                if name in classes and name not in seen and is_case(classes[name], seen + (name,)):
                    return True
            return False

        if not any(is_case(c) for c in classes.values()):
            res.append(f)
    return res


def check(report: bool = False) -> list[str]:
    all_items = files()
    errors: list[str] = []
    orphans, crate_of = check_rust(all_items)
    for f in orphans:
        errors.append(f"{f}: ningún `mod` lo declara en el crate {crate_of[f]} (no se compila)")
    alive, origin = reached_scripts(all_items)
    exc = read_exceptions()
    for path, reason in exc.items():
        if not reason:
            errors.append(f"{EXCEPTIONS.relative_to(ROOT)}: «{path}» sin motivo")
        if not (ROOT / path).exists():
            errors.append(f"{EXCEPTIONS.relative_to(ROOT)}: «{path}» no existe")
        elif path in alive and not path.endswith("/"):
            errors.append(f"{EXCEPTIONS.relative_to(ROOT)}: «{path}» ya lo alcanza la CI (sobra)")
        elif path.endswith(".py"):
            # Lo que la CI no ejecuta al menos tiene que compilar: que no se pudra sin que se vea.
            try:
                compile((ROOT / path).read_text(encoding="utf-8"), path, "exec")
            except SyntaxError as e:
                errors.append(f"{path}:{e.lineno}: excepción que no compila: {e.msg}")
    for f in all_items:
        if outside(f) or not is_script(f) or f in alive:
            continue
        if f in crate_of:  # los .rs de un crate los mira la parte 1
            continue
        if f in exc or any(r.endswith("/") and f.startswith(r) for r in exc):
            continue
        errors.append(f"{f}: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o "
                       f"ponlo en {EXCEPTIONS.relative_to(ROOT)} con su motivo)")
    for f in tests_without_cases(all_items):
        errors.append(f"{f}: no define ninguna clase de unittest.TestCase: `unittest discover` lo "
                       "importa y no corre nada (pon sus pruebas en una clase)")
    if report:
        for f in sorted(alive):
            if is_script(f) and f not in crate_of:
                print(f"  vivo  {f}  <- {origin[f]}")
    return errors


def main() -> int:
    report = "--report" in sys.argv
    errors = check(report)
    for e in errors:
        print(f"[FAIL] {e}")
    if errors:
        return 1
    print("[PASS] Código vivo: cada .rs lo declara su crate, cada guion lo alcanza la CI o tiene motivo "
          "y cada test_*.py tiene pruebas que corren")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
