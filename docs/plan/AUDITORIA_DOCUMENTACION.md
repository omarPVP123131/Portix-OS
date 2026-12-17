# Auditoría de la documentación

Ticket T-050 · RFC-0001 · base `3339868` · pedida por el usuario antes de
absorber y archivar: «hay que auditar para ver por qué mucha doc es vieja o cambia».

Alcance: los 72 `.md`/`.mdx` del repo fuera de `docs/evidencias/` y del código
(56 en `docs/`, 9 en la raíz, 7 en `docs/historico/`), ~24 000 líneas.

## 1. Por qué la documentación envejece y cambia

Siete causas. Para cada una, la evidencia que se puede comprobar en el repo.

### C1. Diarios de sesión mezclados con documentación de referencia

Cada ronda de trabajo dejó su propio documento (`T006_TRABAJO`, `T027_TRABAJO`,
`DBUS_TRABAJO`, `HITO2_FASE_C_*`, `VERIFICACION_2026-11-12`, `DEFECTO-25_…`,
`DEFECTO_EXIT_…`, `HITO2_DEFECTOS_COLATERALES`, `MITAD_SUPERIOR`, `T035_DISENO_MEMORIA`).
Son fotos de un día: correctos cuando se escribieron, falsos una semana
después. Están al mismo nivel que `ARCHITECTURE.md` y varios se publican en el
sitio. Suman unas 3 500 líneas en `docs/` más `TICKETS.md` (2 239) y
`BITACORA_HISTORICA.md` (4 625).

### C2. El mismo dato copiado en muchos sitios

- El total certificado aparece en 14 documentos con «3860/3860» (el de la 2.1.1)
  y en 3 con el actual «3120/3120». `ROADMAP.md` repite **dos veces** la misma
  lista de unas 30 certificaciones con su run.
- La versión vigente («2.1.1») está escrita a mano en `readme.md`,
  `README_TECNICO_AUDITORIA.md`, `ESTADO_Y_DISTANCIA_OS_COMPLETO.md`,
  `PORTIX_SDK_GUIDE.md`, `ARM64_PORT_GUIDE.md` y `VERSIONADO.md`.
  `docs/docs.json` (el sitio público) todavía dice «Versión 2.1.0 «Chronos»».
- El estado de un trabajo vive a la vez en `TICKETS.md`, `ORDEN_RESOLUCION_TICKETS.md`,
  `PENDIENTES.md`, `ROADMAP.md`, `ESTADO_Y_DISTANCIA…` y `CHANGELOG.md`.
  Cada cambio exige tocar N sitios, y siempre se olvida alguno.

### C3. Las decisiones nuevas no se propagan

Cuando una decisión cambia la dirección, se actualizan `ROADMAP.md` y
`PENDIENTES.md`, pero no el resto:
- «Escritorio simple y real» (2.1.1) frente a `ROADMAP_WAYLAND_HYBRID_300.md`
  («300 fases de vanguardia visual»), que sigue publicado sin aviso.
- «Microkernel en Rust» (identidad de T-000) frente a la realidad monolítica
  y a la decisión «escritorio único, modelo Linux». Ningún documento dice cuál vale.
- `RUST_MIGRATION_AND_ARCHITECTURE.md`: «100 % Rust», «erradicar el código C
  heredado». En el repo hay 2 `.asm` en el núcleo, 11 ficheros C en
  `userland/libc`, 6 en `linux-gui`, 27 en `legacy/` y unos 47 en `scripts/`.
- `UI.md` dice que el escritorio vive en el núcleo y que sacarlo «es una decisión
  pendiente». Ya se decidió.

### C4. Sin cabecera de estado común

Unos llevan «Registro fechado», otros «Documento histórico», otros «Estado
final», y muchos nada (`RUST_MIGRATION…`, `ROADMAP_WAYLAND_HYBRID_300`,
`PORTIX_SDK_GUIDE`, `PLAN_GTK4`). El lector no puede saber si un texto es
vigente, histórico o una propuesta.

### C5. Texto aspiracional sin respaldo en el código

