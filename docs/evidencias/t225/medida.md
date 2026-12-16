# T-225 · Fuzzer de syscalls que mide, y sus hallazgos T-240 y T-241

Medido en local con `scripts/fuzz_syscalls.py` sobre `build/dist/portix.img` (2.2.0-alpha.15 en
construcción), QEMU con TCG (sin KVM), 2 CPU, 1 GiB, 4 hilos de fuzzing y rondas de 3 s. Todas las
corridas usan la semilla maestra `0x7225`. Cada una arranca la imagen con `-snapshot` y vuelve a
arrancar tras cada parada hasta agotar los minutos. El «antes» de cada arreglo es el mismo árbol
sin ese arreglo, construido en la misma máquina.

## Corrida 1: el fuzzer contra el núcleo de la 2.2.0-alpha.14 (2 minutos)

Primera versión: el recuento de llamadas de cada ronda llegaba al padre por un `pipe` en un fd
alto, que pisaban las propias llamadas aleatorias (por eso «0 llamadas»), y el controlador aún no
normalizaba las firmas (5 «distintas» que son la misma).

```
[FUZZ] 25 rondas, 0 llamadas, 5 paradas (5 distintas) en 2.0 min; semilla maestra 0x0000000000007225
[FUZZ] parada x1: === KERNEL PANIC === at …/alloc/src/alloc.rs:698:9 | msg: memory allocation of 34359738368 bytes (aligned to 1 byte) failed
[FUZZ] parada x1: === KERNEL PANIC === at …/alloc/src/alloc.rs:698:9 | msg: memory allocation of 21206401085 bytes (aligned to 1 byte) failed
…
```

Cambios tras esta corrida: el pánico del núcleo dice qué syscall estaba en curso, las firmas se
normalizan (números a `N`, rutas de la toolchain recortadas) y el recuento de llamadas de cada
ronda pasa por un fichero que el hijo escribe al acabar.

## Corrida 2: misma causa, ya identificada (3 minutos)

```
[FUZZ] 46 rondas, 0 llamadas, 7 paradas (2 distintas) en 3.0 min; semilla maestra 0x0000000000007225
[FUZZ] parada x5: === KERNEL PANIC === at rust/library/alloc/src/alloc.rs:698:9 | msg: memory allocation of N bytes (aligned to N byte) failed | syscall nativa 178 (semilla 0x9dbb0d90efffe5c3, ronda 1, build/logs/fuzz-1.log)
[FUZZ] parada x2: === KERNEL PANIC === at rust/library/alloc/src/alloc.rs:698:9 | msg: memory allocation of N bytes (aligned to N byte) failed | syscall linux 27 (semilla 0xbb71008742ff4de9, ronda 6, build/logs/fuzz-0.log)
```

Los 7 arranques, parados. La nativa 178 y la de Linux 27 son `mincore`: reservaba `len / 4096`
bytes en el montón del núcleo, con `len` del usuario (T-240). Los logs de cada arranque sí traían
las llamadas (`llamadas=22214` … `132437`); el resumen decía 0 porque solo contaba rondas
terminadas. Desde aquí cuenta también las de la ronda que acaba en pánico.

### T-240: la prueba que falla antes

Fase 4 de `portix-fuzz` (sin argumentos): `mincore` con 32 TiB desde una página mapeada con un
hueco detrás, y con una longitud que desborda la dirección final.

Antes (núcleo sin el arreglo, `run portix-fuzz`, 3,5 s):

```
[*] Starting Phase 4: Huge Length Fuzzing (mincore)...
=== KERNEL PANIC ===
  at /opt/rustup/toolchains/nightly-2026-12-15-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/alloc/src/alloc.rs:698:9
  msg: memory allocation of 8589934592 bytes (aligned to 1 byte) failed
  syscall: nativa 178 pid=2 cpu=0 (dentro)
```

Después:

```
[*] Starting Phase 4: Huge Length Fuzzing (mincore)...
  -> mincore with 32 TiB and overflowing lengths: ENOMEM, first page reported resident
[PORTIX-FUZZ-PASS] 10048 llamadas: 24/24 punteros invalidos y 24/24 fd fuera de rango rechazados, sin panico
```

## Corrida 3: con T-240 (5 minutos)

```
[FUZZ] arranque 0: panico, 10 rondas, 1 paradas
[FUZZ] arranque 1: fin, 85 rondas, 0 paradas
[FUZZ] 95 rondas, 1938801 llamadas, 1 paradas (1 distintas) en 5.0 min; semilla maestra 0x0000000000007225
[FUZZ] parada x1: === KERNEL PANIC === at rust/library/alloc/src/alloc.rs:698:9 | msg: memory allocation of N bytes (aligned to N byte) failed | syscall nativa 36 (semilla 0x021d6b4052866da5, ronda 9, build/logs/fuzz-0.log)
```

