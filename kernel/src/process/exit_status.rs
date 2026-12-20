//! Estado final al recibir una señal durante el cierre de un grupo.
// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

/// Sólo un SIGKILL interno de un líder marcado para cierre diferido preserva
/// el estado ya decidido para el grupo. Una señal externa normal, o la salida
/// aislada de un hilo, mantiene el comportamiento de señal fatal habitual.
pub(super) fn status_from_signal(
    sig: u32,
    exit_alone: bool,
    is_thread: bool,
    leader_exited: bool,
    saved_code: i32,
    saved_signal: u8,
) -> (i32, u8) {
    if sig == 9 && exit_alone && !is_thread && leader_exited {
        (saved_code, saved_signal)
    } else {
        (128 + sig as i32, (sig & 0x7f) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::status_from_signal;

    #[test]
    fn group_exit_zero_does_not_become_sigkill() {
        assert_eq!(status_from_signal(9, true, false, true, 0, 0), (0, 0));
    }
    #[test]
    fn group_exit_nonzero_is_kept() {
        assert_eq!(status_from_signal(9, true, false, true, 42, 0), (42, 0));
    }
    #[test]
    fn group_fatal_signal_is_kept() {
        assert_eq!(status_from_signal(9, true, false, true, 139, 11), (139, 11));
    }
    #[test]
    fn external_sigkill_stays_signal_nine() {
        assert_eq!(status_from_signal(9, false, false, true, 42, 0), (137, 9));
    }
    #[test]
    fn lone_thread_does_not_inherit_leader_status() {
        assert_eq!(status_from_signal(9, true, true, true, 42, 0), (137, 9));
    }
    #[test]
    fn unmarked_leader_does_not_keep_code() {
        assert_eq!(status_from_signal(9, true, false, false, 42, 0), (137, 9));
    }
    #[test]
    fn other_signal_is_not_internal_kill() {
        assert_eq!(status_from_signal(11, true, false, true, 0, 0), (139, 11));
    }
}
