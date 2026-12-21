#!/usr/bin/env python3
"""Inspección QMP de marcos y contraste local de PROT_NONE; una VM BIOS acotada."""
import argparse
import re
import time
from pathlib import Path

if __package__:
    from . import probe_smp_b203 as base
    from .headless_runner import PortixHeadlessRunner
    from .image_paths import inside_dist
    from .probe_ata_b203 import classify_boot, sha256
    from .checks_t033_smp import result_smp
    from .checks_t033_frames import PHASES, ADDRESSES, mark_phase, walk_pte, evaluate_captures
    from .safe_qmp import query_qmp
else:
    import probe_smp_b203 as base
    from headless_runner import PortixHeadlessRunner
    from image_paths import inside_dist
    from probe_ata_b203 import classify_boot, sha256
    from checks_t033_smp import result_smp
    from checks_t033_frames import PHASES, ADDRESSES, mark_phase, walk_pte, evaluate_captures
    from safe_qmp import query_qmp

ROOT = Path(__file__).resolve().parents[1]
BINARY = base.BINARY
SOURCE = base.SOURCE


def response_qmp(r, command, arguments=None):
    """Mismo cliente correlacionado que usa el ejecutor general."""
    return query_qmp(r.qmp_path, command, arguments)


def change_pause(r, pause):
    response_qmp(r, "stop" if pause else "cont")
    state = response_qmp(r, "query-status")
    if not isinstance(state, dict) or state.get("running") is not (not pause):
        raise ValueError(f"QEMU no confirmó el estado de pausa solicitado: {state!r}")


def read_physical(r, address, width):
    if not isinstance(address, int) or address < 0 or width not in ("gx", "bx"):
        raise ValueError("lectura física inválida")
    text = response_qmp(r, "human-monitor-command", {"command-line": f"xp /1{width} 0x{address:x}"})
    if not isinstance(text, str):
        raise ValueError("monitor no devolvió texto")
    m = re.fullmatch(r"\s*(?:0x)?([0-9a-fA-F]+):\s*0x([0-9a-fA-F]+)\s*", text)
    if not m or int(m.group(1), 16) != address:
        raise ValueError(f"lectura física ambigua: {text!r}")
    value = int(m.group(2), 16)
    if value >= (1 << (64 if width == "gx" else 8)):
        raise ValueError("lectura fuera de ancho")
    return value


def cr3_of_leader(text):
    text = text.replace("\r", "")
    entries = list(re.finditer(r"(?m)^\[R3\] enter PID=(\d+) name='/usr/local/t033smp'(?:\s|$)", text))
    creations = list(re.finditer(r"(?m)^PROC: create PID=(\d+) name='/usr/local/t033smp'[^\n]*\bcr3=0x([0-9a-fA-F]+)(?:\s|$)", text))
    if len(entries) != 1 or len(creations) != 1 or entries[0].group(1) != creations[0].group(1):
        raise ValueError("PID o CR3 del líder ambiguos")
    return int(creations[0].group(2), 16)


def capture_phase(r, cr3, addresses):
    cache = {}
    def read64(addr):
        if addr not in cache:
            cache[addr] = read_physical(r, addr, "gx")
        return cache[addr]
    captured = {}
    for name in ADDRESSES:
        record = walk_pte(cr3, addresses[name], read64)
        record["byte"] = read_physical(r, record["fisica"], "bx") if record["fisica"] is not None else None
        captured[name] = record
    return captured


def report_capture(phase, cr3, addresses, capture):
    for name in ADDRESSES:
        datum = capture[name]
        physical = "ninguna" if datum["fisica"] is None else f"0x{datum['fisica']:x}"
        byte = "ninguno" if datum["byte"] is None else str(datum["byte"])
        print(f"[T033-MARCOS-QMP] fase={phase} cr3=0x{cr3:x} {name}=0x{addresses[name]:x} pte=0x{datum['pte']:016x} fisica={physical} byte={byte}", flush=True)


