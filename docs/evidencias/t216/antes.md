# T-216 · salida ANTES del cambio

Árbol de `a398264` (el registro de T-214), en un `git worktree` aparte, gcc 14.2.0 (Debian 14.2.0-19),
cuyo `-std` por defecto es `gnu17`; ningún guion pasa `-std`, así que ese es «el que ya compila».
2026-11-28.

## Quién compila C en el repo y con qué

| Fichero | Lo compila | Opciones de aviso |
|---|---|---|
| `scripts/sondas/t006_*.c` crudas (`_start` sin libc, 25 variantes) | `scripts/preparar_t006_sondas.sh`, `compile_raw` | ninguna, salvo `t006_ppoll_native` (`-Wall -Wextra -Werror`) |
| `scripts/sondas/t006_*.c` con glibc (6) | `scripts/preparar_t006_sondas.sh` | `-Wall -Wextra -Werror` |
| `scripts/sondas/t005_hilos.c`, `t017_exec_hilo.c`, `t018_futex_pi.c` | `scripts/headless_runner.py` (suite, trozo rust-hilos) | ninguna |
| `scripts/sondas/t019_esperas.c` | `scripts/sonda_t019_esperas.py` | `-Wall -Wextra -Werror` |
| `scripts/diag/p_tuberia2.c`, `p_socketpair.c`, `p_sp_stdio.c`, `p_epoll.c`, `p_fionbio.c`, `p_clone_tid.c` | `scripts/diag/preparar_imagen.sh` | ninguna |
| `scripts/diag/p_rwlock_fork.c`, `p_oom.c`, `p_tuberia3.c`, `p_sendto.c`, `p_pty.c` | `scripts/diag/preparar_imagen.sh` | `-Wall -Wextra -Werror` |
| `userland/c_linux/px-banco.c` | `scripts/linea_base.py` (CI: línea base y perfil con KVM) | `-Wall -Wextra` |
| `userland/libc/src/libc.c` (+ `crt0.s`) | `scripts/build.py`, `_compile_c_userland` | `-Wall -Wextra` (`crt0.s`, ninguna) |
| `userland/c_apps/hello_c.c`, `calc_c.c` | `scripts/build.py`, `_compile_c_userland` | ninguna |

`_compile_c_userland` no se llama desde T-029 (no se distribuyen utilidades propias en C), pero el
fichero sigue ahí y su C también cuenta. `scripts/diag/pth_test.c` y `sig_test.c` se compilan a mano,
estáticos (los sirve `scripts/diag/pth_diag.py`), y `scripts/sondas/t006_stdin.c` no lo compila ningún
guion: entran con las opciones de sus vecinos.

Fuera, con motivo: `userland/linux-gui/` (terceros, decisión del usuario), `legacy/` (archivo: nada lo
compila), `scripts/pcc_prueba*.c` y `scripts/prueba_tcc.c` (los compilan PCC, TCC y el gcc de Alpine
dentro de Portix: prueban el compilador invitado) y `docs/evidencias/t178/replica_uv_spawn.c`
(evidencia: necesita las fuentes de libuv, que no están en el repo).

## Cuántos avisos da hoy cada fichero con `-Wall -Wextra`

`python3 scripts/c_del_repo.py --avisos` (el inventario de arriba, cada variante con sus opciones):

```
  1  scripts/diag/p_tuberia2.c  [-O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie]  (scripts/diag/preparar_imagen.sh)
       scripts/diag/p_tuberia2.c:33:20: warning: ‘ESTADO’ defined but not used [-Wunused-variable]
  1  scripts/diag/p_socketpair.c  [-O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie]  (scripts/diag/preparar_imagen.sh)
       scripts/diag/p_socketpair.c:22:2: warning: this ‘if’ clause does not guard... [-Wmisleading-indentation]
  1  scripts/diag/p_sp_stdio.c  [-O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie]  (scripts/diag/preparar_imagen.sh)
       scripts/diag/p_sp_stdio.c:19:2: warning: this ‘if’ clause does not guard... [-Wmisleading-indentation]
TOTAL avisos: 3 en 53 variantes
```

Las otras 50 variantes (49 ficheros) no dan ninguno.

## El comprobador nuevo sobre ese árbol

`python3 scripts/c_del_repo.py` copiado al árbol de `a398264`:

```
[FAIL] scripts/preparar_t006_sondas.sh:14: compila C sin -Werror (RFC-0024, regla 9; T-216): "$CC" "${raw[@]}" "$@" -o "$OUT/$name" "$SRC/$file.c"
[FAIL] scripts/diag/preparar_imagen.sh:25: compila C sin -Werror (RFC-0024, regla 9; T-216): gcc -O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie        -o "build/diag-bin/$nombr
[FAIL] scripts/headless_runner.py:3093: compila C sin -Werror (RFC-0024, regla 9; T-216): ["gcc", "-O1", "-static", "-pthread", "-o", _t005_bin, _t005_src]
[FAIL] scripts/headless_runner.py:3126: compila C sin -Werror (RFC-0024, regla 9; T-216): ["gcc", "-O1", "-static", "-pthread", "-o", _t017_bin, _t017_src]
[FAIL] scripts/headless_runner.py:3286: compila C sin -Werror (RFC-0024, regla 9; T-216): ["gcc", "-O1", "-static", "-pthread", "-o", _t018_bin, _t018_src]
[FAIL] scripts/linea_base.py:345: compila C sin -Werror (RFC-0024, regla 9; T-216): [gcc, "-static", "-O2", "-Wall", "-Wextra", "-o", str(destino), str(FUENTE), "-lpthread"]
[FAIL] scripts/build.py:1687: compila C sin -Werror (RFC-0024, regla 9; T-216): [gcc, "-c", "-nostdlib", str(crt0_s), "-o", str(crt0_o)]
[FAIL] scripts/build.py:1689: compila C sin -Werror (RFC-0024, regla 9; T-216): [gcc, "-c", "-nostdlib", "-fno-builtin", "-fno-stack-protector", "-Wall", "-Wextra", f"-I{inc_dir}",
[FAIL] scripts/build.py:1711: compila C sin -Werror (RFC-0024, regla 9; T-216): [ gcc, "-static", "-nostdlib", "-fno-builtin", "-fno-stack-protector", "-no-pie", f"-I{inc_dir}", f"
[FAIL] scripts/diag/p_tuberia2.c (-O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie): no compila con -Wall -Wextra -Werror: scripts/diag/p_tuberia2.c:33:20: error: ‘ESTADO’ defined but not used [-Werror=unused-variable]
[FAIL] scripts/diag/p_socketpair.c (-O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie): no compila con -Wall -Wextra -Werror: scripts/diag/p_socketpair.c:22:2: error: this ‘if’ clause does not guard... [-Werror=misleading-indentation]
[FAIL] scripts/diag/p_sp_stdio.c (-O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie): no compila con -Wall -Wextra -Werror: scripts/diag/p_sp_stdio.c:19:2: error: this ‘if’ clause does not guard... [-Werror=misleading-indentation]
C del repo con avisos o fuera del inventario: 12
checker_rc=1
```

## Un aviso nuevo no para nada

Un `static int t216_sin_usar;` añadido a una sonda de la suite y a `px-banco.c`, compilados con la
orden exacta de su guion:

```
$ gcc -O1 -static -pthread -o t005_hilos t005_hilos.c   # con «static int t216_sin_usar;» añadido (orden del runner)
salida: 0
```

```
$ gcc -static -O2 -Wall -Wextra -o px-banco px-banco.c -lpthread   # con «static int t216_sin_usar;» añadido (orden de linea_base.py)
/var/tmp/t216/px.c:313:12: warning: 't216_sin_usar' defined but not used [-Wunused-variable]
  313 | static int t216_sin_usar;
      |            ^~~~~~~~~~~~~
salida: 0
```

El runner ni lo ve (sin `-W`); la línea base lo imprime y sigue.

## Huella de los tres binarios con aviso

Para comprobar después que la corrección no cambia el código generado (orden de `preparar_imagen.sh`,
sin `-W`):

```
49f2ee0c93c0482c8c400e8d3e2424ca97d6af6bdbb28fe84730d3f3d9bec71f  p_socketpair
7ce2d830b041d99c460de4b2f768247cf5b67f2618ea9a7def32a4495240042f  p_sp_stdio
1b029ff678555459a84cfec56258207e28bdc407d39f9d6f8f8f452b0aca0dfd  p_tuberia2
```
