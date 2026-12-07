# RFC-0017 · Perfiles y consumo mínimo

- **Estado:** Aprobada
- **Etapa:** D/producto
- **Depende de:** RFC-0013
- **Tickets:** T-083, T-087, T-122, T-123, T-124
- **Sustituye / absorbe:** v2.4.0 del ROADMAP; «Dirección» 3
- **Creada:** 2026-11-28 (commit `a5db771`) · **Última revisión:** 2026-11-28

## Resumen

Perfiles por capas desacopladas (servidor/desarrollo, consola/gráfico), núcleo sin tick en reposo y consumo mínimo medido en la CI.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: v2.4.0 del ROADMAP; «Dirección» 3.

## Decisión vigente

Perfiles de compilación (`servidor`/`desarrollo`), objetivos de arranque (`consola`/`grafico`),
metapaquetes e imagen por perfil; núcleo sin tick en reposo; ISO con menos RAM; umbrales de
regresión en la CI.

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en v2.4.0 del ROADMAP; «Dirección» 3.
- **2026-11-28** · incorporada al plan maestro sin cambios (commit `a5db771`).
- **2026-11-28** · RFC-0002 (pregunta 4): los perfiles se construyen como **capas desacopladas mínimas** sobre una
  base común (núcleo, init, shell, red, `pkg`); ninguna capa depende de otra que no necesita.

## Criterio de aceptación

Se cumple cuando sus tickets (T-083, T-087, T-122, T-123, T-124) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| (este cambio) | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; decisión «capas desacopladas mínimas» (RFC-0002 p4) registrada |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
