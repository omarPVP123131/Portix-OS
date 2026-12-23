//! Sondas del subreaper (T-208), pkg (T-177), atributos extendidos, enlaces de ramfs (T-257), httpd (T-258), Wayland (T-249) y el pty y /dev/recovery (T-111).
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

/// Corre en el hijo S de test_posix (con la marca si `as_subreaper`): S crea M,
/// M crea al nieto G y sale. G espera la orden de S, escribe su getppid y sale
/// con 7. Devuelve los fallos en bits: 0 PR_SET fallo, 1 PR_GET no da 1 en S,
/// 2 PR_GET no da 0 en M (no se hereda), 3 montaje, 4 getppid de G no es el
/// esperado, 5 waitpid(G) desde S no lo recoge con 7, 6 sin SIGCHLD en S al
/// morir G, 7 SIGCHLD de M sin descartar.
fn t208_orphan_probe(as_subreaper: bool) -> u32 {
    use portix_rt::syscall as sc;
    let mut failures = 0u32;
    if as_subreaper {
        if sc::sys_prctl(T208_PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) != 0 { failures |= 1 << 0; }
        if t208_subreaper_flag() != 1 { failures |= 1 << 1; }
    }
    let (mut to_parent, mut go) = ([-1i32; 2], [-1i32; 2]);
    if sc::sys_pipe(to_parent.as_mut_ptr()) != 0 || sc::sys_pipe(go.as_mut_ptr()) != 0 { return failures | 1 << 3; }
    let middle = sc::sys_fork();
    if middle == 0 {
        let inherited = t208_subreaper_flag();
        let grandchild = sc::sys_fork();
        if grandchild == 0 {
            let mut b = [0u8; 1];
            let _ = sc::sys_read(go[0], b.as_mut_ptr(), 1);
            let ppid = sc::sys_getppid() as u64;
            let _ = sc::sys_write(to_parent[1], ppid.to_le_bytes().as_ptr(), 8);
            sc::sys_exit(7);
        }
        let _ = sc::sys_write(to_parent[1], (grandchild as u64).to_le_bytes().as_ptr(), 8);
        sc::sys_exit(if inherited == 0 { 0 } else { 1 });
    }
    let _ = sc::sys_close(to_parent[1]);
    let _ = sc::sys_close(go[0]);
    let mut status = 0i32;
    let _ = sc::sys_waitpid(middle as i32, &mut status, 0);
    if portix_rt::wexitstatus(status) != 0 { failures |= 1 << 2; }
    let grandchild = match t208_read_u64(to_parent[0]) { Some(g) if g > 0 && middle > 0 => g as i32, _ => return failures | 1 << 3 };
    // El SIGCHLD de M ya se descarto (acción por defecto); ahora se bloquea para verlo pendiente.
    let block = T208_SIGCHLD_MASK;
    let _ = sc::sys_sigprocmask(0, &block, core::ptr::null_mut()); // SIG_BLOCK
    let mut pending = 0u64;
    let _ = sc::sys_sigpending(&mut pending);
    if pending & T208_SIGCHLD_MASK != 0 { failures |= 1 << 7; }
    let _ = sc::sys_write(go[1], b"g".as_ptr(), 1);
    let expected_ppid = if as_subreaper { sc::sys_getpid() as u64 } else { 1 };
    if t208_read_u64(to_parent[0]) != Some(expected_ppid) { failures |= 1 << 4; }
    if as_subreaper {
        let mut got_sigchld = false;
        for _ in 0..50 {
            let _ = sc::sys_sigpending(&mut pending);
            if pending & T208_SIGCHLD_MASK != 0 { got_sigchld = true; break; }
            sc::sys_sleep(2);
        }
        if !got_sigchld { failures |= 1 << 6; }
        let mut grandchild_status = 0i32;
        let reaped = sc::sys_waitpid(grandchild, &mut grandchild_status, 0);
        if reaped != grandchild as i64 || portix_rt::wexitstatus(grandchild_status) != 7 { failures |= 1 << 5; }
    } else {
        // Lo recoge el pid 1: desde S no es un hijo (ECHILD).
        let mut grandchild_status = 0i32;
        if sc::sys_waitpid(grandchild, &mut grandchild_status, 0) != -10 { failures |= 1 << 5; }
    }
    let _ = sc::sys_close(to_parent[0]);
    let _ = sc::sys_close(go[1]);
    failures
}

