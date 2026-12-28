//! Identidad del proceso y del sistema: pid, tid, uid y gid, grupos, `uname`, nombre de máquina y `sysinfo`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_GETPID ───────────────────────────────────────────────────────────

pub(super) fn sys_getpid() -> u64 {
    // [T-005] todos los hilos de un proceso ven el mismo pid (el tgid)
    process::current_process().map(|p| if p.is_thread { p.tgid } else { p.pid }).unwrap_or(0)
}

// ── SYS_GETPPID ──────────────────────────────────────────────────────────

pub(super) fn sys_getppid() -> u64 {
    process::process_memory().map(|p| p.ppid).unwrap_or(0)
}

/// [T-103] Nombre de dominio NIS: una sola fuente para `uname` y
/// `getdomainname` (antes, «localdomain» en uno y «portix.local» en el otro).
const DOMAIN_NAME: &str = "portix.local";

// ── SYS_UNAME ────────────────────────────────────────────────────────────

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KernelUtsName {
        sysname: [u8; 65],
        nodename: [u8; 65],
        release: [u8; 65],
        version: [u8; 65],
        machine: [u8; 65],
        domainname: [u8; 65],
    }
}

pub(super) fn sys_uname(buf_ptr: usize) -> i64 {
    let size = core::mem::size_of::<KernelUtsName>();
    if !verify_user_buffer(buf_ptr, size) {
        return -14;
    }

    let mut uts = KernelUtsName {
        sysname: [0; 65],
        nodename: [0; 65],
        release: [0; 65],
        version: [0; 65],
        machine: [0; 65],
        domainname: [0; 65],
    };

    let copy_str = |dst: &mut [u8; 65], src: &str| {
        let b = src.as_bytes();
        let len = b.len().min(64);
        dst[..len].copy_from_slice(&b[..len]);
        dst[len] = 0;
    };

    copy_str(&mut uts.sysname, "Portix");
    {
        let h = HOSTNAME.lock();
        let h_len = h.iter().position(|&b| b == 0).unwrap_or(64);
        uts.nodename[..h_len].copy_from_slice(&h[..h_len]);
        uts.nodename[h_len] = 0;
    }
    copy_str(&mut uts.release, crate::version::PORTIX_VERSION);
    copy_str(&mut uts.version, "Portix x86_64 SMP (100% Rust Bare-Metal)");
    copy_str(&mut uts.machine, "x86_64");
    copy_str(&mut uts.domainname, DOMAIN_NAME);

    let bytes = crate::mem::plain::as_bytes(&uts);

    if paging::copy_to_user(buf_ptr, bytes).is_ok() {
        0
    } else {
        -1
    }
}

// ── SYS_UPTIME ───────────────────────────────────────────────────────────

pub(super) fn sys_uptime() -> u64 {
    let ticks = crate::time::pit::ticks();
    if serial::trace_enabled() {
        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] UPTIME ticks=");
            serial::write_usize(ticks as usize);
            serial::write_str("\n");
        }
    }
    ticks
}

pub(super) fn sys_times(buf_ptr: usize) -> i64 {
    if buf_ptr == 0 || !verify_user_buffer(buf_ptr, core::mem::size_of::<crate::process::Tms>()) {
        return -14; // -EFAULT
    }
    let mut tms = crate::process::Tms::default();
    let ticks = match crate::process::get_times(&mut tms) {
        Ok(t) => t,
        Err(e) => return e as i64,
    };
    let bytes = crate::mem::plain::as_bytes(&tms);
    if paging::copy_to_user(buf_ptr, bytes).is_err() {
        return -14;
    }
    ticks as i64
}

pub(super) fn sys_getgroups(size: usize, list_ptr: usize) -> i64 {
    if size == 0 {
        let mut dummy = [0u32; 16];
        return match crate::process::getgroups(0, &mut dummy) {
            Ok(n) => n as i64,
            Err(e) => e as i64,
        };
    }
    if list_ptr == 0 || !verify_user_buffer(list_ptr, size * 4) {
        return -14; // -EFAULT
    }
    let mut list = [0u32; 16];
    match crate::process::getgroups(size, &mut list) {
        Ok(n) => {
            let bytes = &crate::mem::plain::slice_as_bytes(&list)[..n * 4];
            if paging::copy_to_user(list_ptr, bytes).is_err() {
                return -14;
            }
            n as i64
        }
        Err(e) => e as i64,
    }
}

pub(super) fn sys_setgroups(size: usize, list_ptr: usize) -> i64 {
    if size > 16 {
        return -22; // -EINVAL
    }
    if size > 0 && (list_ptr == 0 || !verify_user_buffer(list_ptr, size * 4)) {
        return -14; // -EFAULT
    }
    let mut list = [0u32; 16];
    if size > 0 {
        let bytes = &mut crate::mem::plain::slice_as_bytes_mut(&mut list)[..size * 4];
        if paging::copy_from_user(bytes, list_ptr, size * 4).is_err() {
            return -14;
        }
    }
    match crate::process::setgroups(&list[..size]) {
        Ok(()) => 0,
        Err(e) => e as i64,
    }
}

