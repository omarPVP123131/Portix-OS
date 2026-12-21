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

## Plantilla (v2, T-141)

Cada RFC sigue esta plantilla. `scripts/plan_board.py --comprobar` (y con él `check_repo.py`) falla si
falta un campo de la ficha o una sección obligatoria, si están fuera de orden, si el resumen pasa de
tres líneas o si cita un ticket que no existe.

```
# RFC-NNNN · Título

- **Estado:** Borrador | En discusión | Aprobada (fecha: qué se decidió) | Rechazada | Sustituida por RFC-…
- **Etapa:** 0, A–F, producto o «continua»
- **Depende de:** RFC-…
- **Tickets:** T-… (los rangos «T-060 … T-066» valen)
- **Sustituye / absorbe:** documentos o RFC anteriores, o «—»
- **Creada:** fecha (commit) · **Última revisión:** fecha

## Resumen                    ← obligatoria: 1 a 3 líneas, lo decidido dicho llano
## Problema                   ← obligatoria: con evidencia (`fichero:línea`, run de la CI, cifra medida)
## Propuesta | Decisión vigente   ← obligatoria (puede llamarse «Propuesta: …»)
## Alternativas consideradas  ← opcional
## Lo que NO se copia de Linux (y por qué)  ← opcional; recomendada en todo lo del núcleo
## Preguntas para el usuario  ← obligatoria («Ninguna abierta.» si no hay)
## Decisiones                 ← obligatoria: registro que solo se amplía, nunca se reescribe
## Criterio de aceptación     ← obligatoria: algo que puede fallar
## Historial                  ← obligatoria: commit y cambio, una fila por revisión
```

Reglas de auditoría:

1. **El registro de decisiones solo crece.** Cada entrada lleva fecha (calendario del usuario,
   RFC-0001), qué se decidió y, si aplica, las palabras del usuario. Si una decisión cambia, se añade
   una entrada nueva que dice cuál sustituye; la vieja no se borra.
2. **Toda afirmación sobre el código lleva evidencia** que otro pueda comprobar:
   `fichero:línea` en un commit, run de la CI o cifra con la máquina en que se midió.
3. **Investigación con fuentes:** si una propuesta se apoya en lo que hacen otros (Linux, Fuchsia,
   artículos), se nombra la fuente.
4. **Historial por commit.** Mientras se prepara el cambio, su fila dice «(este cambio)». Al hacer
   el commit se sustituye por el hash en un commit de seguimiento que solo hace eso.
5. **Cambiar una RFC obliga a corregir en el mismo commit** el plan maestro, los tickets y los
   documentos afectados (RFC-0011).

## Índice

El índice con el estado de cada RFC está en el
[plan maestro](../PLAN_MAESTRO.md#4-rfc).
