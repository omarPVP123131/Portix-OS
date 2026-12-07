# RFC-0020 · Lenguaje propio y `pxc`

- **Estado:** Aprobada (dirección)
- **Etapa:** E/F
- **Depende de:** RFC-0009
- **Tickets:** T-131
- **Sustituye / absorbe:** `MODELO_DOS_ABIS.md` «Identidad»; v2.5.0 del ROADMAP
- **Creada:** 2026-11-28 (commit `a5db771`) · **Última revisión:** 2026-11-28

## Resumen

`pxc` traduce un lenguaje propio a C y compila con el gcc de Debian. El lenguaje se define más adelante.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: `MODELO_DOS_ABIS.md` «Identidad»; v2.5.0 del ROADMAP.

## Decisión vigente

`pxc` (nativo) traduce el lenguaje propio a C con `#line` y lanza el gcc de Debian. El prototipo
mínimo es la prueba de armonía de referencia. El lenguaje se define más adelante.

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en `MODELO_DOS_ABIS.md` «Identidad»; v2.5.0 del ROADMAP.
- **2026-11-28** · incorporada al plan maestro sin cambios (commit `a5db771`).

## Criterio de aceptación

Se cumple cuando sus tickets (T-131) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| (este cambio) | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
