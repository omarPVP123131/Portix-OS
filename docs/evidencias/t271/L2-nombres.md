# T-271 · Parte 2: los nombres de los ficheros de `scripts/` en inglés

RFC-0026 §1 y §4, T-280. Segunda de las tres partes de T-271 (zona: `scripts/`, sin
`headless_runner.py`, que es T-272). Esta parte cambia los **nombres de fichero**: 173 ficheros y
directorios de `scripts/` y tres de `.github/` pasan al inglés del glosario, y todo lo que los cita
(importaciones, la CI, los guiones, los documentos vigentes) usa el nombre nuevo. No cambia lo que hace
ningún fichero. La parte 3 pasa al inglés los identificadores de dentro.

## Antes

- `scripts/file_name_debt.txt` tenía 192 ficheros, 190 de ellos en `scripts/`.
- Las órdenes documentadas usaban nombres en español: `python3 scripts/tablero.py --comprobar`,
  `scripts/verificar_estado.py`, `scripts/agregar_trozos.py`, `scripts/entorno.sh`…
- 70 de los nombres congelados en la deuda de identificadores eran nombres de módulo
  (`verificar_estado`, `rutas_imagenes`, `sonda_doom`…): se usan en las importaciones.

## Cambio

### Qué se renombra y qué no

- **Se renombran** todos los ficheros del anfitrión: herramientas, comprobaciones, sondas que lanza el
  anfitrión, pruebas `test_*.py`, guiones de la CI, los datos que leen (`deuda_*.txt`,
  `codigo_vivo_excepciones.txt`, `auditoria/`, `referencia/`, los `.gdb` de `t032_hgdb/`), la acción
  `.github/actions/preparar` y los workflows `plataformas.yml` y `sonda-gui.yml`.
- **No se renombran aquí** los ficheros del invitado: `scripts/sondas/` (16 ficheros),
  `scripts/prueba_t*.sh` (10), `scripts/pcc_prueba*.c` (3) y `scripts/prueba_tcc.c`. Su nombre va
  dentro de la imagen (`/usr/src/prueba_t1.sh`), en las órdenes que teclea la suite o en etiquetas de
  comprobaciones («T-015: t015_sueno.rs compilado…»). Cambiarlos es cambiar órdenes del usuario y
  etiquetas, que es lo que hace T-282; su criterio los incluye desde esta parte.
- **Sin carpetas nuevas.** Los ficheros siguen en `scripts/`; los prefijos (`check_`, `checks_`,
  `probe_`, `ci_`, `test_`) los agrupan por área. Así `python3 scripts/X.py`, la CI y
  `unittest discover -s scripts -p 'test_*.py'` siguen igual. Repartirlos en carpetas obligaría a tocar
  otra vez cada importación y cada orden documentada sin ganar nada que se pueda medir.
- **Las opciones de los guiones no cambian** (`--comprobar`, `--actualizar-deuda`…): el glosario las
  trata como interfaz, como los textos.

### Cómo

`notas/t271/l2/renombrar.py` (fuera del repo), en una sola pasada:

1. `git mv` de cada fichero o directorio de la tabla.
2. Sustituye en todos los ficheros del repo:
   - el nombre de fichero (`verificar_estado.py` → `check_state.py`);
   - el nombre de módulo con `_` (importaciones, `scripts.test_x`);
   - las rutas de los directorios y datos.

   No toca:
   - `docs/evidencias/` ni `docs/historico/`, que son históricos;
   - los ficheros del invitado;
   - el léxico ni las dos deudas, que regenera `code_order.py --actualizar-deuda`;
   - el `CHANGELOG.md` (sus entradas cuentan lo que pasó con los nombres de entonces; ninguna cita
     `fichero:línea` ni enlace apuntaba a un fichero renombrado).

   Hay una excepción en `docs/evidencias/`: `ecosistema-gui-linux/LEEME.md`, que
   `test_probe_gui_ci.py` exige que cite el workflow de la sonda.

