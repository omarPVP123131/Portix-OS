# T-033: exclusión entre exec del mismo grupo y vigencia del acuse

## Estado y alcance

Auditoría estática posterior al retiro cooperativo. No se modificó el kernel, no se ejecutaron builds o VMs y no se repitieron Java, suites globales, T-046 o Stage 2. Las conclusiones identifican garantías todavía no establecidas; **no constituyen una reproducción de corrupción ni invalidan los PASS dirigidos anteriores**.

## 1. BKL no es un propietario de transacción por grupo

`syscall_dispatch` y el despachador Linux ejecutan la syscall bajo BKL. Sin embargo, `process::esperar_sin_cgn` suelta todos sus niveles mientras espera y permite a otra CPU entrar al núcleo.

En la ruta de exec inspeccionada:

- La preparación de `sys_execve` no reclama un propietario exclusivo del grupo.
- `ExecCandidato` posee recursos de una imagen no publicada, pero no excluye otro exec del mismo grupo.
- `exec_retirando` y `exec_estacionado` describen el retiro del líder; no identifican al solicitante ni una generación de solicitud.
- `terminar_hilo_del_grupo` deja SIGKILL interno y `salir_solo` en el hermano activo. Eso no interrumpe automáticamente su cuerpo de syscall: la entrega ordinaria ocurre en un tick/retorno adecuado. Si el hermano estaba esperando BKL para entrar en exec, puede obtenerlo durante la espera del primer exec antes de procesar la señal de retorno.

Por tanto, la serialización por BKL no basta por sí sola para excluir una segunda preparación/retirada de exec del mismo grupo durante una espera. Se requiere una justificación adicional o un propietario explícito. **No se ha ejecutado una sonda de dos exec simultáneos ni demostrado qué desenlace exacto produce ese interleaving en la VM.** No se afirma que ambos vayan a publicar ni que exista ya un use-after-free reproducido.

### Interleaving a controlar

1. A prepara candidata y entra en una espera de retiro soltando BKL.
2. B, hermano activo o pendiente de entrada al núcleo, obtiene BKL y empieza su propio exec antes de entregar su señal de retorno.
3. Ambos pueden solicitar terminar hermanos o manipular el retiro del mismo líder durante sus respectivas esperas.

Los tests previos usan un solo ejecutor de exec por grupo: no prueban este escenario.

## 2. El éxito de una espera puede ser un resultado anterior a retomar BKL

`esperar_sin_cgn` registra `ok = true` al observar la condición y, después de retomar BKL, termina con `ok || cond()`. Por cortocircuito no reevalúa la condición si ya había observado éxito mientras BKL estaba suelto.

Esto puede ser correcto para una condición monótona. En particular, el protocolo de retiro intentó hacer estable el estacionamiento hasta la transferencia. Pero esa estabilidad debe estar protegida frente a todos los propietarios/caminos capaces de retirar o reutilizar la identidad, no sólo frente a una reanudación normal del scheduler. Con exec concurrentes todavía sin propietario explícito, no se ha establecido esa garantía completa.

No se ha demostrado un acuse invalidado en ejecución. La observación concreta es que **no existe una revalidación incondicional tras adquirir BKL**; el riesgo depende de si otro camino puede cambiar legítimamente la condición durante el intervalo. No conviene cambiar indiscriminadamente todos los callers sin revisar la semántica de cada espera.

## Siguiente corrección acotada propuesta

1. Reclamar una transacción exclusiva de exec por grupo bajo `PROCESS_TABLE`, antes de preparar recursos o retirar hermanos. Otro solicitante del mismo grupo debe recibir un resultado definido sin tocar el retiro del propietario.
2. Conservar esa propiedad durante las esperas que sueltan BKL; no usar BKL como sustituto de esa propiedad.
3. Transferir explícitamente la propiedad si el hilo ejecutor adopta la identidad del líder. El rollback/Drop no debe seguir un puntero a la ranura antigua, que puede recogerse o reutilizarse.
4. Asociar solicitud y acuse a su propietario —y, si es necesario, generación—, de modo que una cancelación no pueda limpiar una solicitud ajena.
5. Revalidar la condición concreta de retiro bajo BKL y tabla antes de adoptar la identidad, o documentar una prueba de monotonía fundada en la exclusión anterior.
6. Probar una contención dirigida de dos solicitantes, la liberación de la propiedad al fallar la preparación/cancelación y el camino exitoso de exec secundario. Sin Java ni suites globales.

