#!/usr/bin/env python3
"""T-033: Java -version en un arranque limpio; una VM y plazo original de 120 s."""
import argparse
import re
import time
from pathlib import Path

if __package__:
    from .headless_runner import PortixHeadlessRunner
    from .image_paths import inside_dist
    from .probe_ata_b203 import classify_boot, sha256
    from .probe_java_reuse_b203 import run_java, commands_java
    from .checks_b203 import pages_from_file, verify_delta, verify_irq_java, verify_mappings_java
else:
    from headless_runner import PortixHeadlessRunner
    from image_paths import inside_dist
    from probe_ata_b203 import classify_boot, sha256
    from probe_java_reuse_b203 import run_java, commands_java
    from checks_b203 import pages_from_file, verify_delta, verify_irq_java, verify_mappings_java


def run_in_vm(r):
    start = time.monotonic()
    while time.monotonic() - start < 30:
        with r.log_lock:
            serial = r.log
        ok, finished, detail = classify_boot(serial)
        if finished:
            break
        if r.proc is None or r.proc.poll() is not None:
            detail = "QEMU terminó antes de init"
            break
        time.sleep(0.05)
    else:
        ok, detail = False, "arranque excedió 30 s"
    print(f"[{'PASS' if ok else 'FAIL'}] T-033 arranque: {detail}", flush=True)
    if not ok:
        print("[INCOMPLETA] Java no se ejecutó; no se reintenta el arranque", flush=True)
        return 1

    if not r.execute_and_verify("echo JAVA-VERSION-LISTA", "JAVA-VERSION-LISTA", "Consola lista", timeout=10):
        print("[INCOMPLETA] Consola no respondió; Java no se ejecutó", flush=True)
        return 1
    idx = r.get_log_len()
    reading = r.execute_and_verify("cat /proc/smp", "mmap_fichero_perezoso:", "Contador antes de Java", timeout=8)
    with r.log_lock:
        before = pages_from_file(r.log[idx:])
    if not reading or before is None:
        print("[FAIL] Contador inicial ausente o ambiguo; Java no se ejecutó", flush=True)
        return 1
    print(f"[T-033] Páginas iniciales: {before}; se ejecuta sólo versión, sin clase previa", flush=True)
    # El predicado de mapeos consume líneas [SYS] MMAP, que el núcleo solo
    # emite cuando la traza está activa. Igual que la sección Java del runner,
    # activarla alrededor de la JVM evita un FAIL falso por falta de telemetría.
    if not r.serial_trace(True):
        print("[FAIL] no se pudo activar la traza de syscalls antes de Java", flush=True)
        return 1
    beginning_java = r.get_log_len()
    command, mode, limit = commands_java()[0]
    ok, available, _ = run_java(r, command, mode, limit, progress=True)
    failures = int(not ok)
    if not available:
        print("[INCOMPLETA] Contador final omitido: Java no terminó en la ventana diagnóstica", flush=True)
        return max(failures, 1)

    if not r.serial_trace(False):
        print("[FAIL] no se pudo desactivar la traza de syscalls tras Java", flush=True)
        failures += 1
    idx = r.get_log_len()
    reading = r.execute_and_verify("cat /proc/smp", "respiros: abiertos", "Contador después de Java", timeout=8)
    with r.log_lock:
        final = r.log[idx:]
        span_java = r.log[beginning_java:idx]
    after = pages_from_file(final)
    ok_delta, delta = verify_delta(before, after)
    ok_map, lazy, eager = verify_mappings_java(span_java)
    print(f"[{'PASS' if reading and ok_delta else 'FAIL'}] Páginas: {before} -> {after}, delta={delta}; exigido 1000 <= delta < 34389", flush=True)
    print(f"[{'PASS' if ok_map else 'FAIL'}] Mapeo JVM: perezoso máximo={lazy}, ansioso máximo={eager}", flush=True)
    failures += int(not (reading and ok_delta)) + int(not ok_map)
    ok_irq, lost, gap = verify_irq_java(final)
    print(f"[{'PASS' if ok_irq else 'FAIL'}] T-026: hueco={gap} us (<300000), perdidos={lost} (<600)", flush=True)
    failures += int(not ok_irq)
    return failures


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    args = ap.parse_args()
    image = args.img.resolve()
    if not inside_dist(image) or not image.is_file() or not re.fullmatch(r"[0-9a-f]{64}", args.sha256):
        print("[FAIL] Imagen o SHA-256 inválidos; imagen debe estar en build/dist", flush=True)
        return 1
    before = sha256(image)
    if before != args.sha256:
        print(f"[FAIL] SHA-256 de imagen distinto: {before}", flush=True)
        return 1
    print(f"[T-033] Imagen verificada {before}; sólo java -version, plazo 120 s; no certifica", flush=True)
    r = None
    failures = 1
    try:
        r = PortixHeadlessRunner(str(image), verbose=True, silicon=True, keep=False)
        r.start_qemu()
        failures = run_in_vm(r)
    finally:
        if r is not None:
            r.close()
            if any(v is False for v in r.results.values()):
                failures += 1
    after = sha256(image)
    if before != after:
        print(f"[FAIL] Imagen original modificada: {before} -> {after}", flush=True)
        failures += 1
    else:
        print(f"[PASS] Imagen original intacta: {after}", flush=True)
    print(f"T-033 VERSIÓN AISLADA: fallos={failures}; clase omitida por diseño; no certifica b203.", flush=True)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
