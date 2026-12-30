# T-275 — Causa raíz: `laps_idle=0` en la lectura E3c tras `parallel`

## Síntoma

En CI (`ecff0d9`, 2026-12-20, run 50599613325, trozo ecosistema: 2771/2772) la
comprobación «T-025 E3c: el AP 1 arranco >= 1 proceso y volvio a su bucle
ocioso >= 1 vez» falló con `started=1 laps_idle=0` (entonces
«arrancados/vueltas_ocioso»). Los otros ocho trozos, en verde. El commit de
esa run solo partía `fs/ext2.rs` en módulos, sin tocar `arch/` ni el
planificador: el fallo ya era latente y solo apareció al cambiar los tiempos.

## Qué miden los contadores

- `processes_started` ([`arch/smp/idle.rs:116`](../../kernel/src/arch/smp/idle.rs)):
  solo se suma en el tick ocioso del AP cuando arranca un proceso **desde su
  bucle ocioso** (`pid == 0` → `pick_next_ready()`).
- `idle_iterations` ([`arch/smp/idle.rs:185`](../../kernel/src/arch/smp/idle.rs)):
  solo se suma al entrar en `ap_go_idle()`.

Ambos son acumulativos desde el arranque y nunca se resetean, así que la
lectura tras `parallel` no depende de cuándo se activaran.

## Camino del hijo en el AP (código + traza SCHED)

Traza de una pasada local en verde (`repro/pasada-t1-1.log.gz`, serie en
`build/headless_serial.log` de esa corrida):

```
SCHED[1]: PID 4 → 88            (el hijo k=1 llega a AP1 por conmutación directa)
[PARALLEL-CHILD] k=1 cpu=1 …
[R3] SYS_EXIT called
PROC: zombie PID=88 …
SCHED[0]: PID 4 → 85            (el BSP reclamó al padre)
… [PARALLEL] serie=… …
SCHED[1]: ocioso -> PID 4       (el AP volvió a ocioso y repickó)
[SMP] … core1: started=16 laps_idle=15
```

1. **Durante el cómputo**, cada tick de fin de rodaja en AP1 encuentra
   `next == cur` (nadie más listo para ese AP) y `schedule_tick` renueva la
   rodaja sin pasar por ocioso. Es el comportamiento normal: un hijo de CPU
   pura no deja la CPU ni un instante, así que `laps_idle` no se mueve
   durante la corrida. Nada que contar todavía.
2. **Al salir en AP1** (`SYS_EXIT`), la ruta de salida (`ret_addr == 0` en
   `process/scheduler.rs`) publica el zombie y despierta al padre
   (`process_exit`) **antes** del pick de salida de esa misma CPU. Si ese
   pick reclama al padre recién despertado (o a cualquier otro listo), AP1
   hace *exit switch* directo (`switch_to_process_asm`) **sin pasar por
   `ap_go_idle`**: no hay vuelta contada. Si el BSP reclama antes al padre,
   el pick del AP da `null` y entra en `ap_go_idle`: vuelta contada al
   instante (el caso de la traza de arriba).
3. La suite lee `smp` en cuanto ve `[PARALLEL] serie=` (del padre, ya en el
   BSP) y manda el comando. En esa foto, AP1 puede estar aún ejecutando al
   sucesor directo o en su ruta de salida: `laps_idle=0` es la foto honesta,
   no un incremento perdido.

Descartada la migración al BSP como causa: toda salida del AP sin sucesor
acaba en `ap_go_idle` (incluida `leave_cpu_for_affinity`), y migrado el hijo,
el tick ocioso del AP lo recogería igualmente al quedar libre. Y el «expropiado
por `schedule_tick`» solo explica el durante (punto 1), no el después: al
terminar el hijo, el AP vuelve a ocioso en cuanto no queda nada listo (o es
aparcado por `park_to_ap_idle` si el sucesor espera en `hlt`).

**Conclusión:** no hay bug de contador ni residencia permanente en este
fallo; hay una carrera entre la lectura única de la suite y la vuelta del AP
a ocioso tras la salida del último hijo.

## Arreglo (suite, sin tocar la semántica del contador)

El criterio del ticket autorizaba «esperar a que el contador cambie». La
comprobación E3c ahora sondea `smp` (cada ≤0,5 s, plazo 20 s) hasta ver
`laps_idle >= 1` en vez de leer una sola foto
(`scripts/headless/suite_packages.py`, bloque E3c de la sección T1).
`laps_idle` sigue contando solo entradas reales al bucle ocioso
(`ap_go_idle`): el defecto histórico que E3c vigila —AP residente para
siempre relevando procesos sin volver jamás a ocioso— se seguiría viendo
fallar tras el plazo.

## Validación

20 pasadas seguidas de la sección en verde (T-029 + T1 y T-001, mismo orden
de arranque que el trozo ecosistema), leyendo `started>=10 laps_idle>=9` ya
en la primera lectura en todas: bajo TCG el AP acumula vueltas del shell
aparcado antes de E3c, y el sondeo es para la foto de CI, donde `laps_idle`
era 0. Hubo 21 intentos: uno inválido por arranque en modo degradado (ver la
nota siguiente), que no contó. Detalle por pasada en
`repro/veinte-resumen.txt`. Los únicos FAIL ajenos en esas pasadas son los
artefactos conocidos de `--only` en el cierre (L2/L2b: la sección de Real
HTTP no escribió el índice de paquetes) y, ocasionalmente, el control
negativo de aceleración, ruidoso bajo TCG (1.32 frente al umbral 1.25 en una
pasada, con el paralelismo real también degradado a 1.26 en esa corrida).

En CI (run 52641454515, push `c5f8bc7` con `[full suite]`) el trozo
ecosystem pasó en verde con la comprobación ya sondeante. El trozo
languages falló 2 de 159 comprobaciones ajenas a este cambio (el método
tocado, el bloque E3c de la sección T1, solo corre en ecosystem) y la unión
certificadora no se emitió en esa run; queda para la siguiente completa.

## Notas de reproducción

- Las pasadas `repro/pasada-*.log` (1–5, `--only "Real HTTP"`) **no**
  ejecutan el bloque E3c: vive dentro de la sección «T1 y T-001»
  (`suite_packages.py:216` en el árbol previo), omitida en esas pasadas. La
  reproducción válida usa `--only "T-029,T1 y T-001"`.
- Un intento (`--only "T1 y T-001"` sin T-029) se colgó en el arranque:
  CPU0 girando en `acquire_vfs_read` con IF=0 tras los GRANT del netdrv
  relanzado, sin llegar a prompt. Evidencia en `repro/cuelgue-arranque-1.log.gz`;
  es un camino distinto del de este ticket y no se reprodujo en las pasadas
  de validación.
- El intento 10 del bucle de validación arrancó en **modo degradado**: no
  encontró la partición FAT de arranque por la vía ATA («ningun drive
  detectado») y montó como raíz un disco ajeno (`/dev/sdb1`, sin `/bin/init`),
  así que ningún proceso de usuario corrió jamás (`started=0`, 37 lecturas de
  `smp` sin movimiento). No es la carrera de T-275 (ahí `parallel` ni siquiera
  llegó a correr: `aceleracion=?`); se clasifica como pasada inválida.
  Evidencia en `repro/intento10-serial.log.gz`. Es el segundo cuelgue de
  arranque observado en local (familia de temporización al montar/enumerar
  dispositivos), ajeno a este ticket.