Los nombres de una sola palabra (`tablero`, `forensia`, `entorno`) solo se cambian como nombre de
fichero, porque también son palabras del texto. Ninguno se importa como módulo.

Cada nombre nuevo se comprobó antes de mover nada:

- ningún fichero nuevo pisa uno que exista;
- ningún fichero que cita el nombre viejo usa ya el nuevo para otra cosa.

Ninguna etiqueta de comprobación ni traza cambia. En `headless_runner.py` solo cambian las importaciones,
seis comentarios y dos textos de ayuda que citan `agregar_trozos.py`.

### Lo que cambia fuera de `scripts/`

- **CI.** Los `run:`, las claves de caché y `uses: ./.github/actions/setup`. Las claves de caché que
  dependen de `hashFiles('scripts/paquetes_base.py')` y de las sondas cambian de valor, así que la primera
  run tras esta parte descarga los paquetes otra vez.
- **Documentos vigentes.** `readme.md`, `CONTRIBUTING.md`, `QUICKSTART.md`, `PREREQUISITES.md`,
  `docs/*.md`, `docs/plan/**` y `legacy/README.md`: 49 ficheros.
- **Comentarios del núcleo, del cargador UEFI y de userland.** Hay 14 ficheros de Rust o C, más
  `docs/ABI_SYSCALLS.md`, que citan un guion por su nombre (por ejemplo, «lo pone
  `scripts/bump_version.py`»). `generate_linux_names.py` y `generate_abi_doc.py` escriben esas cabeceras
  con el nombre nuevo, y lo generado sigue al día.

## Prueba

- **Comprobadores con los nombres nuevos**, todos en verde:
  - `plan_board.py --comprobar` (240 tickets, 26 RFC);
  - `check_state.py`, `check_changelog.py`, `check_semantics.py`, `check_links.py` (56 documentos);
  - `check_rules.py` (deuda de seguridad 649), `live_code.py`, `check_no_substrate.py` (574);
  - `code_order.py`.
- **Pruebas del anfitrión**: las 913 de antes de esta parte, todas en verde. Solo cambian los nombres de
  los ficheros de prueba. Se saltan las que necesitan registros que no están en esta máquina: 5, y 6
  después de un reinicio del sandbox que borró `build/headless_serial.log`.
- **Imágenes.** Se construyó con el árbol de `075c93f` (parte 1) y con el de esta parte, en el mismo
  entorno. Para separar las causas, se construyó también una vez sin los cambios de comentarios en
  `kernel/`, `boot/` y `userland/`.

  | Fichero | Parte 1 | Parte 2 |
  |---|---|---|
  | `kernel.bin` (lo que arranca) | `b8c36b169cded8a8a4169ce1845badfea53d9cdddcd1c11baa57062fa5a5f261` | el mismo |
  | `kernel.elf` | `eef0f381b2092bf85511d9bd4dc5920e2e62352e4195bf26e8621459b6b2d900` | `7c998d63017983cff5cf343905175312971d90a32e573d2a297625c224f3f457` |
  | `portix.img` | `6e8eb46dbbec4cdd90dc268f93591307eca81ea4c2e6e2a58651062a56225cb2` | `fb8f9a8b728a51f7a1a12b9ad784a728bf26b4e784029fa4d39067e1f6f9cb87` |

  Dos construcciones seguidas de cada árbol dan los mismos hashes. Lo que cambia, y por qué:

  - **`kernel.elf`**: solo la información de depuración. Las tablas de líneas DWARF guardan una suma de
    cada fichero fuente, y aquí cambian comentarios. `kernel.bin`, que es el ELF sin símbolos y es lo
    que arranca, sale idéntico. Sin los cambios de comentarios, el ELF también sale idéntico (`eef0f381…`).
  - **`portix.img`**:
    - 2 sectores de la partición de datos: la primera línea de `/etc/bash.bashrc` y de `/etc/profile`.
      Es un comentario que dice qué guion los genera; pasa de `scripts/paquetes_base.py` a
      `scripts/base_packages.py`.
    - 2 sectores de la partición EFI, y su copia en `/usr/lib/portix/arranque.img`: en
      `EFI/BOOT/BOOTX64.EFI` solo cambian los dos bytes de la marca de tiempo del PE (en la cabecera y en
      el directorio de depuración). El enlazador la calcula con un hash de lo que enlaza, y en
      `boot/efi/src/main.rs` cambia un comentario. El código del cargador es el mismo.

    Ningún otro sector cambia.
  - La ISO, el VDI y el VMDK no sirven para comparar (parte 1).

  En la evidencia de la parte 1, `portix.img` daba `9073803d…` en el entorno de entonces. Hoy el mismo
  árbol de `075c93f` da `6e8eb46d…` dos veces seguidas; la comparación de arriba usa ese valor.
