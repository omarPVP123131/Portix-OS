# T-267 · Parte 2: los nombres de `portix-rt` en inglés, también la API pública

RFC-0026 §2 y §4. Segunda y última parte de T-267: los nombres del código de
`userland/crates/portix-rt/` pasan al inglés según el [glosario](../../GLOSARIO_CODIGO.md). Los
comentarios, las trazas y los textos siguen en español. La parte 1 ([L1-particion.md](L1-particion.md))
partió `syscall.rs`, `tls13/mod.rs` y `fs.rs` en módulos sin renombrar nada. El método es el de T-265
([L2-nombres.md](../t265/L2-nombres.md)). Lo propio de T-267 es que la API pública se renombra a la vez en
todos los programas que la usan.

## Antes

- La zona tenía 63 entradas en `scripts/deuda_nombres.txt`, en 12 ficheros. El comprobador encontraba
  66 nombres en la zona, porque la deuda guarda cada nombre en un solo fichero.
- Había 9 nombres públicos que usan los programas de `userland/bin`: `syscall::sys_open_modo`,
  `syscall::repartir_vigilancia`, `net::dns_query_puerto`, `net::ntp_query_puerto`,
  `net::explicar_error_red`, `net::resolver_hosts`, `net::servidor_dns`, `gfx::poll_tecla` y el módulo
  `gfx::teclas`.
- 14 de los 66 no son español:
  - `sin_family`, `sin_port`, `sin_addr` y `sin_zero`, y `sin6_family`, `sin6_port`, `sin6_flowinfo`,
    `sin6_addr` y `sin6_scope_id`: los campos de `sockaddr_in` y `sockaddr_in6` de Linux;
  - `ssi_signo` (`signalfd_siginfo`) y `EPOLL_CTL_DEL` (`epoll_ctl`), también de Linux;
  - `x2de92c6f`, `x2de92c6f592b0275` y `x650a73548baf63de`: el comprobador los sacaba de las constantes
    de SHA-256 y SHA-512 `0x2de92c6f…` y `0x650a7354…`, porque empezaba un nombre en la `x` que sigue
    a la cifra `0`.
- Ningún fichero de la zona tenía nombre en español.
- La deuda de nombres tenía 7 729 entradas en total, en 313 ficheros.

## Cambio

**Qué se renombra.**

| Grupo | Nombres | Qué se hace |
|---|---|---|
| API pública | 9 | Se renombran en la zona y en las 24 fichas de 5 programas (`curl`, `dbg`, `portix-cc`, `portix-wm` y `test_posix`) |
| Constantes de `gfx::keys`, tipos, variantes y funciones privadas | 18 | Solo en la zona: ningún programa las nombra |
| Locales, parámetros y el campo `salida` | 27 | Solo en la zona; los locales no se tocan tras `::` o `.` |
| Nombres de Linux | 11 | No se renombran: entran en «Identificadores permitidos» del glosario, como `snd_una` |
| Constantes hexadecimales | 3 | No son nombres: se arregla el comprobador |

| Antes | Después |
|---|---|
| `syscall::sys_open_modo`, `syscall::repartir_vigilancia` | `syscall::sys_open_mode`, `syscall::split_watch_range` |
| `net::dns_query_puerto`, `net::ntp_query_puerto`, `net::explicar_error_red` | `net::dns_query_port`, `net::ntp_query_port`, `net::explain_net_error` |
| `net::resolver_hosts`, `net::servidor_dns` | `net::lookup_hosts`, `net::dns_server` |
| `gfx::poll_tecla`, `gfx::teclas` | `gfx::poll_key_code`, `gfx::keys` |
| `keys::ARRIBA`, `ABAJO`, `IZQUIERDA`, `DERECHA`, `INICIO`, `FIN`, `REPAG`, `AVPAG`, `INSERTAR`, `SUPRIMIR` | `keys::UP`, `DOWN`, `LEFT`, `RIGHT`, `HOME`, `END`, `PAGE_UP`, `PAGE_DOWN`, `INSERT`, `DELETE` |
| `x509::PublicKey::Desconocida`, `EcOtra`; `x509::SigAlg::Desconocido` | `PublicKey::Unknown`, `EcOther`; `SigAlg::Unknown` |
| `Linea` (en `io.rs` y en `panic.rs`), su método `vaciar` y su campo `salida` | `LineBuffer`, `flush`, `out` |
| `dns_saltar_nombre`, `insertar_grande`, `liberar_grande` | `dns_skip_name`, `insert_large`, `free_large` |
| `th_before_fin`, `th_client_fin`, `th_fin`; `fin` en el TLS | `th_before_finished`, `th_client_finished`, `th_finished`; `finished` |
| `fin`, `resto`, `falta`, `hubo`, `mejor`, `nuevo_layout`, `libre`, `hecho` | `end`, `remaining`, `missing`, `merged`, `best`, `new_layout`, `free_space`, `written` |
| `nuevo` en `allocator::ensure` y en `realloc` | `new_brk` y `new_ptr` |
| `clase`, `datos`, `tipo` (registro DNS), `parte`, `puerto`, `linea`, `texto`, `nombre`, `modo` | `rclass`, `rdata`, `rtype`, `label`, `server_port`, `line`, `text`, `name`, `mode` |
| `persona`, `firmado`, `alguna`, `doy`, `era` | `personality`, `signed_der`, `any_supported`, `day_of_year`, `cycle` |

