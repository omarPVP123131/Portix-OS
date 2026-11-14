#!/usr/bin/env python3
"""Reproduce sólo las inyecciones host-GDB deliberadas de T-032.

No es un detector de fallos naturales ni un benchmark de hardware.
"""
import argparse
import os
from pathlib import Path
import signal
import sys

if __package__:
    from . import sonda_ata_b203 as sonda
    from .rutas_imagenes import dentro_de_dist
else:
    import sonda_ata_b203 as sonda
    from rutas_imagenes import dentro_de_dist

ROOT = Path(__file__).resolve().parents[1]
WRAPPER_DIR = ROOT / "scripts/t032_hgdb"


def children(pid):
    path = Path(f"/proc/{pid}/task/{pid}/children")
    try:
        return [int(x) for x in path.read_text().split()]
    except (FileNotFoundError, ProcessLookupError, PermissionError, ValueError):
        return []


def descendants(pid):
    result = []
    for child in children(pid):
        result.extend(descendants(child))
        result.append(child)
    return result


class RunnerQmpQuit(sonda.PortixHeadlessRunner):
    """Pide `quit` a QEMU antes de cerrar el inferior GDB y retirar su copia."""
    def close(self):
        if self.proc is not None and self.proc.poll() is None:
            try:
                response = self.qmp("quit")
                print(f"[INFO] QMP quit del inferior propio: {response!r}", flush=True)
            except Exception as exc:
                print(f"[WARN] QMP quit: {exc!r}", flush=True)
            try:
                self.proc.wait(timeout=5)
            except Exception:
                # Sólo descendientes de ESTE wrapper (GDB/QEMU privado).
                for pid in descendants(self.proc.pid):
                    try:
                        os.kill(pid, signal.SIGTERM)
                        print(f"[WARN] SIGTERM a hijo propio pid={pid}", flush=True)
                    except ProcessLookupError:
                        pass
                try:
                    self.proc.wait(timeout=3)
                except Exception:
                    print("[ERROR] El inferior GDB no terminó tras retirar QEMU propio", flush=True)
        super().close()


def validar_evidencia_inyeccion(gdb_log, trace, variant):
    if not gdb_log.is_file() or gdb_log.stat().st_size == 0:
        return False, "log host-GDB ausente/vacío"
    text = gdb_log.read_text(encoding="utf8", errors="replace")
    marker = "force_absent_slave_with_stale_atapi" if variant == "firma_atapi" else "force_absent_slave_selected"
    if marker not in text or "INJECT skip_callback" not in text or "INJECT release_scheduled" not in text:
        return False, "GDB no confirma estado inyectado y callback reprogramado"
    if not trace.is_file() or trace.stat().st_size == 0:
        return False, "traza IDE ausente/vacía"
    if not sonda.traza_incluye_reset_primario(trace):
        return False, "traza IDE no cubre reset primario"
    return True, "inyección y traza verificadas"


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    ap.add_argument("--etiqueta", required=True, help="sufijo único y seguro para las evidencias")
    ap.add_argument("--inyeccion", choices=("race", "firma-atapi"), default="race")
    ap.add_argument("--plazo", type=float, default=35)
    args = ap.parse_args(argv)
    image = args.img.resolve()
    if (not dentro_de_dist(image) or not image.is_file() or len(args.sha256) != 64
            or any(c not in "0123456789abcdef" for c in args.sha256)
            or not args.etiqueta or len(args.etiqueta) > 48
            or any(c not in "abcdefghijklmnopqrstuvwxyz0123456789-" for c in args.etiqueta)
            or not 5 <= args.plazo <= 45):
        ap.error("imagen, SHA, etiqueta o plazo inválido")
    actual = sonda.sha256(image)
    if actual != args.sha256:
        print(f"[FAIL] SHA de imagen {actual} != {args.sha256}; no se lanza la inyección")
        return 1
    variant = "firma_atapi" if args.inyeccion == "firma-atapi" else "race"
    serial = ROOT / f"docs/evidencias/b203/t032-hgdb-{variant}-{args.etiqueta}.log"
    trace = serial.with_name(serial.stem + "-ide.log")
    gdb_log = ROOT / f"docs/evidencias/t032/continuacion/hgdb-{variant}-{args.etiqueta}.gdb.log"
    if any(p.exists() for p in (serial, trace, gdb_log)):
        print("[FAIL] Evidencia ya existe; no se sobrescribe", flush=True)
        return 1
    serial.parent.mkdir(parents=True, exist_ok=True)
    gdb_log.parent.mkdir(parents=True, exist_ok=True)
    before = os.environ.get("PATH", "")
    os.environ["PATH"] = str(WRAPPER_DIR) + os.pathsep + before
    os.environ["T032_HGDB_SCRIPT"] = "inyeccion_firma_atapi.gdb" if args.inyeccion == "firma-atapi" else "inyeccion.gdb"
    os.environ["T032_HGDB_LOG"] = str(gdb_log)
    sonda.PortixHeadlessRunner = RunnerQmpQuit
    print(f"[INFO] imagen_sha={actual}; inyección={args.inyeccion}; evidencia={serial.name}", flush=True)
    ok, detail, duration = sonda.pasada(image, serial, args.plazo, trace)
    after = sonda.sha256(image)
    evidencia_ok, evidencia_detail = validar_evidencia_inyeccion(gdb_log, trace, variant)
    print(f"[{'PASS' if ok else 'OBSERVACIÓN'}] arranque={ok}; {detail}; duración={duration:.2f}s")
    print(f"[{'PASS' if evidencia_ok else 'FAIL'}] {evidencia_detail}")
    print(f"[{'PASS' if after == actual else 'FAIL'}] imagen original SHA tras ensayo={after}")
    print(f"[INFO] GDB log={gdb_log}; RC 0 significa harness/traza íntegros, no necesariamente boot PASS")
    return 0 if after == actual and evidencia_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
