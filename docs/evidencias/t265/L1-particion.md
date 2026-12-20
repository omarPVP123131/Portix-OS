# T-265 · Parte 1: `net/tcp.rs` y `net/ipv6.rs` partidos en módulos

RFC-0026 §2, §3 y §5. Primera parte de T-265: se parten `kernel/src/net/tcp.rs` y
`kernel/src/net/ipv6.rs`, los dos ficheros de la zona (`net/`) que pasaban de 800 líneas. No se
renombra nada ni cambia lo que hace el código. Los nombres pasan al inglés en la parte 2, con el mismo
método que T-261, T-076, T-262, T-263 y T-264.

## Antes

| Fichero | Líneas |
|---|---|
| `kernel/src/net/tcp.rs` | 1 186 |
| `kernel/src/net/ipv6.rs` | 1 100 |
| `kernel/src/net/socket.rs` | 734 |
| `kernel/src/net/mod.rs` | 607 |
| `kernel/src/net/dhcp.rs` | 217 |
| `kernel/src/net/dns.rs` | 168 |
| `kernel/src/net/udp.rs` | 154 |

`tcp.rs` e `ipv6.rs` estaban congelados en `scripts/deuda_tamano.txt` (T-260). En `tcp.rs` lo más
grande era el `impl TcpConnection` (239 líneas: opciones, envío, cola fuera de orden, SACK,
acuses y RTO), `handle_tcp_packet` (275 líneas, la máquina de estados) y las operaciones que usan los
sockets. `ipv6.rs` juntaba los tipos y el estado, la caché de vecinos y las rutas, la fragmentación,
los sockets en bruto, la transmisión con NDP y DAD, y la recepción de IPv6 e ICMPv6.

## Cambio

### Un fichero por responsabilidad

Cada fichero pasa a ser el módulo más una carpeta, como en T-262, T-263 y T-264. Los ficheros nuevos
se declaran con `mod y;` y se reexportan con `pub use y::*;`, así que las rutas
`crate::net::tcp::…` y `crate::net::ipv6::…` siguen igual (`tcp::tcp_connect`,
`ipv6::send_ipv6`, `ipv6::ndp_lookup`…) y no cambia ninguna llamada de fuera. `tcp/connection.rs`
solo tiene métodos de `TcpConnection`, así que no lleva reexporte: Rust deja repartir los métodos de
un tipo entre varios bloques `impl` del mismo crate, y un submódulo ve lo privado de su padre.

| Fichero | Líneas | Qué tiene |
|---|---|---|
| `net/tcp.rs` | 331 | cabecera, banderas, `TcpState`, `TcpHeader`, `TcpConnection`, opciones TCP, contadores, constantes del RTO, `TcpTable`, la suma de comprobación, la ventana anunciada y el envío de segmentos |
| `net/tcp/connection.rs` | 247 | `impl TcpConnection`: alta, opciones, envío, cola fuera de orden, SACK, acuses y estimación del RTO |
| `net/tcp/input.rs` | 283 | `handle_tcp_packet`: la máquina de estados de RFC 793 con SACK, ventanas y marcas de tiempo |
| `net/tcp/api.rs` | 357 | escuchar, aceptar, conectar, estado, abortar, enviar, el temporizador, recibir y cerrar |
| `net/ipv6.rs` | 425 | constantes, `Ipv6Addr`, cabeceras, tipos de NDP, rutas, fragmentos y sockets, `Ipv6State`, `ipv6_init` y el análisis de direcciones |
| `net/ipv6/routes.rs` | 85 | caché de vecinos y tabla de rutas con búsqueda del prefijo más largo |
| `net/ipv6/fragments.rs` | 110 | fragmentación y reensamblaje |
| `net/ipv6/raw.rs` | 73 | sockets en bruto: abrir, enviar, recibir y repartir |
| `net/ipv6/ndp.rs` | 228 | transmisión sobre el e1000: suma de comprobación, NDP, DAD y Router Solicitation |
| `net/ipv6/input.rs` | 222 | recepción de IPv6 e ICMPv6: eco, vecinos, Router Advertisement y SLAAC |

El corte lo hace un guion con una lista de líneas del original, cada una con su destino. Cuando no se
pide un corte exacto, el corte retrocede sobre los comentarios y atributos pegados al primer ítem, así
que la documentación sigue a su ítem. El comentario de sección «[IPv6 REAL] Transmisión, NDP, ICMPv6
y SLAAC sobre el e1000» abre `ipv6/ndp.rs`.

