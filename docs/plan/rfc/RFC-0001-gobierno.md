# RFC-0001 · Gobierno del proyecto: cómo se decide y se documenta

- **Estado:** Aprobada (decisiones del usuario en la conversación del commit `3339868`)
- **Etapa:** continua
- **Depende de:** —
- **Tickets:** T-050, T-051, T-055, T-137 (T-052…T-054 cuelgan de RFC-0011)
- **Sustituye / absorbe:** el método implícito «el agente decide y el usuario aprueba con «sigue»»
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-16

## Resumen

El usuario decide la dirección y el diseño; el agente propone y pregunta. Las decisiones viven en RFC y el trabajo en tickets. El repo es la fuente de verdad y la hoja de cálculo es solo el tablero.

## Problema

Muchas decisiones de diseño se tomaron sin preguntar, siguiendo por defecto el
camino de Linux: retirar el cerrojo grande syscall a syscall, «intentos que
abortan», `panic!` si un shootdown no recibe acuse. Además, el plan estaba
repartido en ocho documentos que se contradicen (ver
[auditoría](../AUDITORIA_DOCUMENTACION.md)).

## Decisión vigente

1. **Plan maestro único** (`docs/plan/PLAN_MAESTRO.md`) con la dirección, las reglas,
   las etapas y el índice de RFC y tickets. Todo lo que se diga que se hará va al plan.
2. **RFC para decidir, tickets para ejecutar.** Solo una RFC aprobada genera tickets
   ejecutables; cada ticket tiene RFC, etapa, criterio de hecho y prueba.
3. **El repo es la fuente de verdad** (`docs/plan/`); una **hoja de Google Sheets** es el
   tablero para ver el estado de un vistazo. La hoja se genera desde el repo, nunca al revés.
4. **Absorber y archivar** los documentos de plan actuales, **después de auditarlos**
   (hecho: `AUDITORIA_DOCUMENTACION.md`). El destino de cada documento lo fija la RFC-0011.
5. **Cuándo pregunta el agente:** ante toda decisión de diseño o dirección
   (arquitectura, ABI, seguridad, qué se copia o no de Linux, prioridades) **y** ante
   cualquier desvío de una RFC aprobada que aparezca al implementar. La implementación
   de lo ya aprobado no se pregunta.
6. **El agujero de las llamadas nativas privilegiadas** entra en el plan como urgente
   (RFC-0004) y se hace en su orden, no antes del plan.
7. Siguen vigentes: informes en español que terminan con opciones; los commits que
   certifican llevan `[suite completa]`; identidad de commit del usuario.

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **2026-12-07 · Fechas (T-055) → tu calendario desde ahora y nota del desfase en lo viejo.** Todo lo
  nuevo se fecha con el calendario del usuario (America/Mexico_City) y se identifica siempre por
  commit y run de la CI. Las fechas ya escritas (CHANGELOG, VERSIONADO, commits: «2026-12-0x») se
  dejan como están y el CHANGELOG lleva una nota: la máquina de trabajo va unos 9 días por delante.
  No se reescribe la historia de git.
- **2026-12-16 · Fechas corregidas → la de git, en la zona del usuario.** El usuario pidió corregirlas
  si no se rompía nada. El desfase de la decisión anterior no existía: el reloj de la máquina iba bien y
  la fecha del agente se quedó parada en el 2026-11-28, así que todo lo fechado a mano del 2026-12-06
  al 2026-12-16 decía «2026-11-28». Cada fecha pasa a ser la del commit que la escribió (las cabeceras
  de las preversiones, la de su etiqueta), en America/Mexico_City; las que de verdad son del
  2026-11-28 y los asuntos de commit citados se quedan. Para «hoy», `date` con
  `TZ=America/Mexico_City`, nunca la fecha que el agente cree. Método en
  [`docs/evidencias/fechas/correccion.md`](../../evidencias/fechas/correccion.md).

## Criterio de aceptación

Se cumple cuando sus tickets (T-050, T-051, T-055, T-137 (T-052…T-054 cuelgan de RFC-0011)) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
