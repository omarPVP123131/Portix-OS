# T-270 · Parte 2: los nombres de `test_posix` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-270: los nombres del código de `userland/bin/test_posix/`
pasan al inglés según el [glosario](../../GLOSARIO_CODIGO.md). Los comentarios, las trazas (`[TEST n]`
y sus textos), los números de TEST y su orden siguen igual. La parte 1 ([L1-particion.md](L1-particion.md))
partió `src/main.rs` en 60 ficheros de `src/suite/` y nueve de `src/helpers/` sin renombrar nada. El
método es el de T-264 … T-269 ([L2-nombres.md](../t269/L2-nombres.md)).

## Antes

- Después de la parte 1, la zona tenía 783 entradas en `scripts/deuda_nombres.txt` (616 nombres
  distintos), repartidas entre los 72 ficheros. El comprobador (`code_order.spanish_identifiers`)
  encontró 770 nombres distintos en español.
- Ningún fichero de la zona tenía nombre en español: los de la parte 1 ya nacieron en inglés.
- La deuda de nombres tenía 5 824 nombres en 251 ficheros.

## Cambio

**Qué se renombra.** `test_posix` es un *crate* propio y ningún nombre de la zona se usa fuera de ella
(`portix-rt` ya está en inglés desde T-267). Así que todos los nombres se cambian en todas las fichas de
código de la zona, sin distinguir ítems de locales.

| Grupo | Nombres |
|---|---|
| Ítems (funciones, constantes, estáticos, estructuras) | 234 |
| Locales y parámetros | 536 |
| Se quedan | 0 |

Las funciones de las sondas conservan su prefijo de ticket y solo se traduce el resto
(`t190_matar_grupo` → `t190_kill_group`). En total, 5 316 fichas en 54 ficheros. Muestra de la tabla (la
completa está en `notas/t270/l2/traducciones.py`, fuera del repositorio):

| Antes | Después |
|---|---|
| `ejecutar_sh`, `leer_texto`, `rt_orden_handler`, `ahora_ms` | `run_sh`, `read_text_file`, `rt_order_handler`, `now_ms` |
| `PilaHilo`, `T162Resultado`, `T185Conector`, `T185Modo`, `T185Recursos`, `T207Pila` | `ThreadStack`, `T162Outcome`, `T185Connector`, `T185Mode`, `T185Resources`, `T207Stack` |
| `TECLAS`, `RONDAS`, `VUELTAS`, `CODIGO`, `T221_ETAPAS`, `T111_RECUPERACION` | `KEYS`, `ROUNDS`, `LAPS`, `CODE`, `T221_STAGES`, `T111_RECOVERY` |
| `HILO_TID_4933`, `PILA_4933`, `RT_ORDEN`, `SI_SIGNO`, `T207_DATO` | `THREAD_TID_4933`, `STACK_4933`, `RT_ORDER`, `SEEN_SIGNAL`, `T207_DATUM` |
| `t090_buscar_en_nodo`, `t090_solo_lectura`, `t111_tamano_por_pty`, `t162_sonda_todos` | `t090_find_in_node`, `t090_read_only`, `t111_size_via_pty`, `t162_probe_all` |
| `t163_como_1001`, `t165_en_hijo`, `t186_vaciar_buzon`, `t190_cuerpo_recv_manejador` | `t163_as_1001`, `t165_in_child`, `t186_drain_mailbox`, `t190_body_recv_handler` |
| `t191_sonda_sin_cerrojos`, `t207_hilo_en_cr3`, `t223_preparar_1001`, `t5023_enviar_con_fd` | `t191_probe_lockless`, `t207_thread_in_cr3`, `t223_setup_1001`, `t5023_send_with_fd` |

**Lo que no cambia:** los literales (trazas, rutas, nombres de `/proc`), los números de TEST, los
comentarios y los nombres de los ficheros.

**Decisiones de traducción:**

