# RFC-0015 · Escritorio único `portix-wm` y núcleo con solo consola de texto

- **Estado:** Aprobada (revisada el 2026-11-28: la justificación pasa de «modelo Linux» a la arquitectura híbrida de RFC-0002: escritorio en Ring 3, reiniciable)
- **Etapa:** producto (después de B, propuesta de RFC-0003)
- **Depende de:** RFC-0002
- **Tickets:** T-111, T-112, T-113
- **Sustituye / absorbe:** §1 bis de `PENDIENTES.md`; `ESCRITORIO.md` y `UI.md` siguen como referencia
- **Creada:** 2026-11-28 (commit `a5db771`) · **Última revisión:** 2026-11-28

## Resumen

Un solo escritorio, `portix-wm`, en Ring 3 y reiniciable, lanzado por `init`. El núcleo solo conserva una consola de texto para arranque y recuperación.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: §1 bis de `PENDIENTES.md`; `ESCRITORIO.md` y `UI.md` siguen como referencia.

## Decisión vigente

`portix-wm` es el único escritorio, lanzado por `init`; el núcleo conserva solo una consola de
texto (arranque, recuperación, `install`) con `Ctrl+Alt+F1`/`F2`. Antes, `portix-wm` necesita pty,
un editor que guarde y acceso a recuperación.

## Revisión (2026-11-28)

Con la arquitectura híbrida (RFC-0002), el escritorio va en Ring 3 y es reiniciable. La decisión
no cambia; solo cambia su justificación, que deja de ser «modelo Linux».

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en §1 bis de `PENDIENTES.md`; `ESCRITORIO.md` y `UI.md` siguen como referencia.
- **2026-11-28** · incorporada al plan maestro sin cambios (commit `a5db771`).
- **2026-11-28** · revisada: la justificación pasa de «modelo Linux» a la arquitectura híbrida de RFC-0002: escritorio en Ring 3, reiniciable.

## Criterio de aceptación

Se cumple cuando sus tickets (T-111, T-112, T-113) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| (este cambio) | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; revisión actualizada (arquitectura híbrida) |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