fn t208_run_in_child(as_subreaper: bool) -> u32 {
    use portix_rt::syscall as sc;
    let mut result = [-1i32; 2];
    if sc::sys_pipe(result.as_mut_ptr()) != 0 { return u32::MAX; }
    let child = sc::sys_fork();
    if child == 0 {
        let _ = sc::sys_close(result[0]);
        let failures = t208_orphan_probe(as_subreaper);
        let _ = sc::sys_write(result[1], failures.to_le_bytes().as_ptr(), 4);
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(result[1]);
    let mut b = [0u8; 4];
    let got = sc::sys_read(result[0], b.as_mut_ptr(), 4);
    let _ = sc::sys_close(result[0]);
    let mut status = 0i32;
    if child > 0 { let _ = sc::sys_waitpid(child as i32, &mut status, 0); }
    if got == 4 { u32::from_le_bytes(b) } else { u32::MAX }
}

/// TEST 5021. Bits de cada caso en `t208_orphan_probe`.
pub(crate) fn t208_child_subreaper() -> Result<String, String> {
    let with_flag = t208_run_in_child(true);
    let without_flag = t208_run_in_child(false);
    if with_flag != 0 || without_flag != 0 {
        return Err(alloc::format!("con la marca f={:#x}, sin ella f={:#x} (bits: 0 PR_SET_CHILD_SUBREAPER fallo, 1 PR_GET no da 1, 2 el hijo hereda la marca, 3 montaje, 4 getppid del nieto no es el subreaper o 1, 5 waitpid del nieto, 6 sin SIGCHLD al morir el nieto adoptado, 7 SIGCHLD previo sin descartar)", with_flag, without_flag));
    }
    Ok("con la marca el nieto huerfano pasa al subreaper (getppid, waitpid con 7 y SIGCHLD) y el hijo no la hereda; sin ella lo adopta el pid 1 (ECHILD desde el abuelo)".into())
}

// ── [T-177] TEST 5022: pkg del con la base de datos sin escribir ────────────
/// Paquete apk falso con un fichero; `/var/pkg/apk/installed` pasa a ser un
/// directorio (escribirlo da EISDIR) y `pkg del` debe dar [APK-FAIL] y rc 1.
/// Al final se deja todo como estaba.
pub(crate) fn t177_pkg_reports_database_failure() -> Result<String, String> {
    use portix_rt::syscall as sc;
    const DATABASE: &str = "/var/pkg/apk/installed";
    let _ = run_sh("mkdir -p /var/pkg/apk/files");
    if portix_rt::fs::write("/tmp/t177_payload", b"x").is_err()
        || portix_rt::fs::write("/var/pkg/apk/files/t177-probe", b"/tmp/t177_payload").is_err() {
        return Err("montaje: paquete falso".into());
    }
    let had_database = portix_rt::fs::read(DATABASE).is_ok();
    if had_database && sc::sys_rename(b"/var/pkg/apk/installed\0".as_ptr(), b"/var/pkg/apk/installed.t177\0".as_ptr()) != 0 {
        return Err("montaje: no se pudo apartar la base de datos".into());
    }
    let made_dir = sc::sys_mkdir(b"/var/pkg/apk/installed\0".as_ptr(), 0o755);
    let rc = run_sh("/bin/pkg del t177-probe > /tmp/t177_out.txt");
    let output = read_text_file("/tmp/t177_out.txt");
    let _ = sc::sys_rmdir(b"/var/pkg/apk/installed\0".as_ptr());
    if had_database { let _ = sc::sys_rename(b"/var/pkg/apk/installed.t177\0".as_ptr(), b"/var/pkg/apk/installed\0".as_ptr()); }
    let restored = !had_database || portix_rt::fs::read(DATABASE).is_ok();
    let _ = sc::sys_unlink(b"/var/pkg/apk/files/t177-probe\0".as_ptr());
    let _ = sc::sys_unlink(b"/tmp/t177_payload\0".as_ptr());
    if made_dir != 0 || !restored {
        return Err(alloc::format!("montaje: mkdir de la base de datos={} restaurada={}", made_dir, restored));
    }
    let first_line = output.lines().find(|l| l.starts_with("[APK-")).unwrap_or("").trim();
    if rc == 0 || !first_line.starts_with("[APK-FAIL]") || output.contains("[APK-OK]") {
        return Err(alloc::format!("rc={} y '{}' (se espera rc distinto de 0 y [APK-FAIL])", rc, first_line));
    }
    Ok(alloc::format!("rc={} y '{}'", rc, first_line))
}

// Fichero propio para las pruebas de xattr. Antes usaban /etc/hostname y
// /etc/passwd, que son de root: desde T-170 `user.*` pide permiso de escritura
// sobre el fichero, así que un proceso con euid 1001 recibiría EACCES.
const XATTR_FIXTURE: &[u8] = b"/tmp/xattr_fixture\0";

pub(crate) fn xattr_fixture_path() -> &'static [u8] {
    let fd = portix_rt::syscall::sys_open(XATTR_FIXTURE.as_ptr(), 0x0042);
    if fd >= 0 {
        let _ = portix_rt::syscall::sys_close(fd as i32);
    }
    XATTR_FIXTURE
}

// ── [T-257] TEST 5025: stat sigue los enlaces simbolicos de ramfs ──────────
const T257_PATHS: [&[u8]; 9] = [
    b"/tmp/t257_l\0", b"/tmp/t257_c\0", b"/tmp/t257_x\0", b"/tmp/t257_dl\0", b"/tmp/t257_up\0",
    b"/tmp/t257_r\0", b"/tmp/t257_a\0", b"/tmp/t257_b\0", b"/tmp/t257_f\0",
];

fn t257_cleanup() {
    use portix_rt::syscall as sc;
    for p in T257_PATHS { let _ = sc::sys_unlink(p.as_ptr()); }
    let _ = sc::sys_rmdir(b"/tmp/t257_d\0".as_ptr());
}

fn t257_stat(path: &[u8]) -> Result<portix_rt::fs::Stat, i64> {
    let mut st = portix_rt::fs::Stat::default();
    let r = portix_rt::syscall::sys_stat(path.as_ptr(), &mut st as *mut _ as *mut u8);
    if r == 0 { Ok(st) } else { Err(r) }
}

fn t257_lstat(path: &[u8]) -> Result<portix_rt::fs::Stat, i64> {
    let mut st = portix_rt::fs::Stat::default();
    let r = portix_rt::syscall::sys_lstat(path.as_ptr(), &mut st);
    if r == 0 { Ok(st) } else { Err(r) }
}