def try_frames(r, limit=40):
    start = r.get_log_len()
    t0 = time.monotonic()
    r.send_command("run /usr/local/t033smp frames")
    captures = {}
    initial_addresses = None
    cr3_initial = None
    error = None
    text = ""
    for phase in PHASES:
        while time.monotonic() - t0 < limit:
            with r.log_lock:
                text = r.log[start:]
            addresses = mark_phase(text, phase)
            if addresses is not None:
                break
            if r.proc is None or r.proc.poll() is not None:
                break
            time.sleep(0.02)
        else:
            addresses = None
        if addresses is None:
            error = f"marca ausente o ambigua: {phase}"
            break
        try:
            if any(mark_phase(text, next_item) is not None for next_item in PHASES[PHASES.index(phase)+1:]):
                raise ValueError("se perdió la ventana de la fase")
            cr3 = cr3_of_leader(text)
            if initial_addresses is None:
                initial_addresses, cr3_initial = addresses, cr3
            if addresses != initial_addresses or cr3 != cr3_initial:
                raise ValueError("cambió el CR3 o las direcciones entre fases")
            try:
                change_pause(r, True)
                capture = capture_phase(r, cr3, addresses)
            finally:
                # Incluso si la confirmación de STOP falla, no dejar una VM
                # posiblemente detenida a la espera del siguiente caso.
                change_pause(r, False)
            captures[phase] = capture
            report_capture(phase, cr3, addresses, capture)
        except (OSError, ValueError, KeyError) as e:
            error = f"{phase}: {e}"
            break
    if error:
        print(f"[FAIL] T-033 MARCOS inspección incompleta: {error}", flush=True)
    else:
        ok_physical, detail, reusos = evaluate_captures(captures)
        print(f"[{'PASS' if ok_physical else 'INCONCLUSA'}] T-033 MARCOS: {detail}; parejas={reusos}", flush=True)
    ok_probe = finished = False
    detail_probe = "sin salida"
    while time.monotonic() - t0 < limit:
        with r.log_lock:
            text = r.log[start:]
        ok_probe, finished, detail_probe = result_smp(text, "frames")
        if finished or r.proc is None or r.proc.poll() is not None:
            break
        time.sleep(0.05)
    if not finished:
        print(f"[FAIL] T-033 MARCOS: {detail_probe}; límite {limit} s", flush=True)
        try:
            r._stdin_write(b"\x1d")
            r.proc.stdin.flush()
        except Exception:
            pass
        return False, False
    pos = text.rfind("PROC: exit PID=")
    ready, _ = r.wait_for_pattern("root@portix:", start_idx=start + max(0, pos), timeout=8)
    physical_ok = not error and evaluate_captures(captures)[0]
    ok = ok_probe and ready and physical_ok
    print(f"[{'PASS' if ok else 'FAIL'}] T-033 MARCOS sonda+observación: {detail_probe}; {time.monotonic()-t0:.1f} s", flush=True)
    return ok, ready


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
    print(f"[{'PASS' if ok else 'FAIL'}] T-033 MARCOS arranque: {detail}", flush=True)
    if not ok:
        return [], False
    tam = BINARY.stat().st_size
    if not r.execute_and_verify("run curl -o /usr/local/t033smp http://10.0.2.2:8000/t033_smp",
                                f"guardado exitosamente en '/usr/local/t033smp' ({tam} bytes)",
                                "T-033 MARCOS: fixture Rust descargado", timeout=45):
        return [], False
    results = []
    for mode in ("control-protection-local", "protection-local"):
        ok, ready = base.try_it(r, mode, limit=25)
        results.append((mode, ok))
        if not ready:
            print("[INCOMPLETA] Consola ocupada; no se inspeccionan marcos", flush=True)
            return results, True
    ok, _ = try_frames(r)
    results.append(("frames", ok))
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
        print("[FAIL] Imagen, fixture o hashes inválidos", flush=True)
        return 1
    img_sha, bin_sha, source_sha = sha256(image), sha256(BINARY), sha256(SOURCE)
    if img_sha != args.sha256 or bin_sha != args.binary_sha:
        print(f"[FAIL] Hash distinto: imagen={img_sha} binario={bin_sha}", flush=True)
        return 1
    print(f"[INFO] Sólo diagnóstico BIOS; imagen SHA-256={img_sha}; ELF SHA-256={bin_sha}; fuente SHA-256={source_sha}", flush=True)
    r = None
    results = []
    downloaded = inspection = closing_ok = False
    try:
        r = PortixHeadlessRunner(str(image), verbose=True, silicon=True, keep=False)
        r.start_http_server(port=8000)
        r.start_qemu()
        results, downloaded = run_in_vm(r)
        if downloaded and r.proc is not None and r.proc.poll() is None:
            r.proc.terminate()
            try:
                r.proc.wait(timeout=8)
                inspection = base.verify_binary_in_stopped_disk(r, bin_sha)
            except Exception as e:
                print(f"[FAIL] Cierre/inspección del disco: {e}", flush=True)
    finally:
        if r is not None:
            r.close()
            closing_ok = not any(v is False for v in r.results.values())
    intact = sha256(image) == img_sha and sha256(BINARY) == bin_sha and sha256(SOURCE) == source_sha
    print(f"[{'PASS' if intact else 'FAIL'}] Imagen fuente, ELF y fuente Rust intactos", flush=True)
    approved = sum(ok for _, ok in results)
    failed = len(results) - approved
    skipped = 3 - len(results)
    valid = len(results) == 3 and failed == 0 and downloaded and inspection and intact and closing_ok
    print(f"T-033 MARCOS RESULTADO: casos={len(results)}/3; aprobados={approved}; fallidos={failed}; omitidos={skipped}; integridad_ext2={'PASS' if inspection else 'FAIL'}; no certifica b203", flush=True)
    return 0 if valid else 1


if __name__ == "__main__":
    raise SystemExit(main())
