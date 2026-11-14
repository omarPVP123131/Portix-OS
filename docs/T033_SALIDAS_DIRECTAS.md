# T-033: inventario de llamadas directas a process_exit

## Auditoría inicial: alcance de la ronda

Sólo inspección estática, sobre el estado posterior a cierre de líder y sonda leader-dispatch. Sin modificaciones de kernel, nuevas compilaciones o pruebas. Las imágenes normales y resultados de la ronda anterior se conservan; no se amplía su cobertura.

## Inventario del código Rust inspeccionado

Además de su definición, la búsqueda literal de `process_exit(` devuelve cinco puntos de llamada:

| Llamador | Contrato observado | Evaluación estática |
|---|---|---|
| `terminar_hilo_del_grupo` | Decide propiedad/reserva y marca exclusión bajo tabla; consume fuera del spinlock, bajo BKL | Corregido en rondas anteriores; la sonda dispatch-window cubre una reserva de hermano antes de publicar PID. No prueba todos los estados. |
| `process_exit_trampoline` | Cambia CR3, difiere pila propia, limpia en_cpu y cierra fds del líder antes del cierre sin padre | Usa el handoff local esperado. La pila sigue diferida aunque el epílogo no haya acabado. |
| `sys_waitpid` | Recoge una entrada Zombie seleccionada por `find_waitable` | El inventario de escrituras de Zombie sólo encuentra ahora el trampoline. Eso respalda el supuesto de handoff de la ruta ordinaria, no una garantía formal de toda sincronización de la tabla. |
| `try_recover_ring3` | Llama a process_exit del proceso actual antes de conmutar el contexto | **Ruta pendiente y alcanzable estáticamente.** Ver detalle. |
| `kill_current_process` de ISR | Cierre manual parecido; deja CR3 después de llamar process_exit | Sólo se encontró la definición del helper, sin llamadores en esta búsqueda. No se usa como prueba de ruta ejecutada. |

La búsqueda de asignaciones `state = ...Zombie` en `kernel/src` encuentra sólo la escritura de `process_exit_trampoline`. El cierre remoto del líder eliminado en la ronda anterior ya no publica Zombie. Este inventario es una búsqueda del árbol actual, no una prueba de ausencia de futuras escrituras, alias o modificaciones de estado por otra forma de código.

## Ruta excepcional todavía fuera del handoff

`try_recover_ring3` rechaza origen Ring0, pero para origen Ring3 hace:

1. Obtiene el proceso actual y llama a `process_exit(pid, -1)`.
2. Sólo después intenta seleccionar otro proceso y cargar su CR3.
3. Devuelve su kernel_rsp al stub ISR o detiene el núcleo si no encontró siguiente.

No difiere previamente la pila propia, no entra al trampoline común y no solicita el cierre del grupo por la ruta de señales. Para un líder, `process_exit` devuelve `kernel_stack_base` al asignador antes de su barrera de CR3. Para un hilo, borrar su identidad antes de abandonar el contexto evita el protocolo normal del trampoline aunque la pila se deje en una ranura diferida.

### Evidencia de alcanzabilidad estática

- `isr_ud_handler` llama directamente a `try_recover_ring3("invalid_opcode", 0)`; no es el helper privado sin referencias.
- `isr_gp_handler`, `isr_bound_range`, `isr_generic_handler` y otras ramas también lo llaman.
- En #PF/#DE, `deliver_from_exception` devuelve false para SIG_DFL: no termina automáticamente por la ruta segura. El caller puede llegar a `try_recover_ring3`.
- IDT configura #UD, #GP y #PF con IST0; sólo #DF usa IST1 en la configuración inspeccionada. No se puede justificar la liberación de la pila del proceso suponiendo una pila IST independiente para esos fallos de usuario.
- Los stubs ISR usan PUSH_REGS y `call` sobre la pila de entrada, y cambian RSP al recibir el resultado del handler: el cambio ocurre después de la llamada a process_exit.

Esto establece un camino de código desde un fallo de usuario a reclamación antes de abandonar su pila; **no se ejecutó un UD2 ni otro fallo en esta ronda**, y no se afirma que haya producido una corrupción observada.

### Continuación incompleta del proceso entrante

El cambio manual de `try_recover_ring3` marca Running, actualiza TSS y cambia CR3, pero no llama a `preparar_cpu_para`: faltan en ese bloque publicación de PID por CPU y preparación común de TLS/debug/propiedad. La recuperación no debe conservarse como una segunda implementación parcial del scheduler.

Además, #PF toma BKL antes de llamar al helper, pero no hay una toma general de BKL dentro de `try_recover_ring3`; #UD/#GP no lo toman en sus cuerpos inspeccionados. Mover sólo un `diferir_pila_propia` al principio no unificaría la exclusión del grupo ni la preparación de la CPU.

## Corrección siguiente necesaria

Encauzar la terminación fatal de origen usuario al protocolo común de señales/grupo y `process_exit_trampoline`, conservando las recuperaciones con manejador, ptrace y los fallos Ring0 que deben detenerse. La correspondencia excepción/señal debe definirse explícitamente; no conservar -1 como sustituto de semántica de señal sin evaluar a waitpid.

