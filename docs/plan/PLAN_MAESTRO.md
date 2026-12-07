# Plan maestro de Portix OS

**Estado:** vigente · RFC-0001 · fuente de verdad del plan. Todo lo que se decida que se
hará entra aquí, como RFC (decisión) y tickets (trabajo). El tablero de Google Sheets se
genera desde este directorio, nunca al revés.

| Documento | Qué contiene |
|---|---|
| [`PLAN_MAESTRO.md`](PLAN_MAESTRO.md) | dirección, reglas, etapas, índice y decisiones pendientes |
| [`rfc/`](rfc/README.md) | las decisiones, una por fichero, con su estado |
| [`TICKETS.md`](TICKETS.md) | el trabajo ejecutable, con RFC, etapa, estado y criterio de hecho |
| [`AUDITORIA_DOCUMENTACION.md`](AUDITORIA_DOCUMENTACION.md) | por qué la documentación envejecía y qué se hace con cada documento |
| [`../DISENO_NUCLEO.md`](../DISENO_NUCLEO.md) | auditoría del núcleo (pánicos, `unsafe`, protecciones); se absorbe en RFC-0006/0007/0008 |

## 1. Dirección

*(RFC-0002. **Decidido:** arquitectura **híbrida**: núcleo con memoria, procesos, VFS y planificador;
drivers, servicios arriesgados y escritorio en Ring 3, reiniciables. Texto de la promesa aprobado.
«Compatible total» incluye una VM de nivel 2 opcional; la cifra de LTP mide solo la capa propia.
**Pendiente:** para quién primero; el titular sigue como propuesta.)*

> **Portix: núcleo propio en Rust que ejecuta software de Linux sin modificar y lo hace
> más seguro que en Linux, con su propia ABI para lo que Linux no da.**

**La promesa:** ningún programa, con o sin privilegios, puede detener el núcleo ni tocar
memoria que no sea suya. Un error es un código de error o la muerte de ese proceso, nunca una
pantalla roja.

**Compatible, no una copia:** la ABI de Linux es una capa en la frontera. Por dentro hay
objetos, concurrencia y seguridad propios. Lo que se copie de Linux se copia por una razón
escrita en una RFC, no por defecto.

## 2. Reglas de trabajo

Aprobadas (RFC-0001):

1. **El usuario decide el diseño y la dirección; el agente propone.** El agente pregunta ante toda
   decisión de arquitectura, ABI, seguridad, prioridades o «qué se copia de Linux», y ante
   cualquier desvío de una RFC aprobada que aparezca al implementar (un `panic!`, un atajo, una
   excepción). La implementación de lo aprobado no se pregunta.
2. **RFC para decidir, tickets para ejecutar.** Ningún trabajo sin ticket y ningún ticket ejecutable sin RFC aprobada.
3. **El repo es la fuente de verdad**; Sheets es el tablero.
4. Informes en español que terminan con opciones. Los commits que certifican llevan
   `[suite completa]`, con la identidad del usuario.

Aprobada (RFC-0003):

5. **Estabilizar es la condición de cierre de cada etapa:** suite completa certificada, fuzzer sin
   paradas (desde T-065) y línea base sin retrocesos.

Propuesta (RFC-0011):

6. **Una fuente de verdad por dato**, cabecera de estado en cada documento y sin diarios de
   sesión como documentos.

## 3. Etapas

*(RFC-0003, aprobada: orden A → F; lo de producto espera a que cierre B.)*