/// TEST 5025. En /tmp (ramfs): `t257_f` (7 bytes, 0640) y enlaces a el. Cada
/// bit de `failures` es un caso: 0 stat del enlace relativo no da el modo,
/// tamano e inodo de `t257_f`; 1 lstat no da el enlace (S_IFLNK, 6 bytes,
/// otro inodo); 2 cadena absoluta -> relativo; 3 a /etc/passwd (ext2) no da
/// su inodo; 4 a un directorio no da S_IFDIR; 5 "../tmp/t257_f"; 6 roto no da
/// ENOENT; 7 lstat del roto no da el enlace; 8 bucle no da ELOOP; 9 getxattr
/// por el enlace no lee el atributo del destino.
pub(crate) fn t257_stat_follows_ramfs_links() -> Result<String, String> {
    use portix_rt::syscall as sc;
    const S_IFMT: u32 = 0o170000;
    t257_cleanup();
    let fd = sc::sys_open(b"/tmp/t257_f\0".as_ptr(), 0x241); // O_WRONLY | O_CREAT | O_TRUNC
    if fd < 0 { return Err(alloc::format!("crear /tmp/t257_f: {}", fd)); }
    let w = sc::sys_write(fd as i32, b"portix\n".as_ptr(), 7);
    let _ = sc::sys_close(fd as i32);
    if w != 7 || sc::sys_chmod(b"/tmp/t257_f\0".as_ptr(), 0o640) != 0 {
        t257_cleanup();
        return Err(alloc::format!("escribir o chmod /tmp/t257_f: {}", w));
    }
    let prep = [
        sc::sys_mkdir(b"/tmp/t257_d\0".as_ptr(), 0o755),
        sc::sys_symlink(b"t257_f\0".as_ptr(), b"/tmp/t257_l\0".as_ptr()) as i64,
        sc::sys_symlink(b"/tmp/t257_l\0".as_ptr(), b"/tmp/t257_c\0".as_ptr()) as i64,
        sc::sys_symlink(b"/etc/passwd\0".as_ptr(), b"/tmp/t257_x\0".as_ptr()) as i64,
        sc::sys_symlink(b"t257_d\0".as_ptr(), b"/tmp/t257_dl\0".as_ptr()) as i64,
        sc::sys_symlink(b"../tmp/t257_f\0".as_ptr(), b"/tmp/t257_up\0".as_ptr()) as i64,
        sc::sys_symlink(b"/tmp/t257_nothing\0".as_ptr(), b"/tmp/t257_r\0".as_ptr()) as i64,
        sc::sys_symlink(b"t257_b\0".as_ptr(), b"/tmp/t257_a\0".as_ptr()) as i64,
        sc::sys_symlink(b"t257_a\0".as_ptr(), b"/tmp/t257_b\0".as_ptr()) as i64,
        sc::sys_setxattr(b"/tmp/t257_f\0".as_ptr(), b"user.t257\0".as_ptr(), b"destino".as_ptr(), 7, 0) as i64,
    ];
    if prep.iter().any(|&r| r != 0) {
        t257_cleanup();
        return Err(alloc::format!("preparacion: {:?}", prep));
    }
    let f = match t257_stat(b"/tmp/t257_f\0") { Ok(st) => st, Err(e) => { t257_cleanup(); return Err(alloc::format!("stat /tmp/t257_f: {}", e)); } };
    let es_f = |r: &Result<portix_rt::fs::Stat, i64>| matches!(r, Ok(st) if st.st_mode == 0o100640 && st.st_size == 7 && st.st_ino == f.st_ino);
    let mut failures = 0u32;
    if !es_f(&t257_stat(b"/tmp/t257_l\0")) { failures |= 1 << 0; }
    match t257_lstat(b"/tmp/t257_l\0") {
        Ok(st) if st.st_mode & S_IFMT == 0o120000 && st.st_size == 6 && st.st_ino != f.st_ino => {}
        _ => failures |= 1 << 1,
    }
    if !es_f(&t257_stat(b"/tmp/t257_c\0")) { failures |= 1 << 2; }
    match (t257_stat(b"/tmp/t257_x\0"), t257_stat(b"/etc/passwd\0")) {
        (Ok(a), Ok(b)) if a.st_ino == b.st_ino && a.st_dev == b.st_dev && a.st_mode & S_IFMT == 0o100000 => {}
        _ => failures |= 1 << 3,
    }
    if !matches!(t257_stat(b"/tmp/t257_dl\0"), Ok(st) if st.st_mode & S_IFMT == 0o040000) { failures |= 1 << 4; }
    if !es_f(&t257_stat(b"/tmp/t257_up\0")) { failures |= 1 << 5; }
    if t257_stat(b"/tmp/t257_r\0").err() != Some(-2) { failures |= 1 << 6; }
    if !matches!(t257_lstat(b"/tmp/t257_r\0"), Ok(st) if st.st_mode & S_IFMT == 0o120000) { failures |= 1 << 7; }
    if t257_stat(b"/tmp/t257_a\0").err() != Some(-40) { failures |= 1 << 8; }
    let mut buf = [0u8; 16];
    let n = sc::sys_getxattr(b"/tmp/t257_l\0".as_ptr(), b"user.t257\0".as_ptr(), buf.as_mut_ptr(), buf.len());
    if n != 7 || &buf[..7] != b"destino" { failures |= 1 << 9; }
    let stat_l = t257_stat(b"/tmp/t257_l\0").map(|st| (st.st_mode, st.st_size));
    t257_cleanup();
    if failures != 0 {
        return Err(alloc::format!("fallos={:#x} (stat del enlace: {:?}, getxattr: {})", failures, stat_l, n));
    }
    Ok(String::from("relativo, absoluto en cadena, a ext2, a un directorio y con .. dan el destino; roto ENOENT, bucle ELOOP; lstat ve el enlace; getxattr lee el destino"))
}

// ── [T-258] TEST 5026: /api/uptime de httpd da el tiempo encendido ─────────
/// Primer campo de /proc/uptime en centesimas.
fn t258_proc_uptime() -> Option<u64> {
    t258_centesimas(read_text_file("/proc/uptime").split_whitespace().next()?)
}

/// «123.45» -> 12345 (con 0, 1 o 2 decimales).
fn t258_centesimas(t: &str) -> Option<u64> {
    let (e, d) = t.split_once('.').unwrap_or((t, ""));
    if d.len() > 2 { return None; }
    let integer: u64 = e.parse().ok()?;
    let mut dec: u64 = if d.is_empty() { 0 } else { d.parse().ok()? };
    if d.len() == 1 { dec *= 10; }
    Some(integer * 100 + dec)
}

/// Monotonico en centesimas.
fn t258_monotonico() -> u64 {
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    let _ = portix_rt::syscall::sys_clock_gettime(1, &mut ts); // CLOCK_MONOTONIC
    ts.tv_sec as u64 * 100 + ts.tv_nsec as u64 / 10_000_000
}

