#!/usr/bin/env python3
"""Audita dos comprobaciones de b203 sobre un registro serie REAL de QEMU.

Es una auditoría independiente del runner; no arranca QEMU ni certifica una
suite. El mensaje de SHA-256 demuestra que pkg informó haber verificado el
paquete; este análisis de texto no vuelve a calcular el hash del .deb.

Uso: python3 scripts/audit_evidence_b203.py build/serie_suite113e.log
"""

import argparse
import gzip
import re
import sys
from dataclasses import dataclass
from pathlib import Path

_PACKAGE = "libstdc++6_14.2.0-19"
_COMMAND_INSTALL = "run pkg deb-add openjdk-21-jre-headless"
_COMMAND_JAVA = "run /usr/lib/jvm/java-21-openjdk-amd64/bin/java -cp /usr/local T010Java"
_PROMPT = re.compile(r"(?m)^root@portix:[^\n]*?\$ ([^\n]+)$")
_COUNTER = re.compile(
    r"(?m)^mmap_fichero_perezoso: tramos_vivos (\d+) registrados (\d+) "
    # [T-179] Desde f6dfa29 la línea sigue con los dos contadores de rellenos.
    r"paginas_desde_fichero (\d+) bytes (\d+)"
    r"(?: rellenos_fallidos \d+ rellenos_aplazados \d+)?\s*$"
)
_VERIFIED = re.compile(
    r"(?m)^\[DEB\] libstdc\+\+6_14\.2\.0-19_amd64\.deb: Size OK, "
    r"SHA256 ([0-9a-f]{16}) OK, control: libstdc\+\+6 14\.2\.0-19\s*$"
)
_INSTALLED = re.compile(r"(?m)^\[DEB-OK\] instalados: ([^\n]+)$")


@dataclass(frozen=True)
class Evidence:
    pages_before: int
    pages_after: int
    prefix_sha256: str

    @property
    def delta(self):
        return self.pages_after - self.pages_before


def _counter(text, context):
    reads = list(_COUNTER.finditer(text))
    if len(reads) != 1:
        raise ValueError(f"{context}: se esperaba una lectura completa, encontradas {len(reads)}")
    return int(reads[0].group(3))


def audit(text):
    """Exige verificación e instalación de libstdc++6 y dos lecturas acotadas.

    La lectura inicial debe pertenecer a la orden inmediatamente anterior a la
    instalación de Java; la final, a la primera orden tras [T010-PASS]. No se
    reemplaza una lectura ausente por cero ni se aceptan nombres en una URL.
    """
    text = text.replace("\r", "")
    commands = list(_PROMPT.finditer(text))
    install = next((i for i, m in enumerate(commands) if m.group(1).strip() == _COMMAND_INSTALL), None)
    if install is None or install == 0:
        raise ValueError("no aparece la orden de instalación de Java con su lectura previa")
    if commands[install - 1].group(1).strip() != "cat /proc/smp":
        raise ValueError("la orden anterior a Java no es cat /proc/smp")
    before = _counter(text[commands[install - 1].end():commands[install].start()], "lectura anterior")

    previous_java = text[:commands[install].start()]
    verified = _VERIFIED.search(previous_java)
    if not verified:
        raise ValueError("no hay confirmación completa de tamaño y SHA-256 de libstdc++6")
    installation = next(
        (m for m in _INSTALLED.finditer(previous_java, verified.end()) if _PACKAGE in m.group(1).split()),
        None,
    )
    if installation is None:
        raise ValueError("no hay confirmación posterior de instalación de libstdc++6")

    index_java = next(
        (i for i in range(install + 1, len(commands)) if commands[i].group(1).strip() == _COMMAND_JAVA),
        None,
    )
    if index_java is None:
        raise ValueError("no aparece la orden de la sonda Java")
    next_item = index_java + 1
    if next_item >= len(commands) or commands[next_item].group(1).strip() != "cat /proc/smp":
        raise ValueError("falta la lectura de /proc/smp inmediatamente posterior a Java")
    output_java = text[commands[index_java].end():commands[next_item].start()]
    if not re.search(r"(?m)^\[T010-PASS\]", output_java):
        raise ValueError("la sonda Java no declaró T010-PASS antes de la siguiente orden")
    limit = commands[next_item + 1].start() if next_item + 1 < len(commands) else len(text)
    after = _counter(text[commands[next_item].end():limit], "lectura posterior")
    delta = after - before
    if not 1000 <= delta < 34389:
        raise ValueError(f"delta fuera del intervalo exigido [1000, 34389): {delta}")
    return Evidence(before, after, verified.group(1))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("record", nargs="+", type=Path, help="registro serie guardado por el runner")
    args = parser.parse_args(argv)
    failures = 0
    for path in args.record:
        try:
            if path.suffix == ".gz":
                with gzip.open(path, "rt", encoding="utf-8", errors="replace") as file:
                    content = file.read()
            else:
                content = path.read_text(encoding="utf-8", errors="replace")
            result = audit(content)
        except (OSError, EOFError, ValueError) as exc:
            failures += 1
            print(f"[FALLO] {path}: {exc}")
            continue
        print(
            f"[PASS] {path}: libstdc++6 verificada e instalada según pkg "
            f"(prefijo SHA-256={result.prefix_sha256}); "
            f"páginas antes={result.pages_before}, después={result.pages_after}, "
            f"delta={result.delta}"
        )
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
