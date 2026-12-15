# T-226 · ANTES del cambio

Árbol de `1a4503e` (plan c), en un `git worktree` aparte, 2026-11-28.

## No había DOOM en ninguna parte

`portix-wm` tenía cinco iconos de escritorio (Terminal, Archivos, Calculadora, Visor, Monitor) y
ninguna mención a DOOM; ningún guion ni workflow lo probaba:

```
$ grep -c -i doom userland/bin/portix-wm/src/main.rs
0
$ grep -n "5 \* 68" userland/bin/portix-wm/src/main.rs
1737:            if lclick && !wayland_consumed && !start_menu_open && mx >= 16 && mx <= 92 && my >= 32 && my < 32 + 5 * 68 {
$ ls scripts/*doom*
ls: cannot access 'scripts/*doom*': No such file or directory
$ grep -n -i doom .github/workflows/*.yml
(sin salida)
```

## Lo que ya estaba probado y DOOM usa

- `pkg deb-add` instala paquetes de Debian trixie dentro de Portix y resuelve sus `Depends`, también
  los virtuales (`deb.rs`).
- La sonda del ecosistema gráfico (T-109) ejecuta binarios de Debian con SDL2 sobre Wayland dentro de
  `portix-wm`, con la misma versión de `libsdl2-2.0-0` (2.32.4) de la que depende `chocolate-doom`
  3.1.0-1.
- No hay sonido: `/dev/dsp` descarta las muestras (T-184), así que DOOM se lanza con `-nosound`.
