# Línea base de rendimiento: Portix frente a Alpine y Debian

> **Estado:** vigente · **Depende de:** [RFC-0013](plan/rfc/RFC-0013-rapido-y-medido.md) · **Revisado:** `99a44b4`

Primera medida antes de optimizar nada (ROADMAP, «Banco de pruebas y línea
base»). La regla es la de RFC-0013 (`docs/plan/rfc/`): sólo se optimiza lo que esta tabla
señale, y cada cambio trae la cifra de antes y la de después.

## Cómo se mide

`python3 scripts/linea_base.py` arranca los tres sistemas uno tras otro en la
**misma máquina virtual** (Portix dos veces: con las trazas de procesos por la
serie, como se distribuye, y con `process_traces` a 0):

- QEMU `pc` con 512 MiB y 2 vCPU, disco IDE, e1000 con red de usuario y consola
  serie;
- KVM si el anfitrión lo tiene (`-cpu host`) y TCG si no (`--accel tcg` lo
  fuerza).

En los tres corre el **mismo binario estático**, `px-bench`
(`userland/c_linux/px-bench.c`, ABI de Linux). El script lo compila con el gcc
del anfitrión y comprueba su SHA-256 dentro de Alpine y Debian. No va en la
imagen de Portix (T-029): Portix lo descarga del anfitrión con `curl` y lo
ejecuta desde `/root`.

| | Portix | Alpine | Debian |
|---|---|---|---|
| Imagen | `build/dist/portix.img` | `alpine-virt-3.25.0` (ISO, SHA-256 fijada) | `debian-13-nocloud-amd64-20261130-2678` (SHA-512 fijada) |
| De dónde sale `px-bench` | HTTP del anfitrión → `/root` | disco ext2 aparte (IDE) | disco ext2 aparte (IDE) |
| Dónde escribe la prueba de E/S | su raíz ext2 (IDE) | ese disco ext2 (controlador ext4 de Linux) | ese disco ext2 (controlador ext4 de Linux) |

Debian se prepara una vez con `debugfs`, sin montar nada: se enmascara el
asistente de primer arranque y la consola serie entra como root. Alpine entra
como root sin contraseña, y Portix arranca ya en una consola de root.

Cada medida de `px-bench` repite su operación durante 300 ms, cinco veces, y da
la **mediana** del coste por operación (o de MB/s). Fuera de `px-bench` se
miden:

- **Arranque:** desde que arranca QEMU hasta que la consola acepta órdenes. Es
  el prompt en Portix (a su consola serie hay que mandarle un retorno de carro;
  se manda cada 0,5 s desde que se registra init) y el `login:` en Alpine y
  Debian.
- **Memoria disponible en reposo:** `MemAvailable` de `/proc/meminfo` a los
  15 s de arrancar.

`build/linea_base/resultados.json` guarda los datos completos: versiones,
núcleo, `meminfo`, mínimos y máximos, y los bytes de trazas serie de Portix.
`--tabla resultados.json` vuelve a dibujar la tabla. En la CI, el job
`imagenes` la ejecuta con KVM en cada suite completa: deja la tabla en el
resumen del job y en una anotación, y no hace fallar el run.

Desde T-220 tampoco puede fallar en silencio:

- `--limite SEG` acota todo. Cada espera se recorta a ese límite; al agotarse se
  corta lo que esté en marcha, los sistemas que faltan salen como «sin medir» y
  la tabla se publica con lo medido. La CI usa `--limite 1800` dentro de su
  `timeout 2100`, y anota la salida 124 si aun así salta;
- cada sistema con error da una anotación `::error` y el script sale 1, también
  con `--ci`: el paso queda en rojo (no frena la release, que sigue con
  `continue-on-error`);
- la medida de Portix espera `BANCO-FIN` o `BANCO-ERROR`: px-bench sale al primer
  fallo, y esperar sólo `BANCO-FIN` colgaba la medida una hora;
- `build/linea_base/<sistema>_consola.log` guarda la consola según llega, y el
  script dice por dónde va (arranque, prompt, descarga, px-bench).

Portix descarga px-bench con `curl`, que lo guarda 0644; desde T-189 `execve`
exige el permiso de ejecución, así que el script hace `chmod 755` antes de
lanzarlo (la medida `fork` + `execve` lo necesita). En Alpine y Debian, el disco
de px-bench se busca por su etiqueta (`findfs LABEL=BANCO`): Linux sondea los
discos en paralelo y `sda` y `sdb` no siempre salen en el mismo orden.

