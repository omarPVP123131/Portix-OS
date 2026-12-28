# RFC-0023 · Cambiar partes del sistema en caliente, sin reiniciar

- **Estado:** Aprobada (2026-12-07: tres niveles, con copia A/B de cada versión y vuelta atrás automática; cargador actual solo root hasta la etapa C)
- **Etapa:** E (Ring 3) y F (componentes del núcleo); C (módulos firmados)
- **Depende de:** RFC-0002 (arquitectura híbrida), RFC-0004 (privilegios), RFC-0008 (objetos con interfaz)
- **Tickets:** T-145, T-146, T-147
- **Sustituye / absorbe:** la promesa recordada por el usuario el 2026-12-07 («cambiar partes del kernel en tiempo de ejecución, como un *hot reload*»); T-008 en lo que tiene de reemplazo en caliente; el subsistema `lkm/` actual
- **Creada:** 2026-12-07 (commit `037d2a1`) · **Última revisión:** 2026-12-21

## Resumen

Partes del sistema se cambian en caliente en tres niveles (Ring 3, componentes del núcleo y módulos firmados). Siempre con copia A/B y vuelta atrás automática.

## Problema

El usuario recuerda como promesa del proyecto poder cambiar partes del núcleo mientras corre.
El plan no lo recogía. Lo que hay hoy (medido sobre `a8ed8d5`):

- **Cargador de módulos al estilo Linux:**
  - Qué hay: `kernel/src/lkm/` (497 líneas), `insmod` y `rmmod`, y las syscalls 38/39 y 284 (`init_module`, `delete_module`, `finit_module`).
  - Cómo funciona: carga un ELF reubicable en Ring 0 y resuelve sus símbolos contra el núcleo.
  - Comprobación única: `euid == 0` (`syscall/portix/modules.rs:22`).
  - **No hay firma:** root puede ejecutar cualquier código en Ring 0, igual que el agujero de RFC-0004.
- **El CHANGELOG antiguo (v0.x)** y `BITACORA_HISTORICA.md` anuncian *«Live Kernel Hot-Patching
  con trampolines atómicos y sincronización RCU»*. **No existe en el código.**

## Qué hacen otros

| Sistema | Qué cambia en caliente | Cómo | Límite |
|---|---|---|---|
| Linux | módulos `.ko`; parches de funciones (livepatch/kpatch) | código en Ring 0; trampolines en `ftrace` | un módulo malo tumba el núcleo; livepatch solo para arreglos pequeños, con un modelo de consistencia delicado |
| MINIX 3 | drivers y servidores | procesos en Ring 3 con reencarnación | coste de IPC |
| Theseus (Rust, OSDI 2020) | **componentes del propio núcleo** (planificador, canales, driver de red) | «intercambio de celdas»: carga lo nuevo en un espacio de enlace aparte, verifica las dependencias en los dos sentidos, traslada el estado y cambia todo de golpe; diseñado para minimizar el «estado derramado» entre componentes | proyecto de investigación, sin POSIX |

## Propuesta: tres niveles

1. **Ring 3 (etapa E): reemplazo en caliente de drivers, servicios y escritorio.** Viene de la
   arquitectura híbrida (T-008). Se reinicia o se sustituye la versión de un driver sin reiniciar el sistema. El
   estado imprescindible (configuración de la tarjeta de red, conexiones) se entrega al
   proceso nuevo por un canal con versión.
2. **Núcleo (diseño en la etapa D, código en la F): componentes intercambiables, idea propia
   inspirada en Theseus.** Los subsistemas que RFC-0008 convierte en objetos con interfaz
   (planificador, pila de red, sistemas de ficheros, política de memoria) se escriben como
   **componentes con interfaz versionada y estado separado**:
   - Se carga la versión nueva.
   - Se verifica que cumple la interfaz.
   - Se traslada el estado.
   - Se cambia en un punto de reposo usando la reclamación propia de RFC-0008, porque la versión vieja se libera cuando ya nadie la usa.
   - Si algo falla, se vuelve a la versión anterior.
3. **Módulos sueltos en Ring 0 (lo que hay hoy).** Propuesta:
   - Solo root, como ya está.
   - **Firmados** desde la etapa C.
   - Sustituidos por el nivel 2 cuando exista.
   - Nunca módulos sin firmar.

