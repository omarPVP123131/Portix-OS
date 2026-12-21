// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
pub mod chacha20;
pub mod fmt;
pub mod random;
pub use fmt::*;
