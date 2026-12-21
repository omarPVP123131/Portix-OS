#!/usr/bin/env python3
"""Observa el límite BIOS de stage2 con el disco en IDE secundario (T-046).

El control usa el mismo disco en primario y exige ATA primario + ext2 + PID 1.
La variante secundaria espera, pausa QEMU y comprueba el PC, el puerto, el
estado y los bytes del bucle real de stage2 v52. PASS en la variante negativa
significa que el defecto se observó, NO que haya arrancado. No explica T-032.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import time
from unittest.mock import patch

if __package__:
    from . import headless_runner as hr
    from .probe_ata_b203 import classify_boot, sha256
    from .probe_t032_gdb_injection import check_image, qmp
else:
    import headless_runner as hr
    from probe_ata_b203 import classify_boot, sha256
    from probe_t032_gdb_injection import check_image, qmp

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/evidencias/t046"
LOOP = 0x8540
BYTES_LOOP = bytes.fromhex("eca84074fb")
STAGE2_SHA256 = "0c96c670c34060684fe953a3dea19ea3a77d81b5cebbefa057351d73df590433"
STAGE2_BYTES = 64 * 512


def check_stage2(image):
    with image.open("rb") as f:
        f.seek(512)
        content = f.read(STAGE2_BYTES)
    if len(content) != STAGE2_BYTES or hashlib.sha256(content).hexdigest() != STAGE2_SHA256:
        raise ValueError("la imagen no contiene el stage2 v52 exacto")


def change_slot(command):
    """Cambia sólo el disco IDE de arranque; no toca los discos de silicio."""
    cmd = list(command)
    searched = ",format=raw,if=ide,index=0,media=disk"
    candidates = [i for i, arg in enumerate(cmd) if searched in arg]
    if not cmd or Path(cmd[0]).name != "qemu-system-x86_64" or len(candidates) != 1:
        raise ValueError("comando QEMU sin un único disco IDE primario reconocible")
    i = candidates[0]
    cmd[i] = cmd[i].replace("if=ide,index=0,media=disk", "if=ide,index=2,media=disk")
    return cmd


def extract_records(text):
    def search(patron):
        m = re.search(patron, text, re.MULTILINE)
        if not m:
            raise ValueError(f"no se encontró {patron} en registros QEMU")
        return int(m.group(1), 16)
    return {"eax": search(r"\bEAX=([0-9a-fA-F]+)"),
            "edx": search(r"\bEDX=([0-9a-fA-F]+)"),
            "eip": search(r"\bEIP=([0-9a-fA-F]+)"),
            "cs": search(r"^CS\s*=([0-9a-fA-F]+)"),
            "cr0": search(r"\bCR0=([0-9a-fA-F]+)")}


def extract_bytes(text):
    return bytes(int(v, 16) for v in re.findall(r"\b0x([0-9a-fA-F]{2})\b", text))


def check_loop(reg, memory, image, serial_text, devices):
    """Acepta sólo una parada dentro del mismo bucle 32-bit probado en v52."""
    if not (reg["eip"] in (LOOP, LOOP + 1, LOOP + 3) and
            reg["edx"] & 0xffff == 0x1f7 and reg["eax"] & 0xff == 0 and
            reg["cs"] == 0x18 and reg["cr0"] & 1):
        return False, f"registros no corresponden al bucle esperado: {reg}"
    with image.open("rb") as f:
        f.seek(512 + LOOP - 0x8000)
        in_image = f.read(len(BYTES_LOOP))
    if memory != BYTES_LOOP or in_image != BYTES_LOOP:
        return False, "el bucle en RAM y en stage2 de la imagen no coincide"
    if "ide1-hd0" not in devices or "ide0-hd0" in devices:
        return False, f"topología IDE no es la esperada: {devices}"
    if serial_text.strip():
        return False, "la serie no está vacía; no se afirma que el núcleo no haya arrancado"
    return True, "bucle de stage2 en 0x1f7 con AL=0 y disco de arranque en secundario"


def run(image, expected, mode, label, wait=12, deadline=30):
    if mode not in ("control", "secondary") or not re.fullmatch(r"[a-z0-9-]{1,40}", label):
        raise ValueError("modo o etiqueta inválidos")
    if not (5 <= wait <= 30 and 10 <= deadline <= 45):
        raise ValueError("plazo o espera fuera de rango")
    image = image.resolve(); check_image(image, expected); check_stage2(image)
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    prefix = EVIDENCE / f"{label}-{mode}"
    serial = prefix.with_name(prefix.name + "-serial.log")
    record = prefix.with_name(prefix.name + "-resultado.json")
    if serial.exists() or record.exists():
        raise FileExistsError("la etiqueta ya tiene evidencia; no se sobrescribe")
    data = {"modo": mode, "imagen": str(image), "sha256_imagen": expected,
             "sha256_stage2_v52": STAGE2_SHA256,
             "resultado_experimento": "FAIL", "resultado_arranque": "desconocido"}
    r = None; serial_text = ""; ok = False; detail = "no ejecutado"
    try:
        r = hr.PortixHeadlessRunner(str(image), verbose=False, silicon=True, keep=False)
        if mode == "secondary":
            original = hr.subprocess.Popen
            def launch(cmd, *a, **kw):
                return original(change_slot(cmd), *a, **kw)
            with patch.object(hr.subprocess, "Popen", side_effect=launch):
                r.start_qemu()
        else:
            r.start_qemu()
        data["qemu"] = r.proc.args
        if mode == "control":
            end = time.monotonic() + deadline
            while time.monotonic() < end:
                with r.log_lock: serial_text = r.log
                ok_boot, concluded, _ = classify_boot(serial_text)
                if concluded or r.proc.poll() is not None: break
                time.sleep(0.05)
            ok, _, detail = classify_boot(serial_text)
            data["resultado_arranque"] = "PASS" if ok else "FAIL"
        else:
            time.sleep(wait)
            if r.proc.poll() is not None:
                raise RuntimeError("QEMU terminó antes de la pausa")
            qmp(r, "stop")
            if qmp(r, "query-status").get("status") != "paused":
                raise RuntimeError("QEMU no quedó pausado")
            text = qmp(r, "human-monitor-command", {"command-line": "info registers"})
            memory = qmp(r, "human-monitor-command", {"command-line": f"xp/{len(BYTES_LOOP)}bx 0x{LOOP:x}"})
            blocks = qmp(r, "query-block")
            devices = [b["device"] for b in blocks]
            with r.log_lock: serial_text = r.log
            regs = extract_records(text); ram = extract_bytes(memory)
            data.update({"espera_s": wait, "registros_crudos": text,
                          "memoria_cruda": memory, "dispositivos": devices,
                          "registros": {k: f"0x{v:x}" for k, v in regs.items()},
                          "bytes_bucle": ram.hex()})
            ok, detail = check_loop(regs, ram, image, serial_text, devices)
            data["resultado_arranque"] = "NO_LLEGO_AL_KERNEL_AL_MUESTREO" if ok else "NO_CONCLUYENTE"
    except Exception as e:
        ok = False; detail = f"{type(e).__name__}: {e}"
    finally:
        if r is not None:
            try: r.close()
            except Exception as e: ok = False; detail += f"; error al cerrar: {e}"
            with r.log_lock: serial_text = r.log
            if any(v is False for v in r.results.values()):
                ok = False; detail += "; error al cerrar recursos propios"
        try:
            final_sha = sha256(image); data["sha256_imagen_al_final"] = final_sha
            if final_sha != expected: ok = False; detail += "; imagen de entrada cambió"
        except OSError as e:
            ok = False; detail += f"; no se pudo verificar la imagen: {e}"
        data["resultado_experimento"] = "PASS" if ok else "FAIL"
        data["detalle"] = detail
        with serial.open("x", encoding="utf8") as f: f.write(serial_text)
        with record.open("x", encoding="utf8") as f:
            json.dump(data, f, ensure_ascii=False, indent=2); f.write("\n")
    return ok, data


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    ap.add_argument("--mode", choices=("control", "secondary"), required=True)
    ap.add_argument("--label", required=True)
    ap.add_argument("--wait", type=float, default=12)
    ap.add_argument("--timeout", type=float, default=30)
    args = ap.parse_args()
    try: ok, data = run(args.img, args.sha256, args.mode, args.label, args.wait, args.timeout)
    except Exception as e: print(f"[FAIL] {type(e).__name__}: {e}"); return 1
    print(json.dumps(data, ensure_ascii=False, indent=2))
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
