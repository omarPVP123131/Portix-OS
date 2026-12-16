# RFC-0003 · Orden de trabajo: etapas A–F y «estabilizar» como condición

- **Estado:** Aprobada (2026-11-28: orden A → F; producto después de B; SemVer con significado fijo y freno automático)
- **Etapa:** continua
- **Depende de:** RFC-0002
- **Tickets:** T-142, T-232 (orden: T-232, T-226, T-219 … T-225, T-188, T-217, T-166, T-105, T-235 … T-239)
- **Sustituye / absorbe:** el orden de versiones de `ROADMAP.md` (2.2.0 … 2.6.0) para lo que toque al núcleo
- **Creada:** 2026-11-28 (commit `a5db771`) · **Última revisión:** 2026-11-28

## Resumen

Se trabaja por etapas A → F y cada una cierra estabilizada; el producto espera a que cierre B. Las versiones siguen SemVer con un significado fijo (la menor sube al cerrar una etapa) y un freno automático.

## Problema

El usuario propuso: plan → estabilidad → optimización → reforzar el núcleo →
estabilizar más. El ROADMAP actual ordena por versiones de producto (limpieza, dos ABI,
perfiles, armonía, escritorios de Linux), y el trabajo de rendimiento de la 2.2.0 se
adelantó sin RFC.

## Propuesta

Estabilizar **no es una fase sino la condición de cierre de cada fase**: suite completa
certificada, fuzzer sin paradas (desde que exista, T-065) y línea base sin retrocesos.

| Etapa | Contenido | RFC |
|---|---|---|
| **0. Plan** | plan maestro, RFC, tickets, auditoría y orden de la documentación | 0001, 0011 |
| **A. Cerrar agujeros** | llamadas nativas privilegiadas, ABI por proceso, `getrandom`/`AT_RANDOM` seguros | 0004, 0005, 0007 (parte) |
| **B. Estabilidad: sin paradas** | copias de usuario recuperables, punteros con tipo, sin pánicos alcanzables, fuzzer | 0006 |
| **C. Protecciones** | SMEP/SMAP/UMIP, W^X, guardas, ASLR; línea base rehecha | 0007 |
| **D. Optimización por diseño** | descriptor → fichero abierto → inodo, cerrojo por VMA, épocas; fin del BKL por diseño | 0008 |
| **E. Lo propio** | ABI nativa nueva y aislamiento de programas Linux | 0009, 0010 |
| **F. Estabilizar a fondo** | convivencia de las dos ABI, LTP, fuzzer de horas, hardware real | 0012, 0019, 0022 |

Las líneas de producto ya aprobadas (limpieza 2.2.0, escritorio único, DOOM, perfiles,
escritorios de Linux) siguen, pero **no tocan el núcleo** de forma que contradiga la etapa
en curso. Si lo necesitan, esperan o se pregunta.

## Preguntas para el usuario

1. ¿Aceptas el orden A → F, o prefieres tu orden literal (estabilidad antes que seguridad)?
2. ¿Qué pasa con lo de producto mientras tanto (DOOM, escritorio único, limpieza 2.2.0)?
   a) se congela hasta terminar B; b) avanza en paralelo; c) solo la limpieza 2.2.0.
3. ¿Cómo encajan las versiones? Propuesta: la **2.2.0** se cierra con las etapas 0 y A (más lo ya
   hecho), la **2.3.0** con B, y así sucesivamente; el ROADMAP se reescribe desde aquí.
4. **Decidida (2026-11-28).** Repetir el tag de una versión publicada: solo para reconstruir las
   imágenes del **mismo código** que el tag publicado (fallo de empaquetado o de la CI). Un cambio
   en lo que lleva la imagen es un parche nuevo.

## Versiones (pregunta 3, aprobada)

**El problema (evidencia, `CHANGELOG.md`):** de v0.7.5 a v1.0.0 pasaron 6 días (20 → 26-09), y v2.0.0
y v2.1.0 salieron el mismo día (28-11). Los números subían por hito de trabajo, no por lo que
cambiaba para quien usa el sistema.

**SemVer con un significado fijo para cada número:**

| Número | Sube cuando… | No sube por… |
|---|---|---|
| **Mayor** (3.0.0) | se **rompe** algo de lo que un programa nativo depende: la ABI nativa o el formato en disco. La ABI de Linux no se rompe nunca. Previsible: cuando la ABI nativa nueva (RFC-0009) sustituya a la actual. | un hito, un escritorio nuevo, una etapa |
| **Menor** (2.3.0) | se **cierra una etapa** con su estabilización certificada (suite completa, fuzzer, línea base), o se entrega una línea de producto completa después de B | tickets sueltos, trabajo a medias |
| **Parche** (2.2.1) | solo arreglos sobre una versión publicada, sin funciones nuevas | — |
| **Candidata** (2.3.0-rc.1) | el trabajo de la etapa está hecho y falta certificar | cada commit |
| **Preversión** (2.3.0-alpha.N) | un ticket de la etapa cierra con la suite completa en verde (T-232) | commits sin certificar |