**Lo único que cambia en el texto del código Rust:**

- 14 funciones privadas que ahora se usan desde otro fichero pasan a `pub(super)`: 10 métodos de
  `TcpConnection` (`seg_options`, `xmit_stale_ts`, `xmit`, `sack_option`, `ooo_insert`, `ooo_merge`,
  `apply_sack`, `process_ack`, `sack_retransmit` y `update_rtt`), que llaman `input.rs` y `api.rs`, y
  4 funciones de `ipv6/ndp.rs` (`multicast_mac`, `emit_ipv6`, `send_dad_solicitation` y
  `dad_duplicate`), que llaman `ipv6.rs` e `input.rs`. La visibilidad no sale de `net::tcp` ni de
  `net::ipv6`.
- Los trozos bajan un nivel, así que sus `super::` (`super::poll()`, `super::tcp::…`,
  `super::loopback_enqueue`…) pasan a `super::super::` y siguen apuntando a `net`.
- Los cinco submódulos sin ningún `unsafe` en la deuda (`tcp/{connection,input,api}` e
  `ipv6/{routes,raw}`) llevan `#![deny(clippy::undocumented_unsafe_blocks)]`, como pide
  `verificar_reglas.py` a los módulos sin deuda. Las seis entradas de la deuda de `// SAFETY:` de
  `ipv6.rs` pasan a `ipv6/fragments.rs` (los dos `transmute` de cabeceras), `ipv6/input.rs` (los dos
  `_rdtsc` y un `sti; hlt; cli`) e `ipv6/ndp.rs` (el otro `sti; hlt; cli`). Siguen con la misma huella;
  solo cambia el `fichero:línea` orientativo. La deuda sigue en 652.

### Herramientas y documentos

- `test_modulos_vivos` (T-151) busca que alguien nombre cada módulo desde fuera. `tcp/connection.rs`,
  que solo tiene métodos de `TcpConnection`, entra en su lista de módulos que se usan sin nombrarlos.
- Ninguna prueba de anfitrión lee `tcp.rs` ni `ipv6.rs`, y ningún documento vigente los cita con
  `fichero:línea`.
- Deudas:
  - `deuda_tamano.txt`: 20 → 18 ficheros. Salen `net/tcp.rs` y `net/ipv6.rs`.
  - `deuda_nombres.txt`: las entradas por fichero bajan de 7 789 a 7 780, en 322 ficheros. La deuda
    guarda cada nombre congelado en un fichero donde aparece; al partir, se reagrupan en los ficheros
    nuevos. Los nombres congelados distintos siguen siendo 4 263: ni aparece ni desaparece ninguno.
    La parte 2 los traduce.

## Prueba

- **El texto del código Rust es el mismo.** Se compararon las líneas con contenido de HEAD con las
  del módulo y sus submódulos, quitando lo que añade el corte: cabeceras, `use super::*;`,
  declaraciones, globs, `pub(super)`, `super::super::` y el `#![deny]`. No falta ni sobra ninguna
  línea: 1 117 de `tcp.rs` y 1 004 de `ipv6.rs`, las mismas después.
- **Las trazas no pueden cambiar:** los literales de cadena del núcleo son los mismos, 7 347 antes y
  7 347 después.
- **Compilación y herramientas:**
  - `cargo check` del núcleo, normal y con `--cfg portix_tlb_fault_test`;
  - `scripts/build.py`;
  - `test_modulos_vivos`;
  - `code_order.py`, `verificar_reglas.py`, `clippy_safety.py` y `check_repo.py`.
- **Suite en QEMU:** `--trozo base` en local; la suite completa la certifica la CI del commit
  (`[suite completa]`).

## Resultado

- Ningún fichero de la zona pasa de 800 líneas. El mayor de los partidos es `net/tcp/api.rs`, con 357;
  en toda la zona, `net/socket.rs`, con 734, que no se tocó.
- En local pasan `cargo check` (normal y tlb), `build.py`, `test_modulos_vivos`, `code_order.py`,
  `verificar_reglas.py` y `check_repo.py`.
- `clippy_safety.py` y `--trozo base` en local (187/187/0).
- Suite completa en la CI: **3293/3293/0**, run 50607927094, `b131051`, con todos los jobs al primer intento.
- Los nombres en español de la zona pasan al inglés en la parte 2.
