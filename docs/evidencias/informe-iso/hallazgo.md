# Informe del usuario sobre la ISO y `portix-wm` (2026-11-28): investigación

El usuario arrancó la ISO de la 2.2.0-alpha.16 y escribió: «en modo ISO el núcleo entra en
pánico por cualquier cosa (abrir la terminal, ejecutar órdenes…)» y «el escritorio (`portix-wm`)
no se cae, pero está horriblemente bugeado». Pegó el registro de una sesión de `portix-wm`. Aquí
está lo que se reprodujo, lo que se leyó en el código y el ticket que abre cada cosa. Cada ticket
lleva su prueba, que tiene que fallar antes del arreglo. T-244 ya está arreglado: su causa está en
«Causa de T-244», al final de la sección 1.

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

### Causa de T-244: la pila de núcleo del proceso se desbordaba al descomprimir

**Qué hay en el PML4.** Con la sonda colgada (`calc_rust 2 + 3`, ISO de `25c85a0`), el monitor de
QEMU recorre las tablas del `CR3` activo (`0x4D33000`): `PML4[511]` es 0, así que la mitad alta
del núcleo, `isr_14` incluido, no está. La página entera no es un PML4: 377 de sus 512 entradas
valen algo y se repiten de seis en seis: `0x8`, `0x10007`, una dirección de `0xFFFFFFFF84D33…`,
`0x10`, `0xFFFFFFFF803E3C69` (`isr_14`). Son marcos de interrupción (`SS`, `RSP`, `RFLAGS`, `CS`,
`RIP` y el código de error) de los fallos de página en bucle, escritos en el PML4.

**El primer fallo.** Con `-d int` en QEMU, la primera excepción es un `#PF` de escritura
(`e=0002`) en `memcpy` con `RSP=0xFFFFFFFF84D33E08`, y los siguientes son ya el bucle en `isr_14`
con el `RSP` bajando 48 bytes cada vez. `0x4D33000` es la página justo debajo de la pila de núcleo
del proceso: las dos salen del montón (`alloc_zeroed` de 16 KiB, `KERNEL_STACK_SIZE`) y la pila no
tiene página de guarda. La pila había bajado más de 16 KiB y había pisado el PML4 del propio
proceso; desde ese momento cualquier fallo de página busca `isr_14` en un PML4 que ya no lo tiene.

**Quién pedía tanta pila.** La primera lectura de un fichero de la raíz descomprime su trozo
(256 KiB) en la llamada al sistema del proceso que lee. `scripts/stack_frames.py` (nuevo) mide el
marco de cada función con el desensamblado y la peor cadena de llamadas directas:

| `kernel.elf` | Peor pila desde `RamDisk::read_sectors` | Marcos más grandes de la cadena |
|---|---|---|
| alpha.14 (`ac6579c`) | 31 784 B | — |
| alpha.16 (`25c85a0`) | 31 512 B | `HuffmanTable::read` 15 200 B, `decompress_block` 10 560 B, `FseTable::build` 2 624 B |
| con el arreglo | 4 856 B (incluidos unos 2 KiB de la ruta de `panic!`) | `HuffmanTable::read` 848 B, `FseTable::read` 656 B |

Las tablas FSE (2 KiB) y de Huffman (4 KiB) se devolvían por valor: cada `Result<FseTable>`,
cada `Option<FseTable>` y cada `take()` era otra copia en la pila. Por eso no se veía en las
pruebas del decodificador en el anfitrión, con pilas de 8 MiB, ni en el disco, que no descomprime.

**Arreglo.** `drivers/storage/zstd.rs`: el decodificador crea sus cinco tablas en el montón una vez
(`Box`) y las rellena en su sitio (`build`, `read`, `set_single`, `set_predefined`); cada tabla de
secuencias lleva si vale para el modo «repetir». El formato y los errores no cambian
(`scripts/test_t239_zstd.py` pasa igual, con el corpus de libzstd y los frames dañados).
`build.py` llama a `scripts/stack_frames.py` tras enlazar y falla si la lectura o la escritura del
disco en RAM piden más de 6 KiB (la prueba de que vigila: con el `kernel.elf` de la alpha.14 sale
con `[ERROR] pila 31784 B de 6144 B`). `scripts/test_t244_stack_frames.py` prueba el análisis.

**Antes y después** (misma sonda, mismo QEMU):

| ISO | `calc_rust 2 + 3` como primera orden | `headless_runner.py --iso --rapida` |
|---|---|---|
| alpha.16 (`25c85a0`) | `#PF` en bucle sobre `isr_14` | `#GP` en el `iretq` de `irq0_handler` (pid 8) y el runner colgado (T-246) |
| con el arreglo | la calculadora corre y sale con código 0; `ls /bin` después | 2804 de 2815 en dos pasadas (la primera, 2803, con la comprobación de ATA sin arreglar), «Zero Kernel Panics, Faults & Double-Frees» en PASS |

Los fallos que quedan sobre la ISO suponen el disco y son de T-245 («o un subconjunto escrito
con su motivo»): no hay FAT32 en `/boot` (L3c y TEST 4913, y la parte de `/boot` de TEST 4980 y
TEST 5014), ni partición ext2 en la imagen (L3 y las dos L2 con `e2fsck`/`debugfs` del anfitrión);
T-001 falla también en local con el disco; y `ATA Controller (21MB)` pedía un disco ATA del tamaño
de la ISO, que arranca de un CD-ROM ATAPI (arreglado en el runner: con `--iso` comprueba el
ATAPI, y en la segunda pasada esa prueba pasa). El disco del mismo commit pasa la suite rápida
entera: 2815 de 2815. TEST 5011 hay que mirarlo: `/proc/mounts` da `/dev/ram0` como origen de `/` y la prueba
dice que no es un nodo.

**Lo que queda (T-251).** La pila de núcleo sigue sin guarda: otro desbordamiento pisaría en
silencio lo que haya debajo. Con el `kernel.elf` del arreglo, `stack_frames.py` da para las
entradas de las llamadas al sistema, solo con llamadas directas, `linux_syscall_dispatch`
14 072 B, `syscall_dispatch` 13 928 B, `sys_openat` 13 480 B y `sys_execve` 12 728 B, de 16 KiB.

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
