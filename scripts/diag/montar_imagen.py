#!/usr/bin/env python3
"""Copia la imagen recién compilada a /tmp y verifica la ranura del kernel.

`build/dist/portix.img` ya viene completa (MBR, FAT32 de arranque, raíz ext2 y
`kernel.bin` en LBA 68). Aquí sólo se copia fuera del workspace —las imágenes no
se versionan ni se guardan en el workspace— y se comprueba que el kernel escrito
coincide con `build/kernel.bin` y que la ranura queda a cero detrás.

La imagen va por defecto a /var/tmp: `/tmp` es tmpfs de ~1 GB en este entorno y
la imagen completa pasa de 2 GB.

Uso:
    python3 scripts/diag/montar_imagen.py [/ruta/salida.img]
"""
import os
import shutil
import struct
import sys

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
IMAGEN = os.path.join(RAIZ, "build", "dist", "portix.img")
KERNEL = os.path.join(RAIZ, "build", "kernel.bin")

LBA_KERNEL = 68
# La ranura va de LBA 68 a LBA 8191 (la partición 1 termina justo antes de la
# FAT32 de arranque, que empieza en 8192): 8124 sectores = 4,159,488 B. El
# `stage2.asm` no es el límite (carga por ATA PIO cuando el kernel pasa de 1152
# sectores), y stage2 sólo lleva el tamaño en `-DKERNEL_SECTORS`. Antes eran
# 6696 sectores (3,428,352 B) y el kernel del 2026-11-20 se quedó fuera por 240 B.
RANURA_SECTORES = 8124


def main():
    salida = sys.argv[1] if len(sys.argv) > 1 else "/var/tmp/portix_test.img"
    for p in (IMAGEN, KERNEL):
        if not os.path.exists(p):
            raise SystemExit(f"falta {p}: hay que ejecutar antes scripts/build.py")

    kernel = open(KERNEL, "rb").read()
    if len(kernel) > RANURA_SECTORES * 512:
        raise SystemExit(f"el kernel ({len(kernel)} B) no cabe en la ranura")

    shutil.copyfile(IMAGEN, salida)

    with open(salida, "r+b") as f:
        mbr = f.read(512)
        if struct.unpack("<H", mbr[510:512])[0] != 0xAA55:
            raise SystemExit("la imagen no tiene firma de MBR")
        for i in range(4):
            e = mbr[446 + i * 16:446 + (i + 1) * 16]
            if any(e):
                print(f"partición {i + 1}: tipo={e[4]:#x} "
                      f"lba={struct.unpack('<I', e[8:12])[0]} "
                      f"sectores={struct.unpack('<I', e[12:16])[0]}")
        f.seek(LBA_KERNEL * 512)
        escrito = f.read(len(kernel))
        if escrito != kernel:
            # La imagen se compiló con otro kernel: se reescribe la ranura.
            f.seek(LBA_KERNEL * 512)
            f.write(kernel)
            f.write(b"\0" * (RANURA_SECTORES * 512 - len(kernel)))
            print("kernel reescrito en la ranura")
        # Ahora la ranura termina justo en la partición 2, así que no hay cola
        # que comprobar: lo que importa es que el hueco detrás del kernel
        # (hasta LBA 8192) siga a cero, para detectar una ranura mal barrida.
        f.seek(LBA_KERNEL * 512 + len(kernel))
        resto = f.read(LBA_KERNEL * 512 + RANURA_SECTORES * 512 - (LBA_KERNEL * 512 + len(kernel)))
        if resto.strip(b"\0"):
            raise SystemExit("el hueco detrás del kernel en la ranura no está a cero")
        # La ranura no puede invadir la partición 2 (FAT32 de arranque).
        if LBA_KERNEL + RANURA_SECTORES > 8192:
            raise SystemExit("la ranura del kernel invade la partición 2 (LBA 8192)")

    print(f"imagen de pruebas lista: {salida} "
          f"({os.path.getsize(salida) // 1048576} MB), kernel {len(kernel)} B "
          f"en LBA {LBA_KERNEL}, margen {RANURA_SECTORES * 512 - len(kernel)} B")


if __name__ == "__main__":
    main()
