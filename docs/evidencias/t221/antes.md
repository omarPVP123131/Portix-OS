# T-221 · ANTES del cambio

Árbol de `7aa0f75` (2.2.0-alpha.5), 2026-11-28. Lo que el ticket recoge, con la fuente de cada fallo.

## TEST 4934: la carga de 1 min que «no cambia» en 6 s

- [T-189](../t189/despues.md): falló una vez con la carga ya en 2,02.
- [T-190](../t190/despues.md): la run 49032348891 dio 3158/3159 por la TEST 4934.
- [T-186](../t186/despues.md): falló con la carga en 2,08, que no llegó a moverse.

La prueba lanza **dos** hijos que calculan, lee `/proc/loadavg` y exige que la carga de 1 min
cambie antes de 6 s. El núcleo toma una muestra cada `LOAD_FREQ` = 5 s + 1 tick, como Linux, así
que en esa ventana cabe una sola.

### La causa, medida con la cuenta exacta del núcleo

[`simular_carga.py`](simular_carga.py) copia `calc_load` y `entero_y_centesimas` de
`kernel/src/process/carga.rs` (punto fijo de 11 bits, `EXP[0]` = 1884) y cuenta, para cada carga
mostrada, cuántos valores internos siguen mostrando lo mismo después de una muestra:

```
ejecutables=2: cargas mostradas que una muestra puede dejar igual: 1.89 1.90 1.91 1.92 1.93 1.94 1.95 1.96 1.97 1.98 1.99 2.00 2.01 2.02 2.03 2.04 2.05 2.06 2.07 2.08 2.09 2.10
carga 2.02, 2 ejecutables: 17/21 valores internos no cambian con una muestra
carga 2.08, 2 ejecutables: 6/21 valores internos no cambian con una muestra
carga 2.02, 5 ejecutables: 0/21 valores internos no cambian con una muestra
carga 2.08, 5 ejecutables: 0/21 valores internos no cambian con una muestra
```

Una muestra acerca la media a las tareas ejecutables en un 8 % de la distancia (1 − 1884/2048).
Con la carga cerca de 2 (la dejan las pruebas anteriores) y dos hijos ejecutables, ese 8 % es menos
de una centésima, y `/proc/loadavg` muestra lo mismo. Las dos cargas de los fallos, 2,02 y 2,08,
están en esa zona. El núcleo calcula bien: es la cuenta de Linux. Lo que no se sostenía era la
prueba, que esperaba un cambio visible con una sola muestra cerca del equilibrio.

## `[T-011] bench del nucleo` en el trozo ring3

La run 49651514776 (`13075b3`) dio 3174/3175. La anotación:

```
[T-011] bench del nucleo: cifras medidas, no constantes (dos ejecuciones identicas: cifra constante, no medida)
```

El runner ejecuta `bench` dos veces y declara «constante» si coinciden los µs de la lectura fría
de ext2 **y** la RAM usada. La RAM usada no cambia entre dos `bench` seguidos, así que la condición
era en la práctica un solo número: los µs de leer el mismo fichero en frío, que con KVM pueden
repetirse. Una constante cableada repite *todas* las cifras; dos medidas reales casi nunca repiten
a la vez la lectura fría y la de la caché.

## Cuelgues de 4965 y 4979

- [T-190](../t190/despues.md): «En otra se colgó la TEST 4965 (`ptrace` con 12 hijos de carga),
  que pasó en la siguiente con la misma build y en esta. No se ha reproducido.» Fue en una pasada
  sin el cambio de los huérfanos de T-190.
- La 4979 se vio colgada (ticket T-221), sin traza guardada.
- Los fallos de las dos pruebas (`ESRCH` en la 4965 y `EAGAIN` o el conjunto vacío falso en la 4979,
  `fallos_sonda=0x3` en [T-174](../t174/antes.md)) los arreglaron T-167 y T-174 en el núcleo.

Las dos sondas corren en un hijo, y el padre lo espera leyendo una tubería **sin límite**. Si la
sonda no vuelve, la suite se para hasta su límite de 420 s y no dice en qué estaba.
