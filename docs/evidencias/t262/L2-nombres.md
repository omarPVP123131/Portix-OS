# T-262 · Parte 2: los nombres de `mem/`, `arch/` y `boot/` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-262: los nombres del código de `kernel/src/mem/`,
`kernel/src/arch/` y `boot/` (también el cargador UEFI) pasan al inglés según el
[glosario](../../GLOSARIO_CODIGO.md). Los comentarios, las trazas y los textos siguen en español. La
parte 1 ([L1-particion.md](L1-particion.md)) partió los ficheros grandes sin renombrar nada. El método
es el de T-261 y T-076 ([L2-nombres.md](../t076/L2-nombres.md)).

## Antes

- La zona tenía 536 entradas en `scripts/deuda_nombres.txt`, en 35 ficheros. Por ejemplo
  `fin_lote_tlb`, `materializar_anonima_rapida`, `NucleoEstado`, `ContadorCpu`, `soy_dueno` o
  `ap_entrada_rust`, y dos ficheros con nombre en español: `mem/marcos.rs` y
  `arch/smp_trampolin.asm`.
- `scripts/code_order.py` no miraba los `.inc`. Al partir `stage2.asm` e `isr.asm` en la parte 1, los
  nombres que pasaron a `boot/stage2/*.inc` y a `arch/isr_macros.inc` dejaron de contarse: de ahí sale
  parte de la bajada de 10 250 a 10 115 de la parte 1. Al mirarlos aparecen cuatro nombres que no
  estaban en la deuda: `rd_lecturas`, `sin_punto`, `sin_modulo` y `entrante`.
- La deuda de nombres tenía 10 115 entradas en total, en 411 ficheros.

## Cambio

**Qué se renombra.** Se clasificó cada nombre según dónde se define y dónde se usa (545 nombres de
Rust, más las etiquetas de NASM):

| Grupo | Nombres | Qué se hace |
|---|---|---|
| Definidos en la zona (función, tipo, constante, estático, campo, variante, módulo, macro) y locales sin ambigüedad | 483 | Se renombran en la zona y en cada sitio de fuera que los nombra |
| Locales de la zona con un nombre que también se usa para otra cosa | 59: 46 ambiguos (`antes`, `fin`, `pila`, `siguiente`…), 5 genéricos que fuera son otra cosa (`inicio`, `indice`…) y 8 que son de otra zona pero también locales aquí (`ahora`, `ruta`, `estado`, `tipo`…) | Solo como variable local: nunca tras `.` o `::` ni delante de `::` |
| Definidos fuera de la zona (`TSC_ULTIMO_TICK`, `vfs::con_fs`, `crate::util`, `serial::bloque`…) | 3 que también se definen dentro, más los que solo salen como ruta | No se tocan: son de otras zonas |
| Operandos con nombre de `asm!` en `mem_intrinsics.rs` (`cola`, `palabras`) | 2 | No se tocan: salen en la plantilla, que es un literal y no cambia |

En algunos sitios el nombre general ya estaba en uso o no decía lo que era. Ahí se usa otro nombre solo
en ese fichero o función:

- `isr_gp_handler(marco)` → `hw_frame`, porque `frame()` ya es la función del marco capturado;
- `PerCpu::propio` → `self_ptr` (el puntero a sí mismo), y `propio` → `owns_cr3` en el #PF y →
  `own_frame` en `lazy.rs`;
- `nueva` → `new_table` en `tables.rs` (en el resto es `new_pte`);
- `PerCpu::nuevo` y `NucleoEstado::nuevo` → `new`, y las locales `nuevo` → `new_cr3` en
  `address_space.rs` y → `new_frame` en `cow.rs`.

Tras eso, ninguna función tiene dos nombres viejos que acaben en el mismo ni un nombre nuevo que choque
con uno que ya existía (`renombrar.py --comprobar`).

Algunos pares:

| Antes | Después |
|---|---|
| `marcos::asignar`, `marcos::liberar`, `asignar_sin_limpiar` | `frame_alloc::allocate`, `frame_alloc::free`, `allocate_uncleared` |
| `asignar_marco_usuario`, `liberar_marcos_usuario_contiguos` | `allocate_user_frame`, `free_user_frames_contiguous` |
| `materializar_perezosa`, `romper_cow_rapida`, `es_protegida` | `materialize_lazy`, `break_cow_fast`, `is_protected` |
| `inicio_lote_tlb`, `fin_lote_tlb`, `LOTE_TLB` | `start_tlb_batch`, `end_tlb_batch`, `TLB_BATCH` |
| `respirar`, `RESPIRO_PEOR_US` | `breathe`, `BREATHER_WORST_US` |
| `bkl::tomar`, `soltar_todo`, `retomar`, `soy_dueno` | `bkl::acquire`, `release_all`, `reacquire`, `is_owner` |
| `NucleoEstado`, `NUCLEOS`, `nucleos_en_linea` | `CoreState`, `CORES`, `cores_online` |
| `ContadorCpu::sumar`, `indice_actual`, `fijar_pid_actual` | `CpuCounter::increment`, `current_index`, `set_current_pid` |
| `ap_entrada_rust`, `ap_bucle_ocioso`, `ir_a_ocioso` | `ap_entry_rust`, `ap_idle_loop`, `go_idle` |
| `entrar_aviso_irq`, `MarcaAvisoIrq` | `enter_irq_notification`, `IrqNotificationMark` |
| `fpu::guardar`, `restaurar_de_senal`, `heredar` | `fpu::save`, `restore_from_signal`, `inherit` |
| `vmas::olvidar`, `recortar`, `Relleno::SinTramo` | `vmas::forget`, `trim`, `Fill::NoSpan` |
| `con_in`, `con_out` (cargador UEFI) | `console_in`, `console_out` |

La traducción sigue el glosario, también donde una palabra tiene dos: `liberar` un marco es `free` y
soltar un cerrojo es `release`; `arrancar` un AP es `boot`; un aviso de un dispositivo es
`notification`; una vuelta de bucle es `iteration`; `anotar` es `record`. `ContadorCpu::sumar` suma
siempre 1, así que es `increment` y no `sum`. El glosario gana 30 filas con los términos nuevos
(`respirar`, `latido`, `patada`, `rama`, `toma`, `respaldo`, `relleno`, `trampolín`, `sello`…).

**Ficheros:** `mem/marcos.rs` → `mem/frame_alloc.rs` y `arch/smp_trampolin.asm` →
`arch/smp_trampoline.asm` (con `git mv`). El binario pasa a `build/smp_trampoline.bin`: cambian
`build.py` (sin crecer: sigue en 3 142 líneas) y la ruta del `include_bytes!` de `smp.rs`.

**NASM.** 101 fichas en cinco ficheros, solo en código (las posiciones las da `code_order.strip_asm`):

- `stage2/disk_load.inc` y `long_mode.inc`: `.fin`, `.bloque`, `.hecho`, `.sin_punto`, `.sin_modulo` y
  `rd_lecturas` → `.out`, `.block`, `.done`, `.no_dot`, `.no_module` y `rd_reads`;
- `isr.asm` e `isr_macros.inc`: las macros `SWAPGS_ENTRADA`, `SWAPGS_SALIDA` y `LIBERAR_SALIENTE` →
  `SWAPGS_ENTRY`, `SWAPGS_EXIT` y `RELEASE_OUTGOING`, sus etiquetas locales (`%%from_kernel`,
  `%%incoming`, `%%proceed`), `.probe_frame`, `.resume_point` y el símbolo global
  `ipi_stub_spurious` (también en el `extern` de `idt.rs`);
- `smp_trampoline.asm`: `TRAMPOLINE_BASE`, los desplazamientos `D_STACK`, `D_ENTRY`, `D_INDEX` y
  `D_STAMP` (como en `smp.rs`), `start16`/`start32`/`start64`, `dead`, `gdt_start` y `gdt_end`.

**Cómo se renombra:**

- **Dentro de la zona** se cambia cada ficha de código por su nombre nuevo (2 335). Las posiciones las da
  `code_order.strip_rust`, que deja en blanco los comentarios y los literales.
- **Fuera de la zona** no se reemplaza en todo el árbol. Se compila el núcleo y cada error «no se
  encuentra `x`» se arregla en su fila y columna. Quedan 480 fichas en 61 ficheros (`procfs.rs`,
  `elf.rs`, `process/*`, `syscall/*`, `time/pit.rs`…). Seis de ellas solo las ve la variante desechable
  (`--cfg portix_tlb_fault_test`). Dos se arreglaron a mano: el `use` de `ipc.rs`, donde rustc señala el
  principio de la ruta, y las llamadas a `PerCpu::new()` dentro de la macro de `percpu.rs`.
