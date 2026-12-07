# T-104 · Pruebas de `test_posix` que prometían más de lo que comprobaban

- **Ticket:** T-104 (RFC-0014, etapa 0) · **Criterio:** «renombrados o convertidos».
- **Base:** master `9428e86`. Decisiones del usuario del 2026-11-28 (RFC-0014, «Decisiones»).

## Método

Se cruzaron las 3128 fichas de `scripts/headless_runner.py` con el bloque de `test_posix` que imprime
cada una: de cada prueba que cuenta (2340) se anotaron la frase de éxito, las llamadas, las comparaciones
y el `if` que protege la frase. Después se marcaron:

- frases grandes («verified», «real», «lifecycle», «persistence»…);
- números que la frase da y el código no compara;
- bloques sin llamadas o con una sola comparación;
- un errno en el nombre que el código no compara, o que acepta junto con otros;
- frases impresas sin ningún `if`.

Cada marca se revisó leyendo el código. Las 1604 frases con «verified» son, en la muestra leída, una
comprobación honesta de una sola llamada: es estilo, no promesa, y no se tocan (decisión del usuario).

## Lo que se cambió

| Grupo | Pruebas | Antes | Ahora |
|---|---|---|---|
| Código suelto en `main` | 1–13, 15 | la ficha del runner era un prefijo que salía también al fallar («getcwd() failed» contaba como PASS); 1, 2, 9 y 13 se imprimían siempre; 15 solo creaba el fichero | un bloque por prueba con su comprobación (pid estable, hora real y puntero, ruta absoluta, cwd `/bin`, 26 bytes idénticos por la tubería, fichero regular, `fstat` = `stat`, `lseek` = 4, salida 42, estado del ratón, uid y gid 0, `dup2` lee lo mismo que el original, `WNOHANG` da 0 y después 77, contenido exacto tras `O_TRUNC` y `O_APPEND`); la frase de fallo ya no contiene la ficha |
| Nombran un errno y aceptaban varios | 241, 1033, 1194, 1780, 1930 | `-1 \| -9`, `-1 \| -3`, `-61 \| -2`, `-22 \| -88`, `-11 \| -88` | el errno exacto que da Linux |
| Nombran un errno y solo miraban `< 0` | 18, 21, 60, 83–86, 90, 125, 127, 128, 2991 | cualquier negativo | el errno exacto que da Linux |
| Aceptaban varios resultados sin nombrar ninguno | 209, 213, 1140, 2860, 2967, 2976 | `-1 \| -2`, `-1 \| -22`, `-2 \| -61`, `0 \| -38 \| -22`, `-3 \| -22`, `-14 \| -2` | uno solo, y el nombre lo dice: `ENOENT`, `EPERM`, `ENODATA`, `ENOSYS` (rseq no está implementado desde la limpieza 2c), `ESRCH`, `EFAULT` |
| `vmsplice` sobre algo que no es una tubería | 1909, 511 | 1909 pasaba `fd` 0 con un `iovec` nulo y aceptaba `EINVAL` o `EFAULT`; 511 esperaba `EINVAL` | un fichero normal con un `iovec` válido da `EBADF`, como Linux (`fs/splice.c`) |
| Tautología | 1014 | `ppid > 0 \|\| ppid == 0`, sobre un `u64` | un hijo comprueba que su `getppid` es el pid del padre (test_posix lo lanza la consola del núcleo y su ppid es 0, que es verdad) |
| «Compilación» | 2666, 2667 | escribían un `.c`/`.rs` y miraban que se leyera algo | se renombran («fuente escrita y releída idéntica, sin compilar») y comparan el contenido |
| «Descarga de crates» | 2668, 2671 | `connect` + `write` de la petición | leen la respuesta del servidor de pruebas: 200 para un fichero que sirve (2668) y 404 para un crate que no tiene (2671); se renombran |
| «Persistencia» | 2669, 2672 | `open` + `write`, sin releer | releen y comparan; se renombran |

## Arreglos en el núcleo

Exigir el errno de Linux destapó dos desviaciones, arregladas aquí:

- **`bind`** sobre un descriptor que no es un socket devolvía `-1` (`EPERM`). Ahora mira el descriptor
  antes que la dirección, como Linux: cerrado → `EBADF`, sin ser un socket → `ENOTSOCK`.
- **`vmsplice`** sobre un descriptor que no es una tubería devolvía `EINVAL`; Linux da `EBADF`.

## Lo que no es de T-104

- **Huecos de seguridad (RFC-0025).** TEST 2977 monta un ramfs en `/mnt` como uid 1001 y recibe 0:
  `mount`, `umount2`, `ptrace`, `kill`, `sethostname`, `pidfd_getfd` y `kcmp` no comprueban
  credenciales. Las pruebas 2977, 2980 y 2984 (montajes sin root) y 2969 y 2972 (`ptrace` sobre sí
  mismo o el pid 0) se reescriben con T-159 y T-161.
- **Para T-151** (el núcleo promete más de lo que hace):
  - `bind` no comprueba si el puerto ya está ocupado (`EADDRINUSE`).
  - `vmsplice` con 0 segmentos da `EINVAL` (Linux da 0): TEST 1908 y 2186 lo exigen.
  - `fchown` sin root da `EPERM` aunque no cambie nada, y con root da `EINVAL` sobre una tubería
    (Linux deja cambiar el dueño de una tubería).

## Falsos positivos descartados

- **3956–3958, «sin if»:** el `if` y la frase están en la misma línea; sí comprueban.
- **597–849 y 2673–2675, «sin llamadas»:** ejecutan la utilidad o la calculadora y comparan la salida exacta.
- **Números «ausentes»** (19, 331, 388, 1245, 2294, 2818, 2921, 2924, 3154): están escritos como
  expresión (`64 * 1024`).
- **359, 362, 363:** comparan el errno en el brazo del `match`.
