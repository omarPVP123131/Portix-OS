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
| [`../DISENO_NUCLEO.md`](../historico/DISENO_NUCLEO.md) | auditoría del núcleo (pánicos, `unsafe`, protecciones); se absorbe en RFC-0006/0007/0008 |

## 1. Dirección

*(RFC-0002. **Decidido:** arquitectura **híbrida**: núcleo con memoria, procesos, VFS y planificador;
drivers, servicios arriesgados y escritorio en Ring 3, reiniciables. Texto de la promesa aprobado.
«Compatible total» incluye una VM de nivel 2 opcional; la cifra de LTP mide solo la capa propia.
Para quién primero: desarrolladores, luego usuarios de servidor, con capas desacopladas mínimas.
El titular de abajo sigue como propuesta de redacción.)*

> **Portix: núcleo propio en Rust que ejecuta software de Linux sin modificar y lo hace
> más seguro que en Linux, con su propia ABI para lo que Linux no da.**

**La promesa:** ningún programa, con o sin privilegios, puede detener el núcleo ni tocar
memoria que no sea suya. Un error es un código de error o la muerte de ese proceso, nunca una
pantalla roja.

**Compatible, no una copia:** la ABI de Linux es una capa en la frontera. Por dentro hay
objetos, concurrencia y seguridad propios (semántica propia; la de Linux se garantiza en la
frontera, RFC-0012). Lo que se copie de Linux se copia por una razón escrita en una RFC, no por defecto.

**Lo propio, decidido:**
- Reclamación sin cerrojos «generaciones con publicación al aviso», en lugar de RCU (RFC-0008).
- Escalera ante shootdowns sin acuse (RFC-0006).
- ABI nativa con permisos por recurso primero (RFC-0009).
- Lo que no viene del sistema corre aislado por defecto (RFC-0010).
- Cambio en caliente en tres niveles, con copias A/B (RFC-0023).

## 2. Reglas de trabajo

Aprobadas (RFC-0001):

1. **El usuario decide el diseño y la dirección; el agente propone.** El agente pregunta ante toda
   decisión de arquitectura, ABI, seguridad, prioridades o «qué se copia de Linux», y ante
   cualquier desvío de una RFC aprobada que aparezca al implementar (un `panic!`, un atajo, una
   excepción). La implementación de lo aprobado no se pregunta.
2. **RFC para decidir, tickets para ejecutar.** Ningún trabajo sin ticket y ningún ticket ejecutable sin RFC aprobada.
3. **El repo es la fuente de verdad**; Sheets es el tablero.
4. Informes en español que terminan con opciones. Los commits que certifican llevan
   `[full suite]`, con la identidad del usuario.

Aprobada (RFC-0003):

5. **Estabilizar es la condición de cierre de cada etapa:** suite completa certificada, fuzzer sin
   paradas (desde T-065) y línea base sin retrocesos.

Aprobada (RFC-0011):

6. **Una fuente de verdad por dato**, cabecera de estado en cada documento y sin diarios de
   sesión como documentos.

## 3. Etapas

*(RFC-0003, aprobada: orden A → F; lo de producto espera a que cierre B.)*

