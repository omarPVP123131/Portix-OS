# T-106 · ANTES de la revisión

Árbol de `bc329a2`, 2026-11-28. Alcance: las 65 comprobaciones de `scripts/headless_runner.py` que esperan un rótulo PASS/OK de un programa propio (`[T005-PASS]`, `[CURL-TLS-OK]`, `T013-PASS`…) o una línea de la salida de `test_ui`. Se sacan con `ast`, sin depender de la forma de las líneas. Cada una se revisó a mano contra su emisor. La pregunta era: ¿puede el rótulo salir sin que pase lo que promete?

## Inventario

| Clase | Comprobaciones | Por qué el rótulo no basta para mentir |
|---|---|---|
| condicional | 37 | el emisor solo lo imprime tras una guarda (p. ej. `if (fallos == 0)`) |
| valores | 15 | el runner lee además las líneas con valores desde el mismo índice (PCC 5, T1 6, T-001 15…) |
| real | 10 | token de la lista `reales` de `banners.json`; `RealesCondicionados` ya exige un `if`/`match` delante de cada uno |
| efecto | 2 | `pkg del` y la reinstalación: la comprobación siguiente mira que `tcc` deje de arrancar o vuelva |
| dato | 1 | `ARG-AL-BORDE-OK` es el propio argv que copia el núcleo; `forkargs` no lo imprime |

## Defectos encontrados

1. **`test_ui`: doce resultados de un solo `bool`.**
   - El runner lanzaba `test_ui` doce veces y daba por buena cada una de sus doce líneas (Menú, Calculadora, Monitor…).
   - El núcleo imprimía las doce juntas tras `if run_interactive_verification()`. Por eso un fallo en cualquier paso tumbaba las doce a la vez, y ninguna línea dependía de su propio paso.
   - Una línea, «Compositor: Redimensionamiento dinamico y escritorios virtuales 1-4 OK», no tenía paso. Esos escritorios se retiraron por falsos (`docs/ESCRITORIO.md`, sección 3), pero la línea seguía saliendo; el runner no la leía.
2. **`scripts/prueba_t015.sh`: `[T015-FIFO-PASS]` sin condición.**
   - El rótulo salía al acabar el bucle aunque alguna vuelta leyera un dato distinto o fallara `mkfifo`.
   - El runner solo miraba ese rótulo. La prueba en el anfitrión (busybox del anfitrión, mismas órdenes) está abajo.
3. **T008 (nasm): los valores se leían desde antes de la descarga.**
   - Las seis `check_pattern("T008-n: ok")` usaban el índice tomado antes de `curl -o /usr/local/t008`.
   - Solo el programa las imprime, pero la regla del control exige leer desde justo antes de ejecutarlo.
4. **T1b: el rótulo promete bucles y nadie los miraba.**
   - `[T1B-PASS] … pipes, subshells, bucles, redireccion` sale siempre al final del guion.
   - El runner leía cinco valores, pero no `123 T1b bucle`. T1 sí lo lee.

Fuera del runner, y propuesto como ticket aparte: `pkg del` (`userland/bin/pkg/src/apk.rs`, `eliminar`) ignora el error al reescribir `/var/pkg/apk/installed` e imprime `[APK-OK]` igualmente. La comprobación del runner no depende de eso: mira el efecto (`tcc -v` deja de encontrar `libtcc.so`).

## El control nuevo sobre el árbol viejo

`test_sin_banners_falsos.RotulosDelRunner` y la sección `rotulos_runner` de `banners.json`, copiados al árbol de `bc329a2`. Resultado: **FAILED (failures=1)**, con 14 problemas.

- Las 11 líneas de `test_ui` y la de `prueba_t015.sh` no tienen guarda.
- T008 lee 0 valores desde un índice válido.
- La línea «100% PASS» sí tenía guarda en el código viejo (`if run_interactive_verification()`). Sale marcada porque el control fija el texto de la guarda nueva (`if r.is_ok()`).

