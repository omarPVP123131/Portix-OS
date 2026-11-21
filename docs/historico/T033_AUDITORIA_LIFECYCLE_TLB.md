# T-033: auditoría estática de reclamación del espacio de direcciones

## Alcance y estado

Inspección de callers de `free_address_space`, `free_user_heap_pages` y `free_user_pages_dispersos`. Sin cambios de kernel, builds ni ejecuciones nuevas. No se repiten Java, suites globales, T-046 o Stage 2. T-033 sigue abierto. Los hallazgos siguientes son de código; no constituyen una reproducción dinámica ni explican por sí solos el timeout histórico de Java.

## Invariante necesaria

Antes de devolver tablas o marcos de un espacio completo al asignador, éste debe estar retirado del scheduler y no estar cargado en ninguna CPU. Un flush posterior no establece esa propiedad: `flush_tlb()` toma el CR3 de la CPU llamadora, no un CR3 destino. Tampoco basta con comprobar que el CR3 difiere del local.

## Callers inspeccionados

- `syscall/mod.rs:3855–3856`: fallo al cargar intérprete; limpia `new_cr3` todavía no publicado/activado. No se identificó un consumidor remoto de este espacio.
- `syscall/mod.rs:3920`: E2BIG; mismo espacio nuevo todavía no publicado. Quedan asuntos de propiedad/rollback de recursos fuera del alcance TLB de esta nota.
- `syscall/mod.rs:4111–4117`: limpieza temprana del espacio antiguo si no coincide con CR3 local. No comprueba consumidores remotos; la desigualdad local no prueba inactividad global. Alcanzabilidad de esa rama teórica pendiente.
- `syscall/mod.rs:4161–4191`: conmuta al CR3 nuevo antes de limpiar el antiguo. La espera remota se condiciona a `era_hilo`, no se aplica al líder.
- `process/mod.rs:3917–3966`: conmuta al maestro si el CR3 local coincide con el espacio que muere; espera consumidores remotos y conserva tablas si persisten tras el timeout. Esa barrera se encuentra después de liberar la pila de usuario.

## Hallazgos

### A. Exec del líder no establece la exclusión de otros hilos

`process::execve_desde_hilo` (`process/mod.rs:4344`) devuelve `Ok(false)` inmediatamente cuando el llamador no es un hilo secundario. Por ello no ejecuta su terminación/espera de hermanos en el caso del líder. En `sys_execve`, la espera `cr3_en_otra_cpu(old_cr3_pendiente)` está además bajo `if era_hilo` (`syscall/mod.rs:4165`). El líder puede, por esta ruta, alcanzar la liberación de tablas antiguas sin esa comprobación aunque otro hilo conserve el CR3.

Es un hueco estático concreto del protocolo de retiro, no sólo el orden sospechoso dentro de `free_address_space`. No se ha reproducido en una VM en esta auditoría. También debe excluirse que un hilo listo vuelva a cargar el espacio después de una comprobación de CPUs: esperar cero consumidores sin retirar los hilos del scheduler no basta.

### B. Pila de usuario liberada antes de la barrera de retiro

En exit, `liberar_marcos_usuario_contiguos(us_phys, ...)` precede a la conmutación local y a la espera remota (`process/mod.rs:3912–3949`). Si se agota la espera, se conservan las tablas, pero la pila ya se ha devuelto al asignador.

En exec, la pila antigua se libera en `syscall/mod.rs:4100–4103`, antes de cambiar al CR3 nuevo y antes de la espera remota. Incluso en la ruta secundaria que sí espera, el timeout que conserva tablas no conserva esa pila. Un hilo que siga usando traducciones del espacio antiguo podría acceder a marcos ya reutilizables. La exposición dinámica concreta está pendiente de una sonda dirigida.

### C. `free_address_space` depende de una precondición externa no comprobada

`paging.rs:1385–1444` libera referencias de imagen, tablas privadas y raíz antes del `flush_tlb()` final. Esto puede ser correcto para un espacio nunca activado o ya retirado globalmente; no lo es como mecanismo para retirar un espacio activo. El flush final opera sobre el CR3 actual, que en la limpieza posterior a exec es el nuevo. Mover ese flush al principio tampoco impediría una recarga del CR3 antiguo por el scheduler.

### D. Helpers de rangos y lotes

`free_user_pages_dispersos` (`paging.rs:1288`) retira una PTE y libera el marco inmediatamente después del retorno de `unmap_page`. Lo mismo sucede en `free_user_heap_pages` (`paging.rs:1359`). Dentro de un lote externo, ese retorno no acredita aún el shootdown remoto.

Los callers directos actuales de ambos helpers son las limpiezas de exit/exec descritas arriba. Los sitios explícitos de `inicio_lote_tlb` están en mmap, munmap y las funciones de marcado COW; no se encontró una llamada léxica a los helpers de limpieza dentro de esos lotes. **No se demuestra un uso actual bajo lote externo**, pero tampoco hay una precondición comprobada por el helper que evite usos futuros. Queda revisar reentrada por interrupciones/scheduling antes de elevar esto a una garantía global.

## Siguiente corrección propuesta (todavía no implementada)

