# T-221 · DESPUÉS del cambio

## Lo que cambia

- **TEST 4934:** lanza tantos hijos como la carga previa + 3 (de 3 a 12). Las tareas ejecutables
  quedan al menos 2 por encima de la carga, y una muestra la mueve 0,16 o más. Sigue comprobando lo
  mismo: que `procs_running` y `/proc/loadavg` ven a los hijos, que la carga de 1 min cambia y que
  `sysinfo` dice lo mismo.
- **`[T-011] bench del nucleo`** (runner): «constante» exige que coincidan los µs de la lectura fría
  **y** los de la segunda pasada (la caché), además de la RAM. Si falla, dice las dos cifras.
- **TEST 4965 y 4979:** las sondas dejan su etapa en una página compartida: víctima creada, hijos
  de carga, ronda del bucle de `ptrace`, `kill` y `waitpid` de cada hijo, y espera de la víctima.
  El padre las espera 120 s como mucho (duran unos 5 s). Si se agota, mata a la sonda y a sus hijos
  de carga, imprime `[T4965-VIGIA]` o `[T4979-VIGIA]` con la etapa, y la prueba falla con el bit 4.
  Antes, la suite se paraba hasta su límite de 420 s sin decir dónde.

## El vigía, probado

Con un modo de prueba local, que no se sube porque la CI no lo ejecutaría (regla de T-222):
`test_posix --t221v` lanza una sonda que se cuelga a propósito en la etapa 3, con un límite de 5 s:

```
[T9999-VIGIA] la sonda (pid 3) no informo en 5 s: etapa 3 (bucle de ptrace (valor = ronda)), valor 77, tick 351 (ahora 855); hijos de carga [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
[T221-VIGIA-PRUEBA] f=0x10
```

## Buscando el cuelgue

El mismo modo local, `test_posix --t221 N`, repite N veces las dos sondas:

```
[T221-FIN] 60 rondas: 4965 fallo 0 veces, 4979 fallo 0 veces
[T221-FIN] 20 rondas: 4965 fallo 0 veces, 4979 fallo 0 veces
```

En las 60 primeras, con una traza por etapa, el `kill` y el `waitpid` de un hijo de carga
tardaron como mucho 12 ticks en la 4965 y 19 en la 4979 (720 de cada), y la víctima, 1 tick. El
cuelgue no se reprodujo, así que su causa no está medida. Si vuelve, la etapa saldrá en la
anotación del fallo.

## 20 pasadas seguidas de `--solo posix` con el código final

Misma build para las 20 (`--sin-build`), en TCG:

```
rondas con 4934, 4965 y 4979 en PASS: 20 / 20
fallos distintos en las 20: ['L2b', 'T-001', 'TEST 2651']
lineas VIGIA: 0
carga antes->despues: 1.17->1.40 2.28->2.58 2.28->2.58 2.12->2.43 2.36->2.57 2.05->2.28 2.12->2.43 2.28->2.50 1.94->2.19 2.29->2.51 2.29->2.59 2.36->2.65 1.40->1.69 2.28->2.50 1.82->2.08 2.36->2.57 2.28->2.50 2.12->2.35 1.82->2.00 2.12->2.43
empezando cerca de 2 (1,80..2,20): 8
```

- T-001 y L2b son los de siempre con `--solo`.
- TEST 2651 compara la versión del runner con la de la imagen. Fallaba porque subí la versión a
  2.2.0-alpha.6 con las pasadas ya en marcha sobre la build de la alpha.5; no tiene que ver con
  este ticket. La suite rápida de abajo se hizo con la build nueva.

Antes del vigía, con sólo el cambio de la 4934, otras 20 pasadas seguidas dieron lo mismo: 4934,
4965 y 4979 en PASS las 20, y sólo T-001 y L2b fallaron. 13 de esas empezaban cerca de 2
(de 1,99 a 2,20).

## Suite rápida

Con la build nueva (2.2.0-alpha.6):

```
  TEST 2651: Unified Version 2.2.0-alpha.6 Verification [PASS]
  TEST 4934: /proc/stat, /proc/loadavg, /proc/uptime y sysinfo reales [PASS]
  TEST 4965: PEEK y CLEARWATCHPOINTS sin ESRCH con la tabla ocupada por otra CPU (T-167) [PASS]
  TEST 4979: SETWATCHPOINT, GETWATCHPOINTS, SETBPCONDN, SETBPCIGNORE y CLEARBPCOND con la tabla de procesos ocupada por la otra CPU, sin EAGAIN ni conjunto vacio falso (T-174) [PASS]
  ✓ [T-011] bench del nucleo: cifras medidas, no constantes [PASS] (arranque 1275 ms, RAM 112496/524120 KiB, heap 2777+62758=65536 KiB, ext2 252431 KiB/s frio / 1573771 KiB/s cache, 17751/128 aciertos/fallos; 2 ejecuciones distintas)
  TOTAL: 2811 | PASSED: 2811 | FAILED: 0
RUNNER_RC=0
```

## CI

Run 49704154475 (`6087bcf`), conclusión `success`, todos los trozos de la suite completa en verde.
Anotación de la certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3175 | PASSED: 3175 | FAILED: 0  (esperadas: 3175)
```
