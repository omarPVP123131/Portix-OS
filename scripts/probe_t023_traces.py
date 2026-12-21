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
    from .probe_t021_namespace import Consola
else:
    from probe_t021_namespace import Consola

REPO = Path(__file__).resolve().parents[1]
NODO = "/proc/sys/portix/serial_trace"
PREFIJOS = ("[SYS]", "[RAMFS]", "SCHED:")


def sha256_archivo(ruta: Path) -> str:
    h = hashlib.sha256()
    with ruta.open("rb") as f:
        while datos := f.read(8 * 1024 * 1024):
            h.update(datos)
    return h.hexdigest()


def copiar_imagen(origen: Path, destino: Path) -> None:
    p = subprocess.run(
        ["cp", "--reflink=auto", "--sparse=auto", str(origen), str(destino)],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    if p.returncode:
        raise RuntimeError(f"no se pudo copiar la imagen: {p.stdout}")


def conteos(texto: str) -> dict[str, int]:
    return {p: texto.count(p) for p in PREFIJOS}


def valor_nodo(texto: str) -> str | None:
    m = re.search(r"(?m)^([01])\r*$", texto)
    return m.group(1) if m else None


class Sonda:
    def __init__(self, consola: Consola):
        self.c = consola
        self.checks: dict[str, bool] = {}
        self.metricas: dict[str, object] = {}

    def prompts(self, inicio: int, cantidad: int = 2, timeout: float = 30.0) -> int:
        pos = inicio - 1
        limite = time.monotonic() + timeout
        for _ in range(cantidad):
            restante = max(0.01, limite - time.monotonic())
            pos = self.c.esperar("root@portix:", pos + 1, restante)
        return pos

    def orden(self, comando: str, marcador: str, timeout: float = 30.0) -> str:
        # El prompt puede llegar junto al eco ANTES de ejecutar la orden. Un
        # marcador al inicio de una línea de salida evita sincronizar con ese eco.
        while True:
            antes = len(self.c.log)
            if not self.c._leer(0) or len(self.c.log) == antes:
                break
        inicio = self.c.orden(comando)
        patron = "total:" if marcador == "total:" else "\n" + marcador
        pos = self.c.esperar(patron, inicio, timeout)
        fin = self.c.esperar("root@portix:", pos + len(patron), 15)
        return self.c.log[inicio:fin]

    def ejecutar(self) -> None:
        self.c.esperar("init process PID=1 registered", 0, 90)
        inicio = self.c.orden("")
        self.prompts(inicio, 2, 20)

        tramo_ls = self.orden("ls", "total:")
        self.checks["ls_sigue_funcionando"] = "Directorio:" in tramo_ls and "total:" in tramo_ls
        # Aún no se ha emitido ningún comando de control: el log contiene sólo
        # arranque, la línea inicial para obtener prompt y este `ls`.
        base = self.c.log
        self.metricas["arranque_ls_lineas"] = len(base.splitlines())
        self.metricas["arranque_ls_trazas"] = conteos(base)
        self.checks["arranque_ls_menos_200_lineas"] = len(base.splitlines()) < 200
        self.checks["sin_trazas_por_defecto"] = not any(conteos(base).values())

        tramo = self.orden(f"run sh -c 'cat {NODO}; echo T023-C0'", "T023-C0")
        self.checks["nodo_inicia_en_cero"] = valor_nodo(tramo) == "0"

        self.orden(f"run sh -c 'echo 1 > {NODO}; echo T023-E1'", "T023-E1")
        tramo_on = self.orden(
            f"run sh -c 'cat {NODO}; ls /tmp >/dev/null; echo T023-ON'", "T023-ON"
        )
        self.metricas["trazas_activadas"] = conteos(tramo_on)
        self.checks["nodo_refleja_uno"] = valor_nodo(tramo_on) == "1"
        activos = conteos(tramo_on)
        self.checks["reactiva_sys_y_ramfs"] = activos["[SYS]"] > 0 and activos["[RAMFS]"] > 0

        self.orden(f"run sh -c 'echo 0 > {NODO}; echo T023-E0'", "T023-E0")
        tramo_off = self.orden(
            f"run sh -c 'cat {NODO}; ls /tmp >/dev/null; echo T023-OFF'", "T023-OFF"
        )
        self.metricas["trazas_desactivadas"] = conteos(tramo_off)
        self.checks["nodo_refleja_cero_final"] = valor_nodo(tramo_off) == "0"
        self.checks["apaga_todas_las_trazas"] = not any(conteos(tramo_off).values())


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
    origen = args.image.resolve()
    imagen = work / "sonda-t023.img"
    copiar_imagen(origen, imagen)
    consola = Consola(imagen, work / "serial.log")
    resultado: dict[str, object] = {
        "mode": args.mode,
        "image": str(origen),
        "image_sha256": sha256_archivo(origen),
        "checks": {},
        "metrics": {},
        "ok": False,
    }
    rc = 1
    try:
        sonda = Sonda(consola)
        sonda.ejecutar()
        resultado["checks"] = sonda.checks
        resultado["metrics"] = sonda.metricas
        resultado["ok"] = len(sonda.checks) == 8 and all(sonda.checks.values())
        rc = 0 if resultado["ok"] else 2
    except BaseException as exc:
        resultado["harness_error"] = f"{type(exc).__name__}: {exc}"
        if "sonda" in locals():
            resultado["checks"] = sonda.checks
            resultado["metrics"] = sonda.metricas
    finally:
        consola.cerrar()
        resultado["return_code"] = rc
        (work / "result.json").write_text(
            json.dumps(resultado, indent=2, sort_keys=True) + "\n", encoding="utf-8"
        )
        try:
            imagen.unlink()
        except OSError:
            pass
        print(json.dumps(resultado, indent=2, sort_keys=True), flush=True)
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