## Resultados

### TCG (sin KVM), 2026-12-03

Anfitrión: Intel Xeon a 2,60 GHz, QEMU 10.0.13, gcc 14.2.0. Portix en
`63cda0f` (núcleo de la 2.2.0 en curso).

| Medida | Portix | Alpine 3.25 | Debian 13 | Portix / mejor Linux |
|---|---|---|---|---|
| Resolución declarada de `CLOCK_MONOTONIC` (`clock_getres`) | 1.0 ns | 1.0 ns | 1.0 ns | ×1.0 |
| Paso real de `CLOCK_MONOTONIC` (menor salto observado) | 10.0 ms | 67.0 ns | 67.0 ns | ×149254 |
| Arranque hasta la consola | 1.0 s | 20.2 s | 42.0 s | ×0.05 |
| Memoria disponible en reposo (MemAvailable) | 429 MiB | 406 MiB | 372 MiB | ×0.95 |
| syscall vacía (`getppid`) | 1.4 µs | 369.3 ns | 401.3 ns | ×3.9 |
| `open` + `close` de un fichero | 38.7 µs | 5.5 µs | 8.8 µs | ×7.1 |
| `stat` de un fichero | 21.6 µs | 3.2 µs | 4.3 µs | ×6.8 |
| `read` de 4 KiB de /dev/zero | 4.3 µs | 1.4 µs | 1.3 µs | ×3.4 |
| crear y borrar un fichero vacío | 735.3 µs | 97.9 µs | 110.0 µs | ×7.5 |
| tubería: 1 byte de ida y vuelta entre dos procesos | 10.0 ms | 98.4 µs | 102.8 µs | ×102 |
| `fork` + `_exit` + `waitpid` | 1.0 ms | 1.7 ms | 1.4 ms | ×0.70 |
| `fork` + `execve` (estático) + `waitpid` | 19.4 ms | 5.3 ms | 4.0 ms | ×4.8 |
| `pthread_create` + `pthread_join` | 663.7 µs | 310.6 µs | 249.2 µs | ×2.7 |
| fallo de página anónima (16 MiB, por página) | 4.3 µs | 10.0 µs | 7.0 µs | ×0.62 |
| escribir 16 MiB en bloques de 64 KiB + `fsync` | 84.2 MB/s | 217.1 MB/s | 131.3 MB/s | ×2.6 |
| releer esos 16 MiB (en caché) | 250.0 MB/s | 3052.8 MB/s | 2886.7 MB/s | ×12.2 |

La última columna dice cuántas veces es Portix peor que el mejor de los dos
Linux: más de 1 es peor y menos de 1, mejor. Tres pasadas seguidas dieron lo
mismo con un margen de ±10 % (la de la tubería, siempre 10,0 ms).

En TCG cada instrucción privilegiada, cada fallo de página y cada acceso a un
puerto cuestan mucho más que en una máquina real, así que las cifras absolutas
no valen fuera de aquí. La comparación sí vale, porque los tres sistemas pagan
lo mismo. La tabla con KVM, más cercana al hierro, está debajo y vuelve a salir
en cada suite completa de la CI.

### KVM (CI), 2026-12-03

Run 47220349544 de la CI: AMD EPYC 9V45, QEMU 10.2.1, Portix en `47d097e` (el
mismo núcleo que arriba). Es la cifra más cercana al hierro y la que ordena el
trabajo.

