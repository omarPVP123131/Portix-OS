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

## Siguiente paso inmediato

1. Terminar la imagen y ejecutar `scripts/diag/pth_diag.py` (Fase 2): seis casos
   de sincronización POSIX bajo `busybox timeout 20`.
2. Si los seis pasan → el núcleo está sano y el problema es la secuencia de
   CMake (Fase 3). Si alguno cuelga → el caso es el banco de pruebas.
3. Reintentar `diag_step.sh` con los parches puestos.

## Reglas de trabajo (recordatorio)

- Código siempre en el workspace y **commit por cambio**; bundle a Drive tras
  cada commit (`portix-hito2-4050133.bundle` ya subido).
- Imágenes sólo en `/tmp`; nada pesado dentro del workspace.
- Ninguna certificación sin ejecución real en verde.
