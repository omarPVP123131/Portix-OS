# T-190 · salida DESPUÉS del cambio

Núcleo de `a3c8dcb` con el cambio (las esperas y los huérfanos) y las TEST 4993 a 4999 en la lista del runner. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-12-12.

Resumen: TOTAL: 2478 | PASSED: 2476 | FAILED: 2.

Dos fallos:

- **T-001 y L2b:** los de siempre con `--solo`; leen ficheros que escriben secciones que no se ejecutan.

Las siete pruebas nuevas pasan. La TEST 4904 (refcount COW), que antes fallaba, también pasa.

CI: **3159/3159/0** en la run 49033149233 (`05f1072`, commit vacío con el mismo árbol que `1f8a3be`: la run 49032348891 dio 3158/3159 por la TEST 4934, la carga de 1 min que no cambió a tiempo).

## El cambio

### 1. La marca de espera interrumpible

`Process::espera_interrumpible` (`kernel/src/process/types.rs:474`) tiene tres valores (`types.rs:390-392`):

- `ESPERA_NO`: la espera no la despierta ninguna señal. Es el valor de las esperas internas del núcleo: el líder que espera a sus hilos, el `exec` aparcado y el pid 1.
- `ESPERA_SENAL`: la despierta cualquier señal entregable (`SYS_RECV`, `waitpid`, consola, `FUTEX_WAIT`, `futex_waitv`).
- `ESPERA_MATABLE`: solo la despierta `SIGKILL` (`FUTEX_LOCK_PI`, como `TASK_KILLABLE` en Linux).

Cada espera pone la marca al pasar a `Blocked` y la quita al despertar. `fork` y la creación de procesos la ponen a `ESPERA_NO` (`process/mod.rs:4025`, `4390`).

### 2. El despertar, en `raise_for_pid_res`

`kernel/src/process/signals.rs:974-992`. Al encolar una señal a un `Blocked` sin plazo que lleva la marca:

- con `ESPERA_SENAL`, lo despierta una señal desbloqueada que interrumpe; las señales de parada con la acción por defecto no;
- con `ESPERA_MATABLE`, solo `SIGKILL`;
- nunca toca al proceso actual ni a uno `Running`;
- si espera en un futex, vacía su entrada de la tabla con `try_lock` (`syscall/futex.rs:368`, `vaciar_si_libre`). Si la tabla está ocupada, la entrada se vacía al volver a entrar (`preparar_espera` con la señal pendiente da `EINTR`).

### 3. `SYS_RECV`

`kernel/src/syscall/mod.rs:5554` y el despacho en `mod.rs:95`. Si hay una señal entregable pendiente, no se duerme. Al despertar se repite la llamada, como `waitpid`: si no hay mensaje, vuelve 0 con la señal ya entregada (`recv_message` de portix-rt ya repetía con 0).

### 4. `waitpid` / `wait4`

`kernel/src/syscall/mod.rs:6196`, con la marca en `mod.rs:6277-6294`. Al despertar por una señal, la llamada repetida ve `senal_interrumpe` y da `EINTR`, y el manejador corre al volver a Ring 3.

### 5. La consola

`sys_read_stdin`, `kernel/src/syscall/mod.rs:2957`, con la marca en `mod.rs:2987`. Sin datos y con una señal entregable pendiente da `EINTR` (-4) y deja de constar como el lector bloqueado. `clear_stdin_blocked_si` (`arch/isr_handlers.rs:1943`) borra `BLOCKED_STDIN_PID` solo si sigue siendo su pid, para no quitarle el registro a otro lector.

### 6. Los futex sin plazo

- `FUTEX_WAIT` (`mod.rs:9625-9668`) y `futex_waitv` (`mod.rs:14739-14760`), con `ESPERA_SENAL`.
- `FUTEX_LOCK_PI` (`mod.rs:9816-9826`), con `ESPERA_MATABLE`.

Al despertar dan `EINTR` (`futex.rs:157`, `futex.rs:232`). Antes los sacaba el vigilante de 4 s y la llamada volvía a dormir con la señal pendiente.

### 7. Los huérfanos (hallazgo al hacerlo)

`recoger_huerfanos` (`kernel/src/process/mod.rs:4804`) corre al morir un proceso, en el trampolín de salida (`process/scheduler.rs:1029`), y al final de `process_exit` (`mod.rs:5017`) para los caminos que no pasan por el trampolín:

- sus hijos vivos pasan a `ppid` 0, como los lanzados desde la consola, y el trampolín los recoge solos al terminar. `getppid` da 0: Portix no tiene init al que reasignarlos;
- los que ya son Zombie se recogen en ese momento, salvo que los trace otro proceso vivo, que puede recogerlos él;
- los detenidos reciben `SIGHUP` y `SIGCONT` al morir el padre. Antes `process_exit` lo hacía al recogerlo, y ese bucle se retira.

Desde T-166 los hijos vivos y los Zombie pasan al pid 1, que los recoge con `waitpid`; lo de arriba queda para cuando init no corre ([`t166/medida.md`](../t166/medida.md)).

El BKL serializa esto con los trampolines de los hijos: o el hijo ya publicó su Zombie y se recoge aquí, o leerá `ppid` 0 y se recogerá solo. El parche suelto está en [`huerfanos.patch`](huerfanos.patch).

Lo que queda fuera, por decisión del usuario:

- un Zombie de Portix sigue reteniendo su espacio de direcciones hasta que lo recogen. Liberarlo al salir es T-207 (P1);
- `PR_SET_CHILD_SUBREAPER` es T-208 (P3).

### Las pruebas

`t190_nieto`, de las TEST 4995 y 4996, hace `setpgid(0, 0)` en el hijo antes de crear el nieto. Al acabar, `t190_matar_grupo` le manda `kill(-hijo, 9)` para no esperar los 2 s del nieto. El nieto huérfano se recoge solo (TEST 4999).

## Salida

```
[TEST 4993] SIGKILL a un proceso bloqueado en SYS_RECV lo termina al momento (WTERMSIG 9 en 0 ticks)
[TEST 4994] una senal con manejador despierta a SYS_RECV: vuelve sin mensaje (0) con el manejador ya ejecutado (0 ticks)
[TEST 4995] SIGKILL a un proceso bloqueado en waitpid lo termina al momento (WTERMSIG 9 en 0 ticks)
[TEST 4996] una senal con manejador interrumpe waitpid: EINTR con el manejador ya ejecutado (0 ticks)
[TEST 4997] SIGKILL a un proceso que lee la consola sin datos lo termina al momento (WTERMSIG 9 en 0 ticks)
[TEST 4998] SIGKILL a un futex sin plazo lo termina al momento en FUTEX_WAIT, futex_waitv y FUTEX_LOCK_PI (FUTEX_WAIT 0 ticks; futex_waitv 0 ticks; FUTEX_LOCK_PI 0 ticks)
[TEST 4999] los huerfanos se recogen solos: el nieto vivo pasa a ppid 0 y desaparece al salir, y el Zombie huerfano se recoge al morir su padre (nieto vivo: getppid 0, recogido en 0 ticks; Zombie huerfano recogido en 0 ticks)
[TEST 4904] Refcount COW verificado: el hijo copio (381->386), al salir libero 5 marco(s), y el padre, ultimo dueno, escribio sin copiar (evitadas 1497->1502)
```

En una pasada anterior, sin el cambio de los huérfanos, `futex_waitv` tardó 1 tick. En otra se colgó la TEST 4965 (`ptrace` con 12 hijos de carga), que pasó en la siguiente con la misma build y en esta. No se ha reproducido.
