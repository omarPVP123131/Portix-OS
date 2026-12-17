# RFC-0006 · Núcleo sin paradas provocadas desde usuario

- **Estado:** Aprobada (2026-12-07: escalera reenvío → NMI → aislar; lints primero en lo alcanzable desde usuario; fuzzer 5 min por push y 60 cada noche)
- **Etapa:** B
- **Depende de:** RFC-0002 (texto de la promesa)
- **Tickets:** T-060 … T-066, T-143, T-225, T-240 … T-244, T-251
- **Sustituye / absorbe:** `DISENO_NUCLEO.md` §2.1, principios 2–3, fase 0
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-07

## Resumen

Ningún programa puede parar el núcleo. Para eso: copias de usuario recuperables, `UserPtr`, montón falible, escalera ante shootdowns sin acuse (reenvío → NMI → aislar), lints sin pánico y fuzzer en la CI.

## Problema

Medido sobre `87c13d1` (83 876 líneas en `kernel/src`). Viene de `DISENO_NUCLEO.md` §2.1, absorbido
íntegro aquí con T-052.

| Vía de parada | Cuántas |
|---|---|
| `panic!` explícito | 9: 5 por shootdown sin acuse (uno añadido en la 2.2.0 sin preguntar), OOM del montón, RAMFS sin montar, 2 en la macro de aserción |
| `unwrap`/`expect` | 12 / 3 |
| `assert!` fuera de pruebas | 62 |
| Indexado con rango que puede salirse | ~1 400 |
| Montón agotado | siempre pánico |
| Fallo de página del núcleo sobre memoria de usuario no resoluble | parada (`halt_loop`); copias de usuario que **validan y luego copian**, sin tabla de excepciones |
| Accesos directos a memoria de usuario fuera de las rutinas de copia | 77 `from_raw_parts` |

| `unsafe` | 1 163 (55 `static mut`): `drivers` 281, `process` 229, `syscall` 203, `arch` 147, `mem` 124, `fs` 2 |

Release no lleva `overflow-checks`. Un desbordamiento aritmético no para el núcleo, pero el valor
da la vuelta sin aviso, lo que provoca errores lógicos y de seguridad.

Hoy el cerrojo grande tapa la carrera «otro hilo desmapea entre la validación y la copia».
Cada syscall que lo deja la abre.

## Propuesta

1. **Copias de usuario recuperables.** Una tabla de excepciones (dirección de la instrucción
   que puede fallar → dirección de recuperación): un fallo dentro de una copia devuelve
   `EFAULT` en vez de parar el núcleo.
2. **`UserPtr<T>` / `UserSlice`**, tipos que no se pueden desreferenciar, solo `leer()`/`escribir()` → `Result`.
   El compilador impide el «validar y luego usar». Linux solo tiene la anotación `__user` de `sparse`.
3. **Montón falible en el camino de las syscalls** (`try_reserve`, `Box::try_new`): `ENOMEM`, no pánico.
4. **Shootdown sin acuse → escalera de recuperación** (ver «Shootdown sin acuse: investigación»
   abajo). Se quitan los 5 `panic!` de `mem/paging.rs`.
5. **Sin vías de pánico alcanzables:** `deny(clippy::unwrap_used, expect_used, panic,
   indexing_slicing)` por módulo a medida que se limpia (`syscall/` y `mem/` primero); las
   invariantes internas pasan a `debug_assert!` + vía de error.
6. **Fuzzer de syscalls en la CI:** procesos con hilos que desmapean mientras otros hacen
   syscalls con punteros al límite; N minutos por commit; criterio: cero paradas.

## Shootdown sin acuse: investigación y propuesta (pregunta 1)

**Hoy** (`arch/smp.rs:589`, `mem/paging.rs:174/233/262/296/2067`): `tlb_shootdown()` difunde la
IPI y reenvía hasta 16 rondas; si una CPU no acusa, quien llama hace `panic!` para no reutilizar
un marco que esa CPU aún podría traducir.

