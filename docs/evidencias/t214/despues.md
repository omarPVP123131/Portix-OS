# T-214 · salida DESPUÉS del cambio

Árbol de T-214, nightly 2026-12-14 (clippy 0.1.102), 2026-12-15. Antes: [`antes.md`](antes.md).

## El árbol tal cual pasa

`python3 scripts/verificar_reglas.py`:

```
[PASS] Reglas de RFC-0024: el núcleo y el cargador UEFI compilan con #![deny(warnings)] y nada lo anula
[PASS] Reglas de RFC-0024: ningún unsafe nuevo o modificado sin // SAFETY: (deuda congelada: 1004 en scripts/deuda_safety.txt); clippy en deny en los módulos sin deuda
```

`python3 scripts/clippy_safety.py` (lo que corre la CI en «Construir imágenes», tras el build):

```
[CLIPPY] cargo +nightly clippy --release -Z build-std=core,alloc -Z json-target-spec --target /home/user/Portix-OS/kernel/x86_64-portix.json --message-format=short -- -A clippy::all
    Checking kernel v2.1.1 (/home/user/Portix-OS/kernel)
    Finished `release` profile [optimized + partial debuginfo] target(s) in 5.90s
[PASS] clippy: los módulos sin deuda de // SAFETY: siguen sin ella
```

## El mismo `unsafe` sin comentario, ahora falla

El bloque de [`antes.md`](antes.md) al final de `kernel/src/version.rs` (módulo sin deuda) y otro
igual al final de `kernel/src/fs/ext2.rs` (módulo con deuda).

`python3 scripts/verificar_reglas.py`, salida 1:

```
[FAIL] kernel/src/fs/ext2.rs:2510: bloque unsafe nuevo o modificado sin // SAFETY: encima (RFC-0024, regla 7; T-214): `unsafe { core::ptr::read_volatile(&x) }`
[FAIL] kernel/src/version.rs:23: bloque unsafe nuevo o modificado sin // SAFETY: encima (RFC-0024, regla 7; T-214): `unsafe { core::ptr::read_volatile(&x) }`
[FAIL] kernel/src/version.rs: #![deny(clippy::undocumented_unsafe_blocks)] en un módulo con deuda (él o un submódulo): clippy fallaría; documenta los bloques o quita el atributo
Reglas de RFC-0024 incumplidas: 3
```

clippy, salida 101 (solo el de `version.rs`: `fs/ext2.rs` tiene deuda y no lleva el lint en `deny`;
ese lo para el comprobador):

```
src/version.rs:23:5: error: unsafe block missing a safety comment
error: could not compile `kernel` (bin "kernel") due to 1 previous error
```

## Lo que cubren las pruebas

`scripts/test_verificar_reglas.py`: 27 pruebas nuevas, 36 en total, todas en verde; corren en
`check_repo.py` (pruebas unitarias del anfitrión).

- léxico: cadenas (con comillas escapadas), cadenas crudas `r#"…"#` y `br"…"`, caracteres (`'{'`,
  `'\''`), lifetimes y etiquetas de bucle, comentarios de línea y de bloque anidados; las llaves
  dentro de cadenas no cierran el bloque; `unsafe fn`, `trait` y `extern` no son bloques;
- `// SAFETY:` válido con atributos u otro comentario en medio; no vale tras una línea en blanco,
  tras código o dentro de una cadena;
- huella: igual al mover o reindentar, distinta al cambiar el contenido;
- módulos: el padre con la regla de Rust 2018 (`a.rs` / `a/mod.rs`), el nivel heredado y el que
  lo vuelve a apagar;
- deuda: bloque nuevo, `unsafe impl` nuevo, copia de un bloque de la deuda y bloque modificado
  fallan; moverlo o reindentarlo, no; documentar uno deja una entrada sobrante, que falla hasta
  `--actualizar-deuda`, y entonces el módulo pasa a exigir el `deny`; `--actualizar-deuda` nunca
  añade; sin lista, todo es nuevo; el `deny` que falta en un módulo limpio o sobra en uno con deuda;
  la deuda de un submódulo ensucia al padre (y el `deny` heredado también se marca);
- la lista real cuadra con el árbol, y `scripts/clippy_safety.py` solo deja ese lint y está en la CI.

## Sin cambios en el comportamiento

En `kernel/src` solo hay atributos y comentarios (`git diff --stat -- kernel`: 48 ficheros, 96
líneas añadidas, ninguna quitada). Trozo `base` del runner: **179/179** antes y **179/179**
después. CI: **3175/3175/0** en la run 49505215377 (`2082e5a`), con el paso de clippy y los cuatro arranques
reales en verde.
