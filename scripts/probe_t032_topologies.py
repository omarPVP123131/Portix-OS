#!/usr/bin/env python3
"""Controles de inventario IDE para T-032; no certifican hardware físico.

Arranca siempre desde un master primario nuevo y comprobado. El disco de
patrón usa una superposición temporal de QEMU y se verifica su SHA; un esclavo
secundario permite examinar el canal sin master sin depender del stage2 T-046.
"""
import argparse
import hashlib
import re
from pathlib import Path

if __package__:
    from . import probe_ata_b203 as probe
    from .image_paths import create_disk_pattern, inside_dist
else:
    import probe_ata_b203 as probe
    from image_paths import create_disk_pattern, inside_dist

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/evidencias/b203"
AUX = ROOT / "build/dist/pruebas/t032-topologia-patron.img"
SIGNATURE = b"PORTIX-T032-TOPOLOGIA-SOLO-LECTURA"  # identifica el archivo base, no el modo del dispositivo
PATRON_ATA = re.compile(r"^ATA \[(pri/master|pri/slave |sec/master|sec/slave )\] (ATA\s+|ATAPI\s+)", re.M)

# El valor de index es la posición IDE estándar: pri master/slave, sec master/slave.
CASES = {
    "primary-only": (None, None, {"pri/master": "ATA"}),
    "pri-slave-ata": (1, "ata", {"pri/master": "ATA", "pri/slave": "ATA"}),
    "pri-slave-atapi": (1, "atapi", {"pri/master": "ATA", "pri/slave": "ATAPI"}),
    "sec-master-ata": (2, "ata", {"pri/master": "ATA", "sec/master": "ATA"}),
    "sec-slave-ata": (3, "ata", {"pri/master": "ATA", "sec/slave": "ATA"}),
    "sec-master-atapi": (2, "atapi", {"pri/master": "ATA", "sec/master": "ATAPI"}),
    "sec-slave-atapi": (3, "atapi", {"pri/master": "ATA", "sec/slave": "ATAPI"}),
}


def inventory(serial):
    """Devuelve inventario exacto; un slot duplicado es error, no se oculta."""
    units = {}
    for m in PATRON_ATA.finditer(serial.replace("\r", "")):
        slot, kind = m.group(1).strip(), m.group(2).strip()
        if slot in units:
            raise ValueError(f"slot ATA repetido: {slot}")
        units[slot] = kind
    return units


def arguments(index, kind, auxiliary=AUX):
    if index is None and kind is None:
        return []
    if index not in (1, 2, 3) or kind not in ("ata", "atapi"):
        raise ValueError("topología IDE inválida")
    if kind == "atapi":
        return ["-drive", f"if=ide,index={index},media=cdrom"]
    # IDE-hd de QEMU rechaza un backend readonly. snapshot=on mantiene los
    # cambios del invitado en una superposición temporal; el SHA lo verifica.
    return ["-drive", f"file={Path(auxiliary).resolve()},format=raw,if=ide,index={index},media=disk,snapshot=on"]


def run_case(image, label, case, deadline, trace=False):
    index, kind, expected = CASES[case]
    extra = arguments(index, kind)
    output = EVIDENCE / f"t032-topologia-{label}-{case}.log"
    trace_path = EVIDENCE / f"t032-topologia-{label}-{case}-ide.log" if trace else None
    if output.exists() or (trace_path and trace_path.exists()):
        raise FileExistsError("la salida ya existe; usar otra etiqueta")
    class_original = probe.PortixHeadlessRunner

    class RunnerWithTopology(class_original):
        def start_qemu(self, qemu_args=()):
            return super().start_qemu([*qemu_args, *extra])

    try:
        probe.PortixHeadlessRunner = RunnerWithTopology
        boot, detail, duration = probe.pass_no(image, output, deadline, trace_path)
    finally:
        probe.PortixHeadlessRunner = class_original
    try:
        observed = inventory(output.read_text(encoding="utf8", errors="replace"))
        ok = boot and observed == expected
        reason = detail if observed == expected else f"inventario {observed!r}, esperado {expected!r}"
    except ValueError as exc:
        ok, reason, observed = False, str(exc), None
    return ok, reason, duration, observed, expected, output


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    ap.add_argument("--label", required=True)
    ap.add_argument("--cases", default=",".join(CASES), help="nombres separados por coma")
    ap.add_argument("--timeout", type=float, default=30)
    ap.add_argument("--trace", action="store_true")
    args = ap.parse_args()
    image = args.img.resolve()
    cases = args.cases.split(",")
    if (not inside_dist(image) or not image.is_file()
            or not re.fullmatch(r"[0-9a-f]{64}", args.sha256)
            or not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,40}", args.label)
            or not 5 <= args.timeout <= 45
            or not cases or any(c not in CASES for c in cases) or len(set(cases)) != len(cases)):
        ap.error("imagen, SHA, etiqueta, casos o plazo inválido")
    if probe.sha256(image) != args.sha256:
        print("[FAIL] SHA de imagen incorrecto; no se inicia QEMU")
        return 1
    create_disk_pattern(AUX, 16, SIGNATURE)
    sha_aux = probe.sha256(AUX)
    print(f"[INFO] imagen={image} SHA={args.sha256}; auxiliar con snapshot temporal SHA={sha_aux}", flush=True)
    results = []
    for case in cases:
        try:
            ok, detail, duration, observed, expected, output = run_case(
                image, args.label, case, args.timeout, args.trace)
            results.append(ok)
            print(f"[{'PASS' if ok else 'FAIL'}] {case} {duration:.2f}s "
                  f"observado={observed} esperado={expected}; {detail}; {output.name}", flush=True)
        except Exception as exc:
            results.append(False)
            print(f"[FAIL] {case}: {type(exc).__name__}: {exc}", flush=True)
    intact = probe.sha256(image) == args.sha256 and probe.sha256(AUX) == sha_aux
    print(f"[{'PASS' if intact else 'FAIL'}] SHA imagen y auxiliar conservados", flush=True)
    print(f"T-032 TOPOLOGÍAS: {sum(results)}/{len(cases)}; no prueba hardware físico ni T-046.")
    return 0 if intact and all(results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