| Etapa | Qué | RFC | Tickets | Estado |
|---|---|---|---|---|
| **0. Plan** | plan, RFC, tickets, auditoría y orden de la documentación | 0001, 0011, 0013, 0014, 0024, 0025 | T-050…T-055, T-097…T-100, T-103…T-110, T-134, T-135, T-140…T-142, T-148, T-150, T-151, T-154, T-158 … T-167, T-170 … T-175, T-177 … T-193, T-206 … T-211, T-090, T-096, T-214, T-216, T-217, T-218, T-219 … T-225, T-232, T-235 … T-247, T-251, T-254 … T-258 | en curso: decisiones cerradas; hechos T-050…T-055, T-097…T-100, T-103, T-104, T-107, T-108, T-110, T-134, T-135, T-140…T-142, T-148 y T-159…T-165, T-167, T-171, T-173, T-106, T-178, T-179, T-109, T-151, T-172, T-175, T-174, T-187, T-189, T-186, T-191, T-150, T-154, T-158, T-181, T-185, T-190, T-193, T-207, T-210, T-211, T-090, T-209, T-096, T-218, T-214, T-216, T-219, T-220, T-221, T-223, T-188, T-222, T-217, T-235, T-180, T-232 (preversiones), T-236 … T-239 (el tamaño de la ISO), T-225 (el fuzzer), T-240 … T-242 (sus hallazgos), T-224 (`// SAFETY:` en `syscall/` y `mem/`, la última preocupación del 2026-12-15) y T-243 (su hallazgo), T-244 (P0: la ISO se caía al ejecutar programas desde la alpha.14, informe del usuario; era la pila de núcleo desbordada al descomprimir la raíz), T-245 (la CI ejecuta la suite rápida sobre la ISO), T-246 (el runner no se cuelga tras una excepción) y T-251 (página de guarda en las pilas de núcleo), hallazgos de T-244, T-166 (el pid 1 corre y recoge a los huérfanos, hallazgo de T-162) y T-254 (un `rt_sigsuspend` rebobinado ya no se repite tras el manejador, hallazgo de T-105), T-255 (una espera de señal en el núcleo ya no roba las cesiones de `sched_yield`, hallazgo de T-176), T-256 (el profiler muestrea en todas las CPU, hallazgo de la CI), T-247 (un solo dueño del teclado, informe del usuario), y T-170 (xattr por inodo con la regla de Linux, hallazgo de T-163), T-177 (`pkg` falla si no escribe su base de datos, hallazgo de T-106), T-206 (la autocomprobación del VFS lee la tabla de montajes, hallazgo de T-158) y T-208 (`PR_SET_CHILD_SUBREAPER`, hallazgo de T-190); T-105 (las 1618 `PENDIENTE` y `RESUMEN-DE-EPOCA` de `test_posix`, borradas o convertidas en seis lotes) T-192 (cada sistema de `PREREQUISITES.md` lo construye la CI o se retira, hallazgo de T-150), T-257 (`stat` sigue los enlaces de ramfs, hallazgo de T-170) y T-258 (`/api/uptime` de verdad, hallazgo de T-105): la limpieza de la etapa 0 está cerrada y sigue el escritorio; T-182…T-184, hallazgos de T-109 y T-151, pasan al producto |
| **A. Cerrar agujeros** | llamadas privilegiadas (solo root), ABI por proceso (frontera en `strict` desde T-283), aleatoriedad segura | 0004, 0005, 0007, 0014 | T-056…T-059, T-091, T-152, T-153, T-156, T-157, T-253, T-283 | cerrada con 3335/3335/0 (run 52423197424); T-056 y T-057 adelantados y hechos (excepción aprobada: el agujero de seguridad va tras los bloques 1 y 2 de la etapa 0); hechos T-059 (CSPRNG) y T-058 (personalidad por proceso en `watch`); hecho T-283 (frontera en `strict` por defecto); hechos T-153 (credenciales que fallan cerrado: sin proceso no hay root) y T-157 (`setpriority`/`getpriority` por pid/pgid/uid con cruce uid/euid), TEST 5037; hechos también T-152 (`setuid`/`setgid` de Linux, TEST 5038), T-156 (plazos abstime que siguen los saltos de la hora, TEST 5040), T-253 (DNS con id/puerto del CSPRNG y respuesta validada, TEST 5041) y T-091 (`sysret` confirmado con KVM en AMD: `gs_invalid: 0` en cada suite completa) |
| **B. Sin paradas** | copias recuperables, `UserPtr`, sin pánicos, fuzzer | 0006, 0014, 0024 | T-060…T-066, T-092…T-095, T-101, T-155, T-176, T-215, T-252 | aprobado, en espera |
| **C. Protecciones** | SMEP/SMAP/UMIP, W^X, guardas, ASLR, línea base honesta | 0007 | T-067…T-072, T-124, T-133, T-147 | aprobado, en espera |
| **D. Optimización por diseño** | objetos, cerrojo por VMA, reclamación propia; fin del cerrojo grande; diseño de componentes intercambiables | 0008, 0013, 0017, 0023 | T-073…T-075, T-077, T-080…T-089, T-102, T-143, T-204, T-212, T-213 (T-090 pasó a la etapa 0) | aprobado, en espera |
| **E. Lo propio** | ABI nativa nueva (permisos por recurso primero), concesión de dispositivos, aislar por defecto, `pxc`, drivers en Ring 3 reemplazables en caliente, A/B | 0004, 0009, 0010, 0020, 0021, 0023 | T-078, T-079, T-201, T-139, T-131, T-008, T-009, T-144, T-145, T-205 | aprobado, en espera |
| **F. Estabilizar a fondo** | dos ABI en armonía, LTP, distribuciones, hardware físico | 0012, 0019, 0022, 0023 | T-118…T-121, T-128…T-130, T-195…T-200, T-202, T-203, T-007, T-032, T-132, T-146 | aprobado, en espera |
| **R. Orden del código** | nombres del código en inglés, ficheros partidos en módulos con una responsabilidad, comprobador de nombres y de tamaño; después, adelantar la arquitectura (D y E) | 0026 | T-259 … T-273, T-280 … T-282, T-284, T-288, T-289, T-076 | **en curso** (2026-12-19, decisión del usuario): va antes de A–F y del producto; un ticket P1 por zona con la suite completa en cada uno |
| **Producto** | escritorio único, DOOM, perfiles, escritorios de Linux | 0015…0018 | T-111…T-117, T-122, T-123, T-006, T-125…T-127, T-194, T-226 … T-231, T-182 … T-184, T-234, T-248 … T-250 | aprobado; T-226 (DOOM de Debian) adelantado; escritorio (`portix-wm`) y DOOM, justo después de las preocupaciones de la etapa 0; hechos T-111 (`portix-wm` iguala al escritorio del núcleo) y T-112 (`init` lo abre y el núcleo solo tiene la consola de texto); el resto, al cerrar B |