| Etapa | Qué | RFC | Tickets | Estado |
|---|---|---|---|---|
| **0. Plan** | plan, RFC, tickets, auditoría y orden de la documentación | 0001, 0011, 0014 | T-050…T-055, T-097…T-100, T-103…T-110, T-134, T-135, T-140…T-142 | en curso |
| **A. Cerrar agujeros** | llamadas privilegiadas (solo root), ABI por proceso en `vigilar`, aleatoriedad segura | 0004, 0005, 0007 | T-056…T-059, T-091 | lista para empezar |
| **B. Sin paradas** | copias recuperables, `UserPtr`, sin pánicos, fuzzer | 0006, 0014 | T-060…T-066, T-092…T-096, T-101 | esperando RFC |
| **C. Protecciones** | SMEP/SMAP/UMIP, W^X, guardas, ASLR, línea base honesta | 0007 | T-067…T-072, T-124, T-133 | esperando RFC |
| **D. Optimización por diseño** | objetos, cerrojo por VMA, épocas; fin del cerrojo grande | 0008, 0013, 0017 | T-073…T-077, T-080…T-090, T-102 | esperando RFC |
| **E. Lo propio** | ABI nativa nueva, concesión de dispositivos, aislar programas de Linux, `pxc`, drivers en Ring 3, A/B | 0004, 0009, 0010, 0020, 0021 | T-078, T-079, T-139, T-131, T-008, T-009 | borrador |
| **F. Estabilizar a fondo** | dos ABI en armonía, LTP, distribuciones, hardware físico | 0012, 0019, 0022 | T-118…T-121, T-128…T-130, T-007, T-032, T-132 | aprobado, en espera |
| **Producto** | escritorio único, DOOM, perfiles, escritorios de Linux | 0015…0018 | T-111…T-117, T-122, T-123, T-006, T-125…T-127 | aprobado; empieza al cerrar B |

## 4. RFC

| RFC | Título | Estado | Etapa |
|---|---|---|---|
| [0001](rfc/RFC-0001-gobierno.md) | Gobierno del proyecto | **Aprobada** | continua |
| [0002](rfc/RFC-0002-identidad-y-promesa.md) | Identidad: compatible con Linux, no una copia | **Aprobada** (falta: para quién primero) | continua |
| [0003](rfc/RFC-0003-orden-de-trabajo.md) | Orden de trabajo A–F | **Aprobada** | 0 |
| [0004](rfc/RFC-0004-llamadas-privilegiadas.md) | Llamadas privilegiadas de la ABI nativa (urgente) | **Aprobada** (a ahora, c después) | A, E |
| [0005](rfc/RFC-0005-personalidad-por-proceso.md) | ABI decidida por proceso | **Aprobada** (etapa A, `vigilar`) | A |
| [0006](rfc/RFC-0006-sin-paradas.md) | Núcleo sin paradas desde usuario | En discusión | B |
| [0007](rfc/RFC-0007-protecciones.md) | Protecciones por defecto | Aprobada en parte (CSPRNG en A; faltan mitigaciones) | A, C |
| [0008](rfc/RFC-0008-objetos-y-concurrencia.md) | Objetos y concurrencia | En discusión | D |
| [0009](rfc/RFC-0009-abi-nativa.md) | ABI nativa: qué ventaja da | Borrador | E |
| [0010](rfc/RFC-0010-aislar-programas-linux.md) | Aislar programas de Linux | Borrador | E |
| [0011](rfc/RFC-0011-documentacion.md) | Documentación: una fuente de verdad | **Aprobada** | 0 |
| [0012](rfc/RFC-0012-modelo-dos-abis.md) | Modelo de dos ABI | Aprobada, a revisar | A, F |
| [0013](rfc/RFC-0013-rapido-y-medido.md) | Rápido y ligero, siempre medido | Aprobada, a revisar | D |
| [0014](rfc/RFC-0014-version-2-2-0.md) | 2.2.0: sin nada falso, estable y medido | Aprobada (en curso) | 0, A, B |
| [0015](rfc/RFC-0015-escritorio-unico.md) | Escritorio único | Aprobada, a revisar | producto |
| [0016](rfc/RFC-0016-doom.md) | DOOM de verdad | Aprobada | producto |
| [0017](rfc/RFC-0017-perfiles.md) | Perfiles y consumo mínimo | Aprobada | producto |
| [0018](rfc/RFC-0018-escritorios-linux.md) | Escritorios de Linux | Aprobada | producto |
| [0019](rfc/RFC-0019-compatibilidad-medida.md) | Compatibilidad medida y distribuciones | Aprobada (dirección) | F |
| [0020](rfc/RFC-0020-pxc.md) | Lenguaje propio y `pxc` | Aprobada (dirección) | E, F |
| [0021](rfc/RFC-0021-rasgos-de-identidad.md) | Drivers reiniciables, A/B, Wine | Aprobada (revisada) | E, F |
| [0022](rfc/RFC-0022-hardware-fisico.md) | Hardware físico | Aprobada (dirección) | F |

