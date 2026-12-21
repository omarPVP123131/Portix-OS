# T-270 · Parte 1: `test_posix` partido en módulos

RFC-0026 §2, §3 y §5. Primera parte de T-270. La zona es `userland/bin/test_posix/`. En esta parte se
parte su único fichero, `src/main.rs`. No se renombra nada ni cambia lo que hace el código: los números
de TEST, su orden y su salida son los mismos, línea a línea. Los nombres pasan al inglés en la parte 2,
con el mismo método que en T-261 … T-269.

## Antes

| Fichero | Líneas |
|---|---|
| `userland/bin/test_posix/src/main.rs` | 50 823 |

Estaba congelado en `scripts/deuda_tamano.txt` (T-260). Tenía:

- un preludio de 122 líneas: los manejadores de señales de la ÉPICA 58, `ejecutar_sh`, `leer_texto`
  y las comprobaciones de la raíz y de `/boot`;
- `main()`, de la línea 136 a la 44 157: 3 170 sentencias de primer nivel, casi todas un bloque
  `{ … }` por prueba (las más largas, de 174 líneas), con 102 `let` de primer nivel;
- detrás de `main()`, 416 ítems de primer nivel (6 666 líneas): las sondas de los tickets T-090 …
  T-258 y sus datos.

## Cambio

### Las pruebas, en `src/suite/`, en el orden en que corren

`main()` conserva su primera y su última sentencia (el `println!` de cabecera, el de cierre y el `0`).
Las 3 168 de en medio van, sin tocarlas y en el mismo orden, a 60 ficheros de `src/suite/`, cada una
dentro de una función `pub(crate) fn run(…)`. `main` llama a las 60 funciones una detrás de otra, en el
orden de `suite/mod.rs`. El cuerpo se copia tal cual, con la misma sangría: dentro de `run` queda igual
que estaba dentro de `main`.

**Por qué en el orden de la suite y no por área.** Las pruebas de un área no están juntas: la suite fue
creciendo por «épocas» de unas 50 pruebas (EPOCH XVI, XXXIII …) y luego por tickets (T-097, T-103,
T-162 …), que se insertaron cerca del principio. Ordenarlas por área cambiaría el orden de las
pruebas, y con él la salida y lo que cada prueba encuentra (los procesos, los ficheros y el usuario que
deja la anterior: la suite deja de ser root en la TEST 25). Así que se cortan en el orden en que
corren:

- 56 ficheros, cuyos números de TEST suben uno tras otro, se llaman por su tramo:
  `tests_0022_0058.rs` … `tests_4925_4926.rs`. Dos llevan además una prueba fuera de tramo, citada en su
  cabecera: la 4912 (`tests_0022_0058`) y la 5018 (`tests_3988_4371`).
- Los cuatro del principio mezclan números, porque los tickets nuevos se insertaron allí. Se llaman por
  su área: `basics` (TEST 1 a 15, registro del núcleo, `/proc` y hora), `privilege_rules`,
  `linux_permission_rules` y `cpu_accounting_and_forks`.

Cada fichero empieza con una cabecera `//!` que dice qué pruebas tiene y con `use crate::*;`.

**Dónde se corta.** Un guion agrupa sentencias consecutivas hasta 760 líneas por fichero. No corta
dentro del tramo en que se usa un `let` de primer nivel de vida corta: retrocede hasta una sentencia
en la que no haya ninguno vivo.

**Las variables de primer nivel que cruzan ficheros.** Solo dos, y las encuentra `cargo check` (E0425):

| Variable | Tipo | La declara | La usan |
|---|---|---|---|
| `my_pid` | `u64` | `basics` | 19 trozos, solo para leerla |
| `cwd_buf` | `[u8; 128]` | `basics` | `cpu_accounting_and_forks` (como búfer de un `read` que debe fallar) |

Pasan por valor. `basics` las devuelve y `main` las ata con `let (my_pid, cwd_buf) = …`. Las dos son
`Copy` y nadie lee `cwd_buf` después, así que lo que ve cada prueba es lo mismo.

**Nada se cierra ni se libera antes.** Un `let` de primer nivel vivía hasta el final de `main`; ahora
vive hasta el final de su `run`. Por eso se comprobó el tipo de los 102 con `cargo check`, poniendo `let _: () = x;` detrás de
cada uno en una copia: son enteros, matrices, `Stat`, `Statx`, `Sembuf`, `FileHandle`, `Result` y
`Option` de esos tipos y referencias estáticas. Ninguno es `File` ni `UdpSocket`, los únicos tipos con
`Drop` de `portix_rt`, ni `String` o `Vec`. Ningún descriptor se cierra antes que en el original.

**Ningún `return` cambia de función.** Los 23 `return` de `main()` están dentro de funciones o
cierres anidados. Las funciones `run` devuelven `()` o la tupla de arriba, así que un `return` de
`main` que hubiera quedado en un trozo no compilaría.

### Las sondas, en `src/helpers/`

