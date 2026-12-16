# T-220 · ANTES del cambio

Árbol de `00ed405`, 2026-11-28. En local, sin KVM: `--sistemas portix --accel tcg`.

## La línea base no terminaba en la CI

En la CI, el paso «Línea base con KVM» salía siempre con 124: el `timeout 2100` lo mataba (runs
48935966266 y 49521756768; en la segunda, 35:00 exactos). Como el paso tiene
`continue-on-error: true` y el script con `--ci` salía 0 aunque fallara algo, el job quedaba en
verde. Los logs de los jobs piden permisos de administrador (403), y el script no escribía nada
entre `=== sistema ===` y el final de cada sistema: no se veía dónde se paraba.

## Dónde se paraba

La misma orden en local, con `scripts/linea_base.py` sin tocar, no pasó de la primera línea en
13 minutos. QEMU estaba casi parado (6,6 % de CPU). La pila del script, con `py-spy dump`:

```
Thread 28800 (idle): "MainThread"
    VM.esperar (scripts/linea_base.py:487)
    medir_portix.<locals>.consola (scripts/linea_base.py:720)
    medir_portix (scripts/linea_base.py:747)
    main (scripts/linea_base.py:809)
```

La línea 747 es `consola(f"run /root/px-banco /root {ms} {reps}", "BANCO-FIN", 3600)`: espera
una hora a que px-banco escriba `BANCO-FIN`.

## Por qué no llegaba `BANCO-FIN`

Con la consola de Portix guardada según llegaba, px-banco hacía 8 medidas y salía con error:

```
BANCO fork_wait mediana=1057.4 min=1050.7 max=1141.1 unidad=us ops=1400
[FORK] parent PID=3 created child PID=1406
...
PROC: exit PID=1406 name='/root/px-banco' code=32512 ...
BANCO-ERROR execve errno=127
PROC: exit PID=3 name='/root/px-banco' code=3 ...
[RUN] ext2 sincronizado: prompt en camino
```

`code=32512` es la salida 127 del hijo: su `execve` de sí mismo falló. `curl` guarda
`/root/px-banco` con permisos 0644, y desde T-189 `execve` exige el permiso de ejecución
(`permiso_ejecutar` en `sys_execve`). La consola `run` carga el ELF sin esa comprobación, así que
la primera ejecución sí funcionaba. px-banco sale al primer fallo con `BANCO-ERROR` y nunca escribe
`BANCO-FIN`, de modo que el script esperaba sus 3600 s con Portix (y otros tantos con Portix sin
trazas). Con el `timeout 2100` de fuera, Alpine y Debian no llegaban a medirse.
