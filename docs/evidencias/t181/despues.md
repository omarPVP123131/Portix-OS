# T-181 · salida DESPUÉS del cambio

El mismo árbol que en [`antes.md`](antes.md), con el cambio de `userland/bin/portix-wl/src/real.rs`.
`headless_runner.py --solo posix` en QEMU sin KVM, 2026-12-12.
Resumen: TOTAL: 2464 | PASSED: 2462 | FAILED: 2.
CI: **3145/3145/0** en la run 49009894737 (`a4836ec`). Los dos fallos (T-001 y L2b) son los de siempre con
`--solo`: comprobaciones del cierre que leen ficheros de secciones que no se ejecutan.

## El cambio

`real.rs` es el servidor Wayland de `portix-wl` y de `portix-wm` (este lo incluye con `#[path]`), así
que el cambio vale para los dos.

1. **Global nuevo:** `zxdg_decoration_manager_v1`, versión 1, nombre 9, detrás de los ocho de antes.
   `bind` lo acepta (antes un nombre desconocido cortaba al cliente).
2. **`zxdg_decoration_manager_v1`:** `destroy` (0) y `get_toplevel_decoration(id, toplevel)` (1).
   Un toplevel que no existe o una segunda decoración para el mismo (`already_constructed`) son error
   de protocolo. `unconfigured_buffer` no se aplica: cortar al cliente no gana nada.
3. **`zxdg_toplevel_decoration_v1`:** `destroy` (0), `set_mode(modo)` (1) y `unset_mode` (2). Un modo
   que no es 1 ni 2 es error de protocolo.
4. **El modo es siempre `server_side` (2).** `portix-wm` dibuja la barra y los botones de toda ventana,
   así que es el único modo que no da dos barras. Lo permite el protocolo: el cliente pide, el
   compositor decide y lo dice con `configure`.
   - Antes del primer `configure` de la ventana no se manda nada: la secuencia del primer `commit`
     es `xdg_toplevel.configure`, `zxdg_toplevel_decoration_v1.configure(2)` y
     `xdg_surface.configure`, que la confirma.
   - Después, `set_mode` y `unset_mode` reciben `configure(2)` y un `xdg_surface.configure` con
     serial nuevo.
   - Traza en el serie: `[T181-DECO] toplevel=N pedido=M modo=server_side` (`pedido` 0 =
     `get_toplevel_decoration` o `unset_mode`).

Los clientes que se decoran solos sin negociar el protocolo (GTK4) siguen con dos barras: es T-182.

## Salida

```
[T006-BIND] interfaz=zxdg_decoration_manager_v1 id=6
[T006-REQUEST] id=4 kind=Some(Compositor) opcode=0 size=12
[T006-REQUEST] id=5 kind=Some(XdgWmBase) opcode=2 size=16
[T006-REQUEST] id=8 kind=Some(XdgSurface) opcode=1 size=12
[T006-REQUEST] id=6 kind=Some(DecorationManager) opcode=1 size=16
[T181-DECO] toplevel=9 pedido=0 modo=server_side
[T006-REQUEST] id=10 kind=Some(ToplevelDecoration) opcode=1 size=12
[T181-DECO] toplevel=9 pedido=2 modo=server_side
[T006-REQUEST] id=7 kind=Some(Surface) opcode=6 size=8
[T006-CONFIGURE] surface=7 serial=101 250x250
[T006-TX] bytes=44 hash=4245262669
...
[T006-REQUEST] id=10 kind=Some(ToplevelDecoration) opcode=1 size=12
[T181-DECO] toplevel=9 pedido=1 modo=server_side
...
[T006-REQUEST] id=10 kind=Some(ToplevelDecoration) opcode=2 size=8
[T181-DECO] toplevel=9 pedido=0 modo=server_side
...
[T006-REQUEST] id=10 kind=Some(ToplevelDecoration) opcode=0 size=8
[T006-DISCONNECT] frames=0 validos=0
[TEST 4988] portix-wl decora en el servidor: zxdg_decoration_manager_v1 anunciado, configure(server_side) antes de xdg_surface.configure y otra vez tras set_mode(client_side) y unset_mode (modos 2/2/2, series 101/102/103; servidor terminado=true)
  TOTAL: 2464 | PASSED: 2462 | FAILED: 2
```

Los 44 bytes del primer configure son `xdg_toplevel.configure` (20), `configure(2)` de la decoración (12)
y `xdg_surface.configure` (12).

## Sonda Qt6

El commit lleva `[sonda gui]`: la sonda del ecosistema gráfico (`sonda-gui.yml`, con KVM) corrió en la
run 49009894787 (éxito) con este `portix-wm`. [`capturas/QT6-STUDIO-1.png`](capturas/QT6-STUDIO-1.png):
Portix Qt6 Studio sale con **una sola barra**, la del WM. Antes, en la run 48485960421
([`../t109/capturas/QT6-STUDIO-1.png`](../t109/capturas/QT6-STUDIO-1.png)), tenía debajo la de Qt con
`_ □ ×`. En el serie de la sonda, Qt6 negocia por sí solo:

```
[T006-BIND] interfaz=zxdg_decoration_manager_v1 id=14
[T181-DECO] toplevel=22 pedido=0 modo=server_side
[T181-DECO] toplevel=22 pedido=2 modo=server_side
```

(`pedido=2`: Qt pide `set_mode(server_side)`.) GTK4 no usa el protocolo y sigue con dos barras en
`MULTIVENTANA-1.png`: es T-182.

Sin relación con este ticket: los círculos de la barra del WM se pintan encima del principio del
título («Por●●●x Qt6 Studio»). Ya pasaba en la captura de antes.
