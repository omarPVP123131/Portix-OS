# Hito 2 / Fase C — Estado

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

> **Estado final (2026-11-28): Hito 2 CERRADO en v2.0.0.** Sonda
> `scripts/sonda_ecosistema_gui_linux.py` 8/8 y recertificación 3860/3860.
> Este documento conserva el registro de trabajo del hito; las menciones a
> pasos «en curso» o pendientes describen el estado de su fecha.

Última actualización: 2026-11-20 22:15 (America/Mexico_City).
Rama: `hito2-ecosistema-reintegracion`.

## Qué se perdió y qué se recuperó

El sandbox se reinició el 2026-11-19: se perdieron el toolchain, las imágenes y
los parches sin commitear. El repositorio quedó en `999667f`. Todo se ha
reconstruido desde cero:

| Elemento | Estado |
|---|---|
| Toolchain (Rust nightly + `rust-src`, nasm, QEMU, mtools, e2fsprogs) | **reinstalado** (`/home/user/entorno.sh`) |
| Los 5 parches de la Fase C | **reintegrados y commiteados** (ver abajo) |
| Imagen de pruebas | **regenerada** con `scripts/diag/preparar_imagen.sh /var/tmp/portix_qt.img` (SDK inyectado, sondas y fuentes MiniQt) |
| Plan anti-pérdida | `docs/HITO2_FASE_C_PLAN_ESTRICTO.md` |

## Commits de la sesión

```
3897bd8  diag: sonda p_oom valida OOM con SIGKILL tras tocar 448 MiB (libres=0)
3e3ce18  diag: AUTOMOC exige moc+compilacion+enlace+binario; --ninja-jobs; hito MINIQT-AUTOMOC-OK
d671a60  diag: sondas p_clone_tid y p_rwlock_fork, runner verifica PID principal
2ee2a54  OOM: acceso valido sin marcos termina en SIGKILL, no en SIGSEGV falso
0c5c1d6  clone: CHILD_SETTID en el hijo, no en el padre; TLS y CLEARTID correctos   <- ARREGLO del atasco
95cdea8  Fase C: aplicar modo no bloqueante a socketpair y tuberias anonimas
4c5bbac  Fase C: exigir procesos moc y ninja exitosos en prueba AUTOMOC
7fd3621  (cadena anterior de reintegración: SDK, epoll/poll, señales, futex)
183af2e … 999667f  (base) — ver git log para el detalle histórico
```

Kernel actual: **3,432,088 B** (6,704 sectores). `build.py --no-run --no-vm
--no-iso` completo con rc 0 y stage2 convergido; margen amplio en la ranura de
8,124 sectores (4,159,488 B).

## Estado al 2026-11-22 — Pendiente 1 CERRADO (3 defectos nuevos corregidos)

**Pruebas rigurosas de pipes/socketpair ejecutadas en Linux y Portix con PASS
completo.** Nuevas sondas `scripts/diag/p_tuberia3.c` (7 casos `[T-P3-1..7]`:
capacidad+EAGAIN, integridad de 100 000 B con parciales de 7 B, SIGPIPE ×3,
flags compartidos `dup`/`fork`, `FD_CLOEXEC` con exec real) y
`scripts/diag/p_sendto.c` (6 casos `[T-SND-1..6]`: longitud cero, 256 KiB con
conteo exacto desde el hijo, `MSG_NOSIGNAL`, SIGPIPE+EPIPE, llenar-hasta-EAGAIN
con `MSG_DONTWAIT`, recepción `MSG_DONTWAIT`). Linux 7/7 y 6/6; Portix 7/7 y
6/6 (`prueba_tuberia.py`, una sesión por sonda).

La observación inicial en Portix destapó **tres defectos, todos cerrados**:

1. **Defecto 13** — `sys_sendto` incumplía POSIX (longitud 0 → EFAULT, flags
   ignorados: sin SIGPIPE/`MSG_NOSIGNAL`, `MSG_DONTWAIT`/`O_NONBLOCK` sin
   efecto con espera muda de 10 min, cuenta por trozo de 128 que perdía
   parciales). Arreglado replicando la semántica de `sys_write`.
2. **Defecto 14** — `read`/`recv` en el hijo de `fork` devolvían -EFAULT:
   `is_user_range_writable` rechazaba las páginas COW en vez de romper la
   copia. Arreglado con `handle_cow_fault` en la propia validación.
