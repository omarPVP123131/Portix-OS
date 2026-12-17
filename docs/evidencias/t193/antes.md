# T-193 · estado ANTES del cambio

Árbol de `454a54f` (registro de T-190; el código es el de `1f8a3be`), 2026-12-12.

## No había documento de almacenamiento

`docs/STORAGE.md` se archivó en T-150 porque describía FAT32 sobre ATA PIO como único
almacenamiento (ver [`historico/STORAGE.md`](../../historico/STORAGE.md)). El grupo
«Arquitectura» de `docs/docs.json` no lo tenía:

```
      {
        "group": "Arquitectura",
        "pages": [
          "ARCHITECTURE",
          "ESCRITORIO",
          "BOOT",
          "MEMORY",
          "GRAPHICS",
          "ABI_SYSCALLS"
        ]
      },
```

## Una cita `fichero:línea` rota pasaba sin aviso

Con el `STORAGE.md` nuevo y una cita estropeada a propósito (`fs/ext2.rs:9065`; el fichero tiene
2412 líneas), el comprobador de `454a54f` no dice nada. Ejecutado con
`python3 scripts/verificar_semantica.py` en un árbol limpio de `454a54f`:

```
[PASS] Documentos vigentes coherentes con el plan (tickets, RFC, estados y documentos citados)
rc=0
```

La prueba nueva, `test_cita_fichero_linea`, contra el comprobador de `454a54f`
(`python3 scripts/test_verificar_semantica.py VerificarSemantica.test_cita_fichero_linea`):

```
F
======================================================================
FAIL: test_cita_fichero_linea (__main__.VerificarSemantica.test_cita_fichero_linea)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/var/tmp/antes193/scripts/test_verificar_semantica.py", line 98, in test_cita_fichero_linea
    self.assertEqual(len(e), 1); self.assertIn("tiene 10 líneas", e[0])
    ~~~~~~~~~~~~~~~~^^^^^^^^^^^
AssertionError: 0 != 1

----------------------------------------------------------------------
Ran 1 test in 0.146s

FAILED (failures=1)
```

Resumen: TOTAL 1 | PASSED 0 | FAILED 1.

## Lo que encontró la lectura del código

- `kernel/src/fs/ext2.rs:8-16`: el comentario de cabecera decía «caché de bloques de escritura
  inmediata (write-through)» con «correspondencia directa». La caché es asociativa por conjuntos
  desde 2.1.1 (`fs/ext2.rs:182-203`) y la escritura es diferida desde 2.2.0 (`fs/ext2.rs:278-289`).
- `mount(2)` con tipo ext2, ext4 o vfat devuelve 0, ignora el dispositivo y las banderas y deja en la
  tabla una entrada sin sistema detrás (`kernel/src/syscall/mod.rs:17096-17104`,
  `kernel/src/drivers/storage/vfs.rs:317`, `kernel/src/drivers/storage/vfs.rs:801-805`).
- El controlador NVMe sabe leer y escribir (`kernel/src/drivers/storage/nvme.rs:633`,
  `kernel/src/drivers/storage/nvme.rs:658`) pero no implementa `BlockDevice` ni se registra:
  solo lo usan su telemetría y `/proc/nvme` (`kernel/src/drivers/storage/procfs.rs:584`).