| Medida | Portix | Alpine 3.25 | Debian 13 | Portix / mejor Linux |
|---|---|---|---|---|
| Resolución declarada de `CLOCK_MONOTONIC` (`clock_getres`) | 1.0 ns | 1.0 ns | 1.0 ns | ×1.0 |
| Paso real de `CLOCK_MONOTONIC` (menor salto observado) | 10.0 ms | 20.0 ns | 20.0 ns | ×500000 |
| Arranque hasta la consola | 1.8 s | 4.7 s | 24.3 s | ×0.39 |
| Memoria disponible en reposo (MemAvailable) | 429 MiB | 399 MiB | 371 MiB | ×0.93 |
| syscall vacía (`getppid`) | 160.7 ns | 130.5 ns | 333.3 ns | ×1.2 |
| `open` + `close` de un fichero | 3.4 µs | 1.3 µs | 2.8 µs | ×2.7 |
| `stat` de un fichero | 1.9 µs | 709.6 ns | 1.2 µs | ×2.6 |
| `read` de 4 KiB de /dev/zero | 711.4 ns | 187.0 ns | 457.7 ns | ×3.8 |
| crear y borrar un fichero vacío | 3.3 ms | 11.3 µs | 13.7 µs | ×295 |
| tubería: 1 byte de ida y vuelta entre dos procesos | 10.0 ms | 19.6 µs | 26.0 µs | ×511 |
| `fork` + `_exit` + `waitpid` | 4.3 ms | 97.7 µs | 130.0 µs | ×44.5 |
| `fork` + `execve` (estático) + `waitpid` | 5.9 ms | 539.2 µs | 704.7 µs | ×10.9 |
| `pthread_create` + `pthread_join` | 7.5 ms | 31.8 µs | 41.9 µs | ×236 |
| fallo de página anónima (16 MiB, por página) | 498.2 ns | 1.1 µs | 1.5 µs | ×0.45 |
| escribir 16 MiB en bloques de 64 KiB + `fsync` | 27.1 MB/s | 258.8 MB/s | 175.6 MB/s | ×9.5 |
| releer esos 16 MiB (en caché) | 137.1 MB/s | 48311.2 MB/s | 29051.1 MB/s | ×352 |

Con KVM las instrucciones corren a velocidad nativa y lo que cuesta es salir de
la VM: un acceso a un puerto, una espera o una escritura de disco. Por eso aquí
se ven cosas que TCG tapaba, porque en TCG todo era igual de lento.

### KVM (CI), 2026-12-15

La primera vuelta completa desde que T-220 la hizo terminar: run 49685382526 (`fb4d057`, 2.2.0-alpha.4),
AMD EPYC 9V45, QEMU 10.2.1. Las cifras de 2026-12-03 de más arriba son de otro árbol y otra CPU; lo que
más cambia desde entonces es `fork` + `execve`, que ya no es ×10 sino ×0,81 del mejor Linux.

| Medida | Portix | Portix sin trazas | Alpine 3.25 | Debian 13 | Portix / mejor Linux | Portix sin trazas / mejor Linux |
|---|---|---|---|---|---|---|
| Resolución declarada de `CLOCK_MONOTONIC` (`clock_getres`) | 1.0 ns | 1.0 ns | 1.0 ns | 1.0 ns | ×1.0 | ×1.0 |
| Paso real de `CLOCK_MONOTONIC` (menor salto observado) | 10.0 ns | 10.0 ns | 20.0 ns | 20.0 ns | ×0.50 | ×0.50 |
| Arranque hasta la consola | 1.5 s | 1.3 s | 3.6 s | 18.0 s | ×0.42 | ×0.35 |
| Memoria disponible en reposo (MemAvailable) | 402 MiB | 402 MiB | 402 MiB | 370 MiB | ×1.0 | ×1.0 |
| syscall vacía (`getppid`) | 58.2 ns | 58.2 ns | 135.0 ns | 343.4 ns | ×0.43 | ×0.43 |
| instrucción `cpuid` desde Ring 3 (salida a la VM con KVM) | 5.2 µs | 5.3 µs | 5.5 µs | 5.3 µs | ×0.99 | ×1.0 |
| `open` + `close` de un fichero | 382.8 ns | 390.1 ns | 1.3 µs | 2.9 µs | ×0.30 | ×0.31 |
| `stat` de un fichero | 198.2 ns | 200.3 ns | 722.7 ns | 1.2 µs | ×0.27 | ×0.28 |
| `read` de 4 KiB de /dev/zero | 152.2 ns | 151.4 ns | 193.8 ns | 467.7 ns | ×0.79 | ×0.78 |
| crear y borrar un fichero vacío | 1.8 µs | 1.9 µs | 11.8 µs | 14.1 µs | ×0.15 | ×0.16 |
| tubería: 1 byte de ida y vuelta entre dos procesos | 1.0 µs | 1.0 µs | 17.2 µs | 18.8 µs | ×0.06 | ×0.06 |
| `fork` + `_exit` + `waitpid` | 53.6 µs | 44.6 µs | 74.7 µs | 93.6 µs | ×0.72 | ×0.60 |
| `fork` + `execve` (estático) + `waitpid` | 363.1 µs | 346.5 µs | 449.5 µs | 506.6 µs | ×0.81 | ×0.77 |
| `pthread_create` + `pthread_join` | 32.1 µs | 15.6 µs | 25.5 µs | 32.5 µs | ×1.3 | ×0.61 |
| fallo de página anónima (16 MiB, por página) | 468.3 ns | 413.4 ns | 1.1 µs | 1.5 µs | ×0.41 | ×0.36 |
| escribir 16 MiB en bloques de 64 KiB + `fsync` | 274.3 MB/s | 274.4 MB/s | 267.9 MB/s | 211.7 MB/s | ×0.98 | ×0.98 |
| releer esos 16 MiB (en caché) | 34818.8 MB/s | 40248.4 MB/s | 49932.2 MB/s | 27964.1 MB/s | ×1.4 | ×1.2 |

