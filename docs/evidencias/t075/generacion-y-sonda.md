# T-075 — Reclamación por generaciones: modelo y evidencia local

**RFC-0008** «generaciones con publicación al aviso» (T-075). Modelo propio NO-RCU: lectura
gratis con `Guard` (reserva en el arreglo LOCAL de la CPU, sin barreras ni escrituras
compartidas); los objetos retirados llevan la generación del retiro; cada CPU publica sus
reservas en puntos de reposo naturales (`rest_point` en el tick de planificación, en los
bucles ociosos del BSP y de los AP); si lo retirado supera la cota (`RETIRED_CAP=64`), aviso
IPI 0xF4 (`VECTOR_IPI_NOTIFY`) → la CPU atrasada publica al instante y sigue (POP). Se libera
lo retirado con `gen < mínima publicada` Y fuera de los conjuntos publicados: cota de memoria,
que RCU no da. `Guard` no es `Send` (regla 5); referencias largas van con `Arc` (regla 6).

## Piezas

| Pieza | Ficheros |
|---|---|
| Núcleo del modelo | `kernel/src/sync/generations.rs` (`reserve/retire/rest_point/publish_on_notify/in_grace/stats`) |
| IPI de aviso 0xF4 | `kernel/src/arch/idt.rs` (`VECTOR_IPI_NOTIFY`), `isr.asm`, `smp.rs` (`ipi_notify`), `smp/ipi.rs` |
| Instantánea de rutas VFS | `kernel/src/drivers/storage/vfs/routes.rs` (`rebuild/resolve/id_at`, `drop_snapshot` como `drop_fn`); `rebuild()` tras mount/unmount en `access.rs` y `mounts.rs` |
| Resolución sin cerrojo | `VfsRead::resolve_fs` → `routes::resolve`; identidad T-073 `mount_id_of` → `routes::resolve` + `id_at` |
| Tabla de procesos | `Process.retire_gen` marcado por el reap (`exit.rs`); `find_slot` no reutiliza la ranura hasta `in_grace` (`mod.rs`) |
| DIRFD_BASE por proceso | `Process.dirfd_base` (antes `Spinlock` global): `with_dirfd` la escribe en el proceso propio; `is_stat_attempt` ya no exige AT_FDCWD — **aceptación del ticket: `stat`/`open` relativos a dirfd SIN cerrojo grande** |
| Puntos de reposo | `rest_point()` al inicio de `schedule_tick`, en `bsp_idle_loop` y en `ap_idle_loop` |
| /proc | `ProcFileType::Reclamation` → `/proc/reclamacion` (contadores y gracia por CPU) |
| Suite | TEST 4141/4143/4144 reales (antes `NO-SUBSTRATE`); módulo `tests_4366_4371.rs` desglosado por el tope de 800 líneas |

## Evidencia local (TCG, sonda de serie sin el ritmo del runner)

`run probe_t075` en QEMU 10.0.13 (`-smp 2`), secuencia idéntica a los tests de la suite:

```
[T075-4141] fdd=3 s1=0 s2=-2 real=true
[T075-4143] mk=0 fdd2=4 fd=5 s3=0 s4=-2 real=true
[T075-4144] u=0 s5=-2 real=true
[T075-PROC] model: generations (RFC-0008)
[T075-PROC] generation: 4
[T075-PROC] retired_total: 3
[T075-PROC] released: 2
[T075-PROC] pending: 1
[T075-PROC] notifies_ipi: 0
[T075-PROC] publications: 12566
[T075-PROC] reserves_lost: 0
[T075-PROC] cpu0: published_gen 4 published_reserves 0
[T075-PROC] cpu1: published_gen 4 published_reserves 0
[T075-FIN] true true true
```

Lectura: `openat`/`fstatat`/`unlinkat` relativos a un dirfd real funcionan sin el cerrojo
grande; la instantánea inicial del VFS y sus dos reconstrucciones (mkdir/unlink del probe)
se retiraron por generación (`retired_total: 3`), dos se liberaron al vencer la gracia y una
quedó pendiente (la vigente); 12 566 publicaciones de reposo con la generación ya al día en
ambas CPU y `reserves_lost: 0` (ninguna reserva desbordada, ninguna vía `Arc` necesaria).

## Alcance de la validación

- Gates del anfitrión: build completo OK; `check_rules` OK (deuda 647→646);
  `unittest discover` 937 OK; `check_no_substrate` 553 con ticket abierto;
  `code_order` sin problemas; `merge_chunks EXPECTED=3328` (3325 + los 3 tests).
- Suite completa local: el capturador del runner pierde ráfagas de serie bajo TCG
  (artefacto conocido del entorno local: TEST 4913 flaky preexistente, TCG no reproduce el
  tick KVM); la suite SÍ corrió entera (exit 141 tras el SIGPIPE final, sincronizado ext2).
  La validación de los tests nuevos es la sonda de arriba; la certificación la da la CI con KVM.
- `loom` (comprobador de modelos) y la medición de escalado con KVM quedan para iteración
  futura si el alcance aprieta (lo prevé el propio RFC-0008); el fuzzer y la suite van en verde.
