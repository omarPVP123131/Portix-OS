# T-284: las opciones de los guiones del anfitrión en inglés

RFC-0026 §1 (desde el 2026-12-21, petición del usuario: «Pasa las órdenes a inglés»). T-282 pasó al inglés lo que
se escribe a Portix; este ticket hace lo mismo con lo que se escribe a los guiones de `scripts/` en el
anfitrión: sus opciones, los valores que aceptan y las variables de entorno que leen. Sin alias en español: la
opción vieja deja de existir y `argparse` la rechaza.

## Antes

- 64 opciones en español en los guiones de `scripts/` (`--comprobar`, `--actualizar-deuda`, `--trozo`,
  `--rapida`, `--solo`, `--carga`, `--plazo`, `--salida`, `--simular`, `--sin-base`…), citadas en los
  workflows de `.github/`, en las llamadas entre guiones, en las pruebas del anfitrión y en la documentación.
- Valores en español: los trozos de la suite completa (`ecosistema`, `rust-hilos`, `lenguajes`), las cargas
  de `kvm_profile.py --carga` (`reposo`, `tuberia`, `escala`, `bifurcar`, `fichero`, `meta_muestras`…), los
  modos de las sondas (`inyectar`, `secundario`, `firma-atapi`, `actual`, `solo-primario`) y las subórdenes
  `guardar`/`restaurar` de `ci_source_cache.py`.
- Seis variables de entorno: `PORTIX_CONSERVAR_IMG`, `PORTIX_EXIGIR_FIRMA`, `PORTIX_EXIGIR_BASE`,
  `PORTIX_SIN_CACHE`, `PORTIX_FECHA` y `PORTIX_ESPEJO_DEBIAN`.
- El glosario decía que las opciones de los guiones «son interfaz» y no se traducían.

## Cambio

### Opciones

| Antes | Ahora |
|---|---|
| `--comprobar-push` | `--check-push` |
| `--comprobar` | `--check` |
| `--actualizar-deuda` | `--update-debt` |
| `--etiqueta` | `--label` |
| `--plazo-arranque` | `--boot-timeout` |
| `--plazo` | `--timeout` |
| `--limite` | `--limit` |
| `--evidencias` | `--evidence` |
| `--sha-binario` | `--binary-sha` |
| `--rompe` | `--breaking` |
| `--estricto` | `--strict` |
| `--timeout-instalacion` | `--install-timeout` |
| `--sin-base` | `--no-base` |
| `--simular` | `--dry-run` |
| `--salida` | `--output` |
| `--repeticiones` | `--repetitions` |
| `--producto` | `--product` |
| `--modos` | `--modes` |
| `--modo` | `--mode` |
| `--memoria` | `--memory` |
| `--hilos` | `--threads` |
| `--espera` | `--wait` |
| `--casos` | `--cases` |
| `--caso` | `--case` |
| `--vueltas` | `--rounds` |
| `--trozo` | `--chunk` |
| `--traza-ata` | `--ata-trace` |
| `--traza` | `--trace` |
| `--transporte` | `--transport` |
| `--todo` | `--all` |
| `--tablas` | `--tables` |
| `--tabla` | `--table` |
| `--solo` | `--only` |
| `--sistemas` | `--systems` |
| `--semilla` | `--seed` |
| `--ronda` | `--round` |
| `--resumen` | `--summary` |
| `--reparto` | `--coverage` |
| `--rapida` | `--quick` |
| `--raiz-mib` | `--root-mib` |
| `--permitir-faltantes` | `--allow-missing` |
| `--pausa-qemu-s` | `--qemu-pause-s` |
| `--pausa-qemu-iter` | `--qemu-pause-iter` |
| `--paquete` | `--package` |
| `--minutos` | `--minutes` |
| `--listar` | `--list` |
| `--iteraciones` | `--iterations` |
| `--inyeccion` | `--injection` |
| `--instalar` | `--install` |
| `--informe` | `--report` |
| `--guion` | `--script` |
| `--fichero` | `--file` |
| `--esperadas` | `--expected` |
| `--destino` | `--dest` |
| `--conservar` | `--keep` |
| `--congelar` | `--freeze` |
| `--completa` | `--full` |
| `--clase-primero` | `--class-first` |
| `--carga` | `--load` |
| `--avisos` | `--warnings` |
| `--arranque` | `--boot` |
| `--antes` | `--before` |
| `--accesos` | `--accesses` |
| `--perfil` | `--profile` |

Con cada opción cambia su atributo de `argparse` en el guion que la define (`args.solo` → `args.only`,
`args.trozo` → `args.chunk`), y la única prueba que lo leía de fuera (`test_checks_b203.py`).