## Lo que señala

Ordenado por lo que pesa con KVM. Lo **comprobado** se ha visto en el código o
en el perfil; lo **por verificar** es una hipótesis que hay que medir antes de
cambiar nada.

1. **Tubería: cada despertar espera al tick (×511 con KVM, ×102 con TCG;
   comprobado).** Un `read` bloqueado en una tubería vacía da vueltas con
   `wait_hlt_preemptible()` (`syscall/read.rs`, `FdType::PipeRead`): no hay cola
   de espera, y el `write` del otro extremo no lo despierta. Lo despierta el
   siguiente tick de 10 ms, así que cada ida y vuelta cuesta exactamente
   10,0 ms en las dos máquinas. Afecta a toda tubería de shell, a `make -j` y
   a los compiladores que hablan por tuberías. Además, la tubería se copia byte
   a byte (`pipe_read_byte`, trozos de 128 bytes). **Arreglado** (TEST 4937):
   ver «Antes y después».
2. **Releer un fichero que está en la caché, ×352 (comprobado en parte).** La
   caché de bloques de ext2 es de 2 MiB (`block_cache` de `fs/ext2/vfs_impl.rs`; el
   perfil de la CI dice «cache de bloques 2048 KiB»). Un fichero de 16 MiB no
   cabe, y cada relectura vuelve al disco: 137 MB/s frente a 48 GB/s. No hay
   caché de páginas de ficheros (ya estaba anotado en los riesgos).
   **Arreglado en parte** (2.2.0): la raíz tiene una caché de bloques de RAM/16
   (entre 2 y 64 MiB) y una caché de rutas; ver «Antes y después». Sigue sin
   haber caché de páginas.
3. **Crear y borrar un fichero, ×295; escribir con `fsync`, ×9,5 (por
   verificar).** 3,3 ms por fichero vacío apuntan a escrituras síncronas de
   metadatos (inodo, mapas, directorio) a IDE en cada operación. **Arreglado**
   (TEST 4941): ext2 deja los bloques sucios en memoria hasta 5 s, como Linux;
   ver «Antes y después».
4. **`pthread_create` + `join`, ×236; `fork` + `waitpid`, ×44; `fork` +
   `execve`, ×11 (por verificar).** Hay dos sospechosos, y uno no descarta el
   otro:
   - esperas (`waitpid`, futex de `join`) que, como la tubería, sólo despierta
     el tick;
   - las trazas serie de cada proceso e hilo. En el perfil de la CI, 751 786
     de los 777 019 accesos a dispositivos de `test_posix` son al puerto serie,
     y cada byte es una salida de la VM.

   Con TCG `fork` costaba 1,0 ms (menos que un tick), así que no es sólo el
   tick: hay que medirlo por separado. **Medido y arreglado**: eran las trazas
   por el UART y los `CPUID` de los caminos calientes (secciones de abajo y
   «Antes y después»).
5. **El reloj avanza a saltos de 10 ms y dice que tiene 1 ns (comprobado).**
   `CLOCK_MONOTONIC` y `CLOCK_REALTIME` salen de los ticks del PIT
   (`sys_clock_gettime`). El `clock_getres` del ABI de Linux (llamada 229)
   declara 1 ns; el nativo dice, con razón, 10 ms. Es otra respuesta falsa como
   las de la limpieza: un programa que mide (JVM, Go, Python, DOOM) ve el
   tiempo quieto y luego saltar 10 ms. El núcleo ya calibra el TSC
   (`pit::tsc_hz_estimate`), así que hay con qué interpolar. También limita
   estas medidas: por eso cada una dura 300 ms (±3 % de cuantización).
   **Arreglado** (TEST 4938): ver «Antes y después».
