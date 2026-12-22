# T-289 — Lo que lee una máquina, en inglés

L1 · 2026-12-22 · RFC-0026 · hallazgo de T-288 (el inventario con `scripts/spanish_words.txt`).

## 1. Antes

La CI, el runner y `/proc` leían rótulos y claves con palabras en español: los 146 rótulos de la
serie entre corchetes (`[SILICIO-PASS]`, `[T059-AZAR-PASS]`, `[TUBERIA-FALLO]`, `[MODO DEGRADADO]`…),
los marcadores sin corchete que espera el anfitrión (`BANCO-FIN`, `T-SPAWN-FIN`, `T013-FALLO`), los
nombres de fichero de evidencia (`SONDA-SIN-BASE.serial.log`, `DOOM-ESCRITORIO.png`), la marca de los
commits que abre la suite completa (`[suite completa]`), los artefactos de la CI
(`portix-os-imagenes-*`, `portix-os-fuente-*`), el fichero `resultados.json` con su esquema
(`modo`, `trozo`, `comprobaciones`), el esquema de `scripts/audit/banners.json` (`reales`,
`emisores`, `comprobaciones`, `guardas`…), las etiquetas de categoría de `test_posix`
(`SIN-SUSTRATO`, `PENDIENTE`, `RESUMEN-DE-EPOCA`, `NO-VERIFICADO`), las 574 filas de
`docs/PRUEBAS_PENDIENTES_TEST_POSIX.md` que las citan y las claves de `/proc` y de la línea base
(`ext2_ciclos_*`, `irq0_reinyectados`, `sistema`, `titulo`, `banco`, `resultados`…). El comprobador
de nombres (`scripts/code_order.py`) no miraba ninguno de ellos: son datos, no identificadores.

## 2. Cambio

- **Rótulos de la serie** (parte 1 y 2, 163 + 47 ficheros): los renombradores
  (`notas/t289/rename_tags.py` y `notas/t289/rename_runs.py`, fuera del repo) aplicaron el mapa de
  `notas/t289/applied_map.json`: `SILICIO→SILICON`, `T059-AZAR→T059-RANDOM`, `TUBERIA-FALLO→PIPE-FAILURE`,
  `T4948-SONDA→T4948-PROBE`, `NO-VERIFICADO→UNVERIFIED`, `SIN-BASE→NO-BASE`,
  `[MODO DEGRADADO]→[DEGRADED MODE]`, `[SILICIO-`→`[SILICON-`, los patrones escapados de
  `grep`/regex de la CI, etc. Se quedan en español los rótulos de pantalla para personas
  (`[MODIFICADO]`, `[ASISTENTE]`, `[ADVERTENCIA]`, `[PELIGRO]`, `[AVISO]`, `[CIERRE]`, `[ETIQUETA]`)
  y los comentarios de código.
- **Marcadores sin corchete** (parte 3): `BANCO-*→BENCH-*`, `T-SPAWN-FIN→T-SPAWN-END`,
  `T013-FALLO→T013-FAILURE`, `SONDA-SIN-BASE.serial.log→PROBE-NO-BASE.serial.log`,
  `DOOM-ESCRITORIO→DOOM-DESKTOP`, las firmas `*-INICIO`/`*-FIN` de la GPT → `*-START`/`*-END`,
  `PORTIX-NVME-SILICIO-LBA0→PORTIX-NVME-SILICON-LBA0` (se reescriben los discos de prueba, no hay
  disco persistente), `T229-TECLADO→T229-KEYBOARD`, `[sonda gui]→[gui probe]`,
  `[sonda doom]→[doom probe]`.
- **Etiquetas de categoría** (parte 4): `SIN-SUSTRATO→NO-SUBSTRATE`, `PENDIENTE→PENDING`,
  `RESUMEN-DE-EPOCA→EPOCH-SUMMARY`, `NO-VERIFICADO→UNVERIFIED` en el código de `test_posix`
  (incluyendo los dos ficheros que git ve como binarios) y en todo lo que las lee
  (`audit_tests.py`, `preflight.py`, `check_no_substrate.py`, `merge_chunks.py`, `suite_posix.py`).
  El doc generado pasa a llamarse `docs/PENDING_TESTS_TEST_POSIX.md` y la tabla interna también.
