# T-282 · Parte 3: los ficheros del invitado de `scripts/` en inglés

RFC-0026 §1 (desde el 2026-12-21, petición del usuario: «Pasa las órdenes a inglés»). La parte 1
([`L1-nucleo.md`](L1-nucleo.md)) cambió lo que se escribe al núcleo y la parte 2 ([`L2-programas.md`](L2-programas.md)),
lo que se escribe a los programas de `userland/`. Esta cambia los ficheros que la suite lleva al invitado: su nombre va
dentro de la imagen (`/usr/src/…`) o en las órdenes que escribe la suite (`run /usr/local/t031 dormido 7`).

## Antes

- `scripts/sondas/`: 16 sondas que el anfitrión compila y la suite descarga al invitado, cinco con nombre español
  (`t005_hilos.c`, `t015_sueno.rs`, `t017_exec_hilo.c`, `t028_reloj.rs`, `t035_memoria.rs`).
- Diez guiones `scripts/prueba_t*.sh`, tres programas `scripts/pcc_prueba*.c` y `scripts/prueba_tcc.c`, más
  `scripts/pcc_Makefile`. La imagen los lleva como `/usr/src/prueba_t1.sh`, `/usr/src/prueba_pcc.c`,
  `/usr/src/prueba_tcc.c`…, y la suite compila a `/tmp/prueba_pcc`, `/tmp/prueba_tcc`, `/tmp/prueba_def`.
- Los modos de las sondas, que se escriben en la orden, en español: `t028 reloj`; `t034 directo|dormido|wait-dormido|
  sigkill-hilos|futex-lider`; los de `t033_smp` (`proteccion`, `marcos`…) y `t035` (`usuario`, `perezosa`,
  `pila-protegida`…); `t017 hijo`; `t237 completo`. El control negativo de T-031 escribía `modo-invalido`.
- El guion de T-013 crea y ejecuta por `PATH` un programa `/usr/bin/t013prueba`.
- 27 entradas en `scripts/file_name_debt.txt`, todas de estos ficheros.

## Cambio

### Ficheros

| Antes | Ahora |
|---|---|
| `scripts/sondas/` | `scripts/guest_probes/` |
| `t005_hilos.c`, `t015_sueno.rs`, `t017_exec_hilo.c` | `t005_threads.c`, `t015_sleep.rs`, `t017_exec_thread.c` |
| `t028_reloj.rs`, `t035_memoria.rs` | `t028_clock.rs`, `t035_memory.rs` |
| las otras 11 sondas | mismo nombre, en `scripts/guest_probes/` |
| `scripts/prueba_tN.sh` (10) | `scripts/guest_tests/test_tN.sh` |
| `scripts/pcc_prueba.c`, `pcc_prueba2.c`, `pcc_prueba3.c` | `scripts/guest_tests/test_pcc.c`, `test_pcc2.c`, `test_pcc3.c` |
| `scripts/prueba_tcc.c`, `scripts/pcc_Makefile` | `scripts/guest_tests/test_tcc.c`, `scripts/guest_tests/pcc_Makefile` |

El nombre del binario de cada sonda sigue al del fuente (`build/packages/t005_threads`, `…:8000/t005_threads`).

### En el invitado

| Antes | Ahora |
|---|---|
| `/usr/src/prueba_tN.sh` | `/usr/src/test_tN.sh` |
| `/usr/src/prueba_pcc.c`, `prueba_pcc2.c`, `prueba_pcc3.c` | `/usr/src/test_pcc.c`, `test_pcc2.c`, `test_pcc3.c` |
| `/usr/src/prueba_tcc.c` | `/usr/src/test_tcc.c` |
| `/tmp/prueba_pcc*`, `/tmp/prueba_tcc`, `/tmp/prueba_def`, `/tmp/prueba_apk` | `/tmp/test_pcc*`, `/tmp/test_tcc`, `/tmp/test_def`, `/tmp/test_apk` |
| `/usr/bin/t013prueba` | `/usr/bin/t013probe` |

### Modos de las sondas

| Sonda | Antes | Ahora |
|---|---|---|
| `t028_clock` | `reloj` | `clock` |
| `t034_exit_group` | `directo`, `dormido`, `wait-dormido`, `sigkill-hilos`, `futex-lider` | `direct`, `asleep`, `wait-asleep`, `sigkill-threads`, `futex-leader` |
| `t033_smp` | `proteccion`, `control-proteccion`, `marcos`, `proteccion-local`, `control-proteccion-local` | `protection`, `control-protection`, `frames`, `protection-local`, `control-protection-local` |
| `t035_memory` | `usuario`, `control-usuario`, `usuario-lectura` | `user`, `control-user`, `user-read` |
| | `pipe-invalida`, `socket-invalido`, `[control-]pipe-parcial`, `[control-]socket-parcial` | `pipe-invalid`, `socket-invalid`, `[control-]pipe-partial`, `[control-]socket-partial` |
| | `perezosa`, `control-perezosa-accesible`, `control-perezosa-desmapeada` | `lazy`, `control-lazy-accessible`, `control-lazy-unmapped` |
| | `pila-protegida`, `control-pila-accesible`, `pila-creciente`, `protegida-materializada` | `guarded-stack`, `control-stack-accessible`, `growing-stack`, `guarded-materialized` |
| `t017_exec_thread` | `hijo` (se relanza a sí mismo) | `child` |
| `t237_iconv` | `completo` | `full` |
| control negativo de T-031 | `modo-invalido` | `invalid-mode` |