- **Registro de la construcción**: el mismo línea a línea, salvo los tiempos, los temporales y los
  crates que cargo recompila.
- **Restos**: ninguna referencia a un nombre viejo fuera de lo histórico. Quedan dos casos, a propósito:
  - `docs/COMPILACION_GUI_LINUX.md:108-116` cuenta cómo se hizo una medida con los nombres de entonces.
  - Las pruebas de `code_order.py` usan nombres en español como ejemplo de lo que debe fallar.
- `check_repo.py` en verde.
- Suite completa en la CI: **3305/3305/0**, run 50863370789, `35c980e`, con todos los jobs al primer intento.

## Resultado

- **Deuda de nombres de fichero**: de 192 a 29.
  - Quedan los 27 ficheros del invitado de `scripts/` y los programas `userland/bin/paralelo` y
    `userland/bin/recuperacion`.
  - Los 29 son órdenes o ficheros que ve el usuario de Portix, y los cambia T-282.
- **Deuda de nombres**: de 4 984 entradas a 3 653, y de 2 721 nombres distintos a 2 651. Salen los nombres
  de módulo (`verificar_estado`, `sonda_doom`…), que eran identificadores porque se importan.
- **Deuda de tamaño**: igual (solo `headless_runner.py`, T-272).
- **Las órdenes documentadas funcionan con el nombre nuevo**:
  - `python3 scripts/plan_board.py --comprobar`;
  - `python3 scripts/check_repo.py`;
  - `scripts/environment.sh`;
  - `python3 scripts/merge_chunks.py`.

  Los documentos vigentes ya las citan así. Las entradas antiguas del CHANGELOG y las evidencias de
  tickets cerrados conservan los nombres de entonces.
- La parte 3 pasa al inglés los identificadores de dentro de `scripts/`.

## Tabla de nombres

173 ficheros y directorios. Las pruebas `test_*` siguen el nombre del fichero que prueban.

### Herramientas, CI y datos (49)

