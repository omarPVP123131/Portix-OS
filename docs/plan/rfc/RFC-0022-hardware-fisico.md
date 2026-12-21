# RFC-0022 · Hardware físico

- **Estado:** Aprobada (dirección)
- **Etapa:** F
- **Depende de:** —
- **Tickets:** T-032, T-132, T-133, T-203
- **Sustituye / absorbe:** «Después» del ROADMAP; T-032
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-07

## Resumen

Hardware físico: una matriz pequeña de equipos con resultados por máquina. Ninguna cifra se generaliza desde QEMU.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: «Después» del ROADMAP; T-032.

## Decisión vigente

Una matriz pequeña de equipos con resultados por máquina, sin generalizar desde QEMU. Hasta
entonces, toda cifra lleva la máquina (y la CPU de la CI, que varía: EPYC 7763/9V45, Xeon).

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en «Después» del ROADMAP; T-032.
- **2026-12-07** · incorporada al plan maestro sin cambios (commit `a5db771`).
- **2026-12-12 · T-154, revisión de las retiradas →** USB es T-203: el driver xHCI del núcleo ya lee la velocidad del puerto y hace la transferencia de control por EP0, pero ninguna prueba lo ejecuta con un dispositivo conectado, y no hay driver HID. Le cuelgan las `SIN-SUSTRATO` 3384, 3693 y 3696 de `test_posix`.

## Criterio de aceptación

Se cumple cuando sus tickets (T-032, T-132, T-133, T-203) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |
| `713c94c` | T-203 nuevo (revisión de las retiradas de T-154): USB con un dispositivo conectado y driver HID, con 3384, 3693 y 3696 de `test_posix` |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
