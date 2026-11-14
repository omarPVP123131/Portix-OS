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
    from .sonda_ata_b203 import clasificar_arranque, sha256
    from .sonda_t032_inyeccion_gdb import comprobar_imagen, qmp
else:
    import headless_runner as hr
    from sonda_ata_b203 import clasificar_arranque, sha256
    from sonda_t032_inyeccion_gdb import comprobar_imagen, qmp

ROOT = Path(__file__).resolve().parents[1]
EVIDENCIA = ROOT / "docs/evidencias/t046"
BUCLE = 0x8540
BYTES_BUCLE = bytes.fromhex("eca84074fb")
STAGE2_SHA256 = "0c96c670c34060684fe953a3dea19ea3a77d81b5cebbefa057351d73df590433"
STAGE2_BYTES = 64 * 512


def comprobar_stage2(imagen):
    with imagen.open("rb") as f:
        f.seek(512)
        contenido = f.read(STAGE2_BYTES)
    if len(contenido) != STAGE2_BYTES or hashlib.sha256(contenido).hexdigest() != STAGE2_SHA256:
        raise ValueError("la imagen no contiene el stage2 v52 exacto")


def cambiar_slot(comando):
    """Cambia sólo el disco IDE de arranque; no toca los discos de silicio."""
    cmd = list(comando)
    buscado = ",format=raw,if=ide,index=0,media=disk"
    candidatos = [i for i, arg in enumerate(cmd) if buscado in arg]
    if not cmd or Path(cmd[0]).name != "qemu-system-x86_64" or len(candidatos) != 1:
        raise ValueError("comando QEMU sin un único disco IDE primario reconocible")
    i = candidatos[0]
    cmd[i] = cmd[i].replace("if=ide,index=0,media=disk", "if=ide,index=2,media=disk")
    return cmd


def extraer_registros(texto):
    def buscar(patron):
        m = re.search(patron, texto, re.MULTILINE)
        if not m:
            raise ValueError(f"no se encontró {patron} en registros QEMU")
        return int(m.group(1), 16)
    return {"eax": buscar(r"\bEAX=([0-9a-fA-F]+)"),
            "edx": buscar(r"\bEDX=([0-9a-fA-F]+)"),
            "eip": buscar(r"\bEIP=([0-9a-fA-F]+)"),
            "cs": buscar(r"^CS\s*=([0-9a-fA-F]+)"),
            "cr0": buscar(r"\bCR0=([0-9a-fA-F]+)")}


def extraer_bytes(texto):
    return bytes(int(v, 16) for v in re.findall(r"\b0x([0-9a-fA-F]{2})\b", texto))


def comprobar_bucle(reg, memoria, imagen, serie, dispositivos):
    """Acepta sólo una parada dentro del mismo bucle 32-bit probado en v52."""
    if not (reg["eip"] in (BUCLE, BUCLE + 1, BUCLE + 3) and
            reg["edx"] & 0xffff == 0x1f7 and reg["eax"] & 0xff == 0 and
            reg["cs"] == 0x18 and reg["cr0"] & 1):
        return False, f"registros no corresponden al bucle esperado: {reg}"
    with imagen.open("rb") as f:
        f.seek(512 + BUCLE - 0x8000)
        en_imagen = f.read(len(BYTES_BUCLE))
    if memoria != BYTES_BUCLE or en_imagen != BYTES_BUCLE:
        return False, "el bucle en RAM y en stage2 de la imagen no coincide"
    if "ide1-hd0" not in dispositivos or "ide0-hd0" in dispositivos:
        return False, f"topología IDE no es la esperada: {dispositivos}"
    if serie.strip():
        return False, "la serie no está vacía; no se afirma que el núcleo no haya arrancado"
    return True, "bucle de stage2 en 0x1f7 con AL=0 y disco de arranque en secundario"


