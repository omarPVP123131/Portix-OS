# T-285 · Los flujos de la CI en inglés

RFC-0026 §1 y §4. En la parte 3b de T-271 salió que `scripts/code_order.py` no miraba los flujos de
`.github/workflows/`, así que sus nombres en español no estaban en la deuda y nada impedía añadir otros.
Ahora el comprobador los mira, y los nombres pasan al inglés. Los nombres de los trabajos y de las
comprobaciones que ve el usuario no cambian.

## Comprobador

`code_order.py` añade la zona `.github/workflows/` y la extensión `.yml`. Del flujo solo cuenta lo que define
el propio flujo. Para eso usa `workflow_names`, que lee la sangría y no necesita PyYAML.

**Cuenta:**
- los ids de los trabajos y de los pasos (`id:`);
- las claves de `env:`, `matrix:`, `outputs:` e `inputs:`;
- los nombres de las expresiones `${{ steps.X.outputs.Y }}`, `matrix.X`, `needs.X`, `env.X` e
  `inputs.X`;
- las salidas que escribe un paso (`echo "nombre=…" >> "$GITHUB_OUTPUT"`);
- el shell de los `run:`, con las mismas reglas que los `.sh`;
- el Python de los heredocs de `python3`.

**No cuenta** las claves de GitHub (`runs-on`, `steps`, `strategy`…), los `name:` (los textos que se ven
en GitHub), las cadenas ni los comentarios.

Al probarlo apareció un hueco en `shell_names`, que también afecta a los `.sh`: no veía las asignaciones
con sangría ni las de detrás de `then`, `do`, `else`, `(` o `{`. Por eso `CANDIDATO`, `EXISTE` y los
demás nombres de dentro de un `if` pasaban sin que nada los viera. Arreglado, el único nombre nuevo
fuera de los flujos es `leido`, en `scripts/guest_tests/test_t015.sh`.

Hay dos pruebas nuevas en `test_code_order.py`: las asignaciones con sangría y los nombres de un flujo.

## Nombres

En total, 24 nombres: 17 de `build.yml`, 1 de `gui-probe.yml`, 5 de `platforms.yml` y 1 de
`test_t015.sh`.

| Dónde | Antes | Después |
|---|---|---|
| `build.yml`, ids de los trabajos | `repositorio`, `imagenes`, `rapida`, `sin-base`, `certificacion` | `repo-checks`, `images`, `quick`, `no-base`, `certification` |
| `build.yml`, matriz y paso | `trozo`, `id: paquete` | `chunk`, `id: package` |
| `build.yml`, entorno | `COMPLETA`, `MENSAJE_HEAD` | `FULL_SUITE`, `HEAD_MESSAGE` |
| `build.yml`, shell | `ETIQUETA`, `CODIGO`, `VERSION_CODIGO`, `CANDIDATO`, `EXISTE`, `AHORA`, `ACCION`, `RETIRADOS` | `TAG`, `CODE_VERSION`, `CODE_VERSION`, `CANDIDATE`, `EXISTING`, `NOW`, `ACTION`, `RETIRED` |
| `gui-probe.yml`, id del trabajo | `sonda` | `gui` |
| `platforms.yml`, matriz y shell | `seccion`, `entorno`, `SECCION`, `ENTORNO`, `cola` | `section`, `environment`, `SECTION`, `ENVIRONMENT`, `tail_lines` |
| `test_t015.sh` | `leido` | `got` |

**Otros cambios que acompañan:**
- Los ficheros temporales de `platforms.yml` pasan a `script.sh` y `output.log`.
- `toolchain.py` lee `HEAD_MESSAGE`.
- `check_prerequisites.py` lee la matriz con `section`/`environment`, y su `--script` muestra `SECTION`.
- Se actualizan las pruebas que leen los flujos: `test_toolchain.py`, `test_publish_alpha.py` y
  `test_check_prerequisites.py`.
- Se actualizan dos documentos que citan un trabajo por su id: RFC-0024 (`certification`) y
  `LINEA_BASE.md` (`images`).

**Lo que no cambia:**
- los `name:` de los trabajos y de los pasos, que son los nombres de las comprobaciones en GitHub
  («Comprobaciones del repositorio», «Suite completa — base»…);
- los valores de la matriz y las etiquetas que reciben los guiones (`"rapida ${{ matrix.chunk }}"`);
- los grupos de concurrencia, los nombres de los artefactos y las claves de caché (`imagenes-…`,
  `sonda-gui-…`), que son cadenas;
- las marcas de los mensajes de commit (`[suite completa]`, `[sonda gui]`);
- la traza `[T015-FIFO] … leido=…`.

## Prueba

- Los tres flujos se leen bien con PyYAML.
- `git diff --word-diff` cambia solo las parejas de la tabla.
- `code_order.py` pasa con 0 nombres en la deuda, ya con los flujos dentro.
- Pasan `check_prerequisites.py --check` (6 secciones en 7 entornos), las pruebas del anfitrión y
  `check_repo.py`.
- La CI es la prueba de verdad. Si un id, una salida o una variable quedara mal, el flujo fallaría o se
  saltaría pasos. El commit lleva `[suite completa]`, así que su run recorre el camino entero:
  comprobaciones, imágenes, suite rápida, ISO, imagen sin base, los 6 trozos, certificación y
  publicación.
- **Suite completa en la CI:** **3305/3305/0**, run 50939394230, `8881472`, con todos los jobs al primer intento; Plataformas, 7 de 7. Los trabajos se ven con
  los mismos nombres. Con esto, T-285 queda hecho.
