# T-033: análisis de causa raíz

## Síntoma histórico

`java -version` excedía 120 s de forma variable en kernel 118. En kernel 116 pasaba en 46,4 s; en kernel 114 excedía 120 s dos veces. La causa no se demostró en su momento.

## Cadena causal identificada

### 1. Sobrecoste extremo de TLB shootdown por página

Durante `java -version` se medió `tlb_shootdowns` pasando de **102 a 1 687 740** (delta **1 687 638**). La microsonda Rust (`scripts/sondas/t033_tlb.rs`) confirmó el mecanismo:

- Con CPU 0 y sin hilo remoto: **0/0** shootdowns para `mmap`/`munmap`.
- Con un hilo fijado a CPU 1: **4104/4100** shootdowns.

**Mecanismo**: `flush_tlb_page` invocaba `tlb_shootdown()` **por página**, no por lote. La JVM mapea 34 000+ páginas para `modules` mediante `mmap` `MAP_FIXED` sobre una reserva previa. Cada página generaba una IPI con acuse remota, ~1,8 ms cada una en QEMU TCG. 34 000 páginas × 1,8 ms ≈ **1,5 s con IF=0** en una sola syscall.

**Código original** (`kernel/src/mem/paging.rs`):
```rust
pub fn flush_tlb_page(vaddr: usize) {
    // ...
    if !crate::arch::smp::tlb_shootdown() {
        panic!("TLB shootdown de página sin acuse; marco no reutilizable");
    }
}
```
Cada invocación disparaba un shootdown completo (IPI a CPUs remotas + espera de acuse) por página.

### 2. Liberación prematura de marcos

En `sys_munmap`, `sys_mmap` y `madvise` se observaba en el código la liberación del marco **antes** de `unmap_page`. `flush_tlb_page` ignoraba el booleano del shootdown: si el shootdown remoto no completaba, el marco ya había sido devuelto al asignador y otra CPU podía conservar la traducción vieja, accediendo a memoria reutilizada.

**Consecuencia potencial**: use-after-free silencioso en espacios de usuario compartidos entre hilos, que puede manifestarse como corrupción de datos, fallos aleatorios o, en el peor caso, un cuelgue del sistema.

### 3. Carreras en el lifecycle de exec

La auditoría estática de `free_address_space`, `sys_execve` y `execve_desde_hilo` encontró múltiples huecos:

- **Defecto A**: `execve_desde_hilo` devuelve `Ok(false)` inmediatamente cuando el llamador no es un hilo secundario. El líder no ejecuta la terminación/espera de hermanos. En `sys_execve`, la espera `cr3_en_otra_cpu(old_cr3_pendiente)` está bajo `if era_hilo`. El líder podía alcanzar la liberación de tablas antiguas sin comprobar consumidores remotos.
- **Defecto B**: La pila de usuario se liberaba antes de la barrera de retiro (quiescencia del CR3). Un hilo que siguiera usando traducciones del espacio antiguo podía acceder a marcos ya reutilizables.
- **Defecto C**: `free_address_space` dependía de una precondición externa no comprobada (espacio retirado del scheduler y no cargado en ninguna CPU).
- **Defecto D**: Helpers de rangos (`free_user_pages_dispersos`, `free_user_heap_pages`) no verificaban que el shootdown remoto había completado antes de liberar marcos.

### 4. Defecto de dispatch vs retiro

`pick_next_ready` reserva `en_cpu` antes de publicar `pid_actual`; el AP ocioso prepara el contexto sin BKL. El retiro de hermanos consulta solo `pid_actual` y puede decidir desmontar una reserva remota aún no publicada. Consulta y desmontaje no comparten una transición atómica de tabla.

### 5. Cierre directo del líder

Señal fatal en secundario llega a `cerrar_lider_dormido` sin decisión de dueño. waitpid puede recoger Zombie y `process_exit` libera pila antes de su barrera de CR3 remoto. `exit`/`exit_group` también tienen ramas de cierre directo tras consulta aislada de PID.

## Relación con el timeout de Java

La evidencia dirigida demuestra que:

1. **El sobrecoste de TLB shootdown por página era real y masivo**: ~1,7 M shootdowns durante `java -version`, cada uno con costo de IPI y espera de acuse. Con IF=0, esto bloquea interrupciones y puede causar huecos de millisegundos en el reloj y en el scheduler.
2. **La liberación prematura de marcos era un riesgo concreto**: podía causar acceso a memoria reutilizada, corrupción de datos o cuelgue.
3. **Las carreras de exec y cierre del líder eran huecos estáticos**: no se reprodujeron dinámicamente, pero el diseño del protocolo no garantizaba la exclusión necesaria.

**Sin embargo, la causa exacta del timeout de 120 s no se ha demostrado de forma concluyente**. Lo que se ha demostrado es:
- El sobrecoste de shootdown por página (medido, no inferido).
- Los defectos de orden en la liberación de marcos (auditados en código, no reproducidos dinámicamente).
- Las carreras estáticas en el lifecycle de exec (identificadas en código, no reproducidas).

La revalidación dirigida con OpenJDK 21.0.12.1 mostró que `java -version` pasó en **7,4 s** (límite 120 s) después de las correcciones. Pero esto no certifica que el ticket esté cerrado, porque:
- La prueba fue dirigida/virtualizada, no una suite completa.
- No se ha reproducido el timeout histórico en el kernel vulnerable.
- Las pruebas son acotadas, no exhaustivas.

