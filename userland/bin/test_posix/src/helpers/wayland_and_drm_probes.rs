//! Sondas de las decoraciones (T-181), la ventana wl_shm (TEST 5023), la cabecera ELF de execve (T-105) y el dispositivo DRM (T-185).
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

/// Lanza `portix-wl --serve --once`, ejecuta el cliente y espera al servidor
/// (con --once termina al cerrarse el cliente; si no, SIGKILL a los 3 s).

/// [T-139, RFC-0004] El compositor se concede a si mismo la pantalla (MMIO del
/// framebuffer) y la entrada antes del execve: acto explicito de root, sin
/// carrera; si el llamador no es root efectivo, sube al euid 0 y lo restablece.
pub(crate) fn grant_screen_self() {
    let euid = portix_rt::syscall::sys_geteuid();
    if euid != 0 && portix_rt::setresuid(u32::MAX, 0, u32::MAX).is_err() { return; }
    #[repr(C)]
    struct Fb { phys: u64, width: u32, height: u32, bpp: u32, pitch: u32 }
    let mut f = Fb { phys: 0, width: 0, height: 0, bpp: 0, pitch: 0 };
    // SAFETY: `f` es un struct plano repr(C) del tamaño que FB_INFO copia.
    let rc = unsafe { portix_rt::syscall!(353u64, &mut f as *mut Fb as u64) as i64 };
    if rc == 0 && f.width > 0 && f.phys != 0 {
        let fb_len = ((f.pitch as u64) * (f.height as u64) + 0xFFF) & !0xFFF;
        let len = if fb_len < 0x40_0000 { 0x40_0000 } else { fb_len };
        let yo = portix_rt::getpid() as u64;
        // SAFETY: argumentos validados por la llamada; MMIO (1) y entrada (3).
        let _ = unsafe { portix_rt::syscall!(358u64, yo, 1u64, f.phys, len) as i64 };
        let _ = unsafe { portix_rt::syscall!(358u64, yo, 3u64, 0u64, 0u64) as i64 };
    }
    if euid != 0 { let _ = portix_rt::setresuid(u32::MAX, euid as u32, u32::MAX); }
}