1. Unificar el retiro del grupo en exec para líder y secundario, antes de liberar cualquier recurso antiguo; resolver los errores antes de publicar irreversiblemente la nueva imagen.
2. Establecer una barrera de retiro común: retirar consumidores del scheduler, conmutar CR3 local y esperar quiescencia remota. La sincronización del registro per-CPU y las escrituras directas de CR3 requieren revisión antes de tratar el sondeo como prueba completa.
3. Mover la devolución de la pila antigua detrás de esa barrera; ante timeout, conservar también pila y marcos, no sólo tablas.
4. Explicitar o comprobar las precondiciones de `free_address_space` y de los helpers no compatibles con lotes externos. Un assert local aislado no resuelve la carrera de recarga remota.
5. Tras el parche, usar controles estructurales y una sonda SMP mínima de exec del líder con un hermano activo, más una comprobación dirigida del timeout de retiro. No usar Java o suites globales como sustituto de estas pruebas.

## Evidencia anterior

Se mantienen sin reinterpretar los resultados previos: regresión estructural 6/6, funcional QEMU 3/3, fault injection 2/2 y build normal PASS. El bundle T-032 existente no se ha modificado en esta auditoría; esta nota es evidencia adicional externa a él.

## Actualización: parche y validación dirigida

La propuesta anterior describe el estado previo. Se implementaron estos cambios:

- `execve_desde_hilo` también retira los hermanos del líder y espera tanto cero hilos restantes como ausencia del CR3 en otra CPU. Los hilos listos se desmontan; los activos reciben SIGKILL. La espera ocurre antes de publicar la nueva imagen. Si falla, devuelve EAGAIN conservando el espacio antiguo; no restaura los hermanos que ya terminaron.
- La ruta secundaria añade una espera explícita del CR3 antes del intercambio de identidad. El control posterior a la conmutación ya no depende de `era_hilo`.
- Se eliminó la limpieza temprana basada sólo en desigualdad con el CR3 local. Exec devuelve la pila antigua únicamente dentro de la limpieza posterior a la barrera. Exit también retrasa la devolución de la pila hasta su rama `cr3_liberable`. Ante timeout se retiene el conjunto antiguo; esto privilegia seguridad frente a fugas.
- `free_address_space` detiene la reclamación si la raíz aún está activa local o remotamente. Es defensa adicional, no sustituto del retiro del scheduler.
- Los dos helpers de rangos rechazan lotes externos antes de empezar a liberar. El registro/sondeo atómico de CR3 usa SeqCst; ese orden por sí solo no acredita retiro.

El argumento de no recarga depende de retirar las ranuras de todos los hermanos y de esperar que desaparezcan, no sólo de muestrear cero CR3. El scheduler elige ranuras Ready con PID válido bajo el cerrojo de la tabla; los hilos desmontados dejan de ser candidatos. La espera suelta BKL para que los activos puedan terminar y lo retoma antes de continuar. El único escritor de un CR3 distinto encontrado en Rust es `paging::write_cr3`; la recarga en IPI usa el mismo CR3. El ensamblador de arranque tiene una escritura adicional, anterior a este lifecycle. Esto no equivale a una prueba formal de todas las interacciones del scheduler.

### Resultados

- Controles estructurales: **10/10 PASS**, incluidos los seis previos.
- Build normal BIOS/UEFI, sin flags de fault injection: **PASS**, 132,6 s. Aviso de compatibilidad futura procedente de `core` nightly; sin errores de compilación.
- QEMU BIOS, 2 vCPU: **PASS** de exec del líder. Sonda confirma hermano en CPU 1 con heartbeat, observa SIGKILL/exit del hermano, entra en la nueva imagen y el líder sale 0.
- Regresión dirigida de MADV_DONTNEED presente/protegido y MAP_FIXED: **3/3 PASS**, salida 0, sobre la nueva imagen.
- Primer intento de la sonda exec: **FAIL del fixture**, al asumir migración inmediata después de fijar afinidad (observó CPU 0). Se corrigió esperando y comprobando la migración real; se conservan ambos logs. No se presenta como fallo reproducido de reclamación.

Evidencias nuevas en `docs/evidencias/t033-lifecycle/`; identidad de imagen y kernel en `SHA256SUMS`. El bundle T-032 anterior permanece sin modificar.

### Pendiente explícito

La retención ante timeout tiene controles estructurales, pero **no se ha forzado dinámicamente un timeout de retiro** en esta ronda. La inyección anterior de acuse TLB perdido no prueba esta rama distinta. Tampoco se ejecutó una sonda nueva de exec desde hilo secundario. Persisten asuntos de rollback/errores de exec fuera de esta corrección. No se afirma causa del timeout de Java ni cierre de T-033; no se ejecutaron Java, suites globales, T-046, Stage 2 ni hardware físico.

## Continuación: exec secundario y timeout inyectado

Se restauró el entorno de compilación/VM porque los directorios generados y las herramientas no persistieron en el snapshot. El intento inicial no llegó a compilar ni arrancar una VM; no cuenta como prueba funcional.

### Defecto reproducido y corregido

