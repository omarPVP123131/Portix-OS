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
se mide y se informa pero no hace fallar; `EXCEPCIONES` lista, con su motivo, lo que se admite.

Uso: python3 scripts/c_rules.py           # mide; sale con 1 si hay un fallo fuera de terceros
     python3 scripts/c_rules.py --todo    # lista también lo admitido (terceros y excepciones)
"""
from __future__ import annotations

import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]

# Prefijo → motivo por el que no se mide.
FUERA = {
    "legacy/": "archivo histórico: nada lo compila (legacy/README.md)",
    "docs/": "documentos y evidencias",
    "scripts/reference/": "cabeceras copiadas tal cual de Linux para comparar la ABI",
}
# Prefijo → motivo por el que se mide pero no hace fallar.
TERCEROS = {
    "userland/linux-gui/": "código de terceros (decisión del usuario, pregunta 3 de RFC-0024)",
}
# (fichero, regla) → motivo por el que se admite.
EXCEPCIONES = {
    ("scripts/guest_tests/test_pcc.c", "cadena-sin-limite"):
        "prueba del compilador invitado PCC: su runtime (PRELUDIO de portix-cc) trae strcpy y no "
        "strncpy, snprintf ni memcpy; el origen es un literal de 10 bytes en un bloque de 64",
}

REGLAS = ("cadena-sin-limite", "malloc-sin-comprobar", "malloc-sin-free",
          "cabecera-sin-guarda", "tipo-de-ancho-variable")


@dataclass(frozen=True)
class Fallo:
    fichero: str
    linea: int
    regla: str
    texto: str

    def __str__(self) -> str:
        return f"{self.fichero}:{self.linea}: {self.regla}: {self.texto}"


def _prefijo(rel: str, tabla: dict) -> str | None:
    for p, motivo in tabla.items():
        if rel.startswith(p):
            return motivo
    return None


def ficheros(raiz: Path = RAIZ) -> list[str]:
    r = subprocess.run(["git", "ls-files", "*.c", "*.h"], cwd=raiz, capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit(f"git ls-files falló: {r.stderr.strip()}")
    return sorted(f for f in r.stdout.splitlines() if f and not _prefijo(f, FUERA))


def limpiar(texto: str) -> str:
    """Comentarios, cadenas y caracteres en blanco (se conservan los saltos de línea y las
    comillas), para que nada de dentro cuente como código."""
    res, i, n = [], 0, len(texto)
    while i < n:
        c = texto[i]
        if texto.startswith("//", i):
            j = texto.find("\n", i)
            j = n if j < 0 else j
            res.append(" " * (j - i))
            i = j
        elif texto.startswith("/*", i):
            j = texto.find("*/", i + 2)
            j = n if j < 0 else j + 2
            res.append("".join(ch if ch == "\n" else " " for ch in texto[i:j]))
            i = j
        elif c in "\"'":
            j = i + 1
            while j < n and texto[j] != c and texto[j] != "\n":
                j += 2 if texto[j] == "\\" else 1
            j = min(j, n - 1)
            res.append(c + " " * (j - i - 1) + texto[j])
            i = j + 1
        else:
            res.append(c)
            i += 1
    return "".join(res)


def _linea(texto: str, pos: int) -> int:
    return texto.count("\n", 0, pos) + 1


def funciones(limpio: str) -> list[tuple[int, int]]:
    """(inicio, fin) del cuerpo de cada función: cada bloque `{…}` de nivel superior precedido
    de `)` (deja fuera los `struct {…}`, `enum {…}` e inicializadores `= {…}`)."""
    res, prof, inicio = [], 0, -1
    for i, c in enumerate(limpio):
        if c == "{":
            if prof == 0:
                antes = limpio[:i].rstrip()
                inicio = i if antes.endswith(")") else -1
            prof += 1
        elif c == "}":
            prof -= 1
            if prof == 0 and inicio >= 0:
                res.append((inicio, i + 1))
                inicio = -1
    return res


SIN_LIMITE = re.compile(r"\b(gets|strcpy|strcat|stpcpy|sprintf|vsprintf)\s*\(")
STRNCPY = re.compile(r"\bstrncpy\s*\(\s*([^,]+?)\s*,")
SCANF = re.compile(r"\b(scanf|fscanf|sscanf)\s*\(")
FORMATO_SIN_ANCHO = re.compile(r"%(?:\*)?(?:s|\[)")
RESERVA = re.compile(r"([A-Za-z_]\w*(?:\s*(?:->|\.)\s*[A-Za-z_]\w*)*)\s*=\s*(?:\([^()]*\)\s*)?"
                     r"\b(malloc|calloc|realloc|strdup|strndup)\s*\(")
TIPO = re.compile(r"\b(unsigned\s+long\s+long|signed\s+long\s+long|long\s+long|unsigned\s+long|"
                  r"unsigned\s+short|signed\s+short|short|u_int(?:8|16|32|64)_t|__[us](?:8|16|32|64)|"
                  r"DWORD|QWORD|WORD|BYTE)(\s+int)?\b")


def _cadena_sin_limite(rel, crudo, limpio, lineas) -> list[Fallo]:
    res = []
    for m in SIN_LIMITE.finditer(limpio):
        ln = _linea(limpio, m.start())
        motivo = "nunca" if m.group(1) == "gets" else "escribe sin límite; usa snprintf o strncpy con terminador"
        res.append(Fallo(rel, ln, "cadena-sin-limite", f"{m.group(1)}: {motivo}"))
    for m in STRNCPY.finditer(limpio):
        ln = _linea(limpio, m.start())
        destino = re.escape(m.group(1).strip())
        despues = "\n".join(lineas[ln - 1:ln + 2])
        if not re.search(destino + r"\s*\[[^\]]*\]\s*=\s*(?:0|'\\0')\s*;", despues):
            res.append(Fallo(rel, ln, "cadena-sin-limite",
                             f"strncpy a {m.group(1).strip()} sin poner el terminador en las dos líneas siguientes"))
    for m in SCANF.finditer(limpio):
        # la cadena de formato del texto crudo: la primera cadena tras el paréntesis
        resto = crudo[m.end():m.end() + 400]
        f = re.search(r'"((?:[^"\\]|\\.)*)"', resto)
        if f and FORMATO_SIN_ANCHO.search(f.group(1)):
            res.append(Fallo(rel, _linea(limpio, m.start()), "cadena-sin-limite",
                             f"{m.group(1)} con %s o %[ sin ancho"))
    return res


def _comprobado(nombre: str, texto: str) -> bool:
    n = re.escape(nombre)
    patrones = (rf"!\s*{n}\b(?!\s*(?:->|\.|\[))", rf"\b{n}\s*[!=]=\s*(?:NULL|0)\b",
                rf"\b(?:NULL|0)\s*[!=]=\s*{n}\b", rf"\bif\s*\(\s*{n}\s*\)", rf"\b{n}\s*(?:&&|\?)",
                rf"\bassert\s*\(\s*{n}\b")
    return any(re.search(p, texto) for p in patrones)


def _liberado(nombre: str, texto: str) -> bool:
    n = re.escape(nombre)
    return bool(re.search(rf"\bfree\s*\(\s*{n}\s*\)", texto) or re.search(rf"\breturn\s+{n}\s*;", texto))


def _malloc(rel, limpio) -> list[Fallo]:
    res = []
    cuerpos = funciones(limpio)
    for m in RESERVA.finditer(limpio):
        nombre = re.sub(r"\s+", "", m.group(1))
        ln = _linea(limpio, m.start())
        cuerpo = next(((a, b) for a, b in cuerpos if a <= m.start() < b), None)
        local = (cuerpo is not None and "->" not in nombre and "." not in nombre
                 and re.search(rf"[\w*]\s+\**\s*{re.escape(nombre)}\s*(?:=|;|,|\[)", limpio[cuerpo[0]:m.end()]))
        ambito = limpio[cuerpo[0]:cuerpo[1]] if local else limpio
        # la asignación dentro de la propia condición: `if (!(p = malloc(…)))`
        en_condicion = re.search(r"(?:!|==|!=)\s*\(\s*$", limpio[max(0, m.start() - 12):m.start()])
        if not (en_condicion or _comprobado(nombre, ambito[ambito.find(m.group(0)) if local else 0:])):
            res.append(Fallo(rel, ln, "malloc-sin-comprobar", f"{nombre} = {m.group(2)}(…) sin comparar con NULL"))
        if not _liberado(nombre, ambito):
            res.append(Fallo(rel, ln, "malloc-sin-free",
                             f"{nombre} = {m.group(2)}(…) sin free({nombre}) "
                             f"{'en su función' if local else 'en el fichero'} ni return {nombre}"))
    return res


def _guarda(rel, limpio) -> list[Fallo]:
    if not rel.endswith(".h"):
        return []
    directivas = [l.strip() for l in limpio.splitlines() if l.strip()]
    if directivas and re.match(r"#\s*pragma\s+once\b", directivas[0]):
        return []
    if len(directivas) >= 2:
        a = re.match(r"#\s*ifndef\s+(\w+)", directivas[0])
        b = re.match(r"#\s*define\s+(\w+)", directivas[1])
        if a and b and a.group(1) == b.group(1):
            return []
    return [Fallo(rel, 1, "cabecera-sin-guarda", "no empieza por #pragma once ni por #ifndef X / #define X")]


def _tipos(rel, limpio) -> list[Fallo]:
    res = []
    for m in TIPO.finditer(limpio):
        antes = limpio[:m.start()].rstrip()
        despues = limpio[m.end():].lstrip(" \t*")
        if antes.endswith("(") and despues.startswith(")"):
            continue   # conversión o sizeof, no declaración
        tipo = re.sub(r"\s+", " ", m.group(0))
        res.append(Fallo(rel, _linea(limpio, m.start()), "tipo-de-ancho-variable",
                         f"{tipo}: usa un tipo de stdint.h (int16_t, int64_t, uint64_t…)"))
    return res


def medir_fichero(rel: str, raiz: Path = RAIZ) -> list[Fallo]:
    crudo = (raiz / rel).read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n")
    limpio = limpiar(crudo)
    lineas = crudo.splitlines()
    return (_cadena_sin_limite(rel, crudo, limpio, lineas) + _malloc(rel, limpio)
            + _guarda(rel, limpio) + _tipos(rel, limpio))


def admitido(f: Fallo) -> str | None:
    return _prefijo(f.fichero, TERCEROS) or EXCEPCIONES.get((f.fichero, f.regla))


def medir(raiz: Path = RAIZ) -> tuple[list[str], list[Fallo]]:
    fs = ficheros(raiz)
    fallos = [f for rel in fs for f in medir_fichero(rel, raiz)]
    return fs, sorted(fallos, key=lambda f: (f.fichero, f.linea, f.regla))


def comprobar_excepciones(raiz: Path = RAIZ, fallos: list[Fallo] | None = None) -> list[str]:
    """Una excepción que ya no hace falta (su fichero no existe o la regla no falla) se quita."""
    if fallos is None:
        fallos = medir(raiz)[1]
    vistas = {(f.fichero, f.regla) for f in fallos}
    return [f"{fich}: la excepción de «{regla}» en scripts/c_rules.py ya no hace falta; quítala"
            for fich, regla in EXCEPCIONES if (fich, regla) not in vistas]


def main(argv: list[str]) -> int:
    todo = "--todo" in argv
    fs, fallos = medir()
    malos = [f for f in fallos if not admitido(f)]
    obsoletas = comprobar_excepciones(fallos=fallos)
    for f in fallos:
        motivo = admitido(f)
        if motivo is None:
            print(f"FALLO {f}")
        elif todo:
            print(f"admitido {f}  [{motivo}]")
    for o in obsoletas:
        print(f"FALLO {o}")
    por_regla = {r: sum(1 for f in malos if f.regla == r) for r in REGLAS}
    print(f"reglas de C (T-217): {len(fs)} ficheros; {len(malos)} fallos "
          f"({', '.join(f'{r} {n}' for r, n in por_regla.items())}); "
          f"{len(fallos) - len(malos)} admitidos (terceros y excepciones con motivo)")
    if malos or obsoletas:
        print("FAIL: arregla cada fallo o, si hay motivo, añádelo a EXCEPCIONES con él (RFC-0024, regla 10)")
        return 1
    print("PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