pub(crate) fn t181_probe_decoration() -> Result<alloc::string::String, alloc::string::String> {
    use portix_rt::syscall as sc;
    release_wayland_socket();
    let pid = sc::sys_fork();
    if pid == 0 {
        // [T-139] Pantalla y entrada antes del execve (ver grant_screen_self).
        grant_screen_self();
        let a0 = b"/bin/portix-wl\0";
        let a1 = b"--serve\0";
        let a2 = b"--once\0";
        let argv: [*const u8; 4] = [a0.as_ptr(), a1.as_ptr(), a2.as_ptr(), core::ptr::null()];
        let r = sc::sys_execve(a0.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
        sc::sys_exit((100 - r) as i32);
    }
    if pid < 0 { return Err(alloc::format!("fork={}", pid)); }
    let r = t181_client();
    let mut st = 0i32;
    let mut exited = false;
    for _ in 0..300 {
        if sc::sys_waitpid(pid as i32, &mut st, 1) == pid { exited = true; break; }
        t181_sleep_ms(10);
    }
    if !exited {
        let _ = sc::sys_kill(pid as i32, 9);
        let _ = sc::sys_waitpid(pid as i32, &mut st, 0);
    }
    r.map(|x| alloc::format!("{}; servidor terminado={}", x, exited))
}

// ── [T-105, lote 6] TEST 5023: una ventana wl_shm de verdad en portix-wl ───

/// Sendmsg de un mensaje Wayland con un descriptor (SCM_RIGHTS), como hace
/// libwayland con wl_shm.create_pool.
pub(crate) fn t5023_send_with_fd(fd: i32, data: &[u8], passed: i32) -> Result<(), String> {
    let iov = [data.as_ptr() as usize, data.len()];
    let mut cmsg = [0u8; 24];
    cmsg[0..8].copy_from_slice(&20u64.to_ne_bytes()); // CMSG_LEN(4)
    cmsg[8..12].copy_from_slice(&1i32.to_ne_bytes());  // SOL_SOCKET
    cmsg[12..16].copy_from_slice(&1i32.to_ne_bytes()); // SCM_RIGHTS
    cmsg[16..20].copy_from_slice(&passed.to_ne_bytes());
    let hdr = portix_rt::syscall::MsgHdr { msg_name: 0, msg_namelen: 0, msg_iov: iov.as_ptr() as usize, msg_iovlen: 1, msg_control: cmsg.as_ptr() as usize, msg_controllen: 24, msg_flags: 0 };
    let n = portix_rt::syscall::sys_sendmsg(fd, &hdr as *const _, 0);
    if n != data.len() as i64 { return Err(alloc::format!("sendmsg con SCM_RIGHTS={}", n)); }
    Ok(())
}

/// Posicion del evento (objeto, opcode) en una tanda, si llego.
pub(crate) fn t5023_pos(ev: &[(u32, u16, Vec<u8>)], obj: u32, op: u16) -> Option<usize> {
    ev.iter().position(|(o, p, _)| *o == obj && *p == op)
}

/// FNV-1a sobre el byte azul de cada pixel, en el orden en que lo recorre
/// `render` de portix-wl: si el servidor imprime el mismo, leyo esos pixeles.
fn t5023_fnv_blue(px: &[u8], width: usize, height: usize, stride: usize) -> u32 {
    let mut h = 2_166_136_261u32;
    for y in 0..height {
        for x in 0..width {
            h ^= px[y * stride + x * 4] as u32;
            h = h.wrapping_mul(16_777_619);
        }
    }
    h
}

/// Cliente: registro, wl_shm con sus formatos, pool por SCM_RIGHTS con dos
/// wl_buffer (uno en el desplazamiento 0 y otro en 16384), ventana xdg y dos
/// frames con attach + damage + frame + commit. Devuelve el hash del segundo.
fn t5023_client() -> Result<(u32, String), String> {
    use portix_rt::syscall as sc;
    use alloc::format;
    const W: usize = 64;
    const H: usize = 64;
    const STRIDE: usize = W * 4;
    const OFF_B: usize = 16384;
    const POOL: usize = 32768;
    let mut fd = -1i32;
    for _ in 0..500 {
        let s = sc::sys_socket(1, 1, 0);
        if s < 0 { return Err(format!("socket={}", s)); }
        let mut addr = [0u8; 110];
        addr[0] = 1;
        let path = b"/tmp/wayland-0";
        addr[2..2 + path.len()].copy_from_slice(path);
        if sc::sys_connect(s as i32, addr.as_ptr(), (2 + path.len() + 1) as u32) == 0 { fd = s as i32; break; }
        let _ = sc::sys_close(s as i32);
        t181_sleep_ms(10);
    }
    if fd < 0 { return Err(String::from("portix-wl no escucha en /tmp/wayland-0 en 5 s")); }
    let mfd = sc::sys_memfd_create(b"t5023\0".as_ptr(), 0) as i32;
    let r = (|| -> Result<(u32, String), String> {
        // 1. Registro: wl_compositor, wl_shm y xdg_wm_base.
        let mut out = Vec::new();
        t181_msg(&mut out, 1, 1, &[2]);
        t181_msg(&mut out, 1, 0, &[3]);
        t181_send(fd, &out)?;
        let ev = t181_read_until(fd, 3)?;
        let mut globals: Vec<(u32, String, u32)> = Vec::new();
        for (o, op, a) in ev.iter() {
            if *o != 2 || *op != 0 { continue; }
            let len = t181_u32(a, 4) as usize;
            if len == 0 || a.len() < 8 + len + 4 { continue; }
            let iface: String = core::str::from_utf8(&a[8..8 + len - 1]).unwrap_or("").into();
            globals.push((t181_u32(a, 0), iface, t181_u32(a, 8 + ((len + 3) & !3))));
        }
        let find = |n: &str| globals.iter().find(|(_, i, _)| i == n).map(|(nm, _, v)| (*nm, *v));
        let (Some(comp), Some(shm), Some(wm)) = (find("wl_compositor"), find("wl_shm"), find("xdg_wm_base")) else {
            return Err(format!("faltan wl_compositor, wl_shm o xdg_wm_base ({} globales)", globals.len()));
        };
        // 2. bind: wl_shm anuncia ARGB8888 (0) y XRGB8888 (1).
        let mut out = Vec::new();
        t181_bind(&mut out, comp.0, "wl_compositor", comp.1.min(4), 4);
        t181_bind(&mut out, shm.0, "wl_shm", 1, 5);
        t181_bind(&mut out, wm.0, "xdg_wm_base", wm.1.min(2), 6);
        t181_msg(&mut out, 1, 0, &[7]);
        t181_send(fd, &out)?;
        let ev = t181_read_until(fd, 7)?;
        let formats: Vec<u32> = ev.iter().filter(|(o, op, _)| *o == 5 && *op == 0).map(|(_, _, a)| t181_u32(a, 0)).collect();
        if !formats.contains(&0) || !formats.contains(&1) {
            return Err(format!("wl_shm.format: {:?} (se esperaban 0 y 1)", formats));
        }
        // 3. Ventana xdg: el primer commit sin buffer recibe los configure.
        let mut out = Vec::new();
        t181_msg(&mut out, 4, 0, &[8]);     // create_surface -> 8
        t181_msg(&mut out, 6, 2, &[9, 8]);  // get_xdg_surface -> 9
        t181_msg(&mut out, 9, 1, &[10]);    // get_toplevel -> 10
        t181_msg(&mut out, 8, 6, &[]);      // commit
        t181_msg(&mut out, 1, 0, &[11]);
        t181_send(fd, &out)?;
        let ev = t181_read_until(fd, 11)?;
        let (Some(it), Some(ix)) = (t5023_pos(&ev, 10, 0), t5023_pos(&ev, 9, 0)) else {
            return Err(format!("sin xdg_toplevel.configure y xdg_surface.configure tras el primer commit ({} eventos)", ev.len()));
        };
        if ix < it { return Err(String::from("xdg_surface.configure llego antes que xdg_toplevel.configure")); }
        let serial = t181_u32(&ev[ix].2, 0);
        // 4. Pool compartido: memfd con dos imagenes de 64x64 XRGB8888.
        if mfd < 0 { return Err(format!("memfd_create={}", mfd)); }
        if sc::sys_ftruncate(mfd, POOL as i64) != 0 { return Err(String::from("ftruncate del memfd")); }
        let p = sc::sys_mmap_off(0, POOL, 3, 1, mfd, 0);
        if p < 0 { return Err(format!("mmap del memfd={}", p)); }
        // SAFETY: `p` es un mapeo MAP_SHARED de POOL bytes recien creado y
        // solo este cliente lo escribe mientras vive el slice.
        let px = unsafe { core::slice::from_raw_parts_mut(p as *mut u8, POOL) };
        for i in 0..W * H { px[i * 4..i * 4 + 4].copy_from_slice(&[0x99, 0x66, 0x33, 0xFF]); }
        for y in 0..H {
            for x in 0..W {
                let o = OFF_B + y * STRIDE + x * 4;
                px[o..o + 4].copy_from_slice(&[((x * 4) ^ (y * 4)) as u8, (x * 4) as u8, (y * 4) as u8, 0xFF]);
            }
        }
        let hash_b = t5023_fnv_blue(&px[OFF_B..], W, H, STRIDE);
        let _ = sc::sys_munmap(p as usize, POOL);
        let mut out = Vec::new();
        t181_msg(&mut out, 9, 4, &[serial]);             // ack_configure
        t181_msg(&mut out, 5, 0, &[12, POOL as u32]);  // create_pool(12, fd, size)
        t5023_send_with_fd(fd, &out, mfd)?;
        // 5. Dos wl_buffer del mismo pool y el primer frame (de un solo color).
        let mut out = Vec::new();
        t181_msg(&mut out, 12, 0, &[13, 0, W as u32, H as u32, STRIDE as u32, 1]);
        t181_msg(&mut out, 12, 0, &[16, OFF_B as u32, W as u32, H as u32, STRIDE as u32, 1]);
        t181_msg(&mut out, 8, 1, &[13, 0, 0]);                 // attach
        t181_msg(&mut out, 8, 2, &[0, 0, W as u32, H as u32]); // damage
        t181_msg(&mut out, 8, 3, &[14]);                       // frame -> 14
        t181_msg(&mut out, 8, 6, &[]);                         // commit
        t181_send(fd, &out)?;
        let ev = t181_read_until(fd, 14)?;
        match (t5023_pos(&ev, 13, 0), t5023_pos(&ev, 14, 0)) {
            (Some(r), Some(d)) if r < d => {}
            _ => return Err(format!("frame 1: sin wl_buffer.release del buffer 13 antes del done del callback 14 ({:?})", ev.iter().map(|(o, p, _)| (*o, *p)).collect::<Vec<_>>())),
        }
        // 6. Segundo frame (no uniforme, desde el desplazamiento 16384).
        let mut out = Vec::new();
        t181_msg(&mut out, 8, 1, &[16, 0, 0]);
        t181_msg(&mut out, 8, 2, &[0, 0, W as u32, H as u32]);
        t181_msg(&mut out, 8, 3, &[17]);
        t181_msg(&mut out, 8, 6, &[]);
        t181_send(fd, &out)?;
        let ev = t181_read_until(fd, 17)?;
        match (t5023_pos(&ev, 16, 0), t5023_pos(&ev, 17, 0)) {
            (Some(r), Some(d)) if r < d => {}
            _ => return Err(format!("frame 2: sin wl_buffer.release del buffer 16 antes del done del callback 17 ({:?})", ev.iter().map(|(o, p, _)| (*o, *p)).collect::<Vec<_>>())),
        }
        Ok((hash_b, format!("formatos {:?}, serial {}", formats, serial)))
    })();
    if mfd >= 0 { let _ = sc::sys_close(mfd); }
    let _ = sc::sys_close(fd);
    r
}

/// Lanza `portix-wl --serve --once` y el cliente. Con --once el servidor
/// termina con 0 tras componer el primer frame no uniforme ([T006-PASS]).
pub(crate) fn t5023_shm_window() -> Result<(u32, String), String> {
    use portix_rt::syscall as sc;
    release_wayland_socket();
    let pid = sc::sys_fork();
    if pid == 0 {
        // [T-139] Pantalla y entrada antes del execve (ver grant_screen_self).
        grant_screen_self();
        let a0 = b"/bin/portix-wl\0";
        let a1 = b"--serve\0";
        let a2 = b"--once\0";
        let argv: [*const u8; 4] = [a0.as_ptr(), a1.as_ptr(), a2.as_ptr(), core::ptr::null()];
        let r = sc::sys_execve(a0.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
        sc::sys_exit((100 - r) as i32);
    }
    if pid < 0 { return Err(alloc::format!("fork={}", pid)); }
    let r = t5023_client();
    let mut st = 0i32;
    let mut exited = false;
    for _ in 0..300 {
        if sc::sys_waitpid(pid as i32, &mut st, 1) == pid { exited = true; break; }
        t181_sleep_ms(10);
    }
    if !exited {
        let _ = sc::sys_kill(pid as i32, 9);
        let _ = sc::sys_waitpid(pid as i32, &mut st, 0);
    }
    let (hash, detail) = r?;
    if !exited || st & 0x7f != 0 || (st >> 8) & 0xff != 0 {
        return Err(alloc::format!("portix-wl no termino con 0 tras el frame no uniforme (salio={}, estado={:#x})", exited, st));
    }
    Ok((hash, detail))
}

// ── [T-105, lote 6] TEST 5024: execve rechaza cabeceras ELF malas ──────────

/// execve de una copia de /bin/true con la cabecera estropeada de cinco
/// maneras da -ENOEXEC y el proceso sigue; la copia intacta corre y sale con 0
/// (asi el fallo viene de la cabecera, no de la ruta ni de los permisos).
pub(crate) fn t105_execve_rejects_bad_elf() -> Result<String, String> {
    use portix_rt::syscall as sc;
    let original = portix_rt::fs::read("/bin/true").map_err(|_| String::from("no se pudo leer /bin/true"))?;
    if original.len() < 64 || &original[..4] != b"\x7fELF" { return Err(String::from("/bin/true no es un ELF")); }
    let try_one = |path: &str, data: &[u8]| -> Result<i64, String> {
        if portix_rt::fs::write(path, data).is_err() { return Err(alloc::format!("no se pudo escribir {}", path)); }
        let mut c = Vec::from(path.as_bytes());
        c.push(0);
        if sc::sys_chmod(c.as_ptr(), 0o755) != 0 { return Err(alloc::format!("chmod {}", path)); }
        let pid = sc::sys_fork();
        if pid == 0 {
            let argv: [*const u8; 2] = [c.as_ptr(), core::ptr::null()];
            let r = sc::sys_execve(c.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
            // -ENOEXEC -> 8; cualquier otro error -> 100 + errno.
            sc::sys_exit(if r == -8 { 8 } else { (100 - r) as i32 });
        }
        if pid < 0 { return Err(alloc::format!("fork={}", pid)); }
        let mut st = 0i32;
        let _ = sc::sys_waitpid(pid as i32, &mut st, 0);
        let _ = sc::sys_unlink(c.as_ptr());
        if st & 0x7f != 0 { return Err(alloc::format!("{}: el hijo murio por la senal {}", path, st & 0x7f)); }
        Ok(((st >> 8) & 0xff) as i64)
    };
    let mut failures = String::new();
    let intact_copy = try_one("/tmp/t5024_ok", &original)?;
    if intact_copy != 0 { failures.push_str(&alloc::format!(" la copia intacta salio con {};", intact_copy)); }
    let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();
    cases.push(("texto sin #!", Vec::from(&b"echo hola\n"[..])));
    cases.push(("40 bytes", Vec::from(&original[..40])));
    let mut v = original.clone(); v[4] = 1; cases.push(("ELFCLASS32", v));
    let mut v = original.clone(); v[18] = 0x28; v[19] = 0; cases.push(("e_machine ARM", v));
    let mut v = original.clone(); v[16] = 1; v[17] = 0; cases.push(("ET_REL", v));
    for (name, data) in cases.iter() {
        match try_one("/tmp/t5024_bad", data)? {
            8 => {}
            other => failures.push_str(&alloc::format!(" {}: el hijo salio con {} (8 = -ENOEXEC);", name, other)),
        }
    }
    if !failures.is_empty() { return Err(failures); }
    Ok(String::from("texto sin #!, 40 bytes, ELFCLASS32, e_machine ARM y ET_REL dan -ENOEXEC; la copia intacta sale con 0"))
}

// ── [T-185] Pruebas del dispositivo DRM (/dev/dri/card0) ────────────────────
// Estructuras de drm.h y drm_mode.h (x86-64), las mismas que lee el núcleo.

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct T185Version {
    major: i32, minor: i32, patch: i32,
    name_len: u64, name: u64, date_len: u64, date: u64, desc_len: u64, desc: u64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct T185Mode {
    clock: u32,
    hdisplay: u16, hsync_start: u16, hsync_end: u16, htotal: u16, hskew: u16,
    vdisplay: u16, vsync_start: u16, vsync_end: u16, vtotal: u16, vscan: u16,
    vrefresh: u32, flags: u32, type_: u32, name: [u8; 32],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct T185Resources {
    fb_ptr: u64, crtc_ptr: u64, connector_ptr: u64, encoder_ptr: u64,
    count_fbs: u32, count_crtcs: u32, count_connectors: u32, count_encoders: u32,
    min_width: u32, max_width: u32, min_height: u32, max_height: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct T185Connector {
    encoders_ptr: u64, modes_ptr: u64, props_ptr: u64, prop_values_ptr: u64,
    count_modes: u32, count_props: u32, count_encoders: u32,
    encoder_id: u32, connector_id: u32, connector_type: u32, connector_type_id: u32,
    connection: u32, mm_width: u32, mm_height: u32, subpixel: u32, pad: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct T185Encoder { encoder_id: u32, encoder_type: u32, crtc_id: u32, possible_crtcs: u32, possible_clones: u32 }
#[repr(C)]
#[derive(Clone, Copy)]
struct T185Crtc {
    connectors_ptr: u64, count_connectors: u32, crtc_id: u32, fb_id: u32,
    x: u32, y: u32, gamma_size: u32, mode_valid: u32, mode: T185Mode,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct T185Dumb { height: u32, width: u32, bpp: u32, flags: u32, handle: u32, pitch: u32, size: u64 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct T185MapDumb { handle: u32, pad: u32, offset: u64 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct T185Fb { fb_id: u32, width: u32, height: u32, pitch: u32, bpp: u32, depth: u32, handle: u32 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct T185Fb2 {
    fb_id: u32, width: u32, height: u32, pixel_format: u32, flags: u32,
    handles: [u32; 4], pitches: [u32; 4], offsets: [u32; 4], pad: u32,
    modifier: [u64; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct T185Flip { crtc_id: u32, fb_id: u32, flags: u32, reserved: u32, user_data: u64 }

const _: [(); 64] = [(); core::mem::size_of::<T185Version>()];
const _: [(); 68] = [(); core::mem::size_of::<T185Mode>()];
const _: [(); 64] = [(); core::mem::size_of::<T185Resources>()];
const _: [(); 80] = [(); core::mem::size_of::<T185Connector>()];
const _: [(); 104] = [(); core::mem::size_of::<T185Crtc>()];
const _: [(); 32] = [(); core::mem::size_of::<T185Dumb>()];
const _: [(); 28] = [(); core::mem::size_of::<T185Fb>()];
const _: [(); 104] = [(); core::mem::size_of::<T185Fb2>()];
const _: [(); 24] = [(); core::mem::size_of::<T185Flip>()];

const T185_VERSION: u64 = 0xc0406400;
const T185_GETRESOURCES: u64 = 0xc04064a0;
const T185_GETCRTC: u64 = 0xc06864a1;
const T185_SETCRTC: u64 = 0xc06864a2;
const T185_GETENCODER: u64 = 0xc01464a6;
const T185_GETCONNECTOR: u64 = 0xc05064a7;
const T185_GETFB: u64 = 0xc01c64ad;
const T185_ADDFB: u64 = 0xc01c64ae;
const T185_RMFB: u64 = 0xc00464af;
const T185_PAGE_FLIP: u64 = 0xc01864b0;
const T185_CREATE_DUMB: u64 = 0xc02064b2;
const T185_MAP_DUMB: u64 = 0xc01064b3;
const T185_DESTROY_DUMB: u64 = 0xc00464b4;
const T185_ADDFB2: u64 = 0xc06864b8;
const T185_XR24: u32 = 0x34325258; // DRM_FORMAT_XRGB8888
const T185_AR24: u32 = 0x34325241; // DRM_FORMAT_ARGB8888

fn t185_empty_mode() -> T185Mode {
    T185Mode { clock: 0, hdisplay: 0, hsync_start: 0, hsync_end: 0, htotal: 0, hskew: 0,
        vdisplay: 0, vsync_start: 0, vsync_end: 0, vtotal: 0, vscan: 0,
        vrefresh: 0, flags: 0, type_: 0, name: [0; 32] }
}

fn t185_ioctl<T>(fd: i32, req: u64, v: &mut T) -> i64 {
    portix_rt::syscall::sys_ioctl(fd, req, v as *mut T as usize)
}

fn t185_open(flags: u32) -> i32 {
    portix_rt::syscall::sys_open(b"/dev/dri/card0\0".as_ptr(), flags) as i32
}

/// El modo del único conector (lo que lee un cliente KMS antes de SETCRTC).
fn t185_mode(fd: i32) -> Result<T185Mode, alloc::string::String> {
    let mut mode = t185_empty_mode();
    let mut enc = [0u32; 1];
    let mut c = T185Connector { connector_id: 1, count_modes: 1, count_encoders: 1,
        modes_ptr: &mut mode as *mut T185Mode as u64, encoders_ptr: enc.as_mut_ptr() as u64, ..Default::default() };
    let r = t185_ioctl(fd, T185_GETCONNECTOR, &mut c);
    if r != 0 { return Err(alloc::format!("GETCONNECTOR={}", r)); }
    if mode.hdisplay == 0 || mode.vdisplay == 0 { return Err(alloc::string::String::from("modo 0x0")); }
    Ok(mode)
}

/// Dumb buffer + framebuffer (ADDFB) del tamaño pedido.
fn t185_create_fb(fd: i32, w: u32, h: u32) -> Result<(T185Dumb, u32), alloc::string::String> {
    let mut d = T185Dumb { width: w, height: h, bpp: 32, ..Default::default() };
    let r = t185_ioctl(fd, T185_CREATE_DUMB, &mut d);
    if r != 0 { return Err(alloc::format!("CREATE_DUMB={}", r)); }
    let mut f = T185Fb { width: w, height: h, pitch: d.pitch, bpp: 32, depth: 24, handle: d.handle, ..Default::default() };
    let r = t185_ioctl(fd, T185_ADDFB, &mut f);
    if r != 0 {
        let mut h2 = d.handle;
        let _ = t185_ioctl(fd, T185_DESTROY_DUMB, &mut h2);
        return Err(alloc::format!("ADDFB={}", r));
    }
    Ok((d, f.fb_id))
}

fn t185_remove_fb(fd: i32, handle: u32, fb: u32) {
    let mut id = fb;
    let _ = t185_ioctl(fd, T185_RMFB, &mut id);
    let mut h = handle;
    let _ = t185_ioctl(fd, T185_DESTROY_DUMB, &mut h);
}

fn t185_setcrtc(fd: i32, fb: u32, mode: T185Mode) -> i64 {
    let mut conn = [1u32];
    let mut c = T185Crtc { connectors_ptr: conn.as_mut_ptr() as u64, count_connectors: 1, crtc_id: 1,
        fb_id: fb, x: 0, y: 0, gamma_size: 0, mode_valid: 1, mode: mode };
    t185_ioctl(fd, T185_SETCRTC, &mut c)
}

fn t185_crtc_fb(fd: i32) -> i64 {
    let mut c = T185Crtc { connectors_ptr: 0, count_connectors: 0, crtc_id: 1, fb_id: 0xdead,
        x: 0, y: 0, gamma_size: 0, mode_valid: 0, mode: t185_empty_mode() };
    let r = t185_ioctl(fd, T185_GETCRTC, &mut c);
    if r != 0 { r } else { c.fb_id as i64 }
}

/// TEST 4052: open de /dev/dri/card0 con O_CLOEXEC y O_NONBLOCK, una segunda
/// apertura independiente, card1 inexistente y close.
pub(crate) fn t185_open_test() -> Result<alloc::string::String, alloc::string::String> {
    use portix_rt::syscall as sc;
    let fd = t185_open(2 | 0x800 | 0x80000);
    if fd < 0 { return Err(alloc::format!("open(card0, O_RDWR|O_NONBLOCK|O_CLOEXEC)={}", fd)); }
    let fdflags = sc::sys_fcntl(fd, 1, 0); // F_GETFD
    let flflags = sc::sys_fcntl(fd, 3, 0); // F_GETFL
    let fd2 = t185_open(2);
    let fd2flags = if fd2 >= 0 { sc::sys_fcntl(fd2, 1, 0) } else { -1 };
    let fd2fl = if fd2 >= 0 { sc::sys_fcntl(fd2, 3, 0) } else { -1 };
    let card1 = sc::sys_open(b"/dev/dri/card1\0".as_ptr(), 2);
    if card1 >= 0 { let _ = sc::sys_close(card1 as i32); }
    let c1 = sc::sys_close(fd);
    let c2 = if fd2 >= 0 { sc::sys_close(fd2) } else { -1 };
    let c3 = sc::sys_close(fd); // ya cerrado: EBADF
    let ok = fd2 >= 0 && fd2 != fd && fdflags == 1 && flflags >= 0 && flflags & 0x800 != 0 && flflags & 3 == 2
        && fd2flags == 0 && fd2fl >= 0 && fd2fl & 0x800 == 0 && card1 == -2 && c1 == 0 && c2 == 0 && c3 == -9;
    let r = alloc::format!("fd={} FD_CLOEXEC={} F_GETFL={:#x}; fd2={} FD_CLOEXEC={} F_GETFL={:#x}; card1={}; close={}/{}/{}",
        fd, fdflags, flflags, fd2, fd2flags, fd2fl, card1, c1, c2, c3);
    if ok { Ok(r) } else { Err(r) }
}

/// TEST 4053: DRM_IOCTL_VERSION en dos pasadas, como libdrm: longitudes y
/// luego las cadenas, sin escribir más allá de la capacidad dada.
pub(crate) fn t185_version() -> Result<alloc::string::String, alloc::string::String> {
    let fd = t185_open(2);
    if fd < 0 { return Err(alloc::format!("open={}", fd)); }
    let r = (|| {
        let mut v = T185Version::default();
        let r1 = t185_ioctl(fd, T185_VERSION, &mut v);
        if r1 != 0 { return Err(alloc::format!("VERSION(longitudes)={}", r1)); }
        let (nl, dl, el) = (v.name_len as usize, v.date_len as usize, v.desc_len as usize);
        if nl == 0 || nl > 64 || dl == 0 || dl > 64 || el == 0 || el > 128 {
            return Err(alloc::format!("longitudes {}/{}/{}", nl, dl, el));
        }
        // Un byte centinela detrás de cada cadena: la capacidad es la longitud justa.
        let mut name = [0xAAu8; 65]; let mut date = [0xAAu8; 65]; let mut desc = [0xAAu8; 129];
        v.name = name.as_mut_ptr() as u64; v.date = date.as_mut_ptr() as u64; v.desc = desc.as_mut_ptr() as u64;
        let r2 = t185_ioctl(fd, T185_VERSION, &mut v);
        if r2 != 0 { return Err(alloc::format!("VERSION(cadenas)={}", r2)); }
        let n = core::str::from_utf8(&name[..nl]).unwrap_or("?");
        let d = core::str::from_utf8(&date[..dl]).unwrap_or("?");
        let e = core::str::from_utf8(&desc[..el]).unwrap_or("?");
        let sentinels = name[nl] == 0xAA && date[dl] == 0xAA && desc[el] == 0xAA;
        let date_ok = dl == 8 && date[..8].iter().all(|b| b.is_ascii_digit());
        let s = alloc::format!("v{}.{}.{} nombre={:?} fecha={:?} desc={:?} centinelas={}", v.major, v.minor, v.patch, n, d, e, sentinels);
        if v.major == 1 && n == "portix-vbe" && date_ok && e.contains("dumb KMS") && sentinels { Ok(s) } else { Err(s) }
    })();
    let _ = portix_rt::syscall::sys_close(fd);
    r
}

/// TEST 4054: ADDFB2 acepta XRGB8888 lineal de un plano, rechaza ARGB8888 y un
/// segundo plano, y GETFB devuelve lo registrado.
pub(crate) fn t185_addfb2() -> Result<alloc::string::String, alloc::string::String> {
    let fd = t185_open(2);
    if fd < 0 { return Err(alloc::format!("open={}", fd)); }
    let r = (|| {
        let mut d = T185Dumb { width: 64, height: 32, bpp: 32, ..Default::default() };
        let r = t185_ioctl(fd, T185_CREATE_DUMB, &mut d);
        if r != 0 { return Err(alloc::format!("CREATE_DUMB={}", r)); }
        let base = T185Fb2 { width: 64, height: 32, pixel_format: T185_XR24,
            handles: [d.handle, 0, 0, 0], pitches: [d.pitch, 0, 0, 0], ..Default::default() };
        let mut ar = base; ar.pixel_format = T185_AR24;
        let r_ar = t185_ioctl(fd, T185_ADDFB2, &mut ar);
        let mut two = base; two.handles[1] = d.handle; two.pitches[1] = d.pitch;
        let r_two = t185_ioctl(fd, T185_ADDFB2, &mut two);
        let mut xr = base;
        let r_xr = t185_ioctl(fd, T185_ADDFB2, &mut xr);
        let mut g = T185Fb { fb_id: xr.fb_id, ..Default::default() };
        let r_g = if r_xr == 0 { t185_ioctl(fd, T185_GETFB, &mut g) } else { -1 };
        if r_xr == 0 { let mut id = xr.fb_id; let _ = t185_ioctl(fd, T185_RMFB, &mut id); }
        let mut gone = T185Fb { fb_id: xr.fb_id, ..Default::default() };
        let r_gone = t185_ioctl(fd, T185_GETFB, &mut gone);
        let mut h = d.handle;
        let r_d = t185_ioctl(fd, T185_DESTROY_DUMB, &mut h);
        let s = alloc::format!("AR24={} two_flat={} XR24={} fb={} GETFB={} ({}x{} pitch={} bpp={} depth={} handle={}) tras RMFB={} DESTROY={}",
            r_ar, r_two, r_xr, xr.fb_id, r_g, g.width, g.height, g.pitch, g.bpp, g.depth, g.handle == d.handle, r_gone, r_d);
        if r_ar == -22 && r_two == -22 && r_xr == 0 && xr.fb_id != 0 && r_g == 0 && g.width == 64 && g.height == 32
            && g.pitch == d.pitch && g.bpp == 32 && g.depth == 24 && g.handle == d.handle && r_gone == -2 && r_d == 0 { Ok(s) } else { Err(s) }
    })();
    let _ = portix_rt::syscall::sys_close(fd);
    r
}

/// TEST 4989: MODE_GETRESOURCES en dos pasadas (un CRTC, un conector, un
/// encoder, id 1), el conector conectado con un modo del tamaño de la
/// pantalla, el encoder unido al CRTC 1, y GETCRTC con ese modo.
pub(crate) fn t185_resources() -> Result<alloc::string::String, alloc::string::String> {
    let fd = t185_open(2);
    if fd < 0 { return Err(alloc::format!("open={}", fd)); }
    let r = (|| {
        let mut r = T185Resources::default();
        let r1 = t185_ioctl(fd, T185_GETRESOURCES, &mut r);
        if r1 != 0 { return Err(alloc::format!("GETRESOURCES(cuentas)={}", r1)); }
        let (nc, nn, ne) = (r.count_crtcs, r.count_connectors, r.count_encoders);
        let mut crtcs = [0u32; 8]; let mut cons = [0u32; 8]; let mut encs = [0u32; 8];
        let mut r2 = T185Resources { crtc_ptr: crtcs.as_mut_ptr() as u64, count_crtcs: 8,
            connector_ptr: cons.as_mut_ptr() as u64, count_connectors: 8,
            encoder_ptr: encs.as_mut_ptr() as u64, count_encoders: 8, ..Default::default() };
        let rr = t185_ioctl(fd, T185_GETRESOURCES, &mut r2);
        if rr != 0 { return Err(alloc::format!("GETRESOURCES(ids)={}", rr)); }
        let mode = t185_mode(fd)?;
        let mut c = T185Connector { connector_id: 1, ..Default::default() };
        let rc = t185_ioctl(fd, T185_GETCONNECTOR, &mut c);
        let mut bad_conn = T185Connector { connector_id: 2, ..Default::default() };
        let rc_bad = t185_ioctl(fd, T185_GETCONNECTOR, &mut bad_conn);
        let mut e = T185Encoder { encoder_id: 1, ..Default::default() };
        let re = t185_ioctl(fd, T185_GETENCODER, &mut e);
        let mut crtc = T185Crtc { connectors_ptr: 0, count_connectors: 0, crtc_id: 1, fb_id: 0,
            x: 0, y: 0, gamma_size: 0, mode_valid: 0, mode: t185_empty_mode() };
        let rcr = t185_ioctl(fd, T185_GETCRTC, &mut crtc);
        let mut crtc2 = crtc; crtc2.crtc_id = 2;
        let rcr2 = t185_ioctl(fd, T185_GETCRTC, &mut crtc2);
        let (w, h) = (mode.hdisplay as u32, mode.vdisplay as u32);
        let s = alloc::format!("crtcs={} conectores={} encoders={} ids={}/{}/{}; min/max {}x{}..{}x{}; conector conexion={} modos={} encoder={} tipo={}; modo {}x{}@{} {:?}; encoder crtc={} possible={:#x}; GETCRTC={} valido={} {}x{}; conector2={} crtc2={}",
            nc, nn, ne, crtcs[0], cons[0], encs[0], r2.min_width, r2.min_height, r2.max_width, r2.max_height,
            c.connection, c.count_modes, c.encoder_id, c.connector_type, w, h, mode.vrefresh,
            core::str::from_utf8(&mode.name[..mode.name.iter().position(|&b| b == 0).unwrap_or(0)]).unwrap_or("?"),
            e.crtc_id, e.possible_crtcs, rcr, crtc.mode_valid, crtc.mode.hdisplay, crtc.mode.vdisplay, rc_bad, rcr2);
        let ok = nc == 1 && nn == 1 && ne == 1 && r2.count_crtcs == 1 && r2.count_connectors == 1 && r2.count_encoders == 1
            && crtcs[0] == 1 && cons[0] == 1 && encs[0] == 1 && crtcs[1] == 0 && cons[1] == 0
            && r2.min_width == w && r2.max_width == w && r2.min_height == h && r2.max_height == h
            && rc == 0 && c.connection == 1 && c.count_modes == 1 && c.encoder_id == 1 && c.count_encoders == 1
            && rc_bad == -2 && re == 0 && e.crtc_id == 1 && e.possible_crtcs & 1 != 0
            && rcr == 0 && crtc.mode_valid == 1 && crtc.mode.hdisplay as u32 == w && crtc.mode.vdisplay as u32 == h
            && rcr2 == -2;
        if ok { Ok(s) } else { Err(s) }
    })();
    let _ = portix_rt::syscall::sys_close(fd);
    r
}

/// TEST 4990: dumb buffer: CREATE con pitch y tamaño, argumentos malos con
/// EINVAL, MAP_DUMB y mmap compartido que empieza a cero y conserva lo
/// escrito entre dos mapeos, DESTROY con EBUSY mientras un framebuffer lo usa,
/// y ENOENT tras destruirlo.
pub(crate) fn t185_dumb() -> Result<alloc::string::String, alloc::string::String> {
    use portix_rt::syscall as sc;
    let fd = t185_open(2);
    if fd < 0 { return Err(alloc::format!("open={}", fd)); }
    let r = (|| {
        let mut b24 = T185Dumb { width: 100, height: 50, bpp: 24, ..Default::default() };
        let r_b24 = t185_ioctl(fd, T185_CREATE_DUMB, &mut b24);
        let mut zero = T185Dumb { width: 0, height: 50, bpp: 32, ..Default::default() };
        let r_zero = t185_ioctl(fd, T185_CREATE_DUMB, &mut zero);
        let mut d = T185Dumb { width: 100, height: 50, bpp: 32, ..Default::default() };
        let r_c = t185_ioctl(fd, T185_CREATE_DUMB, &mut d);
        if r_c != 0 { return Err(alloc::format!("CREATE_DUMB={} (bpp24={} ancho0={})", r_c, r_b24, r_zero)); }
        let mut m = T185MapDumb { handle: d.handle, ..Default::default() };
        let r_m = t185_ioctl(fd, T185_MAP_DUMB, &mut m);
        let len = d.size as usize;
        let mut zeros = false; let mut keeps = false; let mut private = 0i64;
        if r_m == 0 {
            let p = sc::sys_mmap_off(0, len, 3, 1, fd, m.offset as i64);
            if p > 0 {
                let s = unsafe { core::slice::from_raw_parts_mut(p as *mut u32, len / 4) };
                zeros = s.iter().all(|&x| x == 0);
                for (i, x) in s.iter_mut().enumerate() { *x = 0x00C0_FFEE ^ (i as u32); }
                let _ = sc::sys_munmap(p as usize, len);
                let q = sc::sys_mmap_off(0, len, 3, 1, fd, m.offset as i64);
                if q > 0 {
                    let s2 = unsafe { core::slice::from_raw_parts(q as *const u32, len / 4) };
                    keeps = s2.iter().enumerate().all(|(i, &x)| x == 0x00C0_FFEE ^ (i as u32));
                    let _ = sc::sys_munmap(q as usize, len);
                }
            }
            // MAP_PRIVATE no tiene sentido sobre un buffer de exploración: EINVAL.
            private = sc::sys_mmap_off(0, len, 3, 2, fd, m.offset as i64);
            if private > 0 { let _ = sc::sys_munmap(private as usize, len); }
        }
        let mut f = T185Fb { width: 100, height: 50, pitch: d.pitch, bpp: 32, depth: 24, handle: d.handle, ..Default::default() };
        let r_fb = t185_ioctl(fd, T185_ADDFB, &mut f);
        let mut h = d.handle;
        let r_busy = t185_ioctl(fd, T185_DESTROY_DUMB, &mut h);
        let mut id = f.fb_id;
        let r_rm = t185_ioctl(fd, T185_RMFB, &mut id);
        let mut h = d.handle;
        let r_d = t185_ioctl(fd, T185_DESTROY_DUMB, &mut h);
        let mut h = d.handle;
        let r_d2 = t185_ioctl(fd, T185_DESTROY_DUMB, &mut h);
        let mut m2 = T185MapDumb { handle: d.handle, ..Default::default() };
        let r_m2 = t185_ioctl(fd, T185_MAP_DUMB, &mut m2);
        let p_then = sc::sys_mmap_off(0, len, 3, 1, fd, m.offset as i64);
        if p_then > 0 { let _ = sc::sys_munmap(p_then as usize, len); }
        let s = alloc::format!("bpp24={} ancho0={} create handle={} pitch={} size={}; MAP={} ceros={} conserva={} privado={}; ADDFB={} DESTROY(con fb)={} RMFB={} DESTROY={} otra vez={} MAP={} mmap={}",
            r_b24, r_zero, d.handle, d.pitch, d.size, r_m, zeros, keeps, private, r_fb, r_busy, r_rm, r_d, r_d2, r_m2, p_then);
        let ok = r_b24 == -22 && r_zero == -22 && d.handle != 0 && d.pitch >= 400 && d.size >= (d.pitch as u64) * 50
            && r_m == 0 && m.offset != 0 && zeros && keeps && private == -22
            && r_fb == 0 && r_busy == -16 && r_rm == 0 && r_d == 0 && r_d2 == -2 && r_m2 == -2 && p_then == -2;
        if ok { Ok(s) } else { Err(s) }
    })();
    let _ = sc::sys_close(fd);
    r
}

/// TEST 4991: SETCRTC con un dumb buffer del tamaño de la pantalla: GETCRTC
/// da ese framebuffer; un modo de otro tamaño, un framebuffer pequeño, otro
/// conector o un fb inexistente dan error y no lo cambian; RMFB lo apaga.
pub(crate) fn t185_setcrtc_test() -> Result<alloc::string::String, alloc::string::String> {
    let fd = t185_open(2);
    if fd < 0 { return Err(alloc::format!("open={}", fd)); }
    let r = (|| {
        let mode = t185_mode(fd)?;
        let (w, h) = (mode.hdisplay as u32, mode.vdisplay as u32);
        let (d, fb) = t185_create_fb(fd, w, h)?;
        let (dp, fbp) = match t185_create_fb(fd, 64, 64) { Ok(x) => x, Err(e) => { t185_remove_fb(fd, d.handle, fb); return Err(e); } };
        let r_ok = t185_setcrtc(fd, fb, mode);
        let after_ok = t185_crtc_fb(fd);
        let mut other = mode; other.hdisplay = other.hdisplay.wrapping_add(16);
        let r_mode = t185_setcrtc(fd, fbp, other);
        let r_peq = t185_setcrtc(fd, fbp, mode);
        let r_nofb = t185_setcrtc(fd, 0x7fff, mode);
        let mut conn = [2u32];
        let mut c = T185Crtc { connectors_ptr: conn.as_mut_ptr() as u64, count_connectors: 1, crtc_id: 1,
            fb_id: fbp, x: 0, y: 0, gamma_size: 0, mode_valid: 1, mode: mode };
        let r_with = t185_ioctl(fd, T185_SETCRTC, &mut c);
        let after_bad = t185_crtc_fb(fd);
        let mut id = fb;
        let r_rm = t185_ioctl(fd, T185_RMFB, &mut id);
        let after_rm = t185_crtc_fb(fd);
        t185_remove_fb(fd, dp.handle, fbp);
        let mut hh = d.handle;
        let r_d = t185_ioctl(fd, T185_DESTROY_DUMB, &mut hh);
        let s = alloc::format!("{}x{} fb={} SETCRTC={} GETCRTC.fb={}; modo+16={} fb64x64={} fb_nonexistent={} conector2={} GETCRTC.fb={}; RMFB={} GETCRTC.fb={} DESTROY={}",
            w, h, fb, r_ok, after_ok, r_mode, r_peq, r_nofb, r_with, after_bad, r_rm, after_rm, r_d);
        let ok = r_ok == 0 && after_ok == fb as i64 && r_mode == -22 && r_peq == -22 && r_nofb == -2 && r_with == -2
            && after_bad == fb as i64 && r_rm == 0 && after_rm == 0 && r_d == 0;
        if ok { Ok(s) } else { Err(s) }
    })();
    let _ = portix_rt::syscall::sys_close(fd);
    r
}

/// Lee un evento de 32 bytes: (tipo, longitud, user_data, secuencia, crtc).
fn t185_event(b: &[u8; 64]) -> (u32, u32, u64, u32, u32) {
    let u = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    (u(0), u(4), (u(8) as u64) | ((u(12) as u64) << 32), u(24), u(28))
}

/// TEST 4992: la cola de eventos es de cada apertura. PAGE_FLIP con
/// DRM_MODE_PAGE_FLIP_EVENT en la apertura A deja un DRM_EVENT_FLIP_COMPLETE
/// con su user_data solo en A: poll y read de B no lo ven (EAGAIN); un búfer
/// de 16 bytes no lo consume; un dup de A comparte la cola; un flip sin el
/// indicador no encola nada; la secuencia avanza uno por flip.
pub(crate) fn t185_events() -> Result<alloc::string::String, alloc::string::String> {
    use portix_rt::syscall as sc;
    let a = t185_open(2 | 0x800);
    let b = t185_open(2 | 0x800);
    if a < 0 || b < 0 {
        if a >= 0 { let _ = sc::sys_close(a); }
        if b >= 0 { let _ = sc::sys_close(b); }
        return Err(alloc::format!("open A={} B={}", a, b));
    }
    let mut a2 = -1i32;
    let r = (|| {
        let mode = t185_mode(a)?;
        let (d, fb) = t185_create_fb(a, mode.hdisplay as u32, mode.vdisplay as u32)?;
        let r = (|| {
            let r_set = t185_setcrtc(a, fb, mode);
            if r_set != 0 { return Err(alloc::format!("SETCRTC={}", r_set)); }
            let mut f = T185Flip { crtc_id: 1, fb_id: fb, flags: 1, reserved: 0, user_data: 0x1185_0000_C0FF_EE01 };
            let r_f1 = t185_ioctl(a, T185_PAGE_FLIP, &mut f);
            let mut pb = sc::PollFd { fd: b, events: sc::POLLIN, revents: 0 };
            let poll_b = sc::sys_poll(&mut pb, 1, 0);
            let mut buf = [0u8; 64];
            let read_b = sc::sys_read(b, buf.as_mut_ptr(), 64);
            let mut pa = sc::PollFd { fd: a, events: sc::POLLIN, revents: 0 };
            let poll_a = sc::sys_poll(&mut pa, 1, 0);
            let short_read = sc::sys_read(a, buf.as_mut_ptr(), 16);
            let n1 = sc::sys_read(a, buf.as_mut_ptr(), 64);
            let e1 = t185_event(&buf);
            let empty = sc::sys_read(a, buf.as_mut_ptr(), 64);
            // dup comparte la apertura: el evento de un flip por A2 se lee por A.
            a2 = sc::sys_dup(a) as i32;
            let mut f2 = T185Flip { crtc_id: 1, fb_id: fb, flags: 1, reserved: 0, user_data: 0x1185_0000_C0FF_EE02 };
            let r_f2 = t185_ioctl(a2, T185_PAGE_FLIP, &mut f2);
            let mut buf2 = [0u8; 64];
            let n2 = sc::sys_read(a, buf2.as_mut_ptr(), 64);
            let e2 = t185_event(&buf2);
            let read_b2 = sc::sys_read(b, buf.as_mut_ptr(), 64);
            let mut f3 = T185Flip { crtc_id: 1, fb_id: fb, flags: 0, reserved: 0, user_data: 3 };
            let r_f3 = t185_ioctl(a, T185_PAGE_FLIP, &mut f3);
            let no_event = sc::sys_read(a, buf.as_mut_ptr(), 64);
            let mut f4 = T185Flip { crtc_id: 1, fb_id: fb, flags: 0x80, reserved: 0, user_data: 4 };
            let r_f4 = t185_ioctl(a, T185_PAGE_FLIP, &mut f4);
            let s = alloc::format!("flip={} B: poll={} read={}; A: poll={} revents={:#x} read16={} read={} evento tipo={} long={} user_data={:#x} seq={} crtc={}; vacio={}; dup flip={} read={} user_data={:#x} seq={}; B otra vez={}; flip sin evento={} read={}; flags malos={}",
                r_f1, poll_b, read_b, poll_a, pa.revents, short_read, n1, e1.0, e1.1, e1.2, e1.3, e1.4, empty,
                r_f2, n2, e2.2, e2.3, read_b2, r_f3, no_event, r_f4);
            let ok = r_f1 == 0 && poll_b == 0 && read_b == -11 && poll_a == 1 && pa.revents & 1 != 0 && short_read == 0
                && n1 == 32 && e1.0 == 2 && e1.1 == 32 && e1.2 == f.user_data && e1.4 == 1 && e1.3 != 0
                && empty == -11 && a2 >= 0 && r_f2 == 0 && n2 == 32 && e2.2 == f2.user_data && e2.3 == e1.3.wrapping_add(1)
                && read_b2 == -11 && r_f3 == 0 && no_event == -11 && r_f4 == -22;
            if ok { Ok(s) } else { Err(s) }
        })();
        t185_remove_fb(a, d.handle, fb);
        r
    })();
    if a2 >= 0 { let _ = sc::sys_close(a2); }
    let _ = sc::sys_close(a);
    let _ = sc::sys_close(b);
    r
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-190, RFC-0025] Las esperas sin plazo y las señales (TEST 4993-4998)
// ═══════════════════════════════════════════════════════════════════════════════

/// Pagina compartida (MAP_SHARED) de la TEST 4998: el hijo espera en ella y el
/// padre puede soltarlo con FUTEX_WAKE/UNLOCK_PI si la prueba falla.
pub(crate) static T190_PAG: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// Crea un hijo que ejecuta `cuerpo(aviso)`; el cuerpo escribe un byte en
/// `aviso` justo antes de bloquearse y no vuelve. El padre espera ese byte,
/// deja 5 ticks para que el hijo quede Blocked, le manda `sig` y mira 1 s
/// (WNOHANG cada 2 ticks) si termina. Devuelve (pid, estado, ticks).
pub(crate) fn t190_spawn(body: fn(i32), sig: i32) -> Result<(i64, Option<i32>, u64), String> {
    use portix_rt::syscall as sc;
    let mut pr = [-1i32; 2];
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { return Err("pipe".into()); }
    let c = sc::sys_fork();
    if c == 0 { let _ = sc::sys_close(pr[0]); body(pr[1]); sc::sys_exit(99); }
    let _ = sc::sys_close(pr[1]);
    if c <= 0 { let _ = sc::sys_close(pr[0]); return Err(alloc::format!("fork={}", c)); }
    let mut l = [0u8; 1];
    let got = sc::sys_read(pr[0], l.as_mut_ptr(), 1);
    let _ = sc::sys_close(pr[0]);
    let mut st = 0i32;
    if got != 1 {
        let _ = sc::sys_waitpid(c as i32, &mut st, 0);
        return Err(alloc::format!("el hijo salio antes de bloquearse (estado {:#x})", st));
    }
    sc::sys_sleep(5);
    let t0 = sc::sys_uptime();
    if sc::sys_kill(c as i32, sig) != 0 { return Err("kill".into()); }
    for _ in 0..50 {
        if sc::sys_waitpid(c as i32, &mut st, 1) == c { return Ok((c, Some(st), sc::sys_uptime().wrapping_sub(t0))); }
        sc::sys_sleep(2);
    }
    Ok((c, None, sc::sys_uptime().wrapping_sub(t0)))
}

pub(crate) fn t190_usr1_handler() {
    SIG_LAST.store(0, Ordering::SeqCst);
    let act = portix_rt::syscall::SigAction { sa_handler: usr1_handler as *const () as usize, sa_flags: 0, sa_mask: 0 };
    let _ = portix_rt::sigaction(10, Some(&act), None);
}