La primera sonda de exec secundario con líder activo en CPU 0 y llamador en CPU 1 **falló realmente**: el SIGKILL interno enviaba al líder por el trampolín de salida ordinario. Sin padre, éste llamaba a `process_exit`, desmontaba su identidad y esperaba a que el propio llamador de exec abandonara el CR3. El llamador, a su vez, esperaba al líder y obtenía EAGAIN. Se conservan resultado y serie `secondary-before-fix-*`.

La corrección añade `exec_retirando` y `exec_estacionado` al proceso. El líder marcado para transferir su propiedad:

1. abandona el CR3 antiguo y difiere su pila de kernel en su propia CPU;
2. se estaciona sin liberar el mm, fds, identidad o continuación de consola, sin SIGCHLD y sin volver a la consola;
3. deja de anunciarse como CPU ejecutora del PID;
4. no es candidato del scheduler aunque un despertar lo marque Ready;
5. entrega después su identidad y recursos al hilo ejecutor, que recoge la ranura antigua como hilo sin propiedad del mm.

Las banderas se inicializan al asignar ranura y se limpian al intercambiar identidades. El caso de exec del líder conserva su ruta normal. La pila diferida sigue bajo propiedad de la CPU que la usa, evitando que otra CPU la devuelva al asignador mientras ejecuta el trampolín.

### Timeout de retiro: alcance exacto de la inyección

Se añadió syscall **498 exclusivamente bajo `portix_tlb_fault_test`**, separado del 499 de pérdida de acuse TLB. Arma una inyección de un solo uso para el exec posterior: después de cambiar al CR3 nuevo, mantiene verdadero el predicado de ocupación durante los 200 ticks de espera y alcanza la misma rama que pone `old_cr3_pendiente = 0`, impidiendo la limpieza de pila y tablas antiguas. La serie confirma trigger, marcador de retención, entrada en imagen nueva y salida 0.

**PASS de inyección dirigida**, no una CPU físicamente bloqueada ni una prueba de acuse perdido. Tampoco fuerza el timeout de `exit` ni el EAGAIN previo a publicar la nueva imagen. La prueba acredita la ejecución de la rama de retención; no mide independientemente cada bit del asignador. El orden y la exclusión de las llamadas de liberación están cubiertos por los controles estructurales.

La inyección se ejecutó sobre la variante con la corrección `exec_retirando`, antes de añadir el endurecimiento posterior `exec_estacionado` del scheduler. Los hashes de esa variante están en `SHA256SUMS-secondary-fix-test`. El código de la rama de timeout no cambió después. **No extrapolar ese resultado como ejecución del hook en el ELF normal final.**

### Validación final y artefactos

- Controles estructurales ampliados: **12/12 PASS**.
- Imagen de inyección: exec secundario **PASS** tras corregir el defecto; timeout inyectado **PASS**.
- Build normal final BIOS/UEFI sin `RUSTFLAGS` ni `CARGO_ENCODED_RUSTFLAGS`: **PASS**.
- Sobre esa imagen normal final: exec secundario SMP **PASS** y exec del líder SMP **PASS**, cada uno con nueva imagen y salida 0. No se usa la imagen de fault injection para estos dos resultados finales.
- `nm -C` del ELF normal no encuentra `T033_RETIRE_TIMEOUT` ni los hooks anteriores de acuse perdido; `kernel.bin` tampoco contiene el marcador `[T033-RETIRE-TIMEOUT]`.
- Logs de builds, errores previos, pruebas y hashes en `docs/evidencias/t033-lifecycle/`. Fuentes finales en `fuentes/`; no confundirlas con una instantánea exacta de todas las variantes intermedias. La instantánea de la ronda anterior se conserva en `fuentes-ronda-anterior/`.

Queda abierta la verificación en hardware físico y la causa histórica de T-033; este trabajo no cierra el ticket. No se ejecutaron Java, suites globales, T-046 ni Stage 2. El bundle T-032 anterior permanece intacto.

## Auditoría posterior de las rutas de error (sin ejecución nueva)

Se inspeccionó el rollback alrededor de `execve_desde_hilo` y la publicación de la imagen. **No se modificó el kernel ni se repitieron builds/VMs** en esta ronda. Las observaciones automatizadas de posición de código están en `auditoria-errores-estatica.json`: no son tests funcionales ni amplían el 12/12 previo.

### E. EFAULT después de la publicación (defecto previo, todavía presente)

En `syscall/mod.rs:4072–4120`, se cierran FD_CLOEXEC, se publica `proc.cr3 = new_cr3`, se sustituyen pila/metadatos/nombre y símbolos; sólo después se valida `current_rsp`. Si esa comprobación falla se retorna EFAULT sin conmutar CR3 ni restaurar metadatos o descriptores. La identidad que conserva el scheduler ya puede nombrar el mm nuevo mientras la CPU vuelve por el frame viejo. La condición además comprueba distancia al fondo, pero no que quepan los **416 bytes completos** del frame hasta el límite superior (`FRAME_SS = 408`, más un qword).

No se ha demostrado que una syscall legítima produzca un `current_rsp` inválido; esto identifica un camino de error inconsistente y un control defensivo incompleto, no una escritura fuera de límites reproducida por usuario.

