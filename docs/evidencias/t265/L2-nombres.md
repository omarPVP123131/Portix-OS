# T-265 · Parte 2: los nombres de `net/` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-265: los nombres del código de `kernel/src/net/` pasan
al inglés según el [glosario](../../GLOSARIO_CODIGO.md). Los comentarios, las trazas y los textos
siguen en español. La parte 1 ([L1-particion.md](L1-particion.md)) partió `tcp.rs` e `ipv6.rs` en
módulos sin renombrar nada. El método es el de T-264 ([L2-nombres.md](../t264/L2-nombres.md)).

## Antes

- La zona tenía 39 entradas en `scripts/deuda_nombres.txt`, en 9 ficheros, con 38 nombres distintos.
  El comprobador encuentra 45 en la zona: la deuda guarda cada nombre en un solo fichero, y `antes`,
  `despues`, `motivo`, `pendientes`, `cambio`, `r_antes` o `_linea` estaban en la línea de otro. Casi
  todos eran locales y parámetros (`libre`, `cola`, `inicio`, `motivo`, `campo_antes`…); los
  únicos nombres de ítems eran tres estáticos (`UNIX_PENDIENTES`, `PARES_PASSCRED`,
  `RESOLV_PENDIENTE`) y cinco funciones públicas (`marcar_passcred`, `passcred_de_par`,
  `passcred_de_listener`, `olvidar_passcred` y `escribir_resolv_pendiente`).
- Cinco de esos nombres no son español: `FinWait1`, `FinWait2` y `TCP_FLAG_FIN` (los estados
  FIN-WAIT-1 y FIN-WAIT-2 y la bandera FIN de RFC 793), `snd_una` (la variable SND.UNA de RFC 793) y
  `VecDeque` (el tipo de `alloc`). El comprobador los contaba por las palabras `fin` y `una`, y por
  `deque`.
- Ningún fichero de la zona tenía nombre en español.
- La deuda de nombres tenía 7 780 entradas en total, en 322 ficheros.

## Cambio

**Qué se renombra.**

| Grupo | Nombres | Qué se hace |
|---|---|---|
| Estáticos y funciones de la zona | 8 | Se renombran en la zona y en las 6 llamadas de fuera (`syscall/socket.rs`, `syscall/socket_io.rs` y `main.rs`) |
| Locales y parámetros | 32 | Solo en la zona; no se tocan tras `::` o `.` |
| Nombres de RFC 793 y de `alloc` | 5 | No se renombran: entran en «Identificadores permitidos» del glosario, como `DosDateTime` |

| Antes | Después |
|---|---|
| `UNIX_PENDIENTES`, `PARES_PASSCRED`, `RESOLV_PENDIENTE` | `UNIX_PENDING`, `PASSCRED_PAIRS`, `RESOLV_PENDING` |
| `socket::marcar_passcred`, `passcred_de_par`, `passcred_de_listener`, `olvidar_passcred` | `socket::mark_passcred`, `pair_passcred`, `listener_passcred`, `forget_passcred` |
| `dhcp::escribir_resolv_pendiente` | `dhcp::write_pending_resolv` |
| `libre`, `aceptados`, `campo_antes`, `campo_despues`, `campo_cero`, `reabre`, `gran_drenaje` | `free`, `accepted_bytes`, `field_before`, `field_after`, `field_was_zero`, `reopens`, `large_drain` |
| `hueco_ya_reenviado`, `fin_en_orden`, `expira`, `pendientes` | `gap_already_resent`, `seg_end_in_order`, `expired`, `pending` |
| `alcanzable`, `motivo`, `d_antes`, `r_antes`, `cambio`, `solicitado` | `unreach_reason`, `reason`, `dns_before`, `router_before`, `changed`, `solicited` |
| `cola`, `encontrado`, `era_unix`, `tipo`, `reusar`, `modo`, `ruta_str`, `tope`, `activo` | `queue`, `found`, `was_unix`, `kind`, `reuse`, `mode`, `path_str`, `cap`, `active` |
| `inicio`, `tramas`, `texto`, `_linea` | `start`, `frames`, `text`, `_line` |