**Qué hacen otros:**

- **Linux** no tiene plazo: espera indefinidamente. Con `CONFIG_CSD_LOCK_WAIT_DEBUG`, a los 5 s
  avisa («non-responsive CSD lock»), saca la pila de la CPU y **reenvía la IPI**, lo que
  «desbloquea el cuelgue». Se ha visto sobre todo en invitados de KVM/Xen y sin causa raíz conocida
  (LKML, parche de Jürgen Groß, 2021; Paul McKenney, 2020; `smp.csd_lock_timeout`, RHEL 9.2).
  Es decir: el sistema se congela en vez de pararse, y el arreglo práctico es reintentar.
- **Reiniciar la CPU con INIT**, que en teoría vacía su TLB: no sirve como garantía. Hay
  CPU Intel que no invalidan la TLB al recibir INIT (OSDev), y además la CPU puede tener cerrojos
  tomados que nadie liberaría.
- **Causa más probable en Portix:** una CPU girando con IF=0 esperando un cerrojo cuyo dueño
  espera el acuse (la familia de interbloqueos de la 2.2.0). Una IPI normal no la interrumpe; una
  **NMI sí**, porque no se puede enmascarar.

**Propuesta: escalera con tres peldaños, sin parada en ningún caso.**

| Peldaño | Cuándo | Qué hace | Coste |
|---|---|---|---|
| 1. Reenvío | ya existe (16 rondas) | reenvía la IPI a las que no acusaron | nada nuevo |
| 2. NMI | tras ~10 ms sin acuse | NMI solo a esas CPU; su manejador **solo** recarga CR3 (o `invlpg`) y acusa: no toma cerrojos ni reserva memoria | un manejador de NMI mínimo |
| 3. Aislar la CPU | tras ~1 s sin acuse | la CPU queda **sospechosa**: sale del planificador; los marcos y tablas pendientes van a una **cuarentena por generación**; se registra en `dmesg` y `/proc/portix/tlb` con su estado | memoria retenida mientras dure |

Dos piezas hacen seguro el peldaño 3 sin perder memoria para siempre:

- **Generación de TLB.** Hay un contador global que sube con cada shootdown. Cada CPU guarda la
  última que aplicó y, **antes de volver a Ring 3** o de cambiar de espacio, la compara: si va
  atrasada, vacía su TLB entera. Una CPU que «despierte» tarde nunca usa una traducción vieja. El
  coste es una comparación por vuelta a usuario.
- **Cuarentena que se vacía sola.** Los marcos retenidos llevan la generación en que se
  liberaron. Cuando la CPU sospechosa acusa (por el peldaño 2 o al despertar), se liberan y la CPU
  vuelve al planificador. Si no despierta nunca, la pérdida es acotada y visible.

**Ventajas:** cumple la promesa (ni pánico ni congelación). Recupera el caso más probable
(IF=0) en milisegundos y sin perder nada. La generación de TLB sirve también después para
**diferir** invalidaciones (menos IPI, RFC-0008/etapa D).

**Desventajas y límites:** si la CPU sospechosa tenía un cerrojo del núcleo, lo que dependa de él
se queda esperando: el sistema sigue, pero degradado. Por eso cada cerrojo registra la CPU dueña y
el registro lo muestra. Si la que no responde es la CPU de arranque (BSP), no se puede sacar del
planificador de la misma forma, pero la cuarentena y la generación siguen valiendo. Es más
código en una zona delicada, así que requiere su prueba (`portix_tlb_fault_test` ya existe para
simular el fallo).

**Alternativas descartadas:** parada controlada (incumple la promesa), esperar indefinidamente
como Linux (congela el sistema), INIT a la CPU (no garantiza vaciar la TLB y deja cerrojos huérfanos).

## Alternativas consideradas

- *Atrapar el pánico y matar solo al proceso:* con `panic = "abort"` y sin desenrollado no
  es seguro (cerrojos tomados, estado a medias). Se descarta.