**Corrección prioritaria propuesta:** validar el frame completo con aritmética comprobada antes de asignar recursos o retirar hermanos. Después del punto de compromiso no retornar un errno recuperable con el estado publicado a medias. Revisar también la posibilidad de que se invalide el frame durante la transferencia de identidad; el kernel stack del llamador debe seguir siendo el mismo.

### F. Timeout previo al compromiso tras estacionar al líder (hueco residual del protocolo nuevo)

`execve_desde_hilo` puede haber solicitado el retiro del líder activo y después devolver EAGAIN al esperar a otro hermano o al CR3 remoto. Si el líder ya se estacionó, conserva `exec_retirando/exec_estacionado`; el llamador vuelve a su imagen antigua sin completar la transferencia ni deshacer el retiro. Incluso un timeout esperando al líder puede ir seguido de su estacionamiento tardío. Las banderas no se limpian en esas salidas de error.

El bloqueo del scheduler es deliberado para un exec exitoso, pero no constituye una política de aborto. Limpiar sólo la bandera **no es un rollback seguro**: el trampolín ya retiró la pila de kernel del líder y su contexto no debe volver a ejecutarse como si nada. Tampoco se deben devolver marcos del mm compartido mientras siga activo en un hermano.

**Corrección prioritaria propuesta:** definir una frontera de no retorno para la transferencia del líder y una política explícita de fallo: o completar la adopción de identidad con recursos antiguos conservados antes de devolver EAGAIN, o terminar el grupo mediante una ruta que posea correctamente la continuación de consola y espere quiescencia. Requiere una sonda dedicada de timeout **previo** al compromiso; la inyección syscall 498 sólo prueba el timeout **posterior** a la conmutación y no cubre este caso. No se ha reproducido dinámicamente este hueco.

### G. Recursos de la imagen candidata perdidos al fallar el retiro

La rama `Err(e)` de `execve_desde_hilo` en `syscall/mod.rs:4051–4053` devuelve la pila contigua nueva, pero no libera `new_cr3`, los marcos/referencias de la imagen ni las páginas extendidas de argumentos. `free_address_space` por sí sola tampoco recoge todos los marcos no rastreados: su contrato actual deja esa devolución a los helpers de rangos y al propietario de la pila. Una solución de rollback debe centralizar esa propiedad, no añadir una llamada aislada susceptible de doble liberación.

La raíz candidata todavía no está publicada en esa rama: no se identificó un acceso remoto a ella. El riesgo observado es fuga/agotamiento por errores repetidos, no un use-after-free remoto demostrado. Otras salidas tempranas de preparación de imagen también necesitan la misma disciplina.

### Orden de continuación

1. Validación completa del frame antes de cualquier cambio irreversible.
2. Resolver primero la política de aborto de transferencia del líder; no ocultarla limpiando banderas.
3. Introducir propiedad transaccional de la imagen candidata y rollback único de los recursos realmente adquiridos.
4. Sólo entonces validar EFAULT/EAGAIN y timeout precompromiso con fixtures dirigidos, sin Java ni suites globales.

Los resultados previos siguen siendo válidos para sus rutas exitosas y para el timeout postconmutación probado. **No certifican estas ramas de error ni el lifecycle completo. T-033 continúa abierto.**

## Corrección acotada E: validación temprana y completa del frame

Se corrigió la observación E. `exec_frame_valido` comprueba el tamaño real `process::signals::KERNEL_FRAME_SIZE` (416 bytes) mediante `checked_add`, el orden de los límites y el margen inferior previo de 256 bytes mediante `checked_sub`. El extremo final puede coincidir exactamente con `kernel_stack_top`; un exceso de un byte se rechaza.

`sys_execve` valida al entrar, antes incluso de copiar el path, crear `new_cr3`, retirar hermanos, cerrar CLOEXEC o publicar metadatos. Se eliminó el retorno EFAULT tardío asociado a ese control. En el intercambio de identidad no se reemplazan los campos de kernel stack del llamador; éste sigue usando el frame validado. Esto no elimina otros errores/efectos parciales de exec ni supone resolver las observaciones F y G.

### Evidencia de esta corrección

- **14/14 controles estructurales PASS**, incluidos orden previo a preparación/compromiso y ausencia de ese EFAULT después de publicar `proc.cr3`.
- **8/8 tests host Rust PASS**: se extrae y compila el predicado real de `syscall/mod.rs` con el tamaño real declarado por el kernel, no una reimplementación en Python. Casos: fin exacto, exceso de un byte, RSP en top, RSP bajo bottom, márgenes 255/256, overflow y límites vacíos/invertidos.
- Build normal BIOS/UEFI sin flags de inyección: **PASS**. ELF normal sin símbolos de hooks de inyección.
- QEMU BIOS/SMP sobre la imagen nueva: exec del líder **PASS**, exec secundario **PASS**, ambos con nueva imagen y salida 0.
- Logs `estructura-frame.log`, `frame-host.log`, `build-frame-normal.log`, `leader-frame-*`, `secondary-frame-*`; hashes en `SHA256SUMS-frame-normal`; fuentes de esta variante en `fuentes-frame/`. El runner conserva además sus aliases de último serial en `exec-serial.log` y `secondary-serial.log`, que ahora corresponden a esta ronda.

