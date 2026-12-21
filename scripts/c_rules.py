#!/usr/bin/env python3
"""Reglas de C de RFC-0024 (regla 10), medidas (T-217).

Mide sobre cada `.c` y `.h` del repo (los de `git ls-files`, sin `legacy/`, `docs/` ni las
cabeceras de referencia copiadas de Linux) las cuatro reglas de `docs/CODING_STANDARDS.md`:

- `cadena-sin-limite`: `gets` (nunca), y `strcpy`, `strcat`, `stpcpy`, `sprintf`, `vsprintf`,
  que escriben sin límite; un `strncpy` cuyo destino no recibe el terminador en las dos líneas
  siguientes; un `%s` o `%[` sin ancho en la cadena de formato de `scanf`/`fscanf`/`sscanf`.
- `malloc-sin-comprobar` y `malloc-sin-free`: cada `x = malloc/calloc/realloc/strdup/strndup(…)`
  se compara con `NULL` (`!x`, `x == NULL`, `x != NULL`, `if (x)`, `x &&`, `x ?`) y se libera
  con `free(x)`, o sale de la función con `return x`. Una variable local se busca en su función;
  una global o un campo (`a->b`), en todo el fichero.
- `cabecera-sin-guarda`: un `.h` empieza por `#pragma once` o por `#ifndef X` / `#define X`.
- `tipo-de-ancho-variable`: se declara con `short`, `long long` o `unsigned long` (cuyo ancho
  depende de la plataforma) o con un alias que no es de `stdint.h` (`u_int32_t`, `__u32`,
  `DWORD`…). `long` a secas se admite: es el tipo que devuelven `syscall` y `sysconf` en la ABI
  de Linux. Las conversiones (`(long long)x`) no son declaraciones y no cuentan.

Cada fallo sale como `fichero:línea: regla: texto`. El código de terceros (`userland/linux-gui/`)
se mide y se informa pero no hace fallar; `EXCEPTIONS` lista, con su motivo, lo que se admite.

Uso: python3 scripts/c_rules.py           # mide; sale con 1 si hay un fallo fuera de terceros
     python3 scripts/c_rules.py --all    # lista también lo admitido (terceros y excepciones)
"""
from __future__ import annotations

import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# Prefijo → motivo por el que no se mide.
OUTSIDE = {
    "legacy/": "archivo histórico: nada lo compila (legacy/README.md)",
    "docs/": "documentos y evidencias",
    "scripts/reference/": "cabeceras copiadas tal cual de Linux para comparar la ABI",
}
# Prefijo → motivo por el que se mide pero no hace fallar.
THIRD_PARTY = {
    "userland/linux-gui/": "código de terceros (decisión del usuario, pregunta 3 de RFC-0024)",
}
# (fichero, regla) → motivo por el que se admite.
EXCEPTIONS = {
    ("scripts/guest_tests/test_pcc.c", "cadena-sin-limite"):
        "prueba del compilador invitado PCC: su runtime (PRELUDIO de portix-cc) trae strcpy y no "
        "strncpy, snprintf ni memcpy; el origen es un literal de 10 bytes en un bloque de 64",
}

RULES = ("cadena-sin-limite", "malloc-sin-comprobar", "malloc-sin-free",
          "cabecera-sin-guarda", "tipo-de-ancho-variable")


@dataclass(frozen=True)
class Failure:
    file: str
    line: int
    rule: str
    text: str

    def __str__(self) -> str:
        return f"{self.file}:{self.line}: {self.rule}: {self.text}"


def _prefix(rel: str, table: dict) -> str | None:
    for p, reason in table.items():
        if rel.startswith(p):
            return reason
    return None


