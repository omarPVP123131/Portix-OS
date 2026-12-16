// kernel/src/version.rs — Constantes unificadas de versión de Portix OS
#![allow(dead_code)]

// Numeración unificada del producto: Portix OS v2.2.0-alpha.16.
// El núcleo y el producto comparten versión.
// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
pub const PORTIX_VERSION_MAJOR: u32 = 2;
pub const PORTIX_VERSION_MINOR: u32 = 2;
pub const PORTIX_VERSION_PATCH: u32 = 0;
/// Preversión de SemVer (`alpha.N`, `rc.N`) o vacía en una versión final (T-232, RFC-0003).
/// La pone `scripts/subir_version.py`, como las demás.
pub const PORTIX_VERSION_PRE: &str = "alpha.16";

pub const PORTIX_VERSION: &str = "2.2.0-alpha.16";
pub const PORTIX_CODENAME: &str = "";
pub const PORTIX_RELEASE: &str = "Portix OS 2.2.0-alpha.16 (x86_64 Rust Bare-Metal)";
pub const PORTIX_BANNER: &str = "PORTIX OS v2.2.0-alpha.16 (64-bit Freestanding Rust Kernel)";

/// Versión histórica de desarrollo del núcleo, previa a la consagración v6.0.
/// Se conserva para trazabilidad de la bitácora de fases.
pub const PORTIX_KERNEL_DEV_BASELINE: &str = "0.9.5 Genesis";
