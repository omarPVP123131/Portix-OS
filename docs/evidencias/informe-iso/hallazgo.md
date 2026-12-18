# Informe del usuario sobre la ISO y `portix-wm` (2026-12-16): investigación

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
dice que no es un nodo. (Resuelto en T-245, §2: `/dev/ram0` sí es un nodo de bloque y la prueba
solo aceptaba `/dev/sd*`.)

**Lo que quedaba (T-251).** La pila de núcleo seguía sin guarda: otro desbordamiento pisaría en
silencio lo que haya debajo. Con el `kernel.elf` del arreglo, `stack_frames.py` da para las
entradas de las llamadas al sistema, solo con llamadas directas, `linux_syscall_dispatch`
14 072 B, `syscall_dispatch` 13 928 B, `sys_openat` 13 480 B y `sys_execve` 12 728 B, de 16 KiB.

### Hecho (T-251)

- **Pila con guarda.** `kernel/src/process/kernel_stack.rs`: bloques de 32 KiB alineados a 32 KiB
  del montón; la página de abajo queda no presente en las tablas compartidas de la mitad superior
  (`paging::set_kernel_stack_guard`, marca `KERNEL_STACK_GUARD_FLAG`, bit 58) y quedan 28 KiB
  utilizables. Crear un proceso, `fork` y `clone` usan `kernel_stack::allocate`; `process_exit` y
  la ranura diferida de cada CPU, `kernel_stack::release` (caché de 16 bloques con la guarda
  puesta, para no pagar un shootdown de TLB en cada `fork`).
- **Fallo con nombre.** Al tocar la guarda el `#PF` no puede apilar su marco en la misma pila y la
  CPU da `#DF`, que corre en IST1. `isr_double_fault` escribe `[EXCEPTION] #DF CR2=… RIP=… RSP=…`
  por la serie (antes solo por pantalla) y, si CR2 es una guarda, `[PILA-DESBORDADA]`; el `#PF` del
  núcleo sobre una guarda hace lo mismo si llega a correr.
- **Sondas de pila.** `kernel/x86_64-portix.json` no tenía `stack-probes`: un marco de más de
  4 KiB bajaba RSP de una vez (`cmd_mv`, 66 KiB; `rust_main`, 20 KiB) y se habría saltado la
  guarda hasta el bloque de al lado. Ahora `"stack-probes": {"kind": "inline"}`, y
  `stack_frames.py` suma las sondas desenrolladas y el bucle (`sub $N,%r11`); sin eso medía 4 KiB
  para `cmd_mv`.
- **Presupuesto en el build.** `stack_frames.py` vigila `syscall_entry.stack_ok`,
  `linux_syscall_dispatch` y `syscall_dispatch` (15 KiB), `isr_page_fault` e `isr_gp_handler`
  (13 KiB; no tienen IST y corren en la pila del proceso) y la suma de la llamada al sistema más
  honda con el fallo más hondo encima, contra los 28 KiB. Al cerrar, con el `kernel.elf` de
  `a024834`: 14 152 B, 12 232 B y 26 384 B (`isr_gp_handler`, 11 832 B; el disco en RAM, 4 856 y
  4 968 B de 6 KiB). Una medida anterior a la versión final daba 12 248 B y 26 400 B.
- **`release(0)` no hace nada.** `kernel_stack::release` sale al principio con `base == 0`: un
  proceso sin pila propia (el pid 0, o uno cuya creación falló antes de pedirla) no toca la caché ni
  el montón; lo usan `process_exit` (`process/mod.rs` ~:5249) y la ranura diferida (~:4618, ~:4632).

