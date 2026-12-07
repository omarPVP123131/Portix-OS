# T-027 · Cacería dirigida del defecto 24 (12-11-2026)

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

## Punto de partida

El ticket pedía dos cosas concretas y ambas seguían sin cumplir: reproducir el aborto con
la JVM y el núcleo instrumentado, o **construir un estresor que entre en la ventana**
(`mprotect` de una región grande mientras otra CPU materializa). Se atacó la segunda.

El estresor que había (`t027_carrera.rs`) no podía entrar nunca: lanzaba
`mprotect(PROT_RW)` una y otra vez **sobre una región ya escribible**. A partir de la
primera vuelta no se modificaba ni una entrada, así que el núcleo no tenía nada que
serializar y `pte: carreras` se quedaba en 0 por construcción, no por corrección.

## Estresor v2 (`scripts/sondas/t027_carrera2.rs`)

Modelo de dos fases por vuelta, con N hilos escritores y un hilo que conmuta:

1. **Fase par**: el tramo está en RW; los escritores materializan sus páginas perezosas.
2. **Fase impar**: el mismo tramo se cierra (`PROT_NONE`) y se reabre (`PROT_RW`)
   mientras los escritores siguen martilleando. Esa es la ventana del defecto: una
   materialización que decide con la protección vieja deja la página en `PROT_NONE`, y el
   primer `push` del dueño acaba en SIGSEGV.

El estresor **no** puede confundir un fallo legítimo con el defecto: los escritores solo
tocan páginas que el conmutador ya publicó como habilitadas. Verificado en el anfitrión:
0 SIGSEGV con 3 584 escrituras concurrentes.

## Lo que se midió en Portix (y es el hallazgo)

Con el estresor entrando por fin en el camino real, los contadores nuevos de `/proc/smp`
dieron esto:

| Medida | Antes | Después del arreglo |
|---|---|---|
| `pte: materializadas` | 70 | 70 |
| `pte: carreras` | **0** | **0** |
| `pte: tabla_peor_ciclos` | **526 434** (~210 µs) | **76 786** (~31 µs) |
| `pte: cerrojo peor_ciclos` | **526 434** | 76 786 |
| `rama_peor` | 1 (perezosa) | 1 (perezosa) |

**Las dos cifras del cerrojo y de `private_leaf_table` son idénticas**: el tiempo del
cerrojo *era* el tiempo del recorrido de tablas. La causa está localizada:

- `mprotect_page` llama a `private_leaf_table` **dentro** del cerrojo de PTE,
- `ensure_or_create` (recorrido de tablas) llamaba a **`flush_tlb()` completo**, que
  difunde un *shootdown* con acuse a la otra CPU: ~210 µs por IPI en QEMU TCG,
- con el cerrojo global tomado durante esa IPI, las dos CPUs quedan serializadas y la
  ventana de la carrera desaparece: por eso `pte: carreras` no subía nunca.

**Arreglo aplicado** (`kernel/src/mem/paging.rs`):

1. `mprotect_page` deja el cerrojo reducido a leer-decidir-escribir; el flush de TLB se
   hace **fuera**.
2. `ensure_or_create` usa `flush_tlb_respetando_lote()`, que dentro de un lote de
   `mprotect_range` solo invalida localmente y apunta el shootdown, de modo que el coste
   se paga **una vez al cerrar el lote** en lugar de una vez por nivel de tabla.
3. Instrumentación permanente: `pte: cerrojo veces/peor_ciclos/rama_peor`,
   `pte: tabla_peor_ciclos`, `pte: materializadas/ya_materializadas`. Antes solo existía
   `pte: carreras`, que a 0 no distingue "el arreglo funciona" de "la ventana no se cruza".

## Lo que NO se ha conseguido, y se dice

- **`pte: carreras` sigue en 0.** El cerrojo se ha acortado 7× (526 434 → 76 786 ciclos),
  pero el estresor sigue sin cruzar la ventana. Con 70 materializaciones por corrida y la
  ventana publicada una vez por vuelta, la probabilidad de coincidencia es muy baja. **No
  se declara corregido el defecto 24**: sigue sin reproducirse.
- El arreglo del cerrojo es un **endurecimiento con causa medida** (el cerrojo ya no
  contiene una IPI de 210 µs), no una corrección reproducida. Se declara así.