def files(root: Path = ROOT) -> list[str]:
    r = subprocess.run(["git", "ls-files", "*.c", "*.h"], cwd=root, capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit(f"git ls-files falló: {r.stderr.strip()}")
    return sorted(f for f in r.stdout.splitlines() if f and not _prefix(f, OUTSIDE))


def clean_up(text: str) -> str:
    """Comentarios, cadenas y caracteres en blanco (se conservan los saltos de línea y las
    comillas), para que nada de dentro cuente como código."""
    res, i, n = [], 0, len(text)
    while i < n:
        c = text[i]
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            res.append(" " * (j - i))
            i = j
        elif text.startswith("/*", i):
            j = text.find("*/", i + 2)
            j = n if j < 0 else j + 2
            res.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
            i = j
        elif c in "\"'":
            j = i + 1
            while j < n and text[j] != c and text[j] != "\n":
                j += 2 if text[j] == "\\" else 1
            j = min(j, n - 1)
            res.append(c + " " * (j - i - 1) + text[j])
            i = j + 1
        else:
            res.append(c)
            i += 1
    return "".join(res)


def _line(text: str, pos: int) -> int:
    return text.count("\n", 0, pos) + 1


def functions(clean: str) -> list[tuple[int, int]]:
    """(inicio, fin) del cuerpo de cada función: cada bloque `{…}` de nivel superior precedido
    de `)` (deja fuera los `struct {…}`, `enum {…}` e inicializadores `= {…}`)."""
    res, prof, start = [], 0, -1
    for i, c in enumerate(clean):
        if c == "{":
            if prof == 0:
                before = clean[:i].rstrip()
                start = i if before.endswith(")") else -1
            prof += 1
        elif c == "}":
            prof -= 1
            if prof == 0 and start >= 0:
                res.append((start, i + 1))
                start = -1
    return res


WITHOUT_LIMIT = re.compile(r"\b(gets|strcpy|strcat|stpcpy|sprintf|vsprintf)\s*\(")
STRNCPY = re.compile(r"\bstrncpy\s*\(\s*([^,]+?)\s*,")
SCANF = re.compile(r"\b(scanf|fscanf|sscanf)\s*\(")
FORMAT_WITHOUT_WIDTH = re.compile(r"%(?:\*)?(?:s|\[)")
RESERVE = re.compile(r"([A-Za-z_]\w*(?:\s*(?:->|\.)\s*[A-Za-z_]\w*)*)\s*=\s*(?:\([^()]*\)\s*)?"
                     r"\b(malloc|calloc|realloc|strdup|strndup)\s*\(")
TYPE = re.compile(r"\b(unsigned\s+long\s+long|signed\s+long\s+long|long\s+long|unsigned\s+long|"
                  r"unsigned\s+short|signed\s+short|short|u_int(?:8|16|32|64)_t|__[us](?:8|16|32|64)|"
                  r"DWORD|QWORD|WORD|BYTE)(\s+int)?\b")


def _string_without_limit(rel, raw, clean, lines) -> list[Failure]:
    res = []
    for m in WITHOUT_LIMIT.finditer(clean):
        ln = _line(clean, m.start())
        reason = "nunca" if m.group(1) == "gets" else "escribe sin límite; usa snprintf o strncpy con terminador"
        res.append(Failure(rel, ln, "cadena-sin-limite", f"{m.group(1)}: {reason}"))
    for m in STRNCPY.finditer(clean):
        ln = _line(clean, m.start())
        destination = re.escape(m.group(1).strip())
        after = "\n".join(lines[ln - 1:ln + 2])
        if not re.search(destination + r"\s*\[[^\]]*\]\s*=\s*(?:0|'\\0')\s*;", after):
            res.append(Failure(rel, ln, "cadena-sin-limite",
                             f"strncpy a {m.group(1).strip()} sin poner el terminador en las dos líneas siguientes"))
    for m in SCANF.finditer(clean):
        # la cadena de formato del texto crudo: la primera cadena tras el paréntesis
        rest = raw[m.end():m.end() + 400]
        f = re.search(r'"((?:[^"\\]|\\.)*)"', rest)
        if f and FORMAT_WITHOUT_WIDTH.search(f.group(1)):
            res.append(Failure(rel, _line(clean, m.start()), "cadena-sin-limite",
                             f"{m.group(1)} con %s o %[ sin ancho"))
    return res


def _checked(name: str, text: str) -> bool:
    n = re.escape(name)
    patterns = (rf"!\s*{n}\b(?!\s*(?:->|\.|\[))", rf"\b{n}\s*[!=]=\s*(?:NULL|0)\b",
                rf"\b(?:NULL|0)\s*[!=]=\s*{n}\b", rf"\bif\s*\(\s*{n}\s*\)", rf"\b{n}\s*(?:&&|\?)",
                rf"\bassert\s*\(\s*{n}\b")
    return any(re.search(p, text) for p in patterns)


def _released(name: str, text: str) -> bool:
    n = re.escape(name)
    return bool(re.search(rf"\bfree\s*\(\s*{n}\s*\)", text) or re.search(rf"\breturn\s+{n}\s*;", text))


def _malloc(rel, clean) -> list[Failure]:
    res = []
    bodies = functions(clean)
    for m in RESERVE.finditer(clean):
        name = re.sub(r"\s+", "", m.group(1))
        ln = _line(clean, m.start())
        body = next(((a, b) for a, b in bodies if a <= m.start() < b), None)
        local = (body is not None and "->" not in name and "." not in name
                 and re.search(rf"[\w*]\s+\**\s*{re.escape(name)}\s*(?:=|;|,|\[)", clean[body[0]:m.end()]))
        scope = clean[body[0]:body[1]] if local else clean
        # la asignación dentro de la propia condición: `if (!(p = malloc(…)))`
        in_condition = re.search(r"(?:!|==|!=)\s*\(\s*$", clean[max(0, m.start() - 12):m.start()])
        if not (in_condition or _checked(name, scope[scope.find(m.group(0)) if local else 0:])):
            res.append(Failure(rel, ln, "malloc-sin-comprobar", f"{name} = {m.group(2)}(…) sin comparar con NULL"))
        if not _released(name, scope):
            res.append(Failure(rel, ln, "malloc-sin-free",
                             f"{name} = {m.group(2)}(…) sin free({name}) "
                             f"{'en su función' if local else 'en el fichero'} ni return {name}"))
    return res


def _guard(rel, clean) -> list[Failure]:
    if not rel.endswith(".h"):
        return []
    directives = [l.strip() for l in clean.splitlines() if l.strip()]
    if directives and re.match(r"#\s*pragma\s+once\b", directives[0]):
        return []
    if len(directives) >= 2:
        a = re.match(r"#\s*ifndef\s+(\w+)", directives[0])
        b = re.match(r"#\s*define\s+(\w+)", directives[1])
        if a and b and a.group(1) == b.group(1):
            return []
    return [Failure(rel, 1, "cabecera-sin-guarda", "no empieza por #pragma once ni por #ifndef X / #define X")]


def _types(rel, clean) -> list[Failure]:
    res = []
    for m in TYPE.finditer(clean):
        before = clean[:m.start()].rstrip()
        after = clean[m.end():].lstrip(" \t*")
        if before.endswith("(") and after.startswith(")"):
            continue   # conversión o sizeof, no declaración
        kind = re.sub(r"\s+", " ", m.group(0))
        res.append(Failure(rel, _line(clean, m.start()), "tipo-de-ancho-variable",
                         f"{kind}: usa un tipo de stdint.h (int16_t, int64_t, uint64_t…)"))
    return res


def measure_file(rel: str, root: Path = ROOT) -> list[Failure]:
    raw = (root / rel).read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n")
    clean = clean_up(raw)
    lines = raw.splitlines()
    return (_string_without_limit(rel, raw, clean, lines) + _malloc(rel, clean)
            + _guard(rel, clean) + _types(rel, clean))


def allowed(f: Failure) -> str | None:
    return _prefix(f.file, THIRD_PARTY) or EXCEPTIONS.get((f.file, f.rule))


def measure(root: Path = ROOT) -> tuple[list[str], list[Failure]]:
    fs = files(root)
    failures = [f for rel in fs for f in measure_file(rel, root)]
    return fs, sorted(failures, key=lambda f: (f.file, f.line, f.rule))


def check_exceptions(root: Path = ROOT, failures: list[Failure] | None = None) -> list[str]:
    """Una excepción que ya no hace falta (su fichero no existe o la regla no falla) se quita."""
    if failures is None:
        failures = measure(root)[1]
    views = {(f.file, f.rule) for f in failures}
    return [f"{fich}: la excepción de «{rule}» en scripts/c_rules.py ya no hace falta; quítala"
            for fich, rule in EXCEPTIONS if (fich, rule) not in views]


def main(argv: list[str]) -> int:
    everything = "--all" in argv
    fs, failures = measure()
    bad = [f for f in failures if not allowed(f)]
    obsolete = check_exceptions(failures=failures)
    for f in failures:
        reason = allowed(f)
        if reason is None:
            print(f"FALLO {f}")
        elif everything:
            print(f"admitido {f}  [{reason}]")
    for o in obsolete:
        print(f"FALLO {o}")
    by_rule = {r: sum(1 for f in bad if f.rule == r) for r in RULES}
    print(f"reglas de C (T-217): {len(fs)} ficheros; {len(bad)} fallos "
          f"({', '.join(f'{r} {n}' for r, n in by_rule.items())}); "
          f"{len(failures) - len(bad)} admitidos (terceros y excepciones con motivo)")
    if bad or obsolete:
        print("FAIL: arregla cada fallo o, si hay motivo, añádelo a EXCEPCIONES con él (RFC-0024, regla 10)")
        return 1
    print("PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
