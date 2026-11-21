# T-033: cierre directo del líder fuera del retiro de hermanos

## Hallazgo inicial: auditoría estática

Auditoría estática de los tres llamadores de `cerrar_lider_dormido` y del consumo de Zombie por waitpid. **Nuevo camino de cierre sin acreditar quiescencia identificado en código; no reproducido dinámicamente en esta ronda.** Sin cambios de kernel, builds o pruebas nuevas. La imagen normal sigue siendo la validada en la ronda dispatch-window.

La corrección de `terminar_hilo_del_grupo` no constituye una protección general de todos los cierres del líder.

## Entradas inspeccionadas

| Entrada | Comprobación antes del cierre | Límite |
|---|---|---|
| `sys_exit`, último hilo, líder con `lider_salio` | Consulta aislada de `pid_en_otra_cpu(tgid)` | No consulta reserva `en_cpu` ni excluye una nueva selección atómicamente. |
| `sys_exit_group`, llamador secundario | Si ve PID remoto, prepara código y usa `terminar_hilo_del_grupo`; si no lo ve, cierra directamente | El caso remoto pasa por la corrección anterior; el caso no publicado la evita. |
| `matar_grupo_por_senal`, llamador secundario | Llama directamente a `cerrar_lider_dormido` después de solicitar retiro de los otros hilos secundarios | No verifica propietario del líder, ni PID remoto ni reserva `en_cpu`. |

El líder no forma parte de `tids_del_grupo` como un hermano secundario: por tanto, retirar esos TIDs no retira al líder por implicación.

## Qué hace el helper

- Líder de consola (`ppid==0`) cerrado desde AP: deja estado de salida y SIGKILL interno para que termine el BSP. Esa rama conserva la continuación en su CPU correcta; no debe eliminarse al unificar el contrato.
- Resto de casos: cierra fds y actualiza exit status desde el otro hilo.
- Si el líder tiene padre, escribe `state=Zombie` y despierta/notifica al padre. No toma una decisión de dueño bajo tabla, no comprueba `en_cpu`, no retira su pila del Process y no obliga al líder a salir de su CR3.
- Si no tiene padre y se cierra desde BSP, conmuta el CR3 del llamador al maestro y llama `process_exit` sobre el líder. Cambiar el CR3 local del llamador no acredita que otra CPU haya abandonado la pila del líder ni excluye un dispatch remoto pendiente.

Esto difiere del trampoline de salida normal, que cambia de CR3 y difiere la pila propia antes de publicar Zombie.

## Interleaving de reclamación prematura

Caso de líder con padre y ejecución/reserva remota:

1. Un hilo secundario recibe una señal fatal; `preparar_terminacion_por_senal` llama a `matar_grupo_por_senal` salvo `salir_solo`.
2. El cierre llega a `cerrar_lider_dormido` sin reconocer al dueño del líder. Publica Zombie y SIGCHLD aunque el líder pueda seguir ejecutándose o preparándose en otra CPU.
3. El padre observa el Zombie en `find_waitable` y `sys_waitpid` llama a `process_exit(wpid, status)`.
4. `process_exit` captura y borra la ranura. En la rama de líder, si `kernel_stack_base` no fue diferido, devuelve esa pila al asignador **antes** de consultar/esperar el CR3 remoto.
5. La retención del mm al agotar la espera de CR3 no protege una pila ya devuelta ni excluye un dispatch en vuelo.

Esta secuencia identifica un contrato insuficiente y el orden concreto de liberación. No es un log de ejecución ni prueba de que un síntoma histórico haya ocurrido por ella. La continuación exacta depende del interleaving y del scheduler.

## Contrato necesario para una corrección

No arreglarlo añadiendo una segunda consulta aislada de PID o una comprobación tardía a `free_address_space`.

