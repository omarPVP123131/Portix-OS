# T-033: selección de contexto frente al retiro de hermanos

## Hallazgo original (ronda de auditoría estática)

**Carrera identificada estáticamente, sin reproducción dinámica nueva.** No se cambió el kernel, ni se compilaron imágenes, ni se ejecutaron pruebas en esta ronda. La imagen normal final de la ronda IF/timeout sigue siendo la existente. Sus PASS previos no cubren esta ventana.

La comprobación `cr3_en_otra_cpu` sólo enumera CR3 publicados como actuales. No impide que una CPU esté preparando la entrada a un contexto cuya ranura acaba de ser retirada. El retiro debe excluir también las reservas de dispatch.

## Contratos observados

- `scheduler::pick_next_ready` toma `PROCESS_TABLE.try_lock`, elige un Ready elegible, escribe `en_cpu` y Running bajo la tabla y devuelve un puntero crudo al soltar el guard. La reserva existe antes de publicar el PID por CPU.
- `smp::ap_tick_rust`, cuando el AP está ocioso, llama a ese selector y después a `preparar_cpu_para`, sin tomar el BKL alrededor del par.
- `preparar_cpu_para` sigue leyendo/escribiendo la ranura sin la tabla: estado, pila/TSS, PID actual, CR3 y TLS.
- `terminar_hilo_del_grupo` usa `cpu_que_ejecuta(t)` para elegir entre señal remota y `process_exit(t, code)` local. Ese helper lee `pid_actual` de otras CPUs; no consulta la reserva `en_cpu`.
- La decisión de desmontar y la retirada efectiva no están dentro de una misma sección crítica de tabla. `process_exit` vuelve a buscar la ranura y la pone Dead/PID=0/CR3=0, sin verificar una reserva remota de dispatch.
- En la rama de hilo se difiere su pila en la CPU que ejecuta el desmontaje. Si la pila pertenecía ya a un dispatch remoto, diferirla en la CPU que retira no prueba su quiescencia remota.

## Interleaving permitido por esas piezas

1. AP ocioso elige un hermano Ready del grupo; reserva `en_cpu=AP`, marca Running y suelta la tabla. Aún tiene `pid_actual=0`.
2. BSP, retirando hermanos para exec bajo BKL, consulta `cpu_que_ejecuta`: no ve ese TID publicado y decide llamar a `process_exit`.
3. El AP puede continuar `preparar_cpu_para` usando el puntero devuelto. No necesita BKL ni el lock que protege la limpieza de la ranura.
4. El BSP limpia la ranura. El AP y el desmontaje pueden solaparse sobre pila/CR3/identidad; la reserva del AP no se consultó en la decisión.
5. El contador de hermanos puede llegar a cero después de borrar la ranura. Una lectura del CR3 remoto todavía anterior al cambio de contexto no representa ese dispatch en vuelo.

No se fija una instrucción exacta ni un único síntoma: según el solapamiento, puede haber lectura de campos reseteados, reutilización de ranura/pila o carga tardía del CR3 capturado. Hay además accesos no sincronizados a través del puntero crudo; este trazado no es una prueba formal del modelo de memoria de Rust ni una reproducción de una corrupción concreta.

## Por qué no basta otro chequeo

- Sustituir `pid_actual` por una consulta aislada de `en_cpu` deja una ventana entre esa consulta y `process_exit`: el AP podría reservar después.
- Comprobar sólo CR3 al final de exec no cubre a quien aún no lo cargó.
- Que el BSP posea BKL no excluye el dispatch ocioso del AP inspeccionado.
- Poner todas las reservas en SIN_CPU desde el retirador habilitaría reutilización de contextos aún pertenecientes a otra CPU.

## Corrección necesaria antes de ampliar la garantía

Diseñar una decisión de retiro atómica respecto a `pick_next_ready`, bajo `PROCESS_TABLE`:

1. Si existe propietario/reserva remota (`en_cpu`, además de PID actual), dejar petición de terminación para esa CPU; no desmontar ni mover su pila al retirador.
2. Si no hay propietario, hacer la ranura no seleccionable dentro de la misma sección crítica que decide el desmontaje. No soltar el lock entre consultar y excluir del scheduler.
3. Hacer que el desmontaje consuma esa reserva de retiro sin reabrir la elegibilidad ni limpiar una ranura reciclada. La identidad debe permanecer estable hasta completar la transición.
4. Revisar el tratamiento de Zombie y del contexto saliente: no suponer que una marca de estado por sí sola acredita haber abandonado CR3 y pila.
5. No mantener el spinlock de tabla durante limpieza de fds, futex, asignador o esperas que pueden retomarlo. Separar transición de estado protegida y reclamación de recursos.

El cambio requiere revisar los llamadores de `process_exit`, las rutas de salida y el handoff del scheduler; no se aplicó un parche superficial al helper compartido. Una sonda dirigida debería pausar el AP después de la reserva bajo tabla y antes de la publicación del PID, intentar retirar desde BSP y verificar que no se libera ni recicla su contexto antes del abandono. El test debe usar los caminos reales de selección/retiro; un mock sólo justificaría el modelo, no quiescencia SMP.

## Estado

Este hallazgo es un riesgo nuevo y concreto de sincronización estática en la garantía de retiro, no una atribución del timeout Java. **T-033 sigue abierto.** Sin Java, suites globales, T-046, Stage 2 ni hardware físico. Sin nuevas ejecuciones en esta ronda.


## Corrección aplicada en la continuación

`terminar_hilo_del_grupo` exige BKL. Bajo una única adquisición de `PROCESS_TABLE`, encuentra la identidad y decide:

- Si `en_cpu != SIN_CPU`, existe una reserva/contexto dueño aunque aún no esté publicado `pid_actual`: se deja SIGKILL + `salir_solo` y se notifica a su CPU. No se desmonta desde el retirador.
- En ausencia de reserva, se conserva la comprobación de PID remoto. Un Zombie sólo se trata como quiescente si además `en_cpu == SIN_CPU` y la pila fue retirada del Process (`kernel_stack_base == 0`), acorde al orden del trampoline inspeccionado; no basta el estado Zombie.
- Si no hay dueño, se marca `retiro_reclamando=true` **antes de soltar la tabla**. Esto impide una nueva selección entre decisión y desmontaje. Después se llama a `process_exit`, fuera del lock. BKL conserva la exclusión de las rutas normales de modificación de identidad durante ese intervalo.

`pick_next_ready` excluye la marca tanto en la selección Ready como en su fallback Running. `set_current` también rechaza esa ranura. La marca es independiente de state, por lo que un despertar que cambie Blocked/Ready no reabre su elegibilidad. Se mantiene durante el desmontaje; `alloc_slot_and_pid` la resetea al reutilizar una ranura muerta, junto a las banderas de exec existentes. No se introduce espera ni limpieza de fds/futex/asignador bajo el lock.

### Validación ejecutada

- 30/30 controles estructurales PASS, incluidos tres nuevos: decisión/marca bajo tabla y contrato BKL, exclusión por scheduler/entrada manual y reset de ranura, y orden del handoff Zombie.
- Build normal BIOS/UEFI exit 0: `python3 scripts/build.py --no-run --no-vm --no-iso`.
- QEMU SMP normal líder y secundario: 2/2 PASS, nueva imagen, exec consecutivos y salida 0.
- Hooks inspeccionados ausentes del ELF; marcador IF test-only ausente del kernel raw.
- Hashes de imagen, kernel y fixture en `SHA256SUMS-dispatch-retiro-normal`; resumen `dispatch-retiro-fix-validation.json`; fuentes corregidas separadas en `fuentes-dispatch-retiro-fix/`. Las fuentes `fuentes-dispatch-retiro/` conservan el estado auditado anterior.

### Límites pendientes

