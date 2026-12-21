# RFC-0010 · Aislar programas de Linux con el modelo de permisos propio

- **Estado:** Aprobada (2026-12-07: aislado por defecto lo que no viene del sistema)
- **Etapa:** E
- **Depende de:** RFC-0009 (idea 1)
- **Tickets:** T-079, T-201
- **Sustituye / absorbe:** `portix aislar` y T-079 de `docs/TICKETS.md`
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-07

## Resumen

Lo que no viene del sistema corre aislado por defecto, solo con los permisos por recurso que se le den. Lo instalado desde la distribución confiable corre normal.

## Problema

Hoy `seccomp`, `landlock`, `unshare` y las capabilities se **aceptan sin aislar nada**
(ya documentado en `syscall/portix/dispatch.rs:380-381`): un programa que cree estar en un sandbox no lo está.

## Propuesta

Si el núcleo tiene permisos por recurso (RFC-0009), un binario de Linux **sin modificar**
puede ejecutarse con una vista limitada: `portix aislar --dir . --red no npm install`. El
programa ve un sistema de ficheros y una red normales, reducidos a lo concedido. Además,
`seccomp` y `landlock` se implementan de verdad, traducidos a ese modelo.

**Es la ventaja que ninguna copia de Linux ofrece:** el software de Linux, más seguro en
Portix que en Linux por defecto.

## Preguntas para el usuario

1. ¿Aislado por defecto (cada programa descargado empieza limitado) o solo cuando se pide?
2. ¿Prioridad frente a la ABI nativa (puede hacerse antes que la ABI completa)?

## Decisiones

- **2026-12-07 · Pregunta 1 → aislado por defecto lo que no viene del sistema.** Lo instalado desde la
  distribución confiable (`pkg` con firma) corre normal. Lo descargado o compilado por el usuario
  empieza solo con los permisos por recurso que se le den, y pide más de forma explícita. Hay que
  cuidar que no estorbe al desarrollar: por ejemplo, un proyecto se da a sí mismo su directorio y
  la red si la pide.
- Pregunta 2 (prioridad frente a la ABI completa): se hace justo después de los permisos por
  recurso (RFC-0009, primera idea), antes que el resto de la ABI nueva.
- **2026-12-11 · T-154 →** los espacios de nombres (`unshare`, `setns`, `CLONE_NEW*`) y cgroups v2 pasan a
  T-201, en la etapa E con `seccomp`/`landlock` (T-079): son la otra mitad del aislamiento. Las 35 pruebas
  `SIN-SUSTRATO` de `test_posix` sobre ellos llevan T-201 en el mensaje.

## Criterio de aceptación

Prueba: un binario de Debian aislado a un directorio no puede leer fuera de él ni abrir
red; `seccomp` de verdad (el filtro mata al proceso que lo viola).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; campo «Sustituye / absorbe» |
| `913c2ef` | T-154: T-201 (espacios de nombres y cgroups), con sus 35 `SIN-SUSTRATO` de `test_posix`; las 42 de `seccomp`/`landlock` cuelgan de T-079 |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
