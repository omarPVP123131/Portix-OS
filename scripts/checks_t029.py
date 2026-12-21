#!/usr/bin/env python3
"""Predicados estrictos para las sustituciones T-029 (binario Alpine real)."""

import re
import time


def package_verified_busybox(text):
    """Exige, en orden, descarga HTTPS, SHA-256 completo e instalación."""
    download = re.search(r"\[\+\] Descargando https://10\.0\.2\.2:8443/busybox-static\.pkg -> [^\r\n]+", text)
    if not download:
        return False, "falta descarga HTTPS del paquete Alpine"
    completed = re.search(r"\[\+\] Descarga completada: [1-9][0-9]* bytes", text[download.end():])
    if not completed:
        return False, "falta confirmación de descarga no vacía"
    after_download = download.end() + completed.end()
    verification = re.search(r"\[\+\] SHA-256 verificado: [0-9a-fA-F]{64}\b", text[after_download:])
    if not verification:
        return False, "falta SHA-256 completo posterior a la descarga"
    since = after_download + verification.end()
    installation = "[OK] Paquete 'busybox-static' (1.36.1-r31 (Alpine v3.20)) instalado exitosamente."
    if installation not in text[since:]:
        return False, "falta confirmación posterior de instalación"
    return True, "descarga, SHA-256 e instalación confirmadas en orden"


def output_busybox(text, expected_line):
    """Exige línea exacta entre la entrada Ring 3 y salida 0 del MISMO PID."""
    if not expected_line or "\n" in expected_line or "\r" in expected_line:
        return False, "línea esperada inválida"
    entry = re.compile(r"^\[R3\] enter PID=(\d+) name='/bin/busybox'(?:\s|$)", re.MULTILINE)
    for m in entry.finditer(text):
        pid = m.group(1)
        output = re.search(r"^PROC: exit PID=" + re.escape(pid) + r" name='/bin/busybox' code=(-?\d+)(?:\s|$)",
                           text[m.end():], re.MULTILINE)
        if output is None:
            continue
        body = text[m.end():m.end() + output.start()]
        if output.group(1) != "0":
            return False, f"busybox PID={pid} salió con código {output.group(1)}"
        if expected_line not in body.splitlines():
            return False, f"busybox PID={pid} no emitió la línea exacta esperada"
        return True, f"busybox PID={pid}, línea exacta y salida 0"
    return False, "falta entrada y salida del mismo PID de /bin/busybox"


def register_package_busybox(runner, start, label):
    """Registra el predicado de instalación sin inventar PASS en --only."""
    if hasattr(runner, "_section_active") and not runner._section_active():
        runner.omitidas += 1
        return True
    with runner.log_lock:
        text = runner.log[start:]
    ok, detail = package_verified_busybox(text)
    runner.results[label] = ok
    print(f"  {'✓' if ok else '✗'} {label} [{'PASS' if ok else 'FAIL'}] ({detail})", flush=True)
    return ok


def run_busybox(runner, send, command, expected_line, label, timeout=15.0):
    """Envía una orden y exige línea exacta y salida 0 del PID del ELF externo."""
    if hasattr(runner, "_section_active") and not runner._section_active():
        runner.omitidas += 1
        return True
    with runner.log_lock:
        start = len(runner.log)
    if hasattr(runner, "_spans"):
        runner._spans.append((start, label))
    send(command)
    limit = time.monotonic() + timeout
    ok = False
    detail = "sin salida del proceso"
    text = ""
    while time.monotonic() < limit:
        with runner.log_lock:
            text = runner.log[start:]
        ok, detail = output_busybox(text, expected_line)
        if ok:
            break
        if runner.proc is not None and runner.proc.poll() is not None:
            break
        time.sleep(0.05)
    runner.results[label] = ok
    print(f"  {'✓' if ok else '✗'} {label} [{'PASS' if ok else 'FAIL'}] ({detail})", flush=True)
    if ok:
        # El prompt de la orden se emite antes de la entrada Ring 3; se busca
        # únicamente después de la salida observada, no en el eco previo.
        end = text.rfind("PROC: exit PID=")
        runner.wait_for_pattern("root@portix:", start_idx=start + max(end, 0), timeout=5.0)
    return ok
