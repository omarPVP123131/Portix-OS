# Informe del usuario sobre la ISO y `portix-wm` (2026-11-28): investigación

El usuario arrancó la ISO de la 2.2.0-alpha.16 y escribió: «en modo ISO el núcleo entra en
pánico por cualquier cosa (abrir la terminal, ejecutar órdenes…)» y «el escritorio (`portix-wm`)
no se cae, pero está horriblemente bugeado». Pegó el registro de una sesión de `portix-wm`. Aquí
está lo que se reprodujo, lo que se leyó en el código y el ticket que abre cada cosa. Todavía no
se arregla nada: cada ticket lleva su prueba, que tiene que fallar antes del arreglo.

## 1. El núcleo se cae en la ISO desde la 2.2.0-alpha.14 → T-244

**Reproducción con la suite.** `headless_runner.py --iso --rapida` sobre la ISO de `85d27e2`
(la misma que publica la release de la alpha.16, 22 128 640 bytes):

- 2 de 2 veces, en la sección «Terminal Built-in Commands», en la prueba de `accept4` por `[::1]`:
  `[EXCEPTION] #GP EC=0x0000000000000000 RIP=0xFFFFFFFF803E4C6C RSP=0xFFFFFFFF84DD7FD8 cpu=0 pid=8`.
  `RIP` es el `iretq` del final de `irq0_handler` (`kernel/src/arch/isr.asm`). Ocurre al volver
  del cambio `SCHED[0]: PID 9 → 8`: `curl` (pid 8) dormía en `SYS_SLEEP` y su hijo `httpd`
  (pid 9) acababa de empezar a escuchar.
- Con `--solo ring-3` (sin esa sección): tras `ELF: /bin/calc_rust Basic Addition [PASS]`, el
  núcleo se calla. QMP: la CPU 0 está parada en `isr_gp_handler` (`arch/halt.rs:6`, IF=0) y en
  su pila hay una dirección de `process::process_exit`.
- La misma suite rápida sobre el disco (`portix.img` del mismo commit) pasa: 224 PASS y ningún
  fallo, con las cuatro pruebas de bucle local IPv6 incluidas.

**Reproducción a mano** (`qemu-system-x86_64 -m 512M -smp 2 -cdrom portix.iso`, órdenes por la
serie). La primera orden externa, `calc_rust 2 + 3`, no imprime nada y el sistema deja de
responder. QMP: `RIP=ffffffff803e3c69 CR2=ffffffff803e3c69 CR3=0000000004d33000`, con el `RSP`
bajando entre dos lecturas. `0xffffffff803e3c69` es `isr_14`: el manejador del fallo de página
no está mapeado en el espacio de direcciones del proceso nuevo (`CR3` del `PROC: create PID=2`),
así que cada fallo de página provoca otro.

**Bisección con las ISO publicadas** (misma sonda, misma orden):

| ISO | Qué trae | Resultado |
|---|---|---|
| 2.2.0-alpha.13 (`d9b8ec0`) | raíz sin comprimir | la calculadora responde y `uname` también; CPU ociosa (`HLT=1`, IF=1) |
| 2.2.0-alpha.14 (`ac6579c`) | T-239: raíz comprimida con zstd | se cuelga: `RIP=CR2=0xffffffff803e1ce9`, que es `isr_14` en el `kernel.elf` de esa release |
| 2.2.0-alpha.16 (`25c85a0`) | T-224 | se cuelga igual (`isr_14`) |

Así que el fallo entra con T-239 y la ISO está rota en tres preversiones publicadas. Lo que se
sabe: el módulo de la raíz está en `0x6000000` (12 MB), dentro del rango del asignador de marcos
(`0x5300000`–`0x40000000`); `mem/marcos.rs::init` lo quita del mapa. Cada trozo se descomprime
(256 KiB) en un `Vec` del montón del núcleo y después se reparte en marcos de
`asignar_sin_limpiar`. Las tablas de páginas de los procesos también salen del montón
(`CR3=0x4D33000`). El decodificador (`drivers/storage/zstd.rs`) no tiene `unsafe`, así que no
puede escribir fuera de sus búferes. La causa queda para T-244, y su prueba tiene que fallar antes
del arreglo.

## 2. La CI no ejecuta nada sobre la ISO → T-245

El paso «Arranque real en QEMU» de `.github/workflows/build.yml` arranca la ISO hasta el PID 1 y
ahí acaba. Ninguna orden corre sobre ella, y por eso T-244 pasó tres certificaciones de
3183/3183/0 hechas sobre el disco.

## 3. El runner se cuelga después de una excepción del núcleo → T-246

