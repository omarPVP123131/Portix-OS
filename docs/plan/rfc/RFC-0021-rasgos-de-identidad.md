# RFC-0021 · Rasgos de identidad de T-000: drivers reiniciables, A/B, Wine

- **Estado:** Aprobada (revisada el 2026-12-06: la arquitectura híbrida de RFC-0002 confirma los drivers reiniciables en Ring 3)
- **Etapa:** E/F
- **Depende de:** RFC-0002, RFC-0004 (opción c)
- **Tickets:** T-007, T-008, T-009
- **Sustituye / absorbe:** T-000, T-007, T-008, T-009 de `TICKETS.md`
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-21

## Resumen

Rasgos de identidad heredados de T-000: drivers en Ring 3 reiniciables, actualización atómica A/B y Wine sin modificar.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: T-000, T-007, T-008, T-009 de `TICKETS.md`.

## Decisión vigente

- T-008: drivers en Ring 3 reiniciables en caliente (red primero, luego ATA y USB).
- T-009: actualización atómica A/B con vuelta atrás automática.
- T-007: Wine sin modificar, condicionado a T-004/T-005/T-006.

## Revisión (2026-12-07)

T-008 es la mitad de un microkernel. Con la arquitectura híbrida aprobada en RFC-0002 queda confirmado
(etapa E), y RFC-0023 lo amplía a reemplazo en caliente con copias A/B.

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en T-000, T-007, T-008, T-009 de `TICKETS.md`.
- **2026-12-07** · incorporada al plan maestro sin cambios (commit `a5db771`).
- **2026-12-07** · revisada: la arquitectura híbrida de RFC-0002 confirma los drivers reiniciables en Ring 3.
- **2026-12-21** · T-008 adelantado por T-273 (decisión del usuario): «Listo» y P1, después de T-139 y de
  T-073 … T-075 (RFC-0026 §6b). Empieza por el driver de red (1 031 líneas).

## Criterio de aceptación

Se cumple cuando sus tickets (T-007, T-008, T-009) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `d2170db` | plan: decisiones del usuario 2026-11-28 (RFC-0002 hibrido, RFC-0003/0004/0005 aprobadas; T-056..T-058 listo… |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; T-008 confirmado por RFC-0002/0023 |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
