# RFC-0019 · Compatibilidad medida y otras distribuciones

- **Estado:** Aprobada (dirección)
- **Etapa:** F
- **Depende de:** RFC-0002 («compatible total» incluye la VM de nivel 2)
- **Tickets:** T-128, T-129, T-130
- **Sustituye / absorbe:** «Después» del ROADMAP; `MODELO_DOS_ABIS.md` «Compatibilidad en dos niveles»
- **Creada:** 2026-11-28 (commit `a5db771`) · **Última revisión:** 2026-11-28

## Resumen

Compatibilidad medida con LTP en la CI y la cifra publicada. Otras distribuciones, cada una en su raíz detrás de `pkg`. VM opcional de nivel 2.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: «Después» del ROADMAP; `MODELO_DOS_ABIS.md` «Compatibilidad en dos niveles».

## Decisión vigente

LTP en la CI con cifra publicada; catálogo de paquetes probados; otras distribuciones cada una
en su raíz detrás de `pkg`; nivel 2 opcional (VM ligera con Linux real).

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en «Después» del ROADMAP; `MODELO_DOS_ABIS.md` «Compatibilidad en dos niveles».
- **2026-11-28** · incorporada al plan maestro sin cambios (commit `a5db771`).

## Criterio de aceptación

Se cumple cuando sus tickets (T-128, T-129, T-130) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
