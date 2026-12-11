# T-191 · salida ANTES del cambio

Núcleo de `81c15fb` sin el arreglo, con las pruebas nuevas de `test_posix` (TEST 4985 y 4986) y la instrumentación que necesitan:

- el contador `cerrojos_con_espera_en_aviso_irq` de `/proc/ipc` (T-186) cubre ahora todo el manejador de la IRQ 1 (teclado) y de la 12 (ratón) del núcleo, con ruta o sin ella;
- el contador `IRQ1_TERMINADAS` (manejadores de la IRQ 1 que han terminado);
- la línea `despertares_teclado_aplazados` de `/proc/ipc` (sin el arreglo siempre vale 0);
- el gancho de prueba `irq1_con_tabla` de `/proc/ipc`.

Ejecutado con `headless_runner.py --solo http,posix`, dos CPU, 2026-11-28.
Resumen: TOTAL: 2505 | PASSED: 2501 | FAILED: 4. Fallan las TEST 4985 y 4986; los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo` no ejecuta.

## Los defectos

1. **`wake_stdin_blocked`**, llamada desde la IRQ 1 sin ruta (`irq1_handler_rust`), buscaba el pid del lector con `process_by_pid`, que toma la tabla de procesos con `lock()`. Si la CPU interrumpida ya tenía la tabla, giraba para siempre con IF=0. El bombeo del terminal del escritorio (`bombear_teclado_desde_irq`, desde el tick) llamaba a la misma función.
2. **`sys_read_stdin`** (stdin de la consola y `/dev/tty`): al bloquearse con otro proceso listo devolvía `(0, new_rsp)` sin rebobinar la llamada. El lector recibía **0**, un EOF falso, al despertar, en vez de su línea; un shell lo toma como fin de la entrada. Este segundo defecto lo encontró la primera ronda de estas pruebas; el usuario decidió arreglarlo dentro de T-191.

## Las pruebas

### TEST 4985: la IRQ 1 sin ruta no toma cerrojos con espera

Un hijo abre `/dev/tty` y lo lee 8 veces. Antes de cada lectura avisa por una tubería; el padre (root) espera 5 ticks, para que ya esté bloqueado en el teclado, y mete un Intro (0x1C) por el i8042 (0xD2). Se comprueban dos cosas:

- que `cerrojos_con_espera_en_aviso_irq` no sube;
- que el lector lee sus 8 líneas sin que ningún `read` devuelva 0. Un 0 lo cuenta y vuelve a leer; sale con 10 + n si hubo n EOF falsos.

### TEST 4986: la IRQ 1 termina con la tabla de procesos ocupada

El hijo (root) va en la CPU 1; el lector, en la CPU 0, que es la que recibe la IRQ 1. Cuatro veces, con el lector ya bloqueado (10 ticks), escribe `irq1_con_tabla` en `/proc/ipc`. Con ese gancho, el núcleo:

1. toma la tabla de procesos en la CPU 1 (la syscall corre con IF=0);
2. mete un Intro en el i8042;
3. no suelta la tabla hasta que el manejador de la IRQ 1 de la CPU 0 ha **terminado** (`IRQ1_TERMINADAS` sube) o pasan ~200 ms de TSC (si la CPU 0 gira dentro de la IRQ, el tick no avanza). Devuelve -ETIME (-62) si no terminó.

Se comprueban tres cosas: que la IRQ termina las 4 veces, que el lector lee sus 4 líneas solo (sin EOF falsos ni rescates) y que `despertares_teclado_aplazados` sube. En esta ronda la prueba exigía 4 aplazados; después se rebajó a al menos 1 (ver [`despues.md`](despues.md)). Con 0 aplazados, como aquí, falla igual.

Si el lector no termina en 3 s, el padre lo suelta con más Intro: SIGKILL no despierta a un proceso bloqueado sin plazo (T-190).

## Salida

Ronda 2 (`notas/t191/antes_ronda2.txt`):

```
[T4985-SONDA] 8 Intro (i8042, sin ruta) con el lector bloqueado en /dev/tty: tomas_con_espera_en_aviso_irq=7 (de Some(0) a Some(7)); lector termino_solo=true salida=17 rescates=0 montaje_mal=0
[TEST 4985] FAIL: fallos_sonda=0x3 (bits: 0 la IRQ tomo cerrojos con espera, 1 el lector no leyo sus 8 lineas o algun read dio 0, EOF falso (salida 10+n), 2 sin montaje)
[T4986-SONDA] 4 Intro (i8042, sin ruta) con la tabla de procesos tomada en la CPU 1: irq_sin_terminar=3 despertares_aplazados=0 (de Some(0) a Some(0)); lector termino_solo=true salida=13 rescates=0 montaje_mal=0 (ultimo error del gancho -62)
[TEST 4986] FAIL: fallos_sonda=0x7 (bits: 0 la IRQ no termino con la tabla ocupada, 1 el lector no desperto solo o algun read dio 0, EOF falso (salida 10+n), 2 faltan despertares aplazados, 3 sin montaje)
```

Lectura de la salida:

- **TEST 4985:**
  - 7 de los 8 Intro tomaron la tabla con espera desde la IRQ; en el otro la IRQ no tomó nada (esta ronda no mide por qué; basta una toma para el fallo);
  - el lector leyó sus 8 líneas, pero 7 `read` devolvieron antes 0 (salida 17).
- **TEST 4986:**
  - en 3 de las 4 rondas la IRQ no terminó mientras la CPU 1 tenía la tabla (-62): giraba en `lock()`, y solo siguió cuando el gancho soltó la tabla por tiempo;
  - 3 EOF falsos (salida 13);
  - ningún despertar aplazado (sin el arreglo no existe ese camino).

## La primera ronda

La primera versión del lector salía con 5 en cuanto un `read` devolvía 0 o menos (`notas/t191/antes_ronda1.txt`): una toma con espera, un -62 y el lector fuera tras la primera lectura. Así apareció el EOF falso; la ronda 2 lo cuenta en vez de abandonar.