**Mapa:** 2.2.0 = etapas 0 y A + lo ya hecho en la 2.2.0 · 2.3.0 = B · 2.4.0 = C · 2.5.0 = D ·
E = 3.0.0 si retira la ABI nativa actual (si convive, 2.6.0) · F = la menor siguiente.

**Freno automático:** `scripts/subir_version.py` se niega a subir la menor si la etapa tiene
tickets sin «Hecho» en `TICKETS.md`, y a subir la mayor si no hay una RFC aprobada que rompa la ABI.
Las versiones ya publicadas no se renumeran.

**Preversiones (T-232):** el freno se aplica a la versión final y se mide desde la última publicada.
Las preversiones de la versión en desarrollo solo se comprueban por forma: hacia delante (alpha <
rc < final) y sin saltarse la `.0` de la menor. `subir_version.py --alpha` calcula la siguiente
(`2.1.1` → `2.2.0-alpha.1` → `2.2.0-alpha.2`…). Cada una tiene su sección en `CHANGELOG.md`, y su tag
publica una pre-release que GitHub no marca como la última.

## Publicación (aprobada antes del plan, T-140)

Reglas que ya se aplicaban antes del plan y no lo contradicen; estaban sueltas en `docs/VERSIONADO.md`,
que ahora solo describe cómo se hace:

1. **La versión vive en un sitio por lado:** `kernel/src/version.rs` (la referencia) y
   `userland/crates/portix-rt/src/version.rs`. Solo la cambia `scripts/subir_version.py`, que aplica el
   freno; `--comprobar` falla en la CI y en `check_repo.py` si queda un sello viejo.
2. **Una release es un tag `vX.Y.Z` igual a `version.rs`.** La CI construye las imágenes, las arranca
   en QEMU (`scripts/ci_arranque.py`, BIOS y UEFI), pasa la suite completa y solo con la certificación
   en verde las publica, con `SHA256SUMS` y atestación de procedencia (Sigstore).
3. **Las imágenes no van al repositorio** (`*.img`, `*.iso`, `*.vdi`, `*.vmdk` en `.gitignore`): se
   publican como ficheros de la release.
4. **Las notas de cada release** dicen el estado de la certificación, los defectos abiertos conocidos y
   dónde está la evidencia.

Lo que contradecía al plan no se aplica: la «línea 2.x» de `VERSIONADO.md` (`v2.x.0` para hitos del
roadmap gráfico) la sustituye la pregunta 3; repetir el tag lo decide la pregunta 4 (solo con el mismo código).

## Decisiones

- **2026-11-28 · Pregunta 1 → orden A → F** con estabilización como condición de cierre de cada etapa.
- **2026-11-28 · Pregunta 2 → producto después de B.** El escritorio único, DOOM, perfiles y escritorios
  de Linux (RFC-0015…0018) esperan hasta cerrar la etapa B; después avanzan en paralelo con C–F.
  La limpieza de la 2.2.0 (RFC-0014) no es producto: sigue en las etapas 0 y B.
- **2026-11-28 · Pregunta 3 → SemVer con significado fijo y freno automático** (la propuesta de abajo, tal cual). La aplica T-142; `docs/VERSIONADO.md` pasa a describirla y enlaza aquí (T-140).
- **2026-11-28 · Prioridad dentro de la etapa 0:** lo rápido y lo que solo pedía decisión va primero;
  después se adelanta el agujero de seguridad (T-056/T-057, etapa A, P0) y luego la limpieza larga
  de la etapa 0 (T-103…T-106, T-108, T-109). El resto de la etapa A espera al cierre de la etapa 0.
- **2026-11-28 · Regla de T-140 aplicada a `VERSIONADO.md`:** cuatro reglas de publicación quedan
  aprobadas antes del plan (sección «Publicación»); la «línea 2.x» se retira porque la sustituye la
  pregunta 3; repetir el tag pasa a pregunta abierta (4) y no se usa mientras tanto.

