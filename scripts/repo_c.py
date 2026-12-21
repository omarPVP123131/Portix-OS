#!/usr/bin/env python3
"""Todo el C que compila el repo, con -Wall -Wextra -Werror (RFC-0024, regla 9; T-216).

Inventario de cada fichero `.c` del repo: quién lo compila y con qué opciones (las de su
guion, con el `-std` por defecto del gcc con el que ya compila; no se fuerza ninguno), y la
lista de lo que queda fuera con su motivo. `comprobar()`:

1. cada `.c` del repo está en el inventario o fuera con motivo: un `.c` nuevo obliga a decidir;
2. cada variante del inventario compila con `gcc <sus opciones> -Wall -Wextra -Werror -c`
   (sin enlazar: el aviso sale al compilar); las de glibc con -O, también con `_FORTIFY_SOURCE=3`,
   como las compila el gcc de Ubuntu de la CI;
3. cada orden `gcc`/`$CC` de los guiones de shell que compilan C lleva `-Werror` (los guiones
   de Python usan `AVISOS` de aquí).

Uso: python3 scripts/repo_c.py            # comprueba (en check_repo.py)
     python3 scripts/repo_c.py --warnings   # sin -Werror: lista los avisos de cada fichero
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]

# Las tres opciones de la regla. Los guiones de Python que compilan C las toman de aquí.
AVISOS = ("-Wall", "-Wextra", "-Werror")
# El gcc de Ubuntu (el de la CI) define _FORTIFY_SOURCE=3 con -O y el de Debian no: entonces glibc
# marca `write`, `read`… con warn_unused_result y salen avisos que aquí no se veían. Cada variante
# con glibc y -O se compila también así, para que el comprobador vea lo mismo en los dos.
FORTIFY = ("-U_FORTIFY_SOURCE", "-D_FORTIFY_SOURCE=3")

@dataclass(frozen=True)
class Variante:
    fichero: str
    opciones: tuple[str, ...]
    quien: str


def _v(fichero, opciones, quien):
    return Variante(fichero, tuple(opciones), quien)


def _inventario() -> list[Variante]:
    # T-222 borró el C que nada ejecutaba (sondas de T-006/T-019, scripts/diag/, la libc y las apps
    # C anteriores a T-029): aquí solo queda el que corre en la CI.
    inv: list[Variante] = []
    for n in ("t005_threads", "t017_exec_thread", "t018_futex_pi"):
        inv.append(_v(f"scripts/guest_probes/{n}.c", ("-O1", "-static", "-pthread"),
                      "scripts/headless/suite_threads.py (suite)"))
    inv.append(_v("scripts/guest_probes/t237_iconv.c", ("-O1",),
                  "scripts/headless/suite_glibc.py (suite; dinámico: usa la glibc de Portix)"))
    inv.append(_v("userland/c_linux/px-bench.c", ("-static", "-O2", "-pthread"),
                  "scripts/baseline.py (CI: línea base y perfil con KVM)"))
    return inv


INVENTARIO = _inventario()

# Prefijo o fichero → motivo por el que no se fuerza.
FUERA = {
    "userland/linux-gui/": "código de terceros (decisión del usuario, pregunta 3 de RFC-0024)",
    "legacy/": "archivo histórico: nada lo compila",
    "docs/historico/": "documentos históricos",
    "build/": "generado",
    "userland/target/": "generado",
    "scripts/guest_tests/test_pcc.c": "lo compila PCC dentro de Portix (prueba del compilador invitado)",
    "scripts/guest_tests/test_pcc2.c": "lo compila PCC dentro de Portix (prueba del compilador invitado)",
    "scripts/guest_tests/test_pcc3.c": "lo compila PCC dentro de Portix (prueba del compilador invitado)",
    "scripts/guest_tests/test_tcc.c": "lo compilan TCC y el gcc de Alpine dentro de Portix (pruebas del invitado)",
    "docs/evidencias/t178/replica_uv_spawn.c": "evidencia: se compila con las fuentes de libuv 1.50, que no están en el repo",
}

# Guiones de shell que compilan C: cada orden gcc/$CC lleva -Werror.
GUIONES_SHELL: tuple[str, ...] = ()   # desde T-222 ninguno (eran los de las sondas borradas)
# Guiones de Python que compilan C: cada lista [gcc, …, "-o", …] lleva AVISOS_C o -Werror.
# [T-272] La suite es el paquete scripts/headless/: entran todos sus módulos.
GUIONES_PY = tuple(sorted(f"scripts/headless/{p.name}" for p in (RAIZ / "scripts" / "headless").glob("*.py"))) \
    + ("scripts/baseline.py",)


def _fuera(rel: str) -> str | None:
    for p, motivo in FUERA.items():
        if rel == p or (p.endswith("/") and rel.startswith(p)):
            return motivo
    return None


def ficheros_c(raiz: Path = RAIZ) -> list[str]:
    res = []
    for dirpath, dirnames, filenames in os.walk(raiz):
        rel_dir = Path(dirpath).relative_to(raiz).as_posix()
        dirnames[:] = [d for d in dirnames if not d.startswith(".") and d not in ("target", "node_modules")
                       and not _fuera(f"{rel_dir}/{d}/".lstrip("./"))]
        for f in filenames:
            if f.endswith(".c"):
                res.append(Path(dirpath, f).relative_to(raiz).as_posix())
    return sorted(res)


def comprobar_inventario(raiz: Path = RAIZ) -> list[str]:
    errores = []
    en_inv = {v.fichero for v in INVENTARIO}
    for rel in ficheros_c(raiz):
        if rel not in en_inv and not _fuera(rel):
            errores.append(f"{rel}: C que no está en el inventario de scripts/repo_c.py; añádelo "
                           "con sus opciones (o a FUERA con el motivo) (RFC-0024, regla 9; T-216)")
    for f in sorted(en_inv):
        if not (raiz / f).exists():
            errores.append(f"{f}: está en el inventario de scripts/repo_c.py y no existe")
    return errores


def _ordenes_shell(texto: str) -> list[tuple[int, str]]:
    """(línea, orden) de cada gcc/$CC que compila, uniendo las continuaciones con «\\»."""
    res, acum, inicio = [], "", 0
    for i, linea in enumerate(texto.splitlines(), 1):
        s = linea.split("#", 1)[0] if not linea.lstrip().startswith("#") else ""
        if not acum:
            inicio = i
        acum += " " + s.rstrip().rstrip("\\")
        if s.rstrip().endswith("\\"):
            continue
        if re.search(r'(^|[\s;(])(gcc|"\$CC"|\$CC|\$\{CC\})\s', acum + " ") and re.search(r"\s-o\s|\.c\b", acum):
            res.append((inicio, acum.strip()))
        acum = ""
    return res


def comprobar_guiones(raiz: Path = RAIZ) -> list[str]:
    errores = []
    for g in GUIONES_SHELL:
        texto = (raiz / g).read_text(encoding="utf-8")
        # compile_raw pasa las opciones comunes en el array `raw=(…)`
        m = re.search(r"^raw=\(([^)]*)\)", texto, re.M)
        raw_werror = bool(m and "-Werror" in m.group(1).split())
        for linea, orden in _ordenes_shell(texto):
            if "-Werror" not in orden.split() and not ('"${raw[@]}"' in orden and raw_werror):
                errores.append(f"{g}:{linea}: compila C sin -Werror (RFC-0024, regla 9; T-216): {orden[:100]}")
    return errores


def _listas_gcc(texto: str) -> list[tuple[int, str]]:
    """(línea, lista) de cada lista literal que empieza por gcc: `["gcc", …]` o `[gcc, …]`."""
    res = []
    for m in re.finditer(r'\[\s*(?:"gcc"|gcc)\s*,', texto):
        prof, j = 0, m.start()
        while j < len(texto):
            if texto[j] == "[":
                prof += 1
            elif texto[j] == "]":
                prof -= 1
                if prof == 0:
                    break
            j += 1
        res.append((texto.count("\n", 0, m.start()) + 1, texto[m.start():j + 1]))
    return res


def comprobar_guiones_py(raiz: Path = RAIZ) -> list[str]:
    errores = []
    for g in GUIONES_PY:
        for linea, lista in _listas_gcc((raiz / g).read_text(encoding="utf-8")):
            compila = '"-o"' in lista and '"-dumpmachine"' not in lista
            if compila and "AVISOS_C" not in lista and '"-Werror"' not in lista:
                errores.append(f"{g}:{linea}: compila C sin -Werror (RFC-0024, regla 9; T-216): "
                               f"{' '.join(lista.split())[:100]}")
    return errores


def con_glibc_optimizada(v: Variante) -> bool:
    return "-nostdlib" not in v.opciones and any(o.startswith("-O") for o in v.opciones)


def _pasadas(avisos=AVISOS) -> list:
    """(variante, avisos) de cada compilación: todas tal cual, y las de glibc con -O también con FORTIFY."""
    res = [(v, tuple(avisos)) for v in INVENTARIO]
    res += [(v, FORTIFY + tuple(avisos)) for v in INVENTARIO if con_glibc_optimizada(v)]
    return res


def compilar(v: Variante, avisos=AVISOS, gcc: str = "gcc", raiz: Path = RAIZ) -> tuple[int, str]:
    orden = [gcc, *v.opciones, *avisos, "-c", "-o", os.devnull, v.fichero]
    r = subprocess.run(orden, cwd=raiz, capture_output=True, text=True)
    return r.returncode, r.stderr


def comprobar_compilacion(raiz: Path = RAIZ, avisos=AVISOS) -> list[str]:
    gcc = shutil.which("gcc")
    if not gcc:
        return ["gcc no está instalado: no se puede comprobar el C del repo (T-216)"]
    with ThreadPoolExecutor(max_workers=os.cpu_count() or 2) as ex:
        resultados = list(ex.map(lambda p: (p[0], p[1], compilar(p[0], p[1], gcc, raiz)), _pasadas(avisos)))
    errores, vistos = [], set()
    for v, av, (rc, err) in resultados:
        if rc != 0 and (v.fichero, v.opciones) not in vistos:   # un error por variante
            vistos.add((v.fichero, v.opciones))
            primera = next((l for l in err.splitlines() if "error" in l or "warning" in l), err.strip()[:200])
            errores.append(f"{v.fichero} ({' '.join(v.opciones)}): no compila con {' '.join(av)}: {primera}")
    return errores


def comprobar(raiz: Path = RAIZ) -> list[str]:
    return (comprobar_inventario(raiz) + comprobar_guiones(raiz) + comprobar_guiones_py(raiz)
            + comprobar_compilacion(raiz))


def main() -> int:
    if "--warnings" in sys.argv[1:]:
        gcc = shutil.which("gcc")
        total = 0
        for v, av in _pasadas(("-Wall", "-Wextra")):
            rc, err = compilar(v, av, gcc)
            avisos = [l for l in err.splitlines() if ": warning:" in l or ": error:" in l]
            total += len(avisos)
            extra = " +FORTIFY" if av[:2] == FORTIFY else ""
            print(f"{len(avisos):3d}  {v.fichero}  [{' '.join(v.opciones)}{extra}]  ({v.quien})")
            for a in avisos:
                print(f"       {a}")
        print(f"TOTAL avisos: {total} en {len(INVENTARIO)} variantes ({len(_pasadas())} compilaciones)")
        return 0
    errores = comprobar()
    for e in errores:
        print(f"[FAIL] {e}")
    if errores:
        print(f"C del repo con avisos o fuera del inventario: {len(errores)}")
        return 1
    ficheros = len({v.fichero for v in INVENTARIO})
    print(f"[PASS] C del repo: {ficheros} ficheros ({len(INVENTARIO)} variantes, las de glibc también con "
          f"_FORTIFY_SOURCE=3) compilan con {' '.join(AVISOS)}; ningún .c fuera del inventario; los guiones "
          f"compilan con -Werror")
    return 0


if __name__ == "__main__":
    sys.exit(main())
