//! Credenciales: uid y gid, grupos, sesión y grupo de procesos, límites de recursos.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

// [T-153, RFC-0004] Las identidades fallan CERRADO: sin proceso actual no
// hay identidad privilegiada. Antes el defecto era 0 (root): cualquier
// contexto sin proceso (trabajo diferido, un tick) pasaba las comprobaciones
// de privilegios como root, incluida la carga de módulos
// (`can_load_modules`). u32::MAX no es uid de nadie: no pasa ni `== 0` ni
// `== uid del objetivo`, así que ninguna comprobación concede. Los únicos
// llamadores son los de las syscalls, que siempre tienen proceso actual.
// Ojo: `current_fsuid`/`current_fsgid` NO cambian: sellan la propiedad de
// lo que el propio núcleo crea en contextos sin proceso (arranque) y las
// comprobaciones de permisos de ficheros van por `access_credentials`.
pub fn current_uid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.uid).unwrap_or(u32::MAX)
}

pub fn current_gid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.gid).unwrap_or(u32::MAX)
}

pub fn current_euid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.euid).unwrap_or(u32::MAX)
}

pub fn current_egid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.egid).unwrap_or(u32::MAX)
}

/// [2.1.1] uid con el que se comprueban los permisos de ficheros (fsuid):
/// el efectivo salvo que setfsuid lo haya cambiado.
pub fn current_fsuid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref()
        .map(|p| if p.fsuid_override == 0 { p.euid } else { (p.fsuid_override - 1) as u32 })
        .unwrap_or(0)
}

/// [T-172] ¿Pertenece el proceso actual al grupo `gid`? Su fsgid o uno de
/// sus grupos suplementarios, como `in_group_p` de Linux.
pub fn in_current_group(gid: u32) -> bool {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref()
        .map(|p| {
            let fsgid = if p.fsgid_override == 0 { p.egid } else { (p.fsgid_override - 1) as u32 };
            fsgid == gid || p.groups[..p.ngroups.min(16)].contains(&gid)
        })
        .unwrap_or(false)
}

/// [T-187] Credenciales con las que `access` mira los permisos, como
/// `do_faccessat` de Linux: el uid y el gid REALES, o con AT_EACCESS los de
/// ficheros (fsuid y fsgid); los grupos suplementarios cuentan en los dos.
/// Devuelve (uid, gid, grupos, cuántos grupos).
pub fn access_credentials(effective: bool) -> (u32, u32, [u32; 16], usize) {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref()
        .map(|p| {
            let (u, g) = if effective {
                (if p.fsuid_override == 0 { p.euid } else { (p.fsuid_override - 1) as u32 },
                 if p.fsgid_override == 0 { p.egid } else { (p.fsgid_override - 1) as u32 })
            } else {
                (p.uid, p.gid)
            };
            (u, g, p.groups, p.ngroups.min(16))
        })
        .unwrap_or((u32::MAX, u32::MAX, [u32::MAX; 16], 0)) // [T-153] sin proceso: ninguna credencial concede
}

pub fn current_fsgid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref()
        .map(|p| if p.fsgid_override == 0 { p.egid } else { (p.fsgid_override - 1) as u32 })
        .unwrap_or(0)
}

/// setfsuid(2) con la semántica de Linux: devuelve SIEMPRE el fsuid anterior
/// y sólo lo cambia si el proceso es privilegiado (euid 0) o el valor pedido
/// es uno de sus uid real, efectivo, guardado o el fsuid actual. Antes
/// cambiaba el uid real sin comprobar nada: cualquier proceso se hacía root.
pub fn setfsuid(new: u32) -> u32 {
    let guard = PROCESS_TABLE.lock();
    let Some(p) = guard.current_process_ref() else { return u32::MAX };
    let actual = if p.fsuid_override == 0 { p.euid } else { (p.fsuid_override - 1) as u32 };
    if new != u32::MAX
        && (p.euid == 0 || new == p.uid || new == p.euid || new == p.suid || new == actual)
    {
        p.fsuid_override = if new == p.euid { 0 } else { new as u64 + 1 };
    }
    actual
}

pub fn setfsgid(new: u32) -> u32 {
    let guard = PROCESS_TABLE.lock();
    let Some(p) = guard.current_process_ref() else { return u32::MAX };
    let actual = if p.fsgid_override == 0 { p.egid } else { (p.fsgid_override - 1) as u32 };
    if new != u32::MAX
        && (p.euid == 0 || new == p.gid || new == p.egid || new == p.sgid || new == actual)
    {
        p.fsgid_override = if new == p.egid { 0 } else { new as u64 + 1 };
    }
    actual
}

