"""Bloques `unsafe` de un árbol Rust y su comentario `// SAFETY:` (RFC-0024, regla 7; T-214).

Lo usa `scripts/check_rules.py`. Sin dependencias: un analizador léxico mínimo que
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
class Block:
    file: str      # relativo a la raíz del repo, con '/'
    line: int        # 1-based, la del `unsafe`
    klass: str        # "bloque" | "impl"
    fingerprint: str       # sha256 del texto normalizado, 16 hex
    summary: str      # primera línea, recortada, para el humano
    documented: bool


_INTEREST = re.compile(r"//|/\*|(?<![A-Za-z0-9_])(?:b|c)?r(#*)\"|\"|'")


def blank_out(text: str) -> str:
    """El código con cadenas, caracteres y comentarios cambiados por espacios; los saltos de
    línea se conservan, así que las posiciones y los números de línea no cambian."""
    n = len(text)
    chunks: list[str] = []
    i = 0                                   # todo lo anterior a i ya está en trozos

    def blank(a: int, b: int) -> str:
        return re.sub(r"[^\n]", " ", text[a:b])

    pos = 0
    while True:
        m = _INTEREST.search(text, pos)
        if not m:
            break
        a, tok = m.start(), m.group(0)
        if tok == "//":
            b = text.find("\n", a)
            b = n if b < 0 else b
        elif tok == "/*":
            prof, b = 1, a + 2
            while b < n and prof:
                if text.startswith("/*", b):
                    prof, b = prof + 1, b + 2
                elif text.startswith("*/", b):
                    prof, b = prof - 1, b + 2
                else:
                    b += 1
        elif tok.endswith('"') and tok != '"':          # cadena cruda r"…", r#"…"#, br"…"
            closing = '"' + m.group(1)
            b = text.find(closing, m.end())
            b = n if b < 0 else b + len(closing)
        elif tok == '"':
            b = a + 1
            while b < n and text[b] != '"':
                b += 2 if text[b] == "\\" else 1
            b += 1
        else:                                           # ' : carácter, o lifetime/etiqueta
            sig = text[a + 1] if a + 1 < n else ""
            b = -1
            if sig == "\\":
                c = text.find("'", a + 3)
                if 0 < c - a <= 12:
                    b = c + 1
            elif a + 2 < n and text[a + 2] == "'" and sig != "\n":
                b = a + 3
            if b < 0:
                pos = a + 1
                continue
        chunks.append(text[i:a])
        chunks.append(blank(a, b))
        i = pos = min(b, n)
    chunks.append(text[i:])
    return "".join(chunks)


def _closing(code: str, opens: int) -> int:
    prof = 0
    for k in range(opens, len(code)):
        if code[k] == "{":
            prof += 1
        elif code[k] == "}":
            prof -= 1
            if prof == 0:
                return k + 1
    return len(code)


def _documented(lines: list[str], code_lines: list[str], idx: int) -> bool:
    """idx: índice 0-based de la línea del `unsafe`. Sube por el grupo de comentarios y
    atributos pegado encima."""
    k = idx - 1
    while k >= 0:
        txt = lines[k].strip()
        cod = code_lines[k].strip()
        is_comment = txt and not cod          # la línea entera es comentario
        is_attribute = cod.startswith("#[") or cod.startswith("#![")
        if not (is_comment or is_attribute):
            return False
        if is_comment and "SAFETY:" in txt:
            return True
        k -= 1
    return False


_UNSAFE = re.compile(r"\bunsafe\b")


def blocks_of(text: str, file: str) -> list[Block]:
    code = blank_out(text)
    lines = text.split("\n")
    code_lines = code.split("\n")
    res = []
    for m in _UNSAFE.finditer(code):
        j = m.end()
        while j < len(code) and code[j] in " \t\r\n":
            j += 1
        if code.startswith("{", j):
            klass, end = "bloque", _closing(code, j)
        elif re.match(r"impl\b", code[j:j + 5]):
            klass = "impl"
            a, b = code.find("{", j), code.find(";", j)
            end = min(x for x in (a, b, len(code)) if x >= 0)
        else:
            continue                      # unsafe fn / trait / extern: no son bloques
        chunk = " ".join(text[m.start():end].split())
        line = code.count("\n", 0, m.start())
        res.append(Block(
            file=file,
            line=line + 1,
            klass=klass,
            fingerprint=hashlib.sha256(chunk.encode()).hexdigest()[:16],
            summary=lines[line].strip()[:90],
            documented=_documented(lines, code_lines, line),
        ))
    return res


def tree_blocks(root: Path, src: Path) -> list[Block]:
    res = []
    for f in sorted((root / src).rglob("*.rs")):
        rel = f.relative_to(root).as_posix()
        res += blocks_of(f.read_text(encoding="utf-8"), rel)
    return res


# ── Nivel del lint por módulo ────────────────────────────────────────────────────────────

_LEVEL = re.compile(r"^#!\[(deny|forbid|warn|allow)\(([^)]*)\)\]")


def own_level(text: str) -> str | None:
    """Nivel de `clippy::undocumented_unsafe_blocks` que el fichero pone a su módulo con un
    atributo interior (`#![deny(...)]`), o None."""
    code = blank_out(text)
    level = None
    for line in code.split("\n"):
        s = line.strip()
        if not s:
            continue
        if not s.startswith("#!["):
            break
        m = _LEVEL.match(s)
        if m and LINT in [x.strip() for x in m.group(2).split(",")]:
            level = "deny" if m.group(1) in ("deny", "forbid") else m.group(1)
    return level


def module_parent(src: Path, rel: Path) -> Path | None:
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


def effective_levels(root: Path, src: Path) -> dict[str, str]:
    """Nivel efectivo del lint en cada fichero: el suyo o el heredado del padre; por defecto
    `allow` (es un lint de la familia restriction)."""
    base = root / src
    own = {f.relative_to(base): own_level(f.read_text(encoding="utf-8"))
               for f in base.rglob("*.rs")}
    memo: dict[Path, str] = {}

    def effective(rel: Path) -> str:
        if rel in memo:
            return memo[rel]
        if own.get(rel):
            memo[rel] = own[rel]
        else:
            p = module_parent(base, rel)
            memo[rel] = effective(p) if p is not None and p in own else "allow"
        return memo[rel]

    return {(src / r).as_posix(): effective(r) for r in own}
