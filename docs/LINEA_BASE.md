# Línea base de rendimiento: Portix frente a Alpine y Debian

Primera medida antes de optimizar nada (ROADMAP, «Banco de pruebas y línea
base»). La regla es la de `PENDIENTES.md`: sólo se optimiza lo que esta tabla
señale, y cada cambio trae la cifra de antes y la de después.

## Cómo se mide

`python3 scripts/linea_base.py` arranca los tres sistemas uno tras otro en la
**misma máquina virtual**:

- QEMU `pc` con 512 MiB y 2 vCPU, disco IDE, e1000 con red de usuario y consola
  serie;
- KVM si el anfitrión lo tiene (`-cpu host`) y TCG si no (`--accel tcg` lo
  fuerza).

En los tres corre el **mismo binario estático**, `px-banco`
(`userland/c_linux/px-banco.c`, ABI de Linux). El script lo compila con el gcc
del anfitrión y comprueba su SHA-256 dentro de Alpine y Debian. No va en la
imagen de Portix (T-029): Portix lo descarga del anfitrión con `curl` y lo
ejecuta desde `/root`.

| | Portix | Alpine | Debian |
|---|---|---|---|
| Imagen | `build/dist/portix.img` | `alpine-virt-3.25.0` (ISO, SHA-256 fijada) | `debian-13-nocloud-amd64-20261130-2678` (SHA-512 fijada) |
| De dónde sale `px-banco` | HTTP del anfitrión → `/root` | disco ext2 aparte (IDE) | disco ext2 aparte (IDE) |
| Dónde escribe la prueba de E/S | su raíz ext2 (IDE) | ese disco ext2 (controlador ext4 de Linux) | ese disco ext2 (controlador ext4 de Linux) |

Debian se prepara una vez con `debugfs`, sin montar nada: se enmascara el
asistente de primer arranque y la consola serie entra como root. Alpine entra
como root sin contraseña, y Portix arranca ya en una consola de root.

Cada medida de `px-banco` repite su operación durante 300 ms, cinco veces, y da
la **mediana** del coste por operación (o de MB/s). Fuera de `px-banco` se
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
lo mismo. La tabla con KVM, más cercana al hierro, sale en cada suite completa
de la CI.

### KVM

Pendiente del primer run de la CI con este script; se copiará aquí.

## Lo que señala

Ordenado por lo que pesa. Cada causa sale de leer el código, no de suponerla:

1. **Una tubería tarda un tick entero en despertar al lector (×102).** Un
   `read` bloqueado en una tubería vacía da vueltas con
   `wait_hlt_preemptible()` (`syscall/mod.rs`, `FdType::PipeRead`): no hay cola
   de espera, y el `write` del otro extremo no lo despierta. Lo despierta el
   siguiente tick de 10 ms, así que cada ida y vuelta cuesta exactamente
   10,0 ms. Afecta a toda tubería de shell, a `make -j` (jobserver) y a los
   compiladores que hablan por tuberías. Además, la tubería se copia byte a
   byte (`pipe_read_byte`, trozos de 128 bytes).
2. **El reloj avanza a saltos de 10 ms y dice que tiene 1 ns.**
   `CLOCK_MONOTONIC` y `CLOCK_REALTIME` salen de los ticks del PIT
   (`sys_clock_gettime`). El `clock_getres` del ABI de Linux (llamada 229)
   declara 1 ns; el nativo dice, con razón, 10 ms. Es otra respuesta falsa como
   las de la limpieza: un programa que mide (JVM, Go, Python, DOOM) ve el
   tiempo quieto y luego saltar 10 ms. El núcleo ya calibra el TSC
   (`pit::tsc_hz_estimate`), así que hay con qué interpolar. También limita
   estas medidas: por eso cada una dura 300 ms (±3 % de cuantización).
3. **Releer un fichero que está en la caché va 12 veces más lento**, y abrir,
   `stat` y crear/borrar, de 6 a 7,5 veces. Hay que perfilar el camino de VFS
   y ext2 (búsqueda de rutas, caché de bloques, copia a usuario) antes de tocar
   nada.
4. **`fork` + `execve`, ×4,8.** El `fork` solo es más rápido que en Linux
   (×0,70), así que el coste está en `execve`: carga del ELF y mapeo. Las
   trazas serie de cada proceso nuevo también cuentan (ver abajo).
5. **Syscall vacía, ×3,9, y `read` de /dev/zero, ×3,4.** Es el coste fijo de
   entrar y salir del núcleo: el cerrojo grande, la entrega de señales y los
   puntos seguros del planificador en cada vuelta.
6. **Hilos, ×2,7. Escritura con `fsync`, ×2,6.**

Donde Portix va por delante:

- **Arranque:** 1 s hasta la consola, frente a 20 s (Alpine, OpenRC) y 42 s
  (Debian, systemd).
- **`fork`** (×0,70) y **fallos de página anónima** (×0,62).
- **Memoria disponible** (×0,95, es decir, 23 MiB más que Alpine).

## Límites de la medida

- **Trazas serie de Portix.** Durante `px-banco`, Portix escribe 1,2 MB de
  trazas por la serie (`PROC:`, `[FORK]`, `[T-005]`, `SCHED[…]` por cada
  proceso e hilo); los Linux no escriben nada. Esas trazas forman parte de
  Portix tal como se distribuye y la suite depende de ellas, así que cuentan
  en sus cifras. Con KVM cada byte por el puerto serie es una salida de la VM.
- **Memoria.** El `/proc/meminfo` de Portix sólo cuenta la reserva de marcos de
  usuario; la memoria del núcleo no aparece (pendiente en `PENDIENTES.md`).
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
