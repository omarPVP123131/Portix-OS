# T-261 · Parte 2: los nombres de `kernel/src/process/` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-261: los nombres del código de `process/` pasan al inglés
según el [glosario](../../GLOSARIO_CODIGO.md). Los comentarios, las trazas y los textos siguen en
español. La parte 1 ([L1-particion.md](L1-particion.md)) partió los ficheros sin renombrar nada.

## Antes

- `process/` tenía 508 identificadores en español, contados por `scripts/code_order.py` con el léxico y el
  glosario. Por ejemplo `schedule_desde_syscall`, `liberar_mm_al_salir`, `Process::raiz`,
  `ExecTransaccion` o `RODAJA_SIN_CERROJO`, y los ficheros `carga.rs` y `temporizadores.rs`.
- `scripts/deuda_nombres.txt` tenía 11 621 entradas en 414 ficheros.

## Cambio

**Qué se renombra.** Se clasificó cada nombre según dónde se define y dónde se usa:

| Grupo | Nombres | Qué se hace |
|---|---|---|
| Definidos en `process/` (función, tipo, constante, estático, módulo, campo) | 145 usados también fuera y 201 solo dentro | Se renombran en `process/` y en cada sitio de fuera que los nombra |
| Locales de `process/` con un nombre que también se usa fuera para otra cosa | 71 | Solo dentro de `process/` |
| Definidos fuera de `process/` (`asignar_marco_usuario`, `buscar`, `ruta`, `Bloque`…) | 91 | No se tocan: son de otras zonas (T-076, T-262 … T-266). Once también son variables locales en `process/`, y esas apariciones sí se renombran |

El mapa tiene 428 pares, por ejemplo:

| Antes | Después |
|---|---|
| `schedule_desde_syscall` | `schedule_from_syscall` |
| `liberar_contexto_saliente` (también en `arch/isr.asm`) | `release_outgoing_context` |
| `liberar_mm_al_salir` | `release_mm_on_exit` |
| `ExecTransaccion`, `exec_transaccion` | `ExecTransaction`, `exec_transaction` |
| `Process::raiz`, `raiz_len` | `Process::root`, `root_len` |
| `Process::sueno_fin` … `sueno_req` | `sleep_end` … `sleep_req` |
| `TemporizadorPosix`, `Process::temporizadores` | `PosixTimer`, `Process::timers` |
| `RODAJA_SIN_CERROJO` | `SLICE_WITHOUT_LOCK` |
| `ESPERA_NO`, `ESPERA_SENAL`, `ESPERA_MATABLE` | `WAIT_NONE`, `WAIT_SIGNAL`, `WAIT_KILLABLE` |
| `senal_interrumpe` | `signal_interrupts` |
| `carga::carga` | `cpu_stats::load_average` |

Ficheros: `carga.rs` → `cpu_stats.rs` (tiempos de CPU, interrupciones y carga media) y
`temporizadores.rs` → `timers.rs`.

**Cómo se renombra:**

- **Dentro de `process/`** se cambia cada ficha de código por su nombre nuevo. Las posiciones las da
  `code_order.strip_rust`, que deja en blanco los comentarios y los literales, así que ni las cadenas ni
  las trazas cambian. Antes de escribir se comprueba en cada función que el nombre nuevo no esté ya en
  uso y que dos nombres viejos no acaben en el mismo. No hubo ningún caso.
- **Fuera de `process/`** no se reemplaza en todo el árbol. Se compila el núcleo y cada error «no se
  encuentra `x`» se arregla en su fila y columna: 416 nombres en 18 ficheros `.rs`, sobre todo
  `syscall/mod.rs`, `drivers/storage/procfs.rs`, `syscall/sueno.rs` y `arch/`, más la etiqueta
  `extern` de `arch/isr.asm`. Tres inicializaciones
  abreviadas de `struct` se escriben con el campo nuevo y la variable vieja de la otra zona, por
  ejemplo `write: escritura`.
- **Se deshacen los cambios que nombraban cosas de otras zonas.** Si el compilador no encuentra un
  nombre nuevo dentro de `process/`, ese nombre era de fuera:
  - `perfil_exec::sumar` y los campos `PerCpu::proceso_cache`, `saliente` y `salida_en_espera`
    (`arch/percpu.rs`, T-262) vuelven a su nombre.
  - El campo privado `ruta` de `OpenFifo` sí es de `process/` y pasa a `path`.
