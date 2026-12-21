# RFC-0018 · Escritorios de Linux (Xfce, KDE, GNOME)

- **Estado:** Aprobada
- **Etapa:** producto (después de F)
- **Depende de:** RFC-0015
- **Tickets:** T-006, T-125, T-126, T-127, T-249
- **Sustituye / absorbe:** v2.6.0 del ROADMAP; `PLAN_GTK4.md`, `PLAN_WAYLAND_HIBRIDO_ARRANQUE.md`
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-07

## Resumen

Escritorios de Linux en orden Xfce → KDE Plasma → GNOME, sobre DRM/KMS, evdev, udev mínimo, seatd y D-Bus.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: v2.6.0 del ROADMAP; `PLAN_GTK4.md`, `PLAN_WAYLAND_HIBRIDO_ARRANQUE.md`.

## Decisión vigente

DRM/KMS completo, evdev, ioctls de VT y `/sys` para udev; seatd, udev mínimo, D-Bus de sistema y
gestor de sesión; orden Xfce (labwc) → KDE Plasma → GNOME (necesita systemd como PID 1). Con
llvmpipe, KDE y GNOME quedan para un perfil «escritorio completo».

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en v2.6.0 del ROADMAP; `PLAN_GTK4.md`, `PLAN_WAYLAND_HIBRIDO_ARRANQUE.md`.
- **2026-12-07** · incorporada al plan maestro sin cambios (commit `a5db771`).
- **2026-12-15 · Después de pulir `portix-wm` (decisión del usuario).** El escritorio va por alcance:
  primero `portix-wm` (RFC-0015, T-227…T-231) y después los de Linux, empezando por labwc.
- **2026-12-18 · T-249 hecho antes de su etapa.** Lo adelanta la decisión del 2026-12-15 del plan
  maestro (después de la etapa 0, el escritorio y DOOM): un cliente Wayland parado congelaba `portix-wm`.
  El servidor de `real.rs`, que comparten `portix-wl` y `portix-wm`, ya no espera a ningún cliente
  (TEST 5027, [`docs/evidencias/t249/antes-despues.md`](../../evidencias/t249/antes-despues.md)).

## Criterio de aceptación

Se cumple cuando sus tickets (T-006, T-125, T-126, T-127, T-249) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
