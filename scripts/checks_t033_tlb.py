#!/usr/bin/env python3
"""Predicado estricto de la sonda TLB; no inventa éxito ni contadores."""
import re

NAME = "/usr/local/t033tlb"


def result_tlb(text, mode):
    if mode not in ("solo", "hilos"):
        raise ValueError("modo inválido")
    text = text.replace("\r", "")
    entries = list(re.finditer(r"(?m)^\[R3\] enter PID=(\d+) name='" + re.escape(NAME) + r"'(?:\s|$)", text))
    if len(entries) != 1:
        return False, False, "sin entrada Ring 3 inequívoca", None
    entry = entries[0]
    pid = entry.group(1)
    end = re.search(r"(?m)^PROC: exit PID=" + re.escape(pid) + r" name='" + re.escape(NAME) + r"' code=(-?\d+)(?:\s|$)", text[entry.end():])
    if not end:
        return False, False, f"PID {pid} no terminó", None
    body = text[entry.end():entry.end() + end.start()]
    if int(end.group(1)) != 0:
        return False, True, f"PID {pid} salió con código {end.group(1)}", None
    if "[T033-ERROR]" in body:
        return False, True, "la sonda informó un error", None
    ap = "1" if mode == "hilos" else "sin-hilo"
    literals = (
        f"[T033-TLB] listo modo={mode} cpu_leader=0 cpu_ap={ap} paginas=4096",
        f"[T033-TLB] modo={mode} comienza=mmap paginas=4096",
        f"[T033-TLB] modo={mode} comienza=munmap paginas=4096",
        f"[T033-TLB] modo={mode} proteccion=3-antes-3-despues errno=12 reutilizacion=OK",
        f"[T033-TLB] PASS modo={mode}",
    )
    for literal in literals:
        if body.splitlines().count(literal) != 1:
            return False, True, f"falta o se duplicó: {literal}", None
    figures = []
    for phase in ("mmap", "munmap"):
        patron = (rf"(?m)^\[T033-TLB\] modo={mode} fase={phase} paginas=4096 "
                  rf"inicio=(\d+) fin=(\d+) delta=(\d+)$")
        found = list(re.finditer(patron, body))
        if len(found) != 1:
            return False, True, f"contador {phase} ausente o ambiguo", None
        a, b, delta = map(int, found[0].groups())
        if b < a or b - a != delta:
            return False, True, f"contador {phase} incoherente", None
        figures.append((a, b, delta, found[0].start()))
    if figures[0][1] != figures[1][0]:
        return False, True, "contadores de ambas fases no enlazan", None
    positions = [body.index(literals[0]), body.index(literals[1]), figures[0][3],
                  body.index(literals[2]), figures[1][3], body.index(literals[3]), body.index(literals[4])]
    if positions != sorted(positions) or len(set(positions)) != len(positions):
        return False, True, "etapas fuera de orden", None
    return True, True, f"PID {pid}: semántica exacta, salida 0", {"mmap": figures[0][2], "munmap": figures[1][2]}