## 4. RFC

| RFC | Título | Estado | Etapa |
|---|---|---|---|
| [0001](rfc/RFC-0001-gobierno.md) | Gobierno del proyecto | **Aprobada** | continua |
| [0002](rfc/RFC-0002-identidad-y-promesa.md) | Identidad: compatible con Linux, no una copia | **Aprobada** | continua |
| [0003](rfc/RFC-0003-orden-de-trabajo.md) | Orden de trabajo A–F | **Aprobada** | 0 |
| [0004](rfc/RFC-0004-llamadas-privilegiadas.md) | Llamadas privilegiadas de la ABI nativa (urgente) | **Aprobada** (a ahora, c después) | A, E |
| [0005](rfc/RFC-0005-personalidad-por-proceso.md) | ABI decidida por proceso | **Aprobada** (etapa A; `strict` desde T-283) | A |
| [0006](rfc/RFC-0006-sin-paradas.md) | Núcleo sin paradas desde usuario | **Aprobada** | B |
| [0007](rfc/RFC-0007-protecciones.md) | Protecciones por defecto | **Aprobada** | A, C |
| [0008](rfc/RFC-0008-objetos-y-concurrencia.md) | Objetos y concurrencia | **Aprobada** (reclamación propia) | D |
| [0009](rfc/RFC-0009-abi-nativa.md) | ABI nativa: qué ventaja da | **Aprobada** (dirección) | E |
| [0010](rfc/RFC-0010-aislar-programas-linux.md) | Aislar programas de Linux | **Aprobada** | E |
| [0011](rfc/RFC-0011-documentacion.md) | Documentación: una fuente de verdad | **Aprobada** | 0 |
| [0012](rfc/RFC-0012-modelo-dos-abis.md) | Modelo de dos ABI | **Aprobada** (revisada) | A, F |
| [0013](rfc/RFC-0013-rapido-y-medido.md) | Rápido y ligero, siempre medido | **Aprobada** (revisada) | D |
| [0014](rfc/RFC-0014-version-2-2-0.md) | 2.2.0: sin nada falso, estable y medido | Aprobada (en curso) | 0, A, B |
| [0015](rfc/RFC-0015-escritorio-unico.md) | Escritorio único | **Aprobada** (revisada) | producto |
| [0016](rfc/RFC-0016-doom.md) | DOOM de verdad | Aprobada | producto |
| [0017](rfc/RFC-0017-perfiles.md) | Perfiles y consumo mínimo | Aprobada | producto |
| [0018](rfc/RFC-0018-escritorios-linux.md) | Escritorios de Linux | Aprobada | producto |
| [0019](rfc/RFC-0019-compatibilidad-medida.md) | Compatibilidad medida y distribuciones | Aprobada (dirección) | F |
| [0020](rfc/RFC-0020-pxc.md) | Lenguaje propio y `pxc` | Aprobada (dirección) | E, F |
| [0021](rfc/RFC-0021-rasgos-de-identidad.md) | Drivers reiniciables, A/B, Wine | Aprobada (revisada) | E, F |
| [0022](rfc/RFC-0022-hardware-fisico.md) | Hardware físico | Aprobada (dirección) | F |
| [0023](rfc/RFC-0023-cambio-en-caliente.md) | Cambiar partes del sistema en caliente | **Aprobada** | C, E, F |
| [0024](rfc/RFC-0024-reglas-de-ingenieria.md) | Reglas de ingeniería: qué se exige a cada cambio | **Aprobada** | continua |
| [0025](rfc/RFC-0025-credenciales.md) | Credenciales en las llamadas que actúan sobre otros (urgente) | **Aprobada** | 0 |
| [0026](rfc/RFC-0026-orden-del-codigo.md) | Orden del código: nombres en inglés, módulos pequeños y después la arquitectura | **Aprobada** | R |
| [0027](rfc/RFC-0027-sistema-diario.md) | Sistema diario en escritorio: persistencia, kit de apps y hardware reconocible | **Aprobada** | producto |
| [0028](rfc/RFC-0028-entorno-de-desarrollo.md) | Entorno de desarrollo en Portix: toolchain llave en mano y compatibilidad medida | **Aprobada** | producto |

