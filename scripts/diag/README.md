# Diagnósticos de la Fase C (Hito 2)

Ficheros que se sirven al invitado por HTTP (`start_http_server` del runner) y se
ejecutan dentro de Portix. **Versionados a propósito**: `build/` está ignorado
por git, así que los diagnósticos viven aquí y el runner los publica.

| Fichero | Para qué |
|---|---|
| `pth_test.c` | Seis casos de sincronización POSIX: `create+join`, mutex, condvar, `fork+waitpid`, `fork+waitpid` con SIGCHLD, y dos rondas de condvar (patrón de CMake). |
| `pth_run.sh` | Compila con `gcc-14` del SDK y ejecuta cada caso bajo `busybox timeout 20`. |
| `diag_step.sh` | Ejecuta el paso 1 de Ninja (`cmake -E cmake_autogen`) y los demás comandos de `ninja -t commands`, imprimiendo el código de retorno de cada uno. |
| `diag_sig.sh` | Reproducción de señales/SIGCHLD. |

## Cómo publicarlos al invitado

`start_http_server(port=8000)` sirve `build/packages/`. Para usar estos ficheros
hay que copiarlos allí antes de arrancar, o servirlos desde este directorio:

```sh
cp scripts/diag/*.c scripts/diag/*.sh build/packages/
```

## Estado

- `pth_*`: pendiente de la primera ejecución verde (Fase 2 del plan estricto).
- `diag_step.sh`: en la última ejecución el paso 1 (`cmake_autogen`) no terminó;
  ver `hito2_cuelgue_futex_informe.md` en el escritorio del workspace.
