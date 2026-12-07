# Defecto: deadlock del path de salida tras COW durante `exit` (bloquea Qt6/ninja)

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

**Fecha**: 2026-11-23 · **Bloqueante para**: MEDICION 3 (compilar_ecosistema.sh) del Hito 2
**Severidad**: alta — impide completar builds pesados (ninja/make con procesos grandes) dentro del invitado.
**Estado actual**: **CERRADO.** La familia completa (cuatro variantes) quedó corregida y verificada; ver la [ampliación v5](#ampliación-v5-2026-06-07--la-familia-completa-de-lost-wakeups) y el `CHANGELOG.md` («Familia de deadlocks de salida cerrada»). Portix 2.0.0 la incluye.
**Estado (v4, histórico)**: causa raíz encontrada y corregida (`af3364e`); verificación entonces en curso (sonda v11).

## Causa raíz (v4, 2026-11-24)

El hang es un **lost wakeup** (no un deadlock de spinlock: la CPU queda ociosa a ~10 %,
sin giro de cerrojos). El camino normal del `process_exit_trampoline` hace TRES cosas
al publicar el Zombie del hijo:

1. `(*pp).sig_pending |= 1 << 17` (SIGCHLD al padre),
2. `signals::note_sigchld()`,
3. `if padre == Blocked → Ready`.

Cuando `PROCESS_TABLE.try_lock()` falla (tabla ocupada por otra CPU), el camino
**diferido [T-049]** apunta el PID en `DESPERTAR_PENDIENTE` y el tick lo consume en
`consumir_despertar_pendiente()` — pero ese consumidor **sólo hacía `Blocked → Ready`,
sin generar SIGCHLD**. Un padre dormido en `rt_sigsuspend`/`poll` (`busybox sh`,
ninja — el propio comentario del trampolín explica que `sh` espera en `rt_sigsuspend`
a que corra su manejador de SIGCHLD) se despertaba **sin señal**, no encontraba nada
que lo sacara del `sigsuspend` y **volvía a dormirse para siempre**: el hijo queda
Zombie sin recoger, el padre Blocked, y toda la cadena de `wait` (sh → ninja → sh del
script) se congela con la CPU ociosa.

La v10 lo capturó con las migas de pan `[EXIT-FD]/[EXIT-TR]` (commit de migas): el
último evento antes del silencio fue literalmente

```
[EXIT-TR] bkl tomado
[T-049] tabla ocupada al publicar Zombie: despertar diferido al tick
[EXIT-TR] zombie publicado … bkl liberado … cr3 consola
```

— el exit del proceso 643 (gcc del link de ninja) tomó el camino diferido y **el
despertar se perdió**. Los exits anteriores (camino normal) eran correctos, lo que
explica por qué la mayoría de los procesos mueren bien y sólo uno dispara el hang.

**Fix (`af3364e`)**: `consumir_despertar_pendiente()` ahora genera SIGCHLD
(`sig_pending |= 1 << 17` + `note_sigchld()`) **sea cual sea el estado del padre**
(el bit es nivel y además cubre la carrera de consumir el despertar antes de que el
padre entre en `sigsuspend`) y despierta `Blocked → Ready` como antes. Además:
`DESPERTAR_PENDIENTE` crece de 8 a 32 ranuras y `apuntar_despertar` imprime
`[T-049] SIN RANURA…` si se llena (antes descartaba el pid en silencio = otro lost
wakeup posible).

**Defecto menor observado (no corregido aquí)**: los `write_str` del serial no están
serializados entre CPUs — la v10 muestra fragmentos de `SCHED[…]: PID …` intercalados
de dos CPUs escribiendo a la vez. Sólo corrompe trazas, no cuelga (la CPU queda
ociosa, no girando).

## Síntoma

`compilar_ecosistema.sh` completa la fase Qt6 (CMake+Ninja+AUTOMOC, 5 edges, link de
`portix-qt6-studio` con ld correcto) y se queda **colgado para siempre** justo después:
sin `[ECO-BUILD] compilado …`, sin volver a la consola (`[RUN] de vuelta` no aparece),
QEMU al ~10 % de CPU (invitado ocioso, kernel vivo: el spam de RA IPv6 continúa).

## Evidencia (serial, v7 — `docs/evidencias/ecosistema-gui-linux/serial_v7_qt6_hang_ninja.log`)

Final literal de la ejecución del link:

```
[R3] SYS_EXIT called
PROC: exit PID=660 name='/bin/sh' code=0 ...           ← hijos del link salen BIEN
\r[5/5] Linking CXX executable portix-qt6-studio[K     ← status final de ninja
[COW] #PF ... PID=639 '/usr/bin/ninja' ... resuelto    ← COW durante la SALIDA de ninja
[COW] #PF ... PID=639 '/usr/bin/ninja' ... resuelto
[R3] SYS_EXIT called                                   ← ninja llama a exit
                                                       ← ¡¡PROC: exit PID=639 NUNCA LLEGA!!
[IPV6] Router Advertisement ... (solo el temporizador sigue)
```

Todo proceso anterior imprime su pareja `[R3] SYS_EXIT called` → `PROC: exit PID=… code=…`.
El de ninja NO: **el kernel se bloquea dentro del path de exit** (entre la llamada
SYS_EXIT y el reapeo/`PROC: exit`). El padre (sh de `compilar_ecosistema.sh`, esperando
en wait4) cuelga a 0 % CPU para siempre.

## Análisis

- Los 2 fallos `[COW]` justo antes del `SYS_EXIT` son de **ninja en su propia salida**
  (RIP en ld-linux: limpieza de libc/atexit). Si `handle_cow_fault` deja el cerrojo de
  paginación tomado (o toma un cerrojo que el path de exit necesita) en esa situación
  concreta → deadlock. Los exits anteriores (con COW de otros PIDs) funcionaban.
- El sistema NO está muerto: las RAs IPv6 (temporizador/red) siguen imprimiéndose.
- No es disco (ext2 del invitado: 890 MB libres en el momento del cuelgue, comprobado
  montando la copia privada de la run en solo lectura) ni memoria (95K marcos libres).
- Reproducido en dos ejecuciones: v7 (serial completo, evidencia directa de la línea
  `[R3] SYS_EXIT called` sin su `PROC: exit`) y v8 (kernel con las trazas [PILA]/[COW]
  ya suprimidas: mismos síntomas — el flujo de bytes se detiene tras la fase Qt6, QEMU
  al ~10 % de CPU, sin prompt — aunque su serial no llegó a volcarse al matar el proceso;
  su evidencia es `sonda_v8_python_log.txt`). La supresión de trazas no toca la lógica
  de exit ni de COW.

## Repro (histórico — antes del fix `af3364e`)

1. `python3 scripts/sonda_ecosistema_gui_linux.py --img build/dist/eco_work.img --reuse`
   (imagen = eco_sdk.img + kernel actual; SDKs ya instalados).
2. Esperar al paso 3 (`compilar_ecosistema.sh`): la fase Qt6 completa (hasta `[5/5]`)
   y el run nunca devuelve el prompt.
3. Con las migas de pan (v10): buscar `[T-049] tabla ocupada al publicar Zombie`
   seguido de silencio — ese exit tomó el camino diferido y el SIGCHLD se perdió.

## Dónde mirar (ya inspeccionado)

- `kernel/src/process/mod.rs` — `consumir_despertar_pendiente()` (corregido en `af3364e`)
  y `apuntar_despertar()` (32 ranuras + miga de saturación).
- `kernel/src/process/scheduler.rs` — `process_exit_trampoline` (camino normal vs. T-049).
- Defecto menor pendiente: serial `write_str` sin serializar entre CPUs (trazas
  intercaladas, ver v4 arriba).
- Relacionado con los pendings conocidos: `posix_spawn: Bad address`, `sin_acuse: 3 TLB`,
  T-027/defecto 24.

## Paliativo mientras tanto

Ya no procede: el fix del kernel (`af3364e`) está aplicado. Queda re-certificar el
Hito 2 (3860 puntos) tras confirmar la sonda v11.

---

## Ampliación (v5, 2026-06-07) — la familia completa de lost-wakeups

El fix `af3364e` (variante T-049) resultó **insuficiente**: las corridas v11-v13
destaparon tres variantes más de la misma familia. Todas comparten el patrón
"un proceso queda aparcado en una espera del kernel que ya no recibe su wake, y
el planificador se queda sin nadie Ready". Estado: **corregidas** (4 commits),
verificación final en curso (sonda v16).

### Variante 2 — reap sin ventana atómica (v11) · fix `ef0d6bd`

`sys_waitpid` escaneaba la tabla, la soltaba y DESPUÉS se bloqueaba: entre el
escaneo y el `Blocked` cabía la publicación del Zombie, y el wake (que exige
`Blocked`) se perdía. Fix: bloque `lock_irqsave` con re-escaneo atómico
(`find_waitable_guardado`) + `Blocked`/`rebobinar_syscall`/`schedule_desde_syscall`;
`consumir_despertar_pendiente` con `try_lock` (auto-deadlock si el tick tomaba
el cerrojo grande).

### Variante 3 — `epoll_wait` sin EINTR + AP muerto (v12) · fix `07d2764`

Forensia QMP sobre la v12 congelada (volcado de pila 16 KB + `nm -n -C`): el
padre (cmake) estaba aparcado en `epoll_wait_impl → wait_hlt_preemptible`, con
estado `Running` sin `Blocked` (invisible para los wakes de evento) y **sin
comprobación de señales** (el SIGCHLD del hijo zombie no interrumpía el
`epoll_wait`, violando POSIX). Prueba fría: el LAPIC del AP había dejado de
entregar ticks en vivo (T-027 extremo bajo carga TCG), así que el bucle de
re-chequeo del epoll tampoco corría. Tres piezas:

1. `epoll_wait_impl`: `senal_interrumpe()` → EINTR; aparcamiento con
   `Blocked`/`Running` (convención de espera por evento).
2. Los wakes del Zombie rescatan también al padre huérfano `Running` sin CPU
   (switch incompleto) → `Ready`.
3. **Watchdog del BSP**: `pit_tick` vigila `ticks_lapic` por AP; 50 ticks de
   silencio → `send_ipi(apic_id, IPI_VECTOR_PRUEBA)` (los IPIs se entregan por
   mensaje, independientes del temporizador muerto) y el handler rearma
   `LAPIC_LVT_TIMER` + `LAPIC_TIMER_INIT`.

### Variante 4 — acuse global de TLB: `fuword` obsoleto (v13) · fix `e65f656`+`d32dd03`

La v13 congeló en un interbloqueo de dos hilos de CMake (uno en `epoll_wait`,
otro en `sys_futex`) **con ambos CPUs latiendo a 100 Hz**. Cadena causal:
`tlb_shootdown()` contaba los acuses en un contador **GLOBAL**, de modo que un
acuse tardío de un disparo anterior se sumaba como válido del siguiente → el
disparo devolvía `true` con el TLB del AP aún rancio → la lectura del `fuword`
en `FUTEX_WAIT` veía el valor antiguo → la pareja futex se perdía el wake y
ambos hilos dormían para siempre. Fix: `TLB_ACUSES_CPU[i]` por núcleo y espera
de acuse individual de cada AP online. Corrección `d32dd03`: la instantánea de
acuses debe tomarse **ANTES** del `broadcast_ipi` (tomada después, un acuse
rápido parecía "sin avanzar" y el kernel panickeaba reteniendo marcos en
`paging.rs:212`).

### Relación con los pendientes

- `sin_acuse: 3` TLB → **corregido** por la v5 (acuses por CPU).
- T-027 (pérdida de ticks del LAPIC) → **mitigado** por el watchdog del BSP
  (kick por IPI + rearme). La causa última del paro del LAPIC bajo carga TCG
  sigue abierta.
- `posix_spawn: Bad address` → sigue abierto (independiente de esta familia).
- Serial `write_str` sin serializar entre CPUs → defecto menor, sigue abierto.
