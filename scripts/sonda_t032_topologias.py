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
    from . import sonda_ata_b203 as sonda
    from .rutas_imagenes import crear_disco_patron, dentro_de_dist
else:
    import sonda_ata_b203 as sonda
    from rutas_imagenes import crear_disco_patron, dentro_de_dist

ROOT = Path(__file__).resolve().parents[1]
EVIDENCIA = ROOT / "docs/evidencias/b203"
AUX = ROOT / "build/dist/pruebas/t032-topologia-patron.img"
FIRMA = b"PORTIX-T032-TOPOLOGIA-SOLO-LECTURA"  # identifica el archivo base, no el modo del dispositivo
PATRON_ATA = re.compile(r"^ATA \[(pri/master|pri/slave |sec/master|sec/slave )\] (ATA\s+|ATAPI\s+)", re.M)

# El valor de index es la posición IDE estándar: pri master/slave, sec master/slave.
CASOS = {
    "solo-primario": (None, None, {"pri/master": "ATA"}),
    "pri-slave-ata": (1, "ata", {"pri/master": "ATA", "pri/slave": "ATA"}),
    "pri-slave-atapi": (1, "atapi", {"pri/master": "ATA", "pri/slave": "ATAPI"}),
    "sec-master-ata": (2, "ata", {"pri/master": "ATA", "sec/master": "ATA"}),
    "sec-slave-ata": (3, "ata", {"pri/master": "ATA", "sec/slave": "ATA"}),
    "sec-master-atapi": (2, "atapi", {"pri/master": "ATA", "sec/master": "ATAPI"}),
    "sec-slave-atapi": (3, "atapi", {"pri/master": "ATA", "sec/slave": "ATAPI"}),
}


def inventario(serie):
    """Devuelve inventario exacto; un slot duplicado es error, no se oculta."""
    unidades = {}
    for m in PATRON_ATA.finditer(serie.replace("\r", "")):
        slot, tipo = m.group(1).strip(), m.group(2).strip()
        if slot in unidades:
            raise ValueError(f"slot ATA repetido: {slot}")
        unidades[slot] = tipo
    return unidades


def argumentos(indice, tipo, auxiliar=AUX):
    if indice is None and tipo is None:
        return []
    if indice not in (1, 2, 3) or tipo not in ("ata", "atapi"):
        raise ValueError("topología IDE inválida")
    if tipo == "atapi":
        return ["-drive", f"if=ide,index={indice},media=cdrom"]
    # IDE-hd de QEMU rechaza un backend readonly. snapshot=on mantiene los
    # cambios del invitado en una superposición temporal; el SHA lo verifica.
    return ["-drive", f"file={Path(auxiliar).resolve()},format=raw,if=ide,index={indice},media=disk,snapshot=on"]


def ejecutar_caso(imagen, etiqueta, caso, plazo, traza=False):
    indice, tipo, esperado = CASOS[caso]
    extra = argumentos(indice, tipo)
    salida = EVIDENCIA / f"t032-topologia-{etiqueta}-{caso}.log"
    traza_path = EVIDENCIA / f"t032-topologia-{etiqueta}-{caso}-ide.log" if traza else None
    if salida.exists() or (traza_path and traza_path.exists()):
        raise FileExistsError("la salida ya existe; usar otra etiqueta")
    clase_original = sonda.PortixHeadlessRunner

    class RunnerConTopologia(clase_original):
        def start_qemu(self, qemu_args=()):
            return super().start_qemu([*qemu_args, *extra])

    try:
        sonda.PortixHeadlessRunner = RunnerConTopologia
        arranque, detalle, duracion = sonda.pasada(imagen, salida, plazo, traza_path)
    finally:
        sonda.PortixHeadlessRunner = clase_original
    try:
        observado = inventario(salida.read_text(encoding="utf8", errors="replace"))
        ok = arranque and observado == esperado
        motivo = detalle if observado == esperado else f"inventario {observado!r}, esperado {esperado!r}"
    except ValueError as exc:
        ok, motivo, observado = False, str(exc), None
    return ok, motivo, duracion, observado, esperado, salida


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    ap.add_argument("--etiqueta", required=True)
    ap.add_argument("--casos", default=",".join(CASOS), help="nombres separados por coma")
    ap.add_argument("--plazo", type=float, default=30)
    ap.add_argument("--traza", action="store_true")
    args = ap.parse_args()
    imagen = args.img.resolve()
    casos = args.casos.split(",")
    if (not dentro_de_dist(imagen) or not imagen.is_file()
            or not re.fullmatch(r"[0-9a-f]{64}", args.sha256)
            or not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,40}", args.etiqueta)
            or not 5 <= args.plazo <= 45
            or not casos or any(c not in CASOS for c in casos) or len(set(casos)) != len(casos)):
        ap.error("imagen, SHA, etiqueta, casos o plazo inválido")
    if sonda.sha256(imagen) != args.sha256:
        print("[FAIL] SHA de imagen incorrecto; no se inicia QEMU")
        return 1
    crear_disco_patron(AUX, 16, FIRMA)
    sha_aux = sonda.sha256(AUX)
    print(f"[INFO] imagen={imagen} SHA={args.sha256}; auxiliar con snapshot temporal SHA={sha_aux}", flush=True)
    resultados = []
    for caso in casos:
        try:
            ok, detalle, duracion, observado, esperado, salida = ejecutar_caso(
                imagen, args.etiqueta, caso, args.plazo, args.traza)
            resultados.append(ok)
            print(f"[{'PASS' if ok else 'FAIL'}] {caso} {duracion:.2f}s "
                  f"observado={observado} esperado={esperado}; {detalle}; {salida.name}", flush=True)
        except Exception as exc:
            resultados.append(False)
            print(f"[FAIL] {caso}: {type(exc).__name__}: {exc}", flush=True)
    integro = sonda.sha256(imagen) == args.sha256 and sonda.sha256(AUX) == sha_aux
    print(f"[{'PASS' if integro else 'FAIL'}] SHA imagen y auxiliar conservados", flush=True)
    print(f"T-032 TOPOLOGÍAS: {sum(resultados)}/{len(casos)}; no prueba hardware físico ni T-046.")
    return 0 if integro and all(resultados) else 1


if __name__ == "__main__":
    raise SystemExit(main())