6. **`read` de /dev/zero, ×3,8; `open` y `stat`, ×2,7.** Con KVM la syscall
   vacía ya va casi a la par (×1,2), así que el coste está en VFS y en la
   copia a usuario.

Donde Portix va por delante:

- **Arranque:** 1,8 s hasta la consola con KVM, frente a 4,7 s (Alpine) y
  24 s (Debian).
- **Fallos de página anónima:** ×0,45.
- **Memoria disponible:** 30 MiB más que Alpine.

## Antes y después

Cada arreglo vuelve a pasar por `scripts/linea_base.py` en la misma máquina.
La cifra con KVM sale en la siguiente suite completa de la CI.

| Arreglo | Medida | Antes | Después | Mejor Linux |
|---|---|---|---|---|
| El `write` despierta al lector de la tubería (TEST 4937), TCG | tubería: 1 byte de ida y vuelta | 10,0 ms | 25,1 µs | 83,2 µs |
| Lo mismo con KVM (run 47232773662) | tubería: 1 byte de ida y vuelta | 10,0 ms (×511) | 83,7 µs (×4,8) | 17,5 µs |
| Reloj interpolado con el TSC (TEST 4938), TCG | paso real de `CLOCK_MONOTONIC` | 10 ms | 1,4 µs (×20) | 67 ns |
| Lo mismo con KVM (run 47241759999) | paso real de `CLOCK_MONOTONIC` | 10 ms (×500000) | 260 ns (×11,3) | 23 ns |
| vDSO (`AT_SYSINFO_EHDR`), KVM, EPYC 9V74 (run 47568932157) | paso real de `CLOCK_MONOTONIC` | 130 ns (×6,5, run 47563724927) | 30 ns (×1,5) | 20 ns |
| ext2 vuelca los bloques sucios a los 5 s (TEST 4941), KVM (run 47279841145) | crear y borrar un fichero vacío | 2,7 ms (×216) | 11,3 µs (×2,6) | Alpine en el mismo runner |
| Lo mismo | escribir 16 MiB + `fsync` | 42,3 MB/s | 63,1 MB/s | — |
| `CPUID` fuera de los caminos calientes, KVM, AMD EPYC (run 47438716734) | `fork` + `waitpid` y un hilo, sin trazas | — | 59,6 µs y 18,7 µs | 79,6 µs y 27,4 µs (Alpine) |
| Caché de bloques de RAM/16 y caché de rutas, KVM, AMD EPYC (run 47452380016; antes, run 47438716734) | releer 16 MiB en caché | 166 MB/s (×135) | 8452 MB/s (×2,6) | 22 374 MB/s (Alpine) |
| Lo mismo | `open` + `close`; `stat` | 3,3 µs; 1,7 µs | 1,2 µs; 697 ns | 1,6 µs; 928 ns (Alpine) |
| La tubería sondea antes de dormir, KVM, Intel Xeon 6975P-C (run 47465202260) | tubería: 1 byte de ida y vuelta | 26,1 µs (×1,1) | 4,3 µs (×0,20) | 21,4 µs (Alpine) |

Las cifras de estas seis últimas filas salen del `CHANGELOG.md` ([Sin
publicar]), donde está el detalle de cada cambio.

**Reloj.** `CLOCK_MONOTONIC` y `CLOCK_REALTIME` son el tick del PIT más los
nanosegundos que el TSC ha contado desde ese tick (`pit::monotonic_ns`). Un
contador de secuencia en `pit_tick` hace coherente la pareja tick/TSC desde
cualquier CPU, y un máximo atómico impide que el reloj retroceda. El paso que
quedaba (1,4 µs con TCG) era el coste de la syscall misma: Linux lee el reloj
en el vDSO, sin entrar al núcleo. Desde la 2.2.0 Portix también tiene vDSO
(`kernel/src/time/vdso.rs`, mismo cálculo en Ring 3). Con el reloj fino
también se mide mejor el resto: el ±3 % de cuantización desaparece.
Ojo al comparar las filas de KVM entre runs: la CI no siempre cae en la misma
CPU (run 47232773662: AMD EPYC 9V45; run 47241759999: Intel Xeon 6975P-C), y
en el segundo `fork`+`waitpid`, hilos y crear/borrar salieron más lentos
(6,5 ms, 10,0 ms y 4,9 ms frente a 4,2, 6,5 y 2,8). Con TCG, en la misma
máquina, esas tres medidas no empeoraron con el reloj nuevo (×0,77 → ×0,67,
×3,2 → ×2,7 y ×7,0 → ×6,4). Que valgan casi un tick apunta a esperas que
duermen hasta el siguiente tick de 10 ms: es lo próximo que hay que medir.