**Tickets:** 253 en [`TICKETS.md`](TICKETS.md): 150 hechos, 14 listos, 86 en espera de su etapa,
3 del usuario y ninguno bloqueado (las 28 RFC están aprobadas).

## 5. Decisiones

### Tomadas

| Fecha | Decisión | RFC | Desbloquea |
|---|---|---|---|
| 2026-12-06 | Llamadas privilegiadas: solo root ahora; concesión explícita por proceso después (ni root sin ella) | 0004 | T-056, T-057; T-139 en E |
| 2026-12-06 | Arquitectura híbrida | 0002 | 0015, 0021, 0008 |
| 2026-12-06 | Orden A → F; producto después de B | 0003 | todas las etapas |
| 2026-12-06 | ABI por proceso adelantada a la etapa A, en modo `watch` | 0005 | T-058 |
| 2026-12-06 | Texto de la promesa tal cual («ningún programa… nunca una pantalla roja») | 0002 | readme, sitio, T-053 |
| 2026-12-06 | «Compatible total» incluye la VM de nivel 2 (opcional); la cifra de LTP mide solo la capa propia | 0002 | T-130 en F |
| 2026-12-06 | Generador aleatorio seguro en la etapa A | 0007 | T-059 |
| 2026-12-06 | Documentación: tabla de la auditoría tal cual, mover archivados, `readme.md` corto, decisiones sueltas a RFC auditables (plantilla v2) | 0011 | T-052…T-054, T-140, T-141 |
| 2026-12-06 | Versiones: SemVer con significado fijo (menor = etapa cerrada) y freno en `bump_version.py` | 0003 | T-142, `ROADMAP.md` |
| 2026-12-07 | Fechas: tu calendario desde ahora; nota del desfase en lo viejo, sin reescribir git | 0001 | T-055 |
| 2026-12-07 | Para quién: desarrolladores, luego servidores, con capas desacopladas mínimas | 0002 | 0017 |
| 2026-12-07 | Shootdown sin acuse: escalera reenvío → NMI → aislar la CPU, con cuarentena por generación | 0006 | T-063 |
| 2026-12-07 | Lints sin pánico: primero lo alcanzable desde usuario (B), el resto en D | 0006 | T-064, T-143 |
| 2026-12-07 | Fuzzer: 5 min por push y 60 min cada noche | 0006 | T-065 |
| 2026-12-07 | Mitigaciones siempre activas donde la CPU es vulnerable, sin interruptor | 0007 | T-067…T-072 |
| 2026-12-07 | Lo hecho sin cerrojo grande en la 2.2.0 se mantiene | 0008 | T-066 |
| 2026-12-07 | Reclamación propia «generaciones con publicación al aviso», no RCU | 0008 | T-075 |
| 2026-12-07 | ABI nativa: las 6 ideas, primero permisos por recurso; la vieja y los duplicados de GNU se retiran en la 3.0.0 | 0009 | T-078, T-144 |
| 2026-12-07 | Aislado por defecto lo que no viene del sistema | 0010 | T-079 |
| 2026-12-07 | `MODELO_DOS_ABIS` §5.1: semántica propia por dentro, la de Linux en la frontera | 0012 | — |
| 2026-12-07 | Cambio en caliente en tres niveles con copias A/B; módulos actuales solo root hasta C, luego firmados | 0023 | T-145…T-147 |
| 2026-12-07 | `ROADMAP.md` escrito a mano y comprobado; comprobador semántico de los `.md`; el tablero guarda un historial en vez de copias del Excel | 0011 | T-148 |
| 2026-12-07 | Prioridad: lo rápido de la etapa 0 y sus decisiones, después el agujero de seguridad (T-056/T-057) y después la limpieza larga de la etapa 0 | 0003 | T-056, T-057 |
| 2026-12-07 | `losetup` y dispositivos loop retirados; si hacen falta, con RFC propia | 0014 | T-098 |
| 2026-12-07 | `mkfs`, `fdisk` y `git` propios se quedan avisando y se retiran con T-144, cuando los de Debian estén probados dentro de Portix | 0009 | T-099, T-100, T-149 |
| 2026-12-07 | «Cliente externo» de `portix-wm` retirado; el editor que guarda va con el producto | 0014 | T-107, T-111 |
| 2026-12-07 | `rescue_console.rs` borrado; la consola de texto se diseña con T-112 | 0014 | T-110 |
| 2026-12-07 | Decisiones sueltas de la referencia: las coherentes con el plan se registran como «aprobada antes del plan»; las que chocan quedan como pregunta sin aplicar | 0011 | T-140 |
| 2026-12-07 | Aplicada la regla de T-140: reglas de código a RFC-0024, de publicación a RFC-0003 y del escritorio a RFC-0015; repetir el tag y cuatro reglas de código, a pregunta | 0024, 0003, 0015 | T-150, T-151 |
| 2026-12-07 | Tras T-056/T-057: los programas gráficos propios necesitan root hasta T-139; `setuid`/`setgid` de Linux y `current_euid()` que falla cerrado, en la etapa A; `REG_IRQ` limitado al proceso concedido en T-139; T-105 cubre `PENDIENTE` y `RESUMEN-DE-EPOCA`, y las `SIN-SUSTRATO` se reparten en tickets por subsistema | 0004, 0012, 0014 | T-152, T-153, T-154, T-105, T-139 |
| 2026-12-07 | Stubs nativos (T-103): reloj real solo root y también en la ABI Linux; `pivot_root`, `move_mount`, `capset`, `set/get_thread_area`, `ustat` y `lookup_dcookie` retiradas con ENOSYS; `statmount`/`listmount` reales; SCHED_OTHER real y tiempo real con EPERM; un solo nombre de dominio; que el nice pese en el reparto, en la etapa B | 0014 | T-103, T-155 |
| 2026-12-07 | Tras T-103: un puntero nulo en `sched_getparam`/`sched_getattr`/`sched_setattr` da EINVAL como Linux; los temporizadores de hora absoluta siguen los cambios de hora; `setpriority` solo sobre procesos propios o con root; `mountinfo` con los ids reales de la tabla de montajes | 0014, 0004 | T-156, T-157, T-158 |
| 2026-12-07 | Credenciales (hallazgo de T-104): `ptrace` solo sobre descendientes o con root, `POKE` en copia privada, `mount`/`umount2` solo root con `ENODEV`, `kill` con la regla de Linux y el pid 1 protegido, `sethostname` solo root, `pidfd_getfd`/`kcmp` con la regla de `ptrace`, e inventario de todas las llamadas con privilegio; urgente, tras T-104 y antes de T-106 | 0025 | T-159 … T-163 |
| 2026-12-08 | Tras T-163: T-164 antes que T-165 y T-167 justo después; atributos extendidos por inodo con la regla de Linux; teclado y ratón solo root ya, afinado después con T-139; `utimensat`/`utimes`, `prlimit64`/`setrlimit` y `fchown` de verdad y el resto de T-172 con error honesto; `SYS_SEND` con la regla de `kill` en la etapa 0 | 0025, 0004, 0014 | T-164, T-165, T-167, T-170…T-173 |
| 2026-12-11 | Revisión de la referencia (T-150): la convención de commits es la que se usa («T-NNN: …», `[full suite]`); las secciones de `PREREQUISITES.md` fuera de Debian/Ubuntu quedan «sin probar» y T-192 las prueba o las retira; `STORAGE.md` se archiva y T-193 escribe uno nuevo; `compilar.sh` pasa de busybox a bash; el escritorio en modos distintos de 1024×768 es T-194 | 0011, 0015 | T-150, T-192, T-193, T-194 |
| 2026-12-11 | Las 867 `SIN-SUSTRATO` de `test_posix` (T-154): las 461 que llaman a una syscall sin brazo y las 109 genéricas que encajan en un ticket del plan llevan su ticket en el mensaje (`SIN-SUSTRATO (T-NNN):`), con ocho tickets nuevos por familia (T-195…T-202) y, al revisar las retiradas, T-203 (USB) y T-204 (páginas gigantes), más 4609 en T-155 y 4126 a `PENDIENTE`; 269 genéricas sin ticket que las recoja se retiran; 22 con sustrato pasan a `PENDIENTE` (T-105); `check_no_substrate.py` en `check_repo` | 0014, 0019, 0010 | T-154, T-195 … T-202 |
| 2026-12-12 | Una sola tabla de montajes (T-158): `/proc` y `/dev` entran con id propio del mismo contador que los demás, que nunca se reutiliza, y `/proc/self/mountinfo`, `/proc/mounts`, `statmount` y `listmount` salen todos de ella (antes `mountinfo` se inventaba los ids 20, 21…); el número de generación de la tabla va a la ABI nueva, T-205 (RFC-0009, etapa E) | 0014, 0009 | T-158, T-205 |
| 2026-12-12 | Decoraciones, fase 1 (T-181): el servidor Wayland de `portix-wm` y `portix-wl` anuncia `zxdg_decoration_manager_v1` y contesta siempre `server_side`, porque el WM dibuja la barra de toda ventana; Qt6 deja de dibujar la suya. Los clientes que se decoran solos sin negociar (GTK4) son T-182 | 0014 | T-181, T-182 |
| 2026-12-12 | El dispositivo DRM con pruebas que cuentan (T-185): 4052 (`PENDIENTE`) y 4053 y 4054, que estaban como `SIN-SUSTRATO` de T-125 aunque el ioctl de versión y `ADDFB2` existen, pasan a contar con cuatro nuevas (4989 a 4992); que cada una falla si se rompe lo que mide se prueba con un núcleo con un fallo deliberado por prueba | 0014 | T-185, T-125 |
| 2026-12-12 | Las señales y las esperas sin plazo (T-190): una marca de espera interrumpible en el proceso, `kill` solo despierta a las esperas que la llevan; `SYS_RECV`, `waitpid`, la consola y los futex sin plazo, cada uno con su prueba. Los huérfanos, sin init: pasan a `ppid` 0 y se recogen solos (mejor que esperar a un init que recoja); el Zombie como simple registro, con la memoria liberada al salir, es T-207 (P1), y el subreaper, T-208 (P3) | 0025, 0014 | T-190, T-207, T-208 |
| 2026-12-12 | `STORAGE.md` escrito desde el código (T-193): `check_semantics.py` comprueba que cada cita `fichero:línea` de un documento vigente apunta a un fichero y a líneas que existen; `mount(2)` que devuelve 0 sin montar nada se arregla montando de verdad (T-090 pasa de la etapa D a la 0), y NVMe como disco es T-209 (P2) | 0011, 0013, 0014 | T-090, T-209 |
| 2026-12-12 | Un Zombie no retiene memoria (T-207): el espacio se libera al salir y el Zombie guarda su ficha (pid, estado, tiempos, `rusage`, RSS al morir y marcos devueltos, en `/proc/<pid>/status`, lo que Linux pierde); si otra CPU o un hilo siguen sobre el CR3, una cola de pendientes sin espera, también para `process_exit` (fuera la espera de 2 s y la fuga «tablas huérfanas»); `sys_exit_group` de portix-rt, que moría con SIGSEGV, arreglado en el mismo ticket | 0014 | T-207 |
| 2026-12-14 | `SIGKILL` en la vuelta a usuario tras un cambio de contexto (T-210, hallazgo de la CI de T-207): un proceso que sale de cada syscall cediendo la CPU no recibía sus señales; ticket propio P1 y solo `SIGKILL`, que no tiene manejador ni marco que respetar (las demás tocarían `EINTR` y `SA_RESTART`) | 0025 | T-210 |
| 2026-12-14 | Las demás señales en la vuelta a usuario tras un cambio de contexto (T-211, P1, antes de T-090): manejador, terminar e ignorar se entregan ahí; la parada es exacta (`reanudar_en_usuario` devuelve otro marco y el stub cambia a él, como el despachador); las syscalls rebobinadas siguen decidiendo `EINTR` o reinicio al reejecutarse | 0025 | T-211 |
| 2026-12-14 | Diseño de T-090, con alternativas propias donde mejoran a Linux: el núcleo resuelve `UUID=` y `LABEL=` en `mount(2)` (en Linux lo hace mount(8) con libblkid), el motivo de cada fallo se lee en `/proc/self/motivo_montaje` (Linux lo deja en dmesg), las características `ro_compat` desconocidas montan de solo lectura con el motivo en `mountinfo`, `umount2` ocupado dice qué PID lo retiene y el mismo volumen dos veces da `EBUSY`; nodos `/dev/sdX[N]` reales; disco de prueba del runner con mke2fs; vfat sobre dispositivo es T-212 | 0013 | T-090, T-212 |
| 2026-12-14 | Diseño de T-209 (el usuario lo deja a criterio, con la regla de buscar lo propio si mejora a Linux): nombres `nvme<c>n<n>p<N>` de Linux, con menores fijos; un namespace de 4 KiB sirve a una ext2 de 1 KiB porque el driver traduce (en Linux no monta); sondeo como hoy, y MSI-X con colas por CPU a T-213 (P3, etapa D); pruebas: arranque con la raíz en NVMe y `test_posix` | 0013, 0014 | T-209, T-213 |
| 2026-12-14 | Reglas de código de T-140: `// SAFETY:` en lo nuevo y en lo que se toque, con la deuda por etapas; cero avisos con `-D warnings`; C con `-Werror` y el `-std` que ya compila; reglas de C medidas con un script; retiradas confirmadas | 0024 | T-096, T-214 … T-217 |
| 2026-12-14 | Repetir el tag de una versión publicada solo para reconstruir las imágenes del mismo código; un arreglo es un parche | 0003 | `VERSIONADO.md` |
| 2026-12-14 | El pid 1 (`/bin/init`) corre de verdad y recoge huérfanos, en vez de documentarlo como marcador | 0014 | T-166 |
| 2026-12-15 | Primero se cierran las preocupaciones (nightly fijado, línea base, pruebas por tiempo, código que no corre en la CI, `bind` de AF_UNIX, `// SAFETY:` en `syscall/` y `mem/`, fuzzer que mide); después escritorio y DOOM, adelantados al resto de A–F | 0003, 0024, 0006, 0014 | T-219 … T-225 |
| 2026-12-15 | Regla 11: lo que no corre en la CI se borra; `legacy/` se queda como archivo con README | 0024 | T-222 |
| 2026-12-15 | DOOM por los dos caminos: primero `chocolate-doom` de Debian en `portix-wm`, después doomgeneric con `/dev/fb0` | 0016 | T-226, T-114 … T-116 |
| 2026-12-15 | Escritorio por alcance: primero pulir `portix-wm` (fuente, tema, teclado es/latam), después escritorios de Linux | 0015, 0018 | T-227 … T-231 |
| 2026-12-15 | Preversiones: cada ticket certificado sube `2.2.0-alpha.N` y la CI la publica como pre-release con las imágenes; la menor sigue siendo una etapa cerrada | 0003 | T-232 |
| 2026-12-15 | Ajuste de los que chocan: T-188 con T-223; T-182 y T-183 al pulido del escritorio; T-184 con DOOM; T-226 adelantado, instalado dentro con `pkg deb-add` | 0003, 0015, 0016 | T-188, T-182 … T-184, T-226 |
| 2026-12-14 | El aviso del cargador UEFI se corrige y el cargador también compila con `-D warnings` | 0024 | T-218 |
| 2026-12-16 | Regla 12 («regla de oro»): el código en inglés y con prácticas de código limpio; documentación y comentarios en español. Desde T-237 en el código nuevo | 0024 | T-237 |
| 2026-12-16 | Fechas corregidas: no había desfase del reloj, la fecha del agente se quedó en el 2026-11-28; cada fecha escrita a mano pasa a la del commit que la escribió (la de la etiqueta en las preversiones), en America/Mexico_City | 0001 | T-055 |
| 2026-12-19 | Orden del código (etapa R, antes de A–F y del producto): solo los nombres del código pasan al inglés; ficheros partidos en módulos sin cambiar lo que hacen; un ticket P1 por zona con la suite completa; comprobador de nombres en `check_repo`; después, adelantar la arquitectura. Cierra la pregunta 6 de RFC-0024 con (b) y (c) | 0026, 0024 | T-259 … T-273, T-076 |
| 2026-12-21 | Las órdenes que escribe el usuario (programas, órdenes de la consola, subórdenes, `/dev/recuperacion`, valores de configuración) también en inglés; los textos de pantalla siguen en español | 0026 | T-282 |
| 2026-12-21 | Frontera de la ABI: pasa a `strict` cuando T-283 separe los programas de prueba que cruzan a propósito (decisión delegada en el agente) | 0005 | T-283 |
| 2026-12-21 | Orden de la arquitectura (T-273), el mixto: T-139 → T-073 → T-075 → T-074 → T-008 (la red primero) → T-145, todos P1 y adelantados desde D y E. Antes va T-287 (`pthread_create`+`join`, ×338 frente a Alpine) | 0026, 0004, 0008, 0021, 0023 | T-139, T-073, T-075, T-074, T-008, T-145, T-287 |
| 2026-12-22 | Lo que lee una máquina también en inglés: valores de configuración y cómo los nombran los documentos, claves de `/proc`, rótulos de la serie, marcas de los commits y artefactos de la CI (pedido del usuario). Los textos de pantalla y los documentos siguen en español. Orden: T-288 → T-289 → T-287 → la arquitectura | 0026 | T-288, T-289 |
| 2026-12-28 | Dos rutas de producto anotadas en tickets con sus RFC (0027 usuario diario: persistencia T-294 y kit de apps T-295; 0028 entorno de desarrollo: toolchain T-296); la prioridad de trabajo va al tronco común A–C y dentro de la A a T-153 y T-157 | 0027, 0028, 0004 | T-294, T-295, T-296, T-153, T-157 |