- **Se deshacen los cambios que nombraban cosas de otras zonas.** Si el compilador no encuentra un
  nombre nuevo dentro de la zona, ese nombre era de fuera y vuelve al viejo.
- **Campos y variantes de tipos de la zona** que se saltaron por ir tras `.` o `::` (`RwSpin::estado`,
  `Tabla::cuenta`, los campos de `Entrada`) los señala el compilador y pasan al nombre nuevo.
- **Comentarios.** 154 citas entre comillas invertidas de un nombre renombrado apuntan al nombre nuevo,
  igual que las menciones `PerCpu.rsp_usuario`, `PerCpu.pila_nucleo` y `PerCpu.rdi_excepcion` de
  `isr.asm` e `isr_macros.inc`, las cabeceras de los dos ficheros renombrados y la ruta de
  `docs/MEMORY.md`. Los documentos históricos, el CHANGELOG ya publicado y las evidencias no se tocan.

**Scripts y pruebas del anfitrión:**

- `forensia.py` lee estáticos del ELF por su nombre: pasa a `CORES`, `TLB_ACKS`, `TLB_AP_KICKS`…
- `test_t033_tlb_reclamation`: 47 trozos siguen al código, también los dos `assertNotIn`, que si no
  pasarían sin mirar nada.
- `test_t033_exec_rollback_host`: los cinco dobles de su arnés de Rust (`cr3_on_other_cpu`,
  `is_protected`, `raw_pte`, `free_user_frames_contiguous`, `free_user_pages_scattered`).
- `code_order.py` mira también los `.inc`, como NASM, y `test_code_order` lo comprueba.

**Deudas:**

- `deuda_nombres.txt`: 10 115 → 9 388 entradas (`--actualizar-deuda`), en 359 ficheros. Bajan las de la
  zona y las de los ficheros de fuera que nombraban sus funciones.
- En la zona quedan 4 entradas, en 2 ficheros, todas de nombres que define otra zona: `util` en
  `isr_handlers.rs` (`crate::util`) y `bloque`, `con_fs` y `leer` en `vmas.rs` (`serial::bloque`,
  `vfs::con_fs` y el `leer` del sistema de ficheros).
- `deuda_safety.txt` sigue con 652 entradas. Su huella es el texto del bloque `unsafe`, así que las 45
  de bloques con nombres renombrados cambian de huella. Se emparejaron por orden los bloques de cada
  fichero en HEAD y en el árbol (renombrar no añade ni quita bloques) y `verificar_reglas` pasa: ningún
  bloque nuevo.
- `deuda_tamano.txt` sigue con 30 ficheros. En la zona ninguno pasa de 800 líneas.

## Prueba

- **Literales:** los 7 347 literales de cadena de `kernel/src` y `boot/efi/src` son iguales que en
  `22fb501` salvo uno, a propósito: la ruta del `include_bytes!` (`build/smp_trampoline.bin`). Las
  trazas no cambian.
- **Binarios:** con la build completa, `boot.bin`, `stage2.bin` y `smp_trampoline.bin` salen idénticos
  byte a byte a los de `22fb501`. En `isr.o`, `.text` y `.data` son idénticos y las reubicaciones tienen
  los mismos desplazamientos y tipos. Solo cambian los nombres de la tabla de símbolos, y el único global
  es `ipi_stub_espurio` → `ipi_stub_spurious`. `BOOTX64.EFI` difiere en 4 bytes, las dos marcas de tiempo
  (cabecera PE y directorio de depuración).
- **Compilación y comprobaciones:**
  - `cargo check` del núcleo (`#![deny(warnings)]`), también la variante desechable, el cargador UEFI y
    `scripts/build.py --no-run` completo.
  - `check_repo.py`, `verificar_reglas.py`, `code_order.py` y las 887 pruebas unitarias del anfitrión
    en verde.
- **Suite en QEMU:** `--trozo base` en local da 187/187/0. La suite completa la certifica la CI de este
  commit (`[suite completa]`).

## Resultado

- `mem/`, `arch/` y `boot/` usan nombres en inglés en todo lo que definen y en sus locales.
- Ningún fichero de la zona pasa de 800 líneas; el mayor es `boot/efi/src/loader.rs`, con 734.
- La parte 1 quedó certificada con la suite completa en la CI: **3293/3293/0**, run 50577089955,
  `a5c427b`.
- Suite completa en la CI: **3293/3293/0**, run 50584164436, `583ea43`, con todos los jobs en verde al primer
  intento.