## Lo que NO se copia de Linux

Linux usa `BUG_ON`/`oops` como parada y una tabla de excepciones escrita a mano en C. Aquí
la tabla la genera una macro y los tipos impiden saltársela.

## Preguntas para el usuario

1. ¿Se aprueba la escalera reenvío → NMI → aislar la CPU con cuarentena por generación?
   (El usuario pidió el 2026-12-07 investigar la opción con más ventajas y menos desventajas.)
2. Los ~1 400 indexados: ¿regla estricta (`indexing_slicing` denegado en todo el núcleo,
   mucho trabajo) o solo en el código que toca datos de usuario?
3. ¿Cuántos minutos de fuzzer por push son aceptables en la CI?

## Decisiones

- **2026-12-07 · Pregunta 1 → escalera aprobada:** reenvío (existe) → NMI a las CPU que no acusan → aislar la
  CPU con cuarentena por generación y vaciado obligatorio de la TLB antes de volver a Ring 3 (T-063).
- **2026-12-07 · Pregunta 2 → primero lo alcanzable desde usuario:** `deny(clippy::indexing_slicing, unwrap_used,
  expect_used, panic)` en `syscall/`, `mem/`, `fs/` (VFS) y los drivers que reciben datos de usuario en la
  etapa B (T-064). El resto del núcleo, en la etapa D al reorganizarlo (T-143).
- **2026-12-07 · Pregunta 3 → fuzzer 5 min por push y 60 min cada noche;** criterio: cero paradas (T-065).
- **2026-12-15 · El fuzzer se adelanta a la etapa 0 para medir (decisión del usuario).** T-225 lo pone
  a correr ya e informa cada parada con su semilla; cada una va a un ticket. Exigir cero paradas
  sigue siendo el criterio de T-065, al cerrar la etapa B.
- **2026-12-16 · Primeras medidas del fuzzer (T-225).** En 3 minutos paró los 7 arranques, todos
  por la misma causa: `mincore` reservaba en el montón del núcleo lo que pedía el usuario (T-240).
  Arreglado eso, en 5 minutos (1,9 millones de llamadas) quedó una parada: `sendto` de 2 GiB, del
  mismo patrón, que también tenían `write` y `recvfrom` sobre sockets y `fallocate` (T-241). Es la
  vía «montón agotado» de la tabla del Problema; el montón falible de T-062 la cierra para todo
  el núcleo, y mientras tanto cada sitio que encuentre el fuzzer se acota. La prueba de T-241 destapó
  además que `realloc` no llevaba bien las cuentas del montón al crecer en el sitio ni al encoger
  (T-242): con `bytes_en_uso` por debajo de cero, `monticulo_con_margen` niega marcos que sí hay, y
  contando de menos dejaría a los programas agotar el montón del núcleo.
- **2026-12-16 · Hallazgo de T-224 (documentar cada `unsafe`).** Al justificar el
  `copy_nonoverlapping` de `mremap` entre direcciones de usuario no había nada que lo hiciera
  correcto: con `MREMAP_MAYMOVE` y un hueco en el origen era un fallo de página en el núcleo, que
  lo paraba (T-243). Es la vía «fallo de página del núcleo sobre memoria de usuario no resoluble» y
  «accesos directos fuera de las rutinas de copia» de la tabla del Problema; `UserPtr`/`UserSlice`
  (T-061) la cierran para todo el núcleo.
- **2026-12-16 · Informe del usuario sobre la ISO.** «En modo ISO el núcleo entra en pánico por
  cualquier cosa.» Reproducido: la primera orden externa (`calc_rust 2 + 3`) deja el núcleo en un
  fallo de página en bucle sobre `isr_14`, que no está mapeado en el `CR3` del proceso nuevo, y la
  suite rápida sobre la ISO da `#GP` en el `iretq` de `irq0_handler` y en `process_exit`. El disco
  del mismo commit pasa. Bisección con las ISO publicadas: la alpha.13 funciona y la alpha.14
  (raíz comprimida, T-239) ya falla. Es T-244, con P0; evidencia en
  [`docs/evidencias/informe-iso/hallazgo.md`](../../evidencias/informe-iso/hallazgo.md).
