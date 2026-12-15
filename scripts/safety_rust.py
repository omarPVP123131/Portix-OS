"""Bloques `unsafe` de un árbol Rust y su comentario `// SAFETY:` (RFC-0024, regla 7; T-214).

Lo usa `scripts/verificar_reglas.py`. Sin dependencias: un analizador léxico mínimo que
blanquea cadenas, caracteres y comentarios (conservando las posiciones) para encontrar los
`unsafe { … }` y los `unsafe impl` de verdad, no los que salen en un texto o un comentario.

- **Identidad de un bloque:** el hash del texto entero del bloque, con los espacios
  normalizados. Cambiar una línea dentro del bloque lo convierte en otro bloque (se ha tocado);
  moverlo de sitio o de fichero, no.
- **Documentado:** encima de la línea del `unsafe` hay un grupo seguido de líneas de
  comentario (o atributos) y alguna dice `SAFETY:`. Es la forma que acepta
  `clippy::undocumented_unsafe_blocks`, que la CI pasa en los módulos sin deuda.
"""
from __future__ import annotations

import hashlib
import re
from dataclasses import dataclass
from pathlib import Path

LINT = "clippy::undocumented_unsafe_blocks"


@dataclass(frozen=True)
class Bloque:
    fichero: str      # relativo a la raíz del repo, con '/'
    linea: int        # 1-based, la del `unsafe`
    clase: str        # "bloque" | "impl"
    huella: str       # sha256 del texto normalizado, 16 hex
    resumen: str      # primera línea, recortada, para el humano
    documentado: bool


_INTERES = re.compile(r"//|/\*|(?<![A-Za-z0-9_])(?:b|c)?r(#*)\"|\"|'")


def blanquear(texto: str) -> str:
    """El código con cadenas, caracteres y comentarios cambiados por espacios; los saltos de
    línea se conservan, así que las posiciones y los números de línea no cambian."""
    n = len(texto)
    trozos: list[str] = []
    i = 0                                   # todo lo anterior a i ya está en trozos

    def blanco(a: int, b: int) -> str:
        return re.sub(r"[^\n]", " ", texto[a:b])

    pos = 0
    while True:
        m = _INTERES.search(texto, pos)
        if not m:
            break
        a, tok = m.start(), m.group(0)
        if tok == "//":
            b = texto.find("\n", a)
            b = n if b < 0 else b
        elif tok == "/*":
            prof, b = 1, a + 2
            while b < n and prof:
                if texto.startswith("/*", b):
                    prof, b = prof + 1, b + 2
                elif texto.startswith("*/", b):
                    prof, b = prof - 1, b + 2
                else:
                    b += 1
        elif tok.endswith('"') and tok != '"':          # cadena cruda r"…", r#"…"#, br"…"
            cierre = '"' + m.group(1)
            b = texto.find(cierre, m.end())
            b = n if b < 0 else b + len(cierre)
        elif tok == '"':
            b = a + 1
            while b < n and texto[b] != '"':
                b += 2 if texto[b] == "\\" else 1
            b += 1
        else:                                           # ' : carácter, o lifetime/etiqueta
            sig = texto[a + 1] if a + 1 < n else ""
            b = -1
            if sig == "\\":
                c = texto.find("'", a + 3)
                if 0 < c - a <= 12:
                    b = c + 1
            elif a + 2 < n and texto[a + 2] == "'" and sig != "\n":
                b = a + 3
            if b < 0:
                pos = a + 1
                continue
        trozos.append(texto[i:a])
        trozos.append(blanco(a, b))
        i = pos = min(b, n)
    trozos.append(texto[i:])
    return "".join(trozos)


def _cierre(codigo: str, abre: int) -> int:
    prof = 0
    for k in range(abre, len(codigo)):
        if codigo[k] == "{":
            prof += 1
        elif codigo[k] == "}":
            prof -= 1
            if prof == 0:
                return k + 1
    return len(codigo)