3. **Defecto 15** — auto-deadlock del cerrojo de `futex::TABLA` (el tic del PIT
   reentraba `destrabar_sin_plazo` sobre el lock tomado por el propio hilo
   interrumpido). Cerrado con `lock_irqsave` en las 8 adquisiciones. Hallado
   por la regresión 503/87 (sistema congelado verificado por QMP: CPU0 en el
   `cmpxchgb` del lock, CPU1 ociosa) — probable explicación de atascos previos
   intermitentes.

Las trazas temporales `[ATASCO]`/`[EXEC-F]` ya están retiradas del núcleo.
En curso: regresión 503/87 en dos pasadas consecutivas con este kernel.

### Pendiente inmediato (siguiente turno)

1. ~~Pruebas rigurosas de pipes/socketpair~~ **HECHO** (ver arriba).
2. Regresiones y suites 503/87 en dos pasadas consecutivas con informe y slot
   (pasada 1 en curso con el fix de futex; pasada 2 a continuación).
3. ~~Retirar las trazas `[ATASCO]`/`[EXEC-F]`~~ **HECHO**.
4. Commit final + bundle a Drive (regla 7 del plan).

## Estado al 2026-11-20 noche — AUTOMOC CERRADO

**Hito logrado con ejecución real: `[MINIQT-AUTOMOC-OK]`.** El runner reforzado
exige moc en el build final, compilación explícita, enlace y ejecución del
binario. Resultado de la corrida `-j1` (evidencia `miniqt_automoc_ok_j1.log`):

```
[MINIQT-BUILD] fin=True dt=145s   (moc PID 133 code=0, AutoMoc completo)
[5/5] : && /usr/bin/c++ … -o miniqt /usr/lib/x86_64-linux-gnu/libQt6Core.so.6.8.2
[MINIQT-RUN] fin=True codigo=0    «objeto con Q_OBJECT creado y senal emitida»
[MINIQT] moc_build=True autogen=True compilacion=True enlace=True ninja_rc0=True binario=True
[MINIQT-AUTOMOC-OK]  total 230s
```

La corrida `-j2` posterior también cerró completa (227 s). Causa raíz del
atasco previo: `CLONE_CHILD_SETTID` escribía en el padre (defecto 10, cerrado).
Defecto nuevo hallado durante el hito y corregido en semántica: agotamiento de
memoria terminaba en SIGSEGV falso (defecto 12, `2ee2a54`, validado con `p_oom`).

### Pendiente inmediato (siguiente turno)

1. Pruebas rigurosas de pipes/socketpair: `dup`/`fork`, `F_SETFD`, escrituras
   parciales, EPIPE/SIGPIPE y `sendto`/`MSG_NOSIGNAL` (el `p_tuberia2` actual
   no es riguroso y `sys_sendto` ignora flags).
2. Regresiones y suites 503/87 en dos pasadas consecutivas con informe y slot.
3. Retirar las trazas `[ATASCO]`/`[EXEC-F]` temporales y documentar.
4. Commit final + bundle a Drive (regla 7 del plan).

## Diagnóstico acumulado del cuelgue de `cmake -E cmake_autogen`

Evidencia de la sesión anterior (válida, recogida por QMP):

- El invitado queda **ocioso**, no muerto: ticks y barrido del despertador
  avanzan, el cerrojo grande está libre, ambas CPUs en `sti; hlt`.
- Los dos hilos de `cmake` esperan en futexes **distintos** (`0x20000003f0ec` y
  `0x20000004af6c`), sin plazo, con palabras que **nunca cambian** (0 y 3).
- `DESPERTARES` = 1 en toda la sesión frente a 84–238 bloqueos: **nadie emite el
  `FUTEX_WAKE`** que los sacaría. No queda ningún hilo que pueda hacerlo.

Los cinco parches cubren los fallos de protocolo encontrados. Falta comprobar si
son suficientes o si la secuencia concreta de CMake deja un estado de usuario
inalcanzable: eso lo responde la Fase 2 del plan (banco de hilos).

## Fase 2 (banco de hilos): **6/6 en verde dentro de Portix**

`run /tmp/pth_test all`, con el binario compilado **estático en el anfitrión** y
servido por HTTP (así no hace falta `pkg deb-add` del SDK, que tarda 15-30 min).
Evidencia: `docs/evidencias/hito2-fase-c/pth_banco_2026-11-19.{log,serial.log}`.

```
[PT] caso 1: create+join              exit=0 OK
[PT] caso 2: mutex entre hilos        exit=0 OK
[PT] caso 3: condvar signal/wait      exit=0 OK
[PT] caso 4: fork+waitpid             exit=0 OK   (hijo 11 rc=0)
[PT] caso 5: fork+waitpid + SIGCHLD   exit=0 OK   (hijo rc=3)
[PT] caso 6: dos rondas de condvar    exit=0 OK   (patrón CMake)
```

