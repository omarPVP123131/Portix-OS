#!/usr/bin/env python3
"""[T-225] Fuzzer de llamadas al sistema (RFC-0006, punto 6).

Arranca build/dist/portix.img en QEMU (con -snapshot: la imagen no cambia),
espera a PID 1 y ejecuta por el puerto serie

    run portix-fuzz --seed S --secs T --threads K --round-secs R

(userland/bin/portix-fuzz/src/stress.rs): hilos con llamadas al azar por las
dos ABI mientras otro hilo mapea, protege y desmapea la memoria a la que
apuntan. Vigila el serie hasta agotar los minutos pedidos y apunta cada parada
con la semilla que la reproduce:

  * `[PORTIX-FUZZ-PARADA]` — el hijo de una ronda murió por una señal, salió con
    error o no terminó (lo informa el propio portix-fuzz);
  * pánico o excepción del núcleo (`=== KERNEL PANIC ===`, `[EXCEPTION-K]`...);
  * QEMU termina solo (triple fallo con -no-reboot);
  * colgado: ninguna ronda nueva en mucho más tiempo del que dura una; se pide
    el volcado SMP (^]) antes de cerrar.

Tras una parada del núcleo vuelve a arrancar con otra semilla hasta agotar el
tiempo. Las paradas con la misma firma se agrupan: cada firma distinta es un
ticket (RFC-0006). El informe queda en build/logs/fuzz-informe.json y cada
arranque en build/logs/fuzz-<n>.log.

    python3 scripts/fuzz_syscalls.py                    # 5 min (lo de la suite completa)
    python3 scripts/fuzz_syscalls.py --minutes 60       # la nocturna
    python3 scripts/fuzz_syscalls.py --seed 0x1234   # reproduce: la 1.ª ronda usa esa semilla

Sale con 0 aunque haya paradas (sólo se informan: «cero paradas» es el criterio
de T-065); `--strict` sale con 1 si hay alguna. Sale con 1 si Portix no llega
a PID 1 o portix-fuzz no arranca el estrés (fallo de la prueba, no del núcleo).
"""
from __future__ import annotations

import argparse
import json
import os
import re
import secrets
import sys
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ci_boot  # noqa: E402
import install_check  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
REPORT = ci_boot.LOGS / "fuzz-informe.json"

START_MARKER = "[PORTIX-FUZZ-ESTRES]"
ROUND_MARKER = "[PORTIX-FUZZ-RONDA]"
STOP_MARKER = "[PORTIX-FUZZ-PARADA]"
PASS_MARKER = "[PORTIX-FUZZ-ESTRES-PASS]"
FAIL_MARKER = "[PORTIX-FUZZ-ESTRES-FAIL]"
KERNEL_FAILURE_MARKERS = (*ci_boot.FAILURE, "[EXCEPTION-K]")
SMP_DUMP_KEY = b"\x1d"  # ^]: process::smp_dump() en el serie

# Lo que portix-fuzz espera a un hijo antes y después de SIGKILL
# (EXIT_GRACE_TICKS y KILL_GRACE_TICKS de stress.rs, en segundos).
CHILD_GRACE_SECONDS = 20
# Margen extra sobre la ronda más esas esperas antes de declarar colgado.
HANG_MARGIN_SECONDS = 60
# Plazo para que aparezca la cabecera del estrés tras enviar la orden.
START_TIMEOUT_SECONDS = 60
# No merece la pena arrancar otra vez con menos de esto por delante.
MIN_RUN_SECONDS = 30
MAX_ANNOTATIONS = 8

ROUND_RE = re.compile(r"\[PORTIX-FUZZ-RONDA\] n=(\d+) semilla=(0x[0-9a-fA-F]+) t=\d+s llamadas=(\d+)")
STOP_RE = re.compile(r"\[PORTIX-FUZZ-PARADA\] tipo=(\S+) ronda=(\d+) semilla=(0x[0-9a-fA-F]+)")
TOTALS_RE = re.compile(r"\[PORTIX-FUZZ-ESTRES-(?:PASS|FAIL)\].*?(\d+) rondas, (\d+) llamadas")
HEX_RE = re.compile(r"0x[0-9a-fA-F]+")
NUMBER_RE = re.compile(r"\b\d+\b")
RUST_LIBRARY_RE = re.compile(r"\S*/lib/rustlib/src/rust/")
# «  syscall: linux 9 pid=42 cpu=1 (dentro)», del manejador de pánico (T-225).
SYSCALL_RE = re.compile(r"syscall: (nativa|linux) (\d+)")
MASK64 = (1 << 64) - 1