Documentos escritos como presentación, no como descripción:
«Arquitectura Modular Senior», «Vanguardia Visual», «Compositor Híbrido
Revolucionario», «4 000 fases». Es la misma familia de lo falso que la etapa 1
de la 2.2.0 retiró del sistema. Aquí sigue publicado (`PENDIENTES.md`
ya lo tenía apuntado: línea 107).

### C6. Las comprobaciones solo miran la forma

`check_repo.py` y `verificar_changelog.py` comprueban enlaces, estructura y
sellos de versión. Nada comprueba que un dato coincida con el código o con
otro documento. Nada avisa de que un documento lleva N versiones sin tocarse.

### C7. Fechas y antigüedad poco fiables

- El reloj de la máquina de trabajo (y con él los commits y las fechas que el
  agente escribe en los documentos) va **9 días por delante** de la fecha del
  usuario: los commits dicen 2026-12-07 y para el usuario es 2026-11-28. Por eso hay
  decisiones «del 2026-12-01/02» y cabeceras «actualizado 2026-12-01».
  **Corregido el 2026-12-16:** el diagnóstico estaba al revés. El reloj de la máquina iba bien; la
  fecha que se quedó parada en el 2026-11-28 era la del agente. Ver
  [`docs/evidencias/fechas/correccion.md`](../evidencias/fechas/correccion.md).
- La reescritura de la historia (filter-repo) dejó 56 documentos con un solo
  commit del 2026-12-02: git ya no dice cuándo cambió cada uno por última vez.

## 2. Inventario y destino propuesto

> **Aplicado el 2026-12-07** con T-052 (absorber y archivar) y T-053 (sitio y portada). El resultado
> documento a documento está en [`docs/historico/README.md`](../historico/README.md). Las tablas de
> abajo son la propuesta original y se conservan como evidencia.

Destinos: **Absorber** (lo vivo pasa al plan maestro, a una RFC o a un
ticket, y el original se archiva), **Referencia** (se queda como documento
vigente con cabecera de estado y se corrige), **Archivar** (pasa a
`docs/historico/` tal cual, con una nota que apunta al plan), **Generar** (se
crea desde el código o la CI, no a mano).

### Planes, tickets y estado (aquí está el desorden)

| Documento | Líneas | Problema | Destino |
|---|---|---|---|
| `docs/PENDIENTES.md` | 766 | lista viva + historial de cada «Hecho» con cifras | **Absorber**: lo abierto en `plan/TICKETS.md`, lo hecho ya está en el CHANGELOG |
| `docs/TICKETS.md` | 2 239 | T-000…T-049, casi todos cerrados; diario incluido | **Absorber** los 6 abiertos (T-006, T-007, T-008, T-009, T-027, T-032) y **Archivar** |
| `docs/ORDEN_RESOLUCION_TICKETS.md` | 146 | orden de 47 tickets del 12-11 | **Archivar** |
| `ROADMAP.md` | 123 | versiones y dirección, con la lista de certificaciones repetida | **Referencia**: resumen de versiones generado desde el plan maestro, sin cifras repetidas |
| `docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md` | 196 | estado + plan + porcentajes + §2 bis | **Absorber** (§2 bis a tickets) y **Archivar** |
| `docs/DISENO_NUCLEO.md` | 110 | auditoría y fases del núcleo | **Absorber** en RFC-0006/0007/0008 |
| `docs/MODELO_DOS_ABIS.md` | 277 | modelo aprobado | **Absorber** en RFC-0012 (texto íntegro) |
| `docs/PORTIX_STATUS_REAL_VERIFICADO.md` | 134 | estado de la v2.0.0 | **Archivar** |
| `README_TECNICO_AUDITORIA.md` | 368 | estado 2.1.1 + historia | **Archivar** (el estado vigente se genera) |
| `docs/AUDITORIA_EXTERNA.md` | 192 | ya dice «histórico» (25-10) | **Archivar** |
| `docs/AUDITORIA_VERIFICABILIDAD.md`, `AUDITORIA_PRUEBAS.md` | 476 | auditorías fechadas | **Archivar** |

### Diarios de trabajo (C1)

