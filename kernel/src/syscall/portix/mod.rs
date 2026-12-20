//! Lo propio de la ABI nativa de Portix: su despachador y las llamadas que Linux no tiene.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

mod dispatch;
mod hardware;
mod input;
mod ipc;
mod modules;

pub use dispatch::*;
pub(super) use hardware::*;
pub use input::*;
pub(super) use ipc::*;
pub(super) use modules::*;
