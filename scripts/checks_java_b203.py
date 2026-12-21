#!/usr/bin/env python3
"""Predicados de la reproducción Java; ningún eco ni PID ajeno es suficiente."""
import re

NAME = "/usr/lib/jvm/java-21-openjdk-am"
MARKER = ("[T010-PASS] OpenJDK 21 de Debian sin modificar: hilos, pool, "
            "BlockingQueue, ficheros ext2, sleep, NPE con JIT, GC, excepciones")


def result_java(serial, mode):
    if mode not in ("version", "clase"):
        raise ValueError("modo de Java inválido")
    text = serial.replace("\r", "")
    entries = list(re.finditer(r"(?m)^\[R3\] enter PID=(\d+) name='" + re.escape(NAME) + r"'", text))
    if len(entries) != 1:
        return False, "falta entrada Ring 3 inequívoca"
    entry = entries[0]
    pid = entry.group(1)
    end = re.search(r"(?m)^PROC: exit PID=" + re.escape(pid) + r" name='" + re.escape(NAME) + r"' code=(\d+)\b", text[entry.end():])
    if not end:
        return False, f"falta salida de PID {pid}"
    if end.group(1) != "0":
        return False, f"PID {pid} terminó con código {end.group(1)}"
    window = text[entry.end():entry.end() + end.start()]
    if mode == "version":
        a = re.search(r'^openjdk version "21\.[^"\n]+"[^\n]*$', window, re.MULTILINE)
        b = re.search(r'^OpenJDK 64-Bit Server VM \(build 21\.[^\n]+$', window, re.MULTILINE)
        if not a or not b or a.start() >= b.start():
            return False, "faltan las líneas reales de versión y JVM en orden"
    else:
        if re.search(r"(?m)^\[T010-FAIL\]", window):
            return False, "la propia sonda informó fallo"
        positions = []
        for i in range(1, 9):
            found = list(re.finditer(rf"(?m)^T010-{i}: ok [^\n]+$", window))
            if len(found) != 1:
                return False, f"falta o está duplicado T010-{i}: ok"
            positions.append(found[0].start())
        mark = re.search(r"(?m)^" + re.escape(MARKER) + r"$", window)
        if positions != sorted(positions) or not mark or mark.start() <= positions[-1]:
            return False, "falta o está desordenado el veredicto final de la clase"
    return True, f"PID {pid}: salida comprobada y código 0"
