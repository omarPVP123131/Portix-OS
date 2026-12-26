# T-074 — Cerrojo de PTE por tabla de hojas: modelo y evidencia local

**RFC-0008** propuesta 3: el cerrojo de actualización de PTE deja de ser uno por espacio de
direcciones (`cr3`) y pasa a ser uno por TABLA DE HOJAS (por región de 2 MiB). Los hilos de
un proceso que materializan páginas de hojas distintas trabajan en paralelo y los de la
misma hoja se turnan sobre la misma página de 4 KiB. Todos los tomadores son de una página
(no hay secciones críticas de dos entradas), así que no hay orden de cerrojos que mantener.

## Modelo

- Clave de hoja: `leaf_key(cr3, vaddr) = cr3 | ((vaddr >> 21) & 0x1FF)` — el `cr3` está
  alineado a página (bits 0-11 libres), el índice de la tabla hoja son 9 bits que caben en
  los bits 0-8, y dos claves iguales ⇔ la misma hoja del mismo espacio. `pub(super)` en
  `cow.rs`, consumida por `tables.rs` vía `crate::mem::paging::cow::leaf_key`.
- Tabla de cerrojos: `PTE_LOCKS` 64 → **128** cerraduras (hash `>> 57`);
  `pte_held` por CPU guarda la CLAVE (`u64`) y `with_leaf_locked` compara la clave del
  tomador con la que ya sostiene su CPU (reentrada en la misma hoja, sin flush).
- Renombres: `pte_lock(cr3)` → `pte_lock_leaf(cr3, vaddr)` y `try_pte_lock` →
  `try_pte_lock_leaf`; los cinco ficheros convertidos:

| Pieza | Tomadores convertidos |
|---|---|
| `cow.rs` | `mprotect_page` (`pte_lock_leaf`), `break_cow` rápido (`try_pte_lock_leaf`) y lento (`pte_lock_leaf`), `mark_*` vía `with_leaf_locked` |
| `lazy.rs` | `materialize_lazy`, `materialize_anonymous_fast` |
| `user_access.rs` | `private_copy_without_write` ×2 |
| `address_space.rs` | `remove_empty_tables` (entrada a entrada, sin anidar) |
| `tables.rs` | `map_page`: el chequeo de `pte_held` compara `== leaf_key(cr3, vaddr)` — evita el flush y el shootdown dentro del cerrojo |

- El manejador de #PF (`page_fault.rs`) ya abría la reserva anónima (`EC = 0x6`, sin
  bit de presente) sin el cerrojo grande también con hilos (`owns_cr3`, [2.2.0]); el COW
  (`EC = 0x7`) sigue exigiendo proceso sin hilos en la vía rápida: cambiar una página
  presente pide invalidar la TLB de los demás. El TEST 5034 ejercita la vía de hilos real:
  primera escritura de páginas anónimas (`EC = 0x6`) desde dos `CLONE_THREAD` a la vez.

## TEST 5034 (`userland/bin/test_posix/src/suite/leaf_pte_lock.rs`)

Dos hilos del MISMO proceso (`CLONE_VM|FS|FILES|SIGHAND|THREAD|CHILD_CLEARTID`, ctid
atómico con centinela 1 — el núcleo no pone el ctid al crear, sólo lo limpia a 0 al salir;
pila de 64 KiB `repr(C, align(16))`; el cuerpo no vuelve, `sys_exit_thread`):

- Fase 1: dos regiones anónimas alineadas a 2 MiB (comprobado: hojas distintas) que los
  dos hilos materializan A LA VEZ (512 páginas cada una, patrón por página).
- Fase 2: UNA región partida en dos mitades — la MISMA tabla hoja, los hilos se turnan.
- El principal espera los dos ctid, margen de retiro de ranura (modelo 4933) y verifica
  las 512 páginas de cada tramo: ni una pisada, perdida o duplicada.

Dos defectos del PROPIO test que la primera sonda destapó (quedaron como hallazgos):

1. Empaquetar `(base << 32) | páginas` en un `u64` TRUNCA la base: el mmap anónimo vive
   sobre `MMAP_BASE = 0x3000_0000_0000` y los bits ≥ 32 se pierden; el hilo escribía en
   `base & 0xFFFFFFFF` (una página residual de tests anteriores, presente de sólo lectura,
   `EC = 0x7`) → SIGSEGV. Corregido: base y páginas en atómicos separados.
2. `TID_A/TID_B` a 0: con `CLONE_CHILD_CLEARTID` el "join" compara contra 0 PERO el
   núcleo nunca los pone a distinto de cero al crear → el join no esperaba nada y el
   `verify` leía las páginas antes de que los hilos las escribieran (las 4 verificaciones
   en rojo). Corregido: centinela 1 antes de cada spawn (modelo de 4933).