```
runner:2925 «Interactive Window Compositor & User Experience Suite» (UI Window Compositor & User Interaction: 100% PASS): kernel/src/console/terminal/commands/mod.rs:98 lo imprime sin guarda
runner:2926 «Window Manager: Start Menu Click & Focus» (Menu Portix: se abre desde las dos barras): kernel/src/console/terminal/commands/mod.rs:99 lo imprime sin guarda
runner:2927 «Window Manager: Interactive Calculator Keypad & Keyboard» (Calculadora: Evaluacion aritmetica interactiva): kernel/src/console/terminal/commands/mod.rs:100 lo imprime sin guarda
runner:2928 «Window Manager: Interactive System Monitor Tabs» (Monitor: Conmutacion de 4 pestanas): kernel/src/console/terminal/commands/mod.rs:101 lo imprime sin guarda
runner:2929 «Window Manager: Recovery Console Keyboard & Real Commands» (Consola de recuperacion: teclado, uptime, ps y fre): kernel/src/console/terminal/commands/mod.rs:102 lo imprime sin guarda
runner:2930 «Window Manager: Window Dragging & Z-Order Compositing» (Compositor: Arrastre de ventanas): kernel/src/console/terminal/commands/mod.rs:103 lo imprime sin guarda
runner:2931 «Window Manager: Files Places, Up & Back» (Archivos: carpeta personal, lugares, Subir y Atras): kernel/src/console/terminal/commands/mod.rs:104 lo imprime sin guarda
runner:2932 «Window Manager: Editor Typing & Line Editing» (Editor: escritura, salto de linea y borrado): kernel/src/console/terminal/commands/mod.rs:105 lo imprime sin guarda
runner:2933 «Window Manager: Real Process Table, Network State & RTC Cloc» (Datos reales: tabla de procesos, estado de red y r): kernel/src/console/terminal/commands/mod.rs:106 lo imprime sin guarda
runner:2934 «Window Manager: Interactive Shell Pipelines (|)» (Pipelines: Tuberias y filtros interactivos): kernel/src/console/terminal/commands/mod.rs:107 lo imprime sin guarda
runner:2935 «Window Manager: Interactive VFS Redirection (>)» (Redireccion: Escritura y persistencia VFS): kernel/src/console/terminal/commands/mod.rs:108 lo imprime sin guarda
runner:2936 «Window Manager: Ext2 Filesystem & Page Cache» (VFS: Montaje de particiones Ext2 y Page Cache): kernel/src/console/terminal/commands/mod.rs:109 lo imprime sin guarda
runner:3146 «T-015: el paso FIFO de T-001 (cat fifo & + wait) repetido 10» ([T015-FIFO-PASS]): scripts/prueba_t015.sh:30 lo imprime sin guarda
runner:3349 «nasm: programa en ensamblador puro termina con [T008-PASS]» ([T008-PASS]): lee 0 valores y se exigen 6
```

## `prueba_t015.sh` en el anfitrión, antes

El guion viejo, con `B` apuntando al busybox del anfitrión, el directorio en `/tmp` y 3 vueltas (2 en la de `mkfifo`). Con el dato saboteado (el escritor manda `otro-dato`) o con `mkfifo` sustituido por `false`, el guion sigue diciendo PASS y sale con 0:

```
== antes sabotaje=1 rc=0
[T015-FIFO] i=1 DATO DISTINTO leido='otro-dato'
[T015-FIFO] i=2 DATO DISTINTO leido='otro-dato'
[T015-FIFO] i=3 DATO DISTINTO leido='otro-dato'
[T015-FIFO-STATS] vueltas=3
[T015-FIFO-PASS] el paso FIFO de T-001 completo 3 veces seguidas
== antes mkfifo-saboteado rc=0
[T015-FIFO] i=1 mkfifo FALLO
[T015-FIFO] i=2 mkfifo FALLO
[T015-FIFO-STATS] vueltas=2
[T015-FIFO-PASS] el paso FIFO de T-001 completo 2 veces seguidas
```
