# RFC-0006 · Núcleo sin paradas provocadas desde usuario

- **Estado:** En discusión
- **Etapa:** B
- **Depende de:** RFC-0002 (texto de la promesa)
- **Tickets:** T-060 … T-066
- **Sustituye / absorbe:** `DISENO_NUCLEO.md` §2.1, principios 2–3, fase 0

## Problema (medido sobre `87c13d1`)

| Vía de parada | Cuántas |
|---|---|
| `panic!` explícito | 9: 5 por shootdown sin acuse (uno añadido en la 2.2.0 sin preguntar), OOM del montón, RAMFS sin montar, 2 en la macro de aserción |
| `unwrap`/`expect` | 12 / 3 |
| `assert!` fuera de pruebas | 62 |
| Indexado con rango que puede salirse | ~1 400 |
| Montón agotado | siempre pánico |
| Fallo de página del núcleo sobre memoria de usuario no resoluble | parada (`halt_loop`); copias de usuario que **validan y luego copian**, sin tabla de excepciones |
| Accesos directos a memoria de usuario fuera de las rutinas de copia | 77 `from_raw_parts` |

Hoy el cerrojo grande tapa la carrera «otro hilo desmapea entre la validación y la copia».
Cada syscall que lo deja la abre.

## Propuesta

1. **Copias de usuario recuperables.** Una tabla de excepciones (dirección de la instrucción
   que puede fallar → dirección de recuperación): un fallo dentro de una copia devuelve
   `EFAULT` en vez de parar el núcleo.
2. **`UserPtr<T>` / `UserSlice`**, tipos que no se pueden desreferenciar, solo `leer()`/`escribir()` → `Result`.
   El compilador impide el «validar y luego usar». Linux solo tiene la anotación `__user` de `sparse`.
3. **Montón falible en el camino de las syscalls** (`try_reserve`, `Box::try_new`): `ENOMEM`, no pánico.
4. **Shootdown sin acuse → cuarentena:** los marcos y tablas no se reutilizan nunca, se
   cuenta en `/proc` y el sistema sigue. Se quitan los 5 `panic!`.
5. **Sin vías de pánico alcanzables:** `deny(clippy::unwrap_used, expect_used, panic,
   indexing_slicing)` por módulo a medida que se limpia (`syscall/` y `mem/` primero); las
   invariantes internas pasan a `debug_assert!` + vía de error.
6. **Fuzzer de syscalls en la CI:** procesos con hilos que desmapean mientras otros hacen
   syscalls con punteros al límite; N minutos por commit; criterio: cero paradas.

## Alternativas consideradas

- *Atrapar el pánico y matar solo al proceso:* con `panic = "abort"` y sin desenrollado no
  es seguro (cerrojos tomados, estado a medias). Se descarta.

## Lo que NO se copia de Linux

Linux usa `BUG_ON`/`oops` como parada y una tabla de excepciones escrita a mano en C. Aquí
la tabla la genera una macro y los tipos impiden saltársela.

## Preguntas para el usuario

1. ¿Cuarentena (seguir con marcos perdidos) o parada controlada cuando un shootdown no
   responde? La cuarentena cumple la promesa; la parada es más conservadora ante un fallo de hardware.
2. Los ~1 400 indexados: ¿regla estricta (`indexing_slicing` denegado en todo el núcleo,
   mucho trabajo) o solo en el código que toca datos de usuario?
3. ¿Cuántos minutos de fuzzer por push son aceptables en la CI?

## Criterio de aceptación

Fuzzer en la CI sin paradas; lints activos en `syscall/` y `mem/`; prueba de la carrera
munmap-contra-copia que hoy (sin cerrojo grande) pararía el núcleo y después devuelve `EFAULT`.
