#!/usr/bin/env python3
"""Sonda A/B de T-019: esperas reales de pipe y FIFO en Portix.

Compila el fixture C estático, lo descarga al invitado y exige sus marcas de
15/22 s. RC 0 = PASS; RC 2 = condiciones fallidas; RC 1 = preparación/arnés.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]


def sha256(ruta: Path) -> str:
    h = hashlib.sha256()
    with ruta.open("rb") as f:
        while datos := f.read(1024 * 1024):
            h.update(datos)
    return h.hexdigest()


def imagen_valida(ruta: Path) -> bool:
    try:
        ruta.resolve().relative_to((ROOT / "build/dist").resolve())
        return ruta.is_file()
    except (ValueError, OSError):
        return False


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--result", type=Path)
    args = ap.parse_args()
    imagen = args.img.resolve()
    if not imagen_valida(imagen):
        print("[FAIL] imagen fuera de build/dist o inexistente", flush=True)
        return 1

    runner = None
    resultado = {"image": str(imagen), "ok": False, "return_code": 1}
    rc = 1
    try:
        fuente = ROOT / "scripts/sondas/t019_esperas.c"
        binario = ROOT / "build/packages/t019_esperas"
        binario.parent.mkdir(parents=True, exist_ok=True)
        cc = subprocess.run(
            ["gcc", "-O2", "-static", "-Wall", "-Wextra", "-Werror",
             "-o", str(binario), str(fuente)],
            capture_output=True, text=True, timeout=120,
        )
        if cc.returncode != 0:
            print(cc.stdout + cc.stderr, flush=True)
            raise RuntimeError("no se pudo compilar el fixture")
        resultado["fixture_sha256"] = sha256(binario)

        runner = PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=False)
        runner.start_http_server(port=8000)
        runner.start_qemu()
        ok, _ = runner.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not ok:
            raise RuntimeError("no arrancó init")
        if not runner.execute_and_verify(
            "run curl -o /usr/local/t019 http://10.0.2.2:8000/t019_esperas",
            "guardado exitosamente en '/usr/local/t019'",
            "T-019: fixture descargado al invitado", timeout=60.0,
        ):
            print("[FAIL] no se pudo descargar el fixture", flush=True)
            rc = 2
            resultado["return_code"] = rc
            return rc

        idx = runner.get_log_len()
        inicio = time.monotonic()
        runner.send_command("run /usr/local/t019")
        fin, _ = runner.wait_for_pattern("[T019-FIN]", start_idx=idx, timeout=90)
        resultado["wall_s"] = time.monotonic() - inicio
        with runner.log_lock:
            segmento = runner.log[idx:]
        for linea in segmento.replace("\r", "").splitlines():
            if "[T019" in linea:
                print(linea, flush=True)
        resultado["segmento"] = segmento
        resultado["fin_observado"] = fin
        resultado["ok"] = bool(
            fin and "[T019-FIN] fallos=0" in segmento and "[T019-PASS]" in segmento
        )
        rc = 0 if resultado["ok"] else 2
        resultado["return_code"] = rc
        print(f"[T019-SONDA] ok={resultado['ok']} rc={rc} pared={resultado['wall_s']:.1f} s", flush=True)
        return rc
    except BaseException as exc:
        resultado["error"] = f"{type(exc).__name__}: {exc}"
        print(f"[FAIL ARNÉS] {resultado['error']}", flush=True)
        return 1
    finally:
        if runner is not None:
            try:
                runner.close()
            except Exception as exc:
                resultado["close_error"] = repr(exc)
            with runner.log_lock:
                serie = runner.log
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                args.serial.write_text(serie, encoding="utf-8", errors="replace")
        if args.result:
            args.result.parent.mkdir(parents=True, exist_ok=True)
            args.result.write_text(json.dumps(resultado, indent=2, sort_keys=True) + "\n", encoding="utf-8")


if __name__ == "__main__":
    raise SystemExit(main())