No se ha forzado un `current_rsp` inválido dentro de una VM: los tests host prueban el predicado y los controles estructurales su colocación. Las dos sondas VM son regresiones de las rutas exitosas, no inyección de EFAULT. Sin Java, suites globales, T-046, Stage 2 o hardware físico.

### Pendientes que permanecen

**F (aborto de transferencia del líder ante timeout precompromiso) y G (rollback completo de la imagen candidata) siguen sin corregir.** La continuación debe resolver su política de propiedad/aborto antes de introducir una liberación automática que pueda devolver marcos aún usados. T-033 permanece abierto.

## Corrección acotada G: propiedad y rollback de la imagen candidata

Se añadió `ExecCandidato` inmediatamente después de adquirir `new_cr3`. Es propietario de la raíz y, desde que se adquiere, de la pila contigua. Las salidas ordinarias previas al compromiso ejecutan su destructor; se retiraron las liberaciones manuales dispersas que podían duplicar o saltarse ese rollback. Justo antes de publicar `proc.cr3`, la raíz del guard se pone a cero, transfiriendo la propiedad al proceso.

El destructor exige que la candidata esté inactiva en todas las CPUs. Si existe pila contigua, retira primero su prefijo de PTE realmente mapeado y libera la asignación contigua una sola vez. Luego recorre de forma dispersa la mitad canónica inferior para liberar ELF/intérprete/argumentos extendidos con su conteo de referencias; finalmente libera las tablas privadas. Las PTE retiradas evitan devolver referencias de imagen dos veces al destruir tablas. Se rechaza una imagen que ya ocupa la ventana reservada para la pila antes de superponerle la asignación contigua.

También se devuelve explícitamente el marco todavía no instalado si falla el mapeo de una página de argumentos, y el cargador ELF devuelve su asignación si `map_page` falla antes de transferirla al mm. El guard no puede descubrir asignaciones nunca instaladas; de ahí estas dos devoluciones locales.

### Validación

- **17/17 controles estructurales PASS**.
- **4/4 tests host PASS** que compilan el `Drop` real con mocks de paging/asignador y verifican: candidato comprometido sin liberación, candidata sin pila, pila parcialmente mapeada retirada antes de una sola devolución contigua y rechazo de candidata activa antes de liberar. Son tests del protocolo de llamadas, no del asignador real.
- Build normal BIOS/UEFI **PASS**; ELF normal sin símbolos de hooks de inyección.
- QEMU BIOS/SMP: **tres E2BIG consecutivos PASS**, retornando a la imagen antigua, que sigue viva y sale 0. La prueba usa seis argumentos de 100000 bytes (cada uno inferior al límite individual), para fallar después de cargar la candidata y asignar/mapear su pila. `MemFree` tras cada intento: **436912, 436716, 436716 KiB** en la primera ejecución. La caída de 196 KiB entre el primero y el segundo queda dentro del umbral declarado de 256 KiB; no hubo caída adicional en el tercero. No se presenta como cero fuga exacta ni cubre recursos del heap del núcleo.
- Se repitió sólo ese fixture tras corregir el rótulo del runner, que decía erróneamente «imagen nueva» también para rollback; los marcadores del fixture siempre indicaron `old_image_alive=1`. Ambos logs se conservan. La segunda ejecución verifica también el umbral de memoria.
- Regresión sobre la nueva imagen normal: exec líder **PASS** y exec secundario **PASS**, nueva imagen y salida 0.
- Fuentes de esta variante en `fuentes-rollback/`, hashes en `SHA256SUMS-rollback-normal`, build y resultados `*-rollback-*`/`rollback-*`. Aliases de último serial del runner se actualizan en cada ejecución; las series específicas de esta variante se guardaron por separado.

### Límites y siguiente prioridad

El guard cubre las salidas ordinarias de preparación y el `Err` del retiro, pero **no se han forzado en VM todos los OOM, fallos parciales de mapeo ni EAGAIN del retiro**. Un abort del kernel o fallo de asignación que no desenrolle no ejecuta necesariamente un destructor; no se ofrece recuperación frente a ello.

**F sigue abierto:** resolver la propiedad de un líder ya estacionado cuando el exec secundario aborta antes del compromiso. Este parche devuelve los recursos candidatos de ese error, pero no restaura ni adopta la identidad antigua ni hace seguro el aborto del grupo. La siguiente corrección debe tratar esa máquina de estados; no limitarse a limpiar banderas. Sin Java, suites globales, T-046, Stage 2 o hardware físico. T-033 continúa abierto.

## Corrección acotada F: retiro cooperativo y cancelable del líder

Se sustituyó el SIGKILL interno usado para retirar al líder durante exec secundario por una solicitud cooperativa (`exec_retirando`). Primero se terminan/esperan los demás hermanos; sólo después se solicita el retiro del líder. La solicitud no altera `sig_pending`, `salir_solo`, estado de salida, fds o contexto de usuario.

### Protocolo implementado