**Tubería.** El lector que encuentra la tubería vacía se inscribe en ella. Si
puede repetir la llamada, queda `Blocked` y cede la CPU; si no hay a quién
cederla, espera en `hlt` inscrito por CPU. El `write` lo pone `Ready` o le
manda una IPI a su CPU. En la misma CPU, cada salto es ahora un cambio de
contexto directo. Con TCG Portix queda por delante de los dos Linux (×0,30),
porque su cambio de contexto hace menos trabajo. Las copias van en bloque, con
un solo cerrojo por llamada. Las demás medidas de esa pasada no se movieron
más allá del ±10 % habitual.

Con KVM la ida y vuelta tarda más que con TCG (83,7 µs frente a 25,1 µs). Lo
que es barato en TCG y caro con KVM son las salidas de la VM, y cada cambio de
contexto de Portix escribe trazas por la serie, a una salida por byte. Es la
sospecha principal, sin verificar: hay que contar las salidas de la VM por ida
y vuelta antes de tocar nada.

## Por qué con KVM va más lento que con TCG (medido)

Con KVM, `fork`, los hilos, crear/borrar y `fsync` salen peor que con TCG, al
revés de lo esperable. `linea_base.py --accesos` traza con QEMU cada acceso a
un dispositivo emulado (`memory_region_ops_read/write`) y lo reparte por
medida: con KVM cada uno es una salida de la VM al proceso de QEMU. Accesos
por operación (TCG, misma imagen que el run 47241759999), y el coste de cada
uno que sale de dividir el tiempo con KVM de ese run entre ellos:

| Medida | Accesos por operación | De qué | Con KVM | µs por acceso |
|---|---|---|---|---|
| `fork` + `_exit` + `waitpid` | 287 | UART (consola serie) | 6,5 ms | 23 |
| `pthread_create` + `join` | 402 | UART | 10,0 ms | 25 |
| `fork` + `execve` + `waitpid` | 474 | UART | 9,6 ms | 20 |
| crear y borrar un fichero | 255 | disco IDE (órdenes DMA) | 4,9 ms | 19 |
| escribir 64 KiB + `fsync` | 164 | disco IDE | 2,7 ms | 17 |
| tubería: ida y vuelta | 2 | UART | 69 µs | — |
| `open`, `stat`, `read`, fallo de página | 0 | — | — | — |

Cada salida cuesta unos 20 µs en la CI: el KVM de GitHub corre dentro de otra
máquina virtual (virtualización anidada). En KVM sobre hierro serían 1-2 µs, y
con TCG el acceso es una llamada a función. Eso explica las filas de KVM:

- **`fork`, hilos y `execve`: las trazas del núcleo por la consola serie.**
  Cada `fork` escribe unos 280 bytes (`[FORK] parent PID=…`, `PROC: exit …`,
  `[R3] SYS_EXIT called`, dos `SCHED[…]`) y cada hilo unos 400 (`[T-005] hilo
  …`, `PROC: exit …`, `SCHED[…]`). Cada byte es un `outb` al UART, y el
  `outb` no se agrupa (`rep outsb` sale igual, byte a byte). No hay espera al
  tick: con TCG las tres medidas van por debajo de 1 ms.
- **Crear/borrar y `fsync`: las órdenes al disco.** Cada operación del
  sistema de ficheros vuelca sus bloques al terminar (unas 8 órdenes DMA por
  operación, ~16 accesos cada una). Linux no escribe nada al crear y borrar un
  fichero: lo deja en la caché y lo vuelca después.
- **La tubería** casi no toca dispositivos emulados en QEMU; lo que queda
  (69 µs frente a 18 µs con TCG) debe de ser el LAPIC (IPI y fin de
  interrupción), que KVM atiende en el núcleo y esta traza no ve.