def _documentado(lineas: list[str], codigo_lineas: list[str], idx: int) -> bool:
    """idx: índice 0-based de la línea del `unsafe`. Sube por el grupo de comentarios y
    atributos pegado encima."""
    k = idx - 1
    while k >= 0:
        txt = lineas[k].strip()
        cod = codigo_lineas[k].strip()
        es_comentario = txt and not cod          # la línea entera es comentario
        es_atributo = cod.startswith("#[") or cod.startswith("#![")
        if not (es_comentario or es_atributo):
            return False
        if es_comentario and "SAFETY:" in txt:
            return True
        k -= 1
    return False


_UNSAFE = re.compile(r"\bunsafe\b")


def bloques_de(texto: str, fichero: str) -> list[Bloque]:
    codigo = blanquear(texto)
    lineas = texto.split("\n")
    codigo_lineas = codigo.split("\n")
    res = []
    for m in _UNSAFE.finditer(codigo):
        j = m.end()
        while j < len(codigo) and codigo[j] in " \t\r\n":
            j += 1
        if codigo.startswith("{", j):
            clase, fin = "bloque", _cierre(codigo, j)
        elif re.match(r"impl\b", codigo[j:j + 5]):
            clase = "impl"
            a, b = codigo.find("{", j), codigo.find(";", j)
            fin = min(x for x in (a, b, len(codigo)) if x >= 0)
        else:
            continue                      # unsafe fn / trait / extern: no son bloques
        trozo = " ".join(texto[m.start():fin].split())
        linea = codigo.count("\n", 0, m.start())
        res.append(Bloque(
            fichero=fichero,
            linea=linea + 1,
            clase=clase,
            huella=hashlib.sha256(trozo.encode()).hexdigest()[:16],
            resumen=lineas[linea].strip()[:90],
            documentado=_documentado(lineas, codigo_lineas, linea),
        ))
    return res


def bloques_del_arbol(raiz: Path, src: Path) -> list[Bloque]:
    res = []
    for f in sorted((raiz / src).rglob("*.rs")):
        rel = f.relative_to(raiz).as_posix()
        res += bloques_de(f.read_text(encoding="utf-8"), rel)
    return res


# ── Nivel del lint por módulo ────────────────────────────────────────────────────────────

_NIVEL = re.compile(r"^#!\[(deny|forbid|warn|allow)\(([^)]*)\)\]")


def nivel_propio(texto: str) -> str | None:
    """Nivel de `clippy::undocumented_unsafe_blocks` que el fichero pone a su módulo con un
    atributo interior (`#![deny(...)]`), o None."""
    codigo = blanquear(texto)
    nivel = None
    for linea in codigo.split("\n"):
        s = linea.strip()
        if not s:
            continue
        if not s.startswith("#!["):
            break
        m = _NIVEL.match(s)
        if m and LINT in [x.strip() for x in m.group(2).split(",")]:
            nivel = "deny" if m.group(1) in ("deny", "forbid") else m.group(1)
    return nivel


def modulo_padre(src: Path, rel: Path) -> Path | None:
    """Fichero del módulo padre de `rel` (relativo a `src`), por la regla de Rust 2018:
    `a/b.rs` y `a/b/mod.rs` cuelgan de `a.rs` o `a/mod.rs`; los de primer nivel, de `main.rs`."""
    if rel == Path("main.rs"):
        return None
    d = rel.parent if rel.name != "mod.rs" else rel.parent.parent
    if rel.name == "mod.rs" and rel.parent == Path("."):
        return None
    if d == Path("."):
        return Path("main.rs")
    for cand in (d.with_suffix(".rs"), d / "mod.rs"):
        if (src / cand).exists():
            return cand
    return Path("main.rs")


def niveles_efectivos(raiz: Path, src: Path) -> dict[str, str]:
    """Nivel efectivo del lint en cada fichero: el suyo o el heredado del padre; por defecto
    `allow` (es un lint de la familia restriction)."""
    base = raiz / src
    propios = {f.relative_to(base): nivel_propio(f.read_text(encoding="utf-8"))
               for f in base.rglob("*.rs")}
    memo: dict[Path, str] = {}

    def efectivo(rel: Path) -> str:
        if rel in memo:
            return memo[rel]
        if propios.get(rel):
            memo[rel] = propios[rel]
        else:
            p = modulo_padre(base, rel)
            memo[rel] = efectivo(p) if p is not None and p in propios else "allow"
        return memo[rel]

    return {(src / r).as_posix(): efectivo(r) for r in propios}
