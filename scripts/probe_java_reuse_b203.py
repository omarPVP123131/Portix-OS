#!/usr/bin/env python3
"""Reproduce Java en una copia privada de un disco ya instalado; no certifica b203."""
import argparse
import os
import time
from pathlib import Path

if __package__:
    from .headless_runner import PortixHeadlessRunner
    from .image_paths import inside_dist
    from .checks_b203 import pages_from_file, verify_delta, verify_irq_java, verify_mappings_java
    from .checks_java_b203 import result_java
else:
    from headless_runner import PortixHeadlessRunner
    from image_paths import inside_dist
    from checks_b203 import pages_from_file, verify_delta, verify_irq_java, verify_mappings_java
    from checks_java_b203 import result_java


def commands_java(class_first=False):
    java = "run /usr/lib/jvm/java-21-openjdk-amd64/bin/java"
    version = (java + " -version", "version", 120)
    klass = (java + " -cp /usr/local T010Java", "clase", 180)
    return (klass, version) if class_first else (version, klass)


def summary_progress_java(text):
    """Actividad observada, no una prueba de éxito ni de ausencia de bloqueo."""
    text = text.replace("\r", "")
    lines = text.splitlines()
    relevant = [l for l in lines if l.startswith(("[RAMFS]", "[PROCFS]", "[SYS]", "[T-005]", "SCHED", "[R3]", "PROC: exit"))]
    return (f"lineas={len(lines)} hilos={sum(l.startswith('[T-005] hilo tid=') for l in lines)} "
            f"mmap={sum(l.startswith('[SYS] MMAP') for l in lines)} "
            f"cambios_sched={sum(l.startswith('SCHED') for l in lines)} "
            f"ultima={relevant[-1][:140] if relevant else 'sin actividad registrada'}")


def cpu_qemu_seconds(pid):
    """CPU acumulada por el proceso QEMU en el anfitrión, si /proc existe."""
    try:
        rest = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
        return (int(rest[11]) + int(rest[12])) / os.sysconf("SC_CLK_TCK")
    except (OSError, ValueError, IndexError):
        return None