## Límites

La entrada de un exec competidor ya puede estar motivando un cierre fatal del grupo. La nueva política debe distinguir exclusión de transacción de gestión de señales: no se deben borrar SIGKILL externos ni presentar restauración de hermanos ya terminados. Las carreras con señales externas siguen sin una validación específica.

Las correcciones E/F/G siguen registradas como acotadas. **T-033 permanece abierto; no se atribuye causa al timeout histórico de Java.**

## Implementación posterior: propietario explícito y revalidación dirigida

Se implementó `ExecTransaccion` e `iniciar_exec`:

- La adquisición se hace bajo `PROCESS_TABLE`, por líder del grupo, antes de copiar path/preparar la imagen o retirar hermanos. Un segundo solicitante del mismo grupo recibe EAGAIN. Otros grupos conservan propietarios independientes.
- Un token global monotónico identifica la transacción; cero representa libre y un desbordamiento que reutilizara cero detiene el kernel. El guard contiene sólo el token, no un puntero a una ranura reutilizable.
- El destructor busca ese token bajo tabla y lo limpia donde siga perteneciendo a la transacción. La asignación de una ranura inicializa el campo a cero.
- En exec secundario, el token se mueve del líder antiguo al ejecutor junto con la identidad, bajo el cerrojo de la tabla; se borra de la ranura antigua antes de recogerla.
- La propiedad se libera explícitamente después de publicar la imagen y completar la decisión de reclamación/retención del mm antiguo, **antes** de las esperas de ptrace y del salto `noreturn` del AP al bucle ocioso. No se confía en Drop para desenrollar un salto que no retorna.
- Solicitud, acuse y cancelación comprueban el token. Después de retomar BKL se vuelve a evaluar el acuse concreto con su token antes de adoptar la identidad. No se cambió indiscriminadamente la semántica general de `esperar_sin_cgn`.

### Evidencia

- **22/22 controles estructurales PASS**.
- **4/4 tests host PASS**, compilando la implementación real de adquisición/guard con una tabla simulada: exclusión de miembros del mismo grupo hasta liberar, independencia entre grupos, transferencia del token a otra ranura y guard antiguo que no limpia un token distinto en una ranura reutilizada. No prueban el scheduler real.
- Build test-only BIOS/UEFI **PASS**. Los syscalls 495/496 existen sólo bajo `portix_tlb_fault_test`: consultan la ocupación y mantienen el guard real mientras sueltan BKL esperando un rechazo. Un hilo en CPU 1 mantuvo la propiedad y un exec real en CPU 0 recibió EAGAIN; se verificó liberación al volver del holder, liberación tras ENOENT, reintento exitoso y token libre en la imagen nueva: **PASS**.
- Con esa variante test-only, el timeout de retiro/cancelación también **PASS**, comprobando además que el propietario queda libre tras EAGAIN y que el heartbeat del líder se reanuda.
- Build normal final BIOS/UEFI sin flags de inyección **PASS**, ELF sin símbolos de hooks. Exec líder y exec secundario SMP **2/2 fixtures PASS**, cada uno realizando **dos exec consecutivos** antes de salir 0. El segundo reemplazo comprueba que no quedó un guard retenido tras la publicación ni tras el traspaso `noreturn` del AP.
- En la imagen normal, tres E2BIG consecutivos **PASS**, imagen antigua viva y salida 0; `MemFree` 436900→436704→436704 KiB, dentro del umbral declarado de 256 KiB. Esto comprueba continuidad de los errores preparados con propietario activo; no demuestra cero fuga exacta.