pub fn set_current_uid(uid: u32) -> bool {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        // [T-164, RFC-0025] Como Linux (__sys_setuid): con euid 0 (CAP_SETUID)
        // cambian el real, el efectivo y el guardado, así que root no puede
        // volver; sin él, solo al uid real o al guardado, y solo el efectivo.
        // Antes root dejaba el guardado en 0 y sin root no se aceptaba.
        if p.euid == 0 {
            p.uid = uid;
            p.euid = uid;
            p.suid = uid;
            p.fsuid_override = 0; // Linux: fsuid = euid tras cualquier cambio de credenciales
            return true;
        }
        if p.uid == uid || p.suid == uid {
            p.euid = uid;
            p.fsuid_override = 0;
            return true;
        }
    }
    false
}

pub fn set_current_gid(gid: u32) -> bool {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        // [T-163, RFC-0025] Como Linux (__sys_setgid): el privilegio es el euid
        // 0 (CAP_SETGID), no el egid 0, y cambia los tres gid; sin él, solo al
        // gid real o al guardado, y solo cambia el efectivo.
        if p.euid == 0 {
            p.gid = gid;
            p.egid = gid;
            p.sgid = gid;
            p.fsgid_override = 0;
            return true;
        }
        if p.gid == gid || p.sgid == gid {
            p.egid = gid;
            p.fsgid_override = 0;
            return true;
        }
    }
    false
}

pub fn set_current_euid(euid: u32) -> bool {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        // [T-164, RFC-0025] Como Linux (seteuid = setresuid(-1, e, -1)): sin
        // root, el real, el efectivo o el guardado; y el fsuid vuelve a seguir
        // al efectivo. Antes no se aceptaba el guardado ni se reiniciaba el fsuid.
        if p.euid == 0 || p.uid == euid || p.euid == euid || p.suid == euid {
            p.euid = euid;
            p.fsuid_override = 0;
            return true;
        }
    }
    false
}

pub fn set_current_egid(egid: u32) -> bool {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        // [T-164, RFC-0025] Como Linux (setegid = setresgid(-1, e, -1)): sin
        // root, el gid real, el efectivo o el guardado; el fsgid sigue al egid.
        if p.euid == 0 || p.gid == egid || p.egid == egid || p.sgid == egid {
            p.egid = egid;
            p.fsgid_override = 0;
            return true;
        }
    }
    false
}

pub fn current_pgid() -> u64 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.pgid).unwrap_or(0)
}

pub fn current_sid() -> u64 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.sid).unwrap_or(0)
}

pub fn current_umask() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.umask).unwrap_or(0o022)
}

pub fn set_current_umask(mask: u32) -> u32 {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        let old = p.umask;
        p.umask = mask & 0o777;
        old
    } else {
        0o022
    }
}

pub fn get_pgid(pid: u64) -> Option<u64> {
    let guard = PROCESS_TABLE.lock();
    if pid == 0 {
        return guard.current_process_ref().map(|p| p.pgid);
    }
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *const Process;
            if (*proc).pid == pid && (*proc).state != ProcessState::Dead {
                return Some((*proc).pgid);
            }
        }
    }
    None
}

pub fn set_pgid(pid: u64, mut pgid: u64) -> Result<(), i32> {
    let guard = PROCESS_TABLE.lock();
    let cur_pid = guard.current_process_ref().map(|p| p.pid).ok_or(-3)?;
    let cur_sid = guard.current_process_ref().map(|p| p.sid).ok_or(-3)?;
    let target_pid = if pid == 0 { cur_pid } else { pid };

    let mut target_ptr: *mut Process = core::ptr::null_mut();
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *mut Process;
            if (*proc).pid == target_pid && (*proc).state != ProcessState::Dead {
                target_ptr = proc;
                break;
            }
        }
    }
    if target_ptr.is_null() {
        return Err(-3); // -ESRCH
    }

    unsafe {
        if (*target_ptr).pid != cur_pid && (*target_ptr).ppid != cur_pid {
            return Err(-3); // -ESRCH
        }
        if (*target_ptr).sid == (*target_ptr).pid && (*target_ptr).pid != cur_pid {
            return Err(-1); // -EPERM
        }
        if (*target_ptr).sid != cur_sid {
            return Err(-1); // -EPERM
        }
        if pgid == 0 {
            pgid = target_pid;
        }
        let mut group_found = false;
        for p in &guard.processes {
            let proc = p.as_ptr() as *const Process;
            if (*proc).pgid == pgid && (*proc).state != ProcessState::Dead {
                if (*proc).sid != cur_sid {
                    return Err(-1); // -EPERM
                }
                group_found = true;
                break;
            }
        }
        if pgid != target_pid && !group_found {
            return Err(-1); // -EPERM
        }
        (*target_ptr).pgid = pgid;
    }
    Ok(())
}

