# DEFECTO-25 · Despertares perdidos en la espera de hijos y tuberías (familia de silencios de builds pesadas)

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

**Fecha:** 16-11-2026 · **Estado:** ABIERTO, causa raíz acotada por forensia
**Herramientas:** `scripts/forensia.py` (volcado QMP), pilas de kernel por proceso
**Corrida:** sonda Fase C v21, paso 3 (`compilar_ecosistema.sh`), kernel `d0dbe7f`

## Síntoma

Durante la compilación pesada del ecosistema (cmake/ninja/g++ dentro del
invitado) la CPU se queda **ociosa durante minutos** con el build parado. Es
la firma histórica de la «familia de deadlocks» que costó las corridas v7-v19
y que se había atribuido a variantes sueltas (T-049, waitpid, epoll, TLB).

## Qué se midió (forensia sobre la corrida v21 viva)

1. **Estancamiento 1** — `ninja` (pid 91) bloqueado dentro de `sys_write` con
   su pila de kernel apuntando a `PIPE_TABLE`: escribiendo en una tubería
   llena cuyo lector no drena. El escritor hace spin con
   `wait_hlt_preemptible()` y re-chequea por tick (tope de 10 min), así que
   la parada larga exige que el lector exista y jamás consuma (espera
   circular con `waitpid`) o que el despertar tarde minutos.
2. **Estancamiento 2** (tras reanudarse el 1 por sí solo) — `ninja` (pid 150)
   dormido en `sys_ppoll` → `poll_comun` con plazo infinito; su hijo
   `/bin/sh` (pid 151) **BLOQ sin hijos propios** (el compilador ya no
   existe); `cmake` (pid 152) dormido en `epoll_wait` (EPOLL_TABLE) y otro
   `cmake` (pid 153) en espera de hijo. Las dos CPUs en HLT con RIP fijo en
   `wait_hlt_preemptible`, PIT avanzando con normalidad (500 ticks / 5 s).
3. Los buffers de `PIPE_TABLE` conservaban salidas de pipelines terminados
   (`cmake --version | head`, salida `readelf -d`) — solo residuos, no datos
   atascados; el estado útil eran los marcos de pila.

## Causa raíz (acotada)

`poll_comun` re-chequea por tick (no es un lost-wakeup estricto), así que el
colgado exige que la **condición de salida del poll jamás se haga verdadera**.
Para el fd de lectura de tubería `check_fd_poll` reporta `POLLHUP` solo si
`writers == 0`. Si el proceso que debería cerrar el extremo de escritura sigue
contado como escritor (o si el evento que ninja espera —fin del hijo, datos en
la tubería de captura— no llega), el poll es infinito por construcción.

Observaciones conexas del código, sin reproducir todavía:

- `pipe_close_reader`/`pipe_close_writer` (mod.rs:387/402) **no despiertan a
  nadie**: ni a lectores/escritores dormidos ni a los que hacen poll. Los
  caminos de stream hacen spin por tick, así que sobreviven, pero cualquier
  espera que apueste por despertar (epoll, signalfd, waitpid) no recibe nada
  al cerrarse un extremo.
- `pipe_retain` solo se llama desde `fifo_open`; la copia de fork (mod.rs:3868)
  sí incrementa contadores a mano. Los desajustes entre copia manual, cierre
  y exec son candidatos a fuga de `readers`/`writers` (un escritor fugado
  impide el `POLLHUP` para siempre).
- El escenario de trabajo de ninja es: `posix_spawn` (CLONE_VFORK tratado como
  fork COW) + tubería de captura por job + `ppoll`/`epoll` sobre la salida y
  SIGCHLD. Cualquier perdida de despertar en esa cadena produce exactamente
  estos cuadros.

## Reproducción mínima (en preparación)

Cuatro pruebas C cortas ejecutadas dentro del invitado con plazo:

1. `flood | head -n 1` — escritor inmenso, lector que se sale: debe morir por
   SIGPIPE/EPIPE, no quedarse.
2. fork + hijo que escribe y sale + `poll(POLLIN|POLLHUP)` del padre sobre la
   tubería: el poll debe retornar con HUP.