@dataclass
class Stop:
    """Una parada: `kind` como `senal-11`, `panico`, `colgado`...; `signature` agrupa las iguales."""
    kind: str
    signature: str
    seed: str | None
    round: int | None
    log: str
    boot: int


@dataclass
class BootResult:
    boot: int
    seed: str
    log: str
    outcome: str  # fin, panico, colgado, qemu-termino, plazo, sin-pid1, sin-estres
    rounds: int = 0
    calls: int = 0
    stops: list[Stop] = field(default_factory=list)

    @property
    def infrastructure_failed(self) -> bool:
        return self.outcome in ("sin-pid1", "sin-estres")


def splitmix64(state: int) -> tuple[int, int]:
    """Un paso de SplitMix64 (el mismo que plan::splitmix64): (estado nuevo, salida)."""
    state = (state + 0x9E3779B97F4A7C15) & MASK64
    z = state
    z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK64
    z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK64
    return state, z ^ (z >> 31)


def boot_seed(master: int, boot: int) -> int:
    """Semilla del arranque `boot`: la maestra en el primero y otra cadena en los demás.

    portix-fuzz encadena las rondas con plan::next_round_seed; con el siguiente
    eslabón de esa cadena el segundo arranque repetiría las rondas del primero.
    """
    if boot == 0:
        return master
    return splitmix64((master ^ (boot * 0xA24BAED4963EE407)) & MASK64)[1]


def last_round(text: str) -> tuple[int, str] | None:
    """(número, semilla) de la última ronda empezada: la que estaba en curso si el núcleo cayó."""
    rounds = ROUND_RE.findall(text)
    if not rounds:
        return None
    number, seed, _ = rounds[-1]
    return int(number), seed.lower()


def calls_before_last_round(text: str) -> int:
    """Llamadas acumuladas al empezar la última ronda (sin línea final, p. ej. tras un pánico)."""
    rounds = ROUND_RE.findall(text)
    return int(rounds[-1][2]) if rounds else 0


def userland_stops(text: str, log: str, boot: int) -> list[Stop]:
    """Paradas que informa portix-fuzz (`[PORTIX-FUZZ-PARADA]`)."""
    return [Stop(kind=kind, signature=f"portix-fuzz: {kind}", seed=seed.lower(), round=int(number),
                 log=log, boot=boot)
            for kind, number, seed in STOP_RE.findall(text)]


def kernel_failure(text: str) -> str | None:
    """Primer marcador de fallo del núcleo que aparece en `text`."""
    found = [(text.find(m), m) for m in KERNEL_FAILURE_MARKERS if m in text]
    return min(found)[1] if found else None


def failure_signature(text: str, marker: str) -> str:
    """Firma estable de un fallo del núcleo para agrupar repeticiones.

    Pánico: «at fichero:línea» (la biblioteca de Rust sin la ruta del
    toolchain), el mensaje con direcciones y números cambiados por 0x? y N
    (`memory allocation of N bytes`) y la syscall en curso (ABI y número, sin
    pid ni cpu). [EXCEPTION-K]: el motivo y el RIP (sin cpu, pid ni registros,
    que cambian de una vez a otra).
    """
    tail = text[text.find(marker):]
    lines = [line.strip() for line in tail.splitlines()]
    if marker == "[EXCEPTION-K]":
        first = lines[0][len(marker):].strip()
        reason = first.split(" cpu=")[0]
        rip = re.search(r"RIP=(0x[0-9a-fA-F]+)", first)
        return f"[EXCEPTION-K] {reason}" + (f" RIP={rip.group(1).lower()}" if rip else "")
    parts = []
    for line in lines[1:9]:
        if line.startswith("at "):
            parts.append(RUST_LIBRARY_RE.sub("rust/", line))
        elif line.startswith("msg:"):
            parts.append(NUMBER_RE.sub("N", HEX_RE.sub("0x?", line)))
        elif match := SYSCALL_RE.match(line):
            parts.append(f"syscall {match.group(1)} {match.group(2)}")
    return f"{marker} {' | '.join(parts)}".strip()


def group_by_signature(stops: list[Stop]) -> list[dict]:
    """Paradas distintas: una entrada por firma, con cuántas veces y la primera semilla."""
    groups: dict[str, dict] = {}
    for stop in stops:
        group = groups.setdefault(stop.signature, {"firma": stop.signature, "tipo": stop.kind, "veces": 0,
                                                   "semilla": stop.seed, "ronda": stop.round, "log": stop.log})
        group["veces"] += 1
    return sorted(groups.values(), key=lambda g: -g["veces"])


