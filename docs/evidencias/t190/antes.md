# T-190 · salida ANTES del cambio

Núcleo de `a3c8dcb` **sin** el cambio, con las pruebas nuevas de `test_posix` (TEST 4993 a 4998) ya en la lista del runner. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-11-28.

Resumen: TOTAL: 2477 | PASSED: 2468 | FAILED: 9.

- **TEST 4993 a 4998:** fallan las seis (abajo).
- **T-001 y L2b:** los de siempre con `--solo`; leen ficheros que escriben secciones que no se ejecutan.
- **TEST 4904** (refcount COW): falla porque deja de ser cierto que el padre es el último dueño. Un hijo de la TEST 4997 seguía vivo y compartía las páginas de `test_posix` (abajo). Es efecto del defecto, no un fallo aparte. Con el cambio de las esperas siguió fallando, por el nieto huérfano de la 4995 (segunda pasada, abajo); con el de los huérfanos, pasa.

## El defecto

Ninguna señal sacaba de la espera a un proceso bloqueado **sin plazo**. Las señales quedaban pendientes y solo se entregaban cuando otra cosa lo despertaba (un mensaje, un hijo que termina, una tecla). Por eso `kill -9` no terminaba a estos procesos: seguían en `Blocked` para siempre. Las esperas afectadas:

| Espera | Qué la despertaba antes | Qué pasaba con `SIGKILL` |
|---|---|---|
| `SYS_RECV` (IPC nativa) | solo `SYS_SEND` | nada; el proceso seguía bloqueado (así se colgó la suite en T-186 con la TEST 4984) |
| `waitpid`/`wait4` sin `WNOHANG` | solo el fin de un hijo | nada hasta que terminaba el hijo esperado |
| lectura de la consola (`/dev/tty`, stdin) | solo una tecla | nada; con `/dev/tty` el lector espera en `hlt` sin soltar la CPU |
| `FUTEX_WAIT`, `futex_waitv` y `FUTEX_LOCK_PI` sin plazo | `FUTEX_WAKE`/`UNLOCK_PI` | lo sacaba el vigilante de 4 s y la llamada se repetía con la señal pendiente (`preparar_espera` solo miraba la señal al inscribirse por primera vez) |

Las demás esperas ya estaban bien antes de T-190: tuberías, `epoll`, `sleep`, `nanosleep` y `sigsuspend`/`pause` (`esperar_senal`).

## Las pruebas

Cada una crea un hijo que avisa por una tubería justo antes de bloquearse. El padre deja 5 ticks para que quede `Blocked`, le manda la señal y mira durante 1 s (con `WNOHANG` cada 2 ticks) si termina. Si no termina, lo suelta por la vía de siempre, para que la suite no se cuelgue: un mensaje, Intro por el i8042, `FUTEX_WAKE`/`UNLOCK_PI` o el fin del nieto.

- **4993** `SIGKILL` a un bloqueado en `SYS_RECV` → `WTERMSIG` 9.
- **4994** `SIGUSR1` con manejador a un bloqueado en `SYS_RECV` → `recv` vuelve 0 (sin mensaje) con el manejador ya ejecutado (salida 10).
- **4995** `SIGKILL` a un bloqueado en `waitpid` de un nieto que tarda 2 s → `WTERMSIG` 9.
- **4996** `SIGUSR1` con manejador a ese mismo `waitpid` → `EINTR` con el manejador ya ejecutado (salida 10).
- **4997** `SIGKILL` a un lector de `/dev/tty` sin teclas → `WTERMSIG` 9.
- **4998** `SIGKILL` a un hijo en `FUTEX_WAIT`, otro en `futex_waitv` y otro en `FUTEX_LOCK_PI` (un mutex del padre), todos sin plazo y sobre una página `MAP_SHARED` → los tres con `WTERMSIG` 9.

## Salida