- La tabla de procesos protege la publicación de la solicitud, la observación del acuse y la cancelación frente a la selección del scheduler.
- El scheduler no selecciona ranuras con solicitud de retiro ni ranuras estacionadas. Si el líder ya está fuera de CPU (sin `en_cpu` asignado y sin PID remoto), se estaciona bajo el cerrojo de la tabla. Si sigue activo, se le envía una IPI de replanificación y el retorno/tick de usuario observa la solicitud en `deliver_pending`.
- Esa observación se hace bajo la tabla; **antes de entrar al trampolín irreversible se adquiere BKL y se vuelve a comprobar la solicitud**. La cancelación también se decide tras retomar BKL. Así una observación previa a la cancelación no autoriza un estacionamiento tardío después de EAGAIN.
- El trampolín abandona el CR3 y difiere la pila de kernel como antes; publica el estacionamiento y la retirada del PID bajo el cerrojo de la tabla. No publica una muerte del líder ni libera su mm.
- Si vence el plazo sin acuse, se cancela la solicitud bajo tabla+BKL y se devuelve EAGAIN. Se comprueba defensivamente que no se está cancelando un líder ya estacionado. El guard de candidata de G devuelve los recursos preparados.
- Una vez recibido el acuse, se completa la adopción de identidad: no quedan retornos de errno por espera de hermanos o CR3 en esa parte de `execve_desde_hilo`. La ranura antigua mantiene `exec_estacionado=true` hasta que se elimina su PID, aunque una alarma/señal la despierte. El mm antiguo continúa protegido por la barrera postconmutación de `sys_execve`; no se presume que cero ranuras implique instantáneamente cero CR3 remotos.

EAGAIN no resucita a los hermanos ya terminados antes de solicitar el retiro del líder. Esta corrección asegura la cancelación del retiro del líder y la continuidad de la imagen antigua del llamador, no una transacción que restaure el grupo entero ni una prueba formal de todas las carreras con señales externas o exec simultáneos.

### Inyección y resultados

Syscall **497**, sólo bajo `portix_tlb_fault_test`, hace que el líder ignore el acuse cooperativo durante una única solicitud. Se ejerce la espera real de 200 ticks y su cancelación; el flag de prueba se desarma al terminarla. Es una simulación del acuse ausente, no una CPU físicamente colgada.

- **19/19 controles estructurales PASS**, incluidos orden de esperas antes de solicitar al líder, ausencia de errno después del acuse, revalidación bajo BKL, cancelación sin inyectar señales y exclusión de la ranura antigua hasta recogerla.
- Build test-only de la variante sincronizada **PASS**. QEMU BIOS/2 vCPU: exec secundario desde CPU 1 con líder en CPU 0 y acuse bloqueado devuelve **EAGAIN**; tras 300 ms de observación, el heartbeat del líder vuelve a avanzar; ambos hilos terminan y el proceso sale **0**. La serie registra cancelación y ningún marcador de líder estacionado. **PASS** de esta ruta; la ventana observada no es una prueba dinámica ilimitada de ausencia de estacionamiento tardío.
- Sobre la misma variante test-only, exec secundario sin bloqueo **PASS**, nueva imagen y salida 0.
- Build normal final BIOS/UEFI sin flags de inyección **PASS**. ELF sin `EXEC_TEST_SIN_ACUSE`, `exec_test_sin_acuse`, `T033_RETIRE_TIMEOUT` ni hooks anteriores de pérdida de acuse.
- Sobre la imagen normal final: exec secundario y exec del líder SMP **2/2 PASS**, nueva imagen y salida 0.

Logs definitivos: `cancel-synchronized-*`, `cooperative-secondary-synchronized-test-*`, `cooperative-*-normal-*`, `estructura-cancel.log`; hashes de test y normal separados en `SHA256SUMS-cancel-synchronized-test` y `SHA256SUMS-cooperative-normal`. Fuentes finales en `fuentes-cooperative/`. Los builds/pruebas intermedios también se conservan, pero no sustituyen a estos resultados de la variante sincronizada. Los aliases de último serial del runner cambian al ejecutar cada caso; se guardaron copias específicas.

Las observaciones E/F/G tienen ahora correcciones acotadas y evidencia dirigida, con sus límites registrados. No se han forzado todos los OOM/mapeos fallidos, carreras con señales externas o exec simultáneos, ni un fallo real de CPU. No se atribuye causa al timeout histórico de Java ni se cierra T-033. Sin Java, suites globales, T-046, Stage 2 o hardware físico; bundle T-032 anterior intacto.

## Auditoría adicional de exclusión de exec (sin cambios ni ejecuciones)

Se documentaron dos garantías todavía no establecidas en [T033_EXEC_CONCURRENCIA.md](T033_EXEC_CONCURRENCIA.md): BKL se suelta durante el retiro y no identifica un propietario de transacción de exec por grupo; el éxito de `esperar_sin_cgn` puede provenir de una observación anterior a retomar BKL (`ok || cond()`). No se reprodujo una carrera ni se demuestra que la condición se invalide: la estabilidad requiere exclusión/monotonía aún no acreditada frente a exec competidores. Los PASS anteriores no cubren dos solicitantes simultáneos. Próximo paso propuesto: propiedad explícita por grupo, transferencia/rollback de esa propiedad y revalidación del acuse antes de adoptar identidad. No se modificó kernel ni se ejecutaron pruebas en esta ronda. T-033 sigue abierto.

