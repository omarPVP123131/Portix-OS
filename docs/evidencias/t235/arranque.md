# T-235 · Arranque de las cuatro imágenes

Local, en TCG, 2026-11-28, con las imágenes de la 2.2.0-alpha.9 (FAT de la ISO de 59 768 832 bytes):

```
python3 scripts/ci_arranque.py --plazo 600
```

| Caso | Resultado | Tiempo | Detalle |
|---|---|---|---|
| img-bios | ✅ | 2 s | raíz ext2 montada y PID 1 registrado |
| img-uefi | ✅ | 8 s | raíz ext2 montada y PID 1 registrado |
| iso-bios | ✅ | 4 s | raíz ext2 montada y PID 1 registrado |
| iso-uefi | ✅ | 4 s | raíz ext2 montada y PID 1 registrado |

Código de salida 0. En `iso-uefi` la raíz es la `ROOTFS.PXR` de dentro de la FAT nueva (`build/logs/arranque-iso-uefi.log`):

```
EFI:rootfs_phys=0000000006000000
[RAMDISK] modulo de raiz del cargador en 0x0000000006000000 (53420032 bytes)
[RAMDISK] PXRDISK1 valido: 2048 MiB logicos, 13028 bloques presentes (50 MiB en RAM)
[EXT2] montado en / (raiz): ramdisk de la ISO device=2
PROC: create PID=1 name='init' entry=0x0000000020000068 cr3=0x0000000004CBA000
```