/// Una peticion: (/proc/uptime antes, uptime_seconds, /proc/uptime despues,
/// monotonico antes, monotonico despues), todo en centesimas.
fn t258_request(output: &str) -> Result<(u64, u64, u64, u64, u64), String> {
    let m0 = t258_monotonico();
    let p0 = t258_proc_uptime().ok_or("no se lee /proc/uptime")?;
    let rc = run_sh(&alloc::format!("/bin/httpd --get /api/uptime > {}", output));
    let p1 = t258_proc_uptime().ok_or("no se lee /proc/uptime")?;
    let m1 = t258_monotonico();
    let json = read_text_file(output);
    let _ = portix_rt::syscall::sys_unlink(alloc::format!("{}\0", output).as_ptr());
    if rc != 0 { return Err(alloc::format!("httpd --get /api/uptime salio con {}: {}", rc, json.trim())); }
    let value = json.split("\"uptime_seconds\":").nth(1)
        .and_then(|r| r.split(|c| c == ',' || c == '}').next())
        .and_then(t258_centesimas)
        .ok_or_else(|| alloc::format!("sin uptime_seconds en {}", json.trim()))?;
    Ok((p0, value, p1, m0, m1))
}

/// TEST 5026. Dos peticiones a /api/uptime con 2 s de espera entre ellas.
/// Cada valor cae entre las lecturas de /proc/uptime de antes y de despues
/// (bits 0 y 1); la diferencia entre los dos cae entre lo minimo y lo maximo
/// que midio el reloj monotonico, con una centesima de redondeo (bit 2).
pub(crate) fn t258_httpd_uptime() -> Result<String, String> {
    let a = t258_request("/tmp/t258_a.json")?;
    let wait_ts = portix_rt::syscall::Timespec { tv_sec: 2, tv_nsec: 0 };
    let _ = portix_rt::syscall::sys_nanosleep(&wait_ts, core::ptr::null_mut());
    let b = t258_request("/tmp/t258_b.json")?;
    let mut failures = 0u32;
    if a.1 + 1 < a.0 || a.1 > a.2 + 1 { failures |= 1 << 0; }
    if b.1 + 1 < b.0 || b.1 > b.2 + 1 { failures |= 1 << 1; }
    let difference = b.1 as i64 - a.1 as i64;
    let minimum = b.3 as i64 - a.4 as i64;
    let maximum = b.4 as i64 - a.3 as i64;
    if difference + 2 < minimum || difference > maximum + 2 { failures |= 1 << 2; }
    if failures != 0 {
        return Err(alloc::format!("fallos={:#x} (en centesimas: primera {} entre {} y {}, segunda {} entre {} y {}; diferencia {}, medida entre {} y {})",
            failures, a.1, a.0, a.2, b.1, b.0, b.2, difference, minimum, maximum));
    }
    Ok(alloc::format!("{}.{:02} s y {}.{:02} s, {} centesimas de diferencia con {}..{} medidas", a.1 / 100, a.1 % 100, b.1 / 100, b.1 % 100, difference, minimum, maximum))
}

// ── [T-249] TEST 5027: un cliente Wayland parado no frena el bucle del WM ──

fn t249_ms() -> i64 {
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    let _ = portix_rt::syscall::sys_clock_gettime(1, &mut ts);
    ts.tv_sec * 1000 + ts.tv_nsec / 1_000_000
}

/// Conexion a /tmp/wayland-0; el servidor recien lanzado tarda en escuchar.
fn t249_connect() -> Result<i32, String> {
    use portix_rt::syscall as sc;
    for _ in 0..500 {
        let s = sc::sys_socket(1, 1, 0);
        if s < 0 { return Err(alloc::format!("socket={}", s)); }
        let mut addr = [0u8; 110];
        addr[0] = 1;
        let path = b"/tmp/wayland-0";
        addr[2..2 + path.len()].copy_from_slice(path);
        if sc::sys_connect(s as i32, addr.as_ptr(), (2 + path.len() + 1) as u32) == 0 { return Ok(s as i32); }
        let _ = sc::sys_close(s as i32);
        t181_sleep_ms(10);
    }
    Err(String::from("portix-wl no escucha en /tmp/wayland-0 en 5 s"))
}

/// Ventana del cliente que despues se para: registro, wl_seat con wl_pointer,
/// ventana xdg y un frame no uniforme. Desde ese frame el bucle del WM le
/// manda el puntero en cada vuelta.
fn t249_window(fd: i32) -> Result<(), String> {
    use portix_rt::syscall as sc;
    use alloc::format;
    const W: usize = 64;
    const H: usize = 64;
    const STRIDE: usize = W * 4;
    const POOL: usize = W * H * 4;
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
    let (Some(comp), Some(shm), Some(wm), Some(seat)) =
        (find("wl_compositor"), find("wl_shm"), find("xdg_wm_base"), find("wl_seat")) else {
        return Err(format!("faltan globales ({} anunciados)", globals.len()));
    };
    let mut out = Vec::new();
    t181_bind(&mut out, comp.0, "wl_compositor", comp.1.min(4), 4);
    t181_bind(&mut out, shm.0, "wl_shm", 1, 5);
    t181_bind(&mut out, wm.0, "xdg_wm_base", wm.1.min(2), 6);
    t181_bind(&mut out, seat.0, "wl_seat", seat.1.min(5), 7);
    t181_msg(&mut out, 7, 0, &[8]);     // wl_seat.get_pointer -> 8
    t181_msg(&mut out, 4, 0, &[10]);    // create_surface -> 10
    t181_msg(&mut out, 6, 2, &[11, 10]); // get_xdg_surface -> 11
    t181_msg(&mut out, 11, 1, &[12]);   // get_toplevel -> 12
    t181_msg(&mut out, 10, 6, &[]);     // commit
    t181_msg(&mut out, 1, 0, &[13]);
    t181_send(fd, &out)?;
    let ev = t181_read_until(fd, 13)?;
    let Some(ix) = t5023_pos(&ev, 11, 0) else {
        return Err(format!("sin xdg_surface.configure ({} eventos)", ev.len()));
    };
    let serial = t181_u32(&ev[ix].2, 0);
    let mfd = sc::sys_memfd_create(b"t249\0".as_ptr(), 0) as i32;
    if mfd < 0 { return Err(format!("memfd_create={}", mfd)); }
    if sc::sys_ftruncate(mfd, POOL as i64) != 0 { let _ = sc::sys_close(mfd); return Err(String::from("ftruncate del memfd")); }
    let p = sc::sys_mmap_off(0, POOL, 3, 1, mfd, 0);
    if p < 0 { let _ = sc::sys_close(mfd); return Err(format!("mmap del memfd={}", p)); }
    // SAFETY: `p` es un mapeo MAP_SHARED de POOL bytes recien creado y solo
    // este cliente lo escribe mientras vive el slice.
    let px = unsafe { core::slice::from_raw_parts_mut(p as *mut u8, POOL) };
    for y in 0..H {
        for x in 0..W {
            let o = y * STRIDE + x * 4;
            px[o..o + 4].copy_from_slice(&[(x * 4) as u8, (y * 4) as u8, 0x40, 0xFF]);
        }
    }
    let _ = sc::sys_munmap(p as usize, POOL);
    let mut out = Vec::new();
    t181_msg(&mut out, 11, 4, &[serial]);            // ack_configure
    t181_msg(&mut out, 5, 0, &[14, POOL as u32]);   // create_pool(14, fd, size)
    let r = t5023_send_with_fd(fd, &out, mfd);
    let _ = sc::sys_close(mfd);
    r?;
    let mut out = Vec::new();
    t181_msg(&mut out, 14, 0, &[15, 0, W as u32, H as u32, STRIDE as u32, 1]);
    t181_msg(&mut out, 10, 1, &[15, 0, 0]);                 // attach
    t181_msg(&mut out, 10, 2, &[0, 0, W as u32, H as u32]); // damage
    t181_msg(&mut out, 10, 3, &[16]);                       // frame -> 16
    t181_msg(&mut out, 10, 6, &[]);                         // commit
    t181_send(fd, &out)?;
    t181_read_until(fd, 16)?;
    Ok(())
}

