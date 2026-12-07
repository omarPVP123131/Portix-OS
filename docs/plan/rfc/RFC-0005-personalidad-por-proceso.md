# RFC-0005 · ABI decidida por proceso (personalidad en `execve`)

- **Estado:** Aprobada (2026-11-28: se adelanta a la etapa A, empezando en `vigilar`)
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

## Decisiones

- **2026-11-28 · Pregunta 1 → sí, etapa A.** Pregunta 2 → **`vigilar`** primero (cuenta los cruces en
  `/proc/abi`); el paso a `estricto` se decide con los datos de `vigilar`, en la estabilización
  de la etapa A o de la B, y se pregunta antes.

## Criterio de aceptación

Prueba 5 de las «pruebas de armonía» de `MODELO_DOS_ABIS.md` §9.
