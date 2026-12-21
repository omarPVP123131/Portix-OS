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
   Lo que nada alcanza falla, salvo que esté en `scripts/codigo_vivo_excepciones.txt` con su
   motivo (una excepción `.py` tiene que compilar al menos). Un documento que nombra un fichero no
   lo ejecuta (los `.md` no propagan), y los inventarios (`INVENTARIOS`) tampoco.
3. **Pruebas que corren:** cada `scripts/test_*.py` define al menos una clase de `unittest.TestCase`.
   `unittest discover` importa el fichero y corre sus clases; uno sin clases no corre nada aunque
   lo «alcance» la CI (así estaban tres pruebas de T-033 hasta T-217, con su `main()` que nadie
   llamaba, y una cuarta que compilaba al importarse).

Fuera de las dos: `legacy/` (archivo, con su README), `userland/linux-gui/` (código de terceros) y
`docs/` (evidencias: reproducen una medida citada en un documento; no son código del sistema).

Uso: python3 scripts/codigo_vivo.py             # comprueba (en check_repo.py)
     python3 scripts/codigo_vivo.py --informe   # además, qué alcanza qué
"""
from __future__ import annotations

import ast
import re
import subprocess
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
EXCEPCIONES = RAIZ / "scripts" / "codigo_vivo_excepciones.txt"

# Fuera de las comprobaciones, con su motivo.
FUERA = {
    "legacy/": "archivo histórico con README; nada lo compila (regla 11)",
    "userland/linux-gui/": "código de terceros (pregunta 3 de RFC-0024)",
    "docs/": "evidencias de tickets: reproducen una medida citada; no son código del sistema",
}

EXT_GUION = {".py", ".sh", ".ps1", ".c", ".cpp", ".java", ".asm", ".gdb", ".rs", ".S", ".s"}
NOMBRES_GUION = {"Makefile"}
# Solo propaga lo que se ejecuta o lo lee un guion como configuración: un documento que nombra
# un fichero no lo ejecuta.
EXT_PROPAGA = EXT_GUION | {".yml", ".yaml", ".toml", ".json"}
# Inventarios: nombran ficheros para comprobarlos, no los usan (c_del_repo compila cada .c solo
# para ver sus avisos; esa compilación no hace que el .c corra en ninguna parte).
INVENTARIOS = {"scripts/c_del_repo.py", "scripts/test_c_del_repo.py", "scripts/codigo_vivo.py"}


def ficheros() -> list[str]:
    salida = subprocess.run(["git", "ls-files"], cwd=RAIZ, capture_output=True, text=True,
                            check=True).stdout.splitlines()
    return [f for f in salida if (RAIZ / f).is_file()]


def fuera(f: str) -> bool:
    return any(f.startswith(p) for p in FUERA)


# ── 1. Rust: árbol de módulos ─────────────────────────────────────────────────────────

RE_MOD = re.compile(r"((?:#\[[^\]]*\]\s*)*)(?<![\w#])(?:pub(?:\([^)]*\))?\s+)?mod\s+(?:r#)?(\w+)\s*;")
RE_INCLUDE = re.compile(r"include!\s*\(\s*(?:concat!\s*\([^)]*\)|\"([^\"]+)\")")
RE_PATH_ATTR = re.compile(r"#\[path\s*=\s*\"([^\"]+)\"\]")


def _sin_comentarios_rs(texto: str) -> str:
    texto = re.sub(r"/\*.*?\*/", "", texto, flags=re.S)
    return re.sub(r"//[^\n]*", "", texto)


def _mods(texto: str):
    """(nombre, path) de cada `mod x;`, también varios en una línea; sus atributos (`#[path]`,
    `#[cfg]`) pueden ir delante, en la misma línea o en las anteriores."""
    for m in RE_MOD.finditer(_sin_comentarios_rs(texto)):
        pm = RE_PATH_ATTR.search(m.group(1) or "")
        yield m.group(2), (pm.group(1) if pm else None)


def _raices_crate(cargo: Path) -> list[Path]:
    d = cargo.parent
    raices = [d / "src" / "main.rs", d / "src" / "lib.rs", d / "build.rs"]
    raices += sorted((d / "src" / "bin").glob("*.rs")) if (d / "src" / "bin").is_dir() else []
    texto = cargo.read_text(encoding="utf-8", errors="replace")
    for m in re.finditer(r"^\s*path\s*=\s*\"([^\"]+\.rs)\"", texto, re.M):
        raices.append(d / m.group(1))
    m = re.search(r"^\s*build\s*=\s*\"([^\"]+)\"", texto, re.M)
    if m:
        raices.append(d / m.group(1))
    return [r for r in raices if r.is_file()]


def rust_alcanzado(cargo: Path) -> set[Path]:
    vistos: set[Path] = set()
    pendientes = _raices_crate(cargo)
    while pendientes:
        f = pendientes.pop().resolve()
        if f in vistos or not f.is_file():
            continue
        vistos.add(f)
        texto = f.read_text(encoding="utf-8", errors="replace")
        # Directorio de los submódulos: el del fichero si es main/lib/mod.rs o una raíz;
        # si no, uno con el nombre del fichero (foo.rs -> foo/).
        es_raiz = f.name in ("main.rs", "lib.rs", "mod.rs", "build.rs") or f.parent.name == "bin"
        base = f.parent if es_raiz else f.parent / f.stem
        for nombre, ruta in _mods(texto):
            if ruta:
                pendientes.append(f.parent / ruta)
                continue
            for c in (base / f"{nombre}.rs", base / nombre / "mod.rs"):
                if c.is_file():
                    pendientes.append(c)
                    break
        for m in RE_INCLUDE.finditer(_sin_comentarios_rs(texto)):
            if m.group(1):
                pendientes.append(f.parent / m.group(1))
    return vistos


def comprobar_rust(todos: list[str]) -> tuple[list[str], dict[str, str]]:
    """(.rs de un crate que nada declara, {crate: Cargo.toml} de cada .rs alcanzado)."""
    cargos = sorted(RAIZ / f for f in todos if f.endswith("Cargo.toml") and not fuera(f))
    dentro: dict[str, Path] = {}
    alcanzados: set[Path] = set()
    for cargo in cargos:
        alcanzados |= rust_alcanzado(cargo)
        d = cargo.parent
        for f in todos:
            if f.endswith(".rs") and (RAIZ / f).resolve().is_relative_to(d.resolve()):
                # El crate más interno manda (un crate dentro de otro).
                prev = dentro.get(f)
                if prev is None or len(str(d)) > len(str(prev)):
                    dentro[f] = d
    huerfanos = sorted(f for f, d in dentro.items()
                       if not fuera(f) and (RAIZ / f).resolve() not in alcanzados)
    return huerfanos, {f: str(d.relative_to(RAIZ)) for f, d in dentro.items()}


# ── 2. Guiones: lo que alcanza la CI ─────────────────────────────────────────────────

def _sin_comentarios(f: str, texto: str) -> str:
    suf = Path(f).suffix
    if suf in (".py", ".sh", ".yml", ".yaml", ".ps1", ".toml") or Path(f).name == "Makefile":
        lineas = []
        for linea in texto.splitlines():
            s = linea.lstrip()
            if s.startswith("#") and not s.startswith("#!"):
                continue
            # Comentario al final de la línea (aproximado: ` #` fuera de comillas simples).
            corte = re.search(r"\s#\s", linea)
            if corte and linea[:corte.start()].count('"') % 2 == 0 and linea[:corte.start()].count("'") % 2 == 0:
                linea = linea[:corte.start()]
            lineas.append(linea)
        return "\n".join(lineas)
    if suf in (".rs", ".c", ".cpp", ".java", ".h"):
        return _sin_comentarios_rs(texto)
    return texto


RE_FROM = re.compile(r"^\s*from\s+([\w.]+)\s+import\s+(\([^)]*\)|[^\n]+)", re.M)
RE_IMPORT = re.compile(r"^\s*import\s+([^\n]+)", re.M)


def _modulos_importados(texto: str) -> set[str]:
    """Primer nombre de cada módulo importado; con el paquete `scripts` (`from scripts import a`,
    `import scripts.a`) también el módulo de dentro, que es el fichero `scripts/a.py`."""
    mods: set[str] = set()

    def nombres(lista: str) -> list[str]:
        lista = lista.strip().strip("()")
        return [n.split()[0] for n in re.split(r"[,\n]", lista) if n.split() and n.split()[0] != "\\"]

    for m in RE_FROM.finditer(texto):
        partes = m.group(1).split(".")
        mods.add(partes[0])
        if partes[0] == "scripts":
            if len(partes) > 1:
                mods.add(partes[1])
            else:
                mods.update(nombres(m.group(2)))
    for m in RE_IMPORT.finditer(texto):
        for n in nombres(m.group(1)):
            partes = n.split(".")
            mods.add(partes[0])
            if partes[0] == "scripts" and len(partes) > 1:
                mods.add(partes[1])
    return mods


def _package_files(f: str, text: str, known: set[str]) -> set[str]:
    """Ficheros de los paquetes de `scripts/` que importa `f` (T-271): `from .config import x`,
    `from . import state`, `from ..rutas_imagenes import y` y `from builder import cli`."""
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


def guiones_alcanzados(todos: list[str]) -> tuple[set[str], dict[str, str]]:
    por_nombre: dict[str, list[str]] = {}
    for f in todos:
        por_nombre.setdefault(Path(f).name, []).append(f)
    modulos_py = {Path(f).stem: f for f in todos
                  if f.startswith("scripts/") and f.endswith(".py") and f.count("/") == 1}
    raices = [f for f in todos if f.startswith(".github/workflows/")]
    known_files = set(todos)
    alcanzado: dict[str, str] = {f: "raíz" for f in raices}
    pendientes = list(raices)
    re_ruta = re.compile(r"[A-Za-z0-9_.\-/]+")
    while pendientes:
        f = pendientes.pop()
        if (Path(f).suffix not in EXT_PROPAGA and Path(f).name not in NOMBRES_GUION) or f in INVENTARIOS:
            continue
        try:
            texto = _sin_comentarios(f, (RAIZ / f).read_text(encoding="utf-8", errors="replace"))
        except OSError:
            continue
        nuevos: set[str] = set()
        for tok in set(re_ruta.findall(texto)):
            tok = tok.strip("./") if tok.startswith("./") else tok
            if tok in alcanzado:
                continue
            if "/" in tok:
                # Ruta: exacta desde la raíz o desde el directorio del fichero.
                for c in (tok, str((Path(f).parent / tok)).replace("\\", "/")):
                    c = str(Path(c))
                    if c in por_nombre.get(Path(c).name, []):
                        nuevos.add(c)
                # Sufijo de ruta (p. ej. "sondas/t005_hilos.c").
                for c in por_nombre.get(Path(tok).name, []):
                    if c.endswith("/" + tok) or c == tok:
                        nuevos.add(c)
            elif "." in tok and tok in por_nombre:
                # Nombre de fichero suelto: vale si es único en el repo o está junto al que lo cita.
                cands = por_nombre[tok]
                cerca = [c for c in cands if Path(c).parent == Path(f).parent]
                if len(cands) == 1:
                    nuevos.add(cands[0])
                elif cerca:
                    nuevos.update(cerca)
        if f.endswith(".py"):
            for mod in _modulos_importados(texto):
                if mod == "scripts" and "scripts/__init__.py" in por_nombre.get("__init__.py", []):
                    nuevos.add("scripts/__init__.py")
                elif mod in modulos_py:
                    nuevos.add(modulos_py[mod])
            nuevos |= _package_files(f, (RAIZ / f).read_text(encoding="utf-8", errors="replace"), known_files)
            if "unittest" in texto and "discover" in texto and "test_*.py" in texto:
                nuevos.update(c for c in todos if re.fullmatch(r"scripts/test_[^/]*\.py", c))
        for n in nuevos:
            if n not in alcanzado:
                alcanzado[n] = f
                pendientes.append(n)
    return set(alcanzado), alcanzado


def es_guion(f: str) -> bool:
    return Path(f).suffix in EXT_GUION or Path(f).name in NOMBRES_GUION


def leer_excepciones() -> dict[str, str]:
    exc: dict[str, str] = {}
    if not EXCEPCIONES.is_file():
        return exc
    for n, linea in enumerate(EXCEPCIONES.read_text(encoding="utf-8").splitlines(), 1):
        s = linea.strip()
        if not s or s.startswith("#"):
            continue
        ruta, _, motivo = s.partition(" ")
        exc[ruta] = motivo.strip()
    return exc


def pruebas_sin_casos(todos: list[str]) -> list[str]:
    """Los `scripts/test_*.py` sin ninguna clase que herede (directa o indirectamente, dentro del
    fichero) de algo llamado `…TestCase`: `unittest discover` los importa y no corre nada."""
    res = []
    for f in todos:
        if not re.fullmatch(r"scripts/test_[^/]*\.py", f):
            continue
        try:
            arbol = ast.parse((RAIZ / f).read_text(encoding="utf-8"), f)
        except SyntaxError:
            res.append(f)
            continue
        clases = {c.name: c for c in ast.walk(arbol) if isinstance(c, ast.ClassDef)}

        def es_caso(c, vistos=()):
            for b in c.bases:
                nombre = b.attr if isinstance(b, ast.Attribute) else getattr(b, "id", "")
                if nombre.endswith("TestCase"):
                    return True
                if nombre in clases and nombre not in vistos and es_caso(clases[nombre], vistos + (nombre,)):
                    return True
            return False

        if not any(es_caso(c) for c in clases.values()):
            res.append(f)
    return res


def comprobar(informe: bool = False) -> list[str]:
    todos = ficheros()
    errores: list[str] = []
    huerfanos, crate_de = comprobar_rust(todos)
    for f in huerfanos:
        errores.append(f"{f}: ningún `mod` lo declara en el crate {crate_de[f]} (no se compila)")
    vivos, origen = guiones_alcanzados(todos)
    exc = leer_excepciones()
    for ruta, motivo in exc.items():
        if not motivo:
            errores.append(f"{EXCEPCIONES.relative_to(RAIZ)}: «{ruta}» sin motivo")
        if not (RAIZ / ruta).exists():
            errores.append(f"{EXCEPCIONES.relative_to(RAIZ)}: «{ruta}» no existe")
        elif ruta in vivos and not ruta.endswith("/"):
            errores.append(f"{EXCEPCIONES.relative_to(RAIZ)}: «{ruta}» ya lo alcanza la CI (sobra)")
        elif ruta.endswith(".py"):
            # Lo que la CI no ejecuta al menos tiene que compilar: que no se pudra sin que se vea.
            try:
                compile((RAIZ / ruta).read_text(encoding="utf-8"), ruta, "exec")
            except SyntaxError as e:
                errores.append(f"{ruta}:{e.lineno}: excepción que no compila: {e.msg}")
    for f in todos:
        if fuera(f) or not es_guion(f) or f in vivos:
            continue
        if f in crate_de:  # los .rs de un crate los mira la parte 1
            continue
        if f in exc or any(r.endswith("/") and f.startswith(r) for r in exc):
            continue
        errores.append(f"{f}: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o "
                       f"ponlo en {EXCEPCIONES.relative_to(RAIZ)} con su motivo)")
    for f in pruebas_sin_casos(todos):
        errores.append(f"{f}: no define ninguna clase de unittest.TestCase: `unittest discover` lo "
                       "importa y no corre nada (pon sus pruebas en una clase)")
    if informe:
        for f in sorted(vivos):
            if es_guion(f) and f not in crate_de:
                print(f"  vivo  {f}  <- {origen[f]}")
    return errores


def main() -> int:
    informe = "--informe" in sys.argv
    errores = comprobar(informe)
    for e in errores:
        print(f"[FAIL] {e}")
    if errores:
        return 1
    print("[PASS] Código vivo: cada .rs lo declara su crate, cada guion lo alcanza la CI o tiene motivo "
          "y cada test_*.py tiene pruebas que corren")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
