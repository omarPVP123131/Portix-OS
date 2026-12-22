# T-271 · Parte 3a: los identificadores de Python de `scripts/` en inglés

RFC-0026 §1 y §4. Es la primera entrega de la parte 3 de T-271, la de los nombres de dentro. Se ocupa del
código Python del anfitrión: herramientas, comprobaciones, sondas que lanza el anfitrión, `builder/`,
`headless/` y las pruebas `test_*.py`. Todos sus identificadores pasan al inglés del glosario. Lo que hace
el código no cambia.

Quedan para las entregas siguientes de la parte 3:

- **3b**, el código del invitado y los guiones: `guest_probes/`, `guest_tests/`, `ci_*.sh` y el Python
  incrustado en `build.yml`;
- **3c**, los pocos nombres del núcleo y de userland que están en la deuda.

## Antes

- `scripts/names_debt.txt` tenía 3 595 entradas en 225 ficheros, con 2 413 nombres distintos. De ellas,
  3 588 estaban en `scripts/`.
- `code_order.py` da por bueno un nombre congelado en cualquier fichero, no solo en el suyo. Por eso
  43 palabras sueltas usadas como variables (`estado`, `modo`, `tabla`, `leer`…) no aparecían en la deuda
  de los ficheros Python que las usan: estaban congeladas en otro sitio, en un `.c` o un `.rs`.

## Cambio

### Qué se renombra y qué no

- **Se renombra** todo identificador de Python, sea función, clase, método, atributo, parámetro,
  variable, constante o alias de importación. Cambian también:
  - los usos de cada nombre: llamadas, `kw=`, `getattr`/`hasattr`/`setattr`, `mock.patch.object`,
    `__all__`, `"x" in locals()` y los posicionales de `argparse`;
  - las menciones con forma de identificador (con `_` o en CamelCase) en los comentarios y en los
    docstrings, siempre que el mismo nombre no sea también texto de alguna cadena.
- **No se toca:**
  - el texto de las cadenas: trazas, nombres de comprobación, órdenes que se teclean en el invitado,
    regex sobre la salida del núcleo (`paginas_desde_fichero`, `ext2_ciclos_*`) y claves de JSON;
  - las opciones de los guiones (`--comprobar`…);
  - lo histórico.
- Los nombres siguen el glosario (`docs/GLOSARIO_CODIGO.md`). Los adjetivos van delante y «X de Y»
  pasa a «Y X». Las mayúsculas se conservan: `SONDA` → `PROBE`, `Sonda` → `Probe`, `sonda` → `probe`.
  Ejemplos:
  - `verificar_mapeos_java` → `verify_mappings_java`;
  - `copia_privada` → `private_copy`;
  - `AVISOS`/`AVISOS_C` → `WARNINGS`/`WARNINGS_C`;
  - `consultar_qmp` → `query_qmp`;
  - `crear_disco_t209` → `create_disk_t209`;
  - `ETAPAS_DE_VERSION` → `VERSION_STAGES`;
  - `ESPERADAS` → `EXPECTED`.
- El nombre de los métodos de `PortixHeadlessRunner` ya estaba en inglés (T-272). Aquí cambian los
  nombres de otros guiones que la suite usa, en todos sus sitios a la vez.

### Cómo

Con guiones fuera del repo (`notas/t271/l3/`). Primero se construye un mapa a partir de la deuda y del
glosario: 2 183 nombres, más excepciones por fichero donde dos nombres viejos acabarían en el mismo. Hay
dos pasadas, las dos sobre los tokens del fichero y no sobre el texto:

1. `renombrar.py` aplica el mapa: 14 493 sustituciones en 216 ficheros.
2. `renombrar_extra.py` aplica las 43 palabras sueltas: 955 sustituciones en 91 ficheros.

Antes de cada pasada, `choques.py` comprueba sobre el árbol sin renombrar que no haya choques: dos
nombres viejos que acaben en el mismo nombre nuevo dentro de un ámbito (con `symtable`) o dentro de una
clase y sus bases. El resultado es 0 en las dos pasadas.

### Arreglos a mano

- **Pruebas que leen el código fuente como texto:**
  - `test_baseline.py` busca `console("run chmod …`;
  - `test_probe_java_version_b203.py` busca las funciones `run_in_vm` y `run_java` por su nombre;
  - `scripts/audit/banners.json` tiene la guarda `if failures == 0:` de `t009_python.py`, y su nota cita
    la clase `RunnerLabels`.
