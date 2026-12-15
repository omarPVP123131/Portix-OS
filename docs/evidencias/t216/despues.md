# T-216 · salida DESPUÉS del cambio

Árbol de T-216, gcc 14.2.0 (Debian 14.2.0-19), `-std` por defecto (`gnu17`), 2026-11-28.
Antes: [`antes.md`](antes.md).

## Los tres avisos, corregidos sin cambiar el código generado

- `scripts/diag/p_tuberia2.c`: fuera `static char const *ESTADO;`, que nadie usaba.
- `scripts/diag/p_socketpair.c` y `p_sp_stdio.c`: en `num()`, el `if(v==0)…;while(…){…}if(neg)…;`
  de una línea pasa a una sentencia por línea. Es el mismo código; gcc avisaba porque el `while`
  parecía guardado por el `if`.

Orden de `preparar_imagen.sh` (sin `-W`), comparada con la huella de antes:

```
49f2ee0c93c0482c8c400e8d3e2424ca97d6af6bdbb28fe84730d3f3d9bec71f  p_socketpair
7ce2d830b041d99c460de4b2f768247cf5b67f2618ea9a7def32a4495240042f  p_sp_stdio
1b029ff678555459a84cfec56258207e28bdc407d39f9d6f8f8f452b0aca0dfd  p_tuberia2
IDENTICOS
```

## Las órdenes de compilar, con `-Werror`

- `scripts/preparar_t006_sondas.sh`: el array `raw` de `compile_raw` lleva `-Wall -Wextra -Werror`
  (las 25 variantes crudas; `t006_ppoll_native` ya no las pasa aparte). `bash
  scripts/preparar_t006_sondas.sh`: `[OK] 31 fixtures`.
- `scripts/diag/preparar_imagen.sh`: los 6 diagnósticos crudos, con `-Wall -Wextra -Werror`; los 6
  compilan.
- `scripts/headless_runner.py` (T-005, T-017, T-018), `scripts/linea_base.py` (`px-banco`) y
  `scripts/build.py` (`crt0.s`, `libc.c`, `c_apps`) toman las opciones de `AVISOS` de
  `scripts/c_del_repo.py`, el mismo sitio del que las comprueba.

## Un aviso nuevo ya rompe la compilación

El mismo `static int t216_sin_usar;` de antes:

```
$ gcc -O1 -static -pthread -Wall -Wextra -Werror -o t005_hilos t005_hilos.c   # orden del runner con AVISOS_C, con «static int t216_sin_usar;»
/var/tmp/t216/t005.c:96:12: error: 't216_sin_usar' defined but not used [-Werror=unused-variable]
   96 | static int t216_sin_usar;
      |            ^~~~~~~~~~~~~
cc1: all warnings being treated as errors
salida: 1
```

```
$ python3 -c "import linea_base; linea_base.compilar_banco(...)"   # px-banco con «static int t216_sin_usar;»
/home/user/Portix-OS/userland/c_linux/px-banco.c:313:12: error: ‘t216_sin_usar’ defined but not used [-Werror=unused-variable]
  313 | static int t216_sin_usar;
cc1: all warnings being treated as errors
subprocess.CalledProcessError: Command '['/usr/bin/gcc', '-static', '-O2', '-Wall', '-Wextra', '-Werror', '-o', '/var/tmp/t216/px', '/home/user/Portix-OS/userland/c_linux/px-banco.c', '-lpthread']' returned non-zero exit status 1.
salida: 1
```

Y el comprobador del repo, que corre en `check_repo.py` (job «Comprobaciones del repositorio»):

```
[FAIL] userland/c_linux/px-banco.c (-static -O2 -pthread): no compila con -Wall -Wextra -Werror: userland/c_linux/px-banco.c:313:12: error: ‘t216_sin_usar’ defined but not used [-Werror=unused-variable]
C del repo con avisos o fuera del inventario: 1
salida: 1
```

## El árbol tal cual pasa

`python3 scripts/c_del_repo.py`:

```
[PASS] C del repo: 49 ficheros (53 variantes) compilan con -Wall -Wextra -Werror; ningún .c fuera del inventario; los guiones compilan con -Werror
```

La CI corre en ubuntu-26.04, cuyo gcc puede tener otro `-std` por defecto (C23 desde gcc 15). Las 53
variantes también compilan sin avisos con `-std=gnu23 -Wall -Wextra -Werror`: 0 errores.

`python3 scripts/check_repo.py`: `[PASS] Todas las comprobaciones rápidas del repositorio` (667
pruebas unitarias, 17 nuevas en `scripts/test_c_del_repo.py`).

## La suite

Trozo `rust-hilos` en local (el que compila `t005_hilos.c`, `t017_exec_hilo.c` y `t018_futex_pi.c`
con la orden nueva), tras `build.py --no-run`:

```
  T-005: t005_hilos.c compilado por el gcc del anfitrion (-static -pthread, glibc) [PASS]
  T-017: t017_exec_hilo.c compilado por el gcc del anfitrion (-static -pthread, glibc) [PASS]
  T-018: t018_futex_pi.c compilado por el gcc del anfitrion (-static -pthread, glibc) [PASS]
  TOTAL: 83 | PASSED: 83 | FAILED: 0
RUNNER_RC=0
```