Conclusión de la Fase 2: **el núcleo mantiene hilos, futexes, condvars y
`fork/waitpid`** en las secuencias canónicas, incluida la de dos rondas que usa
AUTOMOC. El cuelgue no es "los hilos no funcionan"; hace falta reproducir la
secuencia real de CMake.

## Causa raíz encontrada (2026-11-19 10:30, Fase 3)

Con el SDK completo y Qt6 instalados, la configuración de CMake para Qt6 llegó
hasta `-- Performing Test CMAKE_HAVE_LIBC_PTHREAD` y ahí **el proceso principal
de CMake murió con código 145**, que es 128 + 17: terminado por **SIGCHLD**. La
línea previa lo explica:

```
[SIG-DIAG] setup_user_handler Err=14 sig=17 PID=252
PROC: exit PID=252 name='/usr/bin/cmake' code=145
```

`Err=14` es **EFAULT**: al entregar la señal, el núcleo comprobaba que el puntero
de pila guardado en el marco de interrupción estuviera por encima de la zona
roja. Cuando la interrupción llega mientras la aplicación escribe bajo `RSP`
—un `push`, el marco de `pthread_join`, el `alloca` de glibc— ese valor cae unas
decenas de bytes por debajo de la última página mapeada, la comprobación falla y
el núcleo terminaba el proceso con la acción por defecto de la señal. Linux
mapea esa página y entrega la señal; Portix no lo hacía.

Consecuencia observable: cualquier `sigaction(SIGCHLD, …)` intermitentemente
devolvía `EFAULT` y el proceso moría al recibir el SIGCHLD de un hijo que
terminaba (los `uname`/`ninja` que CMake lanza durante la detección de pthread).
Es exactamente el patrón del cuelgue/muerte de `cmake -E cmake_autogen`.

**Arreglo** (`kernel/src/process/signals.rs`, commit `d1a84e6`): antes de
rechazar el marco se materializa la página de pila que queda por debajo de
`RSP`; sólo si esa página tampoco es escribible se devuelve `-EFAULT`. Núcleo
recompilado: 6,694 sectores (margen 1,432 B).

## Verificación del arreglo (2026-11-19 20:54): **en verde dentro de Portix**

Prueba dirigida `sig_test` (estática, servida por HTTP), ejecutada en el
invitado con el núcleo `a90ee81`. Evidencia:
`docs/evidencias/hito2-fase-c/sig_test_2026-11-19.{log,serial.log}`.

```
[SIGT] sigaction(SIGCHLD) ok            <- antes devolvía EFAULT (14)
[SIGT] hijos recogidos=8 manejador=8    <- 8 SIGCHLD entregados al manejador
[SIGT] SIGUSR1 entregada=1
[SIGT] SIG_DFL ok rc=7
[SIGT] TODO OK
```

El manejador se instala con 8 KiB de `alloca`, es decir, con el puntero de pila
pegado al límite de la página: la ventana exacta que antes mataba al proceso.

## Reproducción con el arreglo puesto (2026-11-19 22:50)

Con el núcleo que ya materializa la página de pila, la configuración de CMake/Qt6
volvió a morir con **`code=145`**. Evidencia completa:
`docs/evidencias/hito2-fase-c/cmake_qt6_code145_2026-11-19.serial.log.gz`.

Lo que dice el serial, en orden:

1. `-- Performing Test CMAKE_HAVE_LIBC_PTHREAD` (el `sigaction` funcionó: no hubo
   ningún `[SIG-DIAG]` ni `[SIG-PILA]`, y `sig_test` pasa 5/5).
2. CMake forka dos hijos (`ninja`, y el compilador de prueba) y **el padre muere
   con SIGCHLD** al recibir el aviso del primero.
3. No aparece `[SIG] Accion por defecto SIGCHLD -> terminacion`: la muerte no
   viene de la acción por defecto, viene de la rama `Err` de
   `setup_user_handler` (que termina el proceso cuando no puede construir el
   marco de la señal).

Es decir: el EFAULT de la pila se arregló, pero **queda al menos otra rama de
rechazo** en el camino. Para señalarla sin gastar ranura se añadieron etiquetas
de una línea por rama (`[SIGX-A]`..`[SIGX-E]`, ~10 B cada una, commit `78f41da`,
núcleo 3,427,048 B con 1,304 B de margen) y se relanzó la reproducción.

La repetición no llegó al punto de interés: el invitado volvió a **atascarse
descargando el SDK** (última petición servida `libarchive13t64` y 21 minutos sin
un byte más; traza en `docs/evidencias/hito2-fase-c/tcp_atasco_buzon_2026-11-19.log`).
Es el defecto 7, y es lo único que impide hoy cerrar la Fase 3.

