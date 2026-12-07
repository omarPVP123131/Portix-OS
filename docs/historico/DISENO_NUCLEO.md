# Diseño del núcleo: compatible con Linux, no una copia

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: §2.1 en [RFC-0006](../plan/rfc/RFC-0006-sin-paradas.md), §2.2 en [RFC-0007](../plan/rfc/RFC-0007-protecciones.md), §2.3 en [RFC-0008](../plan/rfc/RFC-0008-objetos-y-concurrencia.md); la fase 0 es la etapa B; la 1, la A (CSPRNG) y la C; la 2, la D; la 3, la E. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

Estado: propuesta (2.2.0, commit `87c13d1`). Sustituye el método de «quitar el
cerrojo grande syscall por syscall» como guía del trabajo de rendimiento.

## 1. La promesa, dicha con precisión

«Jamás un kernel panic por Rust» no lo garantiza el lenguaje: Rust evita la
corrupción de memoria **en código seguro**, pero `panic!`, `unwrap`, `assert!`,
un índice fuera de rango o una petición de memoria fallida detienen el núcleo
igual que en C. La promesa que sí se puede cumplir y comprobar es:

> **Ningún programa de usuario, con o sin privilegios, puede detener el núcleo
> ni leer o escribir memoria que no sea suya.** Un error se convierte en un
> código de error (`EFAULT`, `ENOMEM`, …) o en la muerte de ese proceso, nunca
> en una pantalla roja.

Se comprueba con tres cosas: lints que prohíben las vías de pánico en el núcleo,
un fuzzer de syscalls en la CI que nunca debe parar la máquina, y la prueba
de recuperación de cada fallo de página del núcleo sobre memoria de usuario.

## 2. Auditoría (medida sobre `87c13d1`, 83 876 líneas en `kernel/src`)

### 2.1 Vías de parada del núcleo

| Vía | Cuántas | Dónde / comentario |
|---|---|---|
| `panic!` explícito | 9 | 5 en `mem/paging.rs` (shootdown de TLB sin acuse; uno lo añadió la 2.2.0 en `retirar_tablas_vacias_en_lote`), 1 OOM del montón (`main.rs:53`), 1 RAMFS sin montar, 2 en la macro de aserción de `serial.rs` |
| `unwrap()` / `expect()` | 12 / 3 | casi todos imposibles de fallar (`try_into` de un trozo de tamaño fijo); `exec rollback: stack unmap` y los dos `expect` de hilos en `process/mod.rs` no |
| `assert!` fuera de pruebas | 62 | 24 en `process/mod.rs` (invariantes del planificador) |
| Indexado con rango `[a..b]` | ~1 400 | cada uno puede entrar en pánico si el rango se sale |
| Montón agotado | siempre pánico | `alloc` no devuelve error: cualquier `Vec::push`/`Box::new` sin `try_` |
| Fallo de página del núcleo sobre memoria de usuario no resoluble | parada (`halt_loop`) | `copy_from_user`/`copy_to_user` validan y **luego** copian; no hay tabla de excepciones. Hoy lo protege el cerrojo grande; cada syscall que lo deja abre la carrera «otro hilo desmapea entre la validación y la copia» |
| `core::slice::from_raw_parts` sobre punteros de usuario | 75 en `syscall/mod.rs`, 2 en `cerrojos.rs` | acceso directo, fuera de las rutinas de copia |
| `unsafe` | 1 163 (`static mut`: 55) | `drivers` 281, `process` 229, `syscall` 203, `arch` 147, `mem` 124, `fs` 2 |

Sin `overflow-checks` en release: un desbordamiento aritmético no detiene el
núcleo, pero da la vuelta en silencio (errores lógicos y de seguridad).

### 2.2 Protecciones de seguridad frente a Linux

| Protección | Linux | Portix |
|---|---|---|
| NX (EFER.NXE) | sí | sí |
| SMEP (el núcleo no ejecuta código de usuario) | sí | **no** |
| SMAP (el núcleo no toca memoria de usuario salvo en las copias) | sí | **no** |
| UMIP (`sgdt`/`sidt` prohibidos en Ring 3) | sí | **no** |
| KPTI / mitigaciones Meltdown, Spectre, MDS | según CPU | **no** |
| ASLR de pila, `mmap`, PIE, vDSO | sí | **no**: pila en `0x7F00_0000_0000`, `mmap` en `0x3000_0000_0000` fijos |
| `getrandom` criptográfico | ChaCha20 sembrado con RDRAND/RDSEED, jitter, … | **no**: xorshift sembrado con `rdtsc` |
| `AT_RANDOM` (canario de pila y *pointer guard* de glibc) | 16 bytes aleatorios | **predecible**: derivado del contador del PIT |
| Páginas de guarda en pilas del núcleo | sí (`VMAP_STACK`) | no encontradas |
| seccomp, landlock, capabilities | sí | se aceptan sin aislar (ya documentado en `syscall/mod.rs:429`) |

