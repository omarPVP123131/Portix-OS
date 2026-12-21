#!/usr/bin/env python3
"""T-035: una VM BIOS, ciclo de vida de páginas y controles negativos acotados."""
import argparse
import hashlib
import os
import re
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

if __package__:
    from .headless_runner import PortixHeadlessRunner
    from .image_paths import RUN, inside_dist
    from .probe_ata_b203 import classify_boot, sha256
    from .probe_image_t029 import locate_ext2
    from .checks_t035_memory import MODES, NAME, result_vm
else:
    from headless_runner import PortixHeadlessRunner
    from image_paths import RUN, inside_dist
    from probe_ata_b203 import classify_boot, sha256
    from probe_image_t029 import locate_ext2
    from checks_t035_memory import MODES, NAME, result_vm

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "build/packages/t035_memory"
SOURCE = ROOT / "scripts/guest_probes/t035_memory.rs"


def select_modes(string):
    names = tuple(string.split(",")) if string else MODES
    if not names or len(set(names)) != len(names) or any(n not in MODES for n in names):
        raise ValueError("modos inválidos o duplicados")
    return names


def try_it(r, mode, limit):
    start = r.get_log_len()
    t0 = time.monotonic()
    r.send_command(f"run {NAME} {mode}")
    text = ""
    ok = finished = False
    detail = "sin salida"
    while time.monotonic() - t0 < limit:
        with r.log_lock:
            text = r.log[start:]
        ok, finished, detail = result_vm(text, mode)
        if finished or r.proc is None or r.proc.poll() is not None:
            break
        time.sleep(0.05)
    print(f"[{'PASS' if ok else 'FAIL'}] T-035 {mode}: {detail}; {time.monotonic()-t0:.1f} s; límite {limit} s", flush=True)
    if not finished:
        try:
            r._stdin_write(b"\x1d")
            r.proc.stdin.flush()
        except (OSError, AttributeError):
            pass
        return False, False
    pos = text.rfind("PROC: exit PID=")
    ready, _ = r.wait_for_pattern("root@portix:", start_idx=start + max(0, pos), timeout=8)
    if not ready:
        print("[FAIL] La consola no volvió tras la sonda", flush=True)
    return ok and ready, ready


def verify_elf_stopped_disk(r, fingerprint):
    """Inspecciona exclusivamente una copia privada tras detener QEMU."""
    if r.proc is None or r.proc.poll() is None or not r._img_copy:
        print("[FAIL] QEMU debe estar detenido antes de leer el disco", flush=True)
        return False
    image = Path(r._img_copy)
    debugfs = shutil.which("debugfs") or next((p for p in ("/usr/sbin/debugfs", "/sbin/debugfs") if Path(p).is_file()), None)
    if not inside_dist(image) or not image.is_file() or not debugfs or not inside_dist(RUN):
        print("[FAIL] Copia privada o debugfs no disponible", flush=True)
        return False
    RUN.mkdir(parents=True, exist_ok=True)
    fd, name = tempfile.mkstemp(prefix="t035-ext2-", suffix=".img", dir=RUN)
    os.close(fd)
    extracted = Path(name)
    try:
        with image.open("rb") as origin, extracted.open("wb") as destination:
            start, size = locate_ext2(origin.read(512), image.stat().st_size)
            origin.seek(start)
            remaining = size
            while remaining:
                block = origin.read(min(remaining, 8 * 1024 * 1024))
                if not block:
                    raise ValueError("partición truncada")
                destination.write(block)
                remaining -= len(block)
        result = subprocess.run([debugfs, "-R", f"cat {NAME}", str(extracted)],
                                   capture_output=True, timeout=20, env=dict(os.environ, LC_ALL="C"))
        expected = BINARY.read_bytes()
        found = hashlib.sha256(result.stdout).hexdigest()
        ok = result.returncode == 0 and bool(expected) and result.stdout == expected and found == fingerprint
        print(f"[{'PASS' if ok else 'FAIL'}] ELF ext2 idéntico byte a byte; SHA-256={found}; bytes={len(result.stdout)}", flush=True)
        return ok
    except (OSError, ValueError, subprocess.TimeoutExpired) as e:
        print(f"[FAIL] Inspección offline del ELF: {e}", flush=True)
        return False
    finally:
        extracted.unlink(missing_ok=True)