- **Marca de los commits**: `[suite completa]→[full suite]` en `build.yml`, `toolchain.py`,
  `test_toolchain.py`, `test_publish_alpha.py` y los documentos vivos.
- **Artefactos de la CI**: `portix-os-imagenes-${sha}→portix-os-images-${sha}` y
  `portix-os-fuente-${sha}→portix-os-source-${sha}`; `LEEME-ARTEFACTOS→ARTIFACTS-README`.
- **Resultados de la CI** (`results.json`): `resultados.json→results.json`, `modo→mode`,
  `trozo→chunk`, `comprobaciones→checks`, `nombre→name`, `seccion→section`,
  `pasan→passing`, `omitidas→skipped`; `trozos/→chunks/` en el job de certificación.
- **Esquema de `banners.json`**: `reales→real`, `emisores→emitters`, `comprobaciones→checks`,
  `fichero→file`, `guardas→guards`, `valores→values`, `efecto→effect`, `comandos→commands`,
  `condicional→conditional`, `dato→data`, `banners_nucleo→banners_kernel`, `rotulos_runner→runner_banners`.
- **Claves de `/proc` y de la línea base** (parte 5, 372 + 329): `ext2_ciclos_*→ext2_cycles_*`,
  `ata_ordenes_*→ata_commands_*`, `irq0_reinyectados→irq0_reinjected`,
  `version_publicada→version_published`, `etapa_en_curso→current_stage`, `certificacion→certification`
  en `docs/estado.json` y su comprobación; px-bench imprime `BENCH <name> median=… unit=…` y
  `BENCH-START`/`BENCH-INFO`/`BENCH-END`; la línea base usa `system`, `title`, `bench`, `results`.
- **Comprobador** (`scripts/code_order.py`): nuevo método `spanish_markers` dentro de `scan()`
  que mira rótulos entre corchetes, marcadores sin corchete, claves snake_case (entre comillas y
  sueltas), la marca `[full suite]` y los nombres `portix-os-*`; falla si alguno lleva palabra del
  léxico. No mira comentarios, líneas `Uso:`/`Usage:`, el texto de pantalla de `MARKER_KEEP`, los
  nombres estándar (`sin_addr`, `ssi_signo`, `FIN-WAIT-2`, El Torito…) ni los identificadores ya
  cubiertos por la regla de nombres. `scripts/test_code_order.py` trae 9 pruebas nuevas.
- **Documentos vivos**: los que citaban los nombres viejos ahora citan los nuevos
  (TICKETS de los tickets abiertos, RFC-0010, RFC-0014, RFC-0019, RFC-0024, RFC-0001, RFC-0011,
  RFC-0026, VERSIONADO, ARCHITECTURE, LINEA_BASE, UI, MEMORY, BASH_Y_TERMINAL, GLOSARIO,
  METODOLOGIA_DEPURACION, GUIA_INSTALACION_BAREMETAL, COMPILACION_GUI_LINUX, README).
  Las filas de tickets ya «Hecho», las decisiones fechadas del plan y los registros históricos se
  quedan como salieron.

## 3. Lo que sigue en español a propósito

El texto de pantalla para personas y los comentarios de código (decisión del 2026-12-21); los
registros históricos, las evidencias anteriores y las filas de tickets cerrados; las líneas
`*Antes:*` del CHANGELOG; `scripts/test_t288_abi_names_host.py`, que cita los nombres viejos de la
frontera de ABI a propósito (falla si vuelven); los nombres estándar de POSIX y TCP (`sin_addr`,
`ssi_signo`, `snd_una`, `FIN-WAIT-2`) y el formato El Torito.

## 4. Prueba

- En el anfitrión: `scripts/code_order.py` con el comprobador nuevo no encuentra nada, y
  `scripts/test_code_order.py` pasa con sus 9 pruebas nuevas de rótulos, marcadores y claves.
- En el anfitrión, el resto: `check_repo.py` en verde (933 pruebas, 29 omitidas a propósito;
  incluye `check_no_substrate` con 574 `NO-SUBSTRATE` con ticket, `no_false_banners`,
  `check_state` y `check_semantics`).
- La compilación completa (`build.py --no-run`) en verde con el núcleo y el userland renombrados.
- En la CI, con la suite completa: (a rellenar en la certificación)
