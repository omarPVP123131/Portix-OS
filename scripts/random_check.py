"""[T-059] Comprobaciones de la suite: el CSPRNG del núcleo (RFC-0007, etapa A).

Corren detrás de las de la ABI de Linux (`abi-linux clock` en `headless_runner.py`):

1. `run abi-linux random` lee 64 bytes cinco veces (getrandom con y sin GRND_RANDOM,
   /dev/urandom dos veces y /dev/random): ninguna lectura se repite ni es todo ceros, y la
   proporción de unos es la del azar. El hijo que lanza con fork+execve también sale bien.
2. `AT_RANDOM` distinto en cada `execve`: se lanza dos veces y se juntan los cuatro valores (dos
   de `run`, que pasa por `process_create`, y dos de los hijos, que pasan por `execve`). Tienen
   que ser cuatro y distintos; antes salían del pid y del contador del PIT.
3. La semilla sale de RDSEED si la CPU lo tiene, si no de RDRAND, y sólo sin ninguno de los
   dos del jitter del TSC: la línea `[T-059] CSPRNG sembrado con …` del arranque, cruzada con
   lo que el programa lee de CPUID. Con KVM (`-cpu host`, la certificación) es RDSEED o RDRAND.

Fuera de `headless_runner.py` porque ese fichero está en la deuda de tamaño (T-260).
"""
from __future__ import annotations

import re
import time

READS_LABEL = "T-059: getrandom, /dev/urandom y /dev/random dan bytes del CSPRNG que no se repiten"
AT_RANDOM_LABEL = "T-059: AT_RANDOM distinto en cada execve (cuatro procesos, por run y por execve)"
SEED_LABEL = "T-059: el CSPRNG se siembra con RDSEED o RDRAND si la CPU los tiene (si no, jitter del TSC)"
COMMAND = "run abi-linux random"
CHECKS = 3

AT_RANDOM_RE = re.compile(r"\[T059\] AT_RANDOM=([0-9a-f]{32}) pid=\d+ via=(create|execve)")
CPU_RE = re.compile(r"\[T059\] cpu rdrand=([01]) rdseed=([01])")
SEED_RE = re.compile(r"\[T-059\] CSPRNG sembrado con (RDSEED|RDRAND|solo jitter)")


def expected_source(rdrand: bool, rdseed: bool) -> str:
    if rdseed:
        return "RDSEED"
    return "RDRAND" if rdrand else "solo jitter"


def at_random_ok(values: list[tuple[str, str]]) -> bool:
    """Cuatro valores, distintos, ninguno a cero, dos de `create` y dos de `execve`."""
    hexes = [h for h, _ in values]
    routes = sorted(v for _, v in values)
    return (len(values) == 4 and len(set(hexes)) == 4 and "0" * 32 not in hexes
            and routes == ["create", "create", "execve", "execve"])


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
    runner.execute_and_verify(COMMAND, "[T059-RANDOM-PASS]", READS_LABEL, timeout=20.0)
    idx2 = runner.get_log_len()
    runner.send_command(COMMAND)
    runner.wait_for_pattern("[T059-RANDOM-", start_idx=idx2, timeout=20.0)
    # El hijo puede escribir su línea un instante después del resultado del padre.
    deadline = time.monotonic() + 3.0
    while time.monotonic() < deadline:
        with runner.log_lock:
            if len(AT_RANDOM_RE.findall(runner.log[idx:])) >= 4:
                break
        time.sleep(0.1)
    with runner.log_lock:
        tail, whole = runner.log[idx:], runner.log
    values = AT_RANDOM_RE.findall(tail)
    _report(runner, idx, AT_RANDOM_LABEL, at_random_ok(values),
            " ".join(f"{v}:{h[:8]}" for h, v in values) or "sin líneas AT_RANDOM")
    cpu = CPU_RE.search(tail)
    seed = SEED_RE.search(whole)
    want = expected_source(cpu.group(1) == "1", cpu.group(2) == "1") if cpu else None
    got = seed.group(1) if seed else None
    _report(runner, idx, SEED_LABEL, want is not None and got == want,
            f"cpu: {cpu.group(0)[7:] if cpu else 'sin línea'}; semilla: {got or 'sin la línea [T-059]'}")