`fin_en_orden` no pasa a `fin_in_order`, porque `fin` sigue contando como español. Lo que mide es que
el segmento acaba justo en el acuse (`seg_seq + len == ack_num`), así que pasa a `seg_end_in_order`.
`aceptados` pasa a `accepted_bytes` y no a `accepted`, porque en la misma función se lee el campo
`accepted` de las conexiones hijas. Con `alcanzable` pasa algo parecido: guardaba el motivo de un
destino inalcanzable, así que pasa a `unreach_reason`.

**Glosario.** Gana 11 filas (`aceptar`, `alcanzable`, `cambio`, `después`, `encontrar`, `expirar`,
`reabrir`, `reenviar`, `reusar`, `solicitar` y `trama`), `marca` pasa a `marca, marcar`, y la sección
«Identificadores permitidos» suma `FinWait1`, `FinWait2`, `TCP_FLAG_FIN`, `snd_una` y `VecDeque`.

**Cómo se renombra:**

- **Dentro de la zona** se cambia cada ficha de código por su nombre nuevo (131). Las posiciones las da
  `code_order.strip_rust`, que deja en blanco los comentarios y los literales. `renombrar.py
  --comprobar` no avisó de ningún choque. La única ficha que el guion no tocó fue `aceptados` dentro
  del rango `[..aceptados]`, porque la regla «tras `.` no se toca» la tomó por un campo. Se arregló a
  mano por el error de rustc.
- **Fuera de la zona**, las 6 llamadas `crate::net::socket::…` y `crate::net::dhcp::…` se cambian a mano.
- **Comentarios.** Las dos citas de `UNIX_PENDIENTES` y la de `` `modo` `` en `net/socket.rs` apuntan al
  nombre nuevo. Ningún documento vigente cita los nombres viejos.

**Pruebas del anfitrión:** ninguna lee los ficheros de `net/` ni nombra sus funciones.

**Deudas:**

- `deuda_nombres.txt`: 7 780 → 7 739 entradas (`--actualizar-deuda`), en 313 ficheros. Salen las 39
  de la zona, `escribir_resolv_pendiente` de la línea de `main.rs` y `VecDeque` de la de
  `userland/bin/portix-wl/src/real.rs`, que ya es identificador permitido.
- **En la zona no queda ninguna entrada.**
- `deuda_safety.txt` sigue con 652 entradas y las mismas huellas: ningún bloque `unsafe` de la zona
  contiene un nombre renombrado.
- `deuda_tamano.txt` sigue con 18 ficheros. En la zona ninguno pasa de 800 líneas (el mayor,
  `socket.rs`, tiene 734).

## Prueba

- **Literales:** los 7 347 literales de cadena de `kernel/src` y `boot/efi/src` son iguales que en
  la parte 1. Las trazas (`[TCP] 3 ACK duplicados: …`, `[TCP-PRUEBA] …`) y los mensajes no cambian.
- **Compilación y comprobaciones:**
  - `cargo check` del núcleo (`#![deny(warnings)]`) sin avisos, también la variante desechable
    (`--cfg portix_tlb_fault_test`), y `scripts/build.py --no-run` completo.
  - `clippy_safety.py`, `verificar_reglas.py`, `code_order.py`, `test_modulos_vivos.py` y
    `check_repo.py` en verde.
- **Suite en QEMU:** `--trozo base` en local da 187/187/0. La suite completa la certifica la CI de este
  commit.

## Resultado

- La parte 1 quedó certificada con la suite completa en la CI: **3293/3293/0**, run 50607927094,
  `b131051`.
- Suite completa en la CI: **3293/3293/0**, run 50609278253, `fa9122c`, con todos los jobs al primer intento.
- La deuda de nombres baja de 7 780 a 7 739 entradas; en la zona no queda ninguna. T-265 queda hecho.
