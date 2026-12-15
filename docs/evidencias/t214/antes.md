# T-214 · salida ANTES del cambio

Árbol de `e199425` (el registro de T-218), en un `git worktree` aparte, con un bloque `unsafe` sin
`// SAFETY:` añadido al final de `kernel/src/version.rs`. Nightly 2026-12-14 (clippy 0.1.102),
2026-11-28.

```rust
pub fn prueba_t214() -> u8 {
    let x = 7u8;
    unsafe { core::ptr::read_volatile(&x) }
}
```

## El comprobador del repo no lo ve

`python3 scripts/verificar_reglas.py`:

```
[PASS] Reglas de RFC-0024: el núcleo y el cargador UEFI compilan con #![deny(warnings)] y nada lo anula
checker_rc=0
```

## clippy tampoco

Mismo `cargo clippy` que usa después `scripts/clippy_safety.py` (`--release -Z build-std=core,alloc
-Z json-target-spec --target x86_64-portix.json -- -A clippy::all`):

```
    Finished `release` profile [optimized + partial debuginfo] target(s) in 24.17s
clippy_rc=0
```

`clippy::undocumented_unsafe_blocks` es de la familia *restriction*: apagado salvo que un módulo lo
pida, y ninguno lo pedía.

## La medida

Con el léxico de `scripts/safety_rust.py`, que no cuenta el texto de cadenas, caracteres ni
comentarios (el plan contó «12 de 999» con `grep`, que sí los cuenta):

| | |
|---|---|
| `unsafe` en `kernel/src` | 1011: 997 bloques y 14 `unsafe impl` |
| con `// SAFETY:` encima | 7 |
| deuda | 1004, en 67 ficheros |
| módulos (ficheros `.rs`) sin deuda en todo su subárbol | 55 de 138 |

Por carpeta: `process` 227, `syscall` 203, `drivers` 185, `arch` 111, `mem` 111, `console` 40,
`lkm` 23, `graphics` 21, `net` 18, `time` 15, `main.rs` 14, `elf.rs` 12, `system` 7,
`bootinfo.rs` 6, `ipc.rs` 6, `ui` 3, `fs` 2.

## Calibración con clippy

Con el lint forzado en todo el núcleo (`-W clippy::undocumented_unsafe_blocks`, que
`#![deny(warnings)]` vuelve error), clippy da 981 avisos en 979 sitios, **todos** en la lista del
léxico. La lista tiene 23 más:

- 16 en `kernel/src/console/terminal/terminal.rs`, que **no se compila**: ningún `mod` lo declara
  (`console/terminal/mod.rs` solo declara `fmt`, `commands` y `editor`). Es código muerto; se
  queda en la lista como deuda.
- 7 tras `#[cfg(portix_tlb_fault_test)]`, que este build no compila: `kernel/src/process/mod.rs`
  (6) y `kernel/src/syscall/mod.rs` (1).

Que la lista tenga de más no deja pasar nada: esos bloques siguen siendo deuda hasta que se
documenten.