pub fn setsid() -> Result<u64, i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    if cur.pgid == cur.pid {
        return Err(-1); // -EPERM
    }
    cur.sid = cur.pid;
    cur.pgid = cur.pid;
    cur.ctty = 0; // una sesión nueva comienza sin terminal de control
    Ok(cur.sid)
}

pub fn getsid(pid: u64) -> Option<u64> {
    let guard = PROCESS_TABLE.lock();
    if pid == 0 {
        return guard.current_process_ref().map(|p| p.sid);
    }
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *const Process;
            if (*proc).pid == pid && (*proc).state != ProcessState::Dead {
                return Some((*proc).sid);
            }
        }
    }
    None
}

/// [T-172] Número de recursos (RLIM_NLIMITS de Linux x86_64).
pub const RLIM_NLIMITS: i32 = 16;

/// [b191 / T-011] Valores iniciales VERDADEROS: la pila de usuario crece hasta
/// 8 MiB (T-004); el núcleo no impone límite de datos ni de espacio de
/// direcciones (RLIM_INFINITY). Antes RLIMIT_AS decía 64 MiB y el JVM recortaba
/// su montículo a esa cifra.
fn initial_rlimit(resource: i32) -> (u64, u64) {
    match resource {
        3 => (8 * 1024 * 1024, 8 * 1024 * 1024),         // RLIMIT_STACK
        2 | 9 => (u64::MAX, u64::MAX),                   // RLIMIT_DATA / RLIMIT_AS
        6 => (MAX_PROCS as u64, MAX_PROCS as u64),       // RLIMIT_NPROC: ranuras reales
        0 | 1 => (u64::MAX, u64::MAX),                   // RLIMIT_CPU / RLIMIT_FSIZE
        4 => (0, u64::MAX),                              // RLIMIT_CORE
        _ => (1024 * 1024, 1024 * 1024),
    }
}

fn rlimit_of(p: &Process, resource: i32) -> (u64, u64) {
    if resource == 7 { return (p.rlimit_nofile, p.rlimit_nofile_max); } // RLIMIT_NOFILE
    if p.rlim_set & (1 << resource) != 0 {
        let v = p.rlim[resource as usize];
        (v[0], v[1])
    } else {
        initial_rlimit(resource)
    }
}

pub fn getrlimit(resource: i32) -> Result<(u64, u64), i32> {
    rlimit_of_pid(0, resource)
}

/// [T-172] Límite `resource` del proceso `pid` (0 = el actual). Los permisos
/// los mira quien llama (`prlimit64`).
pub fn rlimit_of_pid(pid: u64, resource: i32) -> Result<(u64, u64), i32> {
    if !(0..RLIM_NLIMITS).contains(&resource) { return Err(-22); } // -EINVAL
    let guard = PROCESS_TABLE.lock();
    let p = if pid == 0 { guard.current_process_ref() } else { guard.process_by_pid_ref(pid) };
    let p = p.filter(|p| p.state != ProcessState::Dead).ok_or(-3)?; // -ESRCH
    Ok(rlimit_of(p, resource))
}

pub fn setrlimit(resource: i32, soft: u64, hard: u64) -> Result<(), i32> {
    set_rlimit(0, resource, soft, hard).map(|_| ())
}