### Con y sin trazas de procesos (TCG, medido)

`/proc/sys/portix/process_traces` (1 por defecto) a 0 deja las trazas de
procesos (`[FORK]`, `PROC: exit`, `[R3] SYS_EXIT`, `SCHED[…]`, `[T-005]`,
`[SYMS]`) sólo en `dmesg`. `linea_base.py` mide las dos variantes con la
misma imagen (`portix` y `portix-no-traces`). Con TCG, en una misma
ejecución:

| Medida | Portix | Portix sin trazas | Bytes de serie por operación |
|---|---|---|---|
| `fork` + `_exit` + `waitpid` | 1,1 ms | 727 µs | 247 → 0 |
| `fork` + `execve` + `waitpid` | 20,0 ms | 19,4 ms | 321 → 0 |
| `pthread_create` + `join` | 711 µs | 205 µs | 374 → 0 |
| tubería: ida y vuelta | 21,1 µs | 19,3 µs | 0 → 0 |
| el resto | igual (dentro de ±12 %, ruido) | | 0 |

En total, la serie durante `px-bench` baja de 1 165 941 bytes a 1 807. Con
TCG un byte por el UART es barato. `fork`+`execve` apenas cambia: su coste
está en cargar el ELF, no en la serie.

Con KVM cada byte es una salida de la VM, y ahí está la diferencia. CI, run
47253454655, AMD EPYC 9V74 (otra CPU que la del run 47241759999, así que sus
cifras no se comparan una a una con las de arriba):

| Medida | Portix | Portix sin trazas | Alpine 3.25 | Debian 13 | Portix / mejor Linux | Sin trazas / mejor Linux |
|---|---|---|---|---|---|---|
| `fork` + `_exit` + `waitpid` | 4,6 ms | 138 µs | 81,9 µs | 96,7 µs | ×56,6 | ×1,7 |
| `fork` + `execve` + `waitpid` | 6,7 ms | 928 µs | 514 µs | 538 µs | ×13,0 | ×1,8 |
| `pthread_create` + `join` | 6,7 ms | 165 µs | 27,5 µs | 33,6 µs | ×242 | ×6,0 |
| crear y borrar un fichero | 2,7 ms | 2,7 ms | 11,4 µs | 13,6 µs | ×239 | ×236 |
| tubería: ida y vuelta | 80,8 µs | 80,5 µs | 17,3 µs | 19,0 µs | ×4,7 | ×4,7 |

Las trazas eran prácticamente todo el coste de `fork` y de los hilos con
KVM. Lo que queda (crear/borrar, `fsync`, la tubería) es el disco IDE y el
LAPIC, como se explica arriba.

### Consola por virtio-console (TCG, medido)

Desde la TEST 4940 la consola del núcleo sale por un virtio-console cuando
QEMU lo ofrece (`scripts/qemu_console.py`): las trazas son las mismas, pero
van en una notificación por línea en vez de una salida de la VM por byte. Con
virtio activo, el UART sólo se lee una vez por tick si está vacío (antes, en
cada vuelta de los bucles de lectura). `linea_base.py --accesos` separa ahora
las fases por la hora de llegada de cada línea `BANCO`. Las notificaciones
virtio no salen en la traza: QEMU las atiende por ioeventfd y, con KVM, no
llegan al proceso de QEMU.

Las cifras de TCG de abajo se tomaron con la consola en la `virtconsole` del
puerto 0 (`6c9e77c`). Ahora va por un `virtserialport` en el puerto 1, porque
QEMU descarta lo que envía una virtconsole cuando el anfitrión no lee a
tiempo. El camino por línea es el mismo (un slot y una notificación). Las de
KVM, al final de la sección, ya son con el virtserialport.

Accesos a dispositivos por operación con las trazas encendidas, con TCG:

| Medida | UART (run 47241759999) | virtio-console | De qué queda |
|---|---|---|---|
| `fork` + `_exit` + `waitpid` | 287 | 0,3 | LAPIC, PIC |
| `pthread_create` + `join` | 402 | 0,1 | — |
| `fork` + `execve` + `waitpid` | 474 | 7,4 | LAPIC, PIC, UART, IDE |
| tubería: ida y vuelta | 2 (UART) | 0 de UART | LAPIC |
| crear y borrar un fichero | 255 | 250 | disco IDE |