/// TEST 5027. `portix-wl --serve --simulate-wm` corre el bucle del WM
/// (WaylandServer) y mueve el puntero sobre cada ventana en cada vuelta. El
/// cliente A abre una ventana y se para con SIGSTOP: deja de leer y el
/// servidor sigue mandandole el puntero. Mientras, el cliente B hace viajes
/// wl_display.sync: ninguno puede tardar 500 ms. El servidor tiene que cortar
/// a A (cola de salida llena): este proceso guarda una copia del socket de A
/// y ve el POLLHUP sin leer. Tras el corte, B sigue 20 viajes mas, y A, con
/// SIGCONT, lee lo que quedaba y llega al fin de la conexion.
pub(crate) fn t249_stopped_client() -> Result<String, String> {
    use portix_rt::syscall as sc;
    use alloc::format;
    release_wayland_socket();
    let server = sc::sys_fork();
    if server == 0 {
        // [T-139] Pantalla y entrada antes del execve (ver grant_screen_self).
        super::wayland_and_drm_probes::grant_screen_self();
        let a0 = b"/bin/portix-wl\0";
        let a1 = b"--serve\0";
        let a2 = b"--simulate-wm\0";
        let argv: [*const u8; 4] = [a0.as_ptr(), a1.as_ptr(), a2.as_ptr(), core::ptr::null()];
        let r = sc::sys_execve(a0.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
        sc::sys_exit((100 - r) as i32);
    }
    if server < 0 { return Err(format!("fork del servidor={}", server)); }
    let server = server as i32;
    let mut fd_a = -1i32;
    let mut fd_b = -1i32;
    let mut pid_a = -1i32;
    let r = (|| -> Result<String, String> {
        fd_a = t249_connect()?;
        let child = sc::sys_fork();
        if child == 0 {
            if let Err(e) = t249_window(fd_a) {
                println!("[T249-A] {}", e);
                sc::sys_exit(2);
            }
            let _ = sc::sys_kill(sc::sys_getpid() as i32, 19); // SIGSTOP
            // Con SIGCONT: lo que quedaba en el socket y despues el fin.
            let mut nread = 0usize;
            for _ in 0..1000 {
                let mut p = sc::PollFd { fd: fd_a, events: sc::POLLIN, revents: 0 };
                let _ = sc::sys_poll(&mut p, 1, 10);
                let mut tmp = [0u8; 4096];
                let n = sc::sys_read(fd_a, tmp.as_mut_ptr(), tmp.len());
                if n == 0 { println!("[T249-A] fin de la conexion tras {} bytes", nread); sc::sys_exit(0); }
                if n > 0 { nread += n as usize; continue; }
                if n != -11 && n != -4 { println!("[T249-A] read={} tras {} bytes", n, nread); sc::sys_exit(0); }
            }
            println!("[T249-A] la conexion sigue abierta tras 10 s ({} bytes)", nread);
            sc::sys_exit(3);
        }
        if child < 0 { return Err(format!("fork del cliente A={}", child)); }
        pid_a = child as i32;
        let mut st = 0i32;
        let wp = sc::sys_waitpid(pid_a, &mut st, 2); // WUNTRACED
        if wp != pid_a as i64 || st & 0xff != 0x7f || (st >> 8) & 0xff != 19 {
            pid_a = -1;
            return Err(format!("el cliente A no llego a pararse (waitpid={}, estado={:#x})", wp, st));
        }
        fd_b = t249_connect()?;
        let start = t249_ms();
        let mut id = 2u32;
        let mut trips = 0u32;
        let mut after_cut = 0u32;
        let mut worst = 0i64;
        let mut cut: Option<i64> = None;
        while after_cut < 20 {
            let t0 = t249_ms();
            if t0 - start > 20_000 { break; }
            let mut out = Vec::new();
            t181_msg(&mut out, 1, 0, &[id]); // wl_display.sync
            t181_send(fd_b, &out)?;
            t181_read_until(fd_b, id).map_err(|e| format!("cliente B, viaje {}: {}", trips + 1, e))?;
            let lat = t249_ms() - t0;
            if lat > worst { worst = lat; }
            trips += 1;
            id += 1;
            if cut.is_some() { after_cut += 1; continue; }
            let mut p = sc::PollFd { fd: fd_a, events: 0, revents: 0 };
            let _ = sc::sys_poll(&mut p, 1, 0);
            if p.revents & (sc::POLLHUP | sc::POLLERR) != 0 { cut = Some(t249_ms() - start); }
        }
        let _ = sc::sys_kill(pid_a, 18); // SIGCONT
        let mut exited = false;
        for _ in 0..1200 {
            if sc::sys_waitpid(pid_a, &mut st, 1) == pid_a as i64 { exited = true; break; }
            t181_sleep_ms(10);
        }
        if !exited {
            let _ = sc::sys_kill(pid_a, 9);
            let _ = sc::sys_waitpid(pid_a, &mut st, 0);
        }
        pid_a = -1;
        let mut failures = 0u32;
        if cut.is_none() { failures |= 1; }
        if worst >= 500 { failures |= 2; }
        if after_cut < 20 { failures |= 4; }
        if !exited || st & 0x7f != 0 || (st >> 8) & 0xff != 0 { failures |= 8; }
        let detail = format!("{} viajes de B, el peor {} ms; A cortado {}; {} viajes tras el corte; A sale con estado {:#x}",
            trips, worst, match cut { Some(ms) => format!("a los {} ms", ms), None => String::from("nunca") }, after_cut, st);
        if failures != 0 { return Err(format!("fallos={:#x} ({})", failures, detail)); }
        Ok(detail)
    })();
    if pid_a > 0 {
        let _ = sc::sys_kill(pid_a, 9);
        let mut st = 0i32;
        let _ = sc::sys_waitpid(pid_a, &mut st, 0);
    }
    if fd_a >= 0 { let _ = sc::sys_close(fd_a); }
    if fd_b >= 0 { let _ = sc::sys_close(fd_b); }
    let mut st = 0i32;
    let mut exited = false;
    for _ in 0..500 {
        if sc::sys_waitpid(server, &mut st, 1) == server as i64 { exited = true; break; }
        t181_sleep_ms(10);
    }
    if !exited {
        let _ = sc::sys_kill(server, 9);
        let _ = sc::sys_waitpid(server, &mut st, 0);
    }
    let detail = r?;
    if !exited || st & 0x7f != 0 || (st >> 8) & 0xff != 0 {
        return Err(alloc::format!("portix-wl --simulate-wm no termino con 0 (salio={}, estado={:#x}; {})", exited, st, detail));
    }
    Ok(detail)
}

// ── [T-111 L2] pty: tamaño de ventana por pty y salida con OPOST|ONLCR ──────────

/// Abre un pty: (maestro, esclavo, ruta del esclavo sin el NUL).
fn t111_open_pty() -> Result<(i32, i32, alloc::vec::Vec<u8>), String> {
    use portix_rt::syscall as sc;
    let m = sc::sys_posix_openpt(2) as i32;
    if m < 0 { return Err(alloc::format!("posix_openpt rc={}", m)); }
    let mut zero: i32 = 0;
    let _ = sc::sys_ioctl(m, 0x40045431, &mut zero as *mut i32 as usize); // TIOCSPTLCK
    let mut path = [0u8; 32];
    let r = sc::sys_ptsname_r(m, path.as_mut_ptr(), path.len());
    if r != 0 { let _ = sc::sys_close(m); return Err(alloc::format!("ptsname_r rc={}", r)); }
    let n = path.iter().position(|&b| b == 0).unwrap_or(path.len() - 1);
    let s = sc::sys_open(path.as_ptr(), 2) as i32;
    if s < 0 { let _ = sc::sys_close(m); return Err(alloc::format!("open esclavo rc={}", s)); }
    Ok((m, s, path[..n].to_vec()))
}

fn t111_read_size(fd: i32) -> Result<(u16, u16, u16, u16), String> {
    let mut ws = portix_rt::syscall::WinSize::default();
    let r = portix_rt::syscall::sys_ioctl(fd, portix_rt::syscall::TIOCGWINSZ, &mut ws as *mut _ as usize);
    if r != 0 { return Err(alloc::format!("TIOCGWINSZ(fd {}) rc={}", fd, r)); }
    Ok((ws.ws_row, ws.ws_col, ws.ws_xpixel, ws.ws_ypixel))
}

fn t111_set_size(fd: i32, rows: u16, cols: u16, xp: u16, yp: u16) -> Result<(), String> {
    let ws = portix_rt::syscall::WinSize { ws_row: rows, ws_col: cols, ws_xpixel: xp, ws_ypixel: yp };
    let r = portix_rt::syscall::sys_ioctl(fd, portix_rt::syscall::TIOCSWINSZ, &ws as *const _ as usize);
    if r != 0 { return Err(alloc::format!("TIOCSWINSZ(fd {}) rc={}", fd, r)); }
    Ok(())
}

/// Lee del maestro lo que haya (no bloquea) durante `ms` como mucho.
fn t111_read_master(m: i32, expected: usize, ms: i64) -> alloc::vec::Vec<u8> {
    let mut acc = alloc::vec::Vec::new();
    let mut buf = [0u8; 128];
    let mut t = 0;
    while t <= ms {
        let n = portix_rt::syscall::sys_read(m, buf.as_mut_ptr(), buf.len());
        if n > 0 { acc.extend_from_slice(&buf[..n as usize]); if acc.len() >= expected { break; } continue; }
        t181_sleep_ms(10);
        t += 10;
    }
    acc
}

pub(crate) fn t111_size_via_pty() -> Result<String, String> {
    use portix_rt::syscall as sc;
    use alloc::format;
    let (m, s, path) = t111_open_pty()?;
    let (m2, s2, _) = match t111_open_pty() { Ok(p) => p, Err(e) => { let _ = sc::sys_close(s); let _ = sc::sys_close(m); return Err(e); } };
    let close = |a: &[i32]| for &fd in a { let _ = sc::sys_close(fd); };
    let r = (|| -> Result<String, String> {
        let other_before = t111_read_size(s2)?;
        t111_set_size(m, 37, 101, 808, 444)?;
        let (f, c, xp, yp) = t111_read_size(s)?;
        if (f, c, xp, yp) != (37, 101, 808, 444) {
            return Err(format!("el esclavo lee {}x{} ({}x{} px) tras TIOCSWINSZ 37x101 (808x444 px) en el maestro", f, c, xp, yp));
        }
        let on_master = t111_read_size(m)?;
        if (on_master.0, on_master.1) != (37, 101) {
            return Err(format!("el maestro lee {}x{}", on_master.0, on_master.1));
        }
        let other = t111_read_size(s2)?;
        if other != other_before {
            return Err(format!("el otro pty cambio de {}x{} a {}x{}", other_before.0, other_before.1, other.0, other.1));
        }
        // SIGWINCH: un hijo líder de sesión con este pty como terminal de control.
        let mut path_nt = path.clone();
        path_nt.push(0);
        let child = sc::sys_fork();
        if child == 0 {
            let _ = sc::sys_setsid();
            let fd = sc::sys_open(path_nt.as_ptr(), 2) as i32;
            if fd < 0 { sc::sys_exit(10); }
            if sc::sys_ioctl(fd, 0x540E, 0) != 0 { sc::sys_exit(11); } // TIOCSCTTY
            // portix-rt: bit = número de señal (como TEST 160 con 1 << 15), no el n-1 de Linux.
            let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_BLOCK, Some(1u64 << 28), None); // SIGWINCH
            let ready = b"L";
            let _ = sc::sys_write(fd, ready.as_ptr(), 1);
            for _ in 0..300 {
                if let Ok(p) = portix_rt::sigpending() { if p & (1u64 << 28) != 0 { sc::sys_exit(0); } }
                t181_sleep_ms(10);
            }
            sc::sys_exit(3);
        }
        if child < 0 { return Err(format!("fork rc={}", child)); }
        let seen = t111_read_master(m, 1, 3000);
        let mut st = 0i32;
        if seen != b"L" {
            let _ = sc::sys_kill(child as i32, 9);
            let _ = sc::sys_waitpid(child as i32, &mut st, 0);
            return Err(format!("el hijo no se preparo (leido {:?})", seen));
        }
        t111_set_size(m, 40, 90, 720, 480)?;
        let _ = sc::sys_waitpid(child as i32, &mut st, 0);
        let rc = (st >> 8) & 0xff;
        if st & 0x7f != 0 || rc != 0 {
            return Err(format!("el grupo en primer plano no recibio SIGWINCH al cambiar a 40x90 (hijo rc={}, estado={:#x})", rc, st));
        }
        Ok(format!("37x101 (808x444 px) puesto en el maestro y leido en el esclavo; el otro pty sigue en {}x{}; SIGWINCH al grupo en primer plano al pasar a 40x90",
                   other_before.0, other_before.1))
    })();
    close(&[s2, m2, s, m]);
    r
}