## Propiedad de exec por grupo implementada

Las garantías pendientes de la auditoría de exclusión recibieron una corrección acotada: adquisición por grupo bajo tabla, token sin puntero a ranura, transferencia del token al adoptar identidad y liberación antes de ptrace/handoff que no retorna. Solicitud, acuse y cancelación verifican propietario; el acuse se revalida después de retomar BKL antes de transferir identidad. [Implementación, pruebas y límites](T033_EXEC_CONCURRENCIA.md).

Resultados: **22/22 controles**, **4/4 tests host con tabla simulada**, contención SMP dirigida (holder de guard real y competidor exec real) PASS; cancelación con liberación del propietario PASS; build normal BIOS/UEFI PASS sin hooks; exec líder/secundario con dos reemplazos consecutivos por fixture **2/2 PASS**; tres E2BIG consecutivos PASS sobre la imagen normal. No se ejecutó una campaña de dos exec completos simultáneos ni se certifican las demás syscalls/señales del grupo. Fuentes `fuentes-owner/`, hashes de imagen test/normal separados. T-033 sigue abierto, sin Java ni suites globales.

## Admisión de nuevos hilos excluida durante exec

Se corrigió la ventana estática por la que un clone podía empezar a añadir un hermano después del barrido de retiro. `process_clone_thread` exige BKL y comprueba el propietario del grupo bajo tabla **antes** de reservar ranura/pila; mientras está ocupado devuelve None, traducido a EAGAIN por clone/clone3. No se reprodujo una corrupción previa causada por esta ventana.

**24/24 controles PASS**; holder real en CPU 1 y creación desde CPU 0: EAGAIN, ningún closure rechazado ejecutado y creación/join recuperados al liberar la propiedad, PASS. Builds test y normal BIOS/UEFI PASS, normal sin hooks. Regresión en imagen normal final: exec líder/secundario **2/2 fixtures PASS**, dos reemplazos consecutivos cada uno. [Alcance preciso y límites](T033_EXEC_CONCURRENCIA.md). Fuentes `fuentes-clone-owner/`, hashes test/normal separados. Sin Java ni suites globales; T-033 permanece abierto.

## Revisión estática de salidas extraordinarias

Se contrastaron los guards de exec con las rutas que no desenrollan Rust. La liberación explícita precede a ptrace y al handoff noreturn del AP; los retornos ordinarios conservan el orden de rollback. Existe una terminación directa desde `wait_hlt_preemptible`, pero no se demostró su alcanzabilidad con guard de exec vivo en los caminos inspeccionados. **No se identificó un nuevo defecto alcanzable ni se modificó kernel**. La búsqueda parcial de cargador/VFS/ext2/ATA no es una prueba completa del grafo. [Detalle, contratos y límites](T033_AUDITORIA_SALIDAS.md). Sin builds o pruebas nuevas, Java o suites globales; T-033 sigue abierto.

## IF de la espera pospublicación

Corregida la asimetría de `sys_execve`: guarda IF antes de soltar BKL y lo restaura antes de retomarlo tras la espera del CR3 antiguo. 26/26 controles estructurales PASS y control negativo de la rama anterior. **Continuación completada: build normal exit 0 y QEMU SMP líder/secundario 2/2 PASS; imágenes normales actualizadas.** No acredita cobertura dinámica de la espera pospublicación ni mide IF. [Detalle y límites](T033_EXEC_IF.md). No atribuye causalidad Java ni cierra T-033.

## Medición de IF en timeout pospublicación

**Medición dirigida IF/timeout:** build test exit 0 y sonda 498 PASS: `before=0 after=0 bkl=1`, retención mm/pila y nueva imagen con salida 0. Build normal final exit 0, sin hooks/marker, SMP líder/secundario 2/2 PASS; 27 controles estructurales. No acredita IF=1, salida por éxito ni CPU físicamente atascada. [Detalle y límites](T033_EXEC_IF.md). T-033 sigue abierto.

## Dispatch en vuelo y retiro de hermanos

**Dispatch frente a retiro (auditoría estática):** `pick_next_ready` reserva `en_cpu` antes de publicar `pid_actual`; el AP ocioso prepara el contexto sin BKL. El retiro de hermanos consulta sólo `pid_actual` y puede decidir desmontar una reserva remota aún no publicada. Consulta y desmontaje no comparten una transición atómica de tabla. **Carrera identificada en código, sin reproducción QEMU ni parche en esta ronda.** El muestreo de CR3 por sí solo no excluye dispatch en vuelo. [Interleaving y contrato de corrección](T033_DISPATCH_RETIRO.md). T-033 abierto; no causalidad Java.

## Corrección de la decisión de retiro/dispatch

**Corrección de retiro/dispatch aplicada:** decisión de dueño (`en_cpu` más PID remoto) y marca irreversible `retiro_reclamando` bajo el mismo lock de tabla que usa el selector. El scheduler y `set_current` excluyen la marca; limpieza fuera del lock, bajo contrato BKL. 30/30 controles, build normal exit 0 y SMP líder/secundario 2/2 PASS, sin hooks inspeccionados. **Sin pausa determinista de la ventana ni garantía global para todos los llamadores de `process_exit`.** [Implementación y límites](T033_DISPATCH_RETIRO.md). T-033 abierto.

