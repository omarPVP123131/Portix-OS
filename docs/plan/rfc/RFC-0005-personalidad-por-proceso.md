# RFC-0005 · ABI decidida por proceso (personalidad en `execve`)

- **Estado:** En discusión (el contenido ya está **aprobado** en `MODELO_DOS_ABIS.md` §2–3 para la 2.3.0; lo que se decide aquí es **adelantarlo** a la etapa A)
- **Etapa:** A
- **Depende de:** RFC-0012
- **Tickets:** T-058

## Problema

Hoy la ABI se elige en cada syscall por la instrucción (`int 0x80` = nativa,
`syscall` = Linux). Un binario de Linux entra en la ABI nativa sin que nadie lo note, y
con ella en las llamadas de RFC-0004.

## Propuesta

La aprobada: cada proceso tiene una personalidad (`portix` o `linux`) fijada en
`execve` por una nota ELF `Portix`, heredada por `fork`/`clone`. La otra puerta devuelve
`ENOSYS` y deja un aviso. Primero en modo `vigilar` (cuenta en `/proc/abi`) y luego en `estricto`.

## Preguntas para el usuario

1. ¿Se adelanta a la etapa A?
2. ¿Directamente `estricto`, o `vigilar` durante una versión?

## Criterio de aceptación

Prueba 5 de las «pruebas de armonía» de `MODELO_DOS_ABIS.md` §9.
