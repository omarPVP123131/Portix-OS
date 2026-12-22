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
- **Ronda final (tras la CI de `c147a23`)**, a dos caras emisor↔consumidor:
  - Claves que el renombrador masivo había fusionado o dejado (`\n`+clave): `nfallos_page_cycles→
    failures_page_cycles`, `nimagenes_failures→images_failures`, `nvida_*→life_*`,
    `ntsc_now→tsc_now`, `nirq0_reinjected→irq0_reinjected` en `reports.rs`;
    `\nnucleos_en_linea→\ncores_online`/`cores_planificables` en `content.rs`.
  - Literales con longitud en el código (la CI falló dos veces por renombrar la cadena sin
    ajustar la longitud): TEST 2934 escribe 9 bytes de `b"DUP2-DATA"` (ya no 10) y TEST 4905
    compara `[..6]` de `PAGE-2`/`PAGE-3` en la imagen de swap.
  - Contabilidad de `/proc/smp`: `abiertas→open`, `nativa→native`, `respiros→breathers`
    (`abiertos→opened`, `saltados_irqsave→skipped_irqsave`, `en→at`, `shootdowns_saved_en_batch→
    shootdowns_saved_in_batch`), `pte: carreras→races`, `cerrojo→lock`, `veces→times`,
    `materializadas→materialized`, `ya_materializadas→already_materialized`, `suenos: totales/cortos→
    sleeps: total/short`, `reloj→clock` (`llamadas→calls`, `despertados→woken`, `atascada→stuck`),
    `rodaja→slice` (`fin→end`, `cedida_al_return→yielded_on_return`, `reintentos→retries`,
    `migrations_a_idle→migrations_to_idle`), `cero→zero`, `sustituidas→replaced`, `nuevas→new`,
    `recorrido→scan`, `limpiar→clear`, `palabras→words`, `registrados→registered`,
    `heap: reservas/liberaciones→allocs/frees`, `lock_big: tomas/esperas→acquires/waits`,
    `abortados→aborted`, `tablas→tables`, `descartes: otra/fichero→discards: other/file`,
    `carrera→race`, `acuses→acks`, `nucleo/apic visto→core/apic seen`, `apagado→offline`,
    `(SIN CACHE)→(NO-CACHE)`, `periodo→period`, `reloj OK/fuera→clock OK/drift`,
    `un_kernel→single_core` con los 7 motivos de `boot.rs` en inglés, `OK/FALLO→OK/FAIL` en
    `ipi_test`/`tr`, `resultado→result` con `FALLO→FAILED`.
  - `/proc/smp_stress`: `nucleos/rondas→cores/rounds`, `contador/esperado→counter/expected`,
    `marcos_free→frames_free`, `sin_response→no_response`, `acusado/SIN ACUSE→acknowledged/NO-ACK`,
    `resultado OK/FALLO→result OK/FAILED`, `nucleo…errores→core…errors`; consumidores en
    `suite_packages.py` y `suite_threads.py`/`suite_languages.py` al mismo tiempo.
  - Banners y salidas que lee el anfitrión: `[KEYS] listo→[KEYS] ready` (emisor `portix-bench`
    y `interactive.py`, que además ahora casa `[KEYS-FAILURE]`), la orden `tcp` publica
    `bytes trimmed=` y `PAWS drops=` (antes `bytes recortados=`, `descartes PAWS=`),
    el banner de ABI `[ABI] syscall Linux sin traduccion nr=…→[ABI] syscall Linux untranslated nr=…`
    con sus 14 lectores, `/proc/abi` publica `Untranslated syscalls seen :` y la cabecera de la
    sonda B-2/C-5 usa `image=` y `deadline_vm_s=`.
  - `/proc/disk_profile`: `ext2_superbloques→ext2_superblocks`,
    `ext2_cycles_superbloques→ext2_cycles_superblocks`, `lect_calls/cycles(_metadata/_validate)→
    read_cycles…` (emisor y `DISK_KEYS` de `portix-bench`); en el anfitrión,
    `baseline_analysis.py` nombra los campos de `/sys/block` `read_ios/write_merged/…`.
  - Contabilidad COW de `/proc/frames` (`[COW-REFCOUNT] frames traced/shared/refs/peak`,
    `copies avoided (last owner)…`) con sus lectores (`suite_shell.py`, `serial_io.py`).
  - Familia del fuzzer (T-225): banners de `portix-fuzz` (`seed=/seconds=/threads=/round=/rounds=`,
    `[PORTIX-FUZZ-ROUND] … calls=`, `[PORTIX-FUZZ-STOP] kind=… round=… seed=… reproduce: …`,
    `signal-11`/`exit-N`/`no-exit`/`unkillable`, `… rounds, … calls in … s without stops (seed …)`);
    el pánico del núcleo publica `syscall: native|linux … (inside|exited)`; el driver
    `fuzz_syscalls.py` (regexes, motivos `done/panic/hung/qemu-exited/timeout/no-pid1/no-stress`)
    y su informe de la CI `fuzz-informe.json` (claves `minutes/rounds/calls/boots/stops/distinct`,
    grupos `signature/kind/count/seed/round/log`); la batería clásica imprime
    `[PORTIX-FUZZ-PASS] … calls: … invalid pointers … no panic` y `banners.json` lo describe en inglés.
  - Arranque: `[HH] kernel in upper half: rip=` y `[HH-FAILURE] upper-half map inconsistent: rip=`
    (emisor y `uefi_probe.py`); `single_core:` con los 7 motivos de `boot.rs` en inglés.
  - Sondas del anfitrión que leían `/proc/smp`: `t015_sleep.rs` (`clock:`/`sleeps:`,
    campos `short`, estadística `zeros=/shorts=`) y `t028_clock.rs` (`clock: ticks `);
    el comprobador de la B-2/C-5 (`checks_b203.py`) exige la línea nueva y su gemelo de
    evidencia histórica (`audit_evidence_b203.py`) conserva `registrados` a propósito; la sonda
    B-2/C-5 firma su informe con `image=` y `result=`.
