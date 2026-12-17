# T-224 · `// SAFETY:` en `syscall/` y `mem/`

Árbol de T-224 sobre `8b8bc98` (el registro de la 2.2.0-alpha.15), nightly 2026-12-15, 2026-12-16.
Regla 7 de [RFC-0024](../../plan/rfc/RFC-0024-reglas-de-ingenieria.md); cómo se comprueba, en
[`../t214/despues.md`](../t214/despues.md).

## Antes

`scripts/deuda_safety.txt` en `8b8bc98`: 988 bloques sin `// SAFETY:` en `kernel/src`, 314 de ellos
en los dos directorios de T-224.

| Fichero | Bloques sin `// SAFETY:` |
|---|---|
| `kernel/src/syscall/mod.rs` | 187 |
| `kernel/src/mem/paging.rs` | 98 |
| `kernel/src/syscall/sueno.rs` | 9 |
| `kernel/src/mem/allocator.rs` | 9 |
| `kernel/src/syscall/futex.rs` | 4 |
| `kernel/src/mem/marcos.rs` | 4 |
| `kernel/src/syscall/cerrojos.rs` | 2 |
| `kernel/src/syscall/robusta.rs` | 1 |

`syscall/mod.rs` tenía 188 `unsafe {`; de ellos, 31 `slice::from_raw_parts` que veían estructuras
del núcleo como bytes para copiarlas al usuario, con el relleno incluido.

## Qué se hizo

- **Quitar el `unsafe` donde sobraba**, antes que comentarlo:
  - `kernel/src/mem/plain.rs` (nuevo): `unsafe trait Plain` (tipos sin relleno y válidos con
    cualquier patrón de bits) y `plain_struct!`, que declara la estructura e implementa `Plain`
    solo si cada campo es `Plain` y `size_of` es la suma de los campos (aserción en tiempo de
    compilación). Encima, `as_bytes`, `as_bytes_mut`, `slice_as_bytes(_mut)`, `read_from` (comprueba el
    tamaño, lectura sin alinear) y `zeroed`. Se declaran así 50 estructuras: 24 en
    `syscall/types.rs`, 23 en `syscall/mod.rs` (las de DRM, `LinuxCloneArgs`, `Flock`,
    `UserMouseEvent`, `UserFbInfo`, `KernelUtsName`, `Ucred`, `PollFd`, `OpenHow`, `MsgHdr`…), `UserRegs`
    y `Tms` en `process/types.rs` y `EpollEvent` en `process/mod.rs`.
  - El relleno que tenían ocho de ellas (`Flock`, `Statmount`, `SigAction`, `UserMouseEvent`,
    `EpollEvent`, `SysInfo`, `DrmVersion`, `MsgHdr`) pasa a ser un campo `_padN` a cero: antes
    esos bytes salían al usuario con lo que hubiera en la pila del núcleo.
  - Ayudantes con un solo `unsafe` documentado en vez de copias: `time::pit::read_tsc_now` (todos
    los `rdtsc` de `mem/` y `syscall/`), `park_stopped_current` (la espera del proceso parado, que
    estaba dos veces), `resume_current_running` (nueve copias), `exhaust_current_slice` (tres),
    `exit_via_trampoline` (tres) y `wake_sleepers` (cuatro).
  - `DIRFD_BASE`: de dos `static mut` a `Spinlock<DirfdBase>`.
  - `copy_user_str_array` deja de ser `unsafe fn` (solo usaba `copy_from_user`); cuatro
    `write_bytes` que volvían a borrar una página ya entregada a cero (`asignar_marco_usuario`), fuera.
- **Comentar lo que queda**: cada `unsafe` de `mem/` y `syscall/` lleva `// SAFETY:` con la razón
  (de quién es la memoria, quién puede cambiarla entretanto y qué lo impide).
- **`#![deny(clippy::undocumented_unsafe_blocks)]`** en todos los ficheros de `mem/` y `syscall/`,
  también `mem/mod.rs` y `syscall/mod.rs`.

## Errores que salieron al justificar cada `unsafe`

| Dónde | Qué pasaba | Arreglo |
|---|---|---|
| `paging::fallo_ud_espurio`, `leer_codigo` | leían el código del programa por la identidad física, que puede tener mapeada memoria de usuario baja | por `phys_to_virt` |
| `paging::WORST_BREATH_LOCATION` | puntero y longitud en dos estáticos: se podía leer uno nuevo con el otro viejo | un `AtomicPtr<Location>` |
| `contar_paginas_usuario_presentes`, `quitar_tablas_vacias` | veían una tabla de páginas como `&[u64]` mientras el fallo rápido la cambia sin el cerrojo grande | entrada a entrada con `read_entry` (volátil); `quitar_tablas_vacias` lee con `cerrojo_pte` tomado |
| `asignar_marcos_usuario_contiguos(0)` | `Layout` de tamaño 0 para `alloc_zeroed` | `None` |
| `allocator.rs` | `unsafe impl Sync`/`Send` que no hacían falta (`AllocStats`, `BuddyInner`, `BuddyAllocator`) | quitados |
| `ProcessTable::new` | ranuras con `MaybeUninit::uninit()` que después se leían sin haber escrito nunca | `MaybeUninit::zeroed()` |
| `futex::poner_listo` | escribía en las ranuras por un puntero sacado de la guarda | `iter_mut` bajo la guarda; la reentrada se documenta como la excepción de T-005 |
| `saved_cs_from_rsp` | sin marco (`current_rsp` 0, llamadas internas) leía `0 + 384` igualmente | da 0, un CS de ring 0 |
| `FUTEX_LOCK_PI` | tras dormir (sin el cerrojo grande) volvía a tocar la palabra sin validarla | se valida otra vez |
| `sys_mremap` con `MREMAP_MAYMOVE` | copiaba el origen sin comprobar que estuviera mapeado: un hueco paraba el núcleo | **T-243**, abajo |

