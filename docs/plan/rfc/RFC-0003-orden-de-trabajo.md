# RFC-0003 · Orden de trabajo: etapas A–F y «estabilizar» como condición

- **Estado:** Aprobada (2026-11-28: orden A → F; producto después de B). Falta la pregunta 3 (versiones)
- **Etapa:** —
- **Depende de:** RFC-0002
- **Tickets:** —
- **Sustituye / absorbe:** el orden de versiones de `ROADMAP.md` (2.2.0 … 2.6.0) para lo que toque al núcleo

## Problema

El usuario propuso: plan → estabilidad → optimización → reforzar el núcleo →
estabilizar más. El ROADMAP actual ordena por versiones de producto (limpieza, dos ABI,
perfiles, armonía, escritorios de Linux), y el trabajo de rendimiento de la 2.2.0 se
adelantó sin RFC.

## Propuesta

Estabilizar **no es una fase sino la condición de cierre de cada fase**: suite completa
certificada, fuzzer sin paradas (desde que exista, T-065) y línea base sin retrocesos.

| Etapa | Contenido | RFC |
|---|---|---|
| **0. Plan** | plan maestro, RFC, tickets, auditoría y orden de la documentación | 0001, 0011 |
| **A. Cerrar agujeros** | llamadas nativas privilegiadas, ABI por proceso, `getrandom`/`AT_RANDOM` seguros | 0004, 0005, 0007 (parte) |
| **B. Estabilidad: sin paradas** | copias de usuario recuperables, punteros con tipo, sin pánicos alcanzables, fuzzer | 0006 |
| **C. Protecciones** | SMEP/SMAP/UMIP, W^X, guardas, ASLR; línea base rehecha | 0007 |
| **D. Optimización por diseño** | descriptor → fichero abierto → inodo, cerrojo por VMA, épocas; fin del BKL por diseño | 0008 |
| **E. Lo propio** | ABI nativa nueva y aislamiento de programas Linux | 0009, 0010 |
| **F. Estabilizar a fondo** | convivencia de las dos ABI, LTP, fuzzer de horas, hardware real | 0012, 0019, 0022 |

Las líneas de producto ya aprobadas (limpieza 2.2.0, escritorio único, DOOM, perfiles,
escritorios de Linux) siguen, pero **no tocan el núcleo** de forma que contradiga la etapa
en curso. Si lo necesitan, esperan o se pregunta.

## Preguntas para el usuario

1. ¿Aceptas el orden A → F, o prefieres tu orden literal (estabilidad antes que seguridad)?
2. ¿Qué pasa con lo de producto mientras tanto (DOOM, escritorio único, limpieza 2.2.0)?
   a) se congela hasta terminar B; b) avanza en paralelo; c) solo la limpieza 2.2.0.
3. ¿Cómo encajan las versiones? Propuesta: la **2.2.0** se cierra con las etapas 0 y A (más lo ya
   hecho), la **2.3.0** con B, y así sucesivamente; el ROADMAP se reescribe desde aquí.

## Decisiones

- **2026-11-28 · Pregunta 1 → orden A → F** con estabilización como condición de cierre de cada etapa.
- **2026-11-28 · Pregunta 2 → producto después de B.** El escritorio único, DOOM, perfiles y escritorios
  de Linux (RFC-0015…0018) esperan hasta cerrar la etapa B; después avanzan en paralelo con C–F.
  La limpieza de la 2.2.0 (RFC-0014) no es producto: sigue en las etapas 0 y B.
- Pregunta 3 (cómo encajan las versiones): pendiente.

## Criterio de aceptación

`ROADMAP.md` reescrito con este orden y cada ticket del plan con su etapa.
