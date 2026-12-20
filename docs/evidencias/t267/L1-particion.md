# T-267 · Parte 1: `syscall.rs`, `tls13/mod.rs` y `fs.rs` de `portix-rt` partidos en módulos

RFC-0026 §2, §3 y §5. Primera parte de T-267: se parten los tres ficheros de la zona
(`userland/crates/portix-rt/`) que pasaban de 800 líneas. No se renombra nada ni cambia lo que hace el
código, y ningún programa de `userland/` cambia: todas las rutas `portix_rt::…` siguen igual. Los
nombres pasan al inglés en la parte 2, con el mismo método que T-261 … T-265.

## Antes

| Fichero | Líneas |
|---|---|
| `portix-rt/src/syscall.rs` | 2 867 |
| `portix-rt/src/tls13/mod.rs` | 1 134 |
| `portix-rt/src/fs.rs` | 903 |
| `portix-rt/src/tls13/crypto.rs` | 647 |
| `portix-rt/src/process.rs` | 610 |
| `portix-rt/src/tls13/x509.rs` | 421 |
| `portix-rt/src/net.rs` | 401 |
| el resto (17 ficheros) | 397 o menos |

Los tres estaban congelados en `scripts/deuda_tamano.txt` (T-260):
- **`syscall.rs`** juntaba los números de llamada, las estructuras de la ABI, la macro `syscall!` y
  unos 400 envoltorios `sys_*`.
- **`tls13/mod.rs`** juntaba la capa de registro común, el cliente y el servidor TLS 1.3.
- **`fs.rs`** juntaba las operaciones POSIX básicas de ficheros con las vectoriales, epoll, las `*at`,
  los ficheros enteros y los semáforos POSIX.

## Cambio

### Un fichero por responsabilidad

Cada fichero pasa a ser el módulo más una carpeta, como en T-262 … T-265. Los ficheros nuevos se
declaran con `mod y;` y se reexportan con `pub use y::*;`. Así las rutas `portix_rt::syscall::…`,
`portix_rt::tls13::…` y `portix_rt::fs::…` siguen igual (`syscall::sys_open_modo`,
`tls13::TlsClient`, `fs::openat`…), como también los `pub use` de `lib.rs`.

| Fichero | Líneas | Qué tiene |
|---|---|---|
| `syscall.rs` | 476 | los números de llamada (`SYS_*`) y la macro `syscall!` |
| `syscall/types.rs` | 637 | las estructuras y constantes de la ABI (`MqAttr` … `IoVec`) |
| `syscall/core_calls.rs` | 587 | los envoltorios nativos de Portix y los POSIX básicos, con sus tipos (`sys_exit` … `sys_writev`) |
| `syscall/posix_calls.rs` | 517 | ficheros, tiempo, planificación y memoria (`sys_pread64` … `sys_recvmsg`) |
| `syscall/linux_calls.rs` | 680 | IPC de System V, temporizadores, colas, xattr, ptrace y montajes (`sys_shmget` … `sys_umount2`) |
| `tls13/mod.rs` | 322 | constantes, capa de registro, `HsReader` y tickets |
| `tls13/client.rs` | 466 | identidad, `ClientHello`, verificación del servidor, tickets y `KeyUpdate` |
| `tls13/server.rs` | 363 | configuración, `ClientHello` del cliente, tickets cifrados y PSK |
| `fs.rs` | 442 | `Stat`, `File` y las operaciones POSIX básicas (`mkdir` … `link`) |
| `fs/extra.rs` | 468 | E/S vectorial y posicional, epoll, llamadas `*at`, ficheros enteros, `shm_*` y `sem_*` |

El corte lo hace un guion con una lista de líneas del original, cada una con su destino.
- Cuando no se pide un corte exacto, el corte retrocede sobre los comentarios y atributos pegados al
  primer ítem. Así la documentación sigue a su ítem: el `#[repr(C)]` de `MqAttr` abre `types.rs`.
- Los comentarios de sección «Cliente» y «Servidor» abren `tls13/client.rs` y `tls13/server.rs`.

**La macro `syscall!` tiene ámbito textual.** Un submódulo solo la ve si se declara después de ella.
Por eso, en `syscall.rs` los `mod` van al final del fichero, detrás de la macro, y no arriba como en
los otros dos.

**Lo único que cambia en el texto del código Rust:**

- 4 funciones privadas de `tls13/client.rs` pasan a `pub(super)` porque también las usa el servidor:
  `build_certificate_msg`, `parse_certificate_msg`, `verify_cert_verify` y `cert_verify_payload`. La
  visibilidad no sale de `tls13`.
- Ningún trozo usaba `super::`, así que no hay rutas que reescribir.
- `portix-rt` no está en la deuda de `// SAFETY:` (RFC-0024 cubre el núcleo y el cargador UEFI), así
  que no hay huellas que mover.

### Herramientas y documentos

- `test_modulos_vivos` no se toca: cada submódulo nuevo reexporta algo que se usa fuera.
- Ninguna prueba de anfitrión lee estos tres ficheros. Ningún documento vigente los cita con
  `fichero:línea`. `scripts/portix_sdk.py` lista solo los módulos públicos de `lib.rs`, que no cambian.
- Deudas:
  - **`deuda_tamano.txt`:** baja de 18 a 15 ficheros. Salen `syscall.rs`, `tls13/mod.rs` y `fs.rs`.
  - **`deuda_nombres.txt`:** las entradas por fichero bajan de 7 737 a 7 729. La deuda guarda cada
    nombre congelado en un solo fichero donde aparece, así que al partir se reagrupan. Los nombres
    congelados distintos siguen siendo 4 235: no aparece ni desaparece ninguno. La parte 2 los
    traduce.

## Prueba

- **El texto del código Rust es el mismo.** Se compararon las líneas con contenido de HEAD con las del
  módulo y sus submódulos, sin contar lo que añade el corte:
  - las cabeceras y `use super::*;`;
  - las declaraciones `mod` y los globs;
  - `pub(super)`.

  No falta ni sobra ninguna línea: 2 407 de `syscall.rs`, 1 055 de `tls13/mod.rs` y 811 de `fs.rs`,
  las mismas después.
- **Las trazas no pueden cambiar:** los literales de cadena de `portix-rt` son los mismos, 367 antes y
  367 después.
- **Compilación:**
  - `cargo check` de `portix-rt` sin avisos;
  - `cargo check --workspace` de `userland/` (los 112 programas): en verde, con los mismos 24 avisos de
    antes, todos de otros crates;
  - `scripts/build.py`.
- **Herramientas:** `test_modulos_vivos`, `code_order.py`, `verificar_reglas.py` y `check_repo.py`.
- **Suite en QEMU:** `--trozo base` en local. La suite completa la certifica la CI del commit
  (`[suite completa]`).

## Resultado

- Ningún fichero de la zona pasa de 800 líneas. El mayor de los partidos es `syscall/linux_calls.rs`,
  con 680; en toda la zona, el mayor es ese mismo.
- En local pasan `cargo check` (`portix-rt` y el workspace), `build.py`, `test_modulos_vivos`,
  `code_order.py`, `verificar_reglas.py` y `check_repo.py`.
- `--trozo base` en local: 187/187/0.
- Suite completa en la CI: **3293/3293/0**, run 50658272468, `564a8f4`, con todos los jobs al primer intento.
- Los nombres en español de la zona y de la API pública pasan al inglés en la parte 2, a la vez en
  todos los programas que los usan.
