# RFC de Portix OS

Una RFC (*request for comments*) es una **decisión**: qué se hace, por qué y
qué no. Un ticket es **trabajo**: cómo se hace, con un criterio de hecho que puede fallar.
Las reglas de este proceso las fija la [RFC-0001](RFC-0001-gobierno.md).

## Estados

| Estado | Significado | ¿Genera tickets ejecutables? |
|---|---|---|
| Borrador | idea escrita, faltan opciones o datos | no |
| En discusión | opciones completas; espera la decisión del usuario | no (sus tickets quedan «bloqueados») |
| Aprobada | el usuario decidió; se anota qué opción y cuándo | sí |
| Aprobada, a revisar | aprobada antes, pero otra RFC posterior puede contradecirla | sí, salvo lo que la revisión toque |
| Rechazada / Sustituida | se conserva con el motivo y la RFC que la sustituye | no |

Solo el usuario mueve una RFC a Aprobada o Rechazada. El agente redacta,
propone opciones y recomienda; si al implementar aparece algo que la RFC no
previó (un `panic!`, un atajo, una excepción a una regla), se para y se pregunta.

## Plantilla

```
# RFC-NNNN · Título

- **Estado:** Borrador | En discusión | Aprobada (opción X, commit) | …
- **Etapa:** A–F del plan maestro, o «continua»
- **Depende de:** RFC-…
- **Tickets:** T-…
- **Sustituye / absorbe:** documentos o RFC anteriores

## Problema
## Propuesta
## Alternativas consideradas
## Lo que NO se copia de Linux (y por qué)
## Preguntas para el usuario
## Criterio de aceptación
```

## Índice

El índice con el estado de cada RFC está en el
[plan maestro](../PLAN_MAESTRO.md#4-rfc).