```
[TEST 4993] FAIL: SIGKILL no saco al bloqueado en SYS_RECV en 1 s (estado=None; soltado con un mensaje: Some(9))
[TEST 4994] FAIL: SIGUSR1 con manejador no saco a SYS_RECV como debe (estado=None, al soltarlo Some(3072); salida 10 = 0 y manejador, 11 = mensaje, 12 = sin manejador)
[TEST 4995] FAIL: SIGKILL no saco al bloqueado en waitpid en 1 s (estado=None; murio al morir su hijo: 0x9)
[TEST 4996] FAIL: SIGUSR1 con manejador no interrumpio waitpid en 1 s (estado=None, al final 0xb00; salida 10 = EINTR y manejador, 11 = recogio al hijo)
[TEST 4997] FAIL: SIGKILL no saco al lector de /dev/tty en 1 s (estado=None; soltado con Intro: None; salida 4 = sin /dev/tty, 5 = read con error)
[TEST 4998] FAIL: FUTEX_WAIT: SIGKILL no lo saco en 1 s (estado=None; soltado=true 0x9); futex_waitv: SIGKILL no lo saco en 1 s (estado=None; soltado=true 0x9); FUTEX_LOCK_PI: SIGKILL no lo saco en 1 s (estado=None; soltado=true 0x9);
```

Cómo leer los estados:

- **4993:** el mensaje del rescate despierta al hijo y entonces se le entrega el `SIGKILL` que tenía pendiente (estado 9).
- **4994:** solo lo saca el mensaje del rescate. Sale con 12 (3072 >> 8): `recv` volvió sin mensaje y el manejador aún no había corrido. Volvió por el mensaje, no por la señal.
- **4995 y 4996:** solo los saca el fin del nieto, 2 s después.
- **4997:** los Intro del rescate tampoco sacaron al lector: `/dev/tty` se lee con `sys_read_stdin(…, 0, false)`, que no puede rebobinarse y espera en `hlt`. El hijo quedó vivo hasta el final de la pasada, con las páginas de `test_posix` compartidas: de ahí el fallo de la TEST 4904.

## Segunda pasada: los huérfanos (TEST 4999)

Con el cambio de las esperas ya puesto, la TEST 4904 seguía fallando. El nieto que deja la TEST 4995 (su padre muere de `SIGKILL` mientras lo espera) terminaba sin que nadie lo recogiera: el `ppid` seguía apuntando al padre muerto, el trampolín de salida lo dejaba Zombie y un Zombie de Portix conserva su espacio de direcciones hasta que lo recogen. En la traza de esa pasada, el PID 817 llama a `SYS_EXIT` y no aparece nunca su `PROC: exit`. Retenía las páginas COW de `test_posix`.

Núcleo con el cambio de las esperas pero **sin** `recoger_huerfanos` ([`huerfanos.patch`](huerfanos.patch) quitado), con la TEST 4999 ya en la lista. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-11-28.

Resumen: TOTAL: 2478 | PASSED: 2474 | FAILED: 4 (4999, 4904, T-001 y L2b). 4993 a 4998 pasan.

- **4999** (a) el hijo crea un nieto que duerme 10 ticks y sale sin esperarlo; el nieto escribe su `getppid` por una tubería. Debe dar 0, y `kill(nieto, 0)` debe dar `ESRCH` antes de 1 s. (b) el nieto sale enseguida y el hijo muere 10 ticks después sin recogerlo: al morir el hijo, el Zombie huérfano debe desaparecer. La prueba se para en el primer caso que falla, así que antes solo se ve el (a).

```
[TEST 4999] FAIL: nieto vivo huerfano: getppid=824 (debe ser 0; el hijo era 824), kill(nieto,0) tras 1 s: sigue existiendo (Zombie sin recoger)
[TEST 4904] Refcount COW fallido: r=830 st=1792 realizadas 391->397->399 evitadas 1477->1480->1483 liberados 3173->3178 valor=0x22
```

