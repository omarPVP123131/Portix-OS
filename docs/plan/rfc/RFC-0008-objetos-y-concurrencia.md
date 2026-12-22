# RFC-0008 · Modelo de objetos y concurrencia (fin del cerrojo grande por diseño)

- **Estado:** Aprobada (2026-12-07: lo hecho sin cerrojo grande se mantiene; reclamación propia «generaciones con publicación al aviso»)
- **Etapa:** D
- **Depende de:** RFC-0006 (sin copias recuperables, quitar cerrojos abre paradas)
- **Tickets:** T-073 … T-075, T-077 (T-076 pasó a RFC-0026 el 2026-12-19)
- **Sustituye / absorbe:** `DISENO_NUCLEO.md` principios 4–5 y fase 2; el método de la 2.2.0 «quitar el BKL syscall por syscall», que queda **congelado**
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-21

## Resumen

El núcleo pasa a objetos con dueño y cerrojo propios. Se lee sin cerrojos con un modelo de reclamación propio («generaciones con publicación al aviso») en lugar de RCU. Lo hecho sin cerrojo grande en la 2.2.0 se mantiene.

## Problema

La 2.2.0 retiró el cerrojo grande de syscalls sueltas con casos especiales (intentos que
abortan y se repiten, marcas en la tabla de descriptores, reintentos de PTE). Funciona y mide
bien (`fallos` ×1,68, `stat` ×1,67 con dos CPU), pero cada excepción es una carrera posible.
En la 2.2.0 aparecieron dos (pánico de shootdown, fuga de la tabla de posiciones). Es el camino de Linux entre 1996 y 2011.

Además, el núcleo tiene fallos propios: descriptores que guardan una **ruta** (cada `read`
la vuelve a resolver), estructuras globales (`DIRFD_BASE`, procfs, devfs, la tabla de
procesos), mucho código con IF=0 y un `syscall/mod.rs` de 16 464 líneas.

Errores de diseño de Linux que se estaban repitiendo (`DISENO_NUCLEO.md` §2.3, absorbido con T-052):
el cerrojo grande retirado a trozos; cerrojos lector/escritor compartidos donde Linux acabó usando
RCU (aquí se sustituyen por el modelo propio de reclamación); shootdowns síncronos que esperan el
acuse y entran en pánico si no llega (RFC-0006, escalera); validar y luego usar los punteros de
usuario (RFC-0006, `UserPtr`).

## Propuesta

1. **Cada objeto con dueño y cerrojo propios:** proceso, espacio de direcciones, VMA,
   fichero abierto, inodo. El cerrojo grande pasa a ser la excepción documentada.
2. **Descriptor → fichero abierto (`Arc`) → inodo**, como objeto con su posición y sus flags.
3. **Cerrojo por VMA / tabla de hojas** en lugar de uno por espacio (hoy, 7 044 reintentos
   `pte_ocupado` en 20 000 fallos con dos hilos).
4. **Lectura sin cerrojo con un modelo de reclamación propio** («generaciones con publicación
   al aviso», ver abajo) para VFS, rutas y la tabla de procesos.
5. **`syscall/` dividido**: `linux/` (traducción), `portix/` (ABI nativa) y el núcleo común por subsistema.

## Modelo propio de reclamación (pregunta 2)

El usuario pidió el 2026-12-07 un modelo **propio**, aunque sea más complejo, que dé lo mismo que
Linux o más, sin copiar RCU.

**El problema que hay que resolver:** un lector recorre una estructura sin cerrojo mientras otro
retira un nodo. ¿Cuándo se puede liberar la memoria del nodo?

**Lo que hay (investigado):**

| Familia | Lectura | Memoria sin liberar | Debilidad |
|---|---|---|---|
| RCU / QSBR (Linux) y épocas (EBR) | gratis | **sin cota**: un lector lento o atascado retiene todo lo retirado | el «RCU stall» de Linux; puede acabar en falta de memoria |
| Punteros de riesgo (*hazard pointers*) | cara: anuncio y barrera en cada lectura | acotada | lentos al recorrer listas y árboles |
| Híbridos: Hazard Eras, IBR, Hyaline, WFE | intermedia | acotada | metadatos por objeto e instrumentación como HP |
| Neutralización (NBR, PPoPP 2021) | casi gratis | acotada | el lector tiene que poder **reiniciar** su operación al recibir la señal |
| *Publish on Ping* (POP, 2025) | casi gratis | acotada | lleva las reservas en local y solo las **publica cuando le avisan**, sin reiniciar nada |

