# Fechas «2026-11-28» corregidas (2026-12-16)

## Qué pasaba

Del 2026-12-06 al 2026-12-16 todo lo que el agente fechó a mano en el repo dijo «2026-11-28»:
las cabeceras de las preversiones 2.2.0-alpha.1 a alpha.16 en el `CHANGELOG.md`, las decisiones de
`PLAN_MAESTRO.md` y de las RFC, los orígenes de `TICKETS.md`, las evidencias y algunos comentarios
del código. La fecha que el agente tomaba por «hoy» se quedó parada en ese día.

La nota de T-055 (RFC-0001, decisión del 2026-12-07) lo explicaba al revés: decía que el reloj de
la máquina de trabajo iba unos 9 días por delante del calendario del usuario. No iba. El reloj de la
máquina, los commits, las etiquetas y la CI tenían la fecha buena. La hora del servidor de GitHub lo
confirma: 2026-12-17 02:07 UTC, que en America/Mexico_City es el 2026-12-16 por la tarde.

## Qué se ha hecho

El usuario pidió corregirlas si no se rompía nada, tomando el 2026-11-28 como punto de partida y
repartiendo el trabajo hasta hoy según git. Cada fecha pasa a ser la del día en que se escribió.

**¿Se rompe algo?** No.

- Ninguna comprobación ni prueba compara esas fechas:
  - `verificar_changelog.py` solo exige que «Última actualización» sea una fecha ISO válida.
  - `tablero.py` lee la primera columna de las decisiones como número o fecha, sin ordenarla.
  - La cabecera «Revisado» de los documentos de referencia es un commit, no una fecha.
- En el código, «2026-11-28» solo salía en cinco comentarios y en el campo informativo `revisado`
  de `scripts/auditoria/banners.json`.
- Las releases ya publicadas en GitHub conservan el texto de sus notas tal cual; solo cambia el
  `CHANGELOG.md`.

**Método.**

1. **Introducción.** Para cada aparición en el árbol de `a024834` (608 en 164 ficheros) se buscó con
   `git log --reverse -S` el primer commit que introdujo ese texto. El texto buscado es la fecha con
   40 caracteres de contexto a cada lado.
   - La búsqueda se limita a su fichero y a la historia desde el 2026-11-27.
   - En `docs/historico/` se buscó en todo el repo, porque esos documentos se movieron allí después.
2. **Afinado.** El texto de alrededor a veces cambió después, por ejemplo «hecho en `abc1234`»
   añadido al final de una fila. Por eso se probó también:
   - el trozo de antes y el de después de la fecha, de 25 y de 40 caracteres;
   - cada trozo solo si es único en el fichero.

   De todos los resultados se quedó la fecha más temprana.
3. **Fecha.** Se tomó la fecha de ese commit en la zona del usuario (America/Mexico_City). Las
   cabeceras de las preversiones toman la de su etiqueta (`v2.2.0-alpha.N`).
4. **Aplicación.** Cada aparición se cambió en su línea y columna, nunca con un reemplazo global.

**Excepciones.**

- 40 apariciones de verdad son del 2026-11-28 y se quedan: la v2.0.0, la v2.1.0 y lo escrito ese día.
- 21 filas de «Historial» de las RFC citan el asunto de un commit (`plan: decisiones 2026-11-28 …`).
  Se quedan porque git no se reescribe.
- «Creada: … (commit `a5db771`)» en las RFC toma la fecha de ese commit (2026-12-06).
- La «última preocupación» de `PLAN_MAESTRO.md` toma la fecha de esa decisión (2026-12-15).
- La nota de T-055 en el `CHANGELOG.md` y la decisión de RFC-0001 se reescribieron a mano. C7 de
  `docs/plan/AUDITORIA_DOCUMENTACION.md` se queda como estaba, con una nota de corrección debajo.
- Las dos fechas «2026-12-17» escritas con el reloj en UTC (cabecera del `CHANGELOG.md` y RFC-0006,
  T-251) pasan a 2026-12-16, la fecha del usuario.

**Reparto resultante (apariciones por día).**

| Día | Apariciones |
|---|---|
| 2026-11-28 (se quedan) | 40 |
| 2026-12-06 | 29 |
| 2026-12-07 | 229 |
| 2026-12-08 | 45 |
| 2026-12-09 | 10 |
| 2026-12-10 | 27 |
| 2026-12-11 | 22 |
| 2026-12-12 | 43 |
| 2026-12-14 | 48 |
| 2026-12-15 | 86 |
| 2026-12-16 | 29 |

En la tabla, las 21 filas que citan asuntos de commit cuentan en el día de su commit, aunque se
quedan como estaban. La tabla aparición por aparición está en [`mapa.tsv`](mapa.tsv). Sus números
de línea son los del árbol de `a024834`.

**Precisión.** La fecha es la del commit que escribió el texto. Una referencia a una decisión
anterior («decisión del usuario (…)») queda con la fecha del commit que la citó si la frase no
existía antes en el fichero; puede ser uno o dos días posterior a la decisión. Las de las decisiones
de `PLAN_MAESTRO.md` sí son exactas.

**Hoja de cálculo.** En la columna de fecha de «Historial», cada fila pasó a la fecha de su commit.
«Decisiones» y «Tickets» se vuelven a copiar desde el repo con `scripts/tablero.py`.

**Para adelante (RFC-0001).** Para «hoy» se usa `TZ=America/Mexico_City date +%F`, nunca la fecha
que el agente cree.
