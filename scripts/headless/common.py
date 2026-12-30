"""Constantes, tablas de reparto y utilidades compartidas por el paquete de la suite (T-272).
scripts/merge_chunks.py lee de aquí QUICK_SECTIONS, RING3_SECTIONS, CHUNKS y QUICK_CHUNKS sin
importarlo. También importa una sola vez las dependencias de scripts/ que usan los demás módulos.
"""

import os
import re

import qemu_console, keyboard_layout_check, font_check, random_check, border_check  # [2.2.0] consola por virtio-console (o UART); [T-229] teclado es; [T-227] fuente; [T-059] CSPRNG; [T-058] frontera

# [T-272] Directorio scripts/ (este módulo vive en scripts/headless/).
SCRIPTS_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Versión de referencia: la del núcleo. Las comprobaciones que esperan la
# versión impresa por un programa la toman de aquí (scripts/bump_version.py).
def _version_portix():
    _rs = os.path.join(SCRIPTS_DIR, "..", "kernel", "src", "version.rs")
    # T-232: con preversión (2.2.0-alpha.19) si la hay; se compara como texto, no como regex.
    _m = re.search(r'PORTIX_VERSION: &str = "(\d+\.\d+\.\d+(?:-(?:alpha|rc)\.\d+)?)"', open(_rs, encoding="utf-8").read())
    return _m.group(1) if _m else "0.0.0"
VERSION = _version_portix()
# T-232: el JSON de /api/status de httpd lleva la versión dos veces («version» y «web_server»):
# 165 bytes fijos más dos veces su longitud (175 con «2.1.1», 191 con «2.2.0-alpha.19»).
_API_STATUS_LENGTH = 165 + 2 * len(VERSION)
# [T-105, lote 5] Comprobación del apagado ACPI S5 (en el arranque con la raíz en NVMe).
SHUTDOWN_S5_LABEL = "Apagado ACPI S5: poweroff para la maquina y QEMU sale solo con codigo 0 (T-105)"
# [T-255] Media de ciclos por sched_yield en portix-bench (normal ~16 000 en TCG; un
# tick entero son decenas de millones): por encima de esto alguien roba la CPU.
MAX_YIELD_CYCLES = 500_000
YIELD_COST_LABEL = "Ring 3: sched_yield < 500000 ciclos de media sin nadie mas listo (T-255)"

if __package__.startswith("scripts."):
    from ..checks_b203 import (verify_libstdcpp, pages_from_file,
                                      verify_delta, verify_mappings_java)
    from ..image_paths import (DISKS_SILICON, private_copy, copy_sparse, clone_file_range, keep_exclusive,
                                 create_disk_pattern, create_disk_t090, create_disk_t209,
                                 create_t105_gpt_disk, inside_dist)
    from ..checks_t029 import run_busybox, register_package_busybox
    from ..safe_qmp import query_qmp
    from .. import ntp_suite
    from .. import dns_suite
    from ..repo_c import WARNINGS as WARNINGS_C
else:
    from checks_b203 import (verify_libstdcpp, pages_from_file,
                                     verify_delta, verify_mappings_java)
    from image_paths import (DISKS_SILICON, private_copy, copy_sparse, clone_file_range, keep_exclusive,
                               create_disk_pattern, create_disk_t090, create_disk_t209,
                               create_t105_gpt_disk, inside_dist)
    from checks_t029 import run_busybox, register_package_busybox
    from safe_qmp import query_qmp
    import ntp_suite
    import dns_suite
    from repo_c import WARNINGS as WARNINGS_C  # [T-216] -Wall -Wextra -Werror

RESET = "\033[0m"
BOLD = "\033[1m"
GREEN = "\033[32m"
RED = "\033[31m"
YELLOW = "\033[33m"
CYAN = "\033[36m"
WHITE = "\033[37m"

# [T-030] Toda imagen generada por este ejecutor vive bajo build/dist/.
PROJECT_ROOT = os.path.dirname(SCRIPTS_DIR)
DIST_IMAGES = os.path.join(PROJECT_ROOT, "build", "dist")
RUN_IMAGES = os.path.join(DIST_IMAGES, "pruebas", "run")


