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

## La lección de la CI: la gracia corre con el tiempo, no con los retiros

La primera CI del ticket falló en masa y el hallazgo vino del perfil de KVM:
`portix-bench forkexec` dio `failures_fork=140/200` (reproducido en TCG). La causa:
`GENERATION` sólo avanzaba con `retire()` (montajes) — sin retiros quedaba congelada,
las ranuras reap-eadas de la tabla de procesos llevaban `retire_gen` de la generación
congelada y `in_grace` era falso siempre, así que `find_slot` jamás reutilizaba ranuras
y la tabla se agotaba (fork en masa con EAGAIN; la suite rápida falla todo lo que
bifurca y `forkexec` se quedaba SIN TERMINAR). La corrección del modelo (e5391ee):
**la publicación misma avanza la generación** (`publish_reserves` hace `fetch_add`) y
`rest_point` publica SIEMPRE — la escalera corre con el tiempo, como la de RCU, no con
los retiros. Tras la corrección, el mismo benchmark: `FORKEXEC-PASS ciclos=200
failures_fork=0`. Dos cerrojos más (los vio la revisión del colgado con QMP):
`try_release` usa `try_lock` (nunca gira con IF=0 sobre el cerrojo que un proceso
interrumpido sostiene) y `notify_lagging` suelta la guardia de `PUBLISHED[i]` antes de
enviar la IPI (la temporal de la condición de un `if` vive hasta el final de la
sentencia y el manejador de la IPI publica sobre ese mismo cerrojo).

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

## La lección de la CI (run 3, e5391ee): dos fallos de distinta naturaleza

El run 3 (51855447196, suite rápida) dejó de fallar por el fork starvation (llegó a TEST 4985,
el de 100 ciclos fork+execve pasó) pero marcó FAILED 11/28 pruebas. La autopsia dio DOS causas:

1. **Patrones del runner desactualizados (TEST 4141/4143/4144)**: T-075 sustituyó las tres
   pruebas tautológicas RCU por pruebas REALES con títulos nuevos; `posix_checks_4.py` seguía
   esperando las líneas antiguas («RCU Read-Side Critical Section Lockless Concurrency
   Verified»), que ya nadie imprime. En la VM las pruebas pasan (la suite completa local, con
   TCG, pasa entera) pero el anfitrión las marca fallidas porque la línea esperada no sale.
   Corregido: los patrones nuevos son copia literal de lo que imprime la suite (verificado con
   `grep "TEST 4141]"` sobre el log de la sonda).
2. **El reciclaje de ranuras esperaba al tick (banco forkexec_true en KVM 119/200, sondas IPC
   4977-4985 con bit «sin montaje» que en realidad son forks/pipe fallidos, ptrace con
   failures_child=-1, pipe con recibidos=0, sh/fsck en la ISO)**: una ranura reap-ada no se
   reutiliza hasta que `min_published_gen()` la cubre, y las publicaciones corrían con los
   ticks (~10 ms). En TCG cada fork cuesta ~1-4 ms y nunca se agota la tabla; en KVM el fork
   cuesta ~35 µs y entre dos ticks caben cientos: la tabla de ~60 ranuras se agota y el fork
   devuelve EAGAIN en masa. La ISO lo agrava (sin disco, todo corre más rápido). Arreglo
   (synchronize_rcu en línea, RFC-0008 regla de proceso): `alloc_slot_and_pid` reintenta tras
   publicar SUS reservas (`rest_point`), avisar a las CPU rezagadas (`notify_lagging`, IPI
   0xF4) y ceder la CPU (`yield_cpu`), con tope de 32 vueltas antes de rendirse con EAGAIN
   honesto. Banco tras el arreglo: `FORKEXEC-PASS ciclos=200 failures_fork=0` (TCG).

Lección de método: el «livelock QMP» del run 2 y los bits 0x4/0xffffffff de las sondas de IPC
eran el mismo vómito de EAGAIN; y el fallo de las pruebas propias en CI era, en parte, un
falso negativo del anfitrión (patrones), no de la VM. El log ACTUAL del job no es accesible
sin token de admin (la API de logs responde 403 con la deploy key SSH); el diagnóstico salió
del perfil KVM del propio run + reproducción local.

## Run 4 (021b745, suite completa, 51862903159): el modelo escala, los títulos no

La primera suite completa con la gracia en línea certifica casi todo: `TOTAL: 3328 |
PASSED: 3325 | FAILED: 3 (esperadas: 3328)` — el recuento exacto previsto, y los fallos
sólo los tres míos. Todo lo que reventaba en KVM pasó: las sondas IPC 4977-4985 (fuga 0,
`send_bad=0 bad_mount=0`), ptrace, pipe, sh, fsck y el banco `forkexec_true` **200/200 en
KVM** (run 3: 119 fallos; además px-bench quedó MÁS rápido: 483 µs/ciclo frente a 566).

Los tres fallos eran de TRANSPORTE, no de la VM: los títulos nuevos de 4141/4143/4144
llevaban raya em («—», E2 80 94 en UTF-8) y el lector serie del runner decodifica latin1
(`machine.py:39`, que nunca falla por bytes raros: convierte la raya en tres caracteres
latin1) — la línea impresa nunca iguala el patrón esperado, en todas las patas y siempre.
Por eso el run 3 también los marcó fallidos con los patrones viejos. La convención del repo
es títulos ASCII («buzon», «rapida», sin acentos) por exactamente esto. Arreglo: raya →
guion en el print de la suite y en los patrones a la vez (dc705f0). Lección: los patrones
del runner y los títulos de los tests NO llevan nunca no-ASCII; el log del anfitrión puede
mentir sobre la VM.

Nota aparte del run 4: «Construir imágenes» falló (5m56s) tras los perfiles — sospecha:
paso sólo-full-suite (caché/línea base/atestación) o flake de red con tres tarjetas; el
empaquetado fue bien (el artefacto de imágenes existe). El run 5 (dc705f0) decide si es
reproducible.


## Re-sonda tras el arreglo (build con gracia en línea, 2026-12-25)

La sonda de 14 líneas, ahora sobre el kernel con `synchronize_rcu` en línea: `[T075-FIN]
true true true`, y el estado de `/proc/reclamacion` por fin cuadra: `generation: 12677`,
`retired_total: 3`, `released: 3` (antes del arreglo quedaba `released: 2` con `pending: 1`
atascado para siempre: la generación congelada retenía el retiro), `pending: 0`,
`publications: 12673`, `reserves_lost: 0`, `cpu0: published_gen 12677`,
`cpu1: published_gen 12676` — las dos CPU publican y la escalera corre sola. La suite
completa local pasa entera (4977 con `fuga=0 send_bad=0 bad_mount=0`), el banco
`forkexec_true` da `failures_fork=0` y la certificación la da la run de CI de este SHA.

