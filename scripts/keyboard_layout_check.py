"""[T-229] Comprobación de la suite: distribución española del teclado con teclas reales.

Pone `es` en /proc/sys/portix/teclado (y comprueba que un nombre desconocido no la cambia), lanza
`portix-bench wm-teclado` (el WM de T-247 con un lector de stdin bloqueado) y teclea por el 8042
emulado (`sendkey` de QEMU, scancodes de un teclado físico) un texto con teclas muertas, ñ, ¿ y ¡.
La Terminal del WM debe quedarse con el texto exacto en su línea pendiente. Al final vuelve a `us`:
las comprobaciones de después teclean con nombres de teclas de un teclado estadounidense.

Fuera de `headless_runner.py` porque ese fichero está en la deuda de tamaño (T-260).
"""
from __future__ import annotations

import re
import time

NODE = "/proc/sys/portix/teclado"
PROC_LABEL = "T-229: /proc/sys/portix/teclado cambia a es y rechaza un nombre desconocido"
TEXT_LABEL = "T-229: con la distribucion es, portix-wm recibe del 8042 teclas muertas, ñ, ¿ y ¡ (¿Qué? ñandú, pingüino ¡sí!)"

TYPED_TEXT = "¿Qué? ñandú, pingüino ¡sí!"
# Nombres de `sendkey` (posiciones de un teclado US) de cada pulsación con la distribución `es`:
# ´ en la tecla del apóstrofo, ¨ con Mayúsculas, ñ en la del punto y coma, ¡ ¿ en la del igual.
KEYS = ["shift-equal", "shift-q", "u", "apostrophe", "e", "shift-minus", "spc",
        "semicolon", "a", "n", "d", "apostrophe", "u", "comma", "spc",
        "p", "i", "n", "g", "shift-apostrophe", "u", "i", "n", "o", "spc",
        "equal", "s", "apostrophe", "i", "shift-1"]


def as_serial_log(text: str) -> str:
    """El registro de la serie se decodifica como Latin-1: así se ven ahí los bytes UTF-8."""
    return text.encode("utf-8").decode("latin1")


def run(runner) -> None:
    if not runner._seccion_activa():
        runner.omitidas += 2
        return
    idx = runner.get_log_len()
    runner.send_command(f"run sh -c 'echo es > {NODE}; echo fr > {NODE}; cat {NODE}; echo T229-TECLADO'")
    runner.wait_for_pattern(r"\nT229-TECLADO", start_idx=idx, timeout=10.0, regex=True)
    _check_proc_value(runner, idx)
    runner.wait_for_pattern("root@portix:", start_idx=idx + 1, timeout=10.0)
    try:
        idx = runner.get_log_len()
        runner.send_command("run portix-bench wm-teclado")
        ready, _ = runner.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=15.0)
        if ready:
            for name in KEYS:
                runner.qmp("human-monitor-command", {"command-line": f"sendkey {name}"})
                time.sleep(0.15)
        runner.check_pattern(f"linea_pendiente='{as_serial_log(TYPED_TEXT)}'", TEXT_LABEL, start_idx=idx,
                             timeout=30.0, motivo=lambda: _seen_line(runner, idx, ready))
        runner._esperar_shell_tras("[T247-RESULTADO]", idx, timeout=10.0)
    finally:
        idx = runner.get_log_len()
        runner.send_command(f"run sh -c 'echo us > {NODE}; echo T229-US'")
        runner.wait_for_pattern(r"\nT229-US", start_idx=idx, timeout=10.0, regex=True)
        runner.wait_for_pattern("root@portix:", start_idx=idx + 1, timeout=10.0)


def _check_proc_value(runner, idx: int) -> None:
    """Las trazas del núcleo se cuelan entre las líneas de `sh`: vale la última línea que es solo
    el nombre de una distribución (lo que imprimió `cat`)."""
    with runner.log_lock:
        tail = runner.log[idx:]
    seen = [line.strip() for line in tail.split("\n") if line.strip() in ("us", "es", "latam", "fr")]
    ok = bool(seen) and seen[-1] == "es"
    runner._tramos.append((idx, PROC_LABEL))
    runner.results[PROC_LABEL] = ok
    if not ok:
        runner._fail_if_kernel_halted(PROC_LABEL)
    mark = "\033[32m✓\033[0m" if ok else "\033[31m✗\033[0m"
    print(f"  {mark} {PROC_LABEL} [{'PASS' if ok else 'FAIL'}] (cat dio {seen[-1] if seen else 'nada'})")


def _seen_line(runner, idx: int, ready: bool) -> str:
    if not ready:
        return "el WM no llego a 'Servidor de ventanas listo'"
    with runner.log_lock:
        tail = runner.log[idx:]
    m = re.search(r"linea_pendiente='[^\r\n]*", tail)
    return m.group(0).encode("latin1", "replace").decode("utf-8", "replace") if m else "sin [WM-ENTRADA]"