pub(crate) fn t111_onlcr() -> Result<String, String> {
    use portix_rt::syscall as sc;
    use alloc::format;
    let (m, s, _) = t111_open_pty()?;
    let r = (|| -> Result<String, String> {
        let mut t = [0u8; 36];
        if sc::sys_ioctl(s, sc::TCGETS, t.as_mut_ptr() as usize) != 0 { return Err(format!("TCGETS")); }
        let put = |t: &mut [u8; 36], off: usize, v: u32| t[off..off + 4].copy_from_slice(&v.to_le_bytes());
        // 1. OPOST|ONLCR: "\n" sale como "\r\n".
        put(&mut t, 4, 0x1 | 0x4);
        put(&mut t, 12, 0);
        if sc::sys_ioctl(s, sc::TCSETS, t.as_ptr() as usize) != 0 { return Err(format!("TCSETS")); }
        let text = b"uno\ndos\n";
        let w = sc::sys_write(s, text.as_ptr(), text.len());
        let seen = t111_read_master(m, 10, 500);
        if w != text.len() as i64 || seen != b"uno\r\ndos\r\n" {
            return Err(format!("con OPOST|ONLCR el terminal recibe {:?} (write rc={})", alloc::string::String::from_utf8_lossy(&seen), w));
        }
        // 2. Sin OPOST (como cfmakeraw, lo que hace nano): pasa tal cual.
        put(&mut t, 4, 0);
        if sc::sys_ioctl(s, sc::TCSETS, t.as_ptr() as usize) != 0 { return Err(format!("TCSETS crudo")); }
        let raw = b"a\nb";
        let _ = sc::sys_write(s, raw.as_ptr(), raw.len());
        let seen = t111_read_master(m, 3, 500);
        if seen != b"a\nb" {
            return Err(format!("sin OPOST el terminal recibe {:?}", alloc::string::String::from_utf8_lossy(&seen)));
        }
        // 3. Eco del modo canónico con ICRNL: se teclea "y\r"; el programa lee
        //    "y\n" y el terminal ve el eco "y\r\n".
        put(&mut t, 0, 0o400);              // ICRNL
        put(&mut t, 4, 0x1 | 0x4);           // OPOST|ONLCR
        put(&mut t, 12, 0o2 | 0o10);         // ICANON|ECHO
        if sc::sys_ioctl(s, sc::TCSETS, t.as_ptr() as usize) != 0 { return Err(format!("TCSETS canonico")); }
        let keystrokes = b"y\r";
        let _ = sc::sys_write(m, keystrokes.as_ptr(), keystrokes.len());
        let eco = t111_read_master(m, 3, 500);
        let mut got = [0u8; 8];
        let n = sc::sys_read(s, got.as_mut_ptr(), got.len());
        if eco != b"y\r\n" || n != 2 || &got[..2] != b"y\n" {
            return Err(format!("eco {:?}, el programa lee {:?}",
                               alloc::string::String::from_utf8_lossy(&eco),
                               alloc::string::String::from_utf8_lossy(&got[..n.max(0) as usize])));
        }
        Ok(format!("\"uno\\ndos\\n\" llega como \"uno\\r\\ndos\\r\\n\"; sin OPOST \"a\\nb\" pasa igual; el eco de \"y\\r\" es \"y\\r\\n\" y el programa lee \"y\\n\""))
    })();
    let _ = sc::sys_close(s);
    let _ = sc::sys_close(m);
    r
}

