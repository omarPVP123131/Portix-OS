//! [T-159, RFC-0025] Quién puede actuar sobre otro proceso.
//!
//! Antes `ptrace`, `pidfd_getfd` y `kcmp` no miraban credenciales: un proceso
//! sin privilegios podía reescribir el código o los registros de uno de root.
//! Ahora, como `ptrace_may_access` de Linux con Yama en modo 1 (fijo, sin
//! sysctl para relajarlo):
//!
//! * **Leer** (`kcmp`, `PTRACE_MODE_READ_REALCREDS`): el mismo grupo de hilos,
//!   root (euid 0), o el uid y el gid reales del llamador coinciden con el
//!   real, el efectivo y el guardado del objetivo.
//! * **Trazar** (`ptrace`, `pidfd_getfd`, `PTRACE_MODE_ATTACH_REALCREDS`): lo
//!   de leer y, además, el objetivo desciende del llamador o lo autorizó con
//!   `prctl(PR_SET_PTRACER)` (a él, a un antepasado suyo o a cualquiera).
//!   Root no necesita nada más.
//!
//! Errores: pid que no existe o ya muerto, `ESRCH`; sin permiso, `EPERM`.
//! Corre con el cerrojo grande, como `vm_remoto`: el objetivo no desaparece
//! entre la comprobación y el uso.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::process;

const ESRCH: i64 = -3;
const EPERM: i64 = -1;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    Leer,
    Trazar,
}

pub fn comprobar(pid: u64, modo: Modo) -> Result<(), i64> {
    let (yo, tgid, uid, gid, euid) = match process::current_process() {
        Some(p) => (p.pid, p.tgid, p.uid, p.gid, p.euid),
        None => return Err(ESRCH),
    };
    let (t_tgid, mismas) = match process::process_by_pid(pid) {
        Some(t) if t.state != process::ProcessState::Dead => (
            t.tgid,
            uid == t.uid && uid == t.euid && uid == t.suid
                && gid == t.gid && gid == t.egid && gid == t.sgid,
        ),
        _ => return Err(ESRCH),
    };
    if t_tgid == tgid || euid == 0 { return Ok(()); }
    if !mismas { return Err(EPERM); }
    if modo == Modo::Leer { return Ok(()); }
    if process::descends_from(pid, tgid) { return Ok(()); }
    let autorizado = process::process_by_pid(t_tgid)
        .filter(|l| l.state != process::ProcessState::Dead)
        .map(|l| l.ptracer_authorized)
        .unwrap_or(0);
    if autorizado == u64::MAX || (autorizado != 0 && process::descends_from(yo, autorizado)) {
        return Ok(());
    }
    Err(EPERM)
}