/// [T-172] setrlimit/prlimit64 con la regla de `do_prlimit` de Linux: blando
/// mayor que duro, EINVAL; subir el duro por encima del actual exige
/// CAP_SYS_RESOURCE (euid 0 de quien llama), si no EPERM; bajarlo o mover el
/// blando por debajo del duro lo puede cualquiera. Los límites son del proceso
/// entero (todos sus hilos), como el `signal_struct` de Linux, y se heredan en
/// fork. Devuelve el límite anterior. Antes solo NOFILE se guardaba; el resto
/// devolvía 0 sin efecto. NOFILE sigue sin poder pasar de MAX_FDS (EINVAL).
pub fn set_rlimit(pid: u64, resource: i32, soft: u64, hard: u64) -> Result<(u64, u64), i32> {
    if !(0..RLIM_NLIMITS).contains(&resource) { return Err(-22); } // -EINVAL
    if soft > hard {
        return Err(-22); // -EINVAL
    }
    if resource == 7 && hard > MAX_FDS as u64 {
        return Err(-22); // -EINVAL
    }
    let guard = PROCESS_TABLE.lock();
    let privileged = guard.current_process_ref().map(|c| c.euid == 0).unwrap_or(false);
    let target = if pid == 0 { guard.current_process_ref() } else { guard.process_by_pid_ref(pid) };
    let target = target.filter(|p| p.state != ProcessState::Dead).ok_or(-3)?; // -ESRCH
    let old = rlimit_of(target, resource);
    if hard > old.1 && !privileged {
        return Err(-1); // -EPERM
    }
    let (tgid, yo) = (target.tgid, target as *const Process);
    for q in &guard.processes {
        unsafe {
            let q = &mut *(q.as_ptr() as *mut Process);
            // tgid 0 (sin grupo): solo el propio objetivo.
            let of_group = core::ptr::eq(q, yo) || (tgid != 0 && q.tgid == tgid);
            if !of_group || q.state == ProcessState::Dead { continue; }
            if resource == 7 {
                q.rlimit_nofile = soft;
                q.rlimit_nofile_max = hard;
            } else {
                q.rlim[resource as usize] = [soft, hard];
                q.rlim_set |= 1 << resource;
            }
        }
    }
    Ok(old)
}

pub fn get_times(tms: &mut Tms) -> Result<u64, i32> {
    // [2.2.0] times() es del proceso entero (todos sus hilos), como en Linux.
    let tg = tgid_actual();
    if tg == 0 { return Err(-3); }
    let u = group_usage(tg).ok_or(-3)?;
    tms.tms_utime = u.utime as i64;
    tms.tms_stime = u.stime as i64;
    tms.tms_cutime = u.cutime as i64;
    tms.tms_cstime = u.cstime as i64;
    Ok(crate::time::pit::ticks())
}

pub fn getgroups(size: usize, list: &mut [u32]) -> Result<usize, i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    if size == 0 {
        return Ok(cur.ngroups);
    }
    if size < cur.ngroups {
        return Err(-22); // -EINVAL
    }
    list[..cur.ngroups].copy_from_slice(&cur.groups[..cur.ngroups]);
    Ok(cur.ngroups)
}

pub fn setgroups(groups: &[u32]) -> Result<(), i32> {
    if groups.len() > 16 {
        return Err(-22); // -EINVAL
    }
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    if cur.euid != 0 {
        return Err(-1); // -EPERM
    }
    cur.groups[..groups.len()].copy_from_slice(groups);
    cur.ngroups = groups.len();
    Ok(())
}

pub fn getresuid() -> Option<(u32, u32, u32)> {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| (p.uid, p.euid, p.suid))
}

pub fn setresuid(ruid: u32, euid: u32, suid: u32) -> Result<(), i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    if cur.euid != 0 {
        if ruid != 0xFFFFFFFF && ruid != cur.uid && ruid != cur.euid && ruid != cur.suid {
            return Err(-1); // -EPERM
        }
        if euid != 0xFFFFFFFF && euid != cur.uid && euid != cur.euid && euid != cur.suid {
            return Err(-1); // -EPERM
        }
        if suid != 0xFFFFFFFF && suid != cur.uid && suid != cur.euid && suid != cur.suid {
            return Err(-1); // -EPERM
        }
    }
    if ruid != 0xFFFFFFFF { cur.uid = ruid; }
    if euid != 0xFFFFFFFF { cur.euid = euid; }
    if suid != 0xFFFFFFFF { cur.suid = suid; }
    cur.fsuid_override = 0;
    Ok(())
}

pub fn getresgid() -> Option<(u32, u32, u32)> {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| (p.gid, p.egid, p.sgid))
}

pub fn setresgid(rgid: u32, egid: u32, sgid: u32) -> Result<(), i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    if cur.euid != 0 {
        if rgid != 0xFFFFFFFF && rgid != cur.gid && rgid != cur.egid && rgid != cur.sgid {
            return Err(-1); // -EPERM
        }
        if egid != 0xFFFFFFFF && egid != cur.gid && egid != cur.egid && egid != cur.sgid {
            return Err(-1); // -EPERM
        }
        if sgid != 0xFFFFFFFF && sgid != cur.gid && sgid != cur.egid && sgid != cur.sgid {
            return Err(-1); // -EPERM
        }
    }
    if rgid != 0xFFFFFFFF { cur.gid = rgid; }
    if egid != 0xFFFFFFFF { cur.egid = egid; }
    if sgid != 0xFFFFFFFF { cur.sgid = sgid; }
    cur.fsgid_override = 0;
    Ok(())
}
