# T-151 — Después

Inventario y decisiones en [`inventario.md`](inventario.md) (§4).

## La guardia

`python3 -m unittest -v scripts.test_modulos_vivos`:

```
test_2723_no_aprueba_si_dsp_falla ... ok
test_el_arranque_no_anuncia_lo_que_no_existe ... ok
test_las_pruebas_de_dsp_no_dicen_dma ... ok
test_cada_modulo_tiene_quien_lo_use ... ok
test_ninguna_cabecera_promete_la_pila_gpu_que_no_existe ... ok
Ran 5 tests in 2.346s
OK
```

## En la suite (local, `--solo test_posix,desktop`, sin KVM)

```
  Window Manager: Ext2 Filesystem Mount         [PASS]
  TEST 2692: /dev/dsp Opens Read-Write          [PASS]
  TEST 2693: /dev/dsp Accepts a 256-Byte Write (Discarded) [PASS]
  TEST 2723: /dev/dsp Write-Only Accepts 128 Bytes (Discarded) [PASS]
  TOTAL: 2457 | PASSED: 2455 | FAILED: 2
```

Los dos fallos son las comprobaciones del cierre «T-001: debugfs del anfitrion…» y «L2b: almacen
ext2…». Leen lo que escribe la sección «T1 y T-001», que `--solo` omite; no tienen que ver con este
cambio. La CI corre la suite completa.

Serie del arranque, con el HDA de QEMU y sin él:

```
[AUDIO] Detectado controlador Intel HDA PCI (0x8086:0x2668) MMIO=0xFEBF8000
[AUDIO] /dev/dsp registrado: acepta las muestras y las descarta (sin salida de sonido, T-184)
[AUDIO] Hardware PCI de sonido no presente
```

## Tamaño

`git diff --shortstat 102713e` (código, pruebas y documentos): 42 files changed, 428 insertions(+), 3624 deletions(-).

El núcleo compila sin avisos nuevos (los de `build.py` están todos en ficheros que T-151 no toca).

CI: **3126/3126/0** en la run 48598302053 (`1cc310f`).