def run_in_vm(r, modes, limit):
    if r.httpd is None:
        print("[FAIL] No arrancó el servidor local", flush=True)
        return [], False
    t0 = time.monotonic()
    ok = False
    detail = "sin arranque"
    while time.monotonic() - t0 < 35:
        with r.log_lock:
            serial = r.log
        ok, finished, detail = classify_boot(serial)
        if finished or r.proc is None or r.proc.poll() is not None:
            break
        time.sleep(0.05)
    print(f"[{'PASS' if ok else 'FAIL'}] T-035 arranque: {detail}", flush=True)
    if not ok:
        return [], False
    tam = BINARY.stat().st_size
    if not r.execute_and_verify(f"run curl -o {NAME} http://10.0.2.2:8000/t035_memory",
                                f"guardado exitosamente en '{NAME}' ({tam} bytes)",
                                "T-035: fixture Rust descargado al ext2", timeout=45):
        return [], False
    results = []
    for mode in modes:
        approved, ready = try_it(r, mode, limit)
        results.append((mode, approved))
        if not ready:
            print("[INCOMPLETA] Se omiten los siguientes modos: la consola no está disponible", flush=True)
            break
    return results, True


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    ap.add_argument("--binary-sha", required=True)
    ap.add_argument("--modes", default="", help="lista separada por comas; por defecto todos")
    ap.add_argument("--limit", type=int, default=15, choices=range(1, 31), metavar="1..30")
    args = ap.parse_args()
    try:
        modes = select_modes(args.modes)
    except ValueError as e:
        print(f"[FAIL] {e}", flush=True)
        return 1
    image = args.img.resolve()
    if (not inside_dist(image) or not image.is_file() or not BINARY.is_file() or not SOURCE.is_file()
        or not re.fullmatch(r"[0-9a-f]{64}", args.sha256)
        or not re.fullmatch(r"[0-9a-f]{64}", args.binary_sha)):
        print("[FAIL] Imagen, fixture, fuente o hashes inválidos", flush=True)
        return 1
    img_sha, bin_sha, source_sha = sha256(image), sha256(BINARY), sha256(SOURCE)
    if img_sha != args.sha256 or bin_sha != args.binary_sha:
        print(f"[FAIL] Hash distinto: imagen={img_sha} binario={bin_sha}", flush=True)
        return 1
    print(f"[INFO] Diagnóstico BIOS; imagen SHA-256={img_sha}; ELF={bin_sha}; fuente={source_sha}; modos={','.join(modes)}", flush=True)
    r = None
    results = []
    downloaded = inspection = closing_ok = False
    try:
        r = PortixHeadlessRunner(str(image), verbose=True, silicon=True, keep=False)
        r.start_http_server(port=8000)
        r.start_qemu()
        results, downloaded = run_in_vm(r, modes, args.limit)
        if downloaded and r.proc is not None:
            if r.proc.poll() is None:
                r.proc.terminate()
                try:
                    r.proc.wait(timeout=8)
                except subprocess.TimeoutExpired:
                    print("[FAIL] QEMU no se detuvo; se prohíbe inspeccionar el disco", flush=True)
            if r.proc.poll() is not None:
                inspection = verify_elf_stopped_disk(r, bin_sha)
    finally:
        if r is not None:
            r.close()
            closing_ok = not any(v is False for v in r.results.values())
    intact = sha256(image) == img_sha and sha256(BINARY) == bin_sha and sha256(SOURCE) == source_sha
    print(f"[{'PASS' if intact else 'FAIL'}] Imagen fuente, ELF y fuente Rust intactos", flush=True)
    approved = sum(ok for _, ok in results)
    failed = len(results) - approved
    skipped = len(modes) - len(results)
    valid = (not failed and not skipped and downloaded and inspection and intact and closing_ok)
    print(f"T-035 RESULTADO: casos={len(results)}/{len(modes)}; aprobados={approved}; fallidos={failed}; omitidos={skipped}; integridad_ext2={'PASS' if inspection else 'FAIL'}; no certifica b203", flush=True)
    return 0 if valid else 1


if __name__ == "__main__":
    raise SystemExit(main())
