# RFC-0021 · Rasgos de identidad de T-000: drivers reiniciables, A/B, Wine

- **Estado:** Aprobada (revisada el 2026-11-28: la arquitectura híbrida de RFC-0002 confirma los drivers reiniciables en Ring 3)
- **Etapa:** E/F
- **Depende de:** RFC-0002, RFC-0004 (opción c)
- **Tickets:** T-007, T-008, T-009
- **Sustituye / absorbe:** T-000, T-007, T-008, T-009 de `TICKETS.md`

## Decisión vigente

- T-008: drivers en Ring 3 reiniciables en caliente (red primero, luego ATA y USB).
- T-009: actualización atómica A/B con vuelta atrás automática.
- T-007: Wine sin modificar, condicionado a T-004/T-005/T-006.

## Por qué «a revisar»

T-008 es la mitad de un microkernel. Su prioridad depende de qué arquitectura elijas en RFC-0002.
