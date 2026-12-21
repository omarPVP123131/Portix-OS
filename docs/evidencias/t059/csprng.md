# T-059: CSPRNG del núcleo para `getrandom`, `/dev/urandom` y `AT_RANDOM`

**Ticket:** T-059 (P0, etapa A, RFC-0007). **Criterio:** «`AT_RANDOM` distinto en cada `execve`;
generador sembrado con RDSEED/RDRAND».

## Antes

| Dónde | Qué salía |
|---|---|
| `getrandom` (318 de Linux, 124 y 198 nativas) y `/dev/urandom` | un xorshift sembrado con `rdtsc ^ constante ^ ticks << 16` en cada llamada |
| `AT_RANDOM` en `execve` (`syscall/exec.rs`) | `ticks del PIT × 29 + i`: el mismo valor para todos los `execve` del mismo tick |
| `AT_RANDOM` del proceso que crea el núcleo (`process/create.rs`, el `run` de la consola) | `pid × 37 + i`: el pid 216 siempre daba el mismo canario |
| `/dev/random` | no existía (`ENOENT`) |

glibc y musl toman el canario de pila y el *pointer guard* de `AT_RANDOM`: los dos se adivinaban.

## Cambio

- **`kernel/src/util/chacha20.rs`** (nuevo, sin `unsafe`): bloque de ChaCha20 de la RFC 8439 y un
  generador con borrado de clave: cada petición saca un bloque que sustituye a la clave y da la
  salida con la vieja, que se borra. Lo que se lea de la memoria después no reconstruye lo entregado.
- **`kernel/src/util/random.rs`** (nuevo): la semilla son 256 bits de RDSEED (128 reintentos por
  palabra); si la CPU no lo tiene o no entrega, de RDRAND (10 reintentos, lo que pide Intel); se
  descartan 0 y todo unos, el fallo conocido de RDRAND en algunas AMD. Encima, siempre, el jitter del
  TSC: 64 medidas de un trabajo corto por palabra. Sin ninguna de las dos instrucciones queda solo el
  jitter, y la serie lo dice. Se siembra en la primera petición, con resiembra cada 4096 peticiones.
  El estado está bajo un `Spinlock` con `lock_irqsave`, y cada petición da como mucho 256 bytes.
  `CPUID` lo decide: hoja 1, ECX bit 30 para RDRAND; hoja 7, EBX bit 18 para RDSEED.
- `sys_getrandom`, `/dev/urandom` y los dos `AT_RANDOM` salen de `random::fill`. `GRND_RANDOM` y
  `GRND_NONBLOCK` no cambian nada: nunca bloquea, como Linux 5.6+.
- **`/dev/random`** (1,8) nuevo, con el mismo generador. Va al final de la lista de `/dev`, así que
  los demás nodos conservan su inodo. `fstat` sobre un descriptor abierto de `/dev/random` dice
  todavía (1,9), porque comparte el tipo de dispositivo con `/dev/urandom`; `stat` por ruta da (1,8).
- `process/create.rs` sale de la deuda de `// SAFETY:` (650 entradas) y pasa a
  `#![deny(clippy::undocumented_unsafe_blocks)]`.

## Prueba

- **Anfitrión:** `scripts/test_t059_chacha20_host.py` (nuevo) compila `chacha20.rs` y comprueba:
  - los vectores de la RFC 8439 (§2.3.2 y A.1);
  - que el generador no repite y que con la misma semilla da lo mismo;
  - que un bit de semilla cambia la salida y que la resiembra mezcla;
  - entre un 49 % y un 51 % de unos en 64 KiB;
  - y la lógica de `random_check.py`.
- **Suite:** 3 comprobaciones nuevas (`scripts/random_check.py`, detrás de las de la ABI de Linux).
  `ESPERADAS` pasa de 3299 a 3302. `run abi-linux azar` se lanza dos veces:
  1. cinco lecturas de 64 bytes (`getrandom` con y sin `GRND_RANDOM`, `/dev/urandom` dos veces,
     `/dev/random`): distintas, ninguna a cero, unos entre 1155 y 1405 de 2560;
  2. cuatro `AT_RANDOM` distintos: los dos procesos de `run` (por `process_create`) y los dos hijos
     que lanzan con fork+`execve` (por `execve`);
  3. la línea `[T-059] CSPRNG sembrado con …` del arranque, cruzada con el CPUID que lee el
     programa. Si la CPU tiene RDSEED, tiene que ser RDSEED; si solo tiene RDRAND, RDRAND; jitter
     solo cuando no tiene ninguna de las dos. La certificación corre con KVM (`-cpu host`).
- **Local** (`--solo "Ring-3 ELF Binary Loader"`, TCG): las 3 pasan con las dos CPU.

  Con `PORTIX_ACCEL=tcg-max` (CPU con RDRAND y RDSEED):

  ```
  [T-059] CSPRNG sembrado con RDSEED + jitter del TSC; ChaCha20 con borrado de clave
  [T059] AT_RANDOM=4120072087e95d4a91a266f40983d014 pid=216 via=create
  [T059] cpu rdrand=1 rdseed=1
  [T059] lecturas getrandom=64,64 urandom=64,64 random=64 distintas=1 sin_ceros=1 unos=1286/2560
  [T059] AT_RANDOM=ebd37677044921baf17a853f2f4c5cb0 pid=217 via=execve
  [T059] hijo pid=217 wait4=217 estado=0x0
  [T059-AZAR-PASS] getrandom, /dev/urandom y /dev/random no repiten; AT_RANDOM en run y en execve
  ```

  Con la CPU por defecto de QEMU (`qemu64`, sin RDRAND ni RDSEED):

  ```
  [T-059] CSPRNG sembrado con solo jitter del TSC (la CPU no tiene RDSEED ni RDRAND) + jitter del TSC; ChaCha20 con borrado de clave
  [T059] AT_RANDOM=7ccbae6108114df4027437a481922222 pid=216 via=create
  [T059] cpu rdrand=0 rdseed=0
  [T059] lecturas getrandom=64,64 urandom=64,64 random=64 distintas=1 sin_ceros=1 unos=1290/2560
  [T059] AT_RANDOM=3ffa6a5474bcd2406f8bdc4c84d05dbb pid=217 via=execve
  [T059] hijo pid=217 wait4=217 estado=0x0
  [T059-AZAR-PASS] getrandom, /dev/urandom y /dev/random no repiten; AT_RANDOM en run y en execve
  ```

  (En esa ejecución la línea de la semilla repetía «+ jitter del TSC»; desde este commit no lo hace.)

## Pendiente

ASLR (etapa C, RFC-0007) tomará su entropía de `random::fill`.

## Certificación

Suite completa en la CI: **3302/3302/0**, run 50704833418, `c86a7f4`, con todos los jobs en verde.