- **Nombres que el mapa estropeaba:**
  - `prueba_falla` → `test_fails` habría convertido un auxiliar de `test_audit_evidence_b203.py` en una
    prueba. Pasa a `assert_fails`.
  - `ejecutar` → `run` pisaba `TestCase.run` en `test_probe_t006_kmscube_cr.py`, y unittest dejaba de
    correr 3 pruebas. Pasa a `run_probe`.
  - El mapa quitaba el artículo de `EL_TORITO_…`, `ElToritoImages` y `read_el_torito`. Recuperan su
    nombre, que es el de la norma El Torito, y el glosario los añade a «Identificadores permitidos».
- **Mayúsculas de la prosa.** 21 palabras en mayúsculas de comentarios y docstrings eran prosa en
  español y no nombres del código: «se escribe ANTES de», «una COPIA PRIVADA», «=== NOMBRE ===». Se
  devuelven a su texto. Solo se traducen las que el fichero usa también como nombre (`RAIZ`,
  `MIN_COLORES`, `CAPTURAS`…).
- **Menciones entre comillas invertidas** que quedaron con el nombre viejo: `VERSION_STAGES`,
  `accesses_by_op`, `capture_png`, `locate_ext2`, `EXCEPTIONS` y `WARNINGS`.
- **Nombres con cifras**, que el mapa no cubría: `leer64` → `read64`, `salida0` → `leader_exited`,
  `fin2` → `end2`.
- `test_no_false_banners.py` usa las claves internas `values` y `next`. `valores` y `efecto` siguen
  igual, porque son claves de `banners.json`.
- **Fuera de `scripts/`** cambian solo las citas de nombres renombrados:
  - `ci_doom_probe.sh` (Python incrustado);
  - un comentario de `build.yml`;
  - `docs/BOOT.md`, `CODING_STANDARDS.md`, `METODOLOGIA_DEPURACION.md`,
    `PRUEBAS_PENDIENTES_TEST_POSIX.md` y RFC-0024;
  - un comentario de `kernel/src/drivers/storage/ramdisk.rs` y otro de `test_posix`.

## Prueba

- **AST.** Se compara el AST de cada uno de los 214 ficheros Python cambiados con el de `ee4f00a`,
  aplicando los dos mapas y sin los docstrings. Solo quedan las 7 diferencias de los arreglos a mano de
  arriba.
- **pyflakes** da los mismos 71 avisos que en `ee4f00a`, salvo los nombres.
- **Pruebas del anfitrión.** Corren las 913 de `ee4f00a` (6 se saltan, como antes) y todas pasan. La
  primera ejecución corría 910: así se encontró el `run` que pisaba `TestCase.run`.
- **`check_repo.py`** pasa entero: plan, estado, changelog, semántica, enlaces, reglas, código vivo y
  `code_order.py`.
- `merge_chunks.py --coverage` da el mismo reparto: 36 secciones en 6 trozos y, en la rápida, 14
  secciones en 2 trozos.
- **Construcción.** `build.py --no-run` termina bien con el `builder/` renombrado: núcleo, cargador
  UEFI, userland, sistema base, ISO, VDI y VMDK.
- **Restos.** Con `code_order.py`, sin la excepción de los nombres congelados en otro fichero, solo
  quedan en Python `ext2_ciclos_escritura`, `ext2_ciclos_volcado` y `ext2_volcados` de
  `test_baseline.py`. Son claves de `/proc/disk_profile`, es decir, salida del núcleo.
- **Suite completa en la CI:** **3305/3305/0**, run 50928932957, `87e37d8`, con todos los jobs al primer intento.

## Resultado

- **Deuda de nombres:** baja de 3 595 entradas a 308, y de 2 413 nombres distintos a 257.
  - En Python solo quedan las 3 claves del núcleo.
  - Lo demás es del invitado: C, Rust, ensamblador y guiones de `guest_probes/` y `guest_tests/`, y
    `ci_*.sh` (3b). Son 2 nombres del núcleo y 3 de userland (3c).
- **Deuda de tamaño y de nombres de fichero:** siguen a 0.
- **Las órdenes documentadas no cambian.** Ni el nombre de los guiones ni sus opciones. En la ayuda de
  `bump_version.py`, el posicional sale como `new`.
