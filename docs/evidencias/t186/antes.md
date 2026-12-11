# T-186 · salida ANTES del cambio

Núcleo de `611313b` sin el arreglo, con las pruebas nuevas de `test_posix` (TEST 4982, 4983 y 4984) y la instrumentación que necesitan:

- el contador `cerrojos_con_espera_en_aviso_irq` (en `Spinlock::lock`);
- el fichero `/proc/ipc`;
- el gancho de prueba `irq1_con_cerrojo`.

Ejecutado con `headless_runner.py --solo test_posix`, dos CPU, 2026-11-28.
Resumen: TOTAL: 2457 | PASSED: 2455 | FAILED: 2. Las tres pruebas nuevas aún no estaban en la lista del runner; sus líneas FAIL de `test_posix` están en «Salida».

Los dos fallos del resumen (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo` no ejecuta.

## Los defectos

1. **`loopback_selftest`** (sección 5 de `/proc/certification`) probaba sobre el buzón del lector tal como estaba. Guardaba solo cabeza, cola y contador, encolaba su mensaje al final y leía el primero. Fallaba en dos casos:
   - **con mensajes en cola:** leía uno ajeno y la comprobación daba FALLO;
   - **con el buzón lleno:** `send` daba `-EAGAIN`.
2. **`irq_routed`** leía la ruta con `try_lock`. Con el cerrojo de la IPC ocupado respondía «sin ruta»:
   - el stub de la IRQ 1 (o 12) leía el byte del i8042 y se lo daba al driver del kernel;
   - el proceso de la ruta no recibía nada;
   - nada lo contaba.
3. **`notify_irq`** tomaba desde la interrupción, con `lock()`:
   - el cerrojo de la IPC;
   - la tabla de procesos (vía `send` → `pid_to_slot`).

   Si la CPU interrumpida tenía cualquiera de los dos, giraba para siempre con IF=0. Además encolaba el aviso sin despertar al receptor: un proceso bloqueado en `SYS_RECV` (sin plazo) no se enteraba nunca.

## Las pruebas

### TEST 4982: autocomprobación con el buzón ocupado

El hijo lee `/proc/certification` con su buzón en tres estados: vacío, con 3 mensajes propios y lleno (16). Después comprueba que los 16 siguen en cola y en orden.

### TEST 4983: IRQ con ruta y cerrojo ocupado

El hijo (root) va en la CPU 1 y enruta la IRQ 1 a sí mismo. Luego, 20 veces, escribe `irq1_con_cerrojo` en `/proc/ipc`. Con ese gancho, el núcleo:

1. toma el cerrojo de la IPC en la CPU 1;
2. mete un byte en el i8042 (0xD2 + 0xAA);
3. no suelta el cerrojo hasta que la CPU 0 (la que recibe la IRQ 1 del 8259) la ha atendido.

En cada ronda se comprueban dos cosas:

- que llega un aviso al buzón;
- que el byte sigue en el i8042 (bit OBF de 0x64), es decir, que el driver del kernel no lo leyó.

### TEST 4984: el aviso no toma cerrojos y despierta al receptor

Con la IRQ 1 enrutada a sí mismo (root), el hijo hace 32 inyecciones y espera 32 avisos. Además, el contador `cerrojos_con_espera_en_aviso_irq` de `/proc/ipc` no debe subir.

Después, un nieto se enruta la IRQ 1, se bloquea en `SYS_RECV` y debe despertar con el aviso en menos de 3 s. Si no despierta, el padre lo suelta con un `SYS_SEND`, porque SIGKILL no despierta a un proceso bloqueado en `SYS_RECV` (ver «Hallazgo suelto»).

## Salida

```
[T4982-SONDA] autocomprobacion IPC con 0/3/16 mensajes en cola: Some(true)/Some(false)/Some(false); despues quedaban 16 mensajes (orden_mal=0) send_mal=0
[TEST 4982] FAIL: fallos_sonda=0x3 (bits: 0 FALLO con 3 mensajes en cola, 1 FALLO con el buzon lleno, 2 el buzon cambio, 3 sin montaje o FALLO con el buzon vacio)
[T4983-SONDA] 20 IRQ 1 (i8042) atendidas en la CPU 0 con el cerrojo de la IPC tomado en la CPU 1: sin_aviso=20 byte_leido_por_kernel=20 avisos=0 montaje_mal=0 (ultimo error del gancho 0) quitar_ruta=0
[TEST 4983] FAIL: fallos_sonda=0x3 (bits: 0 alguna IRQ sin aviso, 1 el kernel leyo el byte de una IRQ con ruta, 2 sin montaje)
[T4984-SONDA] 32 inyecciones con ruta de root: avisos=32 tomas_con_espera_en_aviso_irq=64 (de Some(318) a Some(382)); receptor bloqueado desperto=false salida=-1 montaje_mal=0 quitar_ruta=0
[TEST 4984] FAIL: fallos_sonda=0x5 (bits: 0 el aviso tomo cerrojos con espera, 1 faltan avisos, 2 el receptor bloqueado no desperto, 3 sin montaje)
```

Lectura de la salida:

- **TEST 4982:** con el buzón vacío la autocomprobación da OK. Con 3 mensajes y con el buzón lleno da FALLO. El buzón queda intacto.
- **TEST 4983:** de las 20 IRQ, ninguna llega a su proceso y el kernel lee los 20 bytes. Falla siempre: el cerrojo está tomado durante toda la IRQ.
- **TEST 4984:**
  - cada aviso hace 2 tomas con espera: la IPC y la tabla (64 en 32 IRQ);
  - antes de la prueba el contador ya iba por 318, por las IRQ de la TEST 4978 y anteriores;
  - el receptor bloqueado no despierta.

## Un primer intento que no reproducía el punto 2

La primera versión de la TEST 4983 inyectaba desde la CPU 0 mientras un hijo hacía `SYS_SEND`/`SYS_RECV` sin parar en la CPU 1. Dio 0 avisos perdidos en 200 rondas.

El motivo es el cerrojo grande: serializa las syscalls. La IRQ llega al volver de la `iowrite` de la propia sonda, antes de que la otra CPU haya podido entrar en `SYS_SEND` y tomar el cerrojo de la IPC.

Por eso el cerrojo se ocupa ahora desde el núcleo, con el gancho de `/proc/ipc`, y la prueba falla siempre.

## Hallazgo suelto

En esa misma ronda, la primera versión de la TEST 4984 rescataba al receptor con SIGKILL, y la suite se colgó.

`kill` solo despierta un proceso `Blocked` en estos casos:

- si duerme con plazo (`sleep_until` > 0);
- si está en `sigsuspend`/`poll`;
- si es un líder que ya salió.

Un proceso en `SYS_RECV` sin plazo, por tanto, no muere nunca:

```
[VOLCADO-SMP] ... pid 480 'test_posix' Blocked (waitpid) ... pid 481 'test_posix' Blocked cpu 0 sleep_until 0 (SYS_RECV)
```

No es parte de T-186. Queda como ticket nuevo.
