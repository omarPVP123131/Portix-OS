# T-166 · `/bin/init` corre como pid 1 y recoge a los huérfanos

Hallazgo de T-162 (2026-12-08): `kernel/src/main.rs` creaba `/bin/init` y lo dejaba `Blocked`, así
que el pid 1 no llegaba a ejecutarse, y `userland/bin/init` era un bucle de `yield` sin manejadores.
Desde T-190 los huérfanos pasaban a `ppid` 0 y se recogían solos. Decisión del usuario
(2026-12-14): que el pid 1 corra de verdad, no documentarlo como marcador.

## Prueba

- TEST 4999 (`t190_huerfanos`, cambiada): un nieto vivo cuyo padre muere pasa a `getppid` 1 (antes
  se esperaba 0) y desaparece al salir; un nieto que ya era Zombie desaparece al morir su padre.
- TEST 5018 (`t166_init_reaps_orphans`, nueva):
  1. el `SigCgt` de `/proc/1/status` tiene SIGCHLD (init instaló su manejador, luego se ejecutó);
  2. cinco nietos huérfanos que salen a los 5 ticks dan `ESRCH` a `kill(pid, 0)` en menos de 1 s
     (los recogió init con `waitpid`);
  3. en medio segundo sin huérfanos, `utime + stime` de `/proc/1/stat` suben como mucho 2 ticks
     (init espera en `rt_sigsuspend`; el init de antes giraba con `yield`), y el pid 1 sigue vivo y
     sin parar (`State` `S` o `R`).

No se mira `State` = `S`: un proceso que espera en el núcleo sin nadie más listo en su CPU se queda
allí con `hlt` y Portix lo da como `R`, aunque esos ticks no le cuentan como CPU (la primera versión
de la prueba lo miraba y fallaba con `State=R (running)`).

## Antes

Núcleo e init de `0d87c35` con las pruebas nuevas, `headless_runner.py --solo conformance` en local:

```
[TEST 4999] FAIL: nieto vivo huerfano: getppid=0 (debe ser 1, el pid 1 lo adopta; el hijo era 828), kill(nieto,0) tras 1 s: ESRCH
[TEST 5018] FAIL: /proc/1/status SigCgt=Some(0): el pid 1 no ha instalado su manejador de SIGCHLD (no se ha ejecutado)
```

## Cambio

- `kernel/src/main.rs`: `/bin/init` como pid 1 queda `Ready` y se llama a
  `process::mark_init_adopts_orphans()`. Solo lo toma el BSP (el filtro de `pick_next_ready` ya
  impedía que una AP tomara el pid 1). Con `/bin/sh` de respaldo como pid 1 sigue bloqueado.
- `kernel/src/process/mod.rs`, `recoger_huerfanos`: si init corre y vive y el que muere no es él,
  los hijos pasan a `ppid` 1 (`INIT_PID`). A los que ya son Zombie los recoge init:
  `notify_parent_of_zombie` le pone SIGCHLD pendiente y lo despierta. Si no, sigue lo de T-190
  (`ppid` 0, los Zombie se recogen allí mismo). Los detenidos reciben SIGHUP y SIGCONT igual que antes.
- `userland/bin/init/src/main.rs`: instala un manejador de SIGCHLD (con la acción por defecto la
  señal se descartaría sin despertarlo) y la bloquea. Después repite: recoge con
  `waitpid(-1, WNOHANG)` y espera en `rt_sigsuspend` con SIGCHLD desbloqueada. No escribe por la
  consola. No instala manejadores de TERM, STOP ni KILL, así que la TEST 4955 sigue valiendo.

### Hallazgo: el reinicio de una llamada leía la instrucción en el espacio de otro proceso

Con init corriendo, la TEST 4924 (futex compartidos) falló dos veces seguidas: el hijo de la parte C,
que espera un futex privado con 600 ms de plazo, devolvía 0 en vez de `-110` (`ETIMEDOUT`).

```
[TEST 4924] futex compartidos: a=52776575856640 memfd=6 r=[1, 3, 0, 1, 300, 0, 0, 3, 0, 1, 3, 0] esperado=[1, 3, 0, 1, 300, 0, 0, 3, -110, 1, 3, 0]
```

Una marca temporal en `sys_futex` vio que el hijo cedía la CPU a init (`SCHED[0]: PID 881 → 1`) y,
al volver, la llamada no se repetía. Las llamadas bloqueantes ceden la CPU con
`schedule_desde_syscall`, que ya carga el CR3 del proceso entrante. Después, `rebobinar_syscall` (hoy `rewind_syscall_entry`)
leía con `copy_from_user` los dos bytes de `int 0x80`/`syscall`, es decir, en el espacio del otro
proceso. Entre procesos de un mismo `fork` el código está en las mismas direcciones y no se notaba.
En init no hay nada allí: no se rebobinaba y la llamada volvía con el 0 escrito en el marco.

Arreglo: `rewind_syscall_entry(current_rsp, owner_cr3)` lee esos bytes en las tablas de `owner_cr3`
(`user_byte_in`: `paging::translate` y el alias físico del núcleo). Cada sitio guarda el CR3 antes
de ceder la CPU: `esperar_senal` (`pause`, `rt_sigsuspend`, …), `FUTEX_WAIT`, `FUTEX_LOCK_PI`,
`futex_waitv`, `SYS_RECV`, la lectura de la consola y `waitpid`. La espera de las tuberías ya lo
comprobaba antes de ceder la CPU y no cambia.

## Después

Líneas del serie copiadas de la última pasada (`headless_runner.py --solo conformance`, con el código del commit; los ticks cambian de una pasada a otra):

```
[TEST 4999] los huerfanos los recoge el pid 1: el nieto vivo pasa a ppid 1 y desaparece al salir, y el Zombie huerfano desaparece al morir su padre (nieto vivo: getppid 1, recogido en 0 ticks; Zombie huerfano recogido en 0 ticks)
[TEST 5018] el pid 1 corre y recoge a los huerfanos: SIGCHLD en SigCgt, 5 huerfanos recogidos en 6 ticks, 0 ticks de CPU en medio segundo de espera, State=R (running)
[TEST 4924] futex compartidos entre procesos: clave fisica sin FUTEX_PRIVATE_FLAG (MAP_SHARED, memfd en dos direcciones y futex_waitv) y aislamiento con la marca privada
[TEST 4955] el pid 1 no se detiene ni muere por una senal sin manejador, tampoco enviada por root: SIGSTOP, SIGTERM y SIGKILL dan 0 y se descartan sin quedar en cola
```

Suite rápida local del disco: TOTAL 2817, PASSED 2817, FAILED 0 (la TEST 5018 es nueva: 2816 + 1).
Suite rápida local sobre la ISO (`--iso --rapida`): TOTAL 2814, PASSED 2814, FAILED 0 (2813 + 1).
La suite completa pasa de 3184 a 3185 comprobaciones.

## Certificación

- `607a02a` (T-166): run 49972841889, **3185/3185/0** («CERTIFICA: la unión de los trozos equivale a
  la suite completa»); la suite rápida sobre la ISO, 2814/2814/0.
- `99f93af` (2.2.0-alpha.17, con el cambio de nombre `reiniciar` → `restart`): run 49975020324,
  **3185/3185/0**; la ISO, 2814/2814/0; el fuzzer, 95 rondas, 4206490 llamadas y 0 paradas en 5 min.