## AVANCE GRANDE (2026-11-20 01:00): el cuelgue de CMake está resuelto

Dos arreglos nuevos en el núcleo, y el bucle de diagnóstico pasa de ~25 min a
~3 min:

| Commit | Qué |
|---|---|
| `b7c11ec` | el marco de señal se escribe **materializando la pila** bajo `RSP` (`preparar_rango_de_pila`) |
| (siguiente) | si esa zona es un **hueco**, se extiende con `crecer_pila` (la misma ruta que el #PF) |

Con eso, en el invitado:

```
[CONFIGURE] fin=True dt=126s          <- cmake termina con code=0
-- Generating done (1.1s)
-- Build files have been written to: /tmp/eco-build/qt6
[BUILD] fin=True dt=28s               <- ninja -v
[1/2] /usr/bin/x86_64-linux-gnu-g++-14 ... -c main.cpp      (compila)
[2/2] ... -o mini                                            (enlaza)
PROC: exit PID=80 name='/usr/bin/ninja' code=0
```

Evidencia: `docs/evidencias/hito2-fase-c/build_completo_2026-11-20.{log,serial.log}`.

**Cómo se ganó la velocidad**: `scripts/diag/inyectar_sdk.py` descomprime los 236
`.deb` de `build/cache-pkgs` (191 MB) y los mete en la raíz ext2 de la imagen en
**13 segundos**, con los puentes de merged-/usr (`lib64`,
`lib/x86_64-linux-gnu`) y las `update-alternatives` que Debian crea y los
paquetes no traen (`gcc`, `g++`, `cc`, `c++`). El invitado arranca con el SDK
dentro: sin descargas, sin el atasco TCP del defecto 7.

### Lo que queda del AUTOMOC

El AUTOMOC ya **se ejecuta** (Qt6 encontrado, `Q_OBJECT` detectado, `moc` corre
con `code=0`), pero falla al escribir su salida:

```
#d<built-in>: fatal error: when writing output to : Resource temporarily unavailable
The content generation command for "SRC:/build/miniqt_autogen/moc_predefs.h" failed.
```

Dos defectos de usuario que hay que mirar antes de seguir:

1. **La ruta del prefijo se pierde**: `moc_predefs.h` aparece como
   `SRC:/build/...` en vez de `/root/miniqt/build/...` (se perdió `root/miniqt`).
   Apunta a que `getcwd()`/`realpath` de alguna utilidad devuelve una ruta
   incompleta cuando el directorio es largo.
2. **El invitado no ve ficheros que `curl` dice haber escrito**: `curl` informa
   «guardado exitosamente en /root/miniqt/ventana.cpp» y CMake responde
   `Cannot find source file: ventana.cpp` sobre ese mismo directorio. Con los
   ficheros inyectados desde el anfitrión (misma raíz ext2) el problema
   desaparece, así que el sospechoso es la **sincronización escritura→lectura**
   del VFS (¿caché de directorio? ¿`open` con O_CREAT y `stat` posterior?).

## Qué sigue, en orden (a 2026-11-20 01:10)

### 1. ~~Desatascar la red del invitado~~ — RESUELTO por la vía del SDK inyectado
La red sigue teniendo el defecto 7, pero ya no bloquea: el SDK viaja en la imagen.
Queda para más adelante como defecto propio.
La descarga de `.deb` grandes se detiene sin error a mitad. Sin esto, cada
repeticion cuesta 25+ minutos y no llega al punto de interes. Orden de intentos,
del mas barato al mas caro:

- a) Tras un atasco, lanzar un `pkg deb-add` corto en la **misma** sesion. Si
  funciona, el estado roto es por conexion; si no, es la pila entera.
- b) Servir los `.deb` ya cacheados (`build/cache-pkgs`, 191 MB, 236 ficheros)
  por HTTP simple con un indice local, sin TLS ni `/cache`.
- c) Preinstalar el SDK en la imagen (`build/rootfs-ext2` + `mke2fs -d`), de modo
  que el invitado arranque con `cmake`/`ninja`/`g++`/Qt6 ya dentro.

### 2. Cerrar la segunda rama de rechazo de senales
La reproduccion con el arreglo puesto sigue muriendo con `code=145` y sin
`[SIG] Accion por defecto`: hay otra comprobacion rechazando el marco. Las
etiquetas `[SIGX-A]`..`[SIGX-E]` (commit `78f41da`) dicen cual en cuanto se pueda
repetir la pasada. Criterio de cierre: `cmake -E cmake_autogen` termina con
codigo 0 y `ninja` enlaza el binario.

