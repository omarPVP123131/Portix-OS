#!/usr/bin/env python3
"""Sonda A/B de T-023: trazas serie desactivadas y controlables en runtime.

Mide arranque + ``ls`` y ejerce ``/proc/sys/portix/serial_trace``. El control antiguo
termina con código 2 porque no cumple las condiciones; código 1 significa un
fallo del arnés. Todos los artefactos deben permanecer fuera del repositorio.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import time

if __package__:
    from .probe_t021_namespace import Console
else:
    from probe_t021_namespace import Console

REPO = Path(__file__).resolve().parents[1]
NODE = "/proc/sys/portix/serial_trace"
PREFIXES = ("[SYS]", "[RAMFS]", "SCHED:")


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while data := f.read(8 * 1024 * 1024):
            h.update(data)
    return h.hexdigest()


def copy_image(origin: Path, destination: Path) -> None:
    p = subprocess.run(
        ["cp", "--reflink=auto", "--sparse=auto", str(origin), str(destination)],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    if p.returncode:
        raise RuntimeError(f"no se pudo copiar la imagen: {p.stdout}")


def counts(text: str) -> dict[str, int]:
    return {p: text.count(p) for p in PREFIXES}


def value_node(text: str) -> str | None:
    m = re.search(r"(?m)^([01])\r*$", text)
    return m.group(1) if m else None


class Probe:
    def __init__(self, console: Console):
        self.c = console
        self.checks: dict[str, bool] = {}
        self.metrics: dict[str, object] = {}

    def prompts(self, start: int, amount: int = 2, timeout: float = 30.0) -> int:
        pos = start - 1
        limit = time.monotonic() + timeout
        for _ in range(amount):
            remaining = max(0.01, limit - time.monotonic())
            pos = self.c.wait("root@portix:", pos + 1, remaining)
        return pos

    def command(self, command: str, marker: str, timeout: float = 30.0) -> str:
        # El prompt puede llegar junto al eco ANTES de ejecutar la orden. Un
        # marcador al inicio de una línea de salida evita sincronizar con ese eco.
        while True:
            before = len(self.c.log)
            if not self.c._read(0) or len(self.c.log) == before:
                break
        start = self.c.command(command)
        patron = "total:" if marker == "total:" else "\n" + marker
        pos = self.c.wait(patron, start, timeout)
        end = self.c.wait("root@portix:", pos + len(patron), 15)
        return self.c.log[start:end]

    def run(self) -> None:
        self.c.wait("init process PID=1 registered", 0, 90)
        start = self.c.command("")
        self.prompts(start, 2, 20)

        span_ls = self.command("ls", "total:")
        self.checks["ls_sigue_funcionando"] = "Directorio:" in span_ls and "total:" in span_ls
        # Aún no se ha emitido ningún comando de control: el log contiene sólo
        # arranque, la línea inicial para obtener prompt y este `ls`.
        base = self.c.log
        self.metrics["arranque_ls_lineas"] = len(base.splitlines())
        self.metrics["arranque_ls_trazas"] = counts(base)
        self.checks["arranque_ls_menos_200_lineas"] = len(base.splitlines()) < 200
        self.checks["sin_trazas_por_defecto"] = not any(counts(base).values())

        span = self.command(f"run sh -c 'cat {NODE}; echo T023-C0'", "T023-C0")
        self.checks["nodo_inicia_en_cero"] = value_node(span) == "0"

        self.command(f"run sh -c 'echo 1 > {NODE}; echo T023-E1'", "T023-E1")
        span_on = self.command(
            f"run sh -c 'cat {NODE}; ls /tmp >/dev/null; echo T023-ON'", "T023-ON"
        )
        self.metrics["trazas_activadas"] = counts(span_on)
        self.checks["nodo_refleja_uno"] = value_node(span_on) == "1"
        active = counts(span_on)
        self.checks["reactiva_sys_y_ramfs"] = active["[SYS]"] > 0 and active["[RAMFS]"] > 0

        self.command(f"run sh -c 'echo 0 > {NODE}; echo T023-E0'", "T023-E0")
        span_off = self.command(
            f"run sh -c 'cat {NODE}; ls /tmp >/dev/null; echo T023-OFF'", "T023-OFF"
        )
        self.metrics["trazas_desactivadas"] = counts(span_off)
        self.checks["nodo_refleja_cero_final"] = value_node(span_off) == "0"
        self.checks["apaga_todas_las_trazas"] = not any(counts(span_off).values())


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--image", type=Path, required=True)
    ap.add_argument("--work-dir", type=Path, required=True)
    ap.add_argument("--mode", choices=("before", "after"), default="after")
    args = ap.parse_args()

    work = args.work_dir.resolve()
    if work == REPO or REPO in work.parents:
        raise ValueError("--work-dir debe estar fuera del repositorio")
    work.mkdir(parents=True, exist_ok=True)
    origin = args.image.resolve()
    image = work / "sonda-t023.img"
    copy_image(origin, image)
    console = Console(image, work / "serial.log")
    result: dict[str, object] = {
        "mode": args.mode,
        "image": str(origin),
        "image_sha256": sha256_file(origin),
        "checks": {},
        "metrics": {},
        "ok": False,
    }
    rc = 1
    try:
        probe = Probe(console)
        probe.run()
        result["checks"] = probe.checks
        result["metrics"] = probe.metrics
        result["ok"] = len(probe.checks) == 8 and all(probe.checks.values())
        rc = 0 if result["ok"] else 2
    except BaseException as exc:
        result["harness_error"] = f"{type(exc).__name__}: {exc}"
        if "probe" in locals():
            result["checks"] = probe.checks
            result["metrics"] = probe.metrics
    finally:
        console.close()
        result["return_code"] = rc
        (work / "result.json").write_text(
            json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf-8"
        )
        try:
            image.unlink()
        except OSError:
            pass
        print(json.dumps(result, indent=2, sort_keys=True), flush=True)
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
