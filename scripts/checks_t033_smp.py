#!/usr/bin/env python3
"""Predicados inequívocos para T-033 SMP; los controles deben fallar por su causa exacta."""
import re

NAME = "/usr/local/t033smp"
MODES = ("control-munmap", "munmap", "control-protection", "protection")
ADDITIONAL_MODES = ("control-protection-local", "protection-local", "frames")


def expected_lines(mode):
    if mode not in MODES + ADDITIONAL_MODES:
        raise ValueError("modo inválido")
    prefix = f"[T033-SMP] modo={mode} "
    lines = [prefix + "inicio cpu_leader=0 cpu_ap=1 paginas=1"]
    if mode in ("munmap", "control-munmap", "frames"):
        lines.append(prefix + "fase=presente valor=49")
        if mode == "control-munmap":
            lines.append("[T033-SMP-ERROR] modo=control-munmap fase=desmapeada esperado=senal:11,codigo:1 observado=valor:49,codigo:0,faltas:0")
        else:
            lines.extend((prefix + "fase=desmapeada senal=11 codigo=1 direccion=correcta faltas=1",
                           prefix + "fase=remapeada inicial=0 nueva=90 candidata=183 aislada=si",
                           prefix + "fase=remapeo-directo inicial=0 nueva=109 candidatas=183,195 aisladas=si"))
    elif mode in ("protection-local", "control-protection-local"):
        lines.append(prefix + "fase=presente-local valor=77")
        if mode == "control-protection-local":
            lines.append("[T033-SMP-ERROR] modo=control-protection-local fase=protegida-local esperado=senal:11,codigo:2 observado=valor:77,codigo:0,faltas:0")
        else:
            lines.extend((prefix + "fase=protegida-local senal=11 codigo=2 direccion=correcta faltas=1",
                           prefix + "fase=restaurada-local valor=77"))
    else:
        lines.append(prefix + "fase=presente valor=77")
        if mode == "control-protection":
            lines.append("[T033-SMP-ERROR] modo=control-protection fase=protegida esperado=senal:11,codigo:2 observado=valor:77,codigo:0,faltas:0")
        else:
            lines.extend((prefix + "fase=protegida senal=11 codigo=2 direccion=correcta faltas=1",
                           prefix + "fase=restaurada valor=77"))
    lines.append(prefix + "fin cpu_leader=0 cpu_ap=1")
    if not mode.startswith("control-"):
        lines.append(f"[T033-SMP] PASS modo={mode}")
    return lines


def result_smp(text, mode):
    """(aprobado, terminado, detalle). El PID líder debe salir exactamente 0 o 1.

    Para los controles sólo se acepta la anomalía deliberada específica, no un
    error genérico ni una señal fatal. Otros PIDs de hilos no sustituyen al líder.
    """
    expected = expected_lines(mode)
    text = text.replace("\r", "")
    pattern_entry = r"(?m)^\[R3\] enter PID=(\d+) name='" + re.escape(NAME) + r"'(?:\s|$)"
    entries = list(re.finditer(pattern_entry, text))
    if len(entries) != 1:
        return False, False, "sin entrada Ring 3 inequívoca"
    entry = entries[0]
    pid = entry.group(1)
    pattern_output = (r"(?m)^PROC: exit PID=" + re.escape(pid) + r" name='" + re.escape(NAME)
                     + r"' code=(-?\d+)(?:\s|$)")
    outputs = list(re.finditer(pattern_output, text[entry.end():]))
    if not outputs:
        return False, False, f"PID líder {pid} no terminó"
    if len(outputs) != 1:
        return False, True, f"PID líder {pid} tiene salidas ambiguas"
    output = outputs[0]
    body = text[entry.end():entry.end() + output.start()]
    lines = body.splitlines()
    errors = [line for line in lines if line.startswith("[T033-SMP-ERROR]")]
    expected_code = 1 if mode.startswith("control-") else 0
    code = int(output.group(1))
    if code != expected_code:
        detail_error = f"; {errors[0]}" if len(errors) == 1 else ""
        return False, True, f"PID {pid} salió {code}, esperado {expected_code}{detail_error}"
    if mode.startswith("control-"):
        if len(errors) != 1 or errors[0] not in expected:
            return False, True, "control negativo sin la anomalía exacta"
        if any(line.startswith("[T033-SMP] PASS") for line in lines):
            return False, True, "un control negativo declaró PASS"
    elif errors:
        return False, True, "la sonda informó un error"
    positions = []
    for literal in expected:
        if lines.count(literal) != 1:
            return False, True, f"falta o se duplicó: {literal}"
        positions.append(lines.index(literal))
    if positions != sorted(positions) or len(set(positions)) != len(positions):
        return False, True, "etapas fuera de orden"
    if mode.startswith("control-"):
        return True, True, f"PID {pid}: detectó la omisión deliberada y salió 1"
    return True, True, f"PID {pid}: observaciones exactas y salida 0"