No se pausó deliberadamente el AP entre reserva y publicación del PID: estas sondas son regresiones SMP, no reproducción determinista de la ventana. La corrección cierra esa decisión de retiro con el mismo lock del selector, pero no certifica todas las carreras del scheduler ni todos los llamadores directos de `process_exit`. La escritura de `en_cpu` al liberar el contexto saliente y otras transiciones heredadas no quedan convertidas por este cambio en un protocolo formal completo de propiedad. Revisar las rutas que cierran directamente al líder y los contratos de salida sigue siendo trabajo separado; no se amplía aquí la garantía a ellas.

Estado final de esta continuación: imagen normal con corrección de retiro/dispatch, sin nuevos hooks. T-033 abierto y causalidad Java no demostrada; sin Java, suites globales, T-046, Stage 2 ni hardware físico.


## Continuación: sonda determinista de reserva antes de PID

Se añadió instrumentación exclusivamente `portix_tlb_fault_test`:

- Syscalls de test 493 (armar para el grupo actual) y 492 (consultar TID retenido).
- El AP ocioso llama al hook **después del selector real y antes de `preparar_cpu_para`**. El hook exige PID por CPU cero, reserva `en_cpu` propia y ausencia de BKL, y espera sin retener `PROCESS_TABLE`. Un límite de 500 ticks falla la imagen de prueba si no ocurre el handshake.
- El fixture crea un hilo que migra al AP; el líder permanece en CPU 0. Cuando el AP mantiene la reserva, el líder prepara su candidata y llama al exec real.
- La rama de dueño remoto en `terminar_hilo_del_grupo` comprueba que el PID sigue sin publicar, la reserva y pila siguen en la ranura, no hay marca de desmontaje y ya están SIGKILL/`salir_solo`. Sólo entonces libera el AP pausado.

### Resultado ejecutado

Build de prueba exit 0 y sonda `--dispatch-retire-test` PASS. Serie:

```text
[T033-DISPATCH-TRIGGER] reserved_before_pid=1
[T033-DISPATCH-RETIRE] reserved=1 pid_unpublished=1 stack_owned=1 signal=1
[T-005] hilo tid=4 reservado/en ejecucion en cpu 1: SIGKILL pendiente, lo termina su CPU
[SIG] SIGKILL -> terminacion PID 4
[T033-EXEC-PASS] new_image=1 leader_exec=1
```

La nueva imagen hizo el exec consecutivo del fixture y el proceso salió con código 0. El runner exigía el marcador específico del handshake, además de trigger, nueva imagen y salida 0. Su etiqueta final genérica de líder se mejoró después de esa ejecución; el log original no se reescribió.

31/31 controles estructurales PASS; fixture edición 2021 estático y `py_compile` exit 0. Build normal final BIOS/UEFI exit 0; símbolos de hooks (incluidos `DISPATCH_TEST_` y `exec_test_`) ausentes del ELF y marcadores de medición ausentes del kernel raw. Regresiones normales líder/secundario sobre la imagen final: 2/2 PASS. Hashes separados test/normal, fuentes `fuentes-dispatch-window/`, logs `dispatch-window-*` y `build-dispatch-window-{test,normal}.log`; resumen `dispatch-window-validation.json`.

**Límite actualizado:** ya se ejercitó determinísticamente la ventana seleccionada en el kernel corregido, con señal remota y conservación del contexto en ese punto. No se ejecutó un control negativo sobre el kernel vulnerable, no se reprodujo su corrupción anterior, y no se cubrieron todos los interleavings, las rutas directas de cierre del líder, todas las transiciones de ownership o hardware físico. No se midió ausencia exhaustiva de fugas. No es evidencia de causalidad Java ni cierra T-033.

Las limitaciones de la sección anterior sobre falta de pausa determinista describen la ronda anterior; esta continuación las supera únicamente para el caso documentado. La imagen persistente final es normal, sin los hooks de test. Sin Java, suites globales, T-046 o Stage 2.