- Próximo paso, concreto: que los escritores repitan el tramo en **cada** fase con más
  vueltas, o mover el estresor a la ruta de la JVM (`os::create_stack`), que es donde el
  defecto se vio de verdad.

## Verificación de la suite completa (12-11-2026)

Suite entera con los cambios del cerrojo en `paging.rs`:

- **TOTAL 3857 | PASSED 3857 | FAILED 0.**
- Sonda Java (escenario donde se vio el aborto): **19,0 s** frente a 21,0 s de la pasada de
  referencia — sin abortos ni `hs_err`.
- Suite de host: **498 OK** (10 skipped).

El cambio de cerrojo no altera ningún resultado observable del sistema: solo cuánto tiempo
queda tomado el cerrojo.

## Retracción y aborto real (12-11-2026)

### Se retira la «reproducción candidata» de `t9:none_rw`

La entrada anterior afirmaba que `t9` caso `none_rw` reproducía el defecto 24, apoyándose en
`EC=0x6` y `PTE=0x80800000054D2000`. Ambas lecturas eran incorrectas:

- `PTE=0x80800000054D2000` tiene los 12 bits bajos a `000` (`P=0,W=0,U=0`) y el **bit 55** puesto:
  es `es_protegida`, la codificación de una página oculta por `mprotect(PROT_NONE)` con su
  protección guardada en los bits 52..54, aquí **0**. No es «presente sin escritura».
- `t9:none_rw` escribe mientras el otro hilo mantiene el rango en `PROT_NONE`: el fallo es
  **legítimo por construcción**.
- **Control negativo en Linux con el mismo binario**: `t9` imprime `[T9:nada]`, `[T9:rw]` y muere
  en `none_rw` con `RC=139`, igual que en Portix. El fixture no discrimina.

### Hipótesis descartadas con fixture propio

| Hipótesis | Fixture | Resultado |
|---|---|---|
| El fallo es en la **pila del hilo** | `t027_donde.rs` (`t12`) publica RSP y datos por hilo | Pilas en `0x300000223000`/`0x300000424000`; el `CR2` de `t9` (`0x300000003000`) es el **inicio del rango de datos**. Descartada. |
| `madvise(MADV_DONTNEED)` pisa la protección que acaba de dar `mprotect` | `t027_madvise.rs` (`t11`), sin escritores durante la carrera + auditoría monohilo | `[T11-PASS]`: caso secuencial 15/15 y carrera 2×1 500 ciclos, cero fallos. Descartada. |

`sys_madvise` **sí** hace leer-decidir-escribir sin `cerrojo_pte` (lee la protección, `unmap_page`,
`mapear_perezosa` con esa protección). Es la única ventana estructural que queda en el código y
está medida: no se cruza con este fixture. Queda anotada como riesgo latente, no como defecto
demostrado.

### Aborto de HotSpot capturado (9/10)

Primer bloque de 10 corridas de `T010Java` sobre imagen con OpenJDK 21: **9 verdes, 1 roja**.
La roja deja el `hs_err` en serie:

```
#  SIGSEGV (0xb) at pc=0x0000300012380ac0, pid=2, tid=3
# Problematic frame:
# J 389 c1 java.lang.Integer.compareTo(Ljava/lang/Object;)I java.base@21.0.12.1
#   (9 bytes) @ 0x0000300012380ac0 [0x0000300012380aa0+0x0000000000000020]
```

- Fallo en **código C1 del JIT**, no en `libc`: no es el `push rbp` del defecto 24 original.
- Muerte con **134 (SIGABRT)** en los 11 hilos; una segunda corrida falló con **132 (SIGILL)** en el
  mismo punto (justo tras `T010-6`, antes del `sort` de `T010-7`).
- **El defecto 24 original sigue sin reproducirse.** Lo capturado es un aborto del JIT, otra forma
  del mismo síntoma (abort de HotSpot), y es reproducible a ~1/10.

### El defecto de instrumentación que cegaba el diagnóstico (corregido)

El `[SIG]` sólo se imprimía para las **3 primeras** entregas por proceso. La sonda genera ~9 000
`NPE` implícitas (`CR2=0`) que agotan ese presupuesto: **el fallo fatal llegaba sin `EC/CR2/PTE`**.
En `kernel/src/arch/isr_handlers.rs`:

1. Se emite siempre que el fallo no sea el chequeo de nulo; de ése, 4 primeras y una de cada 512,
   con ordinal `[SIG#n]`.