- **2026-12-16 · Causa de T-244: la pila de núcleo desbordada.** Descomprimir un trozo de la raíz
  pedía 31 KiB de pila (las tablas de `zstd.rs` iban por valor) en la pila de núcleo del proceso,
  que mide 16 KiB, sale del montón y no tiene guarda: debajo estaba su PML4, que quedó pisado con
  marcos de interrupción, y desde ahí cada fallo de página provocaba otro. Es la vía «desbordamiento
  de pila del núcleo» que esta RFC quiere convertir en un fallo con nombre. Las tablas pasan al
  montón y el build vigila la ruta (`scripts/stack_frames.py`); la página de guarda y el presupuesto
  de todas las llamadas al sistema, que ya llegan a unos 14 KiB, son T-251.
- **2026-12-16 · T-251: el desbordamiento de la pila de núcleo ya es un fallo con nombre.** Cada
  pila de núcleo es un bloque de 32 KiB con una página de guarda no presente en su base y 28 KiB
  utilizables (`process/kernel_stack.rs`). Tocar la guarda da `#DF` en su pila IST1, que escribe
  `[PILA-DESBORDADA]` con CR2, RSP y RIP antes de parar: sin memoria pisada. Hacía falta además
  activar las sondas de pila del objetivo, que no estaban, para que un marco grande no se salte la
  guarda. `build.py` falla si una llamada al sistema con un `#PF` encima no cabe en los 28 KiB.
  Prueba: una arrancada aparte desborda a propósito la pila de un proceso y debe acabar en su
  guarda (pasa con el disco y con la ISO; falla con la ISO de la alpha.16).

## Criterio de aceptación

Fuzzer en la CI sin paradas; lints activos en `syscall/` y `mem/`; prueba de la carrera
munmap-contra-copia que hoy (sin cerrojo grande) pararía el núcleo y después devuelve `EFAULT`.

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; absorbe la auditoría completa de `DISENO_NUCLEO.md` §2.1 (T-052) |
| `de51ac1` | T-225 hecho: fuzzer de syscalls (modo estrés de `portix-fuzz`, `scripts/fuzz_syscalls.py`, trabajo `fuzz` de la CI) que informa cada parada con su semilla; sus hallazgos, arreglados con una prueba que falla antes: `mincore` (T-240), sockets y `fallocate` (T-241) reservaban la longitud del usuario, y `realloc` llevaba mal las cuentas del montón (T-242); 5 minutos sin paradas (2 063 023 llamadas en local, 3 186 354 en la CI); certificado 3183/3183/0 en la run 49893800178 |
| `85d27e2` | T-243 hecho (hallazgo de T-224): `mremap` con `MREMAP_MAYMOVE` y un hueco en el origen paraba el núcleo; ahora EFAULT, con la fase 6 de `portix-fuzz`; certificado 3183/3183/0 en la run 49923784701 |
| `0214610` | T-244 hecho (informe del usuario): la ISO se caía al ejecutar programas desde la alpha.14; la descompresión zstd de la raíz pedía 31 KiB en la pila de núcleo del proceso (16 KiB) y pisaba su PML4; las tablas pasan al montón y `build.py` falla si la ruta pasa de 6 KiB; certificado en la 2.2.0-alpha.17, 3185/3185/0 en la run 49975020324 (`99f93af`) |
| `a024834` | T-251 hecho (hallazgo de T-244): las pilas de núcleo de los procesos tienen página de guarda (`process/kernel_stack.rs`) y el build tiene presupuesto de pila; un desbordamiento acaba con CR2 en la guarda en vez de pisar el bloque vecino; certificado en la 2.2.0-alpha.17, 3185/3185/0 en la run 49975020324 (`99f93af`) |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
