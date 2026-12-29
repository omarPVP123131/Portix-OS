# Documentación de Portix OS

> **Estado:** vigente · **Depende de:** [RFC-0011](plan/rfc/RFC-0011-documentacion.md) · **Revisado:** `2cc25e3`

Índice de esta carpeta para leerla en GitHub; es el punto de entrada a la
documentación del proyecto, que se lee en el repositorio (sin sitio
publicado aparte desde 2026-12-29). Los documentos de la raíz del repositorio
([`readme.md`](../readme.md), [`QUICKSTART.md`](../QUICKSTART.md),
[`ROADMAP.md`](../ROADMAP.md), [`CHANGELOG.md`](../CHANGELOG.md),
[`CONTRIBUTING.md`](../CONTRIBUTING.md), [`PREREQUISITES.md`](../PREREQUISITES.md))
viven fuera de `docs/` por convención de GitHub.

`estado.json` es la fuente única de versión, etapa y último total certificado;
los demás documentos lo citan, no lo duplican.

## Empezar y compilar

| Documento | Qué contiene |
|---|---|
| [`BUILD.md`](BUILD.md) | Cómo se compila todo y qué sale |
| [`GUIA_INSTALACION_BAREMETAL.md`](GUIA_INSTALACION_BAREMETAL.md) | Arrancar en hardware real desde un USB |

## Arquitectura y núcleo

| Documento | Qué contiene |
|---|---|
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | Visión general: arranque, memoria, procesos, VFS, ABI |
| [`BOOT.md`](BOOT.md) | Carga en BIOS y UEFI, raíz desde la ISO |
| [`MEMORY.md`](MEMORY.md) | Mapa de memoria y guardas del núcleo |
| [`STORAGE.md`](STORAGE.md) | VFS, ext2, FAT de arranque y persistencia |
| [`GRAPHICS.md`](GRAPHICS.md) | Framebuffer del núcleo (consola y emergencia) |
| [`ABI_SYSCALLS.md`](ABI_SYSCALLS.md) | Inventario de la ABI: **generado** por `scripts/generate_abi_doc.py`; no se edita a mano |
| [`LINEA_BASE.md`](LINEA_BASE.md) | Línea base de pruebas sin retrocesos |

## Sistema en marcha

| Documento | Qué contiene |
|---|---|
| [`BASH_Y_TERMINAL.md`](BASH_Y_TERMINAL.md) | bash, la terminal, `pkg` y los paquetes Debian |
| [`ESCRITORIO.md`](ESCRITORIO.md) | Reglas del escritorio (manda RFC-0015) |
| [`UI.md`](UI.md) | Consolas virtuales y sesión de `portix-wm` |

## Desarrollo

| Documento | Qué contiene |
|---|---|
| [`PORTIX_SDK_GUIDE.md`](PORTIX_SDK_GUIDE.md) | Programar para Portix con `portix-rt` |
| [`COMPILACION_GUI_LINUX.md`](COMPILACION_GUI_LINUX.md) | Compilar Qt6, GTK4, SDL2 y OpenJDK desde Debian |
| [`CODING_STANDARDS.md`](CODING_STANDARDS.md) | Reglas de código (resumen de RFC-0024) |
| [`METODOLOGIA_DEPURACION.md`](METODOLOGIA_DEPURACION.md) | Cómo se depura y se certifica |
| [`GLOSARIO_CODIGO.md`](GLOSARIO_CODIGO.md) | Glosario español–inglés del código |

## Plan

| Documento | Qué contiene |
|---|---|
| [`plan/PLAN_MAESTRO.md`](plan/PLAN_MAESTRO.md) | Dirección, etapas, decisiones e índice de RFC |
| [`plan/TICKETS.md`](plan/TICKETS.md) | El trabajo concreto, ticket a ticket |
| [`plan/rfc/README.md`](plan/rfc/README.md) | Qué es una RFC y su plantilla |
| [`plan/AUDITORIA_DOCUMENTACION.md`](plan/AUDITORIA_DOCUMENTACION.md) | Por qué la documentación envejecía y cómo se arregló |

## Registro y estado

| Documento | Qué contiene |
|---|---|
| [`VERSIONADO.md`](VERSIONADO.md) | SemVer de Portix y tabla de versiones publicadas |
| [`PENDING_TESTS_TEST_POSIX.md`](PENDING_TESTS_TEST_POSIX.md) | Pruebas fuera del cómputo: **vigilado por comprobadores**; no se reescribe a mano |

## Histórico y evidencias

- [`historico/README.md`](historico/README.md): lo archivado a partir del
  2026-12-07. Nada de esa carpeta es vigente; se conserva tal cual y no se
  publica en el sitio.
- [`evidencias/README.md`](evidencias/README.md): la evidencia que respalda
  cada medición citada en los documentos vigentes.

> Ojo con los nombres repetidos: `STORAGE.md` en esta carpeta es el vigente y
> el de `historico/` es el archivado. Igual con `TICKETS.md`: el vigente es el
> de `plan/`; el de `historico/` es el registro antiguo, ya cerrado.
