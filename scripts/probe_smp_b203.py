#!/usr/bin/env python3
"""T-033 SMP: una VM, controles negativos y lecturas reales, sin certificar b203."""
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
    from .checks_t033_smp import MODES, result_smp
else:
    from headless_runner import PortixHeadlessRunner
    from image_paths import RUN, inside_dist
    from probe_ata_b203 import classify_boot, sha256
    from probe_image_t029 import locate_ext2
    from checks_t033_smp import MODES, result_smp

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "build/packages/t033_smp"
SOURCE = ROOT / "scripts/guest_probes/t033_smp.rs"


def try_it(r, mode, limit=25):
    start = r.get_log_len()
    t0 = time.monotonic()
    r.send_command(f"run /usr/local/t033smp {mode}")
    text = ""
    ok = finished = False
    detail = "sin salida"
    while time.monotonic() - t0 < limit:
        with r.log_lock:
            text = r.log[start:]
        ok, finished, detail = result_smp(text, mode)
        if finished or r.proc is None or r.proc.poll() is not None:
            break
        time.sleep(0.05)
    print(f"[{'PASS' if ok else 'FAIL'}] T-033 SMP {mode}: {detail}; {time.monotonic()-t0:.1f} s; límite {limit} s", flush=True)
    if not finished:
        try:
            r._stdin_write(b"\x1d")
            r.proc.stdin.flush()
        except Exception:
            pass
        return False, False
    pos = text.rfind("PROC: exit PID=")
    ready, _ = r.wait_for_pattern("root@portix:", start_idx=start + max(0, pos), timeout=8)
    if not ready:
        print("[FAIL] La consola no volvió tras la sonda", flush=True)
    return ok and ready, ready


def verify_binary_in_stopped_disk(r, expected_hash):
    """Sólo lee la copia privada DESPUÉS de detener QEMU y compara bytes y SHA.

    La partición temporal también vive bajo build/dist y se elimina al terminar.
    Un fallo invalida la atribución de la prueba, no se trata como advertencia.
    """
    if r.proc is None or r.proc.poll() is None or not r._img_copy:
        print("[FAIL] QEMU debe estar detenido antes de inspeccionar el disco", flush=True)
        return False
    image = Path(r._img_copy)
    debugfs = shutil.which("debugfs") or next((p for p in ("/usr/sbin/debugfs", "/sbin/debugfs") if Path(p).is_file()), None)
    if not inside_dist(image) or not image.is_file() or not debugfs or not inside_dist(RUN):
        print("[FAIL] No se puede inspeccionar la copia privada ext2", flush=True)
        return False
    RUN.mkdir(parents=True, exist_ok=True)
    fd, name = tempfile.mkstemp(prefix="t033-smp-ext2-", suffix=".img", dir=RUN)
    os.close(fd)
    extracted = Path(name)
    try:
        with image.open("rb") as source, extracted.open("wb") as destination:
            start, size = locate_ext2(source.read(512), image.stat().st_size)
            source.seek(start)
            remaining = size
            while remaining:
                block = source.read(min(remaining, 8 * 1024 * 1024))
                if not block:
                    raise ValueError("partición truncada")
                destination.write(block)
                remaining -= len(block)
        p = subprocess.run([debugfs, "-R", "cat /usr/local/t033smp", str(extracted)],
                           capture_output=True, timeout=20, env=dict(os.environ, LC_ALL="C"))
        expected = BINARY.read_bytes()
        found = hashlib.sha256(p.stdout).hexdigest()
        ok = p.returncode == 0 and bool(expected) and p.stdout == expected and found == expected_hash
        print(f"[{'PASS' if ok else 'FAIL'}] ELF del ext2 idéntico byte a byte; SHA-256={found}; bytes={len(p.stdout)}; debugfs={p.returncode}", flush=True)
        return ok
    except (OSError, ValueError, subprocess.TimeoutExpired) as e:
        print(f"[FAIL] Inspección de ELF en ext2: {e}", flush=True)
        return False
    finally:
        extracted.unlink(missing_ok=True)


def run_in_vm(r):
    if r.httpd is None:
        print("[FAIL] Servidor local no arrancó", flush=True)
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
    print(f"[{'PASS' if ok else 'FAIL'}] T-033 SMP arranque: {detail}", flush=True)
    if not ok:
        return [], False
    tam = BINARY.stat().st_size
    if not r.execute_and_verify("run curl -o /usr/local/t033smp http://10.0.2.2:8000/t033_smp",
                                f"guardado exitosamente en '/usr/local/t033smp' ({tam} bytes)",
                                "T-033 SMP: sonda Rust descargada al ext2", timeout=45):
        return [], False
    results = []
    for mode in MODES:
        ok, ready = try_it(r, mode)
        results.append((mode, ok))
        if not ready:
            print("[INCOMPLETA] Se omiten los casos restantes: consola ocupada o VM detenida", flush=True)
            break
    return results, True


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    ap.add_argument("--binary-sha", required=True)
    args = ap.parse_args()
    image = args.img.resolve()
    if (not inside_dist(image) or not image.is_file() or not BINARY.is_file() or not SOURCE.is_file()
        or not re.fullmatch(r"[0-9a-f]{64}", args.sha256)
        or not re.fullmatch(r"[0-9a-f]{64}", args.binary_sha)):
        print("[FAIL] Imagen, binario, fuente o hashes inválidos", flush=True)
        return 1
    img_sha, bin_sha, source_sha = sha256(image), sha256(BINARY), sha256(SOURCE)
    if img_sha != args.sha256 or bin_sha != args.binary_sha:
        print(f"[FAIL] Hash distinto: imagen={img_sha} binario={bin_sha}", flush=True)
        return 1
    print(f"[INFO] Sólo diagnóstico BIOS; imagen SHA-256={img_sha}; ELF SHA-256={bin_sha}; fuente SHA-256={source_sha}", flush=True)
    r = None
    results = []
    downloaded = False
    inspection = False
    closing_ok = False
    try:
        r = PortixHeadlessRunner(str(image), verbose=True, silicon=True, keep=False)
        r.start_http_server(port=8000)
        r.start_qemu()
        results, downloaded = run_in_vm(r)
        if downloaded and r.proc is not None and r.proc.poll() is None:
            # La inspección del ext2 no se hace contra un disco en uso.
            r.proc.terminate()
            try:
                r.proc.wait(timeout=8)
                inspection = verify_binary_in_stopped_disk(r, bin_sha)
            except subprocess.TimeoutExpired:
                print("[FAIL] QEMU no se detuvo en 8 s; no se lee su disco", flush=True)
    finally:
        if r is not None:
            r.close()
            closing_ok = not any(v is False for v in r.results.values())
    intact = sha256(image) == img_sha and sha256(BINARY) == bin_sha and sha256(SOURCE) == source_sha
    print(f"[{'PASS' if intact else 'FAIL'}] Imagen fuente, ELF y fuente Rust intactos", flush=True)
    approved = sum(ok for _, ok in results)
    failed = len(results) - approved
    skipped = len(MODES) - len(results)
    valid = (len(results) == len(MODES) and failed == 0 and downloaded and inspection and intact and closing_ok)
    print(f"T-033 SMP RESULTADO: casos={len(results)}/{len(MODES)}; aprobados={approved}; fallidos={failed}; omitidos={skipped}; integridad_ext2={'PASS' if inspection else 'FAIL'}; no certifica b203", flush=True)
    return 0 if valid else 1


if __name__ == "__main__":
    raise SystemExit(main())