// ── [T-111 L3] /dev/recovery ────────────────────────────────────────────

pub(crate) const T111_RECOVERY: &[u8] = b"/dev/recovery\0";

/// Escribe `orden` en `fd` y lee la salida hasta que no queda nada.
fn t111_command(fd: i32, order: &str) -> Result<String, String> {
    use portix_rt::syscall as sc;
    let w = sc::sys_write(fd, order.as_ptr(), order.len());
    if w != order.len() as i64 { return Err(alloc::format!("write('{}') rc={}", order, w)); }
    Ok(t111_drain(fd))
}

fn t111_drain(fd: i32) -> String {
    let mut acc = alloc::vec::Vec::new();
    let mut buf = [0u8; 1024];
    loop {
        let n = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), buf.len());
        if n <= 0 { break; }
        acc.extend_from_slice(&buf[..n as usize]);
    }
    String::from_utf8_lossy(&acc).into_owned()
}

pub(crate) fn t111_recovery_commands() -> Result<String, String> {
    use portix_rt::syscall as sc;
    use alloc::format;
    let fd = sc::sys_open(T111_RECOVERY.as_ptr(), 2) as i32;
    if fd < 0 { return Err(format!("open /dev/recovery como root rc={}", fd)); }
    let r = (|| -> Result<String, String> {
        let p = t111_command(fd, "persistence")?;
        if !p.contains("Discos:") || !(p.contains("persisten") || p.contains("ersistencia")) {
            return Err(format!("persistence devolvio {:?}", &p[..p.len().min(200)]));
        }
        let lines_p = p.lines().count();
        let mut b = [0u8; 16];
        let another = sc::sys_read(fd, b.as_mut_ptr(), b.len());
        if another != 0 { return Err(format!("leer otra vez tras vaciarla dio {} (esperado 0, sin bloquear)", another)); }
        let d = t111_command(fd, "dmesg 3")?;
        if d.lines().count() == 0 { return Err(String::from("dmesg 3 no devolvio lineas")); }
        let a = t111_command(fd, "help")?;
        if !a.contains("install") || !a.contains("debug") { return Err(format!("help devolvio {:?}", a)); }
        let x = t111_command(fd, "nadadeesto")?;
        if !x.starts_with("Orden desconocida: nadadeesto") { return Err(format!("una orden desconocida devolvio {:?}", x)); }
        // install con confirm en un disco que no existe: se niega sin tocar nada.
        let i = t111_command(fd, "install 99 confirm")?;
        if !i.contains("install: no existe el dispositivo 99") {
            return Err(format!("install 99 confirm devolvio {:?}", i));
        }
        // La salida es del sistema: la lee otra apertura (echo > ...; cat ...).
        let w = sc::sys_write(fd, "help".as_ptr(), 4);
        if w != 4 { return Err(format!("write help rc={}", w)); }
        let fd2 = sc::sys_open(T111_RECOVERY.as_ptr(), 0) as i32;
        if fd2 < 0 { return Err(format!("segunda apertura rc={}", fd2)); }
        let via_other = t111_drain(fd2);
        let _ = sc::sys_close(fd2);
        if via_other != a { return Err(format!("otra apertura leyo {:?}", via_other)); }
        Ok(format!("persistence ({} lineas, con Discos:), dmesg 3 ({} lineas), help, orden desconocida e \"install 99 confirm\" -> \"no existe el dispositivo 99\"; leer vacio da 0 sin bloquear; otra apertura lee la salida",
                   lines_p, d.lines().count()))
    })();
    let _ = sc::sys_close(fd);
    r
}