# [2.1.1] Suite rápida (cada push): secciones que no descargan ni compilan
# toolchains. Patrones como los de --only (subcadena del título, en minúsculas).
# La certificación sigue siendo la suite completa.
QUICK_SECTIONS = [
    "kernel boot", "t-025", "terminal built-in", "ring-3 elf binary loader",
    "real http ingest", "fat32 file persistence", "runtime loadable",
    "unified kernel shell", "ring-3 cli", "ring-3 interactive", "t-022", "t-023",
    "decoupled ring-3 window protocol",
    "posix conformance",
]
# [2.1.1] Suite COMPLETA repartida en trozos que corren en paralelo (CI). Cada
# trozo arranca su VM desde la imagen limpia, así que lleva consigo las secciones
# de las que depende. Unidos cubren las comprobaciones de la completa y el job
# final (scripts/merge_chunks.py) exige el total exacto y cero fallos.
# "dependientes": si el trozo ejecuta las comprobaciones que leen lo que dejan
# varias secciones (huella L2, T-001, L2b y las pruebas POSIX de toolchain).
# [2.2.0] Seis trozos, repartidos con los tiempos de la CI con KVM (run
# 46574972735, minutos de suite): base 4,8 (cargador ELF 2,0), ecosystem 4,4
# (T-004 2,1), rust-threads 3,7 (T-005b 3,1) y languages 3,5 (Python y Java 1,2
# cada uno). Base se parte en base + ring3 y languages en languages +
# python-java; T-004 y T-005b no se pueden partir y marcan el mínimo.
# Portix-Store va con ecosystem: lee el índice del `pkg update` de Real HTTP.
RING3_SECTIONS = [
    "ring-3 elf binary loader", "decoupled ring-3 window protocol",
    "ring-3 cli", "ring-3 interactive",
]
CHUNKS = {
    "base": {"secciones": [p for p in QUICK_SECTIONS
                           if p != "posix conformance" and p not in RING3_SECTIONS], "dependientes": False},
    "ring3": {"secciones": RING3_SECTIONS, "dependientes": False},
    "ecosystem": {"secciones": [
        "real http ingest", "t-029", "t1 y t-001", "t1b", "t1c", "fase b.1",
        "t-002", "t-003", "t-004", "posix conformance",
    ], "dependientes": True},
    "rust-threads": {"secciones": [
        "t-005b", "rust con hilos", "t-005 (", "t-017", "t-018", "t-031",
    ], "dependientes": False},
    # [2.2.0] Portix-Store (0,5 min) sale de ecosystem, el trozo más largo
    # (5,8 min en el run 46599767478), al más corto (2,6): sólo necesita el
    # índice que deja el `pkg update` de Real HTTP, que viene con ella.
    "languages": {"secciones": [
        "c++ con hilos", "nasm (", "t-015/t-028",
        "consola de texto del nucleo", "advanced terminal",
        "real http ingest", "portix-store",
    ], "dependientes": False},
    "python-java": {"secciones": ["python (", "java ("], "dependientes": False},
}
# [2.2.0] La suite RÁPIDA (cada push) también en trozos paralelos: en un solo
# job tardaba 4,9 min detrás de la preparación, el arranque, el perfil y la red
# (8,4 min el run). Unidos son exactamente QUICK_SECTIONS. POSIX va detrás
# de Real HTTP porque usa el índice y los paquetes que esa sección instala, como
# en ecosystem en la completa.
QUICK_CHUNKS = {
    "base": [p for p in CHUNKS["base"]["secciones"] if p != "real http ingest"],
    "ring3": RING3_SECTIONS + ["real http ingest", "posix conformance"],
}
# Pruebas de test_posix que comprueban gcc/make/DOOM instalados por secciones
# lentas (T-003, T-004, DOOM...). En la suite rápida se omiten; en la completa cuentan.
# Vacío desde la limpieza 2a: las nueve que había (2879, 2889, 2895, 2896, 2905,
# 2946, 2950, 2955 y 3010) solo miraban si existía un fichero y ahora son
# PENDIENTE o RESUMEN-DE-EPOCA, que no cuentan en ninguna suite.
POSIX_NEED_TOOLCHAIN = set()


def image_inside_dist(path):
    """Rechaza rutas externas, '..' y enlaces que salgan de build/dist/."""
    return inside_dist(path)


class KernelHalted(Exception):
    """[T-246] El núcleo está parado: ninguna prueba más puede pasar.

    Antes, tras una excepción del núcleo el runner seguía con cada prueba hasta su plazo
    y reintentaba («la orden llegó corrupta»): más de 10 minutos sin escribir nada.
    """


def parse_cpu_states(registers_text):
    """[T-246] Estado de cada CPU en la salida de `info registers -a`: lista de
    (cpu, rip, interrupts_enabled, halted). IF es el bit 9 de RFLAGS."""
    states = []
    cpu = 0
    for block in re.split(r"(?m)^CPU#(\d+)", registers_text)[1:]:
        if block.isdigit():
            cpu = int(block)
            continue
        rip = re.search(r"RIP=([0-9a-fA-F]+)", block)
        rflags = re.search(r"RFL=([0-9a-fA-F]+)", block)
        halted = re.search(r"HLT=(\d)", block)
        if rip and rflags:
            states.append((cpu, int(rip.group(1), 16), bool(int(rflags.group(1), 16) & 0x200),
                           bool(halted and halted.group(1) == "1")))
    return states


