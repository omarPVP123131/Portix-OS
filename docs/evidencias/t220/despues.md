# T-220 · DESPUÉS del cambio

En local, sin KVM (`--accel tcg`), 2026-11-28. Las cifras de TCG no son las de la CI: aquí lo que
cuenta es que la línea base termina, que corta a tiempo y que un fallo se ve.

## Portix termina (antes, colgado una hora)

`--sistemas portix --accel tcg`, con la marcha que ahora escribe el script:

```
00:04:25 [linea-base] === portix ===
00:04:30 [linea-base] portix: arrancando
00:04:32 [linea-base] portix: prompt a los 1 s
00:05:00 [linea-base] portix: px-banco descargado
00:05:00 [linea-base] portix: px-banco en marcha
00:05:21 [linea-base] portix: px-banco terminó
00:05:21 [linea-base] portix: arranque 1.5 s, 13 medidas
00:05:21 | `fork` + `execve` (estático) + `waitpid` | 32.6 ms |
```

## Un límite corto la hace saltar

`--sistemas portix,portix-no-traces --accel tcg --ci --limite 40` (Portix solo tarda 56 s):

```
[linea-base] portix: px-banco en marcha
[linea-base] portix: px-banco falló o no terminó
[linea-base] portix: arranque 1.3 s, 2 medidas, ERROR: límite global de 40 s agotado durante la medida (px-banco no terminó: …
[linea-base] === portix-no-traces ===
[linea-base] portix-no-traces: sin medir: límite global de 40 s agotado
::error title=linea base portix::límite global de 40 s agotado durante la medida (px-banco no terminó: …
::error title=linea base portix-no-traces::sin medir: límite global de 40 s agotado
::notice title=linea base tcg::Línea base TCG — … | Arranque hasta la consola | 1.3 s | — |…
rc=1 en 40 s
```

Corta a los 40 s, publica las dos medidas hechas, da un `::error` por sistema y sale 1. En esa
prueba los `::error` salían partidos por los saltos de línea de la consola; ahora se escapan
(`%0A`), y lo comprueba `test_error_de_varias_lineas_es_una_sola_anotacion`.

## Un hallazgo más: el orden de los discos en Linux

La primera vuelta completa terminó (339 s, rc=1), pero Debian falló:

```
root@localhost:~# modprobe ext4 2>/dev/null; mkdir -p /mnt/b && mount -t ext4 /dev/sdb /mnt/b && sha256sum /mnt/b/px-banco; …
mount: /mnt/b: fsconfig() failed: /dev/sdb: Can't open blockdev.
```

```
[    5.868252] sd 0:0:0:0: [sdb] 6291456 512-byte logical blocks: (3.22 GB/3.00 GiB)
[    5.868252] sd 0:0:1:0: [sda] 131072 512-byte logical blocks: (67.1 MB/64.0 MiB)
[    7.837860] EXT4-fs (sdb1): mounted filesystem 6ca51413-… ro with ordered data mode.
```

Linux sondea los discos en paralelo: esta vez la raíz salió como `sdb` y el disco de px-banco como
`sda`. Ahora se busca por su etiqueta (`findfs LABEL=BANCO`), y un disco sin montar sale como «no se
montó el disco de px-banco», no como «px-banco no terminó». En la vuelta siguiente, Debian
encontró su disco en `/dev/sdb` y Alpine en `/dev/sda`, los dos con sus 13 medidas.

## La vuelta completa

`--accel tcg --ci --limite 1800` (lo mismo que la CI, sin KVM):

```
[linea-base] portix: arranque 1.3 s, 13 medidas
[linea-base] portix-no-traces: arranque 1.3 s, 13 medidas
[linea-base] alpine: arranque 20.9 s, 13 medidas
[linea-base] debian: arranque 49.0 s, 13 medidas
FIN rc=0 en 294 s
```

| Medida | Portix | Portix sin trazas | Alpine 3.25 | Debian 13 | Portix / mejor Linux | Portix sin trazas / mejor Linux |
| Resolución declarada de `CLOCK_MONOTONIC` (`clock_getres`) | 1.0 ns | 1.0 ns | 1.0 ns | 1.0 ns | ×1.0 | ×1.0 |
| Paso real de `CLOCK_MONOTONIC` (menor salto observado) | 87.0 ns | 85.0 ns | 137.0 ns | 79.0 ns | ×1.1 | ×1.1 |
| Arranque hasta la consola | 1.3 s | 1.3 s | 20.9 s | 49.0 s | ×0.06 | ×0.06 |
| Memoria disponible en reposo (MemAvailable) | 402 MiB | 402 MiB | 404 MiB | 374 MiB | ×1.0 | ×1.0 |
| syscall vacía (`getppid`) | 926.0 ns | 897.9 ns | 609.6 ns | 670.0 ns | ×1.5 | ×1.5 |
| instrucción `cpuid` desde Ring 3 (salida a la VM con KVM) | 29.0 ns | 29.4 ns | 30.6 ns | 29.1 ns | ×1.00 | ×1.0 |
| `open` + `close` de un fichero | 8.6 µs | 8.7 µs | 9.6 µs | 19.7 µs | ×0.89 | ×0.91 |
| `stat` de un fichero | 4.9 µs | 4.9 µs | 5.4 µs | 6.3 µs | ×0.91 | ×0.91 |
| `read` de 4 KiB de /dev/zero | 3.9 µs | 4.0 µs | 1.4 µs | 1.9 µs | ×2.8 | ×2.9 |
| crear y borrar un fichero vacío | 45.1 µs | 42.4 µs | 163.3 µs | 174.6 µs | ×0.28 | ×0.26 |
| tubería: 1 byte de ida y vuelta entre dos procesos | 75.7 µs | 77.3 µs | 137.3 µs | 160.0 µs | ×0.55 | ×0.56 |
| `fork` + `_exit` + `waitpid` | 1.1 ms | 1.0 ms | 1.9 ms | 1.7 ms | ×0.67 | ×0.59 |
| `fork` + `execve` (estático) + `waitpid` | 28.1 ms | 25.8 ms | 4.6 ms | 5.5 ms | ×6.2 | ×5.7 |
| `pthread_create` + `pthread_join` | 407.7 µs | 351.7 µs | 425.3 µs | 372.6 µs | ×1.1 | ×0.94 |
| fallo de página anónima (16 MiB, por página) | 5.2 µs | 5.6 µs | 10.2 µs | 11.5 µs | ×0.51 | ×0.55 |
| escribir 16 MiB en bloques de 64 KiB + `fsync` | 353.5 MB/s | 332.3 MB/s | 149.1 MB/s | 86.2 MB/s | ×0.42 | ×0.45 |
| releer esos 16 MiB (en caché) | 1466.6 MB/s | 1497.6 MB/s | 2114.3 MB/s | 1904.9 MB/s | ×1.4 | ×1.4 |

## Pruebas

`scripts/test_linea_base.py`: 25 pruebas, 8 nuevas en la clase `T220`.

## CI

Pendiente de la suite completa.