| Prueba (`check_kernel_stack_guard`, arrancada aparte) | Resultado |
|---|---|
| disco, núcleo de T-251 | PASS: CR2=0xffffffff84cf8f98 en la guarda [0xffffffff84cf8000, 0xffffffff84cf9000) de la pila 0xffffffff84cf8000-0xffffffff84d00000; `#DF`, sin excepciones antes |
| ISO, núcleo de T-251 | PASS: CR2=0xffffffff84d78f98 en la guarda [0xffffffff84d78000, 0xffffffff84d79000) de la pila 0xffffffff84d78000-0xffffffff84d80000 |
| ISO publicada de la alpha.16 | FAIL: sin `[PILA-PRUEBA]` (el núcleo no tiene la prueba ni la guarda) |
| suite rápida del disco con T-251 (local) | 2816 de 2816 (antes 2815: la nueva comprobación), sin `[EXCEPTION]` en la pasada principal |

La primera versión escribía las direcciones con un `0x` de más (`serial::write_hex` ya lo pone) y
en varias llamadas sueltas: con dos CPU en KVM otra puede quitarle el turno de la serie a mitad de
línea. Las líneas van ahora dentro de `serial::bloque()`.

## 2. La CI no ejecuta nada sobre la ISO → T-245

El paso «Arranque real en QEMU» de `.github/workflows/build.yml` arranca la ISO hasta el PID 1 y
ahí acaba. Ninguna orden corre sobre ella, y por eso T-244 pasó tres certificaciones de
3183/3183/0 hechas sobre el disco.

### Hecho (T-245)

- **La CI.** Trabajo nuevo `iso` en `.github/workflows/build.yml` («Suite rápida — ISO»):
  `scripts/ci_suite.sh "rapida iso" 40m --iso --rapida` en cada push, PR, etiqueta y nocturna.
  `release` lo necesita (`needs: [repositorio, imagenes, certificacion, iso]`): con la ISO rota no
  se publica.
- **Las comprobaciones que suponían el disco** miran en la ISO lo que dice su contrato
  (`docs/STORAGE.md`: raíz ext2 en RAM, `/dev/ram0`, y ningún `/boot` montado):

  | Comprobación | Disco | ISO |
  |---|---|---|
  | L3 (arranque) | `[EXT2] montado en / (raiz): device=` | `... ramdisk de la ISO device=` |
  | L3c (arranque) | «FAT de arranque montada en /boot» | esa línea **no** aparece |
  | L3c (`fsverify`, `ls /boot`) | `/boot (fat32-ro) -> LIMPIO`, `kernel.bin` | `/proc/mounts` da `/dev/ram0 / ext2` y ni él ni `fsverify` nombran `/boot` |
  | TEST 4913 | FAT32 de solo lectura con `kernel.bin` y `EROFS` | `/boot` no es punto de montaje y no tiene `kernel.bin` |
  | TEST 4980, bit 3 | `W_OK` en `/boot/kernel.bin` da `EROFS` | `/boot` sin montar y `R_OK` da `ENOENT` |
  | TEST 5014, paso 5 | `bind` en `/boot` da `EROFS` sin nodo | `bind` (con otro socket) crea el nodo en el directorio de la raíz en RAM |
  | TEST 5011 | origen de `/` = `/dev/sda3` | `/dev/ram0`: la prueba acepta cualquier nodo de bloque |

  `test_posix` sabe el modo por el origen de `/` en `/proc/mounts` (`booted_from_iso`). Un núcleo
  que montara la raíz en RAM arrancando del disco no se esconde así: en el disco el runner exige
  la L3 del disco.
- **Omitidas con su motivo** (no cuentan): las cuatro de `verificar_ext2_anfitrion` (L2 `e2fsck`,
  huella con `debugfs`, T-001 con `debugfs` y L2b), que leen desde el anfitrión la raíz del
  disco, y T-001 modo degradado, que arranca una imagen de disco con la raíz rota. En la ISO la
  raíz vive en RAM y no queda nada que leer. Las cubre la suite del disco.