**Lo que NO se copia de Linux:** `.ko` sin firma con acceso a cualquier símbolo, y *livepatch*
con trampolines sobre funciones sueltas. En Rust no hay ABI estable entre compilaciones, así que
parchear funciones sueltas es frágil. El intercambio por componentes con interfaz encaja con Rust.

## Ventajas y desventajas

- **Ventajas:**
  - Actualizar y arreglar sin reiniciar.
  - Un driver que falla se reemplaza, no tumba el sistema.
  - Encaja con la promesa y con la actualización A/B (T-009).
- **Desventajas:**
  - El nivel 2 obliga a diseñar cada subsistema con estado separado. Por eso se diseña en la etapa D, que es cuando se reorganizan.
  - Traspasar el estado entre versiones requiere pruebas propias (cambiar con carga y volver atrás).
  - Es la pieza más ambiciosa del plan.

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **2026-12-07 · Pregunta 1 → los tres niveles, con copias A/B.** Además (palabras del usuario): «con
  copias A/B, B/A por si meten mano de más, que su sistema no muera jamás». Cómo se aplica:
  - Cada cambio en caliente, ya sea de nivel 1 o de nivel 2, conserva la versión anterior completa (copia A) mientras corre la nueva (B).
  - Si la nueva falla, no pasa su comprobación de salud o el usuario la ha tocado de más, se vuelve **automáticamente** a la anterior sin reiniciar. También funciona al revés (B→A→B).
  - Lo mismo vale para el sistema entero con T-009 (actualización A/B): siempre queda una versión que arranca.
  - Una versión nunca se borra hasta que la siguiente ha demostrado funcionar.
- **2026-12-07 · Pregunta 2 → el cargador actual queda solo para root hasta la etapa C**, coherente con RFC-0004.
  En la C, solo módulos firmados (T-147).
- **2026-12-21 · T-145 adelantado (T-273, decisión del usuario).** Pasa a «Listo» y P1, el último de la
  arquitectura, detrás de T-008 (RFC-0026 §6b).
- **2026-12-28 · Nivel 1 implementado y certificado (T-145).** El relevo lo dispara la syscall 361
  `SYS_NET_DRIVER_REPLACE` (root o consola), sin comando de consola en este corte. El candidato arranca
  en sombra con el MMIO concedido, recibe el estado vigente por el canal versionado `MSG_STATE` (versión
  del canal en el propio mensaje; tails TDT/RDT) y **su comprobación de salud es avisar** por
  `SYS_NET_DRIVER_UP` tras mapear y aplicar el estado: entonces el proxy hace el flip atómico del pid
  activo (sin ventana sin driver), purga los doorbells encolados al viejo y le manda `MSG_RETIRE` para
  que salga limpio. La ruta anterior queda en la copia B (`PREV_PATH`) durante la gracia; si el nuevo
  muere en ella, el tick del BSP relanza la versión anterior (rollback A/B en ambos sentidos). Desde
  T-008 la pila TCP y los anillos viven en el kernel —el driver Ring 3 solo escribe doorbells—, así que
  el estado a traspasar es mínimo y ninguna conexión se corta en ninguna fase. Niveles 2 y 3 sin tocar.

## Criterio de aceptación

- **Nivel 1:** con tráfico activo, se sustituye el driver de red por otra versión sin cortar las conexiones.
- **Copias A/B:** una versión nueva que falla su comprobación de salud vuelve sola a la anterior sin reiniciar.
- **Nivel 2:** se cambia el planificador con procesos corriendo y se vuelve atrás, sin parar el sistema.
- **Nivel 3:** un módulo sin firma recibe `EPERM`, también con root.

## Historial

| Commit | Cambio |
|---|---|
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |
| `7702707` | T-145: mecanismo A/B en el proxy (MSG_STATE/MSG_RETIRE, flip, gracia con rollback), syscall 361, netdrv que aplica el estado y sale ante el retiro, TEST 5036 en tres fases |
| `10b07ed` | T-145: la tabla de comprobaciones del runner registra el TEST 5036 (la unión contó 3330 ≠ 3331, run 52378384303) |
| `52380684205` | **Certificación:** CI `[full suite]` 3331/3331/0 sobre `10b07ed` |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
