# T-181 · salida ANTES del cambio

Árbol de `adb41f1` (`userland/bin/portix-wl/src/real.rs` sin tocar) con la prueba nueva en
`test_posix`, TEST 4988. `scripts/headless_runner.py --solo posix` en QEMU sin KVM, 2026-11-28.

## El defecto

`portix-wm` dibuja la barra de título y los botones de **toda** ventana. El servidor Wayland que
comparte con `portix-wl` (`real.rs`, compilado en los dos con `#[path]`) anunciaba ocho globales y
ninguno era `zxdg_decoration_manager_v1` (xdg-decoration-unstable-v1). Sin ese protocolo, Qt6 no
puede pedir decoraciones de servidor y se dibuja su propia barra: la ventana sale con dos.

Lo enseña la captura `QT6-STUDIO-1.png` de la sonda del ecosistema gráfico (run 48485960421,
`3c33a66`, copiada en [`docs/evidencias/t109/capturas/`](../t109/capturas/QT6-STUDIO-1.png)):
arriba la barra de `portix-wm` («Portix Qt6 Studio (CMake + Qt6)», con sus botones encima del
título) y debajo, dentro de la ventana, la de Qt («Portix Qt6 Studio (CMak…» con `_ □ ×`).

## La prueba

TEST 4988 es un cliente Wayland escrito a mano, sin libwayland, contra `portix-wl --serve --once`
lanzado con `fork` y `execve`:

1. `wl_display.get_registry` y `sync`: el registro tiene que anunciar `zxdg_decoration_manager_v1`;
2. `wl_surface` + `xdg_surface` + `xdg_toplevel`, `get_toplevel_decoration`,
   `set_mode(server_side)` y el primer `commit`: tiene que llegar `configure(2)` de la decoración
   antes del `xdg_surface.configure` que lo confirma;
3. `ack_configure` y `set_mode(client_side)`: otra vez `configure(2)` y un `xdg_surface.configure`
   con serial nuevo (el WM decora siempre);
4. `ack_configure` y `unset_mode`: lo mismo;
5. `destroy` de la decoración y cierre; el servidor, con `--once`, termina.

Un `wl_display.error` o el cierre de la conexión por el servidor hacen fallar la prueba.

## Salida

```
[T006-READY] AF_UNIX /tmp/wayland-0 wl_shm+xdg-shell once=true cliente=false
[T006-CONNECT] cliente fd=4
[T006-RX] bytes=24 control=0
[T006-REQUEST] id=1 kind=Some(Display) opcode=1 size=12
[T006-TX] bytes=276 hash=135350342
[T006-REQUEST] id=1 kind=Some(Display) opcode=0 size=12
[T006-TX] bytes=24 hash=3027105591
[T006-DISCONNECT] frames=0 validos=0
[TEST 4988] FAIL: zxdg_decoration_manager_v1 no anunciado; globales: wl_compositor,wl_shm,wl_seat,xdg_wm_base,wl_data_device_manager,wl_subcompositor,wl_output,wp_viewporter
  TOTAL: 2464 | PASSED: 2461 | FAILED: 3
```

Los otros dos fallos son los de siempre con `--solo` (T-001 y L2b, `debugfs` del anfitrión sobre un
disco sin el almacén de paquetes) y no tienen que ver con este ticket.
