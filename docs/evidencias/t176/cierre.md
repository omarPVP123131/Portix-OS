# T-176: cierre (2026-12-18)

El cuelgue intermitente del paso FIFO de T-015 tenía dos causas. Las dos están arregladas y cada una tiene su prueba en la suite.

## Causas

| Ticket | Causa | Prueba que falla con el núcleo anterior |
|---|---|---|
| T-254 (`7f0bea9`) | Una señal entregada desde el tick sobre un `rt_sigsuspend` rebobinado: tras `rt_sigreturn` la llamada se repetía sin la señal y busybox `sh` dormía para siempre en `wait`, con su hijo zombi sin recoger. Es el cuadro de T-171: el shell «Running» en `wait_hlt_preemptible` y las dos CPU en `hlt`. | `scripts/prueba_t015.sh 60 4` en el runner. Con el núcleo de `f36d5cd` colgó 2 de 2 arrancadas con 150 vueltas y 12 huérfanos; con el arreglo pasó 3 de 3. |
| T-255 (`a035a92`) | La espera de señal en el núcleo (bucle de `hlt`) seguía `Running`. Cada `sched_yield` de otro proceso le daba la CPU hasta el siguiente tick: 26 M ciclos por cesión, y el trozo lenguajes perdía 15 comprobaciones por tiempo. | «Ring 3: sched_yield < 500000 ciclos de media sin nadie mas listo (T-255)». |

## Repeticiones con el núcleo de `a035a92`

Las cuatro se hicieron con `--sin-build` sobre la imagen que ya había usado la suite completa anterior, que es el caso que colgaba en T-171.

| Repetición | Trozo lenguajes | `prueba_t015.sh` (2 pasadas por trozo) | `sched_yield` (ciclos por cesión) |
|---|---|---|---|
| 1 | 128/128/0 | PASS, PASS | 22 582 |
| 2 | 128/128/0 | PASS, PASS | 21 819 |
| 3 | 128/128/0 | PASS, PASS | 16 578 |
| 4 | 128/128/0 | PASS, PASS | 16 648 |

Antes de T-255, con solo el arreglo de T-254, la misma tanda dio 127/127 en tres repeticiones y 112/127 en la cuarta, con 26 032 050 ciclos por cesión.

La suite completa de `a035a92` dio 3237/3237/0 en local y en la CI (run 50192965949, con 2858/2858/0 en la suite rápida de la ISO).