### 3. Ejecutar el paso 1 real de Ninja
Con (1) y (2) resueltos: configurar el proyecto Qt6 del ecosistema y ejecutar los
comandos de `ninja -t commands` en orden, comprobando `moc` y el enlazado (no
solo que vuelva el prompt, que fue un falso positivo ya corregido en la sonda).

### 4. Restaurar el resumen completo del subsistema y respetar la ranura
El margen es de **1,304 B**: cualquier diagnostico nuevo hay que pagarlo. El
resumen (`kernel/src/system/subsystem_suite.rs`, 8 funciones de informe) ya esta
completo; falta verificar que entra con los parches nuevos y que el texto sale en
consola (`sum`/`testsuite`).

### 5. Suite de anfitrion y certificacion (503 / 87 pruebas de `run_tests`)
Solo despues de lo anterior, y sin declarar PASS nada que no se haya ejecutado.
Requiere imagen completa reconstruida y dos pasadas consecutivas.

## Reglas de trabajo (recordatorio)

- Código siempre en el workspace y **commit por cambio**; bundle a Drive tras
  cada commit (`portix-hito2-183af2e.bundle` es el ultimo subido).
- Imágenes sólo en `/tmp`; nada pesado dentro del workspace.
- Ninguna certificación sin ejecución real en verde.

## Cierre de regresión del Hito 2 (2026-11-21): 3857/3857 en dos pasadas consecutivas

### Triaje de la pasada 1 (3855 pruebas: 3765 PASS / 90 FAIL) y correcciones
Los 90 fallos se resolvieron en cinco causas (detalle en HITO2_DEFECTOS_COLATERALES.md 16-20):
1. **83 en cascada** — `test_ui` (verificación interactiva del WM) fallaba en el paso 80:
   esperaba las etiquetas `[AB-SLOT]`/`[A/B HEALTH]` antiguas mientras el `abslot` del
   terminal del WM publica desde T-009 (`5f0387d`) el formato `[A/B] …` de `texto_estado()`.
   Cada test del bloque Window Manager repetía `test_ui` por patrón → cascada. Corregido el
   paso 80 (defecto 16). El `abslot` del terminal del NÚCLEO conserva su formato y su test pasa.
2. **TEST 44** — exigía semántica de libc en el syscall crudo `getcwd` (retorno = puntero);
   Linux y Portix devuelven la longitud con NUL. Test corregido (defecto 17).
3. **calc_rust eval** — evaluaba sólo `argv[2]`; ahora une `argv[2..]` (defecto 18).
4. **pkg (2 T-004)** — las líneas canónicas de los enlaces merged-/usr no se imprimían si el
   enlace preexistía; ahora se emiten siempre, con "(ya existía)" (defecto 19).
5. **L2 e2fsck/debugfs + T-001** — fallaron por disco lleno del anfitrión (Errno 28), no del
   sistema (defecto 20). Disciplina: borrar `build/dist/pruebas/run/*.img` entre pasadas.

### Incidencia de entorno y restauración
El sandbox se recicló entre pasadas: se perdió `/var/tmp/portix_qt.img`, el toolchain de
`/opt/devtools`, `build/` y los commits posteriores a `4c5bbac`. Se restauró el árbol completo
con el bundle de Drive (`portix-hito2-8362ec5.bundle` → git reset a `8362ec5`), se reinstaló el
entorno (`entorno.sh` + `e2fsprogs`/`dpkg`/`gzip`, que `entorno.sh` no incluye: sin `mke2fs` la
imagen se generaba sin partición ext2 y `preparar_imagen.sh` fallaba), y se reaplicaron los 4
fixes que estaban sin commitear. Lección: **el bundle en Drive es la única fuente de historia
fuera del sandbox**; el runner exige `source /home/user/env.sh` (PATH de rustc) y `/sbin` en
PATH (mke2fs/e2fsck/debugfs), si no los tests de compilación en el anfitrión fallan en cascada.

### Certificación (misma configuración, dos pasadas consecutivas)
- **R1** (`/home/user/regresion_r1.log`): TOTAL 3857 | PASSED 3857 | **FAILED 0**
- **R2** (`/home/user/regresion_r2.log`): TOTAL 3857 | PASSED 3857 | **FAILED 0**
Complementan la pasada 2 pre-reset (3857/3857) ya en verde. "Zero Kernel Panics" PASS,
"Full POSIX Test Suite Overall" PASS, invariante swapgs/GS PASS, L3 verificador ext2 interno PASS.