| Antes | Ahora |
|---|---|
| `.github/actions/preparar/` | `.github/actions/setup/` |
| `.github/workflows/plataformas.yml` | `.github/workflows/platforms.yml` |
| `.github/workflows/sonda-gui.yml` | `.github/workflows/gui-probe.yml` |
| `scripts/abi_inventario.py` | `scripts/abi_inventory.py` |
| `scripts/agregar_trozos.py` | `scripts/merge_chunks.py` |
| `scripts/analizar_t032_reintentos.py` | `scripts/analyze_t032_retries.py` |
| `scripts/analizar_t032_srst.py` | `scripts/analyze_t032_srst.py` |
| `scripts/analizar_t032_traza.py` | `scripts/analyze_t032_trace.py` |
| `scripts/auditar_evidencia_b203.py` | `scripts/audit_evidence_b203.py` |
| `scripts/auditoria/` | `scripts/audit/` |
| `scripts/auditoria_pruebas.py` | `scripts/audit_tests.py` |
| `scripts/c_del_repo.py` | `scripts/repo_c.py` |
| `scripts/captura_png.py` | `scripts/capture_png.py` |
| `scripts/ci_arranque.py` | `scripts/ci_boot.py` |
| `scripts/ci_cache_fuentes.py` | `scripts/ci_source_cache.py` |
| `scripts/ci_fases_build.py` | `scripts/ci_build_phases.py` |
| `scripts/ci_sonda_doom.sh` | `scripts/ci_doom_probe.sh` |
| `scripts/ci_sonda_gui.sh` | `scripts/ci_gui_probe.sh` |
| `scripts/ci_sonda_sin_base.sh` | `scripts/ci_no_base_probe.sh` |
| `scripts/ci_suite_serie.sh` | `scripts/ci_serial_suite.sh` |
| `scripts/ci_tiempos.sh` | `scripts/ci_timings.sh` |
| `scripts/codigo_vivo.py` | `scripts/live_code.py` |
| `scripts/codigo_vivo_excepciones.txt` | `scripts/live_code_exceptions.txt` |
| `scripts/comparar_sin_base.py` | `scripts/compare_no_base.py` |
| `scripts/crear_t032_imagen_prueba.py` | `scripts/create_t032_test_image.py` |
| `scripts/deuda_nombres.txt` | `scripts/names_debt.txt` |
| `scripts/deuda_safety.txt` | `scripts/safety_debt.txt` |
| `scripts/deuda_tamano.txt` | `scripts/size_debt.txt` |
| `scripts/empaquetar_release.py` | `scripts/package_release.py` |
| `scripts/entorno.sh` | `scripts/environment.sh` |
| `scripts/evidencia_testing.py` | `scripts/testing_evidence.py` |
| `scripts/forensia.py` | `scripts/forensics.py` |
| `scripts/generar_abi_doc.py` | `scripts/generate_abi_doc.py` |
| `scripts/generar_nombres_linux.py` | `scripts/generate_linux_names.py` |
| `scripts/linea_base.py` | `scripts/baseline.py` |
| `scripts/paquetes_base.py` | `scripts/base_packages.py` |
| `scripts/perfil_kvm.py` | `scripts/kvm_profile.py` |
| `scripts/preparar_t006_weston.sh` | `scripts/prepare_t006_weston.sh` |
| `scripts/probar_prerequisitos.py` | `scripts/check_prerequisites.py` |
| `scripts/prueba_red.py` | `scripts/network_test.py` |
| `scripts/qmp_seguro.py` | `scripts/safe_qmp.py` |
| `scripts/referencia/` | `scripts/reference/` |
| `scripts/reglas_c.py` | `scripts/c_rules.py` |
| `scripts/rust_anfitrion.py` | `scripts/host_rust.py` |
| `scripts/rutas_imagenes.py` | `scripts/image_paths.py` |
| `scripts/subir_version.py` | `scripts/bump_version.py` |
| `scripts/t032_hgdb/inyeccion.gdb` | `scripts/t032_hgdb/injection.gdb` |
| `scripts/t032_hgdb/inyeccion_firma_atapi.gdb` | `scripts/t032_hgdb/injection_atapi_signature.gdb` |
| `scripts/tablero.py` | `scripts/plan_board.py` |

### Comprobaciones (`verificar_*`, `verificaciones_*`) (14)

| Antes | Ahora |
|---|---|
| `scripts/verificaciones_b203.py` | `scripts/checks_b203.py` |
| `scripts/verificaciones_java_b203.py` | `scripts/checks_java_b203.py` |
| `scripts/verificaciones_t029.py` | `scripts/checks_t029.py` |
| `scripts/verificaciones_t033_marcos.py` | `scripts/checks_t033_frames.py` |
| `scripts/verificaciones_t033_smp.py` | `scripts/checks_t033_smp.py` |
| `scripts/verificaciones_t033_tlb.py` | `scripts/checks_t033_tlb.py` |
| `scripts/verificaciones_t034.py` | `scripts/checks_t034.py` |
| `scripts/verificaciones_t035_memoria.py` | `scripts/checks_t035_memory.py` |
| `scripts/verificar_changelog.py` | `scripts/check_changelog.py` |
| `scripts/verificar_enlaces.py` | `scripts/check_links.py` |
| `scripts/verificar_estado.py` | `scripts/check_state.py` |
| `scripts/verificar_reglas.py` | `scripts/check_rules.py` |
| `scripts/verificar_semantica.py` | `scripts/check_semantics.py` |
| `scripts/verificar_sin_sustrato.py` | `scripts/check_no_substrate.py` |