- **Resultado** (suite rápida): la ISO, 2812 de 2812 con el build final; el disco, 2815 de 2815
  con el build anterior, que solo difiere en la rama de la ISO de TEST 5014 (en la primera pasada
  de la ISO el `bind` a `/boot` se hacía con el mismo socket, que quedaba ligado, y el siguiente
  `bind` daba `EINVAL`: ahora va con otro socket). La CI pasa las dos con el commit. De las 2815
  del disco, a la ISO le faltan tres: L2 `e2fsck` y T-001 modo degradado (las omitidas de arriba
  que la suite rápida cuenta) y la de T-209 con la raíz en NVMe, que ya solo corría con el disco
  porque arranca `portix.img` desde un NVMe. Las demás diferencias son las mismas comprobaciones
  con su versión de la ISO (L3, L3c y el ATAPI en vez del ATA).
- **La primera pasada en la CI** (run 49944977757, `8f23d37`) dio 2811 de 2812, y en local 2812.
  Falló `[T-011] bench del nucleo` con `ext2 implausible 4203737 KiB/s`: la lectura fría sale de
  la raíz, que en la ISO está en RAM, y con KVM va a 4 GB/s. En local, sin KVM, fueron
  422682 KiB/s. El techo de plausibilidad (4 GiB/s) era el del disco, un ATA emulado. En la
  ISO ahora es 64 GiB/s, por encima de cualquier copia de memoria de un hilo; el disco conserva
  el suyo (`max_plausible_read_kib_s`, con `scripts/test_t245_read_ceiling.py`). Con la ISO publicada de la alpha.16 (`a88fa660…`, la de `SHA256SUMS`) la
  pasada falla con rc 1: ver §3.

## 3. El runner se cuelga después de una excepción del núcleo → T-246

En las dos pasadas con la ISO, después de la `#GP` el runner reintentó la prueba («la orden llegó
corrupta por el puerto serie») y no volvió a escribir nada en más de 10 minutos, con QEMU vivo.
Hubo que matarlo a mano. La salida llevaba la excepción (`[EXCEPTION]`) y QMP veía la CPU parada
con IF=0.

### Hecho (T-246)

Una línea `[EXCEPTION]` sola no basta: un `#GP` en ring 3 se recupera (`try_recover_ring3`) y el
núcleo sigue. Lo que dice que está parado es el estado de las CPU, por QMP (`info registers -a`,
5 muestras en 2 s, `parse_cpu_states` y `kernel_halted_from_samples` en `headless_runner.py`):

- una CPU duerme con las interrupciones cerradas (`HLT=1`, IF=0). Es `cli; hlt`, que en el núcleo
  solo está en caminos fatales (`arch/halt.rs`, `arch/ring3.rs`, el arranque fallido de `main.rs`);
- o todas las CPU tienen IF=0 (el bucle de `#PF` de T-244, sin `hlt`);
- y en ambos casos no llega nada por la serie mientras se muestrea.

La primera versión pedía IF=0 en **todas** las CPU, y con la ISO de la alpha.14 no saltó: cpu0
estaba en `halt_loop` tras el `#GP` (`RFL=0x82`, `HLT=1`) y cpu1 giraba en `bkl::tomar` con IF=1,
porque cpu0 murió con el cerrojo grande. Esa captura es ahora una prueba de
`scripts/test_t246_kernel_halted.py` (9 pruebas).

Se mira en dos sitios: cuando una prueba falla (antes del reintento de `execute_and_verify` y en
`check_pattern`) y en `wait_for_pattern` tras 3 s de serie quieta después de una `[EXCEPTION]`
nueva (una excepción de la que el núcleo se recupera no se vuelve a mirar). Con el núcleo parado
la prueba falla con la última `[EXCEPTION]` y el estado de cada CPU, la serie se guarda en
`build/headless_serial_fallo.log` y la pasada se corta (`KernelHalted`): rc 1 y las pruebas que
faltaban no se ejecutan.

