// kernel/src/ui/mod.rs — PORTIX Modern Desktop Environment

pub mod exception;
pub mod input;
pub mod protocol;
pub mod window;
pub mod terminal_r3;

pub use window::{WindowManager, Window, WindowKind};
pub use protocol::{CompositorEvent, EventQueue, PtyStream, WindowSurface, SurfaceId};