pub(crate) fn t111_recovery_root_only() -> Result<String, String> {
    use portix_rt::syscall as sc;
    use alloc::format;
    let mut st = portix_rt::fs::Stat::default();
    let r = sc::sys_stat(T111_RECOVERY.as_ptr(), &mut st as *mut _ as *mut u8);
    if r != 0 { return Err(format!("stat rc={}", r)); }
    if st.st_mode != 0o020600 || st.st_uid != 0 {
        return Err(format!("stat da modo {:o} uid {} (esperado 20600 de root)", st.st_mode, st.st_uid));
    }
    let child = sc::sys_fork();
    if child == 0 {
        let fd = sc::sys_open(T111_RECOVERY.as_ptr(), 2) as i32;
        if fd < 0 { sc::sys_exit(10); }
        let mut fst = portix_rt::fs::Stat::default();
        if sc::sys_fstat(fd, &mut fst as *mut _ as *mut u8) != 0 || fst.st_mode != 0o020600 { sc::sys_exit(11); }
        if sc::sys_setresuid(1001, 1001, 1001) != 0 { sc::sys_exit(12); }
        if sc::sys_open(T111_RECOVERY.as_ptr(), 2) != -13 { sc::sys_exit(13); }
        if sc::sys_write(fd, "help".as_ptr(), 4) != -1 { sc::sys_exit(14); }
        let mut b = [0u8; 8];
        if sc::sys_read(fd, b.as_mut_ptr(), b.len()) != -1 { sc::sys_exit(15); }
        sc::sys_exit(0);
    }
    if child < 0 { return Err(format!("fork rc={}", child)); }
    let mut est = 0i32;
    let _ = sc::sys_waitpid(child as i32, &mut est, 0);
    let rc = (est >> 8) & 0xff;
    let step = match rc {
        0 => return Ok(String::from("stat y fstat crw------- de root; como uid 1001 open da EACCES y el descriptor heredado de root da EPERM al escribir y al leer")),
        10 => "root no lo abre",
        11 => "fstat no da crw-------",
        12 => "setresuid(1001) fallo",
        13 => "uid 1001 lo abre (o no da EACCES)",
        14 => "uid 1001 escribe una orden por el descriptor heredado",
        15 => "uid 1001 lee por el descriptor heredado",
        _ => "el hijo murio",
    };
    Err(format!("{} (rc={}, estado={:#x})", step, rc, est))
}
