#!/usr/bin/env python3
"""
Sonda T-009: el esquema A/B tiene que PERSISTIR en disco y hacer rollback real.

No vale que un comando imprima "Rollbacks: N": eso ya lo hacia el codigo
anterior y no probaba nada. Aqui se comprueba:

  1. Primer arranque: se crea el registro en el disco (origen "disco nuevo").
  2. Segundo arranque: el registro SE LEE del disco, no se recrea.
     -> si el contador de intentos vuelve a 1, el estado no persistio.
  3. Se corrompen las dos cabeceras a mano y se arranca: el kernel debe
     decir [AB-REGISTRO-CORRUPTO] y arrancar en A.
  4. Se fuerza el agotamiento de intentos: el kernel debe hacer [AB-ROLLBACK].

Uso:  python3 scripts/sonda_t009_ab.py
"""
import os, pathlib, re, shutil, subprocess, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
IMG = os.path.join(ROOT, "build", "dist", "portix.img")

def arrancar_y_leer(etiqueta, img=None, limpiar=False):
    """Arranca, pregunta `abstatus` y devuelve el texto.

    IMPORTANTE: el runner trabaja sobre una COPIA PRIVADA que borra al cerrar.
    Para probar que el estado A/B persiste entre arranques hay que conservarla
    (PORTIX_CONSERVAR_IMG) y reutilizarla en el siguiente arranque. Si no, se
    mide una persistencia que no puede existir.
    """
    import pathlib
    global IMG
    if img is not None:
        IMG = str(img)
    os.environ["PORTIX_CONSERVAR_IMG"] = str(pathlib.Path(IMG).with_name(
        pathlib.Path(IMG).stem + f"-persist-{etiqueta}.img"))
    r = PortixHeadlessRunner(IMG, conservar=True)
    r.start_dns6_server(); r.start_http_server(port=8000)
    r.start_qemu()
    ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=90)
    if not ok:
        r.close(); return etiqueta, None
    idx = r.get_log_len()
    r.send_command("abstatus")
    r.wait_for_pattern("root@portix:", start_idx=idx, timeout=60)
    with r.log_lock:
        texto = r.log[idx:]
    r.close()
    if limpiar:
        try:
            os.unlink(os.environ.get("PORTIX_CONSERVAR_IMG", ""))
        except OSError:
            pass
    limpio = re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]", "", texto)
    return etiqueta, limpio

def campo(texto, nombre):
    m = re.search(rf"\[A/B\] {nombre}:\s*(\S+)", texto or "")
    return m.group(1) if m else None

def limpiar_respaldos():
    for patron in ("*ablimpio*.img", "*-persist-*.img"):
        for viejo in pathlib.Path(IMG).parent.glob(patron):
            try: viejo.unlink()
            except OSError: pass


def preparar_limpia():
    """Copia limpia y borra el registro A/B para partir de disco nuevo."""
    for viejo in pathlib.Path(IMG).parent.glob("*ablimpio*.img"):
        viejo.unlink()
    limpia = pathlib.Path(IMG).with_name(pathlib.Path(IMG).stem + "-ablimpio.img")
    shutil.copyfile(IMG, limpia)
    cap = limpia.stat().st_size // 512
    with open(limpia, "r+b") as f:
        for off in (cap - 4, cap - 3, cap - 2):
            f.seek(off * 512); f.write(b"\x00" * 512)
        f.flush(); os.fsync(f.fileno())
    return limpia