`mincore` ya no aparece. La nativa 36 es `sendto`, que copiaba `len` entero a un búfer del núcleo
(el log serie dice 2147483648 bytes). Buscando el mismo patrón (`vec![0u8; n]` con `n` del
usuario y sin tope) en `kernel/src/syscall/` salieron tres sitios más: `write` sobre un socket,
`recvfrom` y `fallocate`, que además sumaba `offset + len` sin comprobar. Los demás tienen tope:
`poll` 256 descriptores, `readv`/`writev` 1024 iovec, `pread`/`pwrite` 1 MiB, dispositivos de
bloques 64 KiB, módulos `LKM_TAM_MAX`. Son T-241.

### T-241: la prueba que falla antes

Fase 5 de `portix-fuzz`: 1 TiB en `sendto` sobre un `socketpair` (búfer con solo la primera página
mapeada), `sendto` y `write` sobre un socket UDP, `recvfrom` con `MSG_DONTWAIT`, y `fallocate`
sobre un fichero de `/tmp` con 1 TiB y con `offset + len` que desborda.

Antes (núcleo con T-240 y sin T-241): la primera llamada ya para el núcleo; las otras tres se ven
en el código.

```
[*] Starting Phase 5: Huge Length Fuzzing (sockets, fallocate)...
=== KERNEL PANIC ===
  at /opt/rustup/toolchains/nightly-2026-12-15-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/alloc/src/alloc.rs:698:9
  msg: memory allocation of 1099511627776 bytes (aligned to 1 byte) failed
  syscall: nativa 36 pid=2 cpu=0 (dentro)
```

Después (las seis llamadas dan lo esperado: EFAULT, EMSGSIZE, EMSGSIZE, EAGAIN, ENOSPC y EFBIG):

```
[*] Starting Phase 5: Huge Length Fuzzing (sockets, fallocate)...
  -> sendto/write/recvfrom/fallocate with 1 TiB: bounded errors, no kernel allocation
[PORTIX-FUZZ-PASS] 10048 llamadas: 24/24 punteros invalidos y 24/24 fd fuera de rango rechazados, sin panico
```

### T-242: lo que destapó la prueba de T-241

La suite completa en local con T-240 y T-241 (`scripts/headless_runner.py`), justo después de
`portix-fuzz`:

```
  ✓ ELF: /bin/portix-fuzz 10,000 Syscall Stress & Resilience Fuzzer [PASS]
  ✗ [T-011] bench del nucleo: cifras medidas, no constantes [FAIL] (contadores del buddy incoherentes: 18014398509481099+66420 != 65536 KiB)
```

Con la 2.2.0-alpha.14 esta prueba pasaba. 18 014 398 509 481 099 KiB es `bytes_en_uso` por debajo
de cero (−885 KiB), y los libres (66 420 KiB) pasan del total. La fase 5 hace crecer con
`fallocate` un fichero del ramfs hasta 4 MiB, por trozos de 16 KiB, y su `Vec` crece con
`realloc`. Cuando crecía en el sitio, `realloc` no sumaba la diferencia a `bytes_en_uso` ni quitaba
de `free_blocks` a los compañeros absorbidos; al liberar el fichero, el `dealloc` restaba el bloque
grande. Leyendo la misma función salieron otros dos fallos: los compañeros ya absorbidos se perdían
si uno de más arriba no estaba libre, y al encoger solo se liberaba después la primera parte del
bloque. Son T-242.

Después, en la misma suite y con la fase 5 delante:

```
  ✓ [T-011] bench del nucleo: cifras medidas, no constantes [PASS] (arranque 1251 ms, RAM 112496/524120 KiB, heap 3548+61987=65536 KiB, …
```

## Corrida 4: con T-240 y T-241 (5 minutos)

```
[FUZZ] arranque 0: fin, 96 rondas, 0 paradas
[FUZZ] 96 rondas, 2063023 llamadas, 0 paradas (0 distintas) en 5.0 min; semilla maestra 0x0000000000007225
```

Y en el serie del sistema:

```
[PORTIX-FUZZ-ESTRES-PASS] 96 rondas, 2063023 llamadas en 296 s sin paradas (semilla 0x0000000000007225)
```

## Resumen

| Corrida | Núcleo | Minutos | Rondas | Llamadas | Paradas |
|---|---|---:|---:|---:|---|
| 2 | 2.2.0-alpha.14 | 3 | 46 | sin contar | 7 de 7 arranques (`mincore`) |
| 3 | + T-240 | 5 | 95 | 1 938 801 | 1 (`sendto`) |
| 4 | + T-240 y T-241 | 5 | 96 | 2 063 023 | 0 |

Cero paradas en 5 minutos con 4 hilos no prueba que no queden: la CI corre 60 minutos cada noche
y cada parada nueva será un ticket. Exigir cero paradas es el criterio de T-065 (etapa B), y la
causa común de estas, el montón que entra en pánico al agotarse, la cierra T-062.

## Certificación

Run 49893800178 (`de51ac1`): la construcción, todos los trozos de la suite completa, las comprobaciones del
repositorio y el trabajo `fuzz` en verde. Anotaciones:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3183 | PASSED: 3183 | FAILED: 0  (esperadas: 3183)
```

```
95 rondas, 3186354 llamadas, 0 paradas (0 distintas) en 5.0 min; semilla maestra 0xeab63378f88440a9
```

Con KVM, el fuzzer de la CI hace en 5 minutos 3,2 millones de llamadas (2,1 en local con TCG).