**Tickets:** 99 en [`TICKETS.md`](TICKETS.md): 2 hechos, 31 listos, 21 bloqueados por RFC
sin aprobar, 42 en espera de su etapa y 3 del usuario.

## 5. Decisiones

### Tomadas

| Fecha | Decisión | RFC | Desbloquea |
|---|---|---|---|
| 2026-11-28 | Llamadas privilegiadas: solo root ahora; concesión explícita por proceso después (ni root sin ella) | 0004 | T-056, T-057; T-139 en E |
| 2026-11-28 | Arquitectura híbrida | 0002 | 0015, 0021, 0008 |
| 2026-11-28 | Orden A → F; producto después de B | 0003 | todas las etapas |
| 2026-11-28 | ABI por proceso adelantada a la etapa A, en modo `vigilar` | 0005 | T-058 |
| 2026-11-28 | Texto de la promesa tal cual («ningún programa… nunca una pantalla roja») | 0002 | readme, sitio, T-053 |
| 2026-11-28 | «Compatible total» incluye la VM de nivel 2 (opcional); la cifra de LTP mide solo la capa propia | 0002 | T-130 en F |
| 2026-11-28 | Generador aleatorio seguro en la etapa A | 0007 | T-059 |
| 2026-11-28 | Documentación: tabla de la auditoría tal cual, mover archivados, `readme.md` corto, decisiones sueltas a RFC auditables (plantilla v2) | 0011 | T-052…T-054, T-140, T-141 |
| 2026-11-28 | Versiones: SemVer con significado fijo (menor = etapa cerrada) y freno en `subir_version.py` | 0003 | T-142, `ROADMAP.md` |

### Pendientes

Por orden: cada una desbloquea lo que tiene debajo.

| # | Decisión | RFC | Desbloquea |
|---|---|---|---|
| 4 | ¿Para quién primero? (hoy: desarrolladores, luego servidores mínimos) | 0002 | 0017 |
| 9 | Fechas con tu calendario | 0001 | T-055 |
| 10 | Shootdown sin respuesta: cuarentena o parada controlada; alcance de los lints; minutos de fuzzer | 0006 | T-060…T-066 |
| 11 | Mitigaciones apagables o no; KPTI siempre o solo en CPU vulnerables | 0007 | T-067…T-072 |
| 12 | Lo hecho sin cerrojo grande en la 2.2.0: ¿se mantiene o se revierte?; ¿épocas o RCU? | 0008 | T-073…T-077 |
| 13 | ABI nativa: cuáles de las 6 ideas, cuál primero, qué pasa con la ABI actual | 0009 | 0010, 0020, T-078 |
| 14 | Aislamiento por defecto o a petición | 0010 | T-079 |
| 15 | Cambiar `MODELO_DOS_ABIS` §5.1 («semántica de Linux» → «propia, Linux en la frontera») | 0012 | — |

## 6. Cómo se mantiene

- Un cambio de estado de un ticket o una RFC se hace **aquí** (en el fichero de la RFC o en
  `TICKETS.md`) en el mismo commit que el trabajo.
- `python3 scripts/tablero.py` genera `build/tablero/*.csv` desde el repo (`--json` para la API y
  `--comprobar` para validar). Hoja de Sheets: «Portix OS — Tablero del plan», id
  `1KHrrBSgGlwdVTyF0K3ID7cmmd_DrNhgBVnYFpgFDfl4` (pestañas Resumen, Decisiones, RFC, Tickets). Se
  regenera desde aquí; no se edita a mano.
- Un ticket nuevo necesita RFC. Si no la hay, primero se escribe la RFC y se pregunta.
