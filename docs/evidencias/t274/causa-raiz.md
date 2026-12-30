# T-274: el muestreo del profiler entraba en resonancia con las rondas del bench

## Síntoma

En la CI de `4338129` (2026-12-20, run 50596902886, 2.2.0-alpha.18) el
trozo ring3 dio 182/183 con este único fallo:

```
Profiler: top de simbolos reales (burn_fnv/burn_collatz) coincide con TSC [FAIL] (muestreo 52% vs TSC 75%, n=105/94)
```

La comprobación (`_check_top_symbols` en `scripts/headless/serial_io.py`)
exige que el reparto entre `burn_fnv` y `burn_collatz` medido por muestreo
del profiler coincida con el medido por TSC dentro de ±12 puntos. Con
unas 200 muestras, la desviación típica es de unos 3 puntos; la diferencia
de 23 no es azar.

## Qué mide cada número

- **TSC:** dentro de `portix-bench cpu`, cada ronda abre dos ventanas con
  `rdtsc` (antes del bloque de 3 llamadas a `burn_fnv`, entre medias y
  tras `burn_collatz`) y suma los deltas. Es tiempo de reloj del proceso
  atribuido a cada función, incluidos los huecos si el proceso es
  expulsado dentro de una ventana.
- **Muestreo:** `schedule_tick` (tick de 100 Hz, en cada CPU) lee el RIP
  interrumpido del proceso actual de esa CPU y, si venía de Ring 3, lo
  atribuye al símbolo del ELF (`sample`/`attribute_symbol` en
  `kernel/src/system/devsuite/profiler.rs`). La comparación es *dentro*
  del bench: `burn_fnv/(burn_fnv+burn_collatz)` muestreado frente al TSC.

## Descartes

- **Expropiación dentro de las ventanas TSC (que el TSC se desvíe):**
  con n=105+94=199 muestras en 2 s a 100 Hz, el bench era el proceso
  actual en prácticamente cada tick de su CPU. Para inflar el TSC de
  `burn_fnv` en 23 puntos harían falta ~0,46 s de huecos atribuidos casi
  todos al bloque de `burn_fnv`, y entonces las muestras atribuidas a las
  dos funciones caerían en la misma proporción (~150, no 199).
- **Migración:** el muestreo sigue al proceso actual de cada CPU y las
  ventanas TSC viajan con el proceso; migrar no selecciona un segmento
  de la ronda. No produce un sesgo del 23 %.
- **Atribución por símbolo:** ambos símbolos aparecen con conteos sanos
  (105/94) y el proceso es el mismo; no es un fallo de tabla de símbolos
  (eso daría ceros o <desconocido>, como el `n=0/0` histórico de T-256).

## Causa: resonancia entre la ronda fija y el tick

El tick del planificador hace dos cosas a la vez: **muestrea** el RIP y
**expulsa** al proceso al vencer su cuanto. El bench original repetía en
cada ronda exactamente el mismo trabajo (3×200000 + 1×200000
iteraciones), es decir, una carga estrictamente periódica de periodo R.

Si R es estable y (10 ms mod R)/R se acerca a una fracción de denominador
pequeño (por ejemplo 1/2), las fases de la ronda en los instantes de
muestreo se agrupan en unos pocos puntos que se repiten — reforzados
porque cada reanudación tras una expulsión ocurre en una frontera de
tick — y el reparto muestreado deja de ser proporcional al tiempo: con
dos puntos de fase, `burn_fnv` puede muestrear ~50 % aunque su tiempo
real sea el 75 %. Es el patrón de la CI (52 %).

A velocidad nativa (KVM en CI) R es estable y la resonancia aparece
según la velocidad del anfitrión, de ahí lo intermitente. Bajo TCG en
local, la duración de la ronda varía con la carga del anfitrión (medido:
884…1116 rondas en 2 s con el bench fijo, ±12 %), las fases se reparten
y el muestreo coincide con el TSC — las 5 sondas locales con el bench
original quedaron dentro de ±5 puntos (`repro/probe-stock.txt`). Como el
sandbox no tiene `/dev/kvm`, el fallo no reproduce en local.

**Se desvía el muestreo**, por resonancia con la carga periódica de la
propia comprobación, no el TSC ni el profiler para trabajo no periódico
(la limitación clásica de todo muestreo periódico fijo).

## Arreglo

`userland/bin/portix-bench/src/cpu_load.rs`: las iteraciones de cada
llamada varían por ronda (LCG sembrado con el TSC de arranque,
150000–250000 en torno a las 200000 nominales; la media 3:1 no cambia).
La fase de la ronda en los ticks se reparte entonces al azar a cualquier
velocidad de anfitrión, y muestreo y TSC vuelven a medir lo mismo. Las
ventanas TSC siguen midiendo el trabajo real de cada llamada, así que
la referencia no se toca; el núcleo tampoco. La tolerancia ±12 se
mantiene.

## Validación

- **26 pasadas seguidas** de `portix-bench cpu 2` con el escritorio
  abierto (arranque nuevo en cada una, escritorio de `init` presente y
  consola al frente, igual que en la suite): todas dentro de ±12 puntos,
  desviación máxima 9 (detalle en `repro/probe-fix.txt`).
- **Sección «Ring-3 ELF Binary Loader» completa** con el bench nuevo:
  la comprobación del profiler pasa (muestreo 60 % vs TSC 58 %, n=120/79;
  `repro/pasada-fix.log.gz`). Quedan los 3 FAIL conocidos del cierre con
  `--only` (L2/L2b/T-001 de `debugfs`, ajenos).
- **CI:** en la run 52653330745 (`dd07f1c`, con `[full suite]`) el trozo
  ring3 pasó entero en verde bajo KVM: 189/189 (`PASS=378 FAIL=0`), con
  solo `portix-bench` recompilado. Esa run no emitió certificación porque
  el trozo languages falló dos comprobaciones ajenas (las de la Ayuda de
  primer arranque, registradas como T-299).

## Notas de reproducción

- Las sondas usan el arnés de la casa (`PortixHeadlessRunner`): arranque,
  escritorio abierto y consola al frente, `run portix-bench cpu 2` y
  lectura de `/proc/profiler` con la misma regex que la comprobación.
- Una sonda con el escritorio sin aparecer no llegó a ejecutar el bench;
  se contó inválida y no forma parte de las 26 (con el bench fijo).