## Correcciones aplicadas

### Corrección de shootdown por lote (T-026)

`inicio_lote_tlb()` / `fin_lote_tlb()` agrupan las invalidaciones: mientras una CPU está "en lote", `flush_tlb_page` solo hace `invlpg` local y apunta que hay un shootdown pendiente; `fin_lote_tlb` lo difunde una vez. Esto reduce el número de IPIs de 34 000 a 1 por lote.

**Código actual** (`kernel/src/mem/paging.rs`):
```rust
pub fn flush_tlb_page(vaddr: usize) {
    // ...
    if LOTE_TLB[i].load(SeqCst) != 0 {
        LOTE_TLB_PENDIENTE[i].store(1, SeqCst);
        LOTES_TLB_AHORRADOS.fetch_add(1, Relaxed);
        return;
    }
    if !crate::arch::smp::tlb_shootdown() {
        panic!("TLB shootdown de página sin acuse; marco no reutilizable");
    }
}
```

### Corrección fail-closed de shootdown

`flush_tlb`, `flush_tlb_page` y el cierre de lotes ahora **panic** si no llega el acuse remoto, en vez de ignorar `false`. En `madvise`, `MAP_FIXED` ansioso, `mremap` y limpieza de rangos, primero se retira la traducción; los marcos de lotes `MAP_FIXED` se retienen hasta completar el shootdown.

### Corrección de lifecycle de exec

1. **Exec del líder**: retira y espera hermanos antes de publicar el nuevo espacio.
2. **Espera CR3 en camino secundario**: no depende de `era_hilo`.
3. **Eliminación de limpieza temprana**: por desigualdad local.
4. **Conservación de pila antigua**: hasta quiescencia; ante timeout se conserva junto a las tablas.
5. **`free_address_space` rechaza raíz activa**: defensa adicional.
6. **Helpers de rangos rechazan lotes externos**.

### Corrección de retiro/dispatch

- Decisión de dueño (`en_cpu` más PID remoto) y marca irreversible `retiro_reclamando` bajo el mismo lock de tabla que usa el selector.
- El scheduler y `set_current` excluyen la marca.
- Limpieza fuera del lock, bajo contrato BKL.

### Corrección de cierre del líder

- Los tres llamadores usan solicitud por PID bajo tabla y BKL.
- El líder conserva estado final y termina desde su contexto (fds locales, handoff pila/CR3, luego Zombie).
- Ya no cierran/publican Zombie desde otro hilo.

### Contrato fail-closed de process_exit

- Exige BKL y, bajo tabla, `SIN_CPU` más retiro exclusivo o transferencia de pila.
- Rechaza liberar su propia pila activa y overflow antes de borrar identidad/devolver memoria.
- Las infracciones causan panic: se detiene la reclamación, no se devuelve un errno.

### Propiedad de exec por grupo

- `ExecTransaccion` con token único, adquirido bajo tabla antes de preparar la imagen.
- Competitor del mismo grupo recibe EAGAIN.
- El token se transfiere con la identidad y se libera antes de ptrace/handoff `noreturn`.
- Solicitud, acuse y cancelación verifican token.
- El acuse se revalida tras retomar BKL antes de transferir identidad.

## Evidencia de medición

| Kernel | `java -version` | `tlb_shootdowns` | Notas |
|---|---|---|---|
| 114 | >120 s (2/2) | — | Timeout variable |
| 116 | 46,4 s | — | Pasa después de la clase |
| 118 | >120 s (aislada) | 102→1 687 740 | Delta 1 687 638 |
| 118 + correcciones | 7,4 s | 0→6152 páginas | PASS, 1 IRQ perdido |

## Conclusión

La **causa raíz principal** del timeout de Java es el **sobrecoste extremo de TLB shootdown por página** durante el mapeo masivo de `modules` por la JVM. Este sobrecoste se combinaba con:

1. **Liberación prematura de marcos**: shootdown ignorado, marcos reutilizados antes de quiescencia remota.
2. **Carreras en el lifecycle de exec**: líder libera tablas antiguas sin esperar consumidores remotos.
3. **Carreras de dispatch vs retiro**: reserva de `en_cpu` sin transición atómica.
4. **Cierre directo del líder**: Zombie publicado sin handoff de pila/CR3.

Estas deficiencias, en conjunto, podían causar:
- **Sobrecoste masivo**: ~1,7 M shootdowns, cada uno con IPI y espera, bloqueando interrupciones.
- **Corrupción silenciosa**: uso de memoria reutilizada entre hilos.
- **Cuelgue o muerte silenciosa**: AP en `halt_loop` por #BP, líder esperando a un llamador que nunca vuelve.

**Pero la causalidad exacta del timeout de 120 s no se ha demostrado de forma concluyente**. Lo que se ha demostrado es:
- El sobrecoste de shootdown (medido).
- Los defectos de orden (auditados en código).
- Las carreras estáticas (identificadas en código).
- La revalidación positiva (7,4 s con correcciones).

**T-033 sigue abierto**: no se ha reproducido el timeout histórico en el kernel vulnerable, no se ha ejecutado Java en la suite completa, no hay prueba en hardware físico, y no se ha demostrado formalmente que las correcciones eliminan todas las carreras posibles.