Consecuencia para las comparaciones: parte de la ventaja medida frente a
Alpine (`stat` ×0,28, `open` ×0,30, `fork` ×0,60) es trabajo que Portix no
hace (KPTI, auditoría, LSM). Hasta tener estas protecciones, esas cifras no
se publican como «más rápido que Linux».

### 2.3 Errores de diseño de Linux que estamos repitiendo

1. **Cerrojo grande retirado a trozos.** Linux tardó 1996–2011. Cada excepción
   (intentos que abortan, marcas en la tabla de descriptores, reintentos de
   PTE) es una carrera posible; en la 2.2.0 aparecieron dos (pánico de shootdown,
   fuga de la tabla de posiciones).
2. **Cerrojos lector/escritor compartidos** donde Linux acabó usando RCU.
3. **Shootdowns síncronos que esperan acuse** y el pánico si no llega.
4. **Validar y luego usar** punteros de usuario (el `__user` de Linux al menos
   lo comprueba `sparse`; aquí nada lo comprueba).

Y fallos propios: descriptores que guardan una ruta en vez de un objeto,
`syscall/mod.rs` de 16 000+ líneas, mucho código con IF=0 y estructuras
globales (`DIRFD_BASE`, procfs, devfs, la tabla de procesos).

## 3. Principios

1. **La ABI de Linux es una capa, no el diseño.** `fork`, rutas, `errno`,
   señales se emulan en `syscall/`; por dentro hay objetos y primitivas propias
   (crear un proceso con imagen nueva sin copiar el espacio).
2. **Punteros de usuario con tipo.** `UserPtr<T>`/`UserSlice` no se pueden
   desreferenciar: solo `leer()`/`escribir()`, que devuelven `Result` y se
   recuperan del fallo de página con una tabla de excepciones (`EFAULT`, nunca
   parada). El compilador impide el «validar y luego usar». Es la ventaja real
   de Rust que Linux no tiene.
3. **Ninguna vía de pánico alcanzable desde usuario.** Montón falible
   (`try_reserve`, `try_new`), `#![deny(clippy::unwrap_used, expect_used,
   panic, indexing_slicing)]` por módulo a medida que se limpian, y las
   invariantes internas como `debug_assert!` más una vía de error.
4. **Cada objeto tiene dueño y cerrojo propios** (proceso, espacio de
   direcciones, VMA, fichero abierto, inodo). El cerrojo grande pasa a ser la
   excepción documentada.
5. **Lectura sin cerrojo con reclamación diferida** (épocas): VFS, rutas,
   tabla de procesos. La memoria liberada se reutiliza tras un periodo de
   gracia, no tras esperar un acuse; un acuse que no llega deja los marcos en
   cuarentena y sigue, en vez de detener la máquina.
6. **Seguro por defecto.** SMEP, SMAP, UMIP, NX en todo dato del núcleo
   (W^X), pilas del núcleo con guarda, CSPRNG, ASLR. Las cifras de rendimiento
   se miden con todo eso activado.

## 4. Fases

| Fase | Contenido | Criterio de hecho |
|---|---|---|
| **0. Sin paradas desde usuario** | tabla de excepciones para las copias de usuario; `UserPtr`; los 77 `from_raw_parts` de usuario a las copias; montón falible en syscalls; shootdown sin acuse → cuarentena; quitar `unwrap`/`expect`/`assert!` alcanzables; fuzzer de syscalls (procesos con hilos que desmapean mientras otros hacen syscalls) en la CI | el fuzzer corre N minutos por commit sin parada; lints en `syscall/` y `mem/` |
| **1. Protecciones** | CSPRNG (RDRAND/RDSEED + ChaCha20) para `getrandom` y `AT_RANDOM`; SMEP, UMIP; SMAP (exige la fase 0); W^X del núcleo; guardas de pila; ASLR de pila, `mmap`, PIE y vDSO; Spectre v1 en el índice de syscalls; KPTI solo en CPU vulnerables | prueba que verifica cada bit de CR4 y la aleatoriedad entre dos arranques; línea base KVM rehecha con todo activo |
| **2. Objetos y concurrencia** | descriptor → fichero abierto → inodo; cerrojo por VMA; épocas para VFS y procesos; dividir `syscall/mod.rs` por subsistema | el cerrojo grande ya no se toma en `read`/`write`/`stat`/`open`/fallos de página por diseño, no por intento |
| **3. Lo propio** | creación de procesos sin `fork` interno; aislamiento real (seccomp/landlock o un modelo de capacidades propio, emulando UID/GID en la frontera) | `posix_spawn`/`vfork` sin copiar; un sandbox que de verdad aísla |

El orden importa: la fase 0 hace segura cualquier retirada posterior del
cerrojo grande, y la fase 1 hace honestas las cifras.
