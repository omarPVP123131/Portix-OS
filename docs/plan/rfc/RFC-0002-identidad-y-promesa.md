# RFC-0002 · Identidad: compatible con Linux, no una copia

- **Estado:** Aprobada (2026-11-28: promesa tal cual, arquitectura híbrida, «compatible total» incluye la VM de nivel 2). y para quién primero: desarrolladores, luego servidores, con capas desacopladas mínimas
- **Etapa:** continua (manda sobre todas)
- **Depende de:** RFC-0001
- **Tickets:** — (es dirección; la aplican RFC-0004…0010)
- **Sustituye / absorbe:** titular de T-000 («microkernel en Rust…»), «Identidad» de `MODELO_DOS_ABIS.md`, «Dirección» de `ROADMAP.md`
- **Creada:** 2026-11-28 (commit `a5db771`) · **Última revisión:** 2026-11-28

## Resumen

Portix es un núcleo propio en Rust, compatible con Linux pero no una copia. Arquitectura híbrida y la promesa de que ningún programa puede detener el núcleo. «Compatible total» incluye una VM opcional. Primero para desarrolladores, luego para servidores, con capas desacopladas mínimas.

## Problema

Lo que el usuario pidió: «un núcleo sin los fallos de Linux, lo más seguro posible,
jamás un kernel panic por Rust, un OS diferente, compatible total con Linux pero no una
copia, con dos ABI (propia y de Linux) que ejecuten software de ambas sin problemas».

Hoy hay tres identidades escritas que no encajan:

| Dónde | Qué dice | Realidad |
|---|---|---|
| T-000 (aprobada el 24-10) | «microkernel en Rust; WM, paquetes y servicios en Ring 3; Fast-IPC» | núcleo monolítico: ext2, FAT, red, drivers y el escritorio dentro, bajo un cerrojo grande |
| `MODELO_DOS_ABIS.md` (aprobado) | «sistema del desarrollador: rápido y mínimo»; núcleo común **con la semántica de Linux** | la ABI nativa es casi POSIX con otros números |
| Escritorio único (aprobado) | «modelo Linux» | — |

## Propuesta

**Titular:** *Portix: núcleo propio en Rust que ejecuta software de Linux sin
modificar y lo hace más seguro que en Linux, con su propia ABI para lo que Linux no da.*

**La promesa, dicha de forma comprobable** (Rust no impide los pánicos; impide la
corrupción de memoria en código seguro):

> Ningún programa, con o sin privilegios, puede detener el núcleo ni tocar memoria
> que no sea suya. Un error es un código de error o la muerte de ese proceso, nunca una
> pantalla roja.

**Qué significa «no una copia»:** la ABI de Linux es una **capa en la frontera**
(números, `errno`, `fork`, señales, rutas). Por dentro, el núcleo tiene su propio modelo
de objetos, concurrencia y seguridad (RFC-0006…0008), y la ABI nativa ofrece lo que
POSIX no puede (RFC-0009). Lo que se copie de Linux se copia por una razón escrita en la
RFC, no por defecto.

## Lo que NO se copia de Linux

- El orden de cosas que Linux tardó 15 años en arreglar: cerrojo grande retirado a trozos,
  validar y luego usar punteros de usuario, shootdowns síncronos que esperan respuesta.
- La seguridad como añadido posterior (seccomp, landlock y namespaces como parches): aquí, por defecto.
- `fork` como primitiva interna.

## Preguntas para el usuario

1. **¿Aceptas el texto de la promesa** tal cual, o quieres otro alcance? Por ejemplo,
   incluir «tampoco un fallo de hardware o de driver detiene el sistema», que solo
   es posible con drivers fuera del núcleo.
2. **Arquitectura:** ¿qué hacemos con «microkernel» de T-000?
   a) **Monolítico seguro**: todo en el núcleo, pero con las reglas de RFC-0006/0008. Es lo más rápido de conseguir.
   b) **Híbrido**: núcleo con memoria, procesos, VFS y planificador; drivers y escritorio en
      Ring 3, reiniciables (T-008).
   c) **Microkernel de verdad**: casi todo en Ring 3 con IPC. Es lo más seguro y el cambio más grande.
3. **«Compatible total»:** ¿incluye el nivel 2 de `MODELO_DOS_ABIS` (una VM ligera con Linux
   real para lo que la capa no cubra), o solo la capa propia?
4. **¿Para quién primero?** Hoy está aprobado «desarrolladores, luego servidores mínimos».
   ¿Sigue igual?

## Decisiones

- **2026-11-28 · Pregunta 2 → (b) híbrido.** El núcleo conserva memoria, procesos, VFS y
  planificador; los drivers y servicios arriesgados van a Ring 3, reiniciables (T-008), y
  el escritorio también (RFC-0015). Consecuencias: RFC-0004 (c) y RFC-0021 encajan sin cambios;
  el titular de T-000 («microkernel») se corrige a «híbrido» cuando se apruebe el texto.
- **2026-11-28 · Pregunta 1 → texto de la promesa tal cual:** «Ningún programa, con o sin privilegios,
  puede detener el núcleo ni tocar memoria que no sea suya. Un error es un código de error o la
  muerte de ese proceso, nunca una pantalla roja.»
- **2026-11-28 · Pregunta 3 → sí, con la VM de nivel 2** como red de seguridad opcional para lo que la
  capa propia no cubra (T-130, etapa F). La cifra de compatibilidad (LTP, T-128) mide **solo la capa
  propia**; lo que corra en la VM no cuenta para esa cifra.
- **2026-11-28 · Pregunta 4 → desarrolladores primero, luego usuarios de servidor, construido con capas
  desacopladas mínimas** (palabras del usuario). Cómo se aplica: una base mínima común (núcleo,
  init, shell, red, `pkg`) y encima capas independientes que se instalan o no (`desarrollo`,
  `servidor`, `grafico`). Ninguna capa depende de otra que no necesita. Lo concreta RFC-0017.

## Criterio de aceptación

Un único titular y una única promesa en el plan maestro, el `readme.md` y el sitio; las
RFC que contradigan esto pasan a «Aprobada, a revisar».

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| `d2170db` | plan: decisiones del usuario 2026-11-28 (RFC-0002 hibrido, RFC-0003/0004/0005 aprobadas; T-056..T-058 listo… |
| `a8ed8d5` | plan: decisiones 2026-11-28 (2): promesa, VM nivel 2, CSPRNG en A, documentación a RFC auditables, SemVer c… |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| (este cambio) | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