def kernel_halted_from_samples(samples, serial_grew):
    """[T-246] ¿Está parado el núcleo? Hace falta que no llegue nada por la serie entre la
    primera y la última muestra, y que en todas las muestras se cumpla una de estas:

    - una CPU duerme con las interrupciones desactivadas (`HLT=1`, IF=0): es `cli; hlt`,
      y en el núcleo eso solo aparece en caminos fatales (`halt_loop`, `ring3.rs`, el
      arranque fallido de `main.rs`). La otra CPU suele quedarse girando en `bkl::tomar`
      con IF=1 porque la muerta tenía el cerrojo grande (la ISO de la alpha.14);
    - todas las CPU tienen IF=0 (el bucle de #PF de T-244 sin `hlt`).

    Un núcleo vivo no cumple ninguna: la CPU ociosa duerme en `hlt` con IF=1."""
    if serial_grew or not samples or any(not states for states in samples):
        return False
    parked = all(any(halted and not interrupts for _cpu, _rip, interrupts, halted in states) for states in samples)
    masked = all(not interrupts for states in samples for _cpu, _rip, interrupts, _halted in states)
    return parked or masked


# [T-246] Segundos de serie quieta tras una `[EXCEPTION]` antes de mirar por QMP si el núcleo vive.
KERNEL_HALT_SILENCE_S = 3.0


def print_banner():
    print(f"{BOLD}{CYAN}======================================================================{RESET}")
    print(f"{BOLD}{CYAN}      PORTIX OS - AUTOMATED HEADLESS CI TEST RUNNER & SUITE           {RESET}")
    print(f"{BOLD}{CYAN}======================================================================{RESET}\n")



def _similar_lines(patron, text, regex=False, maximum=3):
    """[2.1.1] Diagnóstico de un check_pattern fallido: líneas del tramo que
    empiezan como el patrón esperado (su primer trozo literal, hasta el primer
    número). Distingue "no salió" de "salió distinto o partido" (p. ej. dos CPU
    escribiendo a la vez en el serie con KVM). Sólo informa."""
    base = re.split(r"[\\(\[.*+?{|^$]", patron)[0] if regex else patron
    # Corta en el primer número suelto («35544», «0x…»), no en el de una
    # palabra como «T004C».
    base = re.split(r"(?<![A-Za-z0-9])\d", base)[0].strip()
    if len(base) < 4:
        return []
    lines = text.splitlines()
    # Si nada empieza así, se acorta palabra a palabra («T004C ls: -rwx» →
    # «T004C ls:»): lo que salió en lugar de lo esperado también informa.
    while len(base) >= 4:
        seen_lines = [l.strip()[:300] for l in lines if base in l]
        if seen_lines:
            return seen_lines[-maximum:]
        if " " not in base:
            break
        base = base.rsplit(" ", 1)[0].strip()
    return []


def _expected_cpu_brand():
    """[2.1.1] Lo que la orden `cpu` de Portix debe leer del CPUID: con TCG la
    CPU de QEMU; con KVM (-cpu host) la del anfitrión (/proc/cpuinfo), de la que
    se exigen los primeros 20 caracteres (Portix recorta la marca a 36)."""
    if os.environ.get("PORTIX_ACCEL") == "tcg-max":
        return "QEMU TCG CPU"
    if _acceleration():
        try:
            for l in open("/proc/cpuinfo", encoding="utf-8", errors="replace"):
                if l.startswith("model name"):
                    return " ".join(l.split(":", 1)[1].split())[:20]
        except OSError:
            pass
    return "QEMU Virtual CPU"


def _acceleration():
    """[2.1.1] KVM si el anfitrión lo ofrece (los runners Linux de GitHub lo
    tienen). PORTIX_ACCEL=tcg fuerza la emulación (lo único que había hasta la
    2.2.0-alpha.19). PORTIX_ACCEL=tcg-max emula una CPU con XSAVE/AVX (`-cpu max`) para
    probar sin KVM el camino que usan los binarios x86-64-v3. PORTIX_ACCEL=tcg-mt
    fuerza TCG con un hilo por vCPU (MTTCG): acelera las secciones SMP sin KVM,
    a cambio de otro entrelazado de vCPU (los plazos de las sondas se miden igual)."""
    mode = os.environ.get("PORTIX_ACCEL", "auto")
    if mode == "tcg-max":
        return ["-cpu", "max"]
    if mode == "tcg-mt":
        return ["-accel", "tcg,thread=multi"]
    if mode != "tcg" and os.access("/dev/kvm", os.R_OK | os.W_OK):
        return ["-accel", "kvm", "-cpu", "host"]
    return []
