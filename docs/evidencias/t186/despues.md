# T-186 · salida DESPUÉS del cambio

Núcleo de `611313b` con el cambio y las TEST 4982, 4983 y 4984. Ejecutado con `headless_runner.py --solo test_posix`, dos CPU, 2026-11-28.
Resumen: TOTAL: 2457 | PASSED: 2454 | FAILED: 3. Las tres pruebas nuevas aún no estaban en la lista del runner; sus líneas de `test_posix` están abajo.

Tres fallos:

- **T-001 y L2b:** los de siempre con `--solo`.
- **TEST 4934:** exige que la carga media de `/proc/loadavg` cambie en 6 s. Falló con la carga en 2,08 y no llegó a moverse. Es el mismo fallo de tiempos que ya se vio en T-189: no toca la IPC.

## El cambio

### 1. Autocomprobación (`loopback_selftest`)

Aparta el buzón entero del proceso (es `Copy`, mensajes incluidos) y pone uno vacío del mismo dueño. Sobre ese buzón hace `send` + `recv` y comprueba tres cosas:

- el tipo (`0xC0DE`);
- la carga útil;
- que el buzón queda vacío.

Al final repone el buzón apartado tal cual.

### 2. Rutas sin cerrojo

Las rutas de IRQ salen de `IpcState` y pasan a `RUTAS_IRQ: [AtomicU64; 16]` (0 significa sin ruta).

- **Escritura:** `register_irq` las escribe con el cerrojo de la IPC y descarta los avisos pendientes de la ruta anterior, que cuentan como perdidos.
- **Lectura:** `irq_routed` las lee de forma atómica, sin `try_lock`. Con el cerrojo ocupado ya no dice «sin ruta».

### 3. Aviso aplazado

`notify_irq` (desde la interrupción) no toma ningún cerrojo ni escribe en la serie. Solo suma el aviso en `AVISOS_PENDIENTES[irq]` y marca su bit en `PENDIENTES`.

`entregar_avisos` encola los avisos (tipo `0xFF`, de pid 0, como antes) y despierta al receptor si estaba `Blocked`. Se llama desde dos sitios:

- **El tick del planificador, en cada CPU:** solo con `try_lock` de la IPC y de la tabla. Si alguna está ocupada, incluso por el código interrumpido en esa misma CPU, no toca nada y el siguiente tick reintenta. Es el patrón de los despertares diferidos de T-049.
- **El `recv` del proceso:** con `lock()`, en el orden IPC → tabla. Un `recv` sin espera ve el aviso aunque el tick no haya pasado aún.

Casos en que el aviso se pierde y se cuenta en `/proc/ipc`:

- el buzón está lleno (decisión del usuario);
- el destino ya no existe.

### Despertar sin carrera

`sys_recv`, ya en `Blocked`, mira el buzón otra vez. Así cubre un aviso que el tick de otra CPU haya entregado entre el primer `recv` y el bloqueo, cuando aún no había nadie a quien despertar.

### Serie

Por decisión del usuario, `send`, `recv` y el despertar de `send` solo escriben su línea por mensaje con la traza activa. Antes la escribían siempre, con el cerrojo de la IPC tomado.

### Instrumentación (se queda)

- **`Spinlock::lock`:** cuenta las tomas con espera hechas dentro del aviso de una IRQ (`irq_routed`/`notify_irq`) en `cerrojos_con_espera_en_aviso_irq`. Fuera de una IRQ cuesta una carga atómica por `lock()`.
- **`/proc/ipc`:** da los buzones, las rutas, los avisos (vistos, entregados, perdidos y pendientes), los reintentos del tick y ese contador.
- **Gancho de prueba:** root puede escribir `irq1_con_cerrojo` en `/proc/ipc` (TEST 4983). Si no está fuera de la CPU 0, da `-EAGAIN`.

## Salida

```
[T4982-SONDA] autocomprobacion IPC con 0/3/16 mensajes en cola: Some(true)/Some(true)/Some(true); despues quedaban 16 mensajes (orden_mal=0) send_mal=0
[TEST 4982] la autocomprobacion del IPC es correcta con el buzon con mensajes o lleno: OK con 0, 3 y 16 mensajes en cola y los 16 siguen ahi, en orden
[T4983-SONDA] 20 IRQ 1 (i8042) atendidas en la CPU 0 con el cerrojo de la IPC tomado en la CPU 1: sin_aviso=0 byte_leido_por_kernel=0 avisos=20 montaje_mal=0 (ultimo error del gancho 0) quitar_ruta=0
[TEST 4983] una IRQ con ruta llega a su proceso aunque el cerrojo de la IPC este ocupado: 20 IRQ 1 (i8042) atendidas con el cerrojo tomado en la otra CPU, 20 avisos y ningun byte leido por el kernel
[T4984-SONDA] 32 inyecciones con ruta de root: avisos=32 tomas_con_espera_en_aviso_irq=0 (de Some(0) a Some(0)); receptor bloqueado desperto=true salida=0 montaje_mal=0 quitar_ruta=0
[TEST 4984] el aviso de una IRQ con ruta no toma cerrojos con espera: 32 inyecciones (i8042, ruta de root) dan 32 avisos con 0 tomas, y un receptor bloqueado en SYS_RECV despierta con el suyo
```

El contador de tomas con espera queda en 0 durante toda la sesión. Antes iba por 318 al empezar la TEST 4984, por las IRQ de la TEST 4978 y anteriores.

Las TEST 4977 y 4978 (buzón de un proceso muerto, T-175) siguen en verde: 158 avisos recibidos en 160 rondas de la 4978.

## Límites

- **Latencia:** un receptor bloqueado recibe el aviso en el siguiente tick (10 ms como mucho), no en el acto. Un `recv` sin espera lo ve enseguida.
- **Fuera de alcance:**
  - el camino sin ruta de la IRQ 1 (el driver del kernel: `irq1_handler_rust` → `wake_stdin_blocked` → `process_by_pid`) sigue tomando la tabla de procesos con `lock()` desde la IRQ.

  No es la IPC nativa y no entra en este ticket. Queda como T-191.
- **SIGKILL no despierta a un proceso bloqueado en `SYS_RECV`:** queda como T-190 (ver `antes.md`).

CI: **3141/3141/0** en la run 48725407533 (`e8f424d`).
