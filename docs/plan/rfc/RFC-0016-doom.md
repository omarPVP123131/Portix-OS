# RFC-0016 · DOOM de verdad

- **Estado:** Aprobada
- **Etapa:** producto
- **Depende de:** RFC-0003 (producto: empieza al cerrar la etapa B)
- **Tickets:** T-226, T-114 … T-117 (sonido: T-184)
- **Sustituye / absorbe:** §4 de `PENDIENTES.md`
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-07

## Resumen

DOOM de verdad (doomgeneric + Freedoom compilado dentro de Portix) como prueba real de gráficos, entrada y temporización.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: §4 de `PENDIENTES.md`.

## Decisión vigente

`/dev/fb0` real (`mmap`, `FBIOGET_*`), teclado en crudo, doomgeneric con Freedoom compilado con el
gcc de Debian dentro de Portix, prueba en la suite. Sonido, después. Sirve de prueba real de
gráficos, entrada y temporización.

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en §4 de `PENDIENTES.md`.
- **2026-12-07** · incorporada al plan maestro sin cambios (commit `a5db771`).
- **2026-12-15 · Los dos caminos (decisión del usuario).** Primero `chocolate-doom` y Freedoom de
  Debian dentro de `portix-wm` con SDL2 sobre Wayland (T-226), que dice pronto qué falta; después el
  camino de arriba, doomgeneric con `/dev/fb0` y teclado en crudo (T-114…T-116), que prueba los
  gráficos, la entrada y el tiempo del núcleo. Van justo después de las preocupaciones (RFC-0003).
- **2026-12-15 · T-226 se adelanta e instala dentro (decisión del usuario).** `chocolate-doom` y
  Freedoom se instalan con `pkg deb-add` dentro de Portix, como mide la suite; la ISO no los lleva.
  El sonido espera a T-184, que pasa a esta línea.
- **2026-12-15 · Primer intento de T-226: falta GL.** La sonda de la CI (run 49623144315) instaló
  DOOM dentro, pero `chocolate-doom` murió en `Wayland_DestroyWindow` de SDL 2.32.4. SDL2 por Wayland
  solo pinta con una textura de GL, y sin `libGL`/`libGLESv2` destruye la ventana dos veces. Se
  instala también el EGL/GLES2 de Mesa (`pkg deb-add libegl1 libgles2 libopengl0`) y DOOM se lanza
  con `SDL_RENDER_DRIVER=opengles2`, el camino que T-109 midió con llvmpipe. Detalle en
  [`docs/evidencias/t226/primer-intento.md`](../../evidencias/t226/primer-intento.md).
- **2026-12-15 · Segundo intento: el compositor cortaba a DOOM.** Con GL, DOOM arranca, pero
  `portix-wl` tomaba su primer frame (negro) por un error de protocolo y lo desconectaba (`SIGPIPE`,
  run 49642763329). Un frame uniforme ahora se compone y solo no cuenta como ventana real. El
  tamaño fijo de 250x250 del primer `configure` va a T-234. Detalle en
  [`docs/evidencias/t226/segundo-intento.md`](../../evidencias/t226/segundo-intento.md).
- **2026-12-15 · T-226 hecho.** La sonda pasa (run 49651514872): instalado dentro, 91 fps en el
  timedemo, la ventana pinta y se sale con estado 0. Certificado con las 3175 comprobaciones en verde en la run 49655567467.
  Publicado en la 2.2.0-alpha.2. Salidas en
  [`docs/evidencias/t226/despues.md`](../../evidencias/t226/despues.md).

## Criterio de aceptación

Se cumple cuando sus tickets (T-226, T-114 … T-117) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