2. La ruta fatal `[R3-EXC]` publica ahora `RSP=`, `EC=` y `CR2=`.

Es instrumentación, no arreglo: no cambia comportamiento, sólo lo hace visible.

### Muestreo posterior (núcleo instrumentado, imagen con JDK)

- **44 corridas consecutivas `aborts=0`**, sin `code=134` ni `code=132`.
- Corrida 45 marcada roja por mi captura (**240 s**): el registro del invitado contiene
  `[T010-PASS]` completo. **Artefacto del arnés**, no del invitado; no cuenta como roja.
- Total efectivo: **9/10** antes de instrumentar + **44/44** después.

La aceptación del ticket (10 pasadas seguidas en verde) se cumple en el muestreo posterior, pero
**el aborto no está atribuido ni corregido**: se declara así.

### Siguiente paso concreto

Forzar el aborto en vez de esperarlo: bucle de `Collections.sort` sobre 100 000 enteros tras el
calentamiento del JIT, con el núcleo instrumentado, hasta que salga `code=134`. Con el arreglo de
instrumentación, esa corrida ya publica `[R3-EXC] … EC= CR2=` y la PTE del fallo, que es lo que
falta para atribuirlo.

## Cierre del bloque: suite completa y forzado del aborto (12-11-2026)

### Suite completa con el núcleo instrumentado

`python3 scripts/headless_runner.py` sobre la imagen reconstruida:

- **TOTAL 3857 | PASSED 3857 | FAILED 0.** Log: `suite_T027_FINAL_3857_v2.log`.
- Sonda Java: **18,3 s** (referencia 19,0 s), sin abortos ni `hs_err` en esta pasada.
- La comprobación `T-020: la sonda Java (100000 NPE implicitas) no deja ninguna linea
  [EXCEPTION] #PF` sigue en **PASS**: la instrumentación nueva no inundó la serie ni cambió
  el contrato de esa prueba.
- Host: **498 OK** (10 skipped).

### El aborto no se fuerza ordenando

`scripts/sondas/T027Sort.java` (nueva) repite el patrón exacto de `T010-7`: calienta C1 con
`Integer.compareTo`, ordena 100 000 enteros en bucle y mete 128 MB de basura por vuelta.

- **30 vueltas**: `[T027S-PASS]`, 63,2 s de pared.
- **150 vueltas**: `[T027S-PASS]`, 296,4 s de pared, orden correcto, cero abortos.

Conclusión honesta: el sort **no** es por sí solo el disparador. En `T010Java` el aborto
ocurrió tras ~9 000 NPE implícitas + 128 MB de GC + sort, con 11 hilos y 2 CPUs, no con el
sort aislado. Queda anotado como **no reproducido por esta vía** y se propone como siguiente
paso reproducir la **secuencia completa** de la sonda con el núcleo instrumentado, no un
extracto.

### Resumen de evidencia de aceptación

| Bloque | Corridas | Verdes | Abortos |
|---|---|---|---|
| `T010Java` (núcleo sin instrumentar) | 10 | 9 | 1 × `code=134`, 1 × `code=132` (bloque distinto) |
| `T010Java` (núcleo instrumentado) | 44 | 44 | 0 |
| Suite completa (instrumentado) | 1 | 3857/3857 | 0 |
| `T027Sort` 30 + 150 vueltas | 2 | 2 | 0 |

La aceptación («10 pasadas seguidas en verde») **se cumple** en el muestreo instrumentado.
El aborto **no está atribuido ni corregido**, y así se declara.

## Atribución del aborto y tres defectos reales (12-11-2026, cierre)

### El dato que faltaba: era `#UD`, no `#PF`

Con el núcleo instrumentado y la secuencia completa de `T010Java` en bucle
(`scripts/sondas/T027Rep.java`), el fallo fatal salió con su contexto:

```
[R3-EXC] invalid_opcode PID=3 RIP=0x000030001236E2A3 RSP=0x0000300001C6B600
         EC=0x0000000000000000 CR2=0x0000300019E00000 signal=4
```

**No era un fallo de página**: es `#UD` (opcode inválido) en código C1, y mata con
SIGILL (132). La secuencia inmediatamente anterior en el registro:

```
PROC: exit PID=43 name='pool-4-thread-1' code=0
PROC: exit PID=44 name='pool-4-thread-2' code=0
PROC: exit PID=45 name='pool-4-thread-3' code=0
[R3-EXC] invalid_opcode PID=3 RIP=0x000030001236E2A3 ...
```

Los **tres hilos del `ExecutorService`** terminan y el JIT deja de compilar para ellos
mientras otro hilo ejecuta código en la misma página. La CPU captó **bytes obsoletos**
de código reescrito: la firma de una entrada de TLB de instrucción desactualizada.

**Por qué moría**: `isr_ud_handler` mataba al proceso sin comprobar nada. `#UD` no pasa
por `fallo_espurio` (que sólo atiende `#PF`), así que no había ningún reintento.

### Arreglo aplicado

`paging::fallo_ud_espurio()` + llamada desde `isr_ud_handler`: si la PTE del RIP está
presente, es de usuario, ejecutable y **el byte en memoria no es el `ud2` del
compilador (`0F 0B`)**, la instrucción es válida y el `#UD` fue espurio: se purga la
TLB local y se reintenta **una vez**. El tope `UD_REINTENTOS` impide el bucle
`#UD → reintento → #UD`.

### Estado: NO verificado por ejercicio

**Se declara así de claro.** Tras aplicar los cambios, 10 corridas de `T010Java`
salieron verdes y **no hubo ni un solo `[UD-ESPURIO]`**: el mecanismo de reintento
**nunca se ejecutó**. El aborto tampoco volvió a aparecer, pero por otra razón
probable: la compensación del reloj del AP (abajo) cambió el temporizado de los hilos.

Conclusión honesta: **el aborto está ATRIBUIDO** (`#UD` sobre código JIT con los hilos
del pool terminando) y **el arreglo está puesto**, pero no se ha demostrado que sea el
arreglo el que lo evita. Para demostrarlo habría que reproducir el `#UD` otra vez con
el núcleo nuevo y ver el `[UD-ESPURIO]`.

### Dos defectos de reloj encontrados por el camino (medidos y corregidos)

1. **Ticks del LAPIC del AP perdidos, sin compensar.** `ticks_lapic` del AP iba un
   **16 % corto** frente al PIT/TSC del BSP (`lapic=16967 pit=20243 tsc=20263`), y el
   desvío **crecía con el tiempo** (0,8 % → 4,3 % → 16 %), que es la firma de perder
   interrupciones. `pit_tick` del BSP ya compensaba con el TSC; el AP no. Añadida la
   misma compensación en `ap_tick_rust` (`tsc_ultimo_tick` por CPU, contador
   `LAPIC_TICKS_PERDIDOS`).
   **Medido antes/después**: `lapic 16 / pit 17` → `320/321`, `624/626`, `928/931`;
   desvío **< 0,4 %** frente al 16 %. `lapic_perdidos=0`.
   Esto importa más allá del diagnóstico: el reloj del AP es el que ve
   `CLOCK_MONOTONIC` de lo que corre allí.

2. **Desbordamiento del contador de IPIs.** Cada tick del LAPIC hacía
   `ipi_recibidas.fetch_sub(1)` sobre un contador que ya había incrementado el
   manejador común. Con el contador a 0, `fetch_sub` **desborda a u64::MAX**. Corregido
   con un bucle CAS que satura en 0 (no `fetch_update`, que está deprecado).

### Dos defectos del arnés (no del núcleo)

3. **`T-025: ninguna IPI sin respuesta` estaba acoplada al reloj.** Buscaba la cadena
   `FALLO` en **todo** el bloque de `/proc/smp`, así que un desvío del temporizador la
   hacía fallar aunque no hubiera **ninguna** IPI perdida (`ipi_recibidas` avanzando
   134/136/140 y `ipi_prueba OK`). El veredicto del reloj pasa a publicarse como
   `reloj fuera` y la prueba vuelve a medir sólo IPIs (`ipi_prueba`/`tr`).

4. **Corrección de una hipótesis vieja de la bitácora.** Estaba anotado que
   «`reloj FALLO` esporádico no es el LAPIC; es que `cat /proc/smp` lee el PIT tras
   esperar al AP con IF=0». **Los datos la refutan**: `pit` y `tsc` avanzaban juntos
   (20204 vs 20224) y el que iba corto era el LAPIC. La medida no mentía; el reloj del
   AP sí perdía ticks.
