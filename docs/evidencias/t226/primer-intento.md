# T-226 · Primer intento: `chocolate-doom` muere en SDL2 (falta GL)

Commit `a9fb8fc`, run 49623144315 de la sonda gráfica (job `doom`, QEMU con KVM, 512 MB). Las líneas
salen de las anotaciones del job (API de GitHub, `check-runs/152823621365/annotations`). La suite
completa del mismo commit (run 49623144356) quedó en verde.

## Lo que midió la sonda

```
[MEDICION 2] instalado_dentro=True (157s)
[MEDICION 3] timedemo=False frame=False captura=False sin resultado
[RESUMEN DOOM] 1_icono_sin_doom=True 2_instalado_dentro=True 3_timedemo=False 4a_icono_lanza_y_pinta=False 4b_teclas_y_salida_limpia=False (rc=3)
```

DOOM y Freedoom se instalan dentro de Portix. El icono sin DOOM dice cómo hacerlo. El juego no llega
a pintar ningún fotograma.

## El fallo

Timedemo (`portix-wm --wayland-exec /usr/games/chocolate-doom … -timedemo demo1`). Justo después de
destruir su viewport y su superficie, el cliente cae:

```
[T006-REQUEST] id=18 kind=Some(Viewport) opcode=0 size=8
[T006-REQUEST] id=17 kind=Some(Surface) opcode=0 size=8
[EXCEPTION] #PF CR2=0x0000000000000080 EC=0x0000000000000005 RIP=0x0000300000139598 PID=145 '/usr/games/chocolate-doom' mapa
[R3-EXC] page_fault PID=145 RIP=0x0000300000139598 RSP=0x00007EFFFFFFF6D0 EC=0x0000000000000005 CR2=0x0000000000000080 signal=11
PROC: exit PID=145 name='/usr/games/chocolate-doom' code=11 marcos_libres=102768/109782 pico=32192 respaldo_heap=0 liberados_ignorados=0
```

El icono (PID 148) da la misma dirección y el mismo `CR2`.

## Dónde: `Wayland_DestroyWindow` con la ventana ya destruida

La biblioteca está mapeada en `base=0x300000036000` con `off=0x34000`, así que la dirección del fallo
es `0x34000 + 0x103598 = 0x137598` en `libSDL2-2.0.so.0.3200.4` (2.32.4+dfsg-1 de trixie). Con
los símbolos de depuración de Debian (debuginfod):

```
$ readelf -lW libSDL2-2.0.so.0.3200.4 | grep 'R E'
  LOAD           0x034000 0x0000000000034000 0x0000000000034000 0x12bba9 0x12bba9 R E 0x1000
$ addr2line -f -e <debuginfo ba11ec6cc627e78ef7103144630792da02ed18b6> 0x137598
Wayland_DestroyWindow
././src/video/wayland/SDL_waylandwindow.c:2297
$ objdump -d libSDL2-2.0.so.0.3200.4 (0x137591..0x13759f)
  137591:	48 8b 9e d8 00 00 00 	mov    0xd8(%rsi),%rbx
  137598:	48 8b b3 80 00 00 00 	mov    0x80(%rbx),%rsi
```

`rbx` es `window->driverdata` (`wind`) y vale 0, así que se lee `wind->egl_surface` en `0x80`.
`Wayland_DestroyWindow` deja `window->driverdata = NULL` al final (línea 2351), por lo que esta es la
segunda vez que se destruye la misma ventana.

## Por qué

Leído en SDL 2.32.4:

- `src/video/SDL_video.c`. SDL2 por Wayland no tiene `CreateWindowFramebuffer`, así que incluso el
  renderer «software» sube la imagen con una textura de un renderer de GL (`SDL_CreateWindowTexture`).
- `SDL_RecreateWindow` llama a `DestroyWindow` y **después** a `SDL_GL_LoadLibrary`. Si la carga
  falla, devuelve `-1` con la ventana ya destruida.
- `src/video/SDL_egl.c` (`SDL_EGL_LoadLibraryInternal`). Sin `libGL.so.1`/`libOpenGL.so.0` (GL de
  escritorio) o `libGLESv2.so.2` (GLES2), la carga da «Could not initialize OpenGL / GLES library».
- `src/render/SDL_render.c`. `SDL_CreateRenderer` prueba el siguiente renderer, que vuelve a llamar
  a `SDL_RecreateWindow` → `DestroyWindow` con `driverdata` nulo, y se produce el #PF.

`chocolate-doom` depende de SDL2 pero no de EGL ni de GL. En la sonda del ecosistema, el SDL2 Studio
funciona porque esa sonda instala `libegl-dev libgles-dev libgl-dev`. T-109 midió EGL/GLES2 con
llvmpipe dentro de Portix ([`t109/despues.md`](../t109/despues.md), paso 7).

## Arreglo (en el mismo ticket)

- `portix-wm` exige `libEGL.so.1`, `libGLESv2.so.2` y `libOpenGL.so.0` antes de lanzar DOOM. Si
  faltan, la terminal da una segunda orden: `run pkg deb-add libegl1 libgles2 libopengl0`.
- DOOM se lanza con `SDL_RENDER_DRIVER=opengles2`: SDL prueba primero GLES2, el camino EGL que ya
  funciona, y si falla sigue con los demás. Con `libopengl0`, el de GL de escritorio ya no cae al cargar.
- `--wayland-exec` pone el mismo entorno a DOOM (`entorno_de`), así que el timedemo mide lo mismo que
  el icono.
- La sonda instala con las dos órdenes y comprueba con `ls` el binario, las IWAD y las tres
  bibliotecas.
