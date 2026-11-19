# Hito 2 / Fase C — Estado

Última actualización: 2026-11-19 07:26 (America/Mexico_City).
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
4050133  diagnosticos de TLB shootdown (ICR/ESR, acuses, contador del AP)
e3238e2  banco de diagnostico de hilos/futex en scripts/diag (build/ esta ignorado)
132d544  vigilante que reanuda esperas de futex sin plazo (4 s)
1c52465  waitpid devuelve EINTR con senal entregable
4672368  tras fijar Blocked se consume el aviso de futex ya llegado
8d2cd72  FUTEX_WAIT relee la palabra bajo el cerrojo de la tabla
999667f  (base) CMake dentro de Portix: toolchain con CMAKE_SYSTEM_NAME=Linux
```

Kernel: **3,426,916 B** (6,694 sectores), margen **1,436 B** en la ranura de
6,696 sectores. Resumen completo del subsistema restaurado (sin recortes).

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

## Siguiente paso inmediato

1. **Fase 3**: reproducir `cmake -E cmake_autogen` con los parches puestos
   (`scripts/diag/diag_step.sh`). Requiere la imagen con el SDK del ecosistema
   (`pkg deb-add`, ~15-30 min) o bien un `--reuse` de una imagen ya preparada.
2. Si el paso 1 de Ninja se cuelga todavía: capturar con QMP los futexes de los
   hilos, la palabra y `DESPERTARES`, y mirar los nuevos diagnósticos
   `[TLB-ICR-FAIL]`/`[TLB-ACK-FAIL]` y `destrabar_sin_plazo`.
3. Sólo después: suite de anfitrión (503) y certificación.

## Reglas de trabajo (recordatorio)

- Código siempre en el workspace y **commit por cambio**; bundle a Drive tras
  cada commit (`portix-hito2-4050133.bundle` ya subido).
- Imágenes sólo en `/tmp`; nada pesado dentro del workspace.
- Ninguna certificación sin ejecución real en verde.
