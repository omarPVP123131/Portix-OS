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

Uso: python3 scripts/c_del_repo.py            # comprueba (en check_repo.py)
     python3 scripts/c_del_repo.py --avisos   # sin -Werror: lista los avisos de cada fichero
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

# Sondas `_start` sin libc de scripts/preparar_t006_sondas.sh y scripts/diag/preparar_imagen.sh.
CRUDO_T006 = ("-O2", "-static", "-nostdlib", "-no-pie", "-ffreestanding", "-fno-builtin",
              "-fno-stack-protector")
CRUDO_DIAG = ("-O2", "-nostdlib", "-static", "-fno-builtin", "-fno-stack-protector", "-no-pie")
LIBC_INC = "-Iuserland/libc/include"


@dataclass(frozen=True)
class Variante:
    fichero: str
    opciones: tuple[str, ...]
    quien: str


def _v(fichero, opciones, quien):
    return Variante(fichero, tuple(opciones), quien)


def _inventario() -> list[Variante]:
    inv: list[Variante] = []
    t006 = "scripts/preparar_t006_sondas.sh"
    for n in ("sigaction_linux", "sigreset", "sigsuspend", "sigsuspend_ignpend",
              "sigsuspend_ignarrival", "sigmask", "ppoll", "ppoll_native", "ppoll_ignarrival",
              "ppoll_ignpend", "ppoll_readonly", "select", "socket_signal"):
        inv.append(_v(f"scripts/sondas/t006_{n}.c", CRUDO_T006, t006))
    for n in ("socket_eintr", "socket_ignored", "sigwait_ignored", "sigwait_eintr"):
        inv.append(_v(f"scripts/sondas/t006_{n}.c", CRUDO_T006, t006))
        inv.append(_v(f"scripts/sondas/t006_{n}.c", CRUDO_T006 + ("-DPORTIX_NATIVE_ACTION",), t006))
    for n in ("drm", "drmflip", "mremap", "fdexec"):
        inv.append(_v(f"scripts/sondas/t006_{n}.c", CRUDO_T006 + ("-mno-sse", "-mno-sse2"), t006))
    for n in ("fork_mask", "shm", "unix", "sigaction_glibc", "sigsuspend_glibc", "ppoll_glibc"):
        inv.append(_v(f"scripts/sondas/t006_{n}.c", ("-O2",), t006))
    inv.append(_v("scripts/sondas/t006_stdin.c", CRUDO_T006,
                  "ningún guion (sonda suelta de T-006, como las crudas de preparar_t006_sondas.sh)"))
    for n in ("t005_hilos", "t017_exec_hilo", "t018_futex_pi"):
        inv.append(_v(f"scripts/sondas/{n}.c", ("-O1", "-static", "-pthread"),
                      "scripts/headless_runner.py (suite)"))
    inv.append(_v("scripts/sondas/t019_esperas.c", ("-O2", "-static"), "scripts/sonda_t019_esperas.py"))
    diag = "scripts/diag/preparar_imagen.sh"
    for n in ("p_tuberia2", "p_socketpair", "p_sp_stdio", "p_epoll", "p_fionbio", "p_clone_tid"):
        inv.append(_v(f"scripts/diag/{n}.c", CRUDO_DIAG, diag))
    inv.append(_v("scripts/diag/p_rwlock_fork.c", ("-O2", "-pthread"), diag))
    for n in ("p_oom", "p_tuberia3", "p_sendto", "p_pty"):
        inv.append(_v(f"scripts/diag/{n}.c", ("-O2",), diag))
    inv.append(_v("scripts/diag/pth_test.c", ("-O2", "-static", "-pthread"),
                  "a mano, estático en el anfitrión (scripts/diag/pth_diag.py lo sirve)"))
    inv.append(_v("scripts/diag/sig_test.c", ("-O2", "-static"),
                  "a mano, estático en el anfitrión (scripts/diag/pth_diag.py lo sirve)"))
    inv.append(_v("userland/c_linux/px-banco.c", ("-static", "-O2", "-pthread"),
                  "scripts/linea_base.py (CI: línea base y perfil con KVM)"))
    libc = ("-nostdlib", "-fno-builtin", "-fno-stack-protector", LIBC_INC)
    inv.append(_v("userland/libc/src/libc.c", libc,
                  "scripts/build.py, _compile_c_userland (sin llamar desde T-029)"))
    for n in ("hello_c", "calc_c"):
        inv.append(_v(f"userland/c_apps/{n}.c", ("-static", "-no-pie") + libc,
                      "scripts/build.py, _compile_c_userland (sin llamar desde T-029)"))
    return inv


INVENTARIO = _inventario()

# Prefijo o fichero → motivo por el que no se fuerza.
FUERA = {
    "userland/linux-gui/": "código de terceros (decisión del usuario, pregunta 3 de RFC-0024)",
    "legacy/": "archivo histórico: nada lo compila",
    "docs/historico/": "documentos históricos",
    "build/": "generado",
    "userland/target/": "generado",
    "scripts/pcc_prueba.c": "lo compila PCC dentro de Portix (prueba del compilador invitado)",
    "scripts/pcc_prueba2.c": "lo compila PCC dentro de Portix (prueba del compilador invitado)",
    "scripts/pcc_prueba3.c": "lo compila PCC dentro de Portix (prueba del compilador invitado)",
    "scripts/prueba_tcc.c": "lo compilan TCC y el gcc de Alpine dentro de Portix (pruebas del invitado)",
    "docs/evidencias/t178/replica_uv_spawn.c": "evidencia: se compila con las fuentes de libuv 1.50, que no están en el repo",
}

# Guiones de shell que compilan C: cada orden gcc/$CC lleva -Werror.
GUIONES_SHELL = ("scripts/preparar_t006_sondas.sh", "scripts/diag/preparar_imagen.sh")
# Guiones de Python que compilan C: cada lista [gcc, …, "-o", …] lleva AVISOS_C o -Werror.
GUIONES_PY = ("scripts/headless_runner.py", "scripts/linea_base.py", "scripts/sonda_t019_esperas.py",
              "scripts/build.py")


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
            errores.append(f"{rel}: C que no está en el inventario de scripts/c_del_repo.py; añádelo "
                           "con sus opciones (o a FUERA con el motivo) (RFC-0024, regla 9; T-216)")
    for f in sorted(en_inv):
        if not (raiz / f).exists():
            errores.append(f"{f}: está en el inventario de scripts/c_del_repo.py y no existe")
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
    if "--avisos" in sys.argv[1:]:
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