### Sondas del anfitrión (`sonda_*`) (38)

| Antes | Ahora |
|---|---|
| `scripts/sonda_ata_b203.py` | `scripts/probe_ata_b203.py` |
| `scripts/sonda_compilar_gui_linux.py` | `scripts/probe_compile_gui_linux.py` |
| `scripts/sonda_doom.py` | `scripts/probe_doom.py` |
| `scripts/sonda_ecosistema_gui_linux.py` | `scripts/probe_gui_linux_ecosystem.py` |
| `scripts/sonda_imagen_t029.py` | `scripts/probe_image_t029.py` |
| `scripts/sonda_java_reuso_b203.py` | `scripts/probe_java_reuse_b203.py` |
| `scripts/sonda_java_version_b203.py` | `scripts/probe_java_version_b203.py` |
| `scripts/sonda_marcos_b203.py` | `scripts/probe_frames_b203.py` |
| `scripts/sonda_sin_base.py` | `scripts/probe_no_base.py` |
| `scripts/sonda_smp_b203.py` | `scripts/probe_smp_b203.py` |
| `scripts/sonda_spawn_cierre.py` | `scripts/probe_spawn_close.py` |
| `scripts/sonda_t006_drm.py` | `scripts/probe_t006_drm.py` |
| `scripts/sonda_t006_kmscube_cr.py` | `scripts/probe_t006_kmscube_cr.py` |
| `scripts/sonda_t006_ppoll.py` | `scripts/probe_t006_ppoll.py` |
| `scripts/sonda_t006_ppoll_glibc.py` | `scripts/probe_t006_ppoll_glibc.py` |
| `scripts/sonda_t006_ppoll_ignarrival.py` | `scripts/probe_t006_ppoll_ignarrival.py` |
| `scripts/sonda_t006_ppoll_ignpend.py` | `scripts/probe_t006_ppoll_ignpend.py` |
| `scripts/sonda_t006_ppoll_native.py` | `scripts/probe_t006_ppoll_native.py` |
| `scripts/sonda_t006_ppoll_readonly.py` | `scripts/probe_t006_ppoll_readonly.py` |
| `scripts/sonda_t006_sigreset.py` | `scripts/probe_t006_sigreset.py` |
| `scripts/sonda_t006_sigsuspend.py` | `scripts/probe_t006_sigsuspend.py` |
| `scripts/sonda_t006_sigsuspend_glibc.py` | `scripts/probe_t006_sigsuspend_glibc.py` |
| `scripts/sonda_t006_sigsuspend_ignarrival.py` | `scripts/probe_t006_sigsuspend_ignarrival.py` |
| `scripts/sonda_t006_sigsuspend_ignpend.py` | `scripts/probe_t006_sigsuspend_ignpend.py` |
| `scripts/sonda_t006_unix.py` | `scripts/probe_t006_unix.py` |
| `scripts/sonda_t006_wayland.py` | `scripts/probe_t006_wayland.py` |
| `scripts/sonda_t021_espacio.py` | `scripts/probe_t021_namespace.py` |
| `scripts/sonda_t023_trazas.py` | `scripts/probe_t023_traces.py` |
| `scripts/sonda_t024_accept4.py` | `scripts/probe_t024_accept4.py` |
| `scripts/sonda_t031_b203.py` | `scripts/probe_t031_b203.py` |
| `scripts/sonda_t032_hgdb.py` | `scripts/probe_t032_hgdb.py` |
| `scripts/sonda_t032_inyeccion_gdb.py` | `scripts/probe_t032_gdb_injection.py` |
| `scripts/sonda_t032_topologias.py` | `scripts/probe_t032_topologies.py` |
| `scripts/sonda_t033_exec_lifecycle.py` | `scripts/probe_t033_exec_lifecycle.py` |
| `scripts/sonda_t033_exit_contract_negative.py` | `scripts/probe_t033_exit_contract_negative.py` |
| `scripts/sonda_t035_b203.py` | `scripts/probe_t035_b203.py` |
| `scripts/sonda_t035_uefi.py` | `scripts/probe_t035_uefi.py` |
| `scripts/sonda_t046_stage2.py` | `scripts/probe_t046_stage2.py` |

