# RFC-0010 · Aislar programas de Linux con el modelo de permisos propio

- **Estado:** Aprobada (2026-11-28: aislado por defecto lo que no viene del sistema)
- **Etapa:** E
- **Depende de:** RFC-0009 (idea 1)
- **Tickets:** T-079 (bloqueado)

## Problema

Hoy `seccomp`, `landlock`, `unshare` y las capabilities se **aceptan sin aislar nada**
(ya documentado en `syscall/mod.rs:429`): un programa que cree estar en un sandbox no lo está.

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

- **2026-11-28 · Pregunta 1 → aislado por defecto lo que no viene del sistema.** Lo instalado desde la
  distribución confiable (`pkg` con firma) corre normal. Lo descargado o compilado por el usuario
  empieza solo con los permisos por recurso que se le den, y pide más de forma explícita. Hay que
  cuidar que no estorbe al desarrollar: por ejemplo, un proyecto se da a sí mismo su directorio y
  la red si la pide.
- Pregunta 2 (prioridad frente a la ABI completa): se hace justo después de los permisos por
  recurso (RFC-0009, primera idea), antes que el resto de la ABI nueva.

## Criterio de aceptación

Prueba: un binario de Debian aislado a un directorio no puede leer fuera de él ni abrir
red; `seccomp` de verdad (el filtro mata al proceso que lo viola).