# [T-283, RFC-0005] portix-fuzz es nativo y fuzzea a propósito también la tabla de Linux por la
# puerta `syscall` (userland/bin/portix-fuzz/src/plan.rs): con la frontera entre las dos ABI en
# `strict` esas llamadas se quedarían en la puerta (ENOSYS) sin llegar a la tabla. Antes del
# estrés la frontera pasa a `watch`; la VM arranca con -snapshot, así que la imagen no cambia.
ABI_WATCH_COMMAND = "run sh -c 'echo watch > /proc/sys/portix/abi'"


def fuzz_command(seed: int, seconds: int, threads: int, round_secs: int) -> str:
    return f"run portix-fuzz --seed {seed:#x} --secs {seconds} --threads {threads} --round-secs {round_secs}"


def qemu_command(image: Path, memory: str, cpus: int) -> list[str]:
    command = ci_boot.qemu_base(memory)
    command[command.index("-smp") + 1] = str(cpus)
    return [*command, "-snapshot", "-serial", "stdio",
            "-drive", f"format=raw,file={image},if=ide,index=0,media=disk"]


def run_boot(boot: int, seed: int, end: float, args: argparse.Namespace) -> BootResult:
    """Un arranque: PID 1, estrés hasta `end` (reloj monotónico) y vigilancia del serie."""
    ci_boot.LOGS.mkdir(parents=True, exist_ok=True)
    log = ci_boot.LOGS / f"fuzz-{boot}.log"
    result = BootResult(boot=boot, seed=f"{seed:#018x}", log=str(log.relative_to(ROOT)), outcome="plazo")
    command = qemu_command(args.img, args.memory, args.cpus)
    print(f"[FUZZ] arranque {boot}: semilla {seed:#018x}: {' '.join(command)}", flush=True)
    console = install_check._SerialConsole(command, log)
    try:
        found = console.wait_for((install_check.READY_MARKER, *KERNEL_FAILURE_MARKERS),
                                 time.monotonic() + args.boot_timeout)
        if found != install_check.READY_MARKER:
            result.outcome = "sin-pid1"
            return result
        time.sleep(2)
        console.send(ABI_WATCH_COMMAND)
        time.sleep(2)
        seconds = max(args.round, int(end - time.monotonic()))
        start = console.send(fuzz_command(seed, seconds, args.threads, args.round))
        if console.wait_for((START_MARKER,), time.monotonic() + START_TIMEOUT_SECONDS, start) is None:
            result.outcome = "sin-estres"
            return result
        result.outcome = watch(console, start, seconds, args.round)
        if result.outcome == "colgado":
            console.send_raw(SMP_DUMP_KEY)
            time.sleep(15)
        elif result.outcome == "panico":
            time.sleep(3)  # el resto del pánico (registros) sigue llegando
        text = console.text(start)
    finally:
        console.close()
    record_stops(result, text)
    return result


def watch(console, start: int, seconds: int, round_secs: int) -> str:
    """Vigila el serie hasta el final del estrés o una parada del núcleo."""
    silence_limit = round_secs + CHILD_GRACE_SECONDS + HANG_MARGIN_SECONDS
    hard_deadline = time.monotonic() + seconds + silence_limit + 60
    last_progress, seen_rounds = time.monotonic(), 0
    while True:
        text = console.text(start)
        if kernel_failure(text):
            return "panico"
        if PASS_MARKER in text or FAIL_MARKER in text:
            return "fin"
        rounds = text.count(ROUND_MARKER)
        now = time.monotonic()
        if rounds != seen_rounds:
            seen_rounds, last_progress = rounds, now
        if console.process.poll() is not None:
            return "qemu-termino"
        if now - last_progress > silence_limit:
            return "colgado"
        if now > hard_deadline:
            return "plazo"
        time.sleep(1)


def record_stops(result: BootResult, text: str) -> None:
    """Rellena rondas, llamadas y paradas de `result` con lo que dijo el serie."""
    totals = TOTALS_RE.search(text)
    current = last_round(text)
    if totals:
        result.rounds, result.calls = int(totals.group(1)), int(totals.group(2))
    elif current:
        result.rounds, result.calls = current[0] + 1, calls_before_last_round(text)
    result.stops = userland_stops(text, result.log, result.boot)
    if result.outcome in ("panico", "colgado", "qemu-termino"):
        marker = kernel_failure(text)
        signature = failure_signature(text, marker) if marker else result.outcome
        result.stops.append(Stop(kind=result.outcome, signature=signature,
                                 seed=current[1] if current else None,
                                 round=current[0] if current else None,
                                 log=result.log, boot=result.boot))