La ruta corregida debe:

- Tomar BKL antes de la transición global.
- Retirar grupo y guardar estado de señal por el mismo mecanismo existente.
- Abandonar CR3 y diferir pila propia antes de publicar Zombie o liberar identidad.
- Preparar el siguiente contexto mediante la implementación común, sin duplicar PID/TLS/debug.
- Mantener separados fallo de kernel, entrega a manejador de usuario y salida fatal sin manejador.

Prueba dirigida pertinente: un hijo que provoque una excepción real de CPU (por ejemplo UD2), padre que recoja su señal y un siguiente proceso que ejecute syscalls con identidad/TLS correctos; incluir un secundario para verificar cierre del grupo. La prueba no debe confundirse con enviar una señal mediante tgkill: eso no recorre la entrada ISR pendiente.

## Estado

`try_recover_ring3` sigue sin corregir en esta ronda. La ruta ordinaria Zombie/waitpid cuenta ahora con un único publicador de Zombie cuyo orden de handoff se contrastó, pero no se declara seguridad global de process_exit. Evidencias y hashes en `auditoria-salidas-directas.json` y `fuentes-salidas-directas/`.

**T-033 abierto, causalidad Java no demostrada.** Sin Java, suites globales, T-046, Stage2 o hardware físico.


## Corrección de la ruta fatal ISR

`try_recover_ring3` conserva el diagnóstico y retorno0 para origen Ring0. Para origen Ring3 fatal toma BKL, obtiene el PID por CPU, registra el diagnóstico y llama a `signals::preparar_terminacion_por_senal(sig,pid)` seguido de `process_exit_trampoline`, sin retornar sobre la pila eliminada.

Se eliminó su llamada directa a `process_exit`, la selección/preparación manual parcial del entrante y el helper privado sin referencias `kill_current_process`, que duplicaba el cierre inseguro. El siguiente contexto lo prepara el trampoline mediante el helper común; la pila propia se difiere y CR3 se abandona antes de Zombie/reclamación. El trampoline suelta todos los niveles BKL al abandonar el contexto, incluido el nivel que pudo tomar #PF antes del fallback; no se depende de Drop sobre una pila abandonada.

La señal es explícita en cada punto de llamada: #UD→SIGILL, #DE→SIGFPE, #PF/#GP/#BR→SIGSEGV y debug/breakpoint sin recuperación→SIGTRAP. El fallback genérico usa SIGSEGV; no se afirma precisión Linux por cada vector agrupado en ese handler. Los caminos ya existentes de entrega a manejador y ptrace siguen antes del fallback, sin cambios en su implementación. Esto no añade soporte de manejadores donde antes no se intentaba entregarlos.

### Validación ejecutada

- **38/38 controles estructurales PASS**, incluidos orden BKL→señal→trampoline, separación Ring0, ausencia de reclamación directa en ISR, señales de los callsites y exigencia de UD2 real en la sonda.
- Build normal BIOS/UEFI exit0; fixture estático Rust edición2021 y py_compile correctos. Sondas en QEMU BIOS SMP; no se ensayó aquí arranque UEFI.
- Sonda nueva `--cpu-fault` PASS: hijo líder CPU0 ejecuta UD2 y padre recoge SIGILL4; otro hijo con secundario CPU1 ejecuta UD2, se cierra el grupo y padre recoge SIGILL4. La serie contiene exactamente dos entradas `[R3-EXC] invalid_opcode`.
- Después, un proceso sucesor ejecuta getpid/gettid, crea/une un hilo y verifica sentinelas TLS distintos de principal/secundario. El padre comprueba también su propio PID y TLS después de cada wait. Marcador `ud2=2 signal=4 reaped=2 successor_tls_pid=1`, salida0.
- Regresiones normales exec líder/secundario **2/2 PASS**, con exec consecutivos del fixture.
- ELF normal sin los símbolos de hooks inspeccionados y kernel raw sin los marcadores de medición. Hashes finales verificados. Fuentes `fuentes-isr-exit-fix/`, logs `isr-exit-*`, build `build-isr-exit-normal.log` y resumen `isr-exit-validation.json`.

### Estado vigente y límites

Tras el cambio, la búsqueda literal de llamadas a `process_exit` en Rust deja **tres puntos de llamada**: retiro de hermanos con reserva protegida, trampoline local y recogida por waitpid. Las filas ISR de la auditoría inicial describen el estado anterior; no siguen activas. Esto reduce el alcance a contratos comunes, pero no prueba formalmente todos los estados del scheduler o accesos crudos a la tabla.

No se ejecutó el kernel vulnerable como control negativo, ni se inyectaron fallos Ring0. La sonda dinámica cubre #UD real en líder/secundario; #PF/#GP/#DE/debug y fallback genérico sólo se contrastaron estáticamente en esta ronda. No se repitieron ptrace o manejo de señales de usuario, ni se midieron fugas exhaustivas. La prueba de PID/TLS es acotada, no certifica todo el context switch.

Imagen final normal con esta corrección, sin hooks. **T-033 sigue abierto; causalidad Java no demostrada.** Sin Java, suites globales, T-046, Stage2 ni hardware físico.
