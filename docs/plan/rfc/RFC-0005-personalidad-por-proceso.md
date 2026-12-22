# RFC-0005 · ABI decidida por proceso (personalidad en `execve`)

- **Estado:** Aprobada (2026-12-06: se adelanta a la etapa A, empezando en `vigilar`)
- **Etapa:** A
- **Depende de:** RFC-0012
- **Tickets:** T-058, T-283
- **Sustituye / absorbe:** `MODELO_DOS_ABIS.md` §2 y §3 (personalidad por proceso y frontera), adelantada a la etapa A
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-21

## Resumen

Cada proceso tiene una ABI decidida en `execve` (Linux o nativa). La frontera empieza en la etapa A en modo `vigilar`: registra sin bloquear. El paso a `estricto` se decide más adelante con datos.

## Problema

Hoy la ABI se elige en cada syscall por la instrucción (`int 0x80` = nativa,
`syscall` = Linux). Un binario de Linux entra en la ABI nativa sin que nadie lo note, y
con ella en las llamadas de RFC-0004.

## Propuesta

La aprobada: cada proceso tiene una personalidad (`portix` o `linux`) fijada en
`execve` por una nota ELF `Portix`, heredada por `fork`/`clone`. La otra puerta devuelve
`ENOSYS` y deja un aviso. Primero en modo `vigilar` (cuenta en `/proc/abi`) y luego en `estricto`.

## Preguntas para el usuario

1. ¿Se adelanta a la etapa A?
2. ¿Directamente `estricto`, o `vigilar` durante una versión?

## Decisiones

- **2026-12-06 · Pregunta 1 → sí, etapa A.** Pregunta 2 → **`vigilar`** primero (cuenta los cruces en
  `/proc/abi`); el paso a `estricto` se decide con los datos de `vigilar`, en la estabilización
  de la etapa A o de la B, y se pregunta antes.
- **2026-12-21 · Paso a `estricto` → sí, con T-283** (el usuario delega la decisión: «tú decide 058»). Los datos de
  `vigilar` ([evidencia de T-058](../../evidencias/t058/frontera.md)): ningún programa del sistema cruza desde que
  `exit_group` tiene número nativo; solo cruzan programas de prueba que usan `syscall` desde un binario nativo a
  propósito (`abi-linux`, `vdso-check`, `test_posix`, `portix-bench`, `portix-fuzz`). Pasar ya a `estricto` los
  rompería, así que T-283 los separa primero en un binario por personalidad, comprueba con la suite completa que
  `/proc/abi` queda sin cruces fuera de la sonda de la frontera y después cambia el modo de partida. Hasta entonces,
  `vigilar`.
- **2026-12-22 · Hecho (T-283).** Con la suite completa en `vigilar` (run 50967343396) no cruza ningún programa fuera
  de la sonda; desde `4c1e416` el modo de partida es `estricto` (run 50985959091, 3305/3305/0). `vigilar` sigue disponible en
  `/etc/portix/abi` y `/proc/sys/portix/abi` ([evidencia](../../evidencias/t283/L1-frontera.md)).

## Criterio de aceptación

Prueba 5 de las «pruebas de armonía» de RFC-0012 §9.

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `d2170db` | plan: decisiones del usuario 2026-11-28 (RFC-0002 hibrido, RFC-0003/0004/0005 aprobadas; T-056..T-058 listo… |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; campo «Sustituye / absorbe» |
| `c27f1b9` | T-148: la prueba de armonía 5 se cita en RFC-0012 §9, no en el archivado `MODELO_DOS_ABIS.md` |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