- **2026-11-28 · Pregunta 4 → repetir el tag solo con el mismo código** (decisión del usuario, la
  recomendada). El tag se puede volver a lanzar para reconstruir las imágenes del commit publicado si
  falló el empaquetado o la CI; nunca apunta a otro commit. Cualquier arreglo, por pequeño que sea,
  es un parche (2.1.2). `docs/VERSIONADO.md` lo describe.

- **2026-11-28 · Primero las preocupaciones, después escritorio y DOOM** (decisión del usuario,
  modifica la pregunta 2). Se cierra primero lo que preocupaba del estado del proyecto: la etapa 0
  (T-217, T-166), el nightly fijado (T-219), la línea base que nunca termina en la CI (T-220), las
  pruebas que fallan por tiempo (T-221), el código que no corre en la CI (T-222), `bind` de
  AF_UNIX (T-223), `// SAFETY:` en `syscall/` y `mem/` (T-224) y el fuzzer que mide (T-225).
  Después, el escritorio y DOOM (RFC-0015, RFC-0016) se adelantan al resto de las etapas A–F: ya
  no esperan a cerrar B. Los escritorios de Linux (RFC-0018) siguen después de pulir `portix-wm`.

- **2026-11-28 · Preversiones por ticket certificado** (decisión del usuario, completa la pregunta 3).
  La menor sigue subiendo solo al cerrar una etapa, pero el trabajo intermedio ya no se queda sin
  número: cada ticket que cierra con la suite completa en verde sube `X.Y.Z-alpha.N` en su propio
  commit (la suite certifica esas cadenas), y el tag `vX.Y.Z-alpha.N` publica una pre-release con las imágenes para probarla. Al
  terminar el trabajo sale `-rc.N`, y con la etapa certificada, la versión final. El freno de
  `subir_version.py` se aplica a la versión final, no a las preversiones (T-232).
- **2026-11-28 · Ajuste de los que chocan** (decisión del usuario). T-188 (`bind` de TCP/UDP) va en
  el mismo cambio que T-223 (`bind` de AF_UNIX); T-182 (decoraciones de GTK4) y T-183 (locale UTF-8)
  pasan al pulido del escritorio, y T-184 (`/dev/dsp`) va con DOOM y el volumen. T-226 (DOOM con
  `chocolate-doom` de Debian) se adelanta a petición del usuario, instalado dentro con `pkg deb-add`.
  Orden: T-232, T-226 y después el resto de la etapa 0.

## Criterio de aceptación

`ROADMAP.md` reescrito con este orden y cada ticket del plan con su etapa.

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| `d2170db` | plan: decisiones del usuario 2026-11-28 (RFC-0002 hibrido, RFC-0003/0004/0005 aprobadas; T-056..T-058 listo… |
| `a8ed8d5` | plan: decisiones 2026-11-28 (2): promesa, VM nivel 2, CSPRNG en A, documentación a RFC auditables, SemVer c… |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |
| `30ab9e3` | decisiones del 2026-11-28 (4) |
| `bfb57fd` | T-140: reglas de publicación de `VERSIONADO.md` (aprobadas antes del plan) y pregunta 4 sobre repetir el tag |
| `7677fc3` | preversiones (T-232): cada ticket certificado sube `2.2.0-alpha.N` y su tag publica una pre-release con la ISO; la primera, 2.2.0-alpha.1, certificada 3175/3175/0 en la run 49613717379 |
| `4da3542` | nightly fijado (T-219) en la 2.2.0-alpha.3: certificado 3175/3175/0 en la run 49675492342 |
| `fb4d057` | la línea base termina en la CI (T-220) en la 2.2.0-alpha.4: certificado 3175/3175/0 en la run 49685382526 |
| `c50204f` | TEST 2772 en su propio fichero (T-233) en la 2.2.0-alpha.5: certificado 3175/3175/0 en la run 49691443018 |
| `6087bcf` | las pruebas que fallaban por tiempo (T-221) en la 2.2.0-alpha.6: certificado 3175/3175/0 en la run 49704154475 |
| `292427a` | bind como Linux (T-223 y T-188) en la 2.2.0-alpha.7: certificado 3178/3178/0 en la run 49712933815 |
| `8d71845` | lo que no corre en la CI, fuera (T-222) en la 2.2.0-alpha.8: certificado 3178/3178/0 en la run 49720848833 |
| `ece7ace` | las reglas de C medidas (T-217) y la FAT de UEFI de la ISO sin los 16 MB de ceros (T-235) en la 2.2.0-alpha.9: certificado 3178/3178/0 en la run 49727256002 |
| `e74b754` | DOOM (T-226) en la 2.2.0-alpha.2: la sonda pasa (run 49651514872, 91 fps) y la suite certifica 3175/3175/0 en la run 49655567467 |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
