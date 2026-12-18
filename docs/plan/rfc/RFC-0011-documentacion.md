# RFC-0011 · Documentación: una fuente de verdad

- **Estado:** Aprobada (2026-12-06: tabla de destino de la auditoría tal cual, archivados movidos a `docs/historico/`, `readme.md` corto, decisiones sueltas migradas a RFC auditables)
- **Etapa:** 0
- **Depende de:** RFC-0001
- **Tickets:** T-052, T-053, T-054, T-055, T-140, T-141, T-148, T-150, T-192, T-193
- **Sustituye / absorbe:** el punto «Documentación» de «Mantenimiento continuo» del ROADMAP y `PENDIENTES.md` línea 107
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-18

## Resumen

Una fuente de verdad por dato. Los documentos viejos se archivan, el readme se queda corto y las decisiones sueltas pasan a RFC con una plantilla auditable. Un script comprueba las cifras.

## Problema

Ver [`AUDITORIA_DOCUMENTACION.md`](../AUDITORIA_DOCUMENTACION.md), con siete causas medidas:
diarios mezclados con referencia, datos copiados en 14+ sitios, decisiones que no se
propagan, sin cabecera de estado, texto aspiracional, comprobaciones solo de forma y fechas desfasadas.

## Propuesta

1. **Estructura:**
   - `docs/plan/`: plan maestro, RFC, tickets y auditorías.
   - `docs/` raíz: solo referencia vigente.
   - `docs/historico/`: archivo, con nota que apunta al plan.
   - `docs/evidencias/`: lo que ya hay.
2. **Destino de cada documento:** la tabla de la auditoría, §2.
3. **Reglas** (auditoría §3): una fuente de verdad por dato; cabecera de estado obligatoria;
   sin diarios de sesión como documentos; cambiar una RFC obliga a corregir los documentos
   afectados en el mismo commit; `check_repo.py` comprueba datos; fechas con el calendario del usuario.
4. **`docs/estado.json`** con la versión, el total certificado y su run; `readme.md`, el sitio
   y el ROADMAP lo leen o lo comprueban.
5. **Sitio público:** solo referencia vigente, el plan maestro y las RFC.

## Preguntas para el usuario

1. ¿Apruebas la tabla de destino de la auditoría (§2) tal cual, o quieres conservar alguno como vigente?
2. `readme.md`: ¿se reescribe corto (qué es Portix, cómo probarlo, estado) y lo histórico
   («Novedades de v2.1.0…») va al CHANGELOG?
3. ¿Los documentos archivados se mueven (cambian las rutas y los enlaces) o se quedan en su
   sitio con un aviso arriba?

## Decisiones

- **2026-12-06 · Pregunta 1 → tabla de la auditoría (§2) tal cual.**
- **2026-12-06 · Pregunta 2 → `readme.md` corto** (qué es Portix, la promesa, cómo probarlo, estado leído
  de `docs/estado.json`); lo histórico va al `CHANGELOG.md`.
- **2026-12-06 · Pregunta 3 → se mueven** a `docs/historico/` con un aviso arriba que apunta al plan; se
  corrigen los enlaces en el mismo commit.
- **2026-12-06 · Petición añadida por el usuario:** migrar los documentos sueltos y genéricos a **RFC con
  formato profesional, fácil de leer, de entender y sobre todo de auditar**. Se aplica así:
  - Las **decisiones** que hoy viven sueltas en documentos de referencia (`VERSIONADO.md`,
    `ARCHITECTURE.md`, `CODING_STANDARDS.md`, `MEMORY.md`…) pasan a RFC; la referencia se queda
    como descripción de lo que hay, con la cabecera estándar y enlace a su RFC (T-140).
  - Las 22 RFC pasan a la **plantilla v2** de `rfc/README.md`: ficha con fechas y commit de la
    última revisión, resumen de tres líneas, evidencia con `fichero:línea` o run de la CI, registro
    de decisiones que solo se amplía y nunca se reescribe, e historial de cambios. `tablero.py
    --comprobar` falla si a una RFC le falta una sección obligatoria (T-141).
- **2026-12-07 · `ROADMAP.md` escrito a mano y comprobado**, no generado. Lo vigila `verificar_estado.py`
  y un comprobador semántico de todos los `.md` vigentes (T-148). El tablero no guarda copias del
  Excel: cada sincronización añade una fila a la pestaña «Historial», y el historial completo es git.
- **2026-12-07 · T-140:** una decisión suelta que ya se aplica y no contradice al plan se registra como
  «aprobada antes del plan»; si contradice al plan, queda como pregunta abierta en la RFC y no se aplica.