| ISO, `--iso --rapida` | Antes | Con T-246 |
|---|---|---|
| alpha.14 (`ac6579c`) | colgada más de 10 min, matada a mano | 26 s, rc 1: `NUCLEO PARADO: ... cpu0 ... IF=0 HLT, cpu1 ... IF=1; ultima excepcion: [EXCEPTION] #GP ... pid=8` |
| alpha.16 (`25c85a0`, la publicada) | colgada (dos pasadas, §1) | 23 s, rc 1: el mismo `#GP` del informe (`[EXCEPTION] #GP ... cpu=0 pid=8`), cpu0 `IF=0 HLT`, cpu1 `IF=1 HLT`; 34 de 36 hasta el corte |
| con el arreglo de T-244 | — | sin cortes: la ISO, 2812 de 2812; el disco, 2815 de 2815 |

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

### Hecho (T-247)

El teclado tiene ahora un solo dueño y una sola traducción (`kernel/src/syscall/mod.rs`):

- `sys_poll_key` toma el teclado para el proceso que llama (`claim_keyboard`, pid en
  `KEYBOARD_OWNER`). Con otro dueño vivo devuelve «sin tecla». Al tomarlo se descarta lo que se
  tecleó antes.
- Mientras hay dueño, `bombear_teclado` (el stdin de la consola: `read`, `poll`, `select` y el
  bombeo desde el temporizador) no saca nada del anillo.
- `process_exit` llama a `release_keyboard`: el dueño que sale suelta el teclado y vacía el anillo,
  así que nada de lo tecleado en su sesión llega después a bash.
- Hay un solo `KeyboardState` para el anillo Ring 3 (`RING3_KEYBOARD`). El scancode se saca y se
  traduce bajo su cerrojo, así que dos lectores tampoco pueden partirse una pulsación ni leer el
  mismo scancode dos veces (el anillo es de un solo consumidor). Desaparecen `STDIN.kbd` y el
  `KeyboardState` estático de `sys_poll_key`.

La prueba es `portix-bench wm-teclado` en el trozo lenguajes (sección Portix-Store). Un hijo se
queda bloqueado en `read(0)` y reenvía por una tubería lo que reciba. El padre lanza `portix-wm`,
y el runner teclea `pkg deb-add Chocolate-DOOM freedoom` por el 8042 emulado (`sendkey` del
monitor de QEMU, una tecla cada 150 ms). Son dos comprobaciones: el `[WM-ENTRADA]` del WM tiene
que acabar con esa línea entera, y el lector no se lleva ninguna tecla. El LF de la orden `run`
llega por la serie y es del lector, así que los saltos de línea no cuentan.

| `--solo ingest,portix-store` | `[WM-ENTRADA]` | Lector de stdin |
|---|---|---|
| sin el arreglo | `teclas=32 ... linea_pendiente='kg deb-ad CHOCOLAT_DOOM FREEDOOM'` | 4 bytes (3 teclas y el LF de la orden) |
| con el arreglo | `teclas=35 ... linea_pendiente='pkg deb-add Chocolate-DOOM freedoom'` | 0 bytes |

Sin el arreglo sale el fallo del informe: faltan letras y Mayúsculas se queda pegada desde la
`C` (`-` pasa a `_` y todo lo demás a mayúsculas). Las otras tres comprobaciones que fallan en las
dos pasadas son de debugfs y dependen de secciones que `--solo` no ejecuta.

Queda fuera, a propósito: mientras `portix-wm` vive, un hijo suyo que lea stdin no recibe
teclas del 8042. Hoy no pasa, porque `run_shell` captura la salida y bloquea el WM (T-248), y
el teclado de esos hijos llegará con la pty de T-111.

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

Arreglado el 2026-12-18 con una cola de salida por cliente que no espera nunca (TEST 5027). Antes y
después en [`docs/evidencias/t249/antes-despues.md`](../t249/antes-despues.md).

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
