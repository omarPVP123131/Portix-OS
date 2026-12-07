# RFC-0005 · ABI decidida por proceso (personalidad en `execve`)

- **Estado:** Aprobada (2026-11-28: se adelanta a la etapa A, empezando en `vigilar`)
- **Etapa:** A
- **Depende de:** RFC-0012
- **Tickets:** T-058
- **Sustituye / absorbe:** `MODELO_DOS_ABIS.md` §2 y §3 (personalidad por proceso y frontera), adelantada a la etapa A
- **Creada:** 2026-11-28 (commit `a5db771`) · **Última revisión:** 2026-11-28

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

- **2026-11-28 · Pregunta 1 → sí, etapa A.** Pregunta 2 → **`vigilar`** primero (cuenta los cruces en
  `/proc/abi`); el paso a `estricto` se decide con los datos de `vigilar`, en la estabilización
  de la etapa A o de la B, y se pregunta antes.

## Criterio de aceptación

Prueba 5 de las «pruebas de armonía» de RFC-0012 §9.

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| `d2170db` | plan: decisiones del usuario 2026-11-28 (RFC-0002 hibrido, RFC-0003/0004/0005 aprobadas; T-056..T-058 listo… |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; campo «Sustituye / absorbe» |
| `c27f1b9` | T-148: la prueba de armonía 5 se cita en RFC-0012 §9, no en el archivado `MODELO_DOS_ABIS.md` |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