def run_java(r, command, mode, limit, progress=False):
    start = r.get_log_len()
    t0 = time.monotonic()
    cpu_start = cpu_qemu_seconds(r.proc.pid) if progress and r.proc is not None else None
    next_item = 30
    intermediate_dump = False
    r.send_command(command)
    detail = "sin entrada ni salida concluyente"
    text = ""
    ok = False
    while time.monotonic() - t0 < limit:
        with r.log_lock:
            text = r.log[start:]
        ok, detail = result_java(text, mode)
        if ok or "terminó con código" in detail:
            break
        if r.proc is None or r.proc.poll() is not None:
            detail = "QEMU terminó antes de completar la orden"
            break
        elapsed = time.monotonic() - t0
        if progress and elapsed >= next_item:
            cpu = cpu_qemu_seconds(r.proc.pid)
            cpu_txt = f"{cpu - cpu_start:.1f}" if cpu is not None and cpu_start is not None else "no disponible"
            print(f"[T-033 PROGRESO] {mode} t={elapsed:.1f}s cpu_qemu={cpu_txt}s {summary_progress_java(text)}", flush=True)
            next_item += 30
            if elapsed >= 60 and not intermediate_dump:
                try:
                    r._stdin_write(b"\x1d")
                    r.proc.stdin.flush()
                    print("[T-033 INFO] Se solicitó un único volcado SMP intermedio", flush=True)
                except Exception as exc:
                    print(f"[T-033 INFO] No se pudo solicitar volcado intermedio: {exc}", flush=True)
                intermediate_dump = True
        time.sleep(0.1)
    total_time = time.monotonic() - t0
    print(f"[{'PASS' if ok else 'FAIL'}] Java {mode}: {detail}; {total_time:.1f} s, límite {limit} s", flush=True)
    if ok:
        # No confundir el prompt que precede al eco con el posterior a la salida.
        pos = text.rfind("PROC: exit PID=")
        ready, _ = r.wait_for_pattern("root@portix:", start_idx=start + max(pos, 0), timeout=10)
        if not ready:
            print("[FAIL] El prompt no volvió después de la salida de Java", flush=True)
            return False, False, start
        return True, True, start
    # Diagnóstico sin convertir el plazo agotado en éxito; esperar como máximo
    # 20 s adicionales para ver si el proceso terminó tarde y poder continuar.
    try:
        r._stdin_write(b"\x1d")
        r.proc.stdin.flush()
    except Exception as exc:
        print(f"[INFO] No se pudo solicitar volcado SMP: {exc}", flush=True)
    t_diag = time.monotonic()
    while time.monotonic() - t_diag < 20:
        with r.log_lock:
            text = r.log[start:]
        late, state = result_java(text, mode)
        if late:
            print(f"[INFO] Java {mode} terminó tarde ({state}); el FAIL por plazo se conserva", flush=True)
            pos = text.rfind("PROC: exit PID=")
            ready, _ = r.wait_for_pattern("root@portix:", start_idx=start + max(pos, 0), timeout=5)
            return False, ready, start
        if "terminó con código" in state:
            pos = text.rfind("PROC: exit PID=")
            ready, _ = r.wait_for_pattern("root@portix:", start_idx=start + max(pos, 0), timeout=5)
            return False, ready, start
        if r.proc is None or r.proc.poll() is not None:
            break
        time.sleep(0.1)
    print(f"[INFO] Java {mode} no terminó en la ventana diagnóstica; no se envía otra orden", flush=True)
    return False, False, start


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", required=True, type=Path, help="imagen detenida y verificada bajo build/dist")
    ap.add_argument("--class-first", action="store_true", help="probar antes la clase con hilos, sin alterar los límites")
    args = ap.parse_args()
    image = args.img.resolve()
    if not inside_dist(image) or not image.is_file():
        print("[FAIL] Falta imagen bajo build/dist")
        return 1
    print("[INFO] Reutilización diagnóstica: no instala paquetes y no es suite ni certificación.", flush=True)
    r = None
    failures = 0
    try:
        r = PortixHeadlessRunner(str(image), verbose=True, silicon=True, keep=False)
        r.start_qemu()
        init, _ = r.wait_for_pattern("init process PID=1 registered", timeout=40)
        if not init:
            print("[FAIL] La imagen no arrancó hasta init", flush=True)
            return 1
        # La consola no presenta prompt hasta recibir una orden. El eco se
        # excluye: se exige el texto de salida real y se espera el prompt final.
        console = r.execute_and_verify("echo JAVA-REUSO-LISTO", "JAVA-REUSO-LISTO", "Consola lista", timeout=10)
        if not console:
            print("[FAIL] La consola no respondió a la orden de disponibilidad", flush=True)
            return 1
        idx = r.get_log_len()
        reading = r.execute_and_verify("cat /proc/smp", "mmap_fichero_perezoso:", "Contador antes de Java", timeout=8)
        with r.log_lock:
            before = pages_from_file(r.log[idx:])
        if not reading or before is None:
            print("[FAIL] Contador inicial ausente o ambiguo", flush=True)
            return 1
        print(f"[INFO] Páginas antes de Java: {before}", flush=True)
        start_java = r.get_log_len()
        commands = commands_java(args.class_first)
        print("[INFO] Orden: " + ", ".join(mode for _, mode, _ in commands), flush=True)
        for command, mode, limit in commands:
            ok, available, _ = run_java(r, command, mode, limit)
            failures += not ok
            if not available:
                print("[INCOMPLETA] Orden restante y contador final omitidos: el proceso anterior no terminó", flush=True)
                return 1
        idx = r.get_log_len()
        reading = r.execute_and_verify("cat /proc/smp", "respiros: abiertos", "Contador después de Java", timeout=8)
        with r.log_lock:
            span_final = r.log[idx:]
            span_java = r.log[start_java:idx]
        after = pages_from_file(span_final)
        ok_delta, delta = verify_delta(before, after)
        ok_map, lazy, eager = verify_mappings_java(span_java)
        print(f"[{'PASS' if reading and ok_delta else 'FAIL'}] Delta de páginas: {before} -> {after}, delta={delta}; exigido 1000 <= delta < 34389", flush=True)
        print(f"[{'PASS' if ok_map else 'FAIL'}] Mapeo JVM: perezoso máximo={lazy}, ansioso máximo={eager}", flush=True)
        failures += not (reading and ok_delta)
        failures += not ok_map
        ok_irq, lost, gap = verify_irq_java(span_final)
        print(f"[{'PASS' if ok_irq else 'FAIL'}] T-026: hueco={gap} us (<300000), perdidos={lost} (<600)", flush=True)
        failures += not ok_irq
    finally:
        if r is not None:
            r.close()
            if any(v is False for v in r.results.values()):
                failures += 1
    print(f"SONDA JAVA REUSO: fallos={failures}; diagnóstico parcial, NO certifica.", flush=True)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
