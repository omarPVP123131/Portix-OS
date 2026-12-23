# T-287 — Despertar de `pthread_join`: los 10 ms con KVM y su entrega directa

## Aceptación (TICKETS.md)

- Saber en qué se van los 10 ms (esperas por las que pasa el hilo: arranque, futex, join, ticks).
- `pthread_create`+`join` con KVM a ×3 o menos de Alpine en la línea base.
- Evidencia en `docs/evidencias/t287/`.

Resultado final: **join_p50 = 30,7 µs con KVM** (run 51228060090), frente a **29,6 µs de Alpine** → **×1,04**. Antes: 9990–9997 µs (×338).

## 1. El fenómeno y el desglose del hilo

Línea base pre-ICR_LOCK (run 50939394230, `notas/t273/anot_157296856965.json`): pthread 10,0 ms ×338 vs Alpine 29,6 µs; el resto de la línea base a ×2 o menos.

La sonda `--thread N` de `px-bench` (T-287) mide las cuatro esperas del hilo por separado, con `g_child_end_ns` como última instrucción de la función del hilo (separa glibc de kernel):

| fase (KVM, sin trazo, n=300) | antes | después |
|---|---|---|
| `create_p50` (pthread_create) | 5–11 µs | 3,6 µs |
| `child_p50` (hasta la última instrucción) | 13–17 µs | 5,8 µs |
| `child_end_p50` | 16–18 µs | 6,0 µs |
| `join_p50` (pthread_join) | **9990–9997 µs** | **30,7 µs** |
| `join_ticked` (joins rescatados por un tick) | 300/300 | **0/300** |

Todo el coste estaba en el **join**; crear y ejecutar el hilo eran µs-rápidos desde el principio.

## 2. Las esperas por las que pasa el join (el camino del despertar)

glibc hace `pthread_join` → `futex(&pd->tid, FUTEX_WAIT)` sobre la palabra `tid`; el hilo que muere pasa por `clear_tid_and_wake` (`kernel/src/syscall/exit.rs:62`), que escribe `*tid=0` y despierta el futex ([T-005]). La espera aparca con `schedule_from_syscall` (conmuta al hijo; `k_kloop=0` en todas las corridas) y al volver encuentra `*tid==0` → `EWOULDBLOCK` inmediato.

Telemetría del despertar añadida a `/proc/smp` (`futex_wakes:`) y leída por la sonda como deltas:

- `flipped`/`running`/`kernel_loop`/`exit_pick_null`: qué hace cada WAKE en `set_ready`.
- `pick_pid`/`skip_pid`/`skip_why`/`skip_n`: a quién toma y a quién salta el primer pick del exit (por qué).
- `flip_pid`/`parks`: pid del último volteo y parks con conmutación.
- `bell_try`/`bsp_only`/`bell_sent`/`f2_recv`/`f2_bsp`/`f2_r3`/`f2_idle`/`f2_tick`/`handoff`: la campana al BSP y las ramas de la IPI de replanificar.

Cadena de hipótesis refutadas (cada corrida de KVM refutó una):

1. **Esperador dentro del kernel** (`running`/`kernel_loop` ≈ n): refutado — `k_flips=300, k_running=0, k_kloop=0` (commits `e0f53ec`, `1f89460`): el padre siempre quedó `Ready`.
2. **Primer pick vacío** (`exit_pick_null` ≈ n): refutado — `k_exit_null=0`.
3. **El pick del exit corre en un AP y el padre es de consola** (`skip_why=7`): cierto pero insuficiente (commit `4aafbe1`): en la carga n=300 el WAKE sale del **BSP** (`k_bell=0` con `k_solo=300`, commit `0cf24af`).
4. **Causa raíz** (commit `f284f79`): el hijo muere en el BSP; su pick de salida encuentra al padre `Ready` pero **`pid 2` (un durmiente periódico de ranura baja, Ready en cada tick) le gana por el orden de ranura**. El pick toma a `pid 2` (`k_pick_pid=2` con `k_flip_pid=1928`), que consume **su rodaja completa (TIME_SLICE=10 ticks × 1 ms = 10 ms)** antes de que el siguiente tick rote hacia el padre: `join_p50 = 9990 µs`, 300/300 rescatados por tick.

