# Plan de arranque — Wayland híbrido (Épica 31+ del ROADMAP_WAYLAND_HYBRID_300)

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: lo que sigue vigente está en [RFC-0018](../plan/rfc/RFC-0018-escritorios-linux.md). El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

> Estado al 16-11-2026. Este documento convierte la hoja de ruta visionaria
> (300 fases) en un arranque concreto sobre lo que YA existe. Principio del
> metodo (`docs/METODOLOGIA_DEPURACION.md`): bucle pequeno primero; cada fase
> con verificacion falsable; nada se declara hecho sin su prueba.

## 1. Auditoria: que cubre ya `portix-wl` (compositor, `userland/bin/portix-wl/`)

Interfaces presentes en el codigo (grep de protocolo) y su fase del roadmap:

| Interface | Fase ROADMAP | Estado |
|---|---|---|
| Socket UNIX + wire format + SCM_RIGHTS | 1501-1503 | implementado (wl_shm memfd+SCM_RIGHTS certificado en suite) |
| wl_display, wl_registry, wl_callback | 1504-1506 | implementado |
| wl_compositor, wl_surface, wl_region | 1507-1508 | implementado |
| wl_subcompositor / wl_subsurface | 1511 | implementado |
| wl_shm + pools | 1512 | implementado |
| xdg_wm_base, xdg_surface, xdg_toplevel, xdg_popup | xdg-shell | implementado (weston-simple-shm, weston-terminal, gtk4-widget-factory verificados) |
| wl_seat, wl_pointer, wl_keyboard (+ keymap.xkb) | 1525-1529 | implementado |
| wl_data_device_manager (portapapeles/DND) | 1533-1534 | implementado |
| wp_viewport(er), wp_fractional_scale_v | escala | implementado |
| wp_linux_drm_syncobj_v | 1517 | presente (extension mas avanzada del roadmap, ya en el arbol) |

**Huecos frente al roadmap (orden de interes):**

| Hueco | Fases | Por que importa |
|---|---|---|
| zwp_linux_dmabuf_v1 (importacion DMA-BUF) | 1514-1516 | camino a zero-copy y a clientes GPU reales |
| wp_presentation_time | 1531-1532 | telemetria de latencia; base del "esports" posterior |
| wl_touch | 1530 | entrada tactil multipunto |
| wl_output completo (transform, tasas mixtas) | 1510, 1689+ | multimonitor |
| xdg-decoration / tearing-control | 1550+, 1724+ | chrome de ventana y tearing |

## 2. Primer sprint propuesto (4 hitos con verificacion)

Cada hito se cierra con una prueba que puede fallar, en la linea de la sonda
(los clientes de prueba ya existen en `scripts/sondas/` y `userland/linux-gui/`).

1. **H1 — Inventario automatico del compositor.** Guion que arranca
   `portix-wl`, conecta un cliente y lista las globales anunciadas por
   `wl_registry` (dump del handshake). Verificacion: la lista coincide con la
   tabla de arriba; queda como evidencia versionada. Detecta cualquier regresion
   de protocolo en el futuro.
2. **H2 — wp_presentation_time.** Extension de telemetria; sin ella no hay
   metricas de latencia para nada de lo que viene. Verificacion: evento
   `presentation` con timestamp del VBLANK en el cliente de prueba; numero de
   cuadro y latencia en ms por pantalla.
3. **H3 — zwp_linux_dmabuf_v1 (feedback + importacion basica).** Verificacion:
   un buffer importado compuesto en la ventana con `zwp_linux_buffer_params_v1`;
   comparacion de copias wl_shm vs dmabuf en el registro de la sonda.
4. **H4 — wl_touch.** Verificacion: eventos down/motion/up de 2 dedos
   sintetizados por la inyeccion de entrada del runner.

Nada de esto empieza hasta cerrar el Hito 2 (sonda de ecosistema + re-cert
3860 + v2.0.0); los hitos van en ese orden y cada uno con su commit.

## 3. Guardas

- El compositor NO se reescribe: se le anaden interfaces. El clientado
  certificado (weston-*, gtk4-widget-factory) debe seguir pasando en cada
  hito (regresion de protocolo = fallo del hito).
- Cada extension nueva entra por detras de un flag o version de anuncio, para
  que los clientes viejos no cambien de comportamiento.
- El pipeline de la Épica 35 (Vulkan) y el HDR (Épica 36) no se tocan hasta
  que H2-H3 esten medidos; la latencia manda antes que los efectos.
