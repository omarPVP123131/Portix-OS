//! Las funciones y los datos que comparten las pruebas (T-270).

mod kill_and_credential_probes;
mod file_and_limit_probes;
mod ipc_and_irq_probes;
mod access_and_socket_probes;
mod wayland_and_drm_probes;
mod signal_and_wait_probes;
mod mount_disk_and_tls_probes;
mod pty_watchpoint_and_shell_probes;
mod watchpoint_probes;
mod service_and_pty_probes;
mod linux_probes;

pub(crate) use self::kill_and_credential_probes::*;
pub(crate) use self::file_and_limit_probes::*;
pub(crate) use self::ipc_and_irq_probes::*;
pub(crate) use self::access_and_socket_probes::*;
pub(crate) use self::wayland_and_drm_probes::*;
pub(crate) use self::signal_and_wait_probes::*;
pub(crate) use self::mount_disk_and_tls_probes::*;
pub(crate) use self::pty_watchpoint_and_shell_probes::*;
pub(crate) use self::watchpoint_probes::*;
pub(crate) use self::service_and_pty_probes::*;
pub(crate) use self::linux_probes::*;
