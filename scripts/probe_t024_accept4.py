#!/usr/bin/env python3
"""Sonda de latencia T-024 para ``accept4`` + HTTPS sobre IPv6 local.

Cada iteración ejecuta el mismo camino que la suite: curl crea httpd, se conecta
a [::1], valida el certificado y recoge al hijo. La marca de accept debe llegar
dentro de --timeout (60 s por defecto). Si llega durante --late se conserva la
medida pero la iteración FALLA igualmente; una llegada tardía nunca se vende
como éxito. RC 2 = condiciones fallidas; RC 1 = fallo del arnés.

Las imágenes y la serie completa se crean en --work-dir, fuera del repo. El
JSON resultante es compacto y puede copiarse al expediente persistente.
--qemu-pause-iter/--qemu-pause-s añaden una prueba de causalidad SIGSTOP/SIGCONT;
esa demora inducida se etiqueta aparte y nunca cuenta como reproducción espontánea.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import select
import signal
import sys
import time

if __package__:
    from .probe_t021_namespace import Console, copy_sparse
else:
    from probe_t021_namespace import Console, copy_sparse

REPO = Path(__file__).resolve().parents[1]
ACCEPTED = "[HTTPD-TLS] conexion TCP aceptada de [::1]:"
HTTP_OK = "[CURL] HTTP/1.1 200 OK (Content-Length: 175)"
SUMMARY = "[HTTPD-TLS-RESUMEN] atendidas=1 "
BEFORE_ACCEPT = "[CURL] servidor local lanzado:"
EPOCH_RE = re.compile(r"\bepoch=(\d+)\)")


def last_epoch(text: str) -> int | None:
    """Último epoch realmente impreso por el invitado en este tramo."""
    found = EPOCH_RE.findall(text)
    return int(found[-1]) if found else None


def classify_error(log: str) -> tuple[str, int]:
    """Un arranque degradado es fallo del invitado (2), no del arnés (1)."""
    if "[MODO DEGRADADO]" in log or "MODO DEGRADADO: raiz ext2" in log:
        return "guest_boot_failed", 2
    return "harness_error", 1


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while data := f.read(8 * 1024 * 1024):
            h.update(data)
    return h.hexdigest()


class Probe:
    def __init__(self, console: Console, timeout: float, late: float,
                 pause_iter: int = 0, pause_s: float = 0.0):
        self.c = console
        self.timeout = timeout
        self.late = late
        self.pause_iter = pause_iter  # 1-based; 0 = sin inyección
        self.pause_s = pause_s
        self.iterations: list[dict[str, object]] = []
        self.previous_epoch: int | None = None

    def _pause_qemu(self, start: int) -> dict[str, object]:
        """Inyección de causalidad, nunca parte de una pasada A/B normal."""
        diag: dict[str, object] = {
            "solicitada_s": self.pause_s,
            "marca_previa": BEFORE_ACCEPT,
            "antes_accept": False,
            "stop": False,
            "cont": False,
            "ok": False,
        }
        ok, _pos, _wait = self._wait(BEFORE_ACCEPT, start, 20.0)
        diag["antes_accept"] = ok
        if not ok:
            return diag
        p = getattr(self.c, "p", None)
        if p is None or p.poll() is not None:
            diag["error"] = "QEMU no está activo"
            return diag
        t0 = time.monotonic()
        os.kill(p.pid, signal.SIGSTOP)
        diag["stop"] = True
        try:
            time.sleep(self.pause_s)
        finally:
            os.kill(p.pid, signal.SIGCONT)
            diag["cont"] = True
        diag["real_s"] = time.monotonic() - t0
        diag["ok"] = bool(diag["stop"] and diag["cont"] and diag["real_s"] >= self.pause_s)
        return diag

    def _diagnose_timeout(self) -> dict[str, object]:
        """Sólo tras un fallo: observa el pipe y pide volcado sin alargar el plazo."""
        diag: dict[str, object] = {
            "lector": "select/read sincrono; sin hilo lector",
            "qemu_vivo": None,
            "pipe_con_datos": None,
            "volcado_solicitado": False,
            "volcado_smp": False,
            "_inicio_volcado": len(self.c.log),
        }
        p = getattr(self.c, "p", None)
        if p is None:
            return diag
        try:
            diag["qemu_vivo"] = p.poll() is None
            diag["pipe_con_datos"] = bool(select.select([p.stdout.fileno()], [], [], 0)[0])
        except Exception as exc:
            diag["pipe_error"] = repr(exc)
        try:
            p.stdin.write(b"\x1d")
            p.stdin.flush()
            diag["volcado_solicitado"] = True
        except Exception as exc:
            diag["volcado_error"] = repr(exc)
        return diag

    def _finish(self, item: dict[str, object], start: int, t0: float) -> dict[str, object]:
        item["total_s"] = time.monotonic() - t0
        item["bytes_serie"] = len(self.c.log) - start
        actual = last_epoch(self.c.log[start:])
        if actual is not None:
            item["guest_epoch"] = actual
            if self.previous_epoch is not None:
                item["guest_delta_s"] = actual - self.previous_epoch
            self.previous_epoch = actual
        diag = item.get("diagnostico_timeout")
        if isinstance(diag, dict):
            beginning = int(diag.pop("_inicio_volcado", start))
            diag["volcado_smp"] = "[VOLCADO-SMP]" in self.c.log[beginning:]
        conditions = [
            item["accept_dentro_plazo"], item["http_ok"],
            item["resumen_ok"], item["prompt_ok"],
        ]
        pause = item.get("pausa_qemu")
        if isinstance(pause, dict):
            conditions.append(bool(pause.get("ok")))
        item["ok"] = all(conditions)
        return item

    def _wait(self, patron: str, start: int, timeout: float) -> tuple[bool, int, float]:
        t0 = time.monotonic()
        try:
            pos = self.c.wait(patron, start, timeout)
            return True, pos, time.monotonic() - t0
        except TimeoutError:
            return False, -1, time.monotonic() - t0

    def iteration(self, number: int) -> dict[str, object]:
        port = 18450 + number
        command = (
            f"run curl --with-local-server={port} "
            f"https://[::1]:{port}/api/status"
        )
        start = self.c.command(command)
        if self.previous_epoch is None:
            self.previous_epoch = last_epoch(self.c.log[:start])
        t0 = time.monotonic()
        item: dict[str, object] = {
            "iteracion": number,
            "puerto": port,
            "accept_dentro_plazo": False,
            "accept_tardio": False,
            "http_ok": False,
            "resumen_ok": False,
            "prompt_ok": False,
        }
        pause_this = number + 1 == self.pause_iter
        if pause_this:
            item["pausa_qemu"] = self._pause_qemu(start)
        # En una inyección, esperar la marca previa y la propia pausa también
        # forman parte del silencio hasta accept. Descontarlos del presupuesto
        # evita que SIGSTOP amplíe el timeout que T-024 pretende medir.
        previous = time.monotonic() - t0 if pause_this else 0.0
        ok, pos, wait_accept = self._wait(
            ACCEPTED, start, max(0.0, self.timeout - previous),
        )
        item["accept_s"] = previous + wait_accept
        item["accept_dentro_plazo"] = ok
        if not ok:
            item["diagnostico_timeout"] = self._diagnose_timeout()
        if not ok and self.late > 0:
            # Diagnóstico de la llegada tardía histórica; no cambia el veredicto.
            late, pos, wait_extra = self._wait(ACCEPTED, start, self.late)
            item["accept_tardio"] = late
            item["accept_s"] = float(item["accept_s"]) + wait_extra
        if pos < 0:
            return self._finish(item, start, t0)

        # Cliente y servidor corren a la vez: RESUMEN puede aparecer antes del
        # HTTP 200. Cada patrón se busca en todo el tramo de ESTA orden, nunca
        # en el eco anterior ni sólo después de otro patrón.
        ok_http, pos_http, item["http_s"] = self._wait(HTTP_OK, start, self.timeout)
        item["http_ok"] = ok_http
        if pos_http < 0:
            return self._finish(item, start, t0)
        ok_summary, pos_summary, item["resumen_s"] = self._wait(SUMMARY, start, self.timeout)
        item["resumen_ok"] = ok_summary
        if pos_summary >= 0:
            last = max(pos_http + len(HTTP_OK), pos_summary + len(SUMMARY))
            ok_prompt, _pos_prompt, item["prompt_s"] = self._wait(
                "root@portix:", last, 20.0,
            )
            item["prompt_ok"] = ok_prompt
        return self._finish(item, start, t0)

    def run(self, amount: int) -> None:
        self.c.wait("init process PID=1 registered", 0, 90)
        start = self.c.command("")
        self.c.prompt(start, 20)
        for number in range(amount):
            item = self.iteration(number)
            self.iterations.append(item)
            print(json.dumps(item, sort_keys=True), flush=True)
            if not item.get("ok"):
                break


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--image", type=Path, required=True)
    ap.add_argument("--work-dir", type=Path, required=True)
    ap.add_argument("--iterations", type=int, default=20)
    ap.add_argument("--timeout", type=float, default=60.0)
    ap.add_argument("--late", type=float, default=65.0)
    ap.add_argument("--qemu-pause-iter", type=int, default=0,
                    help="iteración 1-based donde inyectar SIGSTOP/SIGCONT; 0 = desactivado")
    ap.add_argument("--qemu-pause-s", type=float, default=0.0,
                    help="segundos de pausa inducida; no es una reproducción espontánea")
    args = ap.parse_args()
    valid_pause = (
        (args.qemu_pause_iter == 0 and args.qemu_pause_s == 0)
        or (1 <= args.qemu_pause_iter <= args.iterations and args.qemu_pause_s > 0)
    )
    if (args.iterations < 1 or args.iterations > 1000 or args.timeout <= 0
            or args.late < 0 or not valid_pause):
        print("parámetros inválidos", file=sys.stderr)
        return 1
    work = args.work_dir.resolve()
    if work == REPO or REPO in work.parents:
        print("--work-dir debe estar fuera del repositorio", file=sys.stderr)
        return 1
    work.mkdir(parents=True, exist_ok=True)
    origin = args.image.resolve()
    image = work / "sonda-t024.img"
    copy_sparse(origin, image)
    console = Console(image, work / "serial.log")
    probe = Probe(console, args.timeout, args.late, args.qemu_pause_iter, args.qemu_pause_s)
    result: dict[str, object] = {
        "image": str(origin),
        "image_sha256": sha256_file(origin),
        "timeout_s": args.timeout,
        "late_window_s": args.late,
        "pausa_qemu_iter": args.qemu_pause_iter,
        "pausa_qemu_s": args.qemu_pause_s,
        "pausa_inducida_no_espontanea": args.qemu_pause_iter != 0,
        "iteraciones_solicitadas": args.iterations,
        "iteraciones": probe.iterations,
        "ok": False,
    }
    rc = 1
    try:
        probe.run(args.iterations)
        accepted = [i for i in probe.iterations if i.get("accept_dentro_plazo") or i.get("accept_tardio")]
        result["max_accept_s"] = max((float(i["accept_s"]) for i in accepted), default=None)
        result["ok"] = len(probe.iterations) == args.iterations and all(
            i.get("ok") for i in probe.iterations
        )
        rc = 0 if result["ok"] else 2
    except BaseException as exc:
        key, rc = classify_error(console.log)
        result[key] = f"{type(exc).__name__}: {exc}"
        result["boot_degraded"] = key == "guest_boot_failed"
    finally:
        console.close()
        result["return_code"] = rc
        (work / "result.json").write_text(
            json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf-8",
        )
        try:
            image.unlink()
        except OSError:
            pass
        print(json.dumps({
            "ok": result["ok"], "return_code": rc,
            "iteraciones": len(probe.iterations),
            "max_accept_s": result.get("max_accept_s"),
            "harness_error": result.get("harness_error"),
            "guest_boot_failed": result.get("guest_boot_failed"),
        }, sort_keys=True), flush=True)
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