## Sonda de dispatch retenido antes de publicar PID

**Reserva de dispatch antes de publicar PID, sonda dirigida:** PASS en kernel corregido con pausa real entre `pick_next_ready` y `preparar_cpu_para`; retiro remoto detectó `en_cpu`, conservó pila/ranura y dejó SIGKILL antes de liberar AP. Nueva imagen, exec consecutivo y salida 0. 31 controles; builds test/normal exit 0; normal final SMP líder/secundario 2/2, sin hooks inspeccionados. No se reprodujo el kernel antiguo ni se certifican todos los interleavings/rutas de cierre. [Evidencia y límites](T033_DISPATCH_RETIRO.md). T-033 abierto, causalidad Java no demostrada.

## Cierre directo de líder y publicación de Zombie

**Cierre directo del líder, auditoría estática:** señal fatal en secundario llega a `cerrar_lider_dormido` sin decisión de dueño; para líder con padre puede publicar Zombie sin handoff de pila/CR3. waitpid puede recogerlo y `process_exit` libera pila antes de su barrera de CR3 remoto. `exit`/`exit_group` también tienen ramas de cierre directo tras consulta aislada de PID, sin reconocer reserva `en_cpu`. **Sin reproducción, parche, build o pruebas nuevas; corrección pendiente.** No cubierto por la sonda de líder de consola. [Rutas y contrato](T033_CIERRE_LIDER.md). T-033 abierto, no causalidad Java.

## Cierre del líder desde contexto propio

**Cierre del líder corregido:** los tres llamadores usan solicitud por PID bajo tabla y BKL; ya no cierran/publican Zombie desde otro hilo. El líder conserva estado final y termina desde su contexto (fds locales, handoff pila/CR3, luego Zombie). 34/34 controles, build normal exit0, nueva sonda padre/hijos exit42+SIGTERM15 recogidos PASS; exec SMP líder/secundario 2/2 y sólo wait-dormido0/42 2/2 PASS. Sin pausa determinista de dispatch del líder ni garantía global de todos los `process_exit`. [Cambio y límites](T033_CIERRE_LIDER.md). T-033 abierto, no causalidad Java.

## Sonda de cierre con líder reservado y PID sin publicar

**Sonda determinista de líder reservado:** PASS en kernel corregido: AP retiene al líder hijo antes de publicar PID, secundario CPU0 inicia señal fatal, solicitud conserva `zombie=0 stack_owned=1` y deja señal interna. Al liberar AP, el padre recoge signal15 y sale0. 35 controles; builds test/normal exit0; normal final sin hooks, cierre padre/hijos + exec secundario/líder 3/3 sondas PASS. No kernel antiguo negativo ni cobertura exhaustiva de `process_exit`. [Evidencia y límites](T033_CIERRE_LIDER.md). T-033 abierto, no causalidad Java.

## Llamadas directas a process_exit y recuperación ISR

**Auditoría de llamadas directas a `process_exit`:** sólo queda un publicador Zombie (trampoline con handoff), respaldando waitpid ordinario tras el arreglo de líder. Pendiente: `try_recover_ring3`, alcanzable desde #UD/#GP y fallos sin manejador, desmonta al actual antes de dejar su pila y prepara parcialmente al siguiente sin publicar PID/TLS/debug mediante el helper común. `kill_current_process` sólo apareció como definición, no se presume activo. **Sin parche, build ni pruebas nuevas en esta ronda; no reproducción.** [Inventario y corrección necesaria](T033_SALIDAS_DIRECTAS.md). T-033 abierto, no causalidad Java.

## Unificación de cierre fatal desde ISR

**Salida fatal ISR corregida:** `try_recover_ring3` ahora toma BKL y converge en señales/grupo + trampoline local; se elimina reclamación directa sobre pila activa y cambio parcial del entrante, además del helper privado sin referencias. Señales explícitas por callsite. 38 controles, build normal exit0; UD2 real líderCPU0/secundarioCPU1 recogidos como SIGILL4, cierre de grupo y sucesor PID/TLS PASS; exec normal líder/secundario 2/2. Quedan tres callsites directos de `process_exit`. Otros vectores/ptrace/Ring0 sin validación dinámica nueva. [Cambio y límites](T033_SALIDAS_DIRECTAS.md). T-033 abierto, no causalidad Java.

## Precondición de reclamación de ranura y pila

**Contrato fail-closed de `process_exit`:** exige BKL y, bajo tabla, SIN_CPU más retiro exclusivo o transferencia de pila; rechaza liberar su propia pila activa y overflow antes de borrar identidad/devolver memoria. 40 controles, 4 host del predicado real, build normal exit0 y 3 sondas dirigidas PASS (UD2/grupo/wait/sucesor PID-TLS, exec secundario y líder). Sin inyección negativa en QEMU ni prueba formal de estado CPU. [Contrato y límites](T033_EXIT_CONTRATO.md). T-033 abierto, no causalidad Java.