Los 416 ítems de detrás de `main()` van, en el mismo orden, a nueve ficheros de `src/helpers/`,
cortados entre ítems y agrupados por los tickets de sus sondas: `kill_and_credential_probes`,
`file_and_limit_probes`, `ipc_and_irq_probes`, `access_and_socket_probes`, `wayland_and_drm_probes`,
`signal_and_wait_probes`, `mount_disk_and_tls_probes`, `pty_watchpoint_and_shell_probes` y
`service_and_pty_probes`. `helpers/mod.rs` los reexporta y `main.rs` hace `use helpers::*;`, así que
las pruebas los nombran igual que antes.

### Lo único que cambia en el texto del código Rust

- las cabeceras `//!` y los `use crate::*;` de los ficheros nuevos;
- `mod helpers; mod suite; use helpers::*;` en `main.rs`, y `suite/mod.rs` y `helpers/mod.rs`;
- la envoltura de cada trozo (`pub(crate) fn run(…) {` … `}`, y la tupla de retorno de `basics`) y las
  60 llamadas de `main`;
- `pub(crate)` en los 184 ítems y los 2 campos (`T162Resultado::fallos` y `pend`) que se usan fuera de
  su fichero. Los pone el guion a partir de los errores de `cargo check`.

**El guion** (`notas/t270/split.py`) parte siempre del original (`git show d458014:…`) y de una
especificación con los cortes, los nombres, los parámetros y los `pub(crate)`. Así se pudo repetir tras
cada `cargo check` hasta que compiló.

### Los guiones que leían `main.rs`

Cinco guiones leían `userland/bin/test_posix/src/main.rs` como si fuera toda la suite. Ahora leen
`scripts/posix_suite_sources.py` (fichero nuevo):

- `text()` devuelve los ficheros seguidos en el orden en que corren (`main.rs`, `suite/` en el orden
  de `suite/mod.rs` y `helpers/`), que es el código de antes con las cabeceras de los ficheros nuevos;
- `locate()` traduce una línea de ese texto a su fichero y su línea.

| Guion | Qué hace con las fuentes |
|---|---|
| `build.py` | la guardia contra pruebas tautológicas (ciclo 47) |
| `auditoria_pruebas.py` | la auditoría estricta de `check_repo` (el JSON da ahora fichero y línea) |
| `verificar_sin_sustrato.py` | cada SIN-SUSTRATO con su ticket, fichero a fichero (su prueba copia todas las fuentes y cambia el fichero que tiene el texto) |
| `test_select_zero_timeout.py` | las TEST 2044, 2046 y 2601 |
| `test_modulos_vivos.py` | las pruebas de audio honestas |

Un documento vigente citaba una línea de `main.rs`: RFC-0025 situaba en `main.rs:2429` el sitio
donde la suite baja a uid 1001, una cita ya vieja. Pasa a `suite/tests_0022_0058.rs:197`, donde está
hoy el `setresuid(1001, 1001, old_uid)`.

## Prueba

- **El código es el mismo, byte a byte.** `notas/t270/verify_split.py` reconstruye el `main.rs`
  original con los ficheros nuevos. Quita las cabeceras, las envolturas, las llamadas y los
  `pub(crate)` añadidos (186) y compara línea a línea. Las únicas diferencias son nueve líneas en
  blanco entre ítems, en los cortes de los ayudantes.
- Los 9 571 literales de cadena de `test_posix` son los mismos, así que las trazas tampoco cambian.
- `cargo check` sin errores y con los mismos diez avisos que antes, que solo cambian de fichero y de
  línea. Compila la build completa.
- Los cinco guiones dan lo mismo que con el original (comparado contra una copia de `d458014`):
  - `auditoria_pruebas.py`, con y sin `--estricto`: 3 085 pruebas, 2 503 OK, 582 PENDIENTE y ningún
    hallazgo. El JSON solo cambia en `linea`, que pasa a ser la del fichero y viene con su `fichero`.
  - `verificar_sin_sustrato.py`: las mismas 574 SIN-SUSTRATO con ticket abierto.
  - La guardia de `build.py`: ninguna tautología.
  - Pasan `test_select_zero_timeout` y `test_modulos_vivos`.
- Pasan `code_order` y `check_repo.py`.

## Resultado

| Fichero | Líneas |
|---|---|
| `src/main.rs` | 205 |
| `src/suite/` (60 trozos) | de 141 a 768 |
| `src/helpers/` (9 ficheros) | de 715 a 785 |

- Ningún fichero de la zona pasa de 800 líneas. `test_posix` sale de la deuda de tamaño, que baja de
  4 a 3 ficheros (quedan `headless_runner.py`, `build.py` y `linea_base.py`, de T-271 y T-272).
- La deuda de nombres sube de 5 810 a 5 824. Se cuenta por fichero: un nombre en español que estaba
  una vez en `main.rs` cuenta ahora una vez en cada fichero en que aparece. `code_order.py` lo deja
  pasar porque los nombres vienen del mismo `main.rs` (T-261). La parte 2 los vacía.
- Suite completa en la CI: **3305/3305/0**, run 50745729690, `c99eabc`, con todos los jobs al primer intento.