### Pendientes

Las de T-140 (RFC-0003, pregunta 4, y RFC-0024, preguntas 1–5) se decidieron el 2026-12-14, y la pregunta 6 de
RFC-0024 (la regla 12 en el código que ya existe), el 2026-12-19 con RFC-0026, y el orden de la arquitectura (T-273), el 2026-12-21. Ninguna abierta.
Las próximas preguntas serán de diseño
concreto: una RFC por idea de la ABI nativa, la firma de módulos, el formato del traspaso de estado…
Cada una se pregunta cuando su etapa se acerque.

## 6. Cómo se mantiene

- Un cambio de estado de un ticket o una RFC se hace **aquí** (en el fichero de la RFC o en
  `TICKETS.md`) en el mismo commit que el trabajo.
- `python3 scripts/plan_board.py` genera `build/tablero/*.csv` desde el repo (`--json` para la API y
  `--check` para validar). Hoja de Sheets: «Portix OS — Tablero del plan», id
  `1KHrrBSgGlwdVTyF0K3ID7cmmd_DrNhgBVnYFpgFDfl4` (pestañas Resumen, Decisiones, RFC, Tickets e Historial, que suma una fila por carga). Se
  regenera desde aquí; no se edita a mano.
- Un ticket nuevo necesita RFC. Si no la hay, primero se escribe la RFC y se pregunta.