def main():
    print("=" * 70)
    print("SONDA T-009 — esquema A/B persistente en disco")
    print("=" * 70)
    res = {}
    limpiar_respaldos()
    limpia = preparar_limpia()
    print(f"[prep] imagen limpia: {limpia.name} (registro A/B a cero)")

    _, t1 = arrancar_y_leer("1", limpia)  # se conserva: lo usa el arranque 2
    o1 = campo(t1, "origen del estado")
    print(f"\n[1] primer arranque -> origen: {o1}")
    print(f"    intentos: {campo(t1,'intentos de arranque')}  slot: {campo(t1,'slot activo')}")
    res["1_crea_registro"] = bool(t1 and "creado en este arranque" in t1.lower())

    img2 = pathlib.Path(limpia).with_name(pathlib.Path(limpia).stem + "-persist-1.img")
    print(f"    (reutilizando {img2.name} del arranque 1)")
    _, t2 = arrancar_y_leer("2", img2)
    o2 = campo(t2, "origen del estado")
    int2 = campo(t2, "intentos de arranque")
    print(f"\n[2] segundo arranque -> origen: {o2}")
    print(f"    intentos: {int2}  slot: {campo(t2,'slot activo')}")
    # "leido" sin tilde: el kernel escribe ASCII en serial.
    # OJO: el campo solo trae la PRIMERA palabra porque el texto real es
    # "leido del disco (CRC correcto)" y el regex corta en el espacio.
    # Se comprueba sobre el texto completo, no sobre el campo recortado.
    res["2_persiste"] = bool(t2 and "leido del disco" in t2.lower())
    print(f"    -> el registro {'SE LEYO del disco' if res['2_persiste'] else 'NO persistio'}")
    if res["2_persiste"] and int2:
        res["2_intentos_suben"] = int2.split("/")[0].strip() == "2"
        print(f"    -> contador de intentos {'subio a 2 (persistio)' if res.get('2_intentos_suben') else 'no subio'}")

    # 3. corromper las dos cabeceras — sobre una copia LIMPIA que tenga
    # registro valido (se usa la que dejo el arranque 2, que ya lo escribio).
    print("\n[3] corrompiendo las dos cabeceras del registro...")
    # Se parte de la imagen que uso el arranque 1 (registro VALIDO recien
    # escrito) y se corrompe ANTES de arrancar. Si se usa la que ya arranco
    # despues, el kernel la habra reescrito y la corrupcion desaparece.
    img1 = pathlib.Path(limpia).with_name(pathlib.Path(limpia).stem + "-persist-1.img")
    fuente = img1 if img1.exists() else limpia
    cap = fuente.stat().st_size // 512
    base = cap - 4
    with open(fuente, "r+b") as f:
        for off in (base, base + 1):
            f.seek(off * 512)
            f.write(b"XXXXXXXX" + b"\xAA" * 504)
        f.flush(); os.fsync(f.fileno())
    _, t3 = arrancar_y_leer("3", fuente, limpiar=True)
    o3 = campo(t3, "origen del estado")
    print(f"    origen tras corromper: {o3}  slot: {campo(t3,'slot activo')}")
    corr = "CORRUPTO" in (o3 or "")
    res["3_detecta_corrupcion"] = corr
    print(f"    -> corrupcion {'DETECTADA' if corr else 'NO detectada'}")

    # 4. agotar intentos SOBRE UNA COPIA FRESCA: si se usa una imagen que ya
    # arranco, el kernel reescribio el registro y lo que se escriba aqui no se
    # lee. Se copia limpia, se escribe el registro y se arranca esa.
    print("\n[4] forzando agotamiento de intentos (max=1)...")
    img4 = pathlib.Path(limpia).with_name(pathlib.Path(limpia).stem + "-persist-4.img")
    try: img4.unlink()
    except OSError: pass
    shutil.copyfile(limpia, img4)
    with open(img4, "r+b") as f:
        for off in (base, base + 1):
            f.seek(off * 512)
            cab = bytearray(512)
            cab[0:8] = b"PORTIXAB"
            cab[8:12] = (1).to_bytes(4, "little")
            cab[12:16] = (0).to_bytes(4, "little")   # slot A
            cab[16:20] = (1).to_bytes(4, "little")   # intentos = 1 (ya consumido)
            cab[20:24] = (1).to_bytes(4, "little")   # max = 1
            crc = 0xFFFF
            for b in cab[0:44]:
                crc ^= b
                for _ in range(8):
                    crc = (crc >> 1) ^ 0xA001 if crc & 1 else crc >> 1
            cab[44:46] = crc.to_bytes(2, "little")
            f.write(bytes(cab))
        f.flush(); os.fsync(f.fileno())
    _, t4 = arrancar_y_leer("4", img4, limpiar=True)
    print(f"    rollback en arranque: {'SI' if 'ESTE ARRANQUE ES UN ROLLBACK' in (t4 or '') else 'NO'}")
    print(f"    slot: {campo(t4,'slot activo')}  rollbacks: {campo(t4,'rollbacks automaticos')}")
    res["4_rollback"] = ("ESTE ARRANQUE ES UN ROLLBACK" in (t4 or "")) and campo(t4, "slot activo") == "B"
    res["4_slot_limpio"] = ("PANIC" not in (t4 or "") and "#GP" not in (t4 or ""))

    print("\n" + "=" * 70)
    print("RESULTADO")
    for k, v in res.items():
        print(f"  {'SI' if v else 'NO'}  {k}")
    total = all(res.values())
    print("=" * 70)
    print(f"T-009: {'CUMPLIDO' if total else 'NO CUMPLIDO'}")
    return 0 if total else 2

if __name__ == "__main__":
    sys.exit(main())
