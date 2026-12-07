# RFC-0009 · ABI nativa: qué ventaja da el software propio

- **Estado:** Borrador (necesita decisiones del usuario antes de tener opciones completas)
- **Etapa:** E (pero condiciona el diseño de B y D)
- **Depende de:** RFC-0002, RFC-0008
- **Tickets:** T-078 (bloqueado)
- **Sustituye / absorbe:** «La ABI nativa tiene que ganarse el sitio» (`MODELO_DOS_ABIS.md` §6.1-3); `PORTIX_SDK_GUIDE.md` cambiará

## Problema

Hoy la ABI nativa (354 constantes, 302 con brazo) es casi POSIX con otros números
(`READ`, `OPEN`, `FORK`, `WAITPID`…) más las llamadas de hardware de RFC-0004. No da nada que
Linux no dé, y duplica la superficie de ataque y el mantenimiento.

## Ideas candidatas (lo que POSIX no puede dar por diseño)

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
   nueva o se retiran en favor de las de GNU, como ya decía `MODELO_DOS_ABIS.md`?

## Criterio de aceptación

Se completa cuando el usuario decida las preguntas 1–3; entonces se redacta la ABI concreta.
