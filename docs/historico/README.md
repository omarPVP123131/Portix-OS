# Documentación histórica (no vigente)

**Nada de esta carpeta es vigente.** Los documentos se conservan tal cual, como registro de cómo se
trabajó y se decidió. Solo se tocó una cosa: los enlaces, para que funcionen en la ruta nueva. El
sitio público no los publica (`docs/.mintignore`).

Lo vigente está en otra parte:

| Qué | Dónde |
|---|---|
| Dirección, etapas y decisiones | [`docs/plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md) |
| Diseño, con su registro de decisiones | [`docs/plan/rfc/`](../plan/rfc/README.md) |
| Trabajo abierto | [`docs/plan/TICKETS.md`](../plan/TICKETS.md) |
| Lo hecho, versión a versión | [`CHANGELOG.md`](../../CHANGELOG.md) |
| Por qué los documentos se quedaban viejos | [`docs/plan/AUDITORIA_DOCUMENTACION.md`](../plan/AUDITORIA_DOCUMENTACION.md) |

## Archivados el 2026-12-07 (T-052)

Se movieron según la tabla §2 de la auditoría de la documentación. Antes de mover cada documento se
comprobó que todo lo que tenía abierto ya estaba en una RFC o en un ticket. Cada uno lleva un aviso
arriba que dice adónde fue lo que tenía vivo.

| Documento | Qué era | Destino de lo vivo |
|---|---|---|
| `PENDIENTES.md` | Lista de trabajo viva hasta la 2.2.0 | Lo abierto en T-073, T-080…T-117, T-134 y T-136…T-138 |
| `TICKETS.md` | Tickets T-000…T-049 con su diario | Los 6 abiertos (T-006, 007, 008, 009, 027, 032) conservan su número en el plan |
| `ORDEN_RESOLUCION_TICKETS.md` | Orden de 47 tickets (12-11) | Las etapas del plan maestro |
| `ESTADO_Y_DISTANCIA_OS_COMPLETO.md` | Estado, plan y porcentajes | §2 bis ya retirado o en T-097, T-104…T-107 y T-114…T-117 |
| `DISENO_NUCLEO.md` | Auditoría del núcleo (`87c13d1`) y fases 0–3 | RFC-0006 (§2.1), RFC-0007 (§2.2), RFC-0008 (§2.3); fase 0 → etapa B; fase 1 → A (CSPRNG) y C; fase 2 → D; fase 3 → E |
| `MODELO_DOS_ABIS.md` | Modelo aprobado de dos ABI | Texto íntegro en RFC-0012, con §5.1 revisada |
| `PLAN_WAYLAND_HIBRIDO_ARRANQUE.md`, `PLAN_GTK4.md` | Planes del escritorio Linux | RFC-0018 |
| `PLAN_ECOSISTEMA_GUI_LINUX.md`, `HITO2_*` (3) | Hito 2, cerrado | — |
| `PORTIX_STATUS_REAL_VERIFICADO.md`, `README_TECNICO_AUDITORIA.md` | Estado de la 2.0.0 y la 2.1.1 | El estado vigente se generará (T-054) |
| `AUDITORIA_EXTERNA.md`, `AUDITORIA_PRUEBAS.md`, `AUDITORIA_VERIFICABILIDAD.md` | Auditorías fechadas | Lo que seguía abierto ya está en el plan |
| `T006_TRABAJO.md`, `T027_TRABAJO.md`, `DBUS_TRABAJO.md`, `T035_DISENO_MEMORIA.md`, `MITAD_SUPERIOR.md` | Diarios de trabajo | T-006 y T-027 siguen en el plan; el diseño de memoria vigente se pasa a `MEMORY.md` con T-140 |
| `VERIFICACION_2026-11-12.md`, `DEFECTO-25_…`, `DEFECTO_EXIT_DEADLOCK_COW.md` | Verificaciones y defectos cerrados | — |
| `BITACORA_HISTORICA.md` | Bitácora de agentes | — |
| `ROADMAP_WAYLAND_HYBRID_300.md` | Las «4.000 fases» | Nada: las fases se marcaban como cumplidas sin comprobarlas |
| `RUST_MIGRATION_AND_ARCHITECTURE.md` | Migración a Rust | Nada: contiene afirmaciones falsas («100 % Rust») |
| `ARM64_PORT_GUIDE.md` | Guía de un puerto ARM64 | Nada: ARM64 no está soportado |

## Archivado el 2026-12-11 (T-150)

Al revisar la referencia contra el código (T-150), un documento estaba tan desfasado que no se
corrigió: se archivó, y escribir uno nuevo es un ticket.

| Documento | Qué era | Destino de lo vivo |
|---|---|---|
| `STORAGE.md` | Almacenamiento como FAT32 sobre ATA PIO (anterior a la raíz ext2, al VFS con `SistemaDeFicheros` y a AHCI/NVMe) | [`STORAGE.md`](../STORAGE.md) nuevo, escrito desde el código (T-193); raíz en RAM, persistencia e instalador, también en `BOOT.md` |

## Archivados el 2026-11-21 (saneamiento de la auditoría externa)

| Fichero(s) | Motivo |
|---|---|
| `T033_*.md` (10 ficheros) | Notas de trabajo del ticket T-033, cerrado |
| `T019_TRABAJO.md`, `T024_TRABAJO.md` | Notas de trabajo de tickets cerrados |
| `VERIFICACION_2026-11-02.md` | Verificación de una época anterior |

## Archivado el 2026-12-29 (pasada web)

| Documento | Qué era | Destino de lo vivo |
|---|---|---|
| `PORTIX.docx` | Manual progresivo de programación en Word (2025–2026), en `manual/` | Nada: la documentación vigente es la de `docs/` |

## Reglas

1. Un documento se archiva cuando todo lo que tenía vivo ya está en el plan (RFC-0011). Antes de
   moverlo se comprueba eso, y su aviso dice adónde fue cada cosa.
2. No se edita su contenido. Si algo de aquí vuelve a hacer falta, se escribe en una RFC o un
   ticket y se cita el documento.
3. Los enlaces a esta carpeta desde el `CHANGELOG.md` son historia y se conservan.