1. Centralizar la solicitud de cierre del líder por identidad, bajo BKL y con decisión de propiedad protegida por `PROCESS_TABLE`, como el retiro de hermanos.
2. Si hay dueño o reserva `en_cpu`, dejar estado final y señal interna, notificar y dejar a esa CPU ejecutar el handoff. Preservar código y `term_signal` del grupo mediante `lider_salio/salir_solo`, en lugar de convertir una salida normal o SIGSEGV en SIGKILL.
3. Si no hay dueño, excluir atómicamente la ranura del scheduler antes de cerrar fds/publicar Zombie/desmontar. La limpieza queda fuera del spinlock; señales o wakeups no deben reabrir la elegibilidad.
4. Tratar expresamente al líder de consola y su continuación exclusiva del BSP. Un líder bloqueado sin contexto dueño puede necesitar reanudarse para completar esa vuelta, no ser destruido por el AP.
5. Para líderes con padre, publicar Zombie sólo cuando la pila/CR3 del propio líder estén abandonados o protegidos por una transferencia explícita. La existencia de hilos secundarios todavía sobre el mm requiere además conservar la barrera remota del mm al recogerlo.
6. Mantener inmutables identidad y propiedad durante la transición; revisar el uso actual de `&mut Process` sobre el líder mientras otra CPU podría estar usándolo. No confundir una marca Zombie con acuse de quiescencia.

La validación dirigida debe incluir al menos líder hijo con padre, señal fatal desde secundario y recogida por waitpid, además de reserva antes de publicar PID y preservación del estado de salida. Las pruebas anteriores del fixture lanzado por consola no cubren por sí solas el caso de líder hijo con padre.

## Estado y evidencias

Fuentes auditadas y hashes en `docs/evidencias/t033-lifecycle/fuentes-cierre-lider/` y `auditoria-cierre-lider.json`. Los controles, imágenes y PASS de la ronda dispatch-window se conservan como antecedentes, no como validación de esta ruta.

**T-033 abierto; corrección de este camino pendiente.** Sin Java, suites globales, T-046, Stage 2 ni hardware físico. Causalidad Java no demostrada.


## Corrección aplicada en la continuación

Se eliminó `cerrar_lider_dormido(&mut Process, ...)` y sus tres usos. Ahora `solicitar_cierre_lider(pid, code, term_signal)` exige BKL, localiza por identidad bajo `PROCESS_TABLE` y registra el código/señal, `lider_salio`, `salir_solo` y SIGKILL interno. Reconoce reservas mediante `en_cpu` además de PID publicado y avisa a su CPU. Despierta Blocked/Stopped como Ready sin quitar su propietario.

La solicitud **no cierra fds, no publica Zombie, no cambia CR3 y no desmonta**. Incluso si el líder está sin dueño, queda seleccionable para completar su propio cierre: no hay decisión de reclamación remota que pueda correr contra una reserva nueva. Las reglas existentes de elegibilidad mantienen la continuación de consola en BSP. La espera Ring 0 del líder que ya hizo exit(2) y la entrega normal de señales convergen en su propio trampoline; `exit_status::estado_por_senal` conserva el estado ya decidido para la señal interna.

Se actualizó también el trampoline: un líder que no esté en retiro cooperativo de exec cierra allí sus fds, después del cambio de CR3 y la deferral de pila, antes de publicar Zombie. Esto mantiene el cierre de descriptores en contexto propio para señales fatales; los hilos no cierran la tabla del líder y exec cooperativo retiene los fds. Un cierre ordinario que ya consumió esas entradas no las libera dos veces.

### Validación de esta continuación

- **34/34 controles estructurales PASS**: solicitud por identidad sin reclamación remota, los tres llamadores sin consulta aislada de PID/cierre directo y cleanup local de fds sin romper el retiro de exec.
- Build normal BIOS/UEFI exit 0; fixture Rust edición 2021 estático y `py_compile` correctos. Sondas ejecutadas en QEMU BIOS SMP; generación UEFI no significa arranque UEFI probado aquí.
- Nueva sonda `--leader-close`: un padre crea y recoge dos líderes hijos. Secundario en CPU1 solicita exit_group42 en el primero y se envía SIGTERM fatal a sí mismo en el segundo. El padre observó **code42 y signal15**, respectivamente, y terminó con exit0. Marcador `child_exit=42 child_signal=15 reaped=2`.
- Regresiones normales exec líder/secundario **2/2 PASS**, con exec consecutivos del fixture.
- Sólo modo `--solo wait-dormido` de la sonda existente T-034: **2/2 PASS** para códigos0/42 y waitpid del padre. No se ejecutó la suite T-034 completa.
- Símbolos de hooks inspeccionados ausentes del ELF, marcadores de medición ausentes del kernel raw, hashes finales verificados. Fuentes nuevas separadas en `fuentes-cierre-lider-fix/`, logs `cierre-lider-*`, build `build-cierre-lider-normal.log` y resumen `cierre-lider-fix-validation.json`.

