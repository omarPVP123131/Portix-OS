#!/usr/bin/env python3
"""Arranques BIOS acotados y aislados para observar T-032; no certifican b203."""
import argparse
import hashlib
import json
import re
import time
from pathlib import Path

if __package__:
    from .headless_runner import PortixHeadlessRunner
    from .image_paths import inside_dist
else:
    from headless_runner import PortixHeadlessRunner
    from image_paths import inside_dist

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/evidencias/b203"


def classify_boot(serial):
    """Sólo aprueba disco real, raíz ext2 e init; un modo degradado es fallo."""
    text = serial.replace("\r", "")
    if "[MODO DEGRADADO]" in text:
        return False, True, "el núcleo entró en modo degradado"
    if "[R3] init process PID=1 registered" not in text:
        return False, False, "init aún no aparece"
    tests = (
        (r"(?m)^ATA \[pri/master\] ATA\s+LBA(?:28|48)\s+[1-9]\d* MiB\s+\S.*$", "ATA primario ausente o inválido"),
        (r"(?m)^\[FS\] dev0_kind=1$", "device 0 no es ATA"),
        (r"(?m)^\[EXT2\] montado en / \(raiz\): .*", "no se confirmó raíz ext2"),
        (r"(?m)^\[R3\] init process PID=1 registered$", "init no es una línea exacta"),
    )
    for patron, detail in tests:
        if not re.search(patron, text):
            return False, True, detail
    return True, True, "ATA primario, raíz ext2 e init presentes"


