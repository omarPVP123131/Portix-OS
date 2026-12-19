// kernel/src/ui/mod.rs — Pantalla del núcleo: la consola de texto a pantalla completa (T-112).
//
// El núcleo ya no tiene ventanas ni iconos (RFC-0015): el escritorio es portix-wm, un programa
// de Ring 3. Aquí queda la VT que muestra el arranque, la consola, la recuperación e `install`.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

#[allow(dead_code)] // `tecla`, `tomar_lineas`, `redimensionar`... son de la Terminal de portix-wm.
pub mod vt;
pub mod pantalla_vt;
pub mod terminal_r3;
pub mod escritorio;