### Estado y límites vigentes

La imagen normal final contiene esta corrección sin hooks de test. Las frases anteriores de corrección pendiente describen la auditoría inicial y quedan superadas por esta sección.

La sonda usa el camino real de líder con padre, señal fatal desde secundario y waitpid; **no pausa determinísticamente el dispatch del líder** ni ejecuta el kernel vulnerable como control negativo. No certifica todos los estados de señales externas/ptrace, bloqueos indefinidos, OOM, asignador o fugas de fds. Un líder que no pueda retomar su contexto no se destruye desde el solicitante: queda pendiente, sin garantía nueva de latencia. La garantía del protocolo completo de scheduler y otros llamadores directos de `process_exit` sigue fuera de esta corrección limitada.

T-033 abierto; causalidad Java no demostrada. Sin Java, suites globales, T-046, Stage 2 ni hardware físico.


## Continuación: líder reservado antes de publicar PID

Se amplió sólo la instrumentación `portix_tlb_fault_test`: syscall491 arma el modo líder del hook de dispatch existente; syscall493 sigue armando el modo hermano. El AP pausa al **líder hijo con padre** entre el selector real y `preparar_cpu_para`, sin BKL ni tabla retenidos. El secundario se ejecuta en CPU0 y espera a que el hook publique el TID retenido; se envía SIGTERM fatal a sí mismo, entrando por la ruta real de cierre de grupo.

`solicitar_cierre_lider` comprueba en esa build que la reserva pertenece al AP, su PID aún no está publicado, la ranura no está Zombie, la pila sigue asignada y están registrados estado/señal interna. Sólo entonces libera el AP; no publica Zombie ni reclama desde el solicitante.

### Resultado dirigido

Build test exit0 y sonda `--leader-dispatch-test` PASS:

```text
[T033-LEADER-DISPATCH-TRIGGER] leader_reserved=1 secondary_cpu=0
[T033-LEADER-DISPATCH] reserved=1 pid_unpublished=1 zombie=0 stack_owned=1 signal=1
[T033-LEADER-DISPATCH-PASS] child_signal=15 reaped=1
```

Tras liberar la pausa, el líder termina por la señal interna desde su propio contexto. El padre recoge el estado como señal15 y termina con exit0. El runner exige los marcadores específicos y la salida0, no sólo el retorno a consola.

- **35/35 controles estructurales PASS**, incluida elegibilidad del hook para líder y condiciones anteriores a liberar su pausa.
- Fixture estático edición2021 y `py_compile` correctos.
- Build normal final BIOS/UEFI exit0; símbolos de test y marcadores dispatch/IF/líder ausentes del ELF/raw según corresponda.
- Regresiones normales finales: sonda de cierre padre/hijos (exit42 y signal15), exec secundario y exec líder, **3/3 sondas PASS**. Los dos exec normales incluyen el reemplazo consecutivo del fixture.
- Hashes test/normal separados, fuentes `fuentes-leader-dispatch/`, logs `leader-dispatch-*` y `build-leader-dispatch-{test,normal}.log`; resumen `leader-dispatch-validation.json`.

**Límite actualizado:** se supera la falta de pausa determinista de la sección anterior para un interleaving concreto de líder hijo y señal fatal desde secundario. No se ejecutó el kernel antiguo como control negativo; no se certifican todos los órdenes de señales, ptrace, OOM, fuga de recursos o hardware. Este caso tampoco acredita todas las rutas directas de `process_exit`. La imagen persistente final es normal, sin hooks. T-033 abierto; causalidad Java no demostrada. Sin Java, suites globales, T-046 ni Stage2.