| Documento | Destino |
|---|---|
| `T006_TRABAJO.md`, `T027_TRABAJO.md`, `DBUS_TRABAJO.md`, `T035_DISENO_MEMORIA.md`, `MITAD_SUPERIOR.md` | **Archivar** (lo vigente de memoria va a `MEMORY.md`) |
| `HITO2_FASE_C_PLAN_ESTRICTO.md`, `HITO2_FASE_C_ESTADO.md`, `HITO2_DEFECTOS_COLATERALES.md`, `PLAN_ECOSISTEMA_GUI_LINUX.md` | **Archivar** (Hito 2 cerrado) |
| `VERIFICACION_2026-11-12.md`, `DEFECTO-25_…`, `DEFECTO_EXIT_DEADLOCK_COW.md` | **Archivar** |
| `BITACORA_HISTORICA.md` | **Archivar** (ya es histórico) |

### Planes superados o aspiracionales (C3, C5)

| Documento | Destino |
|---|---|
| `ROADMAP_WAYLAND_HYBRID_300.md` | **Archivar** con aviso «no vigente»; fuera del sitio |
| `PLAN_WAYLAND_HIBRIDO_ARRANQUE.md`, `PLAN_GTK4.md` | **Archivar**; lo que quede pasa a RFC-0018 |
| `RUST_MIGRATION_AND_ARCHITECTURE.md` | **Archivar**; sus afirmaciones falsas no van a ningún sitio |
| `ARM64_PORT_GUIDE.md` | **Archivar** (ya dice «no soportado») |

### Referencia que se queda (con cabecera de estado y corregida)

`ARCHITECTURE.md`, `BOOT.md`, `MEMORY.md`, `STORAGE.md`, `GRAPHICS.md`,
`UI.md`, `ESCRITORIO.md`, `BUILD.md`, `BASH_Y_TERMINAL.md`,
`GUIA_INSTALACION_BAREMETAL.md`, `COMPILACION_GUI_LINUX.md`,
`CODING_STANDARDS.md`, `METODOLOGIA_DEPURACION.md`, `VERSIONADO.md`,
`LINEA_BASE.md`, `PORTIX_SDK_GUIDE.md` (cambiará con RFC-0009),
`readme.md`, `QUICKSTART.md`, `PREREQUISITES.md`, `CONTRIBUTING.md`,
`CHANGELOG.md`.

### Generar desde el código o la CI

| Qué | Hoy | Propuesta |
|---|---|---|
| `ABI_SYSCALLS.md` | a mano (ya lo pide el ROADMAP) | script desde `numbers.rs` y el despachador |
| `PRUEBAS_PENDIENTES_TEST_POSIX.md` (2 626 líneas) | a mano | script desde `test_posix` |
| Versión y total certificado | a mano en 14+ sitios | un solo fichero de estado (p. ej. `docs/estado.json`) que lee todo lo demás |

### Sitio público (`docs/docs.json`, Mintlify)

Publica hoy `ROADMAP_WAYLAND_HYBRID_300`, `RUST_MIGRATION_AND_ARCHITECTURE`,
`AUDITORIA_EXTERNA`, `TICKETS` y `PORTIX_STATUS_REAL_VERIFICADO`, con la
descripción «2.1.0 «Chronos»». Propuesta: solo referencia vigente, el plan
maestro y las RFC.

## 3. Reglas propuestas para que no vuelva a pasar (van a RFC-0011)

1. **Una fuente de verdad por dato.** El estado de un trabajo vive solo en su
   ticket, una decisión solo en su RFC y una cifra solo en el CHANGELOG
   (o en `estado.json`). El resto enlaza, no copia.
2. **Cabecera obligatoria:** `Estado: vigente | histórico | propuesta`, la
   RFC de la que depende y el commit de la última revisión.
3. **Los diarios de sesión no se escriben como documentos.** Lo que se aprende
   va al ticket (sección «Registro») o al CHANGELOG.
4. **Cambiar una RFC aprobada obliga a listar los documentos afectados** y a
   corregirlos en el mismo commit.
5. **`check_repo.py` comprueba los datos, no solo la forma:** la versión y el
   total coinciden con `estado.json`, cada ticket tiene RFC, ningún
   documento vigente lleva más de una versión sin revisar.
6. **Fechas según el calendario del usuario**, o sin fecha: se identifica por
   commit y run.