pub(super) fn sys_getresuid(ruid_ptr: usize, euid_ptr: usize, suid_ptr: usize) -> i64 {
    if !verify_user_buffer(ruid_ptr, 4) || !verify_user_buffer(euid_ptr, 4) || !verify_user_buffer(suid_ptr, 4) {
        return -14; // -EFAULT
    }
    if let Some((r, e, s)) = process::getresuid() {
        if paging::copy_to_user(ruid_ptr, &r.to_ne_bytes()).is_err() ||
           paging::copy_to_user(euid_ptr, &e.to_ne_bytes()).is_err() ||
           paging::copy_to_user(suid_ptr, &s.to_ne_bytes()).is_err() {
            return -14;
        }
        0
    } else {
        -1
    }
}

// [T-152] Linux 105/106: delegan en `set_current_uid/gid`, que YA tienen la
// semántica de Linux (T-163/T-164): con euid 0 cambian real/efectivo/guardado;
// sin root, solo al real o al guardado y solo el efectivo; si no, -EPERM.
pub(super) fn sys_setuid(uid: u32) -> i64 {
    if process::set_current_uid(uid) { 0 } else { -1 } // -EPERM (denegado o sin proceso: T-153)
}

pub(super) fn sys_setgid(gid: u32) -> i64 {
    if process::set_current_gid(gid) { 0 } else { -1 } // -EPERM (denegado o sin proceso: T-153)
}

pub(super) fn sys_setresuid(ruid: u32, euid: u32, suid: u32) -> i64 {
    match process::setresuid(ruid, euid, suid) {
        Ok(()) => 0,
        Err(e) => e as i64,
    }
}

pub(super) fn sys_getresgid(rgid_ptr: usize, egid_ptr: usize, sgid_ptr: usize) -> i64 {
    if !verify_user_buffer(rgid_ptr, 4) || !verify_user_buffer(egid_ptr, 4) || !verify_user_buffer(sgid_ptr, 4) {
        return -14; // -EFAULT
    }
    if let Some((r, e, s)) = process::getresgid() {
        if paging::copy_to_user(rgid_ptr, &r.to_ne_bytes()).is_err() ||
           paging::copy_to_user(egid_ptr, &e.to_ne_bytes()).is_err() ||
           paging::copy_to_user(sgid_ptr, &s.to_ne_bytes()).is_err() {
            return -14;
        }
        0
    } else {
        -1
    }
}

pub(super) fn sys_setresgid(rgid: u32, egid: u32, sgid: u32) -> i64 {
    match process::setresgid(rgid, egid, sgid) {
        Ok(()) => 0,
        Err(e) => e as i64,
    }
}

pub(super) fn sys_gettid() -> u64 {
    process::current_process().map(|p| p.pid).unwrap_or(0)
}

pub(super) fn sys_sysinfo(info_ptr: usize) -> i64 {
    if !verify_user_buffer(info_ptr, core::mem::size_of::<SysInfo>()) {
        return -14; // -EFAULT
    }
    let uptime_secs = crate::time::pit::ticks() / 100;
    let proc_count = process::active_process_count();
    let info = SysInfo {
        uptime: uptime_secs as i64,
        // [2.2.0] Carga media real (antes 1.00 fijo): avenrun en SI_LOAD_SHIFT=16.
        loads: { let c = process::cpu_stats::load_average(0); [c[0] << (16 - process::cpu_stats::FSHIFT), c[1] << (16 - process::cpu_stats::FSHIFT), c[2] << (16 - process::cpu_stats::FSHIFT)] },
        // [b191 / T-011] Cifras reales: marcos de usuario del asignador físico (antes se
        // devolvía el montículo del núcleo, 64 MiB, y el JVM concluía "Too small maximum heap").
        totalram: { let (t, _, _, _) = crate::mem::frame_alloc::stats(); (t * PAGE_SIZE) as u64 },
        freeram: { let (_, l, _, _) = crate::mem::frame_alloc::stats(); (l * PAGE_SIZE) as u64 },
        sharedram: 0,
        bufferram: 0,
        totalswap: 0,
        freeswap: 0,
        procs: proc_count,
        pad: 0,
        _pad1: 0,
        totalhigh: 0,
        freehigh: 0,
        mem_unit: 1,
        _pad2: 0,
        _reserved: [],
    };
    let info_bytes = crate::mem::plain::as_bytes(&info);
    if paging::copy_to_user(info_ptr, info_bytes).is_err() {
        return -14;
    }
    0
}

