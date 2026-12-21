#!/usr/bin/env python3
"""Predicados del ejecutor b203; analizan hechos publicados por el invitado.

No descargan paquetes, no calculan el SHA-256 de un .deb y no sustituyen una
prueba en QEMU. Los controles de `pkg` deben proceder de la misma ejecución.
"""

import re

_PACKAGE = "libstdc++6_14.2.0-19"
_VERIFIED = re.compile(
    r"(?m)^\[DEB\] libstdc\+\+6_14\.2\.0-19_amd64\.deb: Size OK, "
    r"SHA256 ([0-9a-f]{16}) OK, control: libstdc\+\+6 14\.2\.0-19[ \t]*$"
)
_INSTALLED = re.compile(
    r"(?m)^\[DEB\] libstdc\+\+6 14\.2\.0-19 instalado \((\d+) entradas\)[ \t]*$"
)
_COMPLETED_PLAN = re.compile(r"(?m)^\[DEB-OK\] instalados: ([^\n]+)$")
_COUNTER = re.compile(
    r"(?m)^mmap_fichero_perezoso: tramos_vivos (\d+) registrados (\d+) "
    # [T-179] Desde f6dfa29 la línea sigue con los dos contadores de rellenos.
    r"paginas_desde_fichero (\d+) bytes (\d+)"
    r"(?: rellenos_fallidos \d+ rellenos_aplazados \d+)?[ \t]*$"
)
_LAZY = re.compile(r"\[SYS\] MMAP perezoso addr=0x[0-9A-Fa-f]+ pages=(\d+) prot=\d+ fd=\d+")
_EAGER = re.compile(r"\[SYS\] MMAP addr=0x[0-9A-Fa-f]+ pages=(\d+) fd=\d+")
_IRQ = re.compile(r"(?m)^irq0_perdidos: (\d+) irq0_peor_hueco_us: (\d+) irq0_sitio: pid (\d+) syscall (\d+) rip (0x[0-9a-fA-F]+)[ \t]*$")


def verify_libstdcpp(serial):
    """Exige verificación, instalación no vacía y plan completado, en orden.

    La dependencia puede instalarse con rustc o con Java. El prefijo de hash
    se usa sólo para reconocer el informe de pkg: la comparación íntegra de
    SHA-256 se hace dentro de pkg, contra el índice de la distribución.
    """
    serial = serial.replace("\r", "")
    verifications = list(_VERIFIED.finditer(serial))
    if not verifications:
        return False, "falta la verificacion completa informada por pkg"
    installs = [m for m in _INSTALLED.finditer(serial) if int(m.group(1)) > 0]
    if not installs:
        return False, "falta la instalacion individual con entradas"
    planes = list(_COMPLETED_PLAN.finditer(serial))
    for verified in verifications:
        for installed in installs:
            if installed.start() <= verified.end():
                continue
            for plan in planes:
                if plan.start() > installed.end() and _PACKAGE in plan.group(1).split():
                    return True, f"pkg informo Size y SHA256 OK ({verified.group(1)}); instalacion y plan completos"
    return False, "faltan instalacion o plan completos posteriores a la verificacion"


def pages_from_file(text):
    """Lee exactamente una línea completa de /proc/smp; None si falta o es ambigua."""
    matches = list(_COUNTER.finditer(text.replace("\r", "")))
    return int(matches[0].group(3)) if len(matches) == 1 else None


def verify_delta(before, after):
    """Exige dos lecturas y un delta en [1000, 34389); nunca inventa cero."""
    if before is None or after is None:
        return False, None
    delta = after - before
    return 1000 <= delta < 34389, delta


def verify_irq_java(text):
    """Dos límites de T-026; una línea real e inequívoca, sin inventar ceros."""
    found = list(_IRQ.finditer(text.replace("\r", "")))
    if len(found) != 1:
        return False, None, None
    lost, gap = map(int, found[0].groups()[:2])
    return lost < 600 and gap < 300000, lost, gap


def verify_mappings_java(text):
    """El llamador entrega SOLO la ventana de Java, sin las pruebas anteriores."""
    lazy = [int(x) for x in _LAZY.findall(text)]
    eager = [int(x) for x in _EAGER.findall(text)]
    lazy_max = max(lazy, default=0)
    eager_max = max(eager, default=0)
    return lazy_max >= 30000 and eager_max < 30000, lazy_max, eager_max