- **2026-12-07 · T-140 aplicado.** Reglas de código → RFC-0024; de publicación → RFC-0003; del
  escritorio → RFC-0015. Los documentos de referencia llevan la cabecera de la regla 2 de §3
  (`Estado` · `Depende de` · `Revisado`), y `verificar_semantica.py` falla si falta, si cita un commit
  que no existe o si sigue «pendiente» con su ticket hecho. «Revisado» con commit solo donde el
  documento se comprobó contra el código; el resto dice «pendiente (T-150)».
- **2026-12-11 · Revisión de la referencia (T-150).** Los 15 documentos con «pendiente (T-150)» se
  leyeron contra el código en `99a44b4`: órdenes, opciones, rutas, constantes y cifras, con
  `fichero:línea` en [`docs/evidencias/t150/antes.md`](../../evidencias/t150/antes.md). Lo que era un error de hecho
  se corrigió (p. ej. la bootinfo en `0xE00000` y no en `0x600000`, `-serial stdio` sólo con
  `--display=headless`, el sistema base de 25 paquetes y no de 6, el color de fondo, las mejoras
  ya medidas que `LINEA_BASE.md` no recogía). Cada cabecera cita ahora ese commit. El usuario eligió:
  - la convención de commits de `CONTRIBUTING.md` es la que se usa («T-NNN: …» y
    `[suite completa]`); se retira la de `tipo(alcance):`, que no seguía ningún commit;
  - las secciones de `PREREQUISITES.md` fuera de Debian/Ubuntu quedan marcadas «sin probar» y
    T-192 las prueba o las retira;
  - `STORAGE.md` estaba desfasado de raíz: se archiva en `docs/historico/` y T-193 escribe uno
    nuevo desde el código;
  - el paso de `COMPILACION_GUI_LINUX.md` que instalaba busybox con `pkg install` (sólo funciona
    con el repositorio del runner) pasa a bash, que ya va en la base; `compilar.sh` deja de
    depender de busybox y se probó así en QEMU;
  - que el escritorio suponga 1024×768 se escribe en `GRAPHICS.md` y es T-194 (RFC-0015).

- **2026-12-12 · T-193 → `STORAGE.md` nuevo.** Escrito desde el código de `1f8a3be`, con
  `fichero:línea` en cada afirmación, y de vuelta en `docs.json`. El usuario eligió que
  `verificar_semantica.py` compruebe esas citas en todos los documentos vigentes: el fichero tiene
  que existir (desde la raíz, desde `kernel/src/` o junto al documento) y las líneas, caber en él.
  No detecta una línea que se haya movido; sí un fichero renombrado o borrado. Las 162 citas que
  había ya cumplían.
- **2026-12-18 · T-192 → cada sistema de `PREREQUISITES.md`, probado en la CI o fuera.** El job
  «Plataformas» ejecuta el bloque de cada sección tal cual, en un contenedor limpio (Debian 13,
  Ubuntu 26.04, Fedora, Arch, openSUSE Tumbleweed, Alpine) o en `macos-latest`, hasta
  `build.py --no-run` y las tres imágenes; los siete pasaron en la run 50234429496. Se probaron en vez de
  retirar todo lo que no fuera Debian/Ubuntu porque probar costaba un job y no cambiaba la guía. Windows nativo y Gentoo se retiran (WSL 2 con la sección Debian/Ubuntu).
  `probar_prerequisitos.py --comprobar` mantiene guía y matriz iguales.
## Criterio de aceptación

Ningún documento vigente contradice al plan maestro; `check_repo.py` falla si la versión o
el total no coinciden con `estado.json` o si un ticket no tiene RFC.

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| `a8ed8d5` | plan: decisiones 2026-11-28 (2): promesa, VM nivel 2, CSPRNG en A, documentación a RFC auditables, SemVer c… |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |
| `30ab9e3` | decisiones del 2026-12-07 (4) |
| `bfb57fd` | T-140: cabecera de los documentos de referencia y su comprobación; T-150 |
| `5e8ca00` | T-150 hecho: los 15 documentos con «pendiente (T-150)» revisados contra el código en `99a44b4` (14 citan ese commit; `STORAGE.md` al histórico); convención de commits real en `CONTRIBUTING.md`; plataformas sin probar (T-192); `STORAGE.md` nuevo (T-193); `compilar.sh` con bash, probado en QEMU; certificado 3143/3143/0 en la run 48916698895 |
| `893520e` | T-193 hecho: `STORAGE.md` nuevo, escrito desde el código de `1f8a3be` con `fichero:línea`, de vuelta en `docs.json`; `verificar_semantica.py` comprueba las citas `fichero:línea` de los documentos vigentes; hallazgos T-090 (adelantado a la etapa 0) y T-209; certificado 3159/3159/0 en la run 49034534561 |

| `53a87d9` | T-192 (1/2): job «Plataformas» que ejecuta cada sección de `PREREQUISITES.md` hasta la build completa; Windows nativo y Gentoo retirados |
Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