3. fork + hijo que sale de inmediato + `waitpid` con plazo: no debe colgarse.
4. `posix_spawn` con `file_actions` + espera: no debe colgarse.

La primera que cuelgue identifica el camino exacto; el arreglo se cierra con
la prueba pasando y con la sonda del paso 3 completándose.

## Cierre (criterio)

- Las 4 pruebas pasan en bucle (>= 50 iteraciones) sin plazo agotado.
- `compilar_ecosistema.sh` completa su paso 3 sin silencios de más de 2 min.
- Regresión: la suite 3860 no pierde pruebas.

## Resultado de las pruebas (ejecucion del arnes, imagen eco_work_v12.img, -smp 2)

`scripts/sonda_wakeup_repro.py` ejecuta siete pruebas: ademas de t1-t4, dos pruebas con
retardo que ejercitan el camino dormido -> despertar (el de los `ppoll` de ninja):

5. `t5_waitdormir.c`: 30 iteraciones de `fork` + hijo que sale tras `usleep(250 ms)` +
   `waitpid` del padre. Marca `T5-WAITDORMIR-OK`.
6. `t6_polldormir.c`: 30 iteraciones de tuberia que se llena tras un retardo: `poll` con
   plazo infinito hasta POLLIN, drenado, y segundo `poll` que exige POLLHUP con el escritor
   muerto (valida el decremento de `writers` y la entrega de POLLHUP). Marca `T6-POLLDORMIR-OK`.
7. Repeticiones de t5/t6.

Resultado: **las siete pruebas pasan de forma determinista** (t5/t6 con 60 iteraciones
cada una sumando la repeticion). fork, exit, publicacion de zombi, waitpid (inmediato y con
retardo), poll con preparacion diferida, POLLHUP tras drenar y EPIPE funcionan aisladamente.
Los dos "cuelgues" de las primeras ejecuciones del arnes eran **artefactos del propio
arnes** (t2/t3 no se compilaban con el gcc-13/newlib del toolchain portix; con el gcc-14 de
glibc compilan y corren).

Diagnostico corregido:

- El fallo NO es determinista de un camino aislado: es la **carrera intermitente de la
  familia T-049/T-027** (perdida de despertar en multicore, misma firma que el TLB rancio)
  que solo se manifiesta bajo la carga sostenida del build (miles de fork/exec/poll por
  minuto durante minutos).
- Mecanismo agravante real confirmado en el codigo: `pipe_close_reader/writer` no despiertan
  a los durmientes (queda enmascarado porque `poll_comun` re-muestrea por tic y el escritor
  de `sys_write` tiene tope de ticks).
- **Hipotesis fuerte para el cuelgue de ninja**: una **fuga del extremo de escritura** de su
  tuberia de trabajos (una copia de fd heredada/retenida en un proceso que ya no la usa)
  mantendria `writers > 0` para siempre: sin POLLHUP, sin datos, `poll` infinito por
  diseno. Verificacion pendiente: inspeccionar los contadores de `PIPE_TABLE` en pleno
  cuelgue (el `fd=0 events=0x21` del `ppoll` de ninja es su tuberia de trabajos).
- El camino operativo: sonda v22 con instrumentacion y **auto-rescate** (el `tail -c 1` ya
  habia demostrado despertar al atascado); cada cuelgue que ocurra se captura con forensia
  viva y el build continua.

## CAUSA RAIZ CONFIRMADA EN VIVO (sonda v22, atasco a los ~90 min del build)

Vuelco forense de un atasco real capturado con la sonda v22 (HMP `x` virtual, resolucion
de simbolos con `nm`):

| Proceso | Estado | Pila resuelta |
|---|---|---|
| ninja (96) | EXEC, girando | `syscall_entry -> linux_syscall_dispatch -> sys_write+0x809 -> wait_hlt_preemptible` escribiendo en `PIPE_TABLE` slot 2 |
| cmake (82) | BLOQ | `syscall_entry -> linux_syscall_dispatch -> sys_linux_epoll_wait -> epoll_wait_impl+0x4c4 -> wait_hlt_preemptible` |
| CPU0 idle | HLT | `sys_exit -> process_exit_trampoline -> wake_blocked -> pick_next_ready` (sin trabajo listo) |

