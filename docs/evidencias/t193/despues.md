# T-193 · estado DESPUÉS del cambio

Mismo árbol más el cambio de T-193, 2026-11-28.

Con la cita estropeada a propósito, el comprobador nuevo la señala:

```
[FAIL] docs/STORAGE.md:37: cita `fs/ext2.rs:9065` y `fs/ext2.rs` tiene 2412 líneas
[FAIL] 1 incoherencias entre los documentos vigentes y el plan
rc=1
```

Con el `STORAGE.md` tal como se entrega:

```
[PASS] Documentos vigentes coherentes con el plan (tickets, RFC, estados y documentos citados)
rc=0
```

`python3 scripts/test_verificar_semantica.py`:

```
Ran 12 tests in 2.158s

OK
```

Resumen: TOTAL 12 | PASSED 12 | FAILED 0.

CI: **3159/3159/0** en la run 49034534561 (`893520e`).

## El cambio

### `docs/STORAGE.md`

Escrito desde el código de `1f8a3be`, con `fichero:línea` en cada afirmación. Cubre el contrato
`SistemaDeFicheros`, el VFS y su volcado diferido, lo que se monta al arrancar, ext2 en `/`, FAT32 de
solo lectura en `/boot`, ramfs, devfs, procfs, los dispositivos (ATA con DMA y PIO, AHCI, ATAPI,
disco en RAM y NVMe), persistencia, A/B e instalador, y las llamadas. Cada cita se comprobó
leyendo las líneas. Vuelve al grupo «Arquitectura» de `docs/docs.json`, detrás de `MEMORY`.

### `scripts/verificar_semantica.py`

Regla 4 (decisión del usuario): en los documentos vigentes, una cita `ruta.ext:N` o
`ruta.ext:N-M` entre comillas invertidas tiene que nombrar un fichero que exista (desde la raíz,
desde `kernel/src/` o junto al documento) y unas líneas dentro de su longitud. Las 162 citas que
había en los documentos vigentes ya cumplían. No detecta una línea que se haya movido.

### `kernel/src/fs/ext2.rs`

Solo el comentario de cabecera (líneas 8-16, las mismas nueve): ahora dice que la caché es
asociativa y que la escritura es diferida. El código no cambia.

### Hallazgos

- `mount(2)` que devuelve 0 sin montar nada → T-090, adelantado de la etapa D a la 0 (decisión del
  usuario: montarlo de verdad).
- NVMe no se registra como disco → T-209 (P2).