Los predicados (`checks_t033_smp.py`, `checks_t034.py`, `checks_t035_memory.py`), sus pruebas y las sondas del
anfitrión que los usan (`probe_smp_b203.py`, `probe_frames_b203.py`, `probe_t031_b203.py`, `probe_t035_b203.py`,
`probe_t035_uefi.py`) escriben los modos nuevos.

### Etiquetas y trazas

Cambian solo las que citan el fichero o el modo: «PCC: compila test_pcc.c …», «T-005: t005_threads.c compilado …»,
«T-017: t017_exec_thread.c compilado …», «T-031 direct: …», «T-031 asleep: …», «T-031 wait-asleep: …»,
«T-031 sigkill-threads: …», y la traza de T-237, que imprime su modo: `[T237-PASS] iconv full: …`. Las dos de T-003 que miden lo que
gcc compila de `test_tcc.c` cambian de cifra (ver la prueba). Las demás trazas no
cambian (`[T034-WAIT-DORMIDO]`, `[T034-SIGKILL-HILOS]`, `[T028-RELOJ-PASS]`…), ni los textos de las sondas.
`scripts/audit/banners.json` sigue las rutas y las etiquetas.

### Lo que no se toca

- Las entradas antiguas del CHANGELOG, `docs/historico/`, las evidencias, las filas de tickets cerrados y las tablas de
  commits de las RFC conservan los nombres de entonces; la prueba de T-222 sigue comprobando que no vuelve
  `scripts/sondas/t006_stdin.c`.
- Los identificadores dentro de las sondas y los guiones (`hilo_exec`, `fallos`, `/tmp/hola_gcc.o`…) son de T-271
  parte 3; cambian de ruta en `scripts/names_debt.txt`, no de contenido.
- Los nombres en el invitado que no salen de un fichero de `scripts/` (`/usr/local/t031`, `/usr/local/t033smp`,
  `/usr/local/t035mem`) ya no tenían palabras en español.

### Cómo

Dos guiones de `notas/t282/l3/` (fuera del repo), cada uno ejecutado una vez. `invitado.py` mueve los 31 ficheros con
`git mv`, cambia las rutas en todo el árbol vigente y los modos solo en los ficheros que los usan: los modos con guion
como palabra entera y los que también son palabras corrientes (`directo`, `usuario`, `reloj`…) solo entre comillas, en
una lista `a|b` o `a,b`, tras `modo=`, tras la ruta de la sonda en una orden `run` o en la etiqueta `T-031 <modo>:`.
Los retoques que quedaban (el uso de `t034_exit_group`, la cabecera de `t237_iconv.c`, `t013probe`, `invalid-mode`) se
hicieron a mano. `docs_parte3.py` escribe esta evidencia y el resto de documentos. `code_order.py --actualizar-deuda`
vacía la deuda de nombres de fichero.

## Prueba

- Las sondas cambiadas compilan en el anfitrión con los mismos argumentos que la suite (rustc `+crt-static`, gcc
  `-static -pthread -Werror`), y fuera de Portix `t017_exec_thread` se relanza con `child` y pasa, `t237_iconv full`
  imprime `[T237-PASS] iconv full: …`, y `t034_exit_group` y `t033_smp` responden a un modo desconocido con el uso
  nuevo.
- `check_repo` pasa, con las pruebas del anfitrión de los predicados (`test_checks_t033_smp`, `test_checks_t034`,
  `test_checks_t035_memory`, `test_probe_smp_b203`), `test_repo_c`, `test_no_false_banners` y `test_code_order`; la
  deuda de nombres de fichero baja de 27 a 0.
- La primera run de la parte 3 (50885729608, `83f710c`) dio 3303/3305: las dos caídas son de T-003, que mide el
  objeto y el ejecutable que el gcc de Alpine compila de `/usr/src/test_tcc.c`. Los dos llevan el nombre del fuente
  en la tabla de símbolos y con `test_tcc.c`, 2 bytes más corto que `prueba_tcc.c`, miden 8 bytes menos: 3544 y 18600
  bytes en vez de 3552 y 18608. El commit siguiente pone las medidas nuevas en la suite y en sus dos etiquetas.
- Suite completa en la CI: **3305/3305/0**, run 50889197422, `c754fe7`; la certificación pasa al primer intento y la suite rápida de la ISO falla por azar en la TEST 4058 (T-277, 2891/2892), que no entra en la certificación. La suite escribe los nombres nuevos:
  `/usr/src/test_t1.sh` … `test_t004c.sh`, `portix-cc /usr/src/test_pcc.c -o /tmp/test_pcc`, `tcc … /usr/src/test_tcc.c`,
  descarga `t005_threads`, `t015_sleep`, `t017_exec_thread` y `t028_clock`, y llama `t028 clock 20`,
  `t031 direct 42`, `asleep 7`, `wait-asleep 7`, `sigkill-threads`, `invalid-mode` y `t237 full`.
- Esta run contiene también el código de la parte 2 y la certifica.

## Resultado

- Los ficheros del invitado de `scripts/` y los modos de las sondas están en inglés; `scripts/file_name_debt.txt`
  queda vacía: ningún fichero del repo tiene nombre en español.
- Mismo número de comprobaciones (ESPERADAS 3305), todas en verde.
- Con las partes 1 y 2, T-282 queda hecho: lo que el usuario escribe a Portix está en inglés y sin alias.