Tiempos con TCG, mismas trazas (247 bytes por `fork`), antes (`lb9`) y después:

| Medida | Portix, UART | Portix, virtio | Sin trazas, virtio |
|---|---|---|---|
| `fork` + `_exit` + `waitpid` | 1,1 ms | 927 µs | 705 µs |
| `pthread_create` + `join` | 711 µs | 334 µs | 204 µs |
| `fork` + `execve` + `waitpid` | 20,0 ms | 19,0 ms | 19,1 ms |
| tubería: ida y vuelta | 21,1 µs | 17,9 µs | 19,2 µs |
| arranque hasta la consola | 1,5 s | 1,0 s | 1,0 s |

Con TCG un byte por el UART es barato, así que la diferencia de verdad está en
KVM, donde cada acceso eliminado ahorra ~20 µs en la CI.

Con KVM (CI, run 47270310073, `5248a2f`, virtserialport; AMD EPYC 7763, otra
CPU que la del run 47253454655, así que el «antes» es orientativo):

| Medida | Portix, UART (47253454655) | Portix, virtio | Sin trazas, virtio | Alpine 3.25 | Portix / Alpine |
|---|---|---|---|---|---|
| `fork` + `_exit` + `waitpid` | 4,6 ms | 240 µs | 140 µs | 113 µs | ×2,1 |
| `fork` + `execve` + `waitpid` | 6,7 ms | 1,3 ms | 1,0 ms | 632 µs | ×2,0 |
| `pthread_create` + `join` | 6,7 ms | 273 µs | 89 µs | 37,6 µs | ×7,3 |
| crear y borrar un fichero | 2,7 ms | 3,0 ms | 2,9 ms | 14,9 µs | ×205 |
| tubería: ida y vuelta | 80,8 µs | 68,5 µs | 90,9 µs | 22,3 µs | ×3,1 |
| escribir 16 MiB + `fsync` | 34,0 MB/s | 42,3 MB/s | 39,5 MB/s | 722 MB/s | ×17,1 |
| arranque hasta la consola | — | 1,8 s | 1,7 s | 4,9 s | ×0,37 |

Con las trazas encendidas, `fork` pasa de 4,6 ms a 240 µs (÷19) y un hilo de
6,7 ms a 273 µs (÷25). Lo que queda entre «Portix» y «sin trazas» (100 µs por
`fork`, 184 µs por hilo) son unas pocas notificaciones por línea (cada una,
otra salida de la VM) y el formateo de las trazas. En `perfil_kvm.py`, la
serie baja a lecturas del LSR (1 635 en todo `test_posix`, una por tick con el
UART vacío). Lo que manda ahora es lo mismo que sin trazas: el disco IDE
(crear/borrar, `fsync`) y el LAPIC (la tubería).

## Límites de la medida

- **Trazas serie de Portix.** Durante `px-bench`, Portix escribe 1,2 MB de
  trazas por la serie (`PROC:`, `[FORK]`, `[T-005]`, `SCHED[…]` por cada
  proceso e hilo); los Linux no escriben nada. Esas trazas forman parte de
  Portix tal como se distribuye y la suite depende de ellas, así que cuentan
  en sus cifras. Con el UART, con KVM cada byte era una salida de la VM;
  desde la TEST 4940 salen por virtio-console, una notificación por línea.
  La columna «Portix sin trazas» mide lo mismo con `process_traces` a 0.
- **Memoria.** El `/proc/meminfo` de Portix sólo cuenta la reserva de marcos de
  usuario; la memoria del núcleo no aparece (pendiente: T-087 en `docs/plan/TICKETS.md`).
  `MemAvailable` sí es comparable: lo que pueden usar los programas de los
  512 MiB.
- **Arranque.** Mide hasta que la consola acepta órdenes. Portix sigue con
  DHCP y SLAAC después; Debian, con algunos servicios.
- **Sistema de ficheros.** Los Linux escriben en un ext2 con el controlador
  ext4 de Linux y Portix, en su raíz ext2: es el mismo formato, en el mismo
  controlador IDE, con un núcleo distinto.
- **Fuera por ahora:** la compilación con gcc y el servidor HTTP del ROADMAP.
  Ninguna de las dos imágenes de Linux trae gcc sin red, y medirlo exige
  instalar el mismo gcc en los tres sistemas. Quedan para la segunda fase.
