# T-033: contrato fail-closed antes de reclamar una salida

## Objetivo

Después de unificar las salidas ISR, quedan tres llamadores directos de `process_exit`: retiro de hermanos, trampoline local y waitpid. Se convierte su precondición de propiedad en comprobaciones de producción antes de borrar identidad o devolver memoria. Es defensa adicional, no una nueva reproducción de corrupción.

## Cambio

1. `process_exit` exige BKL al entrar.
2. Una vez encontrada la identidad, bajo `PROCESS_TABLE`, exige:

```rust
en_cpu == types::SIN_CPU && (retiro_reclamando || kernel_stack_base == 0)
```

- `retiro_reclamando` es la reserva irreversible adquirida bajo tabla por el retirador sin dueño; el scheduler excluye esa ranura.
- `kernel_stack_base == 0` representa transferencia de la pila a la ranura diferida de su CPU por el trampoline. **No significa que esa pila ya no esté ejecutándose**: puede seguir activa, pero ya no pertenece al Process y no se devuelve desde `process_exit`.
- Ninguna marca o pila transferida permite ignorar `en_cpu != SIN_CPU`.

3. Si la ranura aún posee una pila no nula, captura RSP y rechaza que caiga dentro de ese bloque. El cálculo del extremo usa checked_add y rechaza overflow. Esto impide que una marca de retiro incorrecta autorice liberar la pila local aún activa.
4. Sólo después se permite limpiar la ranura y continuar con la reclamación existente. La eliminación de perfil (`forget_process`) se movió después de validar el contrato y soltar la tabla, evitando efectos sobre el perfil antes de validar y sin añadir un nuevo orden de locks anidados.

Las infracciones causan panic: se detiene la reclamación, no se devuelve un errno ni se intenta continuar limpiando. Se prioriza evitar reutilización de memoria activa; no se promete disponibilidad ante un caller que viole el protocolo.

## Contratos de los tres callers

| Caller | Precondición que aporta |
|---|---|
| `terminar_hilo_del_grupo` | Bajo tabla identifica dueño/reserva; sin dueño marca retiro y excluye dispatch, bajo BKL hasta consumirlo. |
| `process_exit_trampoline` | Cambia CR3, transfiere pila a diferida y limpia en_cpu antes de process_exit local. |
| `sys_waitpid` | Recoge Zombie publicado por el único trampoline del árbol actual, después de transferir pila y CR3. |

La barrera existente del mm remoto y las aserciones en free_address_space se mantienen: este contrato de ranura/pila no reemplaza la espera de CR3 ni el shootdown.

## Validación ejecutada

- **40/40 controles estructurales PASS**, incluidos orden de validación antes de borrar identidad, dealloc y limpieza de perfil, BKL antes de tabla y rechazo del overflow del rango de pila.
- **4/4 tests host PASS**, compilando el predicado escalar exacto extraído del kernel y la constante SIN_CPU real. Comprueban rechazo de CPU0/1/254 aun con claim o transferencia, rechazo sin claim de pila viva y aceptación de las dos formas permitidas. Harness conservado en `exit-contract-host.rs`; script `scripts/test_t033_exit_contract_host.py`.
- Build normal BIOS/UEFI exit0; fixture estático edición2021 exit0.
- QEMU BIOS SMP, **3/3 sondas PASS**: UD2 real en líder/secundario con wait SIGILL4, cierre del grupo y sucesor PID/TLS; exec secundario y exec líder, ambos con exec consecutivos. No hubo aserciones del contrato en esos caminos.
- Símbolos de hooks inspeccionados ausentes del ELF, marcadores de medición ausentes del raw; hashes finales verificados. Fuentes `fuentes-exit-contract/`, logs `exit-contract-*`, build `build-exit-contract-normal.log` y resumen `exit-contract-validation.json`.

## Límites

Los tests host verifican la política booleana sobre valores: **no prueban que la tabla de una CPU real describa correctamente su estado**. No ejecutan RSP privilegiado ni el asignador kernel, no provocan una infracción del contrato en QEMU y no prueban todos los interleavings. Los controles estructurales no son demostración formal de la vida útil de punteros.

La comprobación local de RSP no detecta por sí sola otra CPU sobre una pila; esa exclusión depende de en_cpu, reserva de retiro, PID publicado y del protocolo de handoff ya corregido. Una base0 falsa seguiría siendo una violación de esos contratos de origen; la nueva comprobación no la convierte en correcta.

La imagen final es normal, con aserciones de seguridad pero sin hooks de inyección. **T-033 sigue abierto y causalidad Java no demostrada.** Sin Java, suites globales, T-046, Stage2 ni hardware físico.