Algunas decisiones:

- `poll_tecla` pasa a `poll_key_code` y no a `poll_key`, porque `gfx::poll_key` ya existe: es la que
  salta las teclas especiales.
- `REPAG` y `AVPAG` no estaban en la deuda, porque el léxico no las conoce. Se renombran con las demás
  constantes del módulo para que `keys` quede entero en inglés.
- `puerto` pasa a `server_port` y no a `port`, porque en `dns_query_port` ya hay un `port` local: el
  puerto de origen de la respuesta.
- `fin` es `end` en `allocator.rs` y `linux_calls.rs`, pero `finished` en el TLS, donde es el mensaje
  Finished.

**Las constantes `keys::*` del núcleo** (`kernel/src/ui/vt.rs`, que usa `scripts/test_t111_vt_host.py`)
son otras y siguen igual; son de T-266.

**Glosario.** Gana 8 filas: `abajo, arriba`, `desconocido`, `explicar`, `grande`, `insertar`, `saltar`,
`servidor` y `vigilar, vigilancia`. La sección «Identificadores permitidos» suma los campos de
`sockaddr_in` y `sockaddr_in6`, `ssi_signo` y `EPOLL_CTL_DEL`.

**Comprobador.** En `scripts/code_order.py` un identificador ya no puede empezar detrás de una cifra:
`IDENTIFIER` gana `(?<!\w)`. Así `0x2de92c6f` o `1u32` no dan nombres. `test_code_order.py` gana
`test_number_literals_do_not_count`.

**Cómo se renombra:**

- **Dentro de la zona** se cambia cada ficha de código por su nombre nuevo (164). Las posiciones las da
  `code_order.strip_rust`, que deja en blanco los comentarios y los literales. `renombrar.py
  --comprobar` no avisó de ningún choque. `nuevo` se cambió a mano en sus dos funciones (6 fichas más).
- **Fuera de la zona**, las 24 fichas (21 líneas) usan las mismas posiciones, pero solo se cambian los 9 nombres
  públicos. `test_posix/src/main.rs` conserva sus finales de línea CRLF.
- **Comentarios y documentos.** Se actualizan las citas de `gfx.rs` (`keys::UP`, `poll_key_code`),
  `net.rs` (`server:server_port`), `portix-wm/src/sesion.rs`, `scripts/ntp_suite.py` y
  `docs/PORTIX_SDK_GUIDE.md`. Las evidencias de tickets cerrados no se tocan.

**Pruebas del anfitrión:** ninguna nombra lo renombrado. `test_t111_ventanas_host.py` copia `alpha_blend`
de `gfx.rs`, que no cambia.

**Deudas:**

- `deuda_nombres.txt`: 7 729 → 7 638 entradas (`--actualizar-deuda`), en 297 ficheros.
  - Salen las 63 de la zona.
  - Salen las 9 llamadas de fuera a la API renombrada.
  - Salen 11 nombres de Linux de `httpd`, `telnetd`, `test_posix` y `kernel/src/syscall/types.rs`.
  - Salen 8 constantes hexadecimales de `pci.rs`, `framebuffer.rs`, `ipc.rs`, `pkg/src/sha256_estado.rs`,
    `portix-wl/src/real.rs` y `test_posix`.
- **En la zona no queda ninguna entrada.**
- `deuda_tamano.txt` sigue con 15 ficheros. En la zona ninguno pasa de 800 líneas: el mayor,
  `syscall/linux_calls.rs`, tiene 680.
- `deuda_safety.txt` no cambia: `portix-rt` no está en ella.

## Prueba

- **Literales:** los 367 literales de cadena de `portix-rt` son iguales que en la parte 1. Las trazas
  (`[TLS] …`, `[TLS-SRV] …`) y los mensajes no cambian.
- **Compilación y comprobaciones:**
  - `cargo check` de `portix-rt` sin avisos, y del workspace de `userland/` con los mismos 24 avisos que
    antes, línea a línea.
  - `scripts/build.py --no-run` completo.
  - Los tests de los guiones (`python3 -m unittest discover -s scripts`), `code_order.py`,
    `verificar_reglas.py` y `check_repo.py` en verde.
- **Suite en QEMU:** `--trozo base` en local da 187/187/0. La suite completa la certifica la CI de este
  commit.

## Resultado

- La parte 1 quedó certificada con la suite completa en la CI: **3293/3293/0**, run 50658272468, `564a8f4`.
- Suite completa en la CI: **3293/3293/0**, run 50659694947, `16972eb`, con todos los jobs al primer intento.
- La deuda de nombres baja de 7 729 a 7 638 entradas; en la zona no queda ninguna. T-267 queda hecho.
