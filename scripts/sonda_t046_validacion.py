#!/usr/bin/env python3
"""Valida en QEMU el arranque BIOS desde IDE primario y secundario (T-046).

Cada caso exige montaje de ext2, carga de /bin/init y registro de PID 1.
La imagen se abre con -snapshot y se verifica que su SHA-256 no cambie.
Los logs deben guardarse fuera del árbol de fuentes y añadirse al bundle de
T-032; QEMU no certifica hardware físico.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
MARKERS = (
    "[EXT2] montado en / (raiz)",
    "[FS] /bin/init cargado desde la raiz ext2",
    "[R3] init process PID=1 registered",
)
COHORTS = ((0, "ide-primario"), (2, "ide-secundario"))


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(4 * 1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def ejecutar(imagen: Path, salida: Path, repeticiones=5, plazo=45):
    imagen = imagen.resolve()
    if not imagen.is_file():
        raise FileNotFoundError(imagen)
    if not 1 <= repeticiones <= 10 or not 10 <= plazo <= 90:
        raise ValueError("repeticiones/plazo fuera de rango")
    salida.mkdir(parents=True, exist_ok=True)
    version = subprocess.run(["qemu-system-x86_64", "--version"], check=True,
                             capture_output=True, text=True).stdout.splitlines()[0]
    inicial = sha256(imagen)
    resumen = {"qemu": version, "imagen": str(imagen), "sha256_imagen": inicial,
               "maquina": "pc,accel=tcg", "firmware": "SeaBIOS", "snapshot": True,
               "cohortes": []}
    todo_ok = True
    for slot, nombre in COHORTS:
        for n in range(1, repeticiones + 1):
            prefijo = salida / f"{nombre}-{n:02}"
            serie = prefijo.with_suffix(".serial")
            errores = prefijo.with_suffix(".qemu-errors")
            debugcon = prefijo.with_suffix(".debugcon")
            comando = [
                "qemu-system-x86_64", "-machine", "pc,accel=tcg", "-cpu", "max",
                "-m", "512M", "-smp", "2", "-display", "none",
                "-serial", f"file:{serie}", "-debugcon", f"file:{debugcon}",
                "-global", "isa-debugcon.iobase=0xe9", "-no-reboot", "-snapshot",
                "-boot", "order=c", "-drive",
                f"file={imagen},format=raw,if=ide,index={slot},media=disk",
                "-d", "guest_errors", "-D", str(errores),
            ]
            proc = subprocess.Popen(comando, stdout=subprocess.DEVNULL,
                                    stderr=subprocess.PIPE)
            fin = time.monotonic() + plazo
            texto = ""
            while time.monotonic() < fin:
                time.sleep(0.2)
                if serie.exists():
                    texto = serie.read_text(errors="replace")
                if MARKERS[-1] in texto or proc.poll() is not None:
                    break
            if proc.poll() is None:
                proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
            if serie.exists():
                texto = serie.read_text(errors="replace")
            guest_errors = errores.stat().st_size if errores.exists() else -1
            completos = all(m in texto for m in MARKERS)
            passed = completos and guest_errors == 0
            todo_ok &= passed
            registro = {
                "cohorte": nombre, "ide_index": slot, "repeticion": n,
                "pid1_ext2": completos, "qemu_guest_errors_bytes": guest_errors,
                "serial_bytes": len(texto), "comando": comando,
                "marcadores": {m: m in texto for m in MARKERS},
                "resultado": "PASS" if passed else "FAIL",
            }
            resumen["cohortes"].append(registro)
            print(f"{nombre} {n}/{repeticiones}: {registro['resultado']} "
                  f"guest_errors={guest_errors} serial_bytes={len(texto)}", flush=True)
    final = sha256(imagen)
    resumen["sha256_imagen_final"] = final
    resumen["imagen_intacta"] = final == inicial
    resumen["resultado"] = "PASS" if todo_ok and final == inicial else "FAIL"
    (salida / "summary.json").write_text(json.dumps(resumen, indent=2, ensure_ascii=False) + "\n")
    if resumen["resultado"] != "PASS":
        raise SystemExit(f"T-046 {resumen['resultado']}; ver {salida / 'summary.json'}")
    print(f"T-046 PASS: {len(resumen['cohortes'])} arranques; imagen intacta SHA-256 {final}")
    return resumen


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--salida", type=Path, required=True)
    ap.add_argument("--repeticiones", type=int, default=5)
    ap.add_argument("--plazo", type=int, default=45)
    args = ap.parse_args()
    ejecutar(args.img, args.salida, args.repeticiones, args.plazo)


if __name__ == "__main__":
    main()
