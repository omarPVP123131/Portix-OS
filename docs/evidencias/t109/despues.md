# T-109 · DESPUÉS

Árbol `3c33a66`, 2026-11-28. Sonda del ecosistema gráfico en la CI: run
48485960421 (workflow `sonda-gui.yml`, unos 11 minutos), artefacto
`sonda-gui-3c33a664dd7ad2af01ada56f696e4948bb2299eb`.

## Resultado

Las 13 mediciones de la sonda dan `True` sobre la imagen recién construida, con el
SDK instalado por `pkg deb-add` y el `portix-wm` limpio. Es la primera vez desde
la v2.0.0, y la primera en la CI.

| Medición | f6dfa29 (run 48444154100) | 3c33a66 (run 48485960421) |
|---|---|---|
| 0 shebang y `getcwd` | True | True |
| 1 SDK (C, Wayland, GTK4, CMake, Meson, Qt6, SDL2, EGL) | True | True |
| 2 compilación base | True | True |
| 3a Qt6 con CMake y AutoMoc | True (16,1 s) | True (13,7 s) |
| 3b SDL2 con Meson | True | True |
| 3c EGL | True | True |
| 4 Qt6 Studio bajo `portix-wm` | **False** | True (`qt=6.8.2 platform=wayland`, `eventos=1`) |
| 5a dos clientes a la vez | **False** | True (slots 0 y 1) |
| 5b portapapeles entre procesos | **False** | True (GTK4 → Qt6 y Qt6 → GTK4) |
| 5c resize con doble clic | **False** | True |
| 5d cierre con la X | **False** | True |
| 6 SDL2 por Wayland | **False** | True (`eventos=1`) |
| 7 EGL/GLES2 | **False** | True (Mesa 25.0.7, llvmpipe, OpenGL ES 3.2, 120 frames) |
| 8 GTK4 con GL | True | True (`GskGLRenderer`) |

Las cinco capturas pasan el control de `captura_png` (16 colores o más). Copia en
[`capturas/`](capturas/), porque el artefacto caduca a los 90 días:

| Captura | Colores | Qué muestra |
|---|---|---|
| `QT6-STUDIO-1.png` | 1146 | Qt6 Studio (CMake + AutoMoc) compuesto en `portix-wm` por wl_shm |
| `MULTIVENTANA-1.png` | 2270 | Qt6 Studio y GTK4 Studio a la vez, en dos ventanas |
| `MULTIVENTANA-2-resize.png` | 914 | La escena tras el doble clic en la barra de título |
| `SDL2-STUDIO-1.png` | 825 | SDL2 Studio (Meson) con el driver Wayland |
| `GTK4-GL-1.png` | 1929 | GTK4 Studio con `GSK_RENDERER=gl` |

## Qué hizo falta

La sonda no pasó a la primera. Lo que encontró se arregló en tickets propios:

1. **T-178** (`be53fd9`): `read` de un extremo de `socketpair` copiaba como mucho
   128 bytes. `moc_predefs.h` llegaba cortado y `moc` fallaba.
2. **T-179** (`f6dfa29`): una página de un `mmap` de fichero se mapeaba a cero
   tras un relleno fallido dentro de un intento sin el cerrojo grande. El hijo de
   `uv_spawn` de AutoMoc moría con 127.
3. **T-180** (pendiente, P3): `chdir` a una ruta que no existe da ENOTDIR.

Con eso Qt6 ya compilaba (sonda de `f6dfa29`), pero 4, 5a-d, 6 y 7 seguían en
`False` por dos causas, arregladas en `3c33a66`:

- **Faltaba el plugin `wayland` de Qt.** `qt6-base-dev` no lo trae. Qt Studio
  abortaba al arrancar bajo `portix-wm`:

  ```
  qt.qpa.plugin: Could not find the Qt platform plugin "wayland" in ""
  This application failed to start because no Qt platform plugin could be initialized.
  Available platform plugins are: linuxfb, minimal, offscreen, vkkhrdisplay, xcb, eglfs, minimalegl, vnc.
  [SIG] Accion por defecto SIGABRT -> terminacion PID 749
  ```

  El paso 5 depende de Qt Studio: sin él nunca hubo segundo slot. La sonda instala
  ahora también `qt6-wayland`; `pkg` resuelve sus tres dependencias virtuales
  (`qt6-*-private-abi`) por `Provides:`.

- **La sonda no cerraba `portix-wm` si faltaba la ventana.** En los pasos 4 y 5 el
  cierre del WM estaba dentro del `if` de la ventana o de los dos slots. Lo que se
  tecleaba después caía en el GUI como pulsaciones:
  - Paso 4: el `run /bin/cat /tmp/qt6-studio-state` llegó al WM. La `q` de
    `/tmp/qt6…` lo cerró, y al shell solo llegó `t6-studio-state`
    (`[WM-ENTRADA] teclas=20 … sin_destino=19`).
  - Paso 5: el WM siguió abierto y se tragó las órdenes de SDL2 y EGL. **Los pasos
    6 y 7 no llegaron a ejecutarse**; su `False` no decía nada de SDL2 ni de EGL.

  `cerrar_sesion_wm` cierra ahora cada sesión sin condición en los pasos 4 a 8.
  Si el WM ya volvió a la consola no teclea nada, para no dejar un `\tq` suelto en
  la línea del shell.

## Control

`test_sonda_gui_ci` tiene ahora 17 pruebas. Las cuatro nuevas (`SesionesDelWm`)
fallan sobre la sonda de `224642c`:

```
ERROR: test_cierra_un_wm_vivo_y_espera_la_consola
ERROR: test_no_teclea_nada_si_el_wm_ya_volvio_a_la_consola
FAIL: test_cada_sesion_del_wm_se_cierra_sin_condicion
AssertionError: False is not true : sesion sin cerrar: linea 354: r.send_command("run portix-wm --wayland-exec /usr/local/bin/portix-qt6-studio")
FAIL: test_el_sdk_qt6_trae_el_plugin_wayland
Ran 17 tests in 0.122s
FAILED (failures=2, errors=2)
```

Con `3c33a66` pasan las 17. Las pruebas unitarias del anfitrión (`unittest
discover`) dan 600, con 7 omitidas y ningún fallo. El total de la suite completa no
cambia (3126): la sonda gráfica corre aparte y las pruebas unitarias cuentan como
una sola comprobación de `check_repo`.

## Visto de paso (sin ticket todavía)

- Qt6 Studio dibuja su propia barra de título dentro de la de `portix-wm` (dos
  barras). `portix-wm` no anuncia `zxdg_decoration_manager_v1`, así que Qt recurre
  a decoraciones del lado del cliente. GTK4 hace lo mismo en `MULTIVENTANA-1.png`.
- Durante la compilación, un hijo de CMake busca la ruta vacía `''` y el VFS
  responde ENODEV (`[VFS] MODO DEGRADADO: ninguna raiz montada sirve ''`). Linux
  da ENOENT. No impidió nada.
- El locale del invitado es `C`, y Qt avisa de que no es UTF-8.

CI: **3126/3126/0** en la run 48487866163 (`a251160`).
