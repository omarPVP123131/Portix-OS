"""[T-229] Comprobación de la suite: distribución española del teclado con teclas reales.

Pone `es` en /proc/sys/portix/keyboard (y comprueba que un nombre desconocido no la cambia), lanza
`portix-bench wm-keyboard` (el WM de T-247 con un lector de stdin bloqueado) y teclea por el 8042
emulado (`sendkey` de QEMU, scancodes de un teclado físico) un texto con teclas muertas, ñ, ¿ y ¡.
La Terminal del WM debe quedarse con el texto exacto en su línea pendiente. Después, con el ratón,
pulsa el botón de la barra (es → latam), que la aplica y la guarda en /etc/portix/keyboard; y, ya
fuera del WM, `init --keyboard` (el paso que init da al arrancar) devuelve `latam` aunque se haya
puesto `us`. Al final vuelve a `us` y borra lo guardado: las comprobaciones de después teclean con
nombres de teclas de un teclado estadounidense.

Fuera de `headless_runner.py` porque ese fichero está en la deuda de tamaño (T-260).
"""
from __future__ import annotations

import re
import time

NODE = "/proc/sys/portix/keyboard"
PROC_LABEL = "T-229: /proc/sys/portix/keyboard cambia a es y rechaza un nombre desconocido"
CLICK_LABEL = "T-229: el boton de la barra de portix-wm pasa de es a latam, la aplica y la guarda en /etc/portix/keyboard"
BOOT_LABEL = "T-229: init --keyboard (lo que init hace al arrancar) aplica la distribucion guardada (latam tras poner us)"
SAVED = "/etc/portix/keyboard"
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
        runner.omitidas += 4
        return
    idx = runner.get_log_len()
    runner.send_command(f"run sh -c 'echo es > {NODE}; echo fr > {NODE}; cat {NODE}; echo T229-TECLADO'")
    runner.wait_for_pattern(r"\nT229-TECLADO", start_idx=idx, timeout=10.0, regex=True)
    _check_proc_value(runner, idx, PROC_LABEL, "es")
    runner.wait_for_pattern("root@portix:", start_idx=idx + 1, timeout=10.0)
    try:
        idx = runner.get_log_len()
        runner.send_command("run portix-bench wm-keyboard")
        ready, _ = runner.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=15.0)
        if ready:
            for name in KEYS:
                runner.qmp("human-monitor-command", {"command-line": f"sendkey {name}"})
                time.sleep(0.15)
            # El botón (keyboard_layout.rs): 40 px a 172 de la derecha de la barra, que va de
            # x=8 a ancho-8 y de alto-46 a alto-4.
            width, height = runner._pantalla_wm(idx)
            runner._raton_clic(width - 160, height - 25)
        runner.check_pattern("[WM-TECLADO] distribucion=latam aplicada=si guardada=si", CLICK_LABEL,
                             start_idx=idx, timeout=10.0)
        runner.check_pattern(f"linea_pendiente='{as_serial_log(TYPED_TEXT)}'", TEXT_LABEL, start_idx=idx,
                             timeout=30.0, motivo=lambda: _seen_line(runner, idx, ready))
        runner._esperar_shell_tras("[T247-RESULTADO]", idx, timeout=10.0)
        idx = runner.get_log_len()
        runner.send_command(f"run sh -c 'echo us > {NODE}; /bin/init --keyboard; cat {NODE}; echo T229-INIT'")
        runner.wait_for_pattern(r"\nT229-INIT", start_idx=idx, timeout=10.0, regex=True)
        _check_proc_value(runner, idx, BOOT_LABEL, "latam")
        runner.wait_for_pattern("root@portix:", start_idx=idx + 1, timeout=10.0)
    finally:
        idx = runner.get_log_len()
        runner.send_command(f"run sh -c 'echo us > {NODE}; echo T229-US'")
        runner.wait_for_pattern(r"\nT229-US", start_idx=idx, timeout=10.0, regex=True)
        runner.wait_for_pattern("root@portix:", start_idx=idx + 1, timeout=10.0)
        idx = runner.get_log_len()
        runner.send_command(f"rm {SAVED}")
        runner.wait_for_pattern("root@portix:", start_idx=idx + 1, timeout=10.0)


def _check_proc_value(runner, idx: int, label: str, expected: str) -> None:
    """Las trazas del núcleo se cuelan entre las líneas de `sh`: vale la última línea que es solo
    el nombre de una distribución (lo que imprimió `cat`)."""
    with runner.log_lock:
        tail = runner.log[idx:]
    seen = [line.strip() for line in tail.split("\n") if line.strip() in ("us", "es", "latam", "fr")]
    ok = bool(seen) and seen[-1] == expected
    runner._tramos.append((idx, label))
    runner.results[label] = ok
    if not ok:
        runner._fail_if_kernel_halted(label)
    mark = "\033[32m✓\033[0m" if ok else "\033[31m✗\033[0m"
    print(f"  {mark} {label} [{'PASS' if ok else 'FAIL'}] (cat dio {seen[-1] if seen else 'nada'})")


def _seen_line(runner, idx: int, ready: bool) -> str:
    if not ready:
        return "el WM no llego a 'Servidor de ventanas listo'"
    with runner.log_lock:
        tail = runner.log[idx:]
    m = re.search(r"linea_pendiente='[^\r\n]*", tail)
    return m.group(0).encode("latin1", "replace").decode("utf-8", "replace") if m else "sin [WM-ENTRADA]"
