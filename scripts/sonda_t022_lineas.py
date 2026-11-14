#!/usr/bin/env python3
"""Sonda A/B de T-022: líneas y argumentos de 1000 bytes en Portix.

No usa red, certificados ni servidores del anfitrión. La imagen se copia a un
directorio externo y se ejecutan las mismas cinco condiciones integradas en
``headless_runner.py``: CRC POSIX de 1000 bytes por consola y shell interactivo,
rechazo explícito de >4 KiB sin despachar el prefijo y recuperación del shell.

Todos los artefactos se crean en --work-dir, que debe estar FUERA del repo.
El código 2 significa que la sonda terminó pero alguna condición falló (lo
esperado en el control ``before``); el código 1 indica fallo del propio arnés.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import time

from sonda_t021_espacio import Consola

REPO = Path(__file__).resolve().parents[1]
ARG = "".join(chr(ord("A") + i % 26) for i in range(1000))
CRC_LARGO = "56084283 1001"  # cksum(ARG + LF), cotejado con cksum(1) del anfitrión
CRC_RECUPERACION = "2588374668 20"  # cksum("T022-interactivo-ok" + LF)
ERROR_CONSOLA = "Linea demasiado larga (maximo 4096 bytes); orden descartada"
ERROR_SH = "Linea demasiado larga o sin memoria (maximo 4096 bytes); orden descartada"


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


class Sonda:
    def __init__(self, consola: Consola):
        self.c = consola
        self.checks: dict[str, bool] = {}

    def _esperar_prompts(self, patron: str, inicio: int, cantidad: int, timeout: float) -> int:
        pos = inicio - 1
        limite = time.monotonic() + timeout
        for _ in range(cantidad):
            restante = max(0.01, limite - time.monotonic())
            pos = self.c.esperar(patron, pos + 1, restante)
        return pos

    def orden_consola(self, comando: str, timeout: float = 25.0) -> str:
        """Cada send CRLF produce el eco con prompt y un segundo prompt vacío."""
        inicio = self.c.orden(comando)
        fin = self._esperar_prompts("root@portix:", inicio, 2, timeout)
        return self.c.log[inicio:fin]

    def orden_interactiva(self, comando: str, timeout: float = 25.0) -> str:
        """Alimenta sin desbordar el ring serie de 255 bytes del núcleo viejo.

        Tras CR el shell ejecuta; el LF restante produce una segunda línea vacía.
        ``Consola`` lee bajo demanda: hay que drenar también mientras se escribe
        para que la tubería del anfitrión no se llene durante la pausa.
        """
        inicio = len(self.c.log)
        for b in comando.encode() + b"\r\n":
            self.c.p.stdin.write(bytes((b,)))
            self.c.p.stdin.flush()
            self.c._leer(0)
            time.sleep(0.005)
        fin = self._esperar_prompts("portix:/#> ", inicio, 2, timeout)
        return self.c.log[inicio:fin]

    def ejecutar(self) -> None:
        self.c.esperar("init process PID=1 registered", 0, 90)
        inicio = self.c.orden("")
        self._esperar_prompts("root@portix:", inicio, 2, 20)

        tramo = self.orden_consola(f"run sh -c 'echo {ARG} | cksum'")
        self.checks["consola_sh_c_1000_crc"] = CRC_LARGO in tramo

        tramo = self.orden_consola("x" * 4100)
        self.checks["consola_rechaza_sin_ejecutar_prefijo"] = (
            ERROR_CONSOLA in tramo and "Comando no encontrado:" not in tramo
        )

        inicio = self.c.orden("run sh")
        self.c.esperar("Ring-3 Shell", inicio, 20)
        self._esperar_prompts("portix:/#> ", inicio, 2, 20)

        # El control antiguo lee un byte por syscall y cada una deja una traza;
        # la escritura pausada evita perder el newline por desbordar su ring.
        tramo = self.orden_interactiva(f"echo {ARG} | cksum", timeout=120.0)
        self.checks["interactivo_1000_crc"] = CRC_LARGO in tramo

        tramo = self.orden_interactiva("x" * 4100, timeout=480.0)
        self.checks["interactivo_rechaza_sin_ejecutar_prefijo"] = (
            ERROR_SH in tramo and "comando no encontrado" not in tramo.lower()
        )

        tramo = self.orden_interactiva("echo T022-interactivo-ok | cksum")
        self.checks["interactivo_recupera_tras_rechazo"] = CRC_RECUPERACION in tramo

        inicio = self.c.orden("exit")
        # Con lectura por lotes, `exit\r\n` puede consumirse entero en el shell;
        # el LF no llega a la consola. El retorno de `run` es la sincronización.
        self.c.esperar("ext2 sincronizado: prompt en camino", inicio, 20)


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
    imagen_sha256 = sha256_archivo(origen)
    imagen = work / "sonda-t022.img"
    copiar_imagen(origen, imagen)

    consola = Consola(imagen, work / "serial.log")
    resultado: dict[str, object] = {
        "mode": args.mode,
        "image": str(origen),
        "image_sha256": imagen_sha256,
        "arg_bytes": len(ARG.encode()),
        "expected_crc": CRC_LARGO,
        "checks": {},
        "ok": False,
    }
    rc = 1
    try:
        sonda = Sonda(consola)
        sonda.ejecutar()
        resultado["checks"] = sonda.checks
        resultado["ok"] = len(sonda.checks) == 5 and all(sonda.checks.values())
        rc = 0 if resultado["ok"] else 2
    except BaseException as exc:
        resultado["harness_error"] = f"{type(exc).__name__}: {exc}"
        if "sonda" in locals():
            resultado["checks"] = sonda.checks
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
