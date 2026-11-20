# Hito 2 / Fase C — Estado

Última actualización: 2026-11-20 01:10 (America/Mexico_City).
Rama: `hito2-ecosistema-reintegracion`.

## Qué se perdió y qué se recuperó

El sandbox se reinició el 2026-11-19: se perdieron el toolchain, las imágenes y
los parches sin commitear. El repositorio quedó en `999667f`. Todo se ha
reconstruido desde cero:

| Elemento | Estado |
|---|---|
| Toolchain (Rust nightly + `rust-src`, nasm, QEMU, mtools, e2fsprogs) | **reinstalado** (`/home/user/entorno.sh`) |
| Los 5 parches de la Fase C | **reintegrados y commiteados** (ver abajo) |
| Imagen de pruebas | **regenerándose** con `scripts/diag/montar_imagen.py` |
| Plan anti-pérdida | `docs/HITO2_FASE_C_PLAN_ESTRICTO.md` |

## Commits de esta sesión

```
183af2e  Defecto 7: descartado el buzon del socket y el corte de conexion
04c354e  documentada la reproduccion con el arreglo (code=145 persiste)
78f41da  etiqueta por rama de rechazo al entregar senales (SIGX-A..E)
f1a2360  la sonda imprime siempre los errores de configuracion
f18deb3  Qt6 antes del proyecto Qt6; exito de AUTOMOC exige moc y enlazado
794142d  reglas aprendidas en la segunda reanudacion
2762460  proyecto Qt6 minimo con Q_OBJECT para disparar AUTOMOC
e4e8b3b  verificacion del arreglo de senales en verde dentro de Portix
d1a84e6  materializa la pagina de pila bajo RSP al entregar una senal  <- ARREGLO
65f2616  causa raiz documentada (EFAULT al entregar senales)
4050133  diagnosticos de TLB shootdown (ICR/ESR, acuses, contador del AP)
132d544  vigilante que reanuda esperas de futex sin plazo (4 s)
1c52465  waitpid devuelve EINTR con senal entregable
4672368  tras fijar Blocked se consume el aviso de futex ya llegado
8d2cd72  FUTEX_WAIT relee la palabra bajo el cerrojo de la tabla
999667f  (base) CMake dentro de Portix
```

Kernel actual: **3,427,048 B** (6,695 sectores), margen **1,304 B** en la ranura
de 6,696 sectores.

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
