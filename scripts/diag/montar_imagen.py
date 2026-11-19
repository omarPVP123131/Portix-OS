#!/usr/bin/env python3
"""Arma la imagen de pruebas de Portix (disco de 2 GiB con arranque + kernel).

Toma el MBR, la partición de arranque (FAT32 con kernel.bin) y la raíz ext2 de
la última compilación completa, y escribe el `kernel.bin` actual en LBA 68
(ranura de 6,696 sectores) tal como hace el instalador.

Uso:
    python3 scripts/diag/montar_imagen.py [/ruta/salida.img]

Notas:
- La imagen resultante es un artefacto REGENERABLE: va a /tmp o se borra al
  terminar. No se versiona ni se guarda en el workspace (ver
  docs/HITO2_FASE_C_PLAN_ESTRICTO.md).
- Verifica que el kernel cabe en la ranura y que los 1,024 B siguientes están a
  cero, igual que la instalación real.
"""
import os
import struct
import sys

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BUILD = os.path.join(RAIZ, "build")
BASE = os.path.join(BUILD, "dist", ".trabajo", "portix-base.img")
BOOT_PART = os.path.join(BUILD, "dist", ".trabajo", "portix-boot-part.img")
EXT2 = os.path.join(BUILD, "dist", ".trabajo", "portix-ext2-part.img")  # partición ext2 ya formateada
KERNEL = os.path.join(BUILD, "kernel.bin")

LBA_KERNEL = 68
RANURA_SECTORES = 6696
PART_BOOT_LBA = 8192
TAM_PART_BOOT = 67584
# Alineaciones del build (create_raw): kernel_end a 1 MB, luego boot, luego ext2.
KERNEL_MARGIN = 64


def _leer_mbr(ruta):
    with open(ruta, "rb") as f:
        return f.read(512)


def main():
    salida = sys.argv[1] if len(sys.argv) > 1 else "/tmp/portix_test.img"
    faltan = [p for p in (BASE, BOOT_PART, EXT2, KERNEL) if not os.path.exists(p)]
    if faltan:
        raise SystemExit("faltan artefactos de la compilación completa: " + ", ".join(faltan))

    kernel = open(KERNEL, "rb").read()
    if len(kernel) > RANURA_SECTORES * 512:
        raise SystemExit(f"el kernel ({len(kernel)} B) no cabe en la ranura "
                         f"({RANURA_SECTORES * 512} B)")

    ks = RANURA_SECTORES
    # Misma geometría que create_raw(): kernel alineado a 1 MB y luego las partes.
    kernel_end_lba = (LBA_KERNEL + ks + KERNEL_MARGIN + 2047) // 2048 * 2048
    ext2_lba = (kernel_end_lba + TAM_PART_BOOT + 2047) // 2048 * 2048
    tam_ext2 = os.path.getsize(EXT2)
    tam_total = max(ext2_lba * 512 + tam_ext2 + 64 * 1048576, 2048 * 1048576)

    with open(salida, "wb") as out:
        out.truncate(tam_total)
        # MBR tal cual lo dejó el build (tabla de particiones incluida).
        out.seek(0)
        out.write(_leer_mbr(BASE))
        # Partición de arranque: FAT32 con boot.bin, stage2.bin y kernel.bin.
        out.seek(PART_BOOT_LBA * 512)
        with open(BOOT_PART, "rb") as f:
            while True:
                trozo = f.read(8 * 1048576)
                if not trozo:
                    break
                out.write(trozo)
        # Kernel nuevo en su ranura, con el resto a cero.
        out.seek(LBA_KERNEL * 512)
        out.write(kernel)
        out.write(b"\0" * (RANURA_SECTORES * 512 - len(kernel)))
        # Raíz ext2.
        out.seek(ext2_lba * 512)
        with open(EXT2, "rb") as f:
            while True:
                trozo = f.read(8 * 1048576)
                if not trozo:
                    break
                out.write(trozo)

    # Verificación: kernel escrito y los 1,024 B siguientes a cero.
    with open(salida, "rb") as f:
        f.seek(LBA_KERNEL * 512)
        assert f.read(len(kernel)) == kernel, "el kernel no se escribió igual"
        f.seek((LBA_KERNEL + RANURA_SECTORES) * 512)
        assert f.read(1024) == b"\0" * 1024, "los 1,024 B siguientes no están a cero"
    print(f"imagen lista: {salida} ({tam_total // 1048576} MB), "
          f"kernel {len(kernel)} B en LBA {LBA_KERNEL}, "
          f"margen {RANURA_SECTORES * 512 - len(kernel)} B")


if __name__ == "__main__":
    main()