- Siguen el glosario y las zonas anteriores. Las traducciones heredadas que dependían del sentido en otra
  zona se corrigen aquí: `corto` → `short_read`, `ficha` → `status_text`, `prueba` → `test_id`,
  `libre` → `free_ram`, `hallado` → `located`, `vieja` → `old_value`, `vuelta` → `back`, `fijar` →
  `pin_cpu` (fija la afinidad), `forma` → `well_formed` (comprueba el formato).
- Choques y sentidos resueltos por fichero:
  - `espera` es un `Timespec` en `service_and_pty_probes.rs` (`wait_ts`), un contador de vueltas en
    `cpu_accounting_and_forks.rs` (`waited`) y la función que espera a un hijo en `tests_4372_4916.rs`
    (`wait_child`);
  - en `basics.rs`, `tiene`, `leer_ok` y `ruta` pasan a `has_bytes`, `first_read_ok` y `proc_path`,
    porque la misma función ya tiene `contains`, `read_ok` y `path`;
  - `raiz` → `root_id` (`privilege_rules.rs`), `esperado` → `expected_ret` y `cabeza` → `robust_head`
    (`tests_0642_0698.rs`), `ruta` → `path_buf` (`tests_1312_1357.rs`) y `file_path`
    (`tests_2756_2812.rs`), `fallos` → `failure_list` (`tests_3151_3987.rs`), por la misma razón.

**Cómo se renombra:**

- Solo fichas de código: las posiciones las da `code_order.strip_rust`, que deja en blanco comentarios y
  literales. `renombrar.py --comprobar` avisa de los choques dentro de una función. Quedan cuatro
  avisos, y son campos de un literal de estructura (`mode: modo` → `mode: mode`, `events: …`), válidos.
- El renombrador lee y escribe bytes: los ficheros con CRLF lo conservan, y el diff solo trae las
  líneas que cambian.
- Las 10 citas entre comillas invertidas de los comentarios que nombran un ítem o parámetro renombrado
  (`t190_matar_grupo`, `ejecutar_sh`, `codigo`, `hilo`, `por_rt`…) apuntan al nombre nuevo.
- `scripts/build.py` busca dos de estos nombres en las fuentes: el detector de pruebas tautológicas
  cuenta `ejecutar_sh(` y `leer_texto(` como llamadas reales. Pasa a buscar `run_sh(` y
  `read_text_file(` (la misma línea; el fichero no crece). Ningún otro guion ni documento vigente cita
  nombres de la zona.

## Prueba

- Ficha a ficha, el código de los 54 ficheros (sin comentarios ni literales) es el mismo que en `HEAD`.
  Hay el mismo número de fichas, y cada ficha distinta es uno de los 778 pares (viejo, nuevo) de la
  tabla: ningún otro cambio.
- Los 9 571 literales de cadena de `test_posix` son los mismos, así que las trazas, los nombres de las
  comprobaciones y la salida tampoco cambian.
- Los guiones que leen las fuentes dan lo mismo que antes, byte a byte: `auditoria_pruebas.py` (normal,
  `--estricto` y `--json`: 3 085 pruebas, 0 hallazgos), `verificar_sin_sustrato.py` (574 pruebas
  SIN-SUSTRATO, todas con ticket), el detector de tautologías de `build.py` (`[]`) y las pruebas del
  anfitrión `test_select_zero_timeout`, `test_modulos_vivos` y `test_verificar_sin_sustrato`.
- `cargo check` de `test_posix` sin errores y con los mismos 10 avisos que antes. Compila la build
  completa. Pasan `code_order`, `verificar_reglas` y `check_repo.py`.
- Suite local `--trozo base` con la imagen nueva: **187/187/0**.
- Ningún fichero de la zona pasa de 800 líneas.

## Resultado

- La zona sale de la deuda de nombres: ningún nombre en español en `userland/bin/test_posix/`.
- La deuda de nombres baja de 5 824 a 5 039; la de nombres de fichero sigue en 192.
- La parte 1 quedó certificada con la suite completa en la CI: **3305/3305/0**, run 50745729690, `c99eabc`.
- Suite completa en la CI: **3305/3305/0**, run 50750366976, `a347e53`, con todos los jobs al primer intento. T-270 queda hecho.