def ejecutar(imagen, esperado, modo, etiqueta, espera=12, plazo=30):
    if modo not in ("control", "secundario") or not re.fullmatch(r"[a-z0-9-]{1,40}", etiqueta):
        raise ValueError("modo o etiqueta inválidos")
    if not (5 <= espera <= 30 and 10 <= plazo <= 45):
        raise ValueError("plazo o espera fuera de rango")
    imagen = imagen.resolve(); comprobar_imagen(imagen, esperado); comprobar_stage2(imagen)
    EVIDENCIA.mkdir(parents=True, exist_ok=True)
    prefijo = EVIDENCIA / f"{etiqueta}-{modo}"
    serial = prefijo.with_name(prefijo.name + "-serial.log")
    registro = prefijo.with_name(prefijo.name + "-resultado.json")
    if serial.exists() or registro.exists():
        raise FileExistsError("la etiqueta ya tiene evidencia; no se sobrescribe")
    datos = {"modo": modo, "imagen": str(imagen), "sha256_imagen": esperado,
             "sha256_stage2_v52": STAGE2_SHA256,
             "resultado_experimento": "FAIL", "resultado_arranque": "desconocido"}
    r = None; serie = ""; ok = False; detalle = "no ejecutado"
    try:
        r = hr.PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=False)
        if modo == "secundario":
            original = hr.subprocess.Popen
            def lanzar(cmd, *a, **kw):
                return original(cambiar_slot(cmd), *a, **kw)
            with patch.object(hr.subprocess, "Popen", side_effect=lanzar):
                r.start_qemu()
        else:
            r.start_qemu()
        datos["qemu"] = r.proc.args
        if modo == "control":
            fin = time.monotonic() + plazo
            while time.monotonic() < fin:
                with r.log_lock: serie = r.log
                ok_arranque, concluido, _ = clasificar_arranque(serie)
                if concluido or r.proc.poll() is not None: break
                time.sleep(0.05)
            ok, _, detalle = clasificar_arranque(serie)
            datos["resultado_arranque"] = "PASS" if ok else "FAIL"
        else:
            time.sleep(espera)
            if r.proc.poll() is not None:
                raise RuntimeError("QEMU terminó antes de la pausa")
            qmp(r, "stop")
            if qmp(r, "query-status").get("status") != "paused":
                raise RuntimeError("QEMU no quedó pausado")
            texto = qmp(r, "human-monitor-command", {"command-line": "info registers"})
            memoria = qmp(r, "human-monitor-command", {"command-line": f"xp/{len(BYTES_BUCLE)}bx 0x{BUCLE:x}"})
            bloques = qmp(r, "query-block")
            dispositivos = [b["device"] for b in bloques]
            with r.log_lock: serie = r.log
            regs = extraer_registros(texto); ram = extraer_bytes(memoria)
            datos.update({"espera_s": espera, "registros_crudos": texto,
                          "memoria_cruda": memoria, "dispositivos": dispositivos,
                          "registros": {k: f"0x{v:x}" for k, v in regs.items()},
                          "bytes_bucle": ram.hex()})
            ok, detalle = comprobar_bucle(regs, ram, imagen, serie, dispositivos)
            datos["resultado_arranque"] = "NO_LLEGO_AL_KERNEL_AL_MUESTREO" if ok else "NO_CONCLUYENTE"
    except Exception as e:
        ok = False; detalle = f"{type(e).__name__}: {e}"
    finally:
        if r is not None:
            try: r.close()
            except Exception as e: ok = False; detalle += f"; error al cerrar: {e}"
            with r.log_lock: serie = r.log
            if any(v is False for v in r.results.values()):
                ok = False; detalle += "; error al cerrar recursos propios"
        try:
            final_sha = sha256(imagen); datos["sha256_imagen_al_final"] = final_sha
            if final_sha != esperado: ok = False; detalle += "; imagen de entrada cambió"
        except OSError as e:
            ok = False; detalle += f"; no se pudo verificar la imagen: {e}"
        datos["resultado_experimento"] = "PASS" if ok else "FAIL"
        datos["detalle"] = detalle
        with serial.open("x", encoding="utf8") as f: f.write(serie)
        with registro.open("x", encoding="utf8") as f:
            json.dump(datos, f, ensure_ascii=False, indent=2); f.write("\n")
    return ok, datos


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    ap.add_argument("--modo", choices=("control", "secundario"), required=True)
    ap.add_argument("--etiqueta", required=True)
    ap.add_argument("--espera", type=float, default=12)
    ap.add_argument("--plazo", type=float, default=30)
    args = ap.parse_args()
    try: ok, datos = ejecutar(args.img, args.sha256, args.modo, args.etiqueta, args.espera, args.plazo)
    except Exception as e: print(f"[FAIL] {type(e).__name__}: {e}"); return 1
    print(json.dumps(datos, ensure_ascii=False, indent=2))
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
