# RFC-0013 · Rápido y ligero, siempre medido

- **Estado:** Aprobada (revisada el 2026-11-28: la optimización va en la etapa D según RFC-0003, y las comparaciones con Linux solo valen con las mitigaciones activas según RFC-0007)
- **Etapa:** D
- **Depende de:** RFC-0003, RFC-0007
- **Tickets:** T-080 … T-082, T-084 … T-086, T-088 … T-090
- **Sustituye / absorbe:** «Dirección» 1 de `ROADMAP.md`, §3 de `PENDIENTES.md`, `LINEA_BASE.md` (sigue como referencia)

## Decisión vigente

Portix debe estar entre los sistemas más rápidos y ligeros; toda afirmación se respalda con
mediciones reproducibles frente a Debian y Alpine en la misma máquina; solo se optimiza lo que la
línea base señala, con la cifra antes y después.

## Revisión (2026-11-28)

- RFC-0003 pone la optimización en la etapa D. Los tickets de rendimiento quedan **en espera**,
  salvo lo que decidas.
- RFC-0007: las comparaciones con Linux solo valen con las protecciones activas.