def sha256(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(8 * 1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def arguments_trace(path):
    # Sin eventos por palabra de datos. El estado alternativo se habilita por
    # QMP sólo durante la ventana del segundo scan para limitar su volumen.
    events = ("ide_ctrl_write", "ide_reset", "ide_bus_exec_cmd", "ide_ioport_read", "ide_ioport_write")
    return [x for event in events for x in ("-trace", f"enable={event}")] + ["-trace", f"file={path}"]


def switch_alternative_state(r, active):
    response = r.qmp("trace-event-set-state", {"name": "ide_status_read", "enable": active})
    try:
        return "return" in json.loads(response.decode("utf8"))
    except (ValueError, UnicodeError, AttributeError):
        return False


def trace_includes_primary_reset(path):
    """Exige lecturas alternativas durante el SRST primario del segundo scan."""
    en_reset = False
    with path.open("r", encoding="ascii", errors="replace") as f:
        for line in f:
            if line.startswith("ide_ctrl_write") and "@ 0x3f6 " in line:
                if "val 0x06;" in line:
                    en_reset = True
                elif "val 0x02;" in line:
                    en_reset = False
            elif en_reset and line.startswith("ide_status_read") and "@ 0x3f6 " in line:
                return True
    return False


def pass_no(image, output, deadline, trace=None):
    start = time.monotonic()
    r = None
    serial = ""
    cmd = "no iniciado"
    ok = False
    detail = "sin resultado"
    active_trace = False
    enabled_trace = False
    disabled_trace = False
    try:
        # El runner crea una copia privada única bajo build/dist y la retira
        # sólo después de detener SU QEMU. No toca la imagen suministrada.
        r = PortixHeadlessRunner(str(image), verbose=False, silicon=True, keep=False)
        r.start_qemu(qemu_args=arguments_trace(trace) if trace else ())
        cmd = repr(r.proc.args)
        t0 = time.monotonic()
        while time.monotonic() - t0 < deadline:
            with r.log_lock:
                serial = r.log
            if trace is not None and trace.exists() and trace.stat().st_size > 128 * 1024 * 1024:
                detail = "traza IDE superó 128 MiB: arranque interrumpido por seguridad"
                break
            # AtaBus::scan ocurre antes de HardwareInfo y demasiado pronto
            # para habilitar QMP al recibir PIT. Activar tras el marcador de CPU,
            # antes de que arranque la inicialización del hardware.
            if trace is not None and not enabled_trace and "[CPU] CR4=" in serial:
                enabled_trace = switch_alternative_state(r, True)
                active_trace = enabled_trace
                if not enabled_trace:
                    detail = "QMP no activó la traza de estado alternativo"
                    break
            if active_trace and ("[FS] dev0_kind=" in serial or "[MODO DEGRADADO]" in serial):
                disabled_trace = switch_alternative_state(r, False)
                active_trace = False
                if not disabled_trace:
                    detail = "QMP no desactivó la traza de estado alternativo"
                    break
            ok, concluded, detail = classify_boot(serial)
            if concluded:
                break
            if r.proc.poll() is not None:
                detail = "QEMU terminó antes de llegar a init"
                break
            time.sleep(0.001 if trace is not None else 0.05)
        else:
            detail = f"plazo de {deadline:g} s agotado: {detail}"
    except Exception as exc:
        detail = f"excepción del ejecutor: {type(exc).__name__}: {exc}"
    finally:
        if r is not None:
            try:
                r.close()
            except Exception as exc:
                ok = False
                detail += f"; excepción al cerrar recursos: {type(exc).__name__}: {exc}"
            if any(v is False for v in r.results.values()):
                ok = False
                detail += "; error al cerrar recursos propios"
        if trace is not None:
            if not trace.is_file() or trace.stat().st_size == 0:
                ok = False
                detail += "; traza IDE de QEMU ausente o vacía"
            elif not enabled_trace or not disabled_trace or not trace_includes_primary_reset(trace):
                ok = False
                detail += "; traza alternativa no cubrió el reset primario"
        duration = time.monotonic() - start
        header = (f"imagen={image}\nqemu={cmd}\nplazo_vm_s={deadline:g}\n"
                    f"traza_alternativa_activada={enabled_trace} desactivada={disabled_trace}\n"
                    f"duracion_total_s={duration:.2f}\nresultado={'PASS' if ok else 'FAIL'}\n"
                    f"detalle={detail}\n--- SERIE ---\n")
        with output.open("x", encoding="utf8") as f:
            f.write(header + serial)
    return ok, detail, duration


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    ap.add_argument("--label", required=True, help="etiqueta nueva para logs, p. ej. base118")
    ap.add_argument("--repetitions", type=int, default=4, choices=range(1, 6))
    ap.add_argument("--timeout", type=float, default=30.0, help="segundos máximos por VM; entre 5 y 45")
    ap.add_argument("--ata-trace", action="store_true", help="guardar eventos IDE seleccionados de QEMU")
    args = ap.parse_args()
    img = args.img.resolve()
    if not inside_dist(img) or not img.is_file() or not 5 <= args.timeout <= 45:
        print("[FAIL] Imagen o plazo inválidos; la imagen debe estar en build/dist", flush=True)
        return 1
    if not re.fullmatch(r"[a-z0-9-]{1,40}", args.label) or not re.fullmatch(r"[0-9a-f]{64}", args.sha256):
        print("[FAIL] Etiqueta o SHA-256 inválidos", flush=True)
        return 1
    outputs = [EVIDENCE / f"t032-{args.label}-{n:02}.log" for n in range(1, args.repetitions + 1)]
    traces = [p.with_name(p.stem + "-ide.log") for p in outputs] if args.ata_trace else [None] * len(outputs)
    if any(p.exists() for p in outputs + [p for p in traces if p is not None]):
        print("[FAIL] Ya existen registros para esa etiqueta; no se sobrescriben", flush=True)
        return 1
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    before = sha256(img)
    if before != args.sha256:
        print(f"[FAIL] SHA-256 de la imagen no coincide: {before}", flush=True)
        return 1
    print(f"[INFO] Imagen verificada: {before}; {len(outputs)} arranques en serie; límite VM {args.timeout:g} s", flush=True)
    failures_boot = 0
    for n, (output, trace) in enumerate(zip(outputs, traces), 1):
        ok, detail, duration = pass_no(img, output, args.timeout, trace)
        failures_boot += not ok
        print(f"[{'PASS' if ok else 'FAIL'}] T-032 arranque {n}/{len(outputs)}: {detail}; {duration:.1f} s; {output.name}", flush=True)
    after = sha256(img)
    integrity = after == before
    if not integrity:
        print(f"[FAIL] La imagen de entrada cambió: {before} -> {after}", flush=True)
    else:
        print(f"[PASS] Imagen de entrada intacta: {after}", flush=True)
    print(f"T-032 RESULTADO: {len(outputs)-failures_boot}/{len(outputs)} arranques; integridad={'PASS' if integrity else 'FAIL'}; no certifica b203.", flush=True)
    return 1 if failures_boot or not integrity else 0


if __name__ == "__main__":
    raise SystemExit(main())