Estado de la tuberia (slot 2 de `PIPE_TABLE`, base `0xffffffff80553048`, stride `0x1040`):

- buffer = salida de ninja (`[1/2] /usr/bin/x86_64-linux-gnu-g++-14 -v -o CMakeF...`)
- `count = 0x1000` (4096/4096, **LENA**), `readers = 1`, `writers = 2`
- demas slots sanos (slot 0 count=1 r=1 w=1; slot 1 count=0 r=1 w=1)

Secuencia del cuelgue (retroceso de presion en cadena):

1. ninja escribe su salida en la tuberia; la tuberia se LLENA.
2. ninja queda girando en el spin de `sys_write` (`wait_hlt_preemptible`) esperando hueco.
3. cmake deberia ver la tuberia legible via `epoll_wait`, leer y drenar: **pero duerme en
   `epoll_wait_impl` con la tuberia YA legible**. La notificacion de preparacion se perdio
   (carrera comprobar -> dormir en multicore, misma familia que T-049/T-027).
4. Sin drenaje, la tuberia nunca hueca: atasco permanente (90+ min observados).

Por que las pruebas minimas no lo veian: `poll` (`poll_comun`) re-muestrea el estado del
descriptor cada tic y es inmune; **el camino roto es `epoll`**, que duerme a la espera de un
evento explicito. Las pruebas t2/t6 usan `poll`; ninguna usaba `epoll`. (Anadido posterior:
t7_epolldormir.c cubre exactamente este camino.)

Mecanismos secundarios observados (reales, enmascarados por el principal):

- `pipe_close_reader/writer` no despiertan a los durmientes.
- El tope de ticks del spin de `sys_write` (`TOPE_BLOQUEO_TICKS`) no llego a actuar en 90 min
  (o no cubre este caso): el escritor no recupera el control.

## Direccion del arreglo (nucleo)

1. `epoll_wait_impl`: re-verificar la preparacion de cada descriptor DESPUES de encolarse
   como durmiente (misma seccion critica), o re-muestrear por tic como `poll_comun`.
2. `pipe_write_byte`/`pipe_read_byte`: despertar a los observadores de `epoll` (y no solo a
   lectores/escritores directos) al cambiar la disponibilidad.
3. `pipe_close_reader/writer`: despertar a durmientes (defensivo).

## CIERRE (25-11-2026)

Arreglo aplicado (`de62ac6`, reafirmado en `f076e31`): `epoll_wait_impl` deja de
aparcarse en `Blocked` alrededor del `hlt` y adopta el patron inmune de `poll_comun`
(giro `Running` con re-muestreo por tic). Verificacion:

- `t7_epolldormir.c`: colgaba en <10 iteraciones sobre el kernel roto; con el arreglo,
  60 iteraciones limpias (2 tandas de 30). T1-T6 sin regresiones.
- **Certificacion completa: TOTAL 3860 | PASSED 3860 | FAILED 0** sobre `portix.img`
  regenerado con el kernel fijo (build.py, 25-11-2026).
- Un rescate generico de esperas en `pick_next_ready` (para el huerfano
  `Running`-sin-CPU del atasco de ninja) produjo regresiones en control de trabajos,
  SMP (T-025 E3c) y la cascada T-015/T-028: RETIRADO (`f076e31`). El camino del
  huerfano de conmutacion incompleta queda como riesgo residual de la familia
  intermitente (TICKETS), pendiente de un diseno quirurgico.
- Los fallos del cluster T-015/T-028 en las pasadas intermedias eran del anfitrian:
  rustup sin toolchain por defecto (`rustup default nightly` lo resolvio); no son del
  nucleo.

Nota operativa: el kernel se instala en las imagenes con
`dd if=build/kernel.bin of=<img> bs=512 seek=68 conv=notrunc` (el cargador lee el
kernel RAW en LBA 68); `build.py` regenera imagenes base completas cuando hace falta.
