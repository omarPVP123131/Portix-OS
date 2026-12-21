//! Pasos del arranque que `rust_main` llama en orden (T-266): el mando PS/2 y los discos con la raíz.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

pub mod ps2;
pub mod storage;
