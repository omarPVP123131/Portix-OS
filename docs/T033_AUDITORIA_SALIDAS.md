# T-033: guards de exec y salidas que no desenrollan Rust

## Resultado y alcance

Auditoría estática de `ExecTransaccion`, `ExecCandidato`, sus salidas normales y las rutas de terminación extraordinaria inspeccionadas. **No se modificó el kernel, no se compilaron imágenes ni se ejecutaron pruebas nuevas. No se ha demostrado un nuevo defecto alcanzable que abandone un guard vivo y deje continuar al grupo.**

Esta conclusión es más limitada que afirmar que todos los `noreturn` están cubiertos. Los guards viven en la pila y el kernel no mantiene un registro general de candidatas pendiente de cleanup fuera de esa pila.

## Rutas contrastadas

| Ruta | Propiedad y limpieza observadas | Límite |
|---|---|---|
| Err/errno antes de publicar candidata | Retorno ordinario ejecuta los destructores. La candidata, declarada después del propietario, se limpia antes de liberar la transacción. | No cubre abort sin unwind. |
| Cancelación del retiro/EAGAIN | La ruta vuelve al syscall y limpia candidata/propiedad; evidencia dinámica anterior confirma liberación del token y continuidad del líder. | No se repitió la sonda. |
| Exec exitoso y traspaso del AP a idle | La candidata ya se transfirió al proceso y `drop(exec_transaccion)` es explícito antes de `ap_ir_a_ocioso`, que no retorna. | Los dos exec consecutivos anteriores comprobaron que no quedaba la propiedad retenida. |
| Parada ptrace tras exec | Propiedad liberada explícitamente antes de `esperar_mientras_detenido`. Candidata comprometida. | No se ha ejecutado una sonda ptrace nueva. |
| Excepción de usuario, `try_recover_ring3` | La recuperación exige origen Ring 3; una ejecución ordinaria del mismo hilo aún dentro del syscall no cumple esa condición. | No basta por sí solo para demostrar seguridad frente a toda preempción/terminación desde otra CPU. |
| Excepción de kernel | La recuperación Ring 3 se rechaza; los fallos no recuperados terminan en diagnóstico/pánico/halt. No se espera recuperación de guards como si hubiera unwind. | Un kernel detenido no es una prueba de limpieza de recursos ni una recuperación correcta del proceso. |
| `wait_hlt_preemptible` y cierre diferido del líder de consola | Existe una llamada directa a `process_exit_trampoline` que abandona el contexto. | Hay que demostrar si un guard de exec puede estar vivo al alcanzarla; ver abajo. |

## Alcanzabilidad de la espera que termina el contexto

`wait_hlt_preemptible` puede cerrar un líder de consola marcado `lider_salio + salir_solo + SIGKILL` desde una espera de kernel. Esa ruta no desenrolla los guards de una syscall abandonada.

En cambio, las esperas explícitas del retiro de exec usan `esperar_sin_cgn`: sueltan BKL, habilitan interrupciones y giran comprobando condición/ticks; no llaman a `wait_hlt_preemptible`. El tick distingue contexto de usuario de contexto de kernel y no planifica el segundo salvo permiso explícito `preempt_ok`.

En los archivos inspeccionados del cargador (`elf.rs`), VFS, ext2 y ATA no se encontraron llamadas directas a `wait_hlt_preemptible`, `process_exit_trampoline` o `soltar_todo`. La carga ELF por trozos recorre `FuenteElf::copiar → leer_exacto → vfs::leer_fs`, y ATA deja pasar IRQ mediante `paging::respirar`. **Esto es una inspección parcial del grafo de llamadas**, no una prueba de que todos los backends, callbacks o futuras implementaciones de filesystem mantengan esa propiedad.

Por tanto, no se eleva la existencia de la ruta `noreturn` de la espera a un bug reproducido de exec. Tampoco se afirma que Drop proteja cualquier terminación extraordinaria.

## Limpieza central: lo que el código no promete

- El guard de transacción libera tokens desde su destructor; `process_exit` no es una segunda ruta general que encuentre el token por identidad del solicitante.
- El guard de candidata contiene el CR3 y la pila aún no publicados. El proceso publicado no enumera esos recursos mientras son candidatos.
- Poner a cero un token en `process_exit` no liberaría por sí solo esa candidata, y podría habilitar otro exec sin resolver el estado antiguo. No es una solución suficiente.
- Invocar el destructor sobre memoria de pila abandonada tampoco sería seguro sin demostrar su vida útil, exclusión y propiedad del CR3. No se añadió ese mecanismo.
- El helper `kill_current_process` de `isr_handlers.rs` sólo apareció como definición en la búsqueda de referencias de esta revisión; **no se usa como evidencia de una llamada activa**.

## Condiciones para una ampliación segura

Si se añade o descubre una salida de proceso recuperable desde el kernel mientras hay un exec preparado, se necesita demostrar la ruta y después definir cleanup explícito: propietario del token, candidata nunca publicada, quiescencia del CR3 y desarme de la propiedad antes de devolver marcos. No basta confiar en RAII ni borrar banderas.

Una prueba futura debería delimitar ese punto de terminación y verificar que no libera el mm publicado ni devuelve marcos activos; una inyección arbitraria de panic no serviría para demostrar recuperación. No se implementó ni ejecutó esa inyección en esta ronda.

## Estado final

Los resultados dirigidos previos se conservan sin ampliarlos. No se repitieron Java, suites globales, T-046, Stage 2 o hardware físico. No se atribuye causa al timeout histórico de Java. **T-033 sigue abierto.**
