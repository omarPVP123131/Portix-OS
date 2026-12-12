# RFC-0013 · Rápido y ligero, siempre medido

- **Estado:** Aprobada (revisada el 2026-11-28: la optimización va en la etapa D según RFC-0003, y las comparaciones con Linux solo valen con las mitigaciones activas según RFC-0007)
- **Etapa:** D
- **Depende de:** RFC-0003, RFC-0007
- **Tickets:** T-080 … T-082, T-084 … T-086, T-088 … T-090, T-204
- **Sustituye / absorbe:** «Dirección» 1 de `ROADMAP.md`, §3 de `PENDIENTES.md`, `LINEA_BASE.md` (sigue como referencia)
- **Creada:** 2026-11-28 (commit `a5db771`) · **Última revisión:** 2026-11-28

## Resumen

Rápido y ligero, siempre medido frente a Debian y Alpine, con las mitigaciones activas. Se optimiza en la etapa D y solo lo que la línea base señala.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: «Dirección» 1 de `ROADMAP.md`, §3 de `PENDIENTES.md`, `LINEA_BASE.md` (sigue como referencia).

## Decisión vigente

Portix debe estar entre los sistemas más rápidos y ligeros; toda afirmación se respalda con
mediciones reproducibles frente a Debian y Alpine en la misma máquina; solo se optimiza lo que la
línea base señala, con la cifra antes y después.

## Revisión (2026-11-28)

- RFC-0003 pone la optimización en la etapa D: los tickets de rendimiento están **en espera** hasta entonces.
- RFC-0007: las comparaciones con Linux solo valen con las mitigaciones activas, que además no se pueden apagar.

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en «Dirección» 1 de `ROADMAP.md`, §3 de `PENDIENTES.md`, `LINEA_BASE.md` (sigue como referencia).
- **2026-11-28** · incorporada al plan maestro sin cambios (commit `a5db771`).
- **2026-11-28** · revisada: la optimización va en la etapa D según RFC-0003, y las comparaciones con Linux solo valen con las mitigaciones activas según RFC-0007.
- **2026-11-28 · T-154, revisión de las retiradas →** páginas gigantes para procesos (THP y `MAP_HUGETLB`) es T-204, en la etapa D: hoy solo el mapa del núcleo usa páginas de 2 MB y 1 GB. Le cuelgan las `SIN-SUSTRATO` 4546 y 4547 de `test_posix`.
- **2026-11-28 · Hallazgo de T-193 → T-090 adelantado a la etapa 0.** `mount(2)` con tipo ext2, ext4
  o vfat devolvía 0 sin montar nada: ignora el dispositivo y deja una entrada vacía en la tabla. El
  usuario eligió montar de verdad el dispositivo pedido ya, en vez de un error honesto hasta la
  etapa D.

## Criterio de aceptación

Se cumple cuando sus tickets (T-080 … T-082, T-084 … T-086, T-088 … T-090, T-204) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; revisión actualizada tras las decisiones de la etapa C |
| `713c94c` | T-204 nuevo (revisión de las retiradas de T-154): páginas gigantes para procesos, con 4546 y 4547 de `test_posix` |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
