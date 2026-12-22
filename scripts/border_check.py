"""[T-058] Comprobaciones de la suite: la frontera entre las dos ABI (RFC-0005, RFC-0012 §9.5).

Corren detrás de las del CSPRNG (`random_check.run` en `headless_runner.py`):

1. `run abi-portix border` (prueba de armonía 5): en modo `watch` un nativo que usa `syscall`
   y un ELF de Linux hecho a mano que usa `int 0x80` pasan; en `strict` los dos reciben
   `-ENOSYS`; un ELF cuya nota «Portix» pide una ABI más nueva da `ENOEXEC` en `execve`. La
   línea `Abi:` de `/proc/self/status` dice `portix` con un cruce contado.
2. Cada uno de los cuatro procesos deja un aviso en dmesg, con su pid, la puerta y el modo
   (`permitida` en watch, `ENOSYS` en strict).
3. `/proc/abi` vuelve a estar en `strict` (el modo de partida desde T-283; la sonda deja el que
   había) y cuenta los cruces de las dos puertas, con al menos un rechazo en cada una.

Fuera de `headless_runner.py` porque ese fichero está en la deuda de tamaño (T-260).
"""
from __future__ import annotations

import re
import time

BORDER_LABEL = "T-058: frontera de ABI (vigilar deja pasar y cuenta; estricto da ENOSYS; nota nueva ENOEXEC)"
WARNINGS_LABEL = "T-058: cada cruce deja un aviso en dmesg con su pid, su puerta y el modo"
REPORT_LABEL = "T-058: /proc/abi de vuelta en estricto (el modo de partida, T-283) con los cruces de las dos puertas contados"
COMMAND = "run abi-portix border"
CHECKS = 3

PIDS_RE = re.compile(r"\[T058\] pids a=(\d+) b=(\d+) c=(\d+) d=(\d+) e=(\d+)")
WARNING_RE = re.compile(
    r"\[ABI\] aviso: pid=(\d+) \([^)]*\) personalidad (portix|linux) uso la puerta (syscall|int 0x80) "
    r"\(nr \d+\): (permitida|ENOSYS) \(modo (watch|strict)\)")
COUNT_RE = re.compile(r"Cruces (syscall desde portix|int 0x80 desde linux): (\d+) \(rechazados (\d+)\)")
MODE_RE = re.compile(r"Modo de la frontera\s*: (\w+)")


def expected_warnings(pids: tuple[str, ...]) -> dict[str, tuple[str, str, str, str]]:
    """Aviso que tiene que dejar cada pid: (personalidad, puerta, resultado, modo)."""
    a, b, c, d = pids[:4]
    return {
        a: ("portix", "syscall", "permitida", "watch"),
        b: ("linux", "int 0x80", "permitida", "watch"),
        c: ("portix", "syscall", "ENOSYS", "strict"),
        d: ("linux", "int 0x80", "ENOSYS", "strict"),
    }


def warnings_ok(pids: tuple[str, ...], text: str) -> tuple[bool, str]:
    seen = {m.group(1): m.groups()[1:] for m in WARNING_RE.finditer(text)}
    want = expected_warnings(pids)
    missing = [p for p, w in want.items() if seen.get(p) != w]
    return not missing, f"avisos de {len(want) - len(missing)}/4 pids" + (f"; faltan {missing}" if missing else "")


def report_ok(text: str) -> tuple[bool, str]:
    counts = {k: (int(n), int(r)) for k, n, r in COUNT_RE.findall(text)}
    mode = MODE_RE.search(text)
    ok = (mode is not None and mode.group(1) == "strict" and len(counts) == 2
          and all(n >= 2 and r >= 1 for n, r in counts.values()))
    return ok, f"modo {mode.group(1) if mode else '?'}; " + "; ".join(f"{k}: {n} ({r} rechazados)" for k, (n, r) in counts.items())


def _report(runner, idx: int, label: str, ok: bool, detail: str) -> None:
    runner._spans.append((idx, label))
    runner.results[label] = ok
    mark = "\033[32m✓\033[0m" if ok else "\033[31m✗\033[0m"
    print(f"  {mark} {label} [{'PASS' if ok else 'FAIL'}] ({detail})")


def run(runner) -> None:
    if not runner._section_active():
        runner.omitidas += CHECKS
        return
    idx = runner.get_log_len()
    runner.execute_and_verify(COMMAND, "[T058-FRONTERA-PASS]", BORDER_LABEL, timeout=20.0)
    # El veredicto ya está; el aviso del último hijo puede llegar un instante después.
    deadline = time.monotonic() + 3.0
    while time.monotonic() < deadline:
        with runner.log_lock:
            tail = runner.log[idx:]
        if len(WARNING_RE.findall(tail)) >= 4:
            break
        time.sleep(0.1)
    with runner.log_lock:
        tail = runner.log[idx:]
    pids = PIDS_RE.search(tail)
    ok, detail = warnings_ok(pids.groups(), tail) if pids else (False, "sin la línea [T058] pids")
    _report(runner, idx, WARNINGS_LABEL, ok, detail)
    idx2 = runner.get_log_len()
    runner.send_command("cat /proc/abi")
    runner.wait_for_pattern("Procesos que cruzaron", start_idx=idx2, timeout=10.0)
    with runner.log_lock:
        tail2 = runner.log[idx2:]
    ok, detail = report_ok(tail2)
    _report(runner, idx2, REPORT_LABEL, ok, detail)
