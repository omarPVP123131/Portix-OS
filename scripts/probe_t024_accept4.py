#!/usr/bin/env python3
"""Sonda de latencia T-024 para ``accept4`` + HTTPS sobre IPv6 local.

Cada iteración ejecuta el mismo camino que la suite: curl crea httpd, se conecta
a [::1], valida el certificado y recoge al hijo. La marca de accept debe llegar
dentro de --timeout (60 s por defecto). Si llega durante --late se conserva la
medida pero la iteración FALLA igualmente; una llegada tardía nunca se vende
como éxito. RC 2 = condiciones fallidas; RC 1 = fallo del arnés.

Las imágenes y la serie completa se crean en --work-dir, fuera del repo. El
JSON resultante es compacto y puede copiarse al expediente persistente.
--pausa-qemu-iter/--pausa-qemu-s añaden una prueba de causalidad SIGSTOP/SIGCONT;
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
    from .probe_t021_namespace import Consola, copiar_disperso
else:
    from probe_t021_namespace import Consola, copiar_disperso

REPO = Path(__file__).resolve().parents[1]
ACEPTADA = "[HTTPD-TLS] conexion TCP aceptada de [::1]:"
HTTP_OK = "[CURL] HTTP/1.1 200 OK (Content-Length: 175)"
RESUMEN = "[HTTPD-TLS-RESUMEN] atendidas=1 "
ANTES_ACCEPT = "[CURL] servidor local lanzado:"
EPOCH_RE = re.compile(r"\bepoch=(\d+)\)")


def ultimo_epoch(texto: str) -> int | None:
    """Último epoch realmente impreso por el invitado en este tramo."""
    encontrados = EPOCH_RE.findall(texto)
    return int(encontrados[-1]) if encontrados else None


def clasificar_error(log: str) -> tuple[str, int]:
    """Un arranque degradado es fallo del invitado (2), no del arnés (1)."""
    if "[MODO DEGRADADO]" in log or "MODO DEGRADADO: raiz ext2" in log:
        return "guest_boot_failed", 2
    return "harness_error", 1


def sha256_archivo(ruta: Path) -> str:
    h = hashlib.sha256()
    with ruta.open("rb") as f:
        while datos := f.read(8 * 1024 * 1024):
            h.update(datos)
    return h.hexdigest()


class Sonda:
    def __init__(self, consola: Consola, timeout: float, late: float,
                 pausa_iter: int = 0, pausa_s: float = 0.0):
        self.c = consola
        self.timeout = timeout
        self.late = late
        self.pausa_iter = pausa_iter  # 1-based; 0 = sin inyección
        self.pausa_s = pausa_s
        self.iteraciones: list[dict[str, object]] = []
        self.epoch_anterior: int | None = None

    def _pausar_qemu(self, inicio: int) -> dict[str, object]:
        """Inyección de causalidad, nunca parte de una pasada A/B normal."""
        diag: dict[str, object] = {
            "solicitada_s": self.pausa_s,
            "marca_previa": ANTES_ACCEPT,
            "antes_accept": False,
            "stop": False,
            "cont": False,
            "ok": False,
        }
        ok, _pos, _espera = self._esperar(ANTES_ACCEPT, inicio, 20.0)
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
            time.sleep(self.pausa_s)
        finally:
            os.kill(p.pid, signal.SIGCONT)
            diag["cont"] = True
        diag["real_s"] = time.monotonic() - t0
        diag["ok"] = bool(diag["stop"] and diag["cont"] and diag["real_s"] >= self.pausa_s)
        return diag

    def _diagnosticar_timeout(self) -> dict[str, object]:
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

    def _finalizar(self, item: dict[str, object], inicio: int, t0: float) -> dict[str, object]:
        item["total_s"] = time.monotonic() - t0
        item["bytes_serie"] = len(self.c.log) - inicio
        actual = ultimo_epoch(self.c.log[inicio:])
        if actual is not None:
            item["guest_epoch"] = actual
            if self.epoch_anterior is not None:
                item["guest_delta_s"] = actual - self.epoch_anterior
            self.epoch_anterior = actual
        diag = item.get("diagnostico_timeout")
        if isinstance(diag, dict):
            comienzo = int(diag.pop("_inicio_volcado", inicio))
            diag["volcado_smp"] = "[VOLCADO-SMP]" in self.c.log[comienzo:]
        condiciones = [
            item["accept_dentro_plazo"], item["http_ok"],
            item["resumen_ok"], item["prompt_ok"],
        ]
        pausa = item.get("pausa_qemu")
        if isinstance(pausa, dict):
            condiciones.append(bool(pausa.get("ok")))
        item["ok"] = all(condiciones)
        return item

    def _esperar(self, patron: str, inicio: int, timeout: float) -> tuple[bool, int, float]:
        t0 = time.monotonic()
        try:
            pos = self.c.esperar(patron, inicio, timeout)
            return True, pos, time.monotonic() - t0
        except TimeoutError:
            return False, -1, time.monotonic() - t0

    def iteracion(self, numero: int) -> dict[str, object]:
        puerto = 18450 + numero
        comando = (
            f"run curl --con-servidor-local={puerto} "
            f"https://[::1]:{puerto}/api/status"
        )
        inicio = self.c.orden(comando)
        if self.epoch_anterior is None:
            self.epoch_anterior = ultimo_epoch(self.c.log[:inicio])
        t0 = time.monotonic()
        item: dict[str, object] = {
            "iteracion": numero,
            "puerto": puerto,
            "accept_dentro_plazo": False,
            "accept_tardio": False,
            "http_ok": False,
            "resumen_ok": False,
            "prompt_ok": False,
        }
        pausa_esta = numero + 1 == self.pausa_iter
        if pausa_esta:
            item["pausa_qemu"] = self._pausar_qemu(inicio)
        # En una inyección, esperar la marca previa y la propia pausa también
        # forman parte del silencio hasta accept. Descontarlos del presupuesto
        # evita que SIGSTOP amplíe el timeout que T-024 pretende medir.
        previo = time.monotonic() - t0 if pausa_esta else 0.0
        ok, pos, espera_accept = self._esperar(
            ACEPTADA, inicio, max(0.0, self.timeout - previo),
        )
        item["accept_s"] = previo + espera_accept
        item["accept_dentro_plazo"] = ok
        if not ok:
            item["diagnostico_timeout"] = self._diagnosticar_timeout()
        if not ok and self.late > 0:
            # Diagnóstico de la llegada tardía histórica; no cambia el veredicto.
            tardio, pos, espera_extra = self._esperar(ACEPTADA, inicio, self.late)
            item["accept_tardio"] = tardio
            item["accept_s"] = float(item["accept_s"]) + espera_extra
        if pos < 0:
            return self._finalizar(item, inicio, t0)

        # Cliente y servidor corren a la vez: RESUMEN puede aparecer antes del
        # HTTP 200. Cada patrón se busca en todo el tramo de ESTA orden, nunca
        # en el eco anterior ni sólo después de otro patrón.
        ok_http, pos_http, item["http_s"] = self._esperar(HTTP_OK, inicio, self.timeout)
        item["http_ok"] = ok_http
        if pos_http < 0:
            return self._finalizar(item, inicio, t0)
        ok_resumen, pos_resumen, item["resumen_s"] = self._esperar(RESUMEN, inicio, self.timeout)
        item["resumen_ok"] = ok_resumen
        if pos_resumen >= 0:
            ultimo = max(pos_http + len(HTTP_OK), pos_resumen + len(RESUMEN))
            ok_prompt, _pos_prompt, item["prompt_s"] = self._esperar(
                "root@portix:", ultimo, 20.0,
            )
            item["prompt_ok"] = ok_prompt
        return self._finalizar(item, inicio, t0)

    def ejecutar(self, cantidad: int) -> None:
        self.c.esperar("init process PID=1 registered", 0, 90)
        inicio = self.c.orden("")
        self.c.prompt(inicio, 20)
        for numero in range(cantidad):
            item = self.iteracion(numero)
            self.iteraciones.append(item)
            print(json.dumps(item, sort_keys=True), flush=True)
            if not item.get("ok"):
                break


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--image", type=Path, required=True)
    ap.add_argument("--work-dir", type=Path, required=True)
    ap.add_argument("--iteraciones", type=int, default=20)
    ap.add_argument("--timeout", type=float, default=60.0)
    ap.add_argument("--late", type=float, default=65.0)
    ap.add_argument("--pausa-qemu-iter", type=int, default=0,
                    help="iteración 1-based donde inyectar SIGSTOP/SIGCONT; 0 = desactivado")
    ap.add_argument("--pausa-qemu-s", type=float, default=0.0,
                    help="segundos de pausa inducida; no es una reproducción espontánea")
    args = ap.parse_args()
    pausa_valida = (
        (args.pausa_qemu_iter == 0 and args.pausa_qemu_s == 0)
        or (1 <= args.pausa_qemu_iter <= args.iteraciones and args.pausa_qemu_s > 0)
    )
    if (args.iteraciones < 1 or args.iteraciones > 1000 or args.timeout <= 0
            or args.late < 0 or not pausa_valida):
        print("parámetros inválidos", file=sys.stderr)
        return 1
    work = args.work_dir.resolve()
    if work == REPO or REPO in work.parents:
        print("--work-dir debe estar fuera del repositorio", file=sys.stderr)
        return 1
    work.mkdir(parents=True, exist_ok=True)
    origen = args.image.resolve()
    imagen = work / "sonda-t024.img"
    copiar_disperso(origen, imagen)
    consola = Consola(imagen, work / "serial.log")
    sonda = Sonda(consola, args.timeout, args.late, args.pausa_qemu_iter, args.pausa_qemu_s)
    resultado: dict[str, object] = {
        "image": str(origen),
        "image_sha256": sha256_archivo(origen),
        "timeout_s": args.timeout,
        "late_window_s": args.late,
        "pausa_qemu_iter": args.pausa_qemu_iter,
        "pausa_qemu_s": args.pausa_qemu_s,
        "pausa_inducida_no_espontanea": args.pausa_qemu_iter != 0,
        "iteraciones_solicitadas": args.iteraciones,
        "iteraciones": sonda.iteraciones,
        "ok": False,
    }
    rc = 1
    try:
        sonda.ejecutar(args.iteraciones)
        aceptadas = [i for i in sonda.iteraciones if i.get("accept_dentro_plazo") or i.get("accept_tardio")]
        resultado["max_accept_s"] = max((float(i["accept_s"]) for i in aceptadas), default=None)
        resultado["ok"] = len(sonda.iteraciones) == args.iteraciones and all(
            i.get("ok") for i in sonda.iteraciones
        )
        rc = 0 if resultado["ok"] else 2
    except BaseException as exc:
        clave, rc = clasificar_error(consola.log)
        resultado[clave] = f"{type(exc).__name__}: {exc}"
        resultado["boot_degraded"] = clave == "guest_boot_failed"
    finally:
        consola.cerrar()
        resultado["return_code"] = rc
        (work / "result.json").write_text(
            json.dumps(resultado, indent=2, sort_keys=True) + "\n", encoding="utf-8",
        )
        try:
            imagen.unlink()
        except OSError:
            pass
        print(json.dumps({
            "ok": resultado["ok"], "return_code": rc,
            "iteraciones": len(sonda.iteraciones),
            "max_accept_s": resultado.get("max_accept_s"),
            "harness_error": resultado.get("harness_error"),
            "guest_boot_failed": resultado.get("guest_boot_failed"),
        }, sort_keys=True), flush=True)
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
