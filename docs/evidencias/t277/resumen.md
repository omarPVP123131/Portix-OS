# T-277 — La TEST 4058 pierde un SIGTRAP de vez en cuando bajo TCG

Fecha: 2026-12-30. Entorno: sandbox sin `/dev/kvm` (TCG puro, `PORTIX_ACCEL=tcg-mt`),
QEMU 10.0.13, invitado SMP=2, imagen local con el arnés rápido
(`PORTIX_IMG_SNAPSHOT=1` + backing en disco local + `PORTIX_SKIP_NESTED_BOOTS=1`).

## Síntoma original

- CI de `7acfd79` (2026-12-20, run 50664213553, «suite rápida de la ISO» sin KVM):
  2885/2886 con `fallos_sonda=0x84` — bit 2 («sin SIGTRAP») y bit 7 («ranura 0 mal»).
  La primera escritura vigilada (ranura 1) y la tercera salieron bien; la segunda
  (ranura 0, justo después de la 1) no dio SIGTRAP.
- La certificación del mismo commit (con KVM) pasó 3293/3293/0.
- En T-105 la 4058 ya falló una vez en QEMU sin KVM por otra marca de DR6 que el
  emulador no limpia (eso ya venía tratado en la sonda relajando el bit B1 residual).

## Auditoría del núcleo (solo lectura, antes de tocar la sonda)

Se sabía que había que distinguir dos causas: el emulador pierde el #DB, o el núcleo
deja DR7/DR6 mal tras el #DB de la ranura 1. Revisando el código:

- Toda escritura de DR7 pasa por `write_dr7()` (`kernel/src/arch/debug_regs.rs`),
  que además actualiza `LAST_DR7` por CPU: no hay escritura directa que deje
  `LAST_DR7` desfasado del hardware.
- Todo cambio de contexto carga los DR del entrante con `apply_for()`:
  `prepare_cpu_for` (scheduler/pick.rs), la copia de `schedule_tick`
  (scheduler.rs), la conmutación de job_control.rs y el despertar desde idle
  (idle.rs, vía `prepare_cpu_for`). Si el entrante no tiene watchpoints,
  `disable_all()` los apaga de verdad salvo que `LAST_DR7` ya diga «apagado»
  (atajo [2.2.0] para no salir de la VM en cada conmutación con KVM).
- Todo camino que reanuda el proceso en curso sin cambio de contexto vuelve a
  llamar a `apply_for(&*cur)`: aparcado por parada del trazador
  (syscall/mod.rs), espera interrumpible (syscall/sleep.rs) y espera de
  job_control.rs. `handle_debug_trap` lee DR6 y lo limpia (`clear_dr6`) antes
  de entregar la señal, registra la ranura (`record_dr6`) y no toca DR7 en el
  camino normal de auto-observación.
- `PTRACE_GETWATCHPOINTS` sobre sí mismo responde desde los DR REALES
  (DR0-DR3/DR7 del CPU en curso), no desde las estructuras del proceso:
  es un testigo fiable del estado del hardware en cada instante.

Conclusión de la auditoría: no se encontró ningún camino que reanude un proceso
con watchpoints sin reprogramar sus DR. El atajo `LAST_DR7` de `disable_all`
solo puede pecar de no apagar (fantasmas), nunca de apagar de más, porque
`apply_for` de un proceso con watchpoints siempre reescribe DR0-DR3, DR7 y
limpia DR6.

## Experimento (sonda invitada amplificada)

La sonda 4058 original hace UNA secuencia 1→0→1 por proceso. Se amplificó en
`watchpoint_status_probe` (`userland/bin/test_posix/src/helpers/pty_watchpoint_and_shell_probes.rs`)
leyendo el DR real antes de cada escritura y tras cada pérdida:

1. 400 iteraciones fieles: 0 pérdidas, 0 DR incorrectos, `GETTRAPINFO` siempre acorde.
2. 5200 iteraciones en tres fases — 4000 fieles, 1000 con `sched_yield`×3 entre la
   escritura de la ranura 1 y la de la 0, 200 con `sleep(2)` —: 0 pérdidas en las
   tres fases (15 600 trampas), DR correcto antes de cada escritura en las 5200.
