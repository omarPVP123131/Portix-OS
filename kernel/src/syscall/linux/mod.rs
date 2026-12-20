//! Capa de la ABI de Linux x86-64: entrada de las llamadas y tabla de traducción a Portix.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

mod dispatch;
mod table;

pub use dispatch::*;
pub(super) use table::*;
