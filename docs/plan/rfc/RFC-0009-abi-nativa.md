# RFC-0009 · ABI nativa: qué ventaja da el software propio

- **Estado:** Aprobada (dirección, 2026-12-07: las 6 ideas, primero permisos por recurso; la ABI vieja y los duplicados de GNU se retiran en la 3.0.0). La ABI concreta se redacta después como RFC propia
- **Etapa:** E (pero condiciona el diseño de B y D)
- **Depende de:** RFC-0002, RFC-0008
- **Tickets:** T-078, T-144, T-149, T-205
- **Sustituye / absorbe:** «La ABI nativa tiene que ganarse el sitio» (`MODELO_DOS_ABIS.md` §6.1-3); `PORTIX_SDK_GUIDE.md` cambiará
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-07

## Resumen

La ABI nativa debe dar lo que POSIX no puede. Entran 6 ideas, empezando por los permisos por recurso. La ABI nativa actual y las herramientas que duplican GNU se retiran en la 3.0.0.

## Problema

Hoy la ABI nativa (354 constantes, 302 con brazo) es casi POSIX con otros números
(`READ`, `OPEN`, `FORK`, `WAITPID`…) más las llamadas de hardware de RFC-0004. No da nada que
Linux no dé, y duplica la superficie de ataque y el mantenimiento.

## Propuesta: ideas candidatas (lo que POSIX no puede dar por diseño)

| # | Idea | Qué gana el usuario | Precedentes |
|---|---|---|---|
| 1 | **Permisos por recurso (capacidades):** un proceso empieza solo con lo que se le da («este directorio, esta red»), no con todo lo que puede su usuario | un `npm install` o un `build.rs` no pueden leer `~/.ssh` | Fuchsia, Capsicum, WASI, seL4 |
| 2 | **Crear procesos sin `fork`:** «ejecuta esta imagen con estos recursos» | compilar es lanzar miles de procesos; sin copia ni descriptores heredados por accidente | `posix_spawn`, Fuchsia `process_create` |
| 3 | **Asíncrona y por lotes desde la base:** colas de envío y respuesta | menos entradas al núcleo; encaja con `async` de Rust | io_uring (añadido tarde en Linux) |
| 4 | **Interfaz con tipos y versiones:** mensajes estructurados, errores que dicen qué falló | sin `ioctl` con números mágicos; errores legibles | Fuchsia FIDL |
| 5 | **Operaciones atómicas e instantáneas por proyecto** | actualizar varios ficheros de golpe, volver atrás un entorno | encaja con A/B (T-009) y entornos por proyecto |
| 6 | **Comunicación entre procesos sin copias,** pasando recursos | escritorio y servicios rápidos | Mach ports, canales de Fuchsia |

**Riesgo:** una ABI propia solo gana si se usa. La empezarían a usar las herramientas
propias (`pkg`, entornos por proyecto, escritorio, `pxc`), no el software de terceros.

## Regla propuesta

Las dos ABI son **dos interfaces sobre los mismos objetos del núcleo** (RFC-0008). La de
Linux traduce, la nativa los expone directamente. Así no hay dos núcleos ni el doble de superficie.

## Preguntas para el usuario

1. ¿Cuáles de las 6 ideas entran, y cuál es la primera?
2. ¿Se retira la ABI nativa actual (POSIX renumerado) cuando exista la nueva, o se mantiene compatible?
3. ¿Las herramientas propias actuales (`cat`, `ls`, `grep` nativos) se reescriben para la ABI
   nueva o se retiran en favor de las de GNU, como ya decía `MODELO_DOS_ABIS.md` (archivado; hoy en RFC-0012)?

## Decisiones

- **2026-12-07 · Pregunta 1 → entran las 6 ideas; la primera es permisos por recurso (capacidades).**
  Orden: 1) permisos por recurso (base de RFC-0010 y de T-139), 2) crear procesos sin `fork`,
  3) asíncrona y por lotes, 4) interfaz con tipos y versiones, 5) operaciones atómicas por proyecto,
  6) comunicación sin copias. Cada una tendrá su RFC con el diseño concreto antes de escribir código.
- **2026-12-07 · Preguntas 2 y 3 → se retira la ABI nativa actual** cuando la nueva funcione (eso es la
  3.0.0, según RFC-0003). Las herramientas nativas que duplican GNU (`cat`, `ls`, `grep`…) se retiran en
  favor de las de GNU; las que solo existen en Portix (`pkg`, `portix-wm`, `instalar`…) se pasan a la
  ABI nueva (T-144).
- **2026-12-07 · `mkfs.ext2`, `mkfs.fat`, `fdisk` y `git` propios** se quedan, avisando de lo que no
  hacen, y se retiran con T-144. La condición es que los de Debian funcionen dentro de Portix (T-149).
- **2026-12-12 · Generación de la tabla de montajes (T-205, al hacer T-158).** Desde T-158 hay una sola
  tabla de montajes con ids que no se reutilizan, de la que salen `mountinfo`, `/proc/mounts`,
  `statmount` y `listmount`. Falta que un lector sepa si cambió entre dos lecturas sin releerla
  entera: un número de generación que sube con cada montaje y desmontaje. Linux solo lo avisa por
  `poll` sobre `mountinfo`. Entra en la ABI nueva, en la etapa E.

## Criterio de aceptación

Dirección decidida (preguntas 1–3). Se completa con una RFC de diseño por idea, empezando por permisos por recurso.

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |
| `30ab9e3` | decisiones del 2026-12-07 (4) |
| `c27f1b9` | T-148: `MODELO_DOS_ABIS.md` se cita como archivado (hoy en RFC-0012) |
| `daee773` | T-205 nuevo (al hacer T-158): número de generación de la tabla de montajes en la ABI nueva |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