3. Sonda final: la misma clasificación queda permanente. Pérdida con DR correcto
   antes y después = pérdida del emulador, contada aparte en `[TEST 4058-DIAG]`
   (no es fallo); pérdida con DR incorrecto, o `GETTRAPINFO` discordante, o DR
   incorrecto antes de escribir = fallo del núcleo (bits 2/3-9 como hasta ahora).
   Fases reducidas a 40/40/10 para no alargar la suite.

## Resultados

| Fase | Secuencias 1→0→1 | Trampas | Resultado |
     |---|---|---|---|
     | Diagnóstico 1 (fiel) | 400 | 1 200 | 0 pérdidas, 0 DR incorrectos, `GETTRAPINFO` siempre acorde |
     | Diagnóstico 2 (4000 fieles + 1000 con `yield` + 200 con `sleep`) | 5 200 | 15 600 | 0 pérdidas en las tres fases; DR correcto antes de cada escritura en las 5 200 |
     | Sonda final: sanity + 1 pasada con ingestión | 180 | 540 | 4058 PASS, DIAG a cero |
     | Bucle final: 20 pasadas seguidas de la sección POSIX (imagen, TCG) | 1 800 | 5 400 | **4058 PASS en 20/20**, DIAG a cero en las 20 |

Total: **7 580 secuencias, unas 22 700 trampas, sin perder ninguna** y sin un solo
DR incorrecto antes de escribir. Cada pasada del bucle contó 2570/2570 salvo la 9
(2569/2570 por la TEST 4937 de latencia, con la 4058 en verde también allí).
El bucle con ingestión HTTP completa se abandonó en la pasada 2 por los reintentos
de inyección serie al descargar/compilar la toolchain bajo TCG (llevaba 10 min en
esa sección); la sonda 4058 es autocontenida (`fork` + `ptrace` sobre sí misma, sin
paquetes), así que el bucle de confirmación fue solo la sección POSIX, más la
primera pasada completa con ingestión ya limpia (2613/2613).

## Caveats

- En este entorno el síntoma no reprodujo en ninguna de las ~16 800 secuencias
  amplificadas (más las del bucle final). La probabilidad por secuencia en el
  entorno de CI del 2026-12-20 no se puede estimar desde aquí.
- El fallo original fue en la suite rápida desde la ISO; en este sandbox no se
  puede generar la ISO (falta `xorriso` en el PATH de desarrollo; la CI sí lo
  tiene). Las pasadas locales son desde la imagen de disco. La confirmación en
  ISO queda para el job «Suite rápida — ISO» de la CI en el push de este cambio:
  si vuelve a fallar la 4058 allí, la línea `4058-DIAG` de la serie dirá si los
  DR eran correctos (emulador) o no (núcleo), que es lo que pedía el ticket.
- Bajo TCG otros proyectos han documentado defectos de la implementación de
  watchpoints de datos de QEMU (`cpu_check_watchpoint`): cuelgues del vCPU al
  tocar una dirección vigilada en modo núcleo y re-ejecuciones al pisar una
  instrucción vigilada en paso a paso. Son manifestaciones distintas (ahí el
  vCPU se wedges; aquí la trampa simplemente no llega), pero apuntan al mismo
  subsistema emulador como parte frágil.
- La TEST 4937 (latencia de tubería) falló en tres pasadas locales por lentitud
  bajo TCG (`datos=true cod=0`, solo superaba el umbral de ms; 555-563 ms en el
  bucle ping-pong): es un flake de temporización ajeno a T-277 y no se cuenta.

## Cambios

- `userland/bin/test_posix/.../pty_watchpoint_and_shell_probes.rs`: sonda 4058
  con clasificación emulador/núcleo y contadores `[TEST 4058-DIAG]`.
- `userland/bin/test_posix/src/suite/tests_3988_4371.rs`: leyenda de bits del
  FAIL 4058 al día (bit 9 nuevo; bit 2 acotado a «DR incorrecto»).
- Sin cambios en el núcleo: la auditoría no encontró el defecto ahí.
