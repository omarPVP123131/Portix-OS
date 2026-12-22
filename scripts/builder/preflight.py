"""Antes de construir: detectores sobre las fuentes, herramientas, registros y limpieza.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import shutil, subprocess, sys, re
from .config import BUILD, BUILD_LOG, DIST, IMAGES_JOB, LOGS, PERSISTENT_DISK, ROOT, inside_dist
from .common import arg_val, find_ovmf, find_tool, log, step
from .reproducible import _path_openssl
from .fat import _check_pyfatfs
from . import state


# ─────────────────────────────────────────────────────────────────────────────
# check_tools
# ─────────────────────────────────────────────────────────────────────────────


# [CICLO 47] Detector de bloques tautologicos en test_posix.
# Divide el fichero en bloques por "[TEST n]" y exige que todo bloque que
# imprima "verified" contenga al menos una llamada con efecto observable.
_REAL_CALLS = (
    "portix_rt::", "syscall", "fork(", "waitpid(", "pipe(", "File::", "stat(",
    "chdir(", "getcwd(", "dup2(", "getpid(", "sleep(", "exit(", "asm!",
    "Vec::", "vec![", "String::", "kill(", "open(", "read(", "write(",
    "ioctl", "mmap", "socket", "connect(", "bind(", "listen(", "accept(",
    "sendto(", "recvfrom(", "execve", "clock_", "nanosleep", "getrandom",
    "run_sh(", "read_text_file(",  # [CICLO 47-b] helpers de test_posix que ejecutan /bin/sh (T-270: en inglés)
    "linux_probe(",  # [T-283] ejecuta `/bin/abi-linux posix N` (un proceso de Linux) y lee lo que devolvió
)
def detect_tautologies_test_posix(root):
    import re as _re, posix_suite_sources  # [T-270] todas las fuentes de test_posix, en orden
    try:
        src = posix_suite_sources.text(root)
    except OSError:
        return []
    labels = ("PENDIENTE:", "SIN-SUSTRATO:", "RESUMEN-DE-EPOCA:", "NO-VERIFICADO:")
    parts = _re.split(r'(?=println!\("\[TEST (?:\d+)\])', src)
    bad = []
    for part in parts:
        m = _re.match(r'println!\("\[TEST (\d+)\]', part)
        if not m:
            continue
        n = int(m.group(1))
        if any(e in part for e in labels) or _re.search(r"SIN-SUSTRATO \(T-\d+\):", part):
            continue  # [T-154] SIN-SUSTRATO lleva su ticket: "SIN-SUSTRATO (T-NNN):"
        if "verified" not in part.split("\n", 1)[0].lower():
            continue
        # Buscamos el contexto: lineas previas al println hasta el bloque anterior.
        ini = src.find(part)
        # [2.2.0] Si la prueba tiene su cabecera `// N.`, el contexto empieza
        # ahí. Cortar 2500 caracteres a ciegas podía caer dentro de una cadena
        # y, al quitar las cadenas, tragarse el código real (TEST 3136 al
        # retirar la 3135, que hacía de ancla).
        _cab = src.rfind("\n    // %d. " % n, 0, ini)
        ctx = src[_cab if _cab != -1 and ini - _cab < 20000 else max(0, ini - 2500):ini + len(part)]
        _ant = "[TEST %d]" % (n - 1)
        if _cab == -1 and _ant in ctx:
            _k = ctx.rfind(_ant)
            _jump = ctx.find("\n", _k)
            ctx = ctx[_jump + 1 if _jump != -1 else _k:]
        # Tambien recortamos la cola de la propia println (a partir de su cierre).
        _end = ctx.rfind("[TEST %d]" % n)
        _end_line = ctx.find("\n", _end) if _end != -1 else -1
        if _end_line != -1:
            ctx = ctx[:_end_line]
        ctx_without_strings = _re.sub(r'"(?:[^"\\]|\\.)*"', '""', ctx)
        # [2.2.0 etapa 2] Los comentarios no cuentan como llamada: una cabecera
        # «// … socket client …» bastaba para colar un `let ok = true;`.
        ctx_without_strings = _re.sub(r'//[^\n]*', '', ctx_without_strings)
        if not any(k in ctx_without_strings for k in _REAL_CALLS):
            bad.append(n)
            continue
        # [2.2.0 etapa 2] Tampoco basta con que un fichero exista: un veredicto
        # que sólo depende de `File::open(...).is_ok()` no prueba la función
        # que anuncia (TEST 2826 «strace … execution verified» sólo abría /bin/strace).
        _without_open = _re.sub(r'(?:portix_rt::)?File::open\(\s*"",\s*[\w:| ]+\)\s*\.is_ok\(\)', 'true', ctx_without_strings)
        if _without_open != ctx_without_strings and not any(k in _without_open for k in _REAL_CALLS):
            bad.append(n)
    return bad

def check_kernel_stack_budgets(elf):
    """[T-244, T-251] Las rutas vigiladas caben en la pila de núcleo de un proceso (28 KiB
    utilizables con una guarda debajo desde T-251).

    En alpha.14 la descompresión zstd de la ISO pedía 31 KiB y pisaba el PML4 del proceso;
    `scripts/stack_frames.py` mide la peor profundidad con el desensamblado y aquí se falla
    antes de generar imágenes: la ruta de lectura del disco en RAM, las entradas de las
    llamadas al sistema y los fallos, y una llamada al sistema con un #PF encima.
    """
    sys.path.insert(0, str(ROOT / "scripts"))
    import stack_frames
    functions = stack_frames.parse_disassembly(stack_frames.disassemble(elf))
    report = stack_frames.check_budgets(functions, stack_frames.BUDGETS) + [stack_frames.check_nesting(functions)]
    for line in report:
        log(f"        {line[:200]}")
    if any(line.startswith("[ERROR]") for line in report):
        log("[ERROR] una ruta del nucleo pasa de su presupuesto de pila: ver scripts/stack_frames.py")
        sys.exit(1)


def _verify_openssl():
    """La PKI reproducible del build ([T-010]) pasa -not_before/-not_after a
    `openssl req` y `openssl x509`; esas opciones existen desde OpenSSL 3.4.
    Con una versión anterior (p. ej. 3.0 de Ubuntu 24.04) openssl rechaza la
    orden a mitad de la build con un error poco claro: mejor avisar aquí."""
    try:
        output = subprocess.run([_path_openssl(), "version"], capture_output=True,
                                text=True, check=True).stdout.strip()
    except Exception as e:
        log(f"[FALTA] openssl no ejecutable: {e}"); sys.exit(1)
    m = re.match(r"OpenSSL (\d+)\.(\d+)", output)
    if m and (int(m.group(1)), int(m.group(2))) < (3, 4):
        log(f"[ERROR] {output}: se necesita OpenSSL >= 3.4 (-not_before/-not_after).")
        log("        Ubuntu 26.04+ o Debian 13+ lo traen; ver PREREQUISITES.md")
        sys.exit(1)
    log(f"[OK]    {output}")


def check_tools():
    step("VERIFICANDO HERRAMIENTAS")
    for t in ["nasm","cargo","qemu-system-x86_64","openssl"]:
        p = find_tool(t)
        if not p: log(f"[FALTA] {t}"); sys.exit(1)
        log(f"[OK]    {t} -> {p}")
    _verify_openssl()
    oc = find_tool("objcopy","x86_64-w64-mingw32-objcopy","x86_64-linux-gnu-objcopy")
    if not oc: log("[FALTA] objcopy"); sys.exit(1)
    state.OBJCOPY = oc; log(f"[OK]    objcopy -> {oc}")
    for t in ["qemu-img","xorriso","genisoimage","mkisofs"]:
        p = find_tool(t)
        log(f"{'[OK]   ' if p else '[--]   '} {t}{' -> '+p if p else ' (opcional)'}")
    # _check_pyfatfs ya maneja búsqueda, bridge y pip-install internamente.
    # Si falla, termina el proceso con sys.exit(1).
    _check_pyfatfs()
    log("[OK]    pyfatfs")
    ovmf = find_ovmf()
    if ovmf: log(f"[OK]    OVMF -> {ovmf}")
    else:
        log("[WARN]  OVMF no encontrado")
        log(f"          Copiar a: {ROOT / 'OVMF.fd'}")
        log("          Linux:   apt install ovmf")

def reset_logs():
    if not inside_dist(DIST) or not inside_dist(IMAGES_JOB):
        raise RuntimeError("dist o su directorio de trabajo escapan de build/dist")
    for d in [BUILD, LOGS, DIST, IMAGES_JOB]: d.mkdir(parents=True, exist_ok=True)
    if BUILD_LOG.exists(): BUILD_LOG.unlink()

def clean():
    step("LIMPIANDO")
    # No seguir enlaces hacia directorios ajenos al árbol de build.
    if BUILD.is_symlink() or DIST.is_symlink():
        raise RuntimeError("No se limpia build ni dist mediante enlaces simbólicos")
    wants_persist = arg_val("--persistence") is not None
    if wants_persist and PERSISTENT_DISK.is_symlink():
        raise RuntimeError("No se preserva un disco persistente que sea enlace simbólico")
    keep = wants_persist and PERSISTENT_DISK.is_file()
    if keep:
        # Conservar el archivo EN SU SITIO: no leer hasta 8 GiB a RAM ni moverlo
        # fuera de dist. Sólo se eliminan sus hermanos y el resto de build/.
        log(f"  Conservando {PERSISTENT_DISK.name} ({PERSISTENT_DISK.stat().st_size // 1048576} MB)")
        def remove(p):
            if p.is_symlink() or not p.is_dir():
                p.unlink()
            else:
                shutil.rmtree(p)
        for p in list(BUILD.iterdir()):
            if p == DIST:
                for child in list(DIST.iterdir()):
                    if child != PERSISTENT_DISK:
                        remove(child)
            else:
                remove(p)
        log(f"[OK]    {PERSISTENT_DISK.name} conservado sin copiar")
    elif BUILD.exists():
        shutil.rmtree(BUILD)
    log("[OK] Limpieza completa")