### Pruebas del anfitrión (`test_*`) (72)

| Antes | Ahora |
|---|---|
| `scripts/test_abi_inventario.py` | `scripts/test_abi_inventory.py` |
| `scripts/test_agregar_trozos.py` | `scripts/test_merge_chunks.py` |
| `scripts/test_analizar_t032_reintentos.py` | `scripts/test_analyze_t032_retries.py` |
| `scripts/test_analizar_t032_srst.py` | `scripts/test_analyze_t032_srst.py` |
| `scripts/test_analizar_t032_traza.py` | `scripts/test_analyze_t032_trace.py` |
| `scripts/test_auditar_evidencia_b203.py` | `scripts/test_audit_evidence_b203.py` |
| `scripts/test_c_del_repo.py` | `scripts/test_repo_c.py` |
| `scripts/test_ci_cache_fuentes.py` | `scripts/test_ci_source_cache.py` |
| `scripts/test_ci_fases_build.py` | `scripts/test_ci_build_phases.py` |
| `scripts/test_crear_t032_imagen_prueba.py` | `scripts/test_create_t032_test_image.py` |
| `scripts/test_diagnostico_t024.py` | `scripts/test_t024_diagnosis.py` |
| `scripts/test_linea_base.py` | `scripts/test_baseline.py` |
| `scripts/test_modulos_vivos.py` | `scripts/test_live_modules.py` |
| `scripts/test_perfil_kvm.py` | `scripts/test_kvm_profile.py` |
| `scripts/test_probar_prerequisitos.py` | `scripts/test_check_prerequisites.py` |
| `scripts/test_publicar_alpha.py` | `scripts/test_publish_alpha.py` |
| `scripts/test_qmp_seguro.py` | `scripts/test_safe_qmp.py` |
| `scripts/test_rutas_build_b203.py` | `scripts/test_build_paths_b203.py` |
| `scripts/test_rutas_headless_b203.py` | `scripts/test_headless_paths_b203.py` |
| `scripts/test_serie_sin_binarios.py` | `scripts/test_serial_without_binaries.py` |
| `scripts/test_sin_banners_falsos.py` | `scripts/test_no_false_banners.py` |
| `scripts/test_sonda_ata_b203.py` | `scripts/test_probe_ata_b203.py` |
| `scripts/test_sonda_doom.py` | `scripts/test_probe_doom.py` |
| `scripts/test_sonda_gui_ci.py` | `scripts/test_probe_gui_ci.py` |
| `scripts/test_sonda_imagen_t029.py` | `scripts/test_probe_image_t029.py` |
| `scripts/test_sonda_java_version_b203.py` | `scripts/test_probe_java_version_b203.py` |
| `scripts/test_sonda_marcos_b203.py` | `scripts/test_probe_frames_b203.py` |
| `scripts/test_sonda_smp_b203.py` | `scripts/test_probe_smp_b203.py` |
| `scripts/test_sonda_t006_kmscube_cr.py` | `scripts/test_probe_t006_kmscube_cr.py` |
| `scripts/test_sonda_t006_ppoll.py` | `scripts/test_probe_t006_ppoll.py` |
| `scripts/test_sonda_t006_ppoll_glibc.py` | `scripts/test_probe_t006_ppoll_glibc.py` |
| `scripts/test_sonda_t006_ppoll_ignarrival.py` | `scripts/test_probe_t006_ppoll_ignarrival.py` |
| `scripts/test_sonda_t006_ppoll_ignpend.py` | `scripts/test_probe_t006_ppoll_ignpend.py` |
| `scripts/test_sonda_t006_ppoll_native.py` | `scripts/test_probe_t006_ppoll_native.py` |
| `scripts/test_sonda_t006_ppoll_readonly.py` | `scripts/test_probe_t006_ppoll_readonly.py` |
| `scripts/test_sonda_t006_sigreset.py` | `scripts/test_probe_t006_sigreset.py` |
| `scripts/test_sonda_t006_sigsuspend.py` | `scripts/test_probe_t006_sigsuspend.py` |
| `scripts/test_sonda_t006_sigsuspend_glibc.py` | `scripts/test_probe_t006_sigsuspend_glibc.py` |
| `scripts/test_sonda_t006_sigsuspend_ignarrival.py` | `scripts/test_probe_t006_sigsuspend_ignarrival.py` |
| `scripts/test_sonda_t006_sigsuspend_ignpend.py` | `scripts/test_probe_t006_sigsuspend_ignpend.py` |
| `scripts/test_sonda_t006_unix.py` | `scripts/test_probe_t006_unix.py` |
| `scripts/test_sonda_t022.py` | `scripts/test_probe_t022.py` |
| `scripts/test_sonda_t023.py` | `scripts/test_probe_t023.py` |
| `scripts/test_sonda_t024.py` | `scripts/test_probe_t024.py` |
| `scripts/test_sonda_t032_hgdb.py` | `scripts/test_probe_t032_hgdb.py` |
| `scripts/test_sonda_t032_inyeccion_gdb.py` | `scripts/test_probe_t032_gdb_injection.py` |
| `scripts/test_sonda_t032_topologias.py` | `scripts/test_probe_t032_topologies.py` |
| `scripts/test_sonda_t035_b203.py` | `scripts/test_probe_t035_b203.py` |
| `scripts/test_sonda_t046_stage2.py` | `scripts/test_probe_t046_stage2.py` |
| `scripts/test_subir_version.py` | `scripts/test_bump_version.py` |
| `scripts/test_t048_reader_sin_bloqueo.py` | `scripts/test_t048_nonblocking_reader.py` |
| `scripts/test_t111_ventanas_host.py` | `scripts/test_t111_windows_host.py` |
| `scripts/test_t112_consola_host.py` | `scripts/test_t112_console_host.py` |
| `scripts/test_t217_reglas_c.py` | `scripts/test_t217_c_rules.py` |
| `scripts/test_t222_codigo_vivo.py` | `scripts/test_t222_live_code.py` |
| `scripts/test_t227_fuente_host.py` | `scripts/test_t227_font_host.py` |
| `scripts/test_t229_teclado_host.py` | `scripts/test_t229_keyboard_host.py` |
| `scripts/test_trazas_una_linea.py` | `scripts/test_single_line_traces.py` |
| `scripts/test_verificaciones_b203.py` | `scripts/test_checks_b203.py` |
| `scripts/test_verificaciones_java_b203.py` | `scripts/test_checks_java_b203.py` |
| `scripts/test_verificaciones_t029.py` | `scripts/test_checks_t029.py` |
| `scripts/test_verificaciones_t033_marcos.py` | `scripts/test_checks_t033_frames.py` |
| `scripts/test_verificaciones_t033_smp.py` | `scripts/test_checks_t033_smp.py` |
| `scripts/test_verificaciones_t033_tlb.py` | `scripts/test_checks_t033_tlb.py` |
| `scripts/test_verificaciones_t034.py` | `scripts/test_checks_t034.py` |
| `scripts/test_verificaciones_t035_memoria.py` | `scripts/test_checks_t035_memory.py` |
| `scripts/test_verificar_changelog.py` | `scripts/test_check_changelog.py` |
| `scripts/test_verificar_enlaces.py` | `scripts/test_check_links.py` |
| `scripts/test_verificar_estado.py` | `scripts/test_check_state.py` |
| `scripts/test_verificar_reglas.py` | `scripts/test_check_rules.py` |
| `scripts/test_verificar_semantica.py` | `scripts/test_check_semantics.py` |
| `scripts/test_verificar_sin_sustrato.py` | `scripts/test_check_no_substrate.py` |