Logs y hashes separados en `docs/evidencias/t033-lifecycle/`: `estructura-owner.log`, `owner-host.log`, `owner-result.log`, `owner-cancel-release-*`, `owner-*-normal-*`, `SHA256SUMS-owner-test` y `SHA256SUMS-owner-normal`. Fuentes finales en `fuentes-owner/`.

### Límites que se mantienen

La contención SMP usa un holder de prueba que llama a la **adquisición real** y suelta BKL; el competidor sí ejecuta exec real. No equivale a una campaña de dos preparaciones completas de exec simultáneas ni a una reproducción de la corrupción hipotética descrita en la auditoría original. La exclusión está diseñada para impedir que la segunda preparación empiece.

El propietario excluye otros exec; no es una congelación general de todas las syscalls del grupo. No se han validado combinaciones arbitrarias con creación simultánea de hilos, señales externas, líder dentro de una espera de kernel, OOM o terminaciones `noreturn` ajenas a las rutas inspeccionadas. Tampoco se ha validado dinámicamente cada caller de la espera genérica. No se declara el lifecycle completo certificado.

T-033 sigue abierto y la causa del timeout histórico de Java no está demostrada. Sin Java, suites globales, T-046, Stage 2 ni hardware físico.

## Cierre acotado de admisión de hilos durante exec

La revisión posterior confirmó que `process_clone_thread` no consultaba `exec_transaccion`: durante una espera con BKL suelto podía empezar la creación de un hermano nuevo, aunque el ejecutor hubiera terminado el barrido anterior. Era una ventana estática; no se reprodujo previamente un fallo de reclamación causado por ella.

Se añadió el rechazo antes de `alloc_slot_and_pid`, de la asignación de pila de kernel y de publicar un hijo. La lectura del propietario del líder se hace bajo `PROCESS_TABLE`; se exige BKL al entrar en `process_clone_thread`. El camino inspeccionado mantiene BKL desde esa comprobación hasta publicar el hilo, por lo que no puede adquirir otro exec la propiedad en el intervalo. El único caller encontrado es `sys_clone`; `clone3` deriva en él. El retorno `None` se traduce a EAGAIN antes de escribir los identificadores de hijo del syscall.

### Resultados de esta variante

- **24/24 controles estructurales PASS**, incluidos el orden del rechazo, el contrato BKL y la propagación EAGAIN por clone/clone3.
- Build test-only BIOS/UEFI **PASS**. Se reutilizó el holder de propiedad real (syscalls 495/496 de prueba) en CPU 1, con el creador en CPU 0. La creación de hilo mediante la libc/Rust devolvió EAGAIN; el closure del hijo rechazado no se ejecutó. Después de soltar el holder se creó y recogió un hilo normalmente: **PASS**, salida 0.
- La sonda usa la ruta de creación que selecciona esa libc; no prueba por separado todas las combinaciones de flags ni ambas interfaces raw clone/clone3. La convergencia de esas interfaces se comprueba por código/controles estructurales.
- Build normal BIOS/UEFI sin flags de inyección **PASS**; ELF sin símbolos de hooks. No se añadió un nuevo syscall de prueba: el rechazo de clone sólo notifica al holder existente cuando se compila con el cfg de prueba.
- Sobre esa imagen normal final: exec secundario y exec del líder **2/2 fixtures PASS**, con dos exec consecutivos en cada uno y salida 0. Sus hilos iniciales también comprueban que la admisión ordinaria sigue funcionando sin propietario de exec.

Fuentes `fuentes-clone-owner/`, logs `estructura-clone-owner.log`, `clone-owner-*` y `build-clone-owner-*`; hashes separados en `SHA256SUMS-clone-owner-test` y `SHA256SUMS-clone-owner-normal`. El holder es una ventana controlada de propiedad: no es una campaña de todos los interleavings reales de clone con cada fase del cargador/retirador.

Quedan fuera las demás carreras con señales externas y terminaciones extraordinarias, y no se certifica el lifecycle completo ni hardware físico. T-033 sigue abierto; no se ejecutaron Java, suites globales, T-046 o Stage 2.
