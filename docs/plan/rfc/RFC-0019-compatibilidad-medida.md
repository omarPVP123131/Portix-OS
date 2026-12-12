# RFC-0019 · Compatibilidad medida y otras distribuciones

- **Estado:** Aprobada (dirección)
- **Etapa:** F
- **Depende de:** RFC-0002 («compatible total» incluye la VM de nivel 2)
- **Tickets:** T-128, T-129, T-130, T-195 … T-200, T-202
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
- **2026-11-28 · T-154 →** las llamadas de Linux que hoy dan `ENOSYS` y tienen pruebas `SIN-SUSTRATO` en
  `test_posix` se agrupan por familia en tickets de esta RFC, en espera de la etapa F: `io_uring` (T-195),
  la API de montaje nueva (T-196), `fanotify` y *handles* (T-197), cuotas y FUSE (T-198), administración
  (T-199), eBPF y `perf_event_open` (T-200) y llamadas sueltas (T-202). Cada prueba lleva su ticket en el
  mensaje y `scripts/verificar_sin_sustrato.py` exige que siga abierto.

## Criterio de aceptación

Se cumple cuando sus tickets (T-128, T-129, T-130, T-195 … T-200, T-202) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |
| `913c2ef` | T-154: T-195…T-200 y T-202, las `SIN-SUSTRATO` de `test_posix` que llaman a una syscall sin brazo, por familia |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