- **Segunda CI (`1ad9a31`) — consumidores que quedaron**: el banner `[HH]` completo
  (`phys=`/`translated=` además del prefijo), los contadores COW que el TEST 4904 lee desde
  Ring 3 (`copies avoided (last owner)=`, `copies done=`, `freed at zero=`) y el `started=`
  que espera el E3c; corregidos en la ronda 3 (`5a9a01a`).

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
  `scripts/test_code_order.py` pasa con sus pruebas nuevas de rótulos, marcadores y claves.
- En el anfitrión, el resto: `check_repo.py` en verde (937 pruebas, 7 omitidas a propósito;
  incluye `check_no_substrate` con 574 `NO-SUBSTRATE` con ticket, `no_false_banners`,
  `check_state` y `check_semantics`).
- La compilación completa (`build.py --no-run`) en verde (5.ª compilación de la serie, con los
  fusionados y la contabilidad de `/proc/smp` ya en inglés).
- Local, en QEMU: las secciones que leen lo renombrado (todo el trozo *ecosystem* con la
  conformancia POSIX donde viven los TEST 2934/4905, *rust-threads* con T-015/T-028/T-017/T-018,
  y *languages* con T-014b, la orden `tcp` y `/proc/abi`) en verde.
- La primera CI (`c147a23`) falló 26 por las dos clases de arriba (longitudes y fusionados);
  quedó diagnosticada por clases y corregida antes de la certificación.
- En la CI, con la suite completa: **CERTIFICA** en la run
  [51157565126](https://github.com/omarPVP123131/Portix-OS/actions/runs/51157565126)
  (`fa0bde6`): **TOTAL: 3305 | PASSED: 3305 | FAILED: 0** (esperadas: 3305), los 14 jobs en
  verde, incluida la Certificación de la unión de los trozos y la publicación de la release.
  Dos CI intermedias (`1ad9a31` y `5a9a01a`) fallaron por consumidores del propio renombre
  (longitudes de literales, el banner `[HH]` completo, el COW que lee el TEST 4904 y
  `results.json`); corregidos y documentados arriba.


## 5. Rondas de la CI que costó

- **`1ad9a31`** (fallo: ISO/ecosystem/languages): consumidores del propio renombre que
  quedaron fuera de la pasada — las longitudes de los literales del TEST 2934 y del 4905,
  el banner `[HH]` completo (`phys=`/`translated=`), los contadores COW que el TEST 4904
  lee desde Ring 3 y el `started=` del E3c.
- **`5a9a01a`** (fallo: ISO/ecosystem/languages/base): lo anterior corregido, pero la
  Certificación no encontró los artefactos (`chunks/*/results.json` vacío): la cierre de la
  suite aún escribía `build/resultados.json`. Corregido a `build/results.json` en `fa0bde6`.
- **`3444c3c`** (fallo solo en Certificación, «faltan trozos»): confirmó el diagnóstico —
  los 11 jobs de la suite ya estaban en verde con los rótulos en inglés.
- **`fa0bde6`** (éxito): CERTIFICA, 3305/3305/0.
- Nota: un push mientras corre la suite cancela la run («Un push nuevo cancela la
  anterior», `build.yml:16`); ocurrió dos veces y costó una run extra.
