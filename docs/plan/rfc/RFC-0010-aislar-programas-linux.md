# RFC-0010 · Aislar programas de Linux con el modelo de permisos propio

- **Estado:** Borrador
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

## Criterio de aceptación

Prueba: un binario de Debian aislado a un directorio no puede leer fuera de él ni abrir
red; `seccomp` de verdad (el filtro mata al proceso que lo viola).
