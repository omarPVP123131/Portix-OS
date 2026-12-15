# T-226 · Segundo intento: el compositor corta a DOOM por un frame negro

Commit `fde6f08`, run 49642763329 de la sonda gráfica (job `doom`, anotaciones de
`check-runs/152893873221`). La suite completa del mismo commit (run 49642763423) quedó en verde.

## Lo que cambió respecto al primero

Con el EGL/GLES2 de Mesa instalado, el `#PF` en `Wayland_DestroyWindow` ya no aparece
([primer intento](primer-intento.md)). `chocolate-doom` arranca sus hilos de llvmpipe y entrega su
primer frame:

```
[MEDICION 2] instalado_dentro=True (157s)
[T006-FRAME] seq=1 surface=30 buffer=40 320x250 formato=1 hash=2886506437 no_uniforme=false
[T006-FAIL] buffer uniforme: no se acepta como ventana real
[T006-WM-FAIL] protocolo Wayland rc=-22
[SIG] Accion por defecto SIGPIPE -> terminacion PID 149
PROC: exit PID=151 name='llvmpipe-0' code=141 marcos_libres=73227/109782 pico=36550 respaldo_heap=0 liberados_ignorados=0
PROC: exit PID=149 name='/usr/games/chocolate-doom' code=13 marcos_libres=102764/109782 pico=36550 respaldo_heap=0 liberados_ignorados=0
```

## Por qué

`portix-wl` (`userland/bin/portix-wl/src/real.rs`, al componer un buffer) daba por error de protocolo
cualquier frame de un solo color: `self.failed = true` → `rc=-22` → cierra el socket del cliente.
El siguiente `write` de DOOM sobre ese socket recibe `SIGPIPE`. El primer frame de SDL2 y de DOOM es
negro, y eso es legítimo. La regla venía de T-006, para no dar por buena una ventana sin pintar; el
SDL2 Studio la esquivaba dibujando una escena mínima (comentario en `portix_sdl2_studio.c`).

## Arreglo (en el mismo ticket)

Un frame uniforme se compone y se libera como cualquier otro, y se marca `[T006-UNIFORME]` en los
cuatro primeros. Solo un frame no uniforme cuenta como ventana real: `valid_frames`,
`[T006-WINDOW]`, el foco y el puntero. La medición contra ventanas falsas sigue en pie, pero un
cliente real ya no muere por empezar en negro. Prueba en `scripts/test_sonda_doom.py`
(`Compositor`), que falla con el código anterior.

## De paso

- El primer frame de DOOM es de 320x250 aunque pide 640x480: el primer `xdg_toplevel.configure`
  de `portix-wl` manda siempre 250x250. Va a T-234 (pulido del escritorio). No impide jugar.
- `[ABI] syscall Linux sin traduccion nr=144 -> ENOSYS` y `[ABI] syscall Linux sin traduccion nr=141 -> ENOSYS` (`sched_setscheduler` y `setpriority`, prioridad de hilos de SDL). SDL
  sigue sin ellas.