### Valores

- Trozos: `ecosistema` → `ecosystem`, `rust-hilos` → `rust-threads`, `lenguajes` → `languages` (en
  `headless_runner.py`, la matriz del job de la suite completa y `ci_suite.sh`). `base`, `ring3` y `python-java`
  no cambian.
- Cargas de `kvm_profile.py --load`: `reposo` → `idle`, `tuberia` → `pipe`, `tuberia_sin_agrupar` →
  `pipe_unbatched`, `tuberia_cruzada` → `pipe_cross`, `tuberia_cruzada_sin_sondeo` → `pipe_cross_no_poll`,
  `escala` → `scale`, `bifurcar` → `fork`, `fichero` → `file`, y `*_muestras` → `*_samples`
  (`forkexec_samples`, `meta_samples`, `meta_stat_samples`, `meta_open_samples`, `meta_create_samples`,
  `munmap_samples`). Las trazas del invitado (`[TUBERIA`, `[ESCALA]`) no cambian: son trazas por la serie.
- Modos de las sondas: `inyectar` → `inject`, `secundario` → `secondary`, `--inyeccion red` →
  `--injection network`, `firma-atapi` → `atapi-signature`, el perfil `actual` de las sondas de T-006 →
  `current`, la topología `solo-primario` → `primary-only`.
- `ci_source_cache.py save|restore` (antes `guardar|restaurar`), también en la acción `setup` de la CI.

### Variables de entorno

`PORTIX_KEEP_IMG`, `PORTIX_REQUIRE_SIGNATURE`, `PORTIX_REQUIRE_BASE`, `PORTIX_NO_CACHE`, `PORTIX_DATE` y
`PORTIX_DEBIAN_MIRROR`, en los guiones, los workflows y la documentación.

### Documentos

- El glosario ya no exime las opciones; RFC-0026 §1 y su tabla de tickets las incluyen.
- La documentación vigente (`readme.md`, `PREREQUISITES.md`, `docs/`, las RFC) cita las opciones nuevas. Las
  entradas viejas del changelog, `docs/historico`, las evidencias de tickets cerrados y las filas de historial de
  las RFC y del plan siguen como estaban: son históricas.

### Qué no cambia

- Las claves de los JSON que escriben los guiones (`"trozo"`, `"solo"`, `"modo": "rapida"`): son datos que leen
  otras herramientas y los artefactos de runs viejas.
- Los nombres de las funciones de Python (`guardar()`, `restaurar()`…) y las constantes: son identificadores, de
  T-271 parte 3 (y `headless_runner.py`, de T-272).
- Los textos de pantalla y de ayuda, en español (RFC-0015).

## Prueba

- `check_repo.py` pasa: las 913 pruebas del anfitrión (6 saltadas, sin `build/headless_serial.log`), los
  comprobadores de documentos y del plan, `code_order`, `check_rules` y `live_code`.
- La deuda de nombres baja de 3650 a 3624 (los atributos de `argparse` renombrados); la de nombres de fichero
  sigue en 0; `headless_runner.py` sigue con 8311 líneas.
- `--help` de `headless_runner.py` ofrece `--chunk {base,ecosystem,languages,python-java,ring3,rust-threads}`,
  `--quick` y `--only`; el de `kvm_profile.py`, las cargas nuevas; `build.py --no-base`, `baseline.py`,
  `package_release.py`, `fuzz_syscalls.py`, `compare_no_base.py`, `ci_boot.py` y `plan_board.py` arrancan.
- Una búsqueda de opciones `--palabra` con alguna palabra de `scripts/spanish_words.txt` fuera de lo histórico
  solo encuentra las que no son de los guiones del anfitrión: opciones de programas del invitado citadas en
  filas viejas del plan, el texto de relleno `--opcion` de la ayuda de `build.py` y un comentario.
- La CI corre los workflows con las opciones nuevas: los seis trozos con sus nombres nuevos (`base`, `ring3`,
  `ecosystem`, `rust-threads`, `languages`, `python-java`), la caché de fuentes con `save`/`restore`, la imagen
  sin base con `--no-base`, el fuzzer con `--minutes` y la suite rápida de la ISO con `--iso --quick`. La unión
  de los trozos certifica **3305/3305/0** en la run
  [50898487275](https://github.com/omarPVP123131/Portix-OS/actions/runs/50898487275), sobre `6d99e54`: un
  commit vacío encima del cambio (`5438a78`), porque a este le faltaba la marca `[suite completa]` y su run
  solo pasó las suites rápidas y las comprobaciones.

## Resultado

Lo que se escribe a los guiones del anfitrión está en inglés y sin alias: opciones, valores y variables de
entorno. T-284 hecho.