def report(master: int, minutes: float, boots: list[BootResult]) -> dict:
    stops = [stop for boot in boots for stop in boot.stops]
    return {
        "semilla_maestra": f"{master:#018x}",
        "minutos": minutes,
        "rondas": sum(b.rounds for b in boots),
        "llamadas": sum(b.calls for b in boots),
        "arranques": [{k: v for k, v in asdict(b).items() if k != "stops"} for b in boots],
        "paradas": [asdict(s) for s in stops],
        "distintas": group_by_signature(stops),
    }


def publish(summary: dict) -> None:
    """Informe JSON, resumen del paso y anotaciones (en la CI)."""
    REPORT.parent.mkdir(parents=True, exist_ok=True)
    REPORT.write_text(json.dumps(summary, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    distinct = summary["distintas"]
    line = (f"{summary['rondas']} rondas, {summary['llamadas']} llamadas, {len(summary['paradas'])} paradas "
            f"({len(distinct)} distintas) en {summary['minutos']} min; semilla maestra {summary['semilla_maestra']}")
    print(f"[FUZZ] {line}", flush=True)
    for group in distinct:
        print(f"[FUZZ] parada x{group['veces']}: {group['firma']} (semilla {group['semilla']}, "
              f"ronda {group['ronda']}, {group['log']})", flush=True)
    if not os.environ.get("GITHUB_ACTIONS"):
        return
    print(f"::notice title=fuzzer de syscalls::{line}")
    for group in distinct[:MAX_ANNOTATIONS]:
        print(f"::warning title=fuzzer de syscalls (parada)::{group['firma']} — x{group['veces']}, "
              f"semilla {group['semilla']} ronda {group['ronda']}, {group['log']}. "
              f"Reproducir: python3 scripts/fuzz_syscalls.py --seed {group['semilla']} --minutes 2")
    step_summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if step_summary:
        rows = "".join(f"| {g['veces']} | `{g['firma']}` | `{g['semilla']}` | {g['ronda']} |\n" for g in distinct)
        with open(step_summary, "a", encoding="utf-8") as f:
            f.write(f"## Fuzzer de syscalls\n\n{line}\n\n")
            if rows:
                f.write("| Veces | Firma | Semilla | Ronda |\n|---|---|---|---|\n" + rows)


def parse_args(argv: list[str] | None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--minutes", type=float, default=5.0, help="tiempo total de estrés (def. 5)")
    parser.add_argument("--seed", type=lambda s: int(s, 0), help="semilla de la 1.ª ronda (def. al azar)")
    parser.add_argument("--threads", type=int, default=4, help="hilos de llamadas por ronda, 1-8 (def. 4)")
    parser.add_argument("--round", type=int, default=3, help="segundos por ronda (def. 3)")
    parser.add_argument("--cpus", type=int, default=4, help="CPU de la VM (def. 4)")
    parser.add_argument("--memory", default="1G", help="RAM de la VM (def. 1G)")
    parser.add_argument("--img", type=Path, default=ci_boot.DIST / "portix.img")
    parser.add_argument("--boot-timeout", type=float, default=300.0, help="segundos hasta PID 1")
    parser.add_argument("--strict", action="store_true", help="salir con 1 si hay paradas")
    args = parser.parse_args(argv)
    if not 1 <= args.threads <= 8 or not 1 <= args.round <= 60:
        parser.error("--threads va de 1 a 8 y --round de 1 a 60")
    return args


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    if not args.img.is_file():
        print(f"::error title=fuzzer de syscalls::no existe {args.img} (python3 scripts/build.py --no-run)")
        return 1
    master = args.seed if args.seed is not None else secrets.randbits(64)
    end = time.monotonic() + args.minutes * 60
    print(f"[FUZZ] semilla maestra {master:#018x}: {args.minutes} min, {args.threads} hilos, "
          f"rondas de {args.round} s, {args.cpus} CPU", flush=True)
    boots: list[BootResult] = []
    while not boots or end - time.monotonic() >= MIN_RUN_SECONDS:
        result = run_boot(len(boots), boot_seed(master, len(boots)), end, args)
        boots.append(result)
        print(f"[FUZZ] arranque {result.boot}: {result.outcome}, {result.rounds} rondas, "
              f"{len(result.stops)} paradas", flush=True)
        if result.infrastructure_failed:
            why = "no llegó a PID 1" if result.outcome == "sin-pid1" else "portix-fuzz no arrancó el estrés"
            print(f"::error title=fuzzer de syscalls::el arranque {result.boot} {why} ({result.log})")
            publish(report(master, args.minutes, boots))
            return 1
        if result.outcome == "plazo":
            break
    summary = report(master, args.minutes, boots)
    publish(summary)
    return 1 if args.strict and summary["paradas"] else 0


if __name__ == "__main__":
    sys.exit(main())