pub(super) fn sys_getrandom(buf_ptr: usize, buflen: usize, flags: u32) -> i64 {
    const VALID_FLAGS: u32 = 1 | 2; // GRND_NONBLOCK | GRND_RANDOM
    if (flags & !VALID_FLAGS) != 0 {
        return -22; // -EINVAL
    }
    if buflen == 0 {
        return 0;
    }
    if !verify_user_buffer(buf_ptr, buflen) {
        return -14; // -EFAULT
    }
    // [T-059, RFC-0007] Del CSPRNG del núcleo (RDSEED/RDRAND + jitter, ChaCha20); antes, un
    // xorshift sembrado con `rdtsc`. GRND_RANDOM y GRND_NONBLOCK no cambian nada: el
    // generador está sembrado desde la primera llamada y nunca bloquea (como Linux 5.6+).
    let mut kbuf = [0u8; crate::util::random::MAX_REQUEST];
    let mut total = 0usize;
    while total < buflen {
        let chunk_size = (buflen - total).min(kbuf.len());
        crate::util::random::fill(&mut kbuf[..chunk_size]);
        if paging::copy_to_user(buf_ptr + total, &kbuf[..chunk_size]).is_err() {
            kbuf.fill(0);
            return -14;
        }
        total += chunk_size;
    }
    kbuf.fill(0);
    total as i64
}

pub(super) fn sys_sethostname(name_ptr: usize, len: usize) -> i64 {
    // [T-162, RFC-0025] Solo root (CAP_SYS_ADMIN en Linux), y antes que la
    // longitud, como Linux. Antes cualquier usuario cambiaba el nombre.
    if !caller_is_root() {
        return -1; // -EPERM
    }
    if len == 0 || len > 64 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(name_ptr, len) {
        return -14; // -EFAULT
    }
    let mut kbuf = [0u8; 64];
    if paging::copy_from_user(&mut kbuf[..len], name_ptr, len).is_err() {
        return -14;
    }
    let mut h = HOSTNAME.lock();
    h.fill(0);
    h[..len].copy_from_slice(&kbuf[..len]);
    0
}

pub(super) fn sys_gethostname(name_ptr: usize, len: usize) -> i64 {
    if len == 0 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(name_ptr, len) {
        return -14; // -EFAULT
    }
    let h = HOSTNAME.lock();
    let act_len = h.iter().position(|&b| b == 0).unwrap_or(h.len()).min(len - 1);
    let mut out = alloc::vec![0u8; act_len + 1];
    out[..act_len].copy_from_slice(&h[..act_len]);
    out[act_len] = 0;
    if paging::copy_to_user(name_ptr, &out).is_err() {
        return -14;
    }
    0
}

pub(super) fn sys_capget(hdr_ptr: usize, data_ptr: usize) -> i32 {
    if hdr_ptr == 0 || !verify_user_buffer(hdr_ptr, core::mem::size_of::<CapUserHeader>()) {
        return -14; // -EFAULT
    }
    let mut hdr_bytes = [0u8; core::mem::size_of::<CapUserHeader>()];
    let len = hdr_bytes.len();
    if paging::copy_from_user(&mut hdr_bytes, hdr_ptr, len).is_err() {
        return -14;
    }
    let Some(mut hdr) = crate::mem::plain::read_from::<CapUserHeader>(&hdr_bytes) else { return -14 };
    if hdr.pid < 0 {
        return -22; // -EINVAL
    }
    if hdr.version != LINUX_CAPABILITY_VERSION_1
        && hdr.version != LINUX_CAPABILITY_VERSION_2
        && hdr.version != LINUX_CAPABILITY_VERSION_3
    {
        hdr.version = LINUX_CAPABILITY_VERSION_3;
        let _ = paging::copy_to_user(hdr_ptr, crate::mem::plain::as_bytes(&hdr));
        return -22; // -EINVAL
    }
    if data_ptr != 0 {
        let dlen = core::mem::size_of::<CapUserData>();
        if !verify_user_buffer(data_ptr, dlen) {
            return -14;
        }
        let is_root = process::current_uid() == 0 || process::current_euid() == 0;
        let cap_bits = if is_root { 0xffff_ffff } else { 0x0000_0000 };
        let data = CapUserData {
            effective: cap_bits,
            permitted: cap_bits,
            inheritable: cap_bits,
        };
        let _ = paging::copy_to_user(data_ptr, crate::mem::plain::as_bytes(&data));
    }
    0
}

/// [T-103] Lee la misma fuente que `uname` (`DOMAIN_NAME`). Semántica
/// nativa: si el nombre con su NUL no cabe en `len`, -EINVAL (no se recorta en
/// silencio; antes el corte era un «menos de 8» arbitrario).
pub(super) fn sys_getdomainname(name_ptr: usize, len: usize) -> i32 {
    let name = DOMAIN_NAME.as_bytes();
    if len < name.len() + 1 {
        return -22; // -EINVAL
    }
    if name_ptr == 0 || !verify_user_buffer(name_ptr, name.len() + 1) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 65];
    buf[..name.len()].copy_from_slice(name);
    if paging::copy_to_user(name_ptr, &buf[..name.len() + 1]).is_err() {
        return -14;
    }
    0
}

pub(super) fn sys_setfsuid(fsuid: u32) -> i32 {
    process::setfsuid(fsuid) as i32
}

pub(super) fn sys_setfsgid(fsgid: u32) -> i32 {
    process::setfsgid(fsgid) as i32
}