## T-243: `mremap` con un hueco en el origen

Fase 6 de `portix-fuzz` (`mremap_with_hole_faults`): tres páginas, se desmapea la segunda y se
mueve el rango de las dos primeras a tres páginas (la tercera, ocupada, impide crecer en el sitio).

**Antes** (el árbol de T-224 con el `sys_mremap` de `8b8bc98`, `headless_runner.py --solo binary`):

```
[*] Starting Phase 6: mremap of a range with a hole...
[EXCEPTION] #PF CR2=0x0000300000005000 EC=0x0000000000000000 RIP=0xFFFFFFFF802DC4AC PID=236 'portix-fuzz'
[EXCEPTION-K] page_fault cpu=0 pid=236 RIP=0xFFFFFFFF802DC4AC RSP=0xFFFFFFFF84D4FD38 EC=0x0000000000000000 CR3=0x0000000004D54000
```

Fallo de página del núcleo en la página desmapeada; el invitado no vuelve a responder y las pruebas
siguientes fallan sin salida por la serie.

**Después:** `[PORTIX-FUZZ-PASS]` exige la fase 6 y la prueba «ELF: /bin/portix-fuzz 10,000 Syscall
Stress & Resilience Fuzzer» pasa en la suite completa (abajo), con el bench del núcleo (T-011)
detrás también en verde.

## Después

`python3 scripts/verificar_reglas.py --actualizar-deuda`:

```
[INFO] scripts/deuda_safety.txt: 988 -> 673 entradas
```

Los 314 de `mem/` y `syscall/` y uno de `time/pit.rs` (el `rdtsc` de `read_tsc_now`). En
`syscall/mod.rs` quedan 76 `unsafe {`, todos con `// SAFETY:`.

`python3 scripts/verificar_reglas.py`:

```
[PASS] Reglas de RFC-0024: el núcleo y el cargador UEFI compilan con #![deny(warnings)] y nada lo anula
[PASS] Reglas de RFC-0024: ningún unsafe nuevo o modificado sin // SAFETY: (deuda congelada: 673 en scripts/deuda_safety.txt); clippy en deny en los módulos sin deuda
```

`python3 scripts/clippy_safety.py`:

```
    Checking kernel v2.2.0-alpha.15 (/home/user/Portix-OS/kernel)
    Finished `release` profile [optimized + partial debuginfo] target(s) in 3.40s
[PASS] clippy: los módulos sin deuda de // SAFETY: siguen sin ella
```

Con `let _probe = unsafe { core::ptr::read_volatile(&0u8) };` sin comentario al principio de
`alloc_page` (`syscall/mod.rs`), el mismo comando falla:

```
src/syscall/mod.rs:19:18: error: unsafe block missing a safety comment
error: could not compile `kernel` (bin "kernel") due to 1 previous error
[FAIL] clippy: bloque unsafe sin // SAFETY: en un módulo sin deuda (o aviso de rustc)
```

(Lo mismo con un relleno implícito en `Flock`: la aserción de `plain_struct!` no deja compilar.)

## Comprobación

Local, árbol de T-224 con la versión 2.2.0-alpha.16, QEMU con TCG:

- `python3 scripts/build.py --no-run` y `python3 scripts/headless_runner.py` (suite completa):

  ```
  TOTAL: 3183 | PASSED: 3183 | FAILED: 0
  ```

- `python3 -u scripts/fuzz_syscalls.py --minutos 5 --cpus 2 --semilla 0x7225`:

  ```
  [FUZZ] 96 rondas, 2495696 llamadas, 0 paradas (0 distintas) en 5.0 min; semilla maestra 0x0000000000007225
  ```

- `timeout 290 python3 scripts/check_repo.py`: `Ran 803 tests`, `OK (skipped=5)`, salida 0; y los
  comprobadores (`tablero.py --comprobar`, `verificar_estado.py`, `verificar_semantica.py`,
  `verificar_enlaces.py`, `verificar_changelog.py`, `subir_version.py --comprobar`,
  `verificar_reglas.py`, `codigo_vivo.py`, `c_del_repo.py`) con salida 0.

## Certificación

Run 49923784701 (`85d27e2`): la construcción, todos los trozos de la suite completa, las comprobaciones del
repositorio y el trabajo `fuzz` en verde. Anotaciones:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3183 | PASSED: 3183 | FAILED: 0  (esperadas: 3183)
```

```
95 rondas, 4093967 llamadas, 0 paradas (0 distintas) en 5.0 min; semilla maestra 0x922e067d91eadd89
```