- **Comentarios.** 53 citas entre comillas invertidas de un nombre renombrado, en comentarios de
  `kernel/src`, apuntan al nombre nuevo (por ejemplo «`schedule_from_syscall`»). El texto sigue en
  español. Los documentos históricos y las evidencias no se tocan.

**Pruebas del anfitrión.** Cuatro pruebas buscan trozos de código de `process/` o llevan un arnés con
sus nombres. Se actualizan esos trozos:

- `test_sonda_t022`;
- `test_t033_exec_owner_host`;
- `test_t033_exit_contract_host`;
- `test_t033_tlb_reclamation`: aquí no cambian los trozos que vienen de `syscall/mod.rs`
  (`drop(exec_transaccion)`, `self.pila`) ni el texto del `panic!` de `mem/paging.rs`.

**Deudas:**

- `deuda_nombres.txt`: 11 621 → 11 105 entradas, en 386 ficheros (`--actualizar-deuda`).
- Siguen en `process/` 84 nombres en español. Todos son de otras zonas: llamadas a `mem/`, `arch/`,
  `fs/`, `syscall/`, más los tres campos de `PerCpu` y `perfil_exec::sumar`.
- `deuda_safety.txt` sigue con 652 entradas. Renombrar dentro de 61 bloques `unsafe` sin
  `// SAFETY:` cambia su huella, así que se recalcula. Antes de escribirla se comprueba que los bloques
  sin documentar son los mismos que en `ce65c88`: 652 y 652, en el mismo fichero, la misma línea y de la
  misma clase. Ningún bloque nuevo entra en la deuda. Escribir los `// SAFETY:` es de T-215.
- `deuda_tamano.txt` sigue con 37 ficheros. En `process/` ninguno pasa de 800 líneas.

**Glosario.** Diez términos nuevos para que las demás zonas traduzcan igual: acuse → `ack`, desvío →
`override`, emisor → `sender`, estacionar → `park`, huérfano → `orphan`, interno → `inner`, retiro →
`retire`, rodaja → `slice`, temporizador → `timer`, veredicto → `verdict`. Todos estaban ya en el
léxico, así que el comprobador no cambia.

**Corrección a la parte 1.** [L1-particion.md](L1-particion.md) y su entrada del CHANGELOG dicen que
pasan a `pub(super)` 10 funciones privadas. Son 12. Hoy hay 13 `pub(super) fn` en `process/`: esas 12
más `exit_status::status_from_signal`, que ya lo era.

## Prueba

- **Literales:** se comparan con `ce65c88` los literales de cadena de los 59 ficheros `.rs` que cambian
  (entre ellos los dos renombrados). Son 2 492 y todos iguales, así que las trazas no pueden cambiar.
- **Finales de línea:** `git diff --stat` da lo mismo con y sin `--ignore-cr-at-eol`, así que no se
  pierde ningún CRLF.
- **Compilación y comprobaciones:**
  - `cargo check` del núcleo (`#![deny(warnings)]`) y `scripts/build.py --no-run` completos
    (`BUILD_RC=0`).
  - `check_repo.py` en verde (RC=0): 886 pruebas de anfitrión, `verificar_reglas` (deuda 652 y
    clippy), `code_order` (11 105), código vivo, plan, enlaces y semántica.
- **Suite en QEMU:** `--trozo base` en local, sin build (ver Resultado). La suite completa la certifica la
  CI de este commit (`[suite completa]`).

## Resultado

- `process/` usa nombres en inglés en todo lo que define y en sus locales.
- Ningún fichero de `process/` pasa de 800 líneas; el mayor es `debug.rs`, con 641.
- La parte 1 quedó certificada con la suite completa en la CI: **3293/3293/0**, run 50564311834,
  `b30a25a`.
- `--trozo base` de esta parte en local: **187/187/0**, igual que la parte 1.
- Suite completa de esta parte en la CI: **3293/3293/0**, run 50566416813, `6a4b6f3`, con todos los
  jobs en verde al primer intento. T-261 queda hecho.
