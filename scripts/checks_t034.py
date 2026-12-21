#!/usr/bin/env python3
"""Veredictos estrictos para la prueba de salida de grupos desde otro núcleo."""
import re

NAME = "/usr/local/t034"


def result(text, mode, value=0):
    text = text.replace("\r", "")
    entries = list(re.finditer(r"(?m)^\[R3\] enter PID=(\d+) name='" + re.escape(NAME) + r"'(?:\s|$)", text))
    if len(entries) != 1:
        return False, False, "sin entrada inequívoca de t034"
    entry = entries[0]
    pid = entry.group(1)
    end = re.search(r"(?m)^PROC: exit PID=" + re.escape(pid) + r" name='" + re.escape(NAME) + r"' code=(-?\d+)(?:\s|$)", text[entry.end():])
    if not end:
        return False, False, f"PID {pid} no ha terminado"
    observed = int(end.group(1))
    expected = value if mode in ("direct", "asleep") else 0
    body = text[entry.end():entry.end() + end.start()]
    if mode in ("direct", "asleep"):
        mark = f"[T034-AP] cpu=1 exit_group={value}"
        if mode == "asleep":
            leader = "[T034-LIDER] exit(2) antes del cierre del grupo"
            branch = f"[T-005] lider de consola cerrado desde un AP: lo termina el BSP (PID {pid})"
            if leader not in body.splitlines() or branch not in body.splitlines():
                return False, True, f"PID {pid}: no se observó la rama del líder dormido cerrado desde AP"
    elif mode == "wait":
        mark = f"[T034-WAIT] code={value} esperado={(value & 255) << 8} observado={(value & 255) << 8} pid_correcto=true OK"
    elif mode == "wait-asleep":
        status = (value & 255) << 8
        m = re.search(rf"(?m)^\[T034-WAIT-DORMIDO\] hijo=(\d+) code={value} esperado={status} observado={status} pid_correcto=true OK$", body)
        if not m:
            return False, True, f"PID {pid}: falta estado exacto del hijo dormido"
        child = m.group(1)
        leader = body.find(f"[T-005] lider pid={child} salio con hilos vivos: espera al ultimo\n")
        ap = body.find(f"[T034-AP] cpu=1 exit_group={value}\n")
        if leader < 0 or ap < 0 or not (leader < ap < m.start()):
            return False, True, f"PID {pid}: no se observó al hijo dormir antes de exit_group"
        mark = m.group(0)
    elif mode == "sigkill":
        mark = "[T034-SIGKILL] esperado=9 observado=9 pid_correcto=true OK"
    elif mode == "sigkill-threads":
        m = re.search(r"(?m)^\[T034-SIGKILL-HILOS\] hijo=(\d+) listo=true envio=true esperado=9 observado=9 pid_correcto=true sin_proceso=true OK$", body)
        if not m:
            return False, True, f"PID {pid}: falta estado exacto de SIGKILL multihilo"
        child = m.group(1)
        start_ap = body.find("[T034-VICTIMA] hilo activo en CPU 1\n")
        start_leader = body.find(f"[T-005] lider pid={child} salio con hilos vivos: espera al ultimo\n")
        parent = body.find(f"[T034-PADRE] SIGKILL a hijo={child}\n")
        if min(start_ap, start_leader, parent) < 0 or not (start_ap < parent and start_leader < parent < m.start()):
            return False, True, f"PID {pid}: no se confirmó el líder dormido antes del SIGKILL externo"
        mark = m.group(0)
    else:
        raise ValueError("modo desconocido")
    if observed != expected:
        return False, True, f"PID {pid}: código observado {observed}, esperado {expected}"
    if mark not in body.splitlines() or "[T034-ERROR]" in body:
        return False, True, f"PID {pid}: falta la línea exacta esperada"
    return True, True, f"PID {pid}: marca exacta y código {observed}"