Muestras de la serie (run 51198204839, carga trazada `thread_trace`): ping-pong limpio `SCHED[1]: PID 2 → 3` en el AP (sitio `scheduler.rs:301`), sin `exit switch to PID` — la traza mueve el fenómeno (con traza el exit pick sí toma al despertado: `join_p50=29–48 µs`), por lo que el diagnóstico se hizo con los contadores `/proc/smp` sin trazo.

## 3. El arreglo: entrega directa en el pick de salida

Commits `f284f79` + `39bf35c` (reestructurado para la regla T-033/T-289):

- El pick de salida (`process_exit_trampoline`, `kernel/src/process/scheduler.rs`) deja en `PICK_PREFER_PID` el pid del último volteo (`LAST_FLIP_PID`, el jointo que acaba de despertar).
- `pick_next_ready` (`kernel/src/process/scheduler/pick.rs`) **empieza su barrido en la ranura del preferido**: la misma condición de elegibilidad del bucle decide (sin duplicar la exclusión del retiro, regla T-033: `!(*ptr).retire_claiming` sigue apareciendo exactamente 2 veces); si el preferido no pasa, el barrido sigue por el resto de ranuras. Un consumo por pick (swap a 0) y contador `handoff`.

Soporte del camino del despertar (quedó en el árbol, útil para la clase completa de despertares entre CPUs):

- `only_bsp_can_run` (`scheduler/affinity.rs`): negación exacta de la regla del AP; identifica procesos que sólo el BSP puede tomar.
- Campana al BSP: `set_ready` (desde un AP) envía la IPI de replanificar (0xF2) al BSP cuando el volteado es sólo-del-BSP.
- `ipi_reschedule_rust` (`arch/smp/ipi.rs`) ya no ignora al destino ocioso u ocupado: con el BSP ocioso (`BSP_IDLE`) elige ya un Ready; con frame de Ring 3 agota la rodaja y llama `schedule_tick` en la misma interrupción; a medio syscall agota rodilla y marca `replanificar` para ceder en el retorno.

## 4. Verificación

| entorno | join_p50 | notas |
|---|---|---|
| KVM (CI, run 51228060090) | **30,7 µs** | `k_handoff=300/300`, `join_ticked=0/300`, ×1,04 de Alpine |
| KVM, carga trazada n=12 | 30,4 µs | `k_handoff=12/12` |
| TCG local (n=300) | 231–280 µs | sin regresión; `k_handoff=299` |
| Anfitrión (Linux, n=300) | 22 µs | sin cambios |

Suite rápida (imagen, ring3, ISO, check_repo): **success** en el run 51228060090; suite completa (7 trozos + fuzzer) y certificación **3305/3305/0** en el run 51229694964 del marcador `[full suite]` (commit `a13730a`), con pre-release publicada.

## 5. Trazabilidad de corridas

| commit | run | resultado clave |
|---|---|---|
| `e0f53ec` | 51201611839 | `k_flips=300` refuta Running-waiter |
| `1f89460` | 51203562253 | contadores al frente de la línea |
| `4aafbe1` | 51208353580 | `skip_pid=1928 skip_why=7`: regla del AP |
| `dda1e04` | 51211910356 | campana v1: BSP ocupado, no ocioso |
| `de5c1e0` | 51214202790 | flag de retorno: el BSP está en Ring 3 |
| `812dfc8` | 51218311036 | expropiación Ring 3: sigue en tick |
| `0cf24af` | 51221197188 | `k_solo=300, k_bell=0`: el WAKE sale del BSP |
| `f284f79` | 51223290314 | **join_p50=30,7 µs, handoff=300** (check_repo falló por deuda/estilo) |
| `39bf35c` | 51228060090 | **success completo + métricas finales** |