## El bench `scale` vuelve a hablar

El renombre a inglés de las cargas (T-288/T-289) dejó tres `starts_with("fallos")` de
`userland/bin/linux-bench/src/scaling.rs` (líneas 293/298/317) sin matchear `failures_*`:
la línea con `vma_occupied/pte_occupied/reintentos` (LA evidencia del criterio de T-074)
dejó de imprimirse desde entonces. Corregido a `starts_with("fallos") || starts_with("failures")`.

## Evidencia local (TCG, `--load scale`, build/logs/profile_serial.log)

```
[SCALE] failures_threads: uno=20091 ciclos/op dos=28742 ciclos/op escala=1.39 waits_lock=0
[SCALE] failures_threads por fase: mmap 1993/6986 tocar 13364/34331 munmap 4722/12862 (uno/dos); without_lock 30000 de 30000
[SCALE] failures_threads dos: without_lock 20000 de 20000 vma_occupied 31 pte_occupied 838 reintentos 0 shootdowns 70
[SCALE] failures_threads_with_lock: uno=20969 ciclos/op dos=26464 ciclos/op escala=1.58 waits_lock=0
[SCALE] failures_threads_with_lock dos: without_lock 20000 de 20000 vma_occupied 26 pte_occupied 1446 reintentos 0 shootdowns 74
```

Lectura: los 20 000 fallos de los hilos se resuelven TODOS sin el cerrojo grande
(`without_lock 20000 de 20000`), `reintentos 0` en las dos operaciones (el diseño
«sin intentos que abortan» se cumple: ni un descarte por tabla de VMA ni por cerrojo de
hoja ocupado en exceso), `shootdowns` anecdóticos (70/74 de 20 000: los mmap/munmap van
con el cerrojo grande y sus syscalls, 9/11 ciclos por página de fase). En TCG la escala
ruidosa (run previa del mismo binario: 1,12/1,38): el criterio del ticket es el número
KVM de la CI. Baseline KVM (RFC-0026 §6a): `fallos_hilos` ×1,22 con 4 385 reintentos y
4 376 `pte_ocupado` por 20 000; criterio del ticket ×1,5.

## Suite completa local (TCG, sonda de serie)

`run test_posix` en QEMU (`-smp 2`), EXPECTED 3328 → **3329** (+ el TEST 5034):

```
[TEST 5034] cerrojo de PTE por tabla de hojas (RFC-0008 prop. 3): dos hilos del mismo proceso materializan a la vez dos regiones de 2 MiB (hojas distintas) y las dos mitades de una region (la misma hoja) y las 512 paginas de cada tramo salen con su patron exacto: ni una pagina pisada, perdida o duplicada
=== ALL POSIX TESTS COMPLETED SUCCESSFULLY ===
```

(Las dos únicas `[EXCEPTION]` de la serie son hijos de fork que mueren por SIGSEGV a
propósito en los tests de señales/pkey, antes del TEST 4929 — esperadas.)

## Alcance de la validación

- Gates del anfitrión: build completo OK; `check_rules` OK (deuda congelada: 646);
  `unittest discover` 937 OK (skipped=7); `check_no_substrate` 553 con ticket abierto;
  `code_order` sin problemas; `merge_chunks EXPECTED=3329`.
- CI «Imágenes y release»: la primera correría de la cabeza (97e2527) falló en
  «Comprobaciones del repositorio» — el recuento de tickets de `PLAN_MAESTRO.md` había
  quedado en el estado PREVIo a T-075 (140/24) porque el commit de documentación de
  T-075 (3d4ad23) no llevaba `[full suite]` y `check_repo` no lo había vuelto a mirar.
  Corregido el recuento a 141/23 (4324c0e) — la CI que certifica este ticket es la de
  4324c0e.

## Certificación (CI con KVM)

Run 51945042505 de «Imágenes y release» en `4324c0e`: los 12 jobs en verde (los 6 trozos
de la suite completa, la suite rápida de la ISO, la imagen sin base, el fuzzer de 5 min,
«Comprobaciones del repositorio», «Construir imágenes» con «Arranque real en QEMU hasta
PID 1», «Perfil con KVM» y «Línea base con KVM» VERDES esta vez, y la red de las tres
tarjetas) y el job de «Certificación (unión de los trozos)» con «Todas las comprobaciones
esperadas y 0 fallos» → **3329/3329/0**. La fuente única queda en `docs/estado.json`
(`cert`: total 3329, failures 0, commit `4324c0e0c3915760ee72ac90ff5731ff30893d95`,
run 51945042505).