En las dos pasadas con la ISO, después de la `#GP` el runner reintentó la prueba («la orden llegó
corrupta por el puerto serie») y no volvió a escribir nada en más de 10 minutos, con QEMU vivo.
Hubo que matarlo a mano. La salida llevaba la excepción (`[EXCEPTION]`) y QMP veía la CPU parada
con IF=0.

## 4. Dos lectores sacan teclas del mismo anillo → T-247

El usuario tecleó `pkg deb-add chocolate-doom freedoom` en la terminal de `portix-wm`. Lo que
llegó fue `'run kg e-a codo feoo' rc=127`, y a la consola llegó `DDHCOLAT)_OMREDM`, que acabó en
bash al cerrar la sesión (`syntax error near unexpected token ')'`). En el código:

- `sys_poll_key` (`kernel/src/syscall/mod.rs`, la de `portix-wm`) saca los scancodes de
  `pop_ring3_scancode()` y los traduce con su propio `KeyboardState` estático.
- `bombear_teclado` (el stdin de la consola, que se llama desde `stdin_tiene_datos`, `read` y
  `poll` de cualquier proceso) saca del mismo anillo con otro `KeyboardState` (`STDIN.kbd`).

Cada scancode lo recibe uno de los dos lectores, el primero que llegue. Por eso se pierden letras.
Además, si un lector recibe la pulsación de Mayúsculas y el otro su suelta, la tecla se queda
«pegada»: de ahí las mayúsculas y el `)` en lugar del `-`. Lo que se coló en la consola se quedó
en el búfer de stdin hasta que bash lo leyó. El resumen del WM cuadra con esto:
`[WM-ENTRADA] teclas=90 a_terminal=90 sin_destino=0`. Llegaron 90 teclas de las que se pulsaron,
y ninguna se perdió dentro del WM.

## 5. La ayuda de DOOM manda escribir una orden que esa terminal no tiene → T-248

`[WM-DOOM] no instalado; falta /usr/games/chocolate-doom` es correcto: DOOM se instala con red
(T-226). Pero la ventana pone «`run pkg deb-add chocolate-doom freedoom`» y le pasa el foco a la
terminal del WM. Esa terminal ejecuta `/bin/sh -c`, donde `run` no existe, y de ahí
`portix-sh: run: comando no encontrado` (rc=127). `run` es una orden de la consola del núcleo.
Además, `run_shell` espera a que termine la orden sin volver al bucle del WM: una instalación de
minutos congela el escritorio. Y la línea de entrada se corta en 47 caracteres.

## 6. Un cliente Wayland que no lee congela el WM → T-249

`send_all` (`userland/bin/portix-wl/src/real.rs`) espera hasta 1 s con `poll(POLLOUT)` cuando el
socket del cliente está lleno, y después devuelve `-11`. Con el error, `pointer_input` no
actualiza su estado, así que en la siguiente vuelta vuelve a mandar el mismo `wl_pointer.leave`.
Eso explica la ráfaga del registro: `[T006-POINTER] enter=0 surface=30` (es el `leave`, no un
`enter`), `[TXH] fd=4 id=13 op=1 sz=16` y `[T006-WM-FAIL] puntero Wayland rc=-11`, una y otra
vez. También explica las teclas (`op=2`, `op=3`, `tecla Wayland rc=-11`). Cada evento del ratón
o del teclado bloquea el escritorio un segundo, y ningún cliente atascado se desconecta.

## 7. Ctrl+Z y el final de la sesión → T-250

`^Z` dejó `[1]+ Stopped portix-wm`, y la consola siguió recibiendo líneas del escritorio. También
salieron líneas de Wayland después de `[PORTIX-WM] Sesion grafica finalizada con exito.`. Con un
`portix-wm` parado o terminado no debería imprimir nadie. Hay que reproducirlo para saber quién
escribe (un cliente que sigue vivo, el orden de la salida o un segundo WM).

## Lo que no es un fallo

- Los `[WM-CLICK] … consumido=false top=None slots=[]` en x≈29–75, y≈28–267 son clics en la
  columna de iconos del escritorio (x 16–92, filas de 68 px desde y=32). «consumido» se refiere a
  los clientes Wayland y `top` a las ventanas, así que en el escritorio siempre salen `false` y
  `None`. Esos clics sí se atienden: el de DOOM imprimió su aviso. El de y=28 cae por encima del
  primer icono.
- Los clics en la barra de título de la ventana 2 con `close=false` empiezan a arrastrarla: sin
  mover el ratón no se ve nada. La sensación de que «nada responde» encaja con los bloqueos de un
  segundo de T-249 y con la orden que congela el bucle en T-248.
- DOOM no viene en la ISO: se instala con red (T-226). Meterlo en la imagen es una decisión del
  usuario por el tamaño.