Hay un resultado teórico (el teorema ERA, Sheffi y Petrank, 2023) según el cual no se puede tener a la
vez lectura rápida, cota de memoria y aplicabilidad total sin pagar en alguna parte. La clave
está en elegir dónde se paga.

**Propuesta: «generaciones con publicación al aviso».** No es RCU, y aprovecha algo que
una biblioteca de usuario no tiene: en el núcleo, el aviso es una IPI (o una NMI) y los puntos de
reposo son conocidos.

1. **Lectura gratis en el caso normal.** Un lector toma una `Guardia` (tipo de Rust). Dentro de la
   guardia, apunta en un arreglo **local de su CPU** los objetos que está usando. No hay barrera ni
   escritura compartida.
2. **Generación global, la misma de la escalera de TLB (RFC-0006).** Cada objeto retirado lleva la
   generación en que se retiró. Cada CPU anuncia su generación en sus **puntos de reposo naturales**
   (vuelta a usuario, cambio de contexto, reposo), igual de baratos que en RCU.
3. **Cota de memoria por aviso (lo que RCU no tiene).** Si lo retirado supera un umbral y una CPU
   va atrasada, se le envía un aviso (IPI). Al recibirlo, la CPU **publica sus reservas locales**
   y sigue con lo que hacía, sin reiniciar nada (como POP). Entonces se libera todo lo retirado
   **salvo lo que esté reservado de verdad**. Un lector lento ya no retiene toda la memoria.
4. **Si la CPU no responde al aviso, se aplica la misma escalera de RFC-0006** (NMI y luego aislarla). Hay
   un solo mecanismo para páginas (TLB) y para objetos.
5. **Reglas que impone el compilador, no la revisión:** la `Guardia` no es `Send` y las funciones
   que pueden dormir exigen no tener una guardia viva. Linux lo comprueba en ejecución (lockdep,
   `might_sleep`); aquí, si se incumple, no compila.
6. **Referencias largas,** como un descriptor abierto durante horas: `Arc` explícito, no guardia.

**Ventajas frente a RCU:** memoria retirada acotada (sin «stall» que agote la RAM); las reglas de
lectura las comprueba el compilador; un solo mecanismo con la TLB, que además permite diferir
invalidaciones; y es diseño propio.

**Desventajas:** es más complejo de escribir y de demostrar. Requiere probarlo con un comprobador de
modelos (`loom`) y con el fuzzer, y medirlo con KVM frente a la vía con cerrojo. Las reservas
locales tienen tamaño fijo por CPU: si un lector necesita más, pasa a `Arc`.

## Lo que NO se copia de Linux

RCU y sus variantes (SRCU, Tasks RCU) no se copian. El modelo propio cubre su caso de uso y
además acota la memoria retirada.

## Preguntas para el usuario

1. Lo ya hecho en la 2.2.0 sin cerrojo grande (getpid, reloj, stat/open/read/close en procesos
   sin hilos, fallos de página, COW, munmap con un shootdown): ¿se mantiene hasta que lo
   sustituya este diseño, o se revierte a la vía con cerrojo para simplificar?
2. ¿Se aprueba el modelo propio «generaciones con publicación al aviso» (arriba) en lugar de épocas simples o RCU?

## Decisiones

- **2026-12-07 · Pregunta 1 → se mantiene** lo hecho sin cerrojo grande en la 2.2.0 (getpid, reloj,
  stat/open/read/close sin hilos, fallos de página, COW, munmap con un shootdown) hasta que lo
  sustituya este diseño. Sus riesgos conocidos están en T-066 y los cubre el fuzzer de la etapa B (T-065).
- **2026-12-07 · Pregunta 2 → modelo propio «generaciones con publicación al aviso»** (sección de arriba),
  en lugar de épocas simples o RCU. Comparte la generación y la escalera con la TLB (RFC-0006). Se
  prueba con `loom`, con el fuzzer y con medidas de KVM antes de usarlo en VFS (T-075).
- **2026-12-21 · T-073, T-075 y T-074 adelantados (T-273, decisión del usuario).** Pasan a «Listo» y P1, en
  ese orden, detrás de T-139 (RFC-0026 §6b). Con KVM (run 50953037910), `stat` escala ×1,56 sin el cerrojo
  grande y ×0,99 con él; `fallos_hilos`, ×1,22 sin él, por los reintentos de `pte_ocupado`.

## Criterio de aceptación

`read`, `write`, `stat`, `open` y los fallos de página no toman el cerrojo grande **por
diseño** (sin intentos que abortan); fuzzer y suite en verde; escalado medido con KVM.

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; absorbe §2.3 de `DISENO_NUCLEO.md` (T-052) |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
