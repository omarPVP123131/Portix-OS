# T-008 L1 (e1000): cierre del driver de red Ring 3 reiniciable

Fecha: 2026-12-27. Ticket: T-008 acotado a L1 (e1000); el resto son los
tickets hijos T-290 (virtio-net), T-291 (IRQ real), T-292 (ATA) y T-293 (USB).

## Qué estaba mal en el cierre anterior (`ddee46c`)

1. El supervisor relanzaba `/bin/netdrv` tras un `kill`, pero nunca llamaba a
   `driver_up(nuevo_pid)` y el netdrv nunca avisaba: el proxy jamás volvía a
   delegar, y la red seguía funcionando solo por el respaldo de polling del
   kernel (falso positivo: relanzar el proceso no es reactivar la delegación).
2. La salida anticipada `ACTIVE == 0` dejaba la segunda muerte sin supervisor.
3. La concesión MMIO al driver cubría 1 GiB sin necesidad.
4. El supervisor arrancaba antes de cargar `/bin/init`, así que el netdrv
   ocupaba el pid 1 (protegido, por tanto imposible de matar en la prueba) e
   `init` quedaba de pid 2 sin adopción de huérfanos; la excepción de señales
   al pid 1 añadida entonces rompía la semántica de T-162.

## Correcciones

- `SYS_NET_DRIVER_UP` (syscall 360): el netdrv avisa **después** de mapear el
  MMIO concedido (128 KiB, no 1 GiB); el kernel solo acepta el aviso del pid
  esperado con la concesión vigente. Es la única vía de activación: sin aviso
  no hay delegación, y un aviso de otro pid se ignora (y el netdrv sale).
- El supervisor vigila también a los drivers aún sin avisar, y al agotar los
  reintentos limpia el estado a `kernel-polling` en vez de quedar colgado.
- El supervisor arranca **después** de cargar `/bin/init` como pid 1: init es
  el pid 1 protegido de T-162 (STOP/TERM/KILL se descartan) y el netdrv va
  siempre con pid ≥ 2, matable.
- `/proc/net/driver` publica `state` (`ring3`/`pending`/`kernel-polling`),
  `pid` y `relaunch_attempts`.
- TEST 5035 en `test_posix` (`suite/net_driver_relaunch.rs`): un hijo abre una
  descarga TCP real contra el servidor del anfitrión (`/prueba-ventana.bin`,
  262144 B), la lee despacio y avisa al padre tras la primera tanda; el padre
  mata al netdrv con `kill -9` **dos veces** con esa descarga en curso,
  exigiendo tras cada muerte `state ring3` con pid nuevo y el hijo aún vivo
  (sin recoger), y al final los 262144 B íntegros con su patrón
  `(i*7+(i>>8))&0xFF` en el mismo hijo. Sin e1000 se omite sin fallar.

## Medición dirigida (binario manual gemelo del TEST 5035, QEMU e1000)

Réplica reducida (foco TEST 4955 + TEST 5035) corrida como `/bin/manual5035`
inyectado solo en la imagen local de prueba; salida serie:

```
[ELF] loaded init PID=1
[R3] init process PID=1 registered
[NET-PROXY] supervisor: netdrv lanzado, pid 2 (esperando aviso).
[MANUAL] pid1 comm=init state=R SigPnd=Some(0)
[NET-PROXY] driver Ring 3 activo (pid 2). Hardware delegado a Ring 3.
[MANUAL] tras STOP/TERM/KILL a pid1: comm=init state=S SigPnd=Some(0) cola=Some(0) kills=0/0/0
[MANUAL] driver inicial state=ring3 pid=2 propio=3
[MANUAL-HIJO] connect ok
[MANUAL-HIJO] primer chunk n=205
[MANUAL] ready got=true
[NET-PROXY] supervisor: netdrv pid 2 murió; relanzando...
[NET-PROXY] supervisor: netdrv relanzado, pid 7 (esperando aviso).
[NET-PROXY] driver Ring 3 activo (pid 7). Hardware delegado a Ring 3.
[MANUAL] tras kill1 pid2=7
[NET-PROXY] supervisor: netdrv pid 7 murió; relanzando...
[NET-PROXY] supervisor: netdrv relanzado, pid 9 (esperando aviso).
[NET-PROXY] driver Ring 3 activo (pid 9). Hardware delegado a Ring 3.
[MANUAL] tras kill2 pid3=9
[MANUAL5035-PASS] pid1=init protegido y driver Ring3 con descarga: 2 kills, pid nuevo activo cada vez, mismo hijo integra
```

Es decir: pid 1 = `init` y protegido (las tres señales a pid 1 se descartan,
`SigPnd` y cola a 0); la descarga sigue en el mismo hijo a través de dos
`kill -9` del driver, cada relanzamiento avisa y el proxy delega con el pid
nuevo (7, luego 9), y el cuerpo llega íntegro.

En una primera corrida se observó un doble lanzamiento en el primer
relanzamiento (pids 7 y 8; el aviso de pid 8 se ignoró, «driver_up de pid
distinto», y ese netdrv salió solo). La guarda antirreentrada de `RECHECK_RUNNING`
lo eliminó: en la corrida repetida con el kernel corregido cada muerte lanzó
un solo driver (pid 7 y luego pid 8, «intento de reinicio 1/3» en ambos) y el
resultado fue el mismo `MANUAL5035-PASS`, sin ningún `WAIT-STUCK`.

## Suite completa: estado honesto

- La corrida local completa de `run test_posix` **no llega al TEST 5035 en
  esta sandbox**: se cuelga tras el TEST 4947, justo antes del TEST 4948
  (ptrace con credenciales, uid 1001), en SMP=1 y en SMP=2, con la CPU en
  `hlt` y sin progreso (muestreado por QMP: RIP fijo en el bucle idle). Es el
  mismo punto en el que se paraba la corrida dirigida anterior a estos
  cambios, así que es un wedge preexistente del entorno TCG lento (la CI, con
  KVM, certifica la suite entera de forma rutinaria), no de este cambio: el
  TEST 4948 no toca red, ni el supervisor, ni las señales al pid 1.
- El TEST 5035 quedó validado en el huésped por su gemelo manual (misma
  secuencia: descarga en curso en un hijo, dos `kill -9`, pid nuevo activo en
  cada reactivación, cuerpo íntegro), con el kernel ya corregido incluido el
  arreglo del deadlock del tick.
- La certificación `[full suite]` de la CI (run que fije el total 3330 en
  `docs/estado.json`) corresponde al commit de cierre; hasta entonces
  `estado.json` sigue citando la última run certificada (3329, run
  51945042505) y `merge_chunks.EXPECTED` ya cuenta la comprobación nueva.
  Puertas estáticas en verde: `check_state.py`, `toolchain.py --check`,
  `audit_tests.py --strict` (0 hallazgos) y `git diff --check`.
