//! Sondas de AF_UNIX (T-223), puertos (T-188), access (T-187), permisos de ficheros (T-189) y el cliente Wayland de T-181.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

/// TEST 5014, como root.
pub(crate) fn t223_raiz() -> Result<alloc::string::String, alloc::string::String> {
    use portix_rt::syscall as sc;
    let limpiar = || {
        for r in [&b"/tmp/t223_ocupado\0"[..], b"/tmp/t223_s\0", b"/tmp/t223_r/rel.sock\0", b"/tmp/t223_m1\0", b"/tmp/t223_m2\0", b"/tmp/t223_b\0"] {
            let _ = sc::sys_unlink(r.as_ptr());
        }
        let _ = sc::sys_rmdir(b"/tmp/t223_r\0".as_ptr());
    };
    limpiar();
    // (1) Un fichero ya ocupa la ruta: EADDRINUSE, y el fichero no se toca.
    let fd = sc::sys_open(b"/tmp/t223_ocupado\0".as_ptr(), 0x42);
    t223_cerrar(fd as i32);
    let (r_fichero, s) = t223_bind(b"/tmp/t223_ocupado");
    t223_cerrar(s);
    let fichero_sigue = t223_stat(b"/tmp/t223_ocupado\0").map(|(m, _)| m & 0o170000 == 0o100000).unwrap_or(false);
    // (2) El nodo de un socket cerrado se queda: otro bind da EADDRINUSE; tras unlink, vale.
    let (r_a, s) = t223_bind(b"/tmp/t223_s");
    t223_cerrar(s);
    let (r_b, s) = t223_bind(b"/tmp/t223_s");
    t223_cerrar(s);
    let _ = sc::sys_unlink(b"/tmp/t223_s\0".as_ptr());
    let (r_c, s) = t223_bind(b"/tmp/t223_s");
    t223_cerrar(s);
    let _ = sc::sys_unlink(b"/tmp/t223_s\0".as_ptr());
    // (3) Ruta relativa al directorio actual: el nodo queda en él y connect lo
    // encuentra por la ruta absoluta y por la relativa.
    let mut cwd = [0u8; 128];
    let n_cwd = sc::sys_getcwd(cwd.as_mut_ptr(), cwd.len());
    let _ = sc::sys_mkdir(b"/tmp/t223_r\0".as_ptr(), 0o755);
    let r_cd = sc::sys_chdir(b"/tmp/t223_r\0".as_ptr());
    let (r_rel, srv) = t223_bind(b"rel.sock");
    let r_listen = sc::sys_listen(srv, 4);
    let nodo_rel = t223_es_socket(b"/tmp/t223_r/rel.sock\0");
    let mut conecta = [0i64; 2];
    for (k, ruta) in [&b"/tmp/t223_r/rel.sock"[..], b"rel.sock"].iter().enumerate() {
        let c = sc::sys_socket(1, 1, 0) as i32;
        let (sa, l) = t223_sa(ruta);
        conecta[k] = sc::sys_connect(c, sa.as_ptr(), l) as i64;
        if conecta[k] == 0 {
            let a = sc::sys_accept(srv, core::ptr::null_mut(), core::ptr::null_mut());
            if a < 0 { conecta[k] = 1000 + a as i64; } else { t223_cerrar(a as i32); }
        }
        t223_cerrar(c);
    }
    t223_cerrar(srv);
    if n_cwd > 0 {
        let fin = cwd.iter().position(|&b| b == 0).unwrap_or(0);
        if fin > 0 && fin < cwd.len() { let _ = sc::sys_chdir(cwd.as_ptr()); } else { let _ = sc::sys_chdir(b"/\0".as_ptr()); }
    } else { let _ = sc::sys_chdir(b"/\0".as_ptr()); }
    // (4) El modo del nodo es 0777 & ~umask.
    let antes = sc::sys_umask(0o022);
    let (r_m1, s) = t223_bind(b"/tmp/t223_m1");
    t223_cerrar(s);
    let _ = sc::sys_umask(0o077);
    let (r_m2, s) = t223_bind(b"/tmp/t223_m2");
    t223_cerrar(s);
    let _ = sc::sys_umask(antes as u32);
    let m1 = t223_stat(b"/tmp/t223_m1\0").map(|(m, _)| m & 0o170777).unwrap_or(0);
    let m2 = t223_stat(b"/tmp/t223_m2\0").map(|(m, _)| m & 0o170777).unwrap_or(0);
    // (5) Si el nodo no se crea, bind falla y el socket sigue sin ligar: sin el
    // directorio, ENOENT; en la FAT de /boot (solo lectura), EROFS; después el
    // mismo socket se liga a otra ruta, y connect a la primera da ENOENT.
    let s = sc::sys_socket(1, 1, 0) as i32;
    let (sa, l) = t223_sa(b"/tmp/t223_no/x");
    let r_sin_dir = sc::sys_bind(s, sa.as_ptr(), l);
    // [T-245] En la ISO /boot es un directorio de la raíz en RAM y bind sí crea el nodo:
    // se hace con otro socket para que `s` siga sin ligar, como en el disco.
    let from_iso = booted_from_iso();
    let (sa, l) = t223_sa(b"/boot/t223.sock");
    let r_boot = if from_iso {
        let s_boot = sc::sys_socket(1, 1, 0) as i32;
        let r = sc::sys_bind(s_boot, sa.as_ptr(), l);
        t223_cerrar(s_boot);
        r
    } else {
        sc::sys_bind(s, sa.as_ptr(), l)
    };
    let (sa, l) = t223_sa(b"/tmp/t223_b");
    let r_despues = sc::sys_bind(s, sa.as_ptr(), l);
    let _ = sc::sys_listen(s, 1);
    let c = sc::sys_socket(1, 1, 0) as i32;
    let (sa, l) = t223_sa(b"/tmp/t223_no/x");
    let r_con_fallido = sc::sys_connect(c, sa.as_ptr(), l);
    t223_cerrar(c);
    t223_cerrar(s);
    let boot_sin_nodo = t223_stat(b"/boot/t223.sock\0").is_none();
    let boot_ok = if from_iso {
        let created = r_boot == 0 && !boot_sin_nodo && iso_boot_dir_is_plain();
        let _ = sc::sys_unlink(b"/boot/t223.sock\0".as_ptr());
        created
    } else {
        r_boot == -30 && boot_sin_nodo
    };
    limpiar();
    let ok = r_fichero == -98 && fichero_sigue && r_a == 0 && r_b == -98 && r_c == 0
        && r_cd == 0 && r_rel == 0 && r_listen == 0 && nodo_rel && conecta == [0, 0]
        && r_m1 == 0 && r_m2 == 0 && m1 == 0o140755 && m2 == 0o140700
        && r_sin_dir == -2 && boot_ok && r_despues == 0 && r_con_fallido == -2;
    let detalle = alloc::format!("fichero ocupado {} (sigue fichero {}), socket cerrado {} y {} y tras unlink {}, relativa cd={} bind={} listen={} nodo={} connect abs/rel={:?}, umask 022 {:#o} ({}) y 077 {:#o} ({}), sin directorio {}, /boot {} (sin nodo {}, iso {}), despues {}, connect a la fallida {}",
        r_fichero, fichero_sigue, r_a, r_b, r_c, r_cd, r_rel, r_listen, nodo_rel, conecta, m1, r_m1, m2, r_m2, r_sin_dir, r_boot, boot_sin_nodo, from_iso, r_despues, r_con_fallido);
    if ok { Ok(detalle) } else { Err(detalle) }
}

/// Lo que la TEST 5015 encuentra hecho por root: un directorio suyo 0755 con
/// un fichero suyo dentro.
pub(crate) fn t223_preparar_1001() {
    use portix_rt::syscall as sc;
    t223_limpiar_1001();
    let _ = sc::sys_mkdir(b"/tmp/t223_d\0".as_ptr(), 0o755);
    let _ = sc::sys_chmod(b"/tmp/t223_d\0".as_ptr(), 0o755);
    let fd = sc::sys_open(b"/tmp/t223_d/f\0".as_ptr(), 0x42);
    t223_cerrar(fd as i32);
    let _ = sc::sys_chmod(b"/tmp/t223_d/f\0".as_ptr(), 0o644);
}

pub(crate) fn t223_limpiar_1001() {
    use portix_rt::syscall as sc;
    for r in [&b"/tmp/t223_d/s\0"[..], b"/tmp/t223_u\0", b"/tmp/t223_urel\0", b"/tmp/t223_d/f\0"] {
        let _ = sc::sys_unlink(r.as_ptr());
    }
    let _ = sc::sys_rmdir(b"/tmp/t223_d\0".as_ptr());
}

/// TEST 5015, como uid 1001. Bits: 0 EACCES o nodo en el directorio de root,
/// 1 nodo de /tmp sin el dueño o el modo, 2 sin EADDRINUSE sobre el fichero de
/// root en el directorio sin escritura (Linux mira que la ruta exista antes
/// que el permiso de crear), 3 ruta relativa.
pub(crate) fn t223_sonda_1001() -> u32 {
    use portix_rt::syscall as sc;
    let _ = sc::sys_umask(0o022);
    let mut f = 0u32;
    let (r, s) = t223_bind(b"/tmp/t223_d/s");
    t223_cerrar(s);
    if r != -13 || t223_stat(b"/tmp/t223_d/s\0").is_some() { f |= 1; }
    let (r, s) = t223_bind(b"/tmp/t223_u");
    t223_cerrar(s);
    if r != 0 || t223_stat(b"/tmp/t223_u\0") != Some((0o140755, 1001)) { f |= 2; }
    let (r, s) = t223_bind(b"/tmp/t223_d/f");
    t223_cerrar(s);
    if r != -98 { f |= 4; }
    let _ = sc::sys_chdir(b"/tmp\0".as_ptr());
    let (r, s) = t223_bind(b"t223_urel");
    t223_cerrar(s);
    if r != 0 || !t223_es_socket(b"/tmp/t223_urel\0") { f |= 8; }
    println!("[T5015-SONDA] uid 1001: bits {:#x}", f);
    f
}

/// Socket AF_INET del tipo dado, con SO_REUSEADDR si `reusar`.
fn t188_socket(tipo: i32, reusar: bool) -> i32 {
    use portix_rt::syscall as sc;
    let s = sc::sys_socket(2, tipo, 0) as i32;
    if s >= 0 && reusar {
        let uno = 1i32.to_ne_bytes();
        let _ = sc::sys_setsockopt(s, 1, 2, uno.as_ptr(), 4); // SOL_SOCKET, SO_REUSEADDR
    }
    s
}

fn t188_bind(s: i32, puerto: u16) -> i64 {
    let sa = t163_sockaddr(2, puerto);
    portix_rt::syscall::sys_bind(s, sa.as_ptr(), 16)
}

fn t188_reuse(s: i32) -> i32 {
    let mut v = [0xFFu8; 4];
    let mut l = 4u32;
    let r = portix_rt::syscall::sys_getsockopt(s, 1, 2, v.as_mut_ptr(), &mut l);
    if r != 0 { return -1000 + r as i32; }
    i32::from_ne_bytes(v)
}

/// TEST 5016: el segundo bind a un puerto ocupado da EADDRINUSE (TCP y UDP) y
/// vuelve a valer al cerrar el primero; con SO_REUSEADDR en los dos, UDP
/// comparte y TCP también salvo que el primero escuche; getsockopt devuelve lo
/// puesto.
pub(crate) fn t188_puertos() -> Result<alloc::string::String, alloc::string::String> {
    use portix_rt::syscall as sc;
    let mut r = [0i64; 12];
    // TCP y UDP sin SO_REUSEADDR.
    for (k, (tipo, puerto)) in [(1i32, 8095u16), (2, 8096)].iter().enumerate() {
        let a = t188_socket(*tipo, false);
        let b = t188_socket(*tipo, false);
        r[k * 3] = t188_bind(a, *puerto);
        r[k * 3 + 1] = t188_bind(b, *puerto);
        t223_cerrar(a);
        r[k * 3 + 2] = t188_bind(b, *puerto);
        t223_cerrar(b);
    }
    // UDP con SO_REUSEADDR en los dos: comparten.
    let a = t188_socket(2, true);
    let b = t188_socket(2, true);
    r[6] = t188_bind(a, 8097);
    r[7] = t188_bind(b, 8097);
    t223_cerrar(a); t223_cerrar(b);
    // TCP con SO_REUSEADDR en los dos: el primero escucha, el segundo no puede.
    let a = t188_socket(1, true);
    r[8] = t188_bind(a, 8098);
    let _ = sc::sys_listen(a, 1);
    let b = t188_socket(1, true);
    r[9] = t188_bind(b, 8098);
    t223_cerrar(b); t223_cerrar(a);
    // TCP con SO_REUSEADDR en los dos y ninguno escuchando: comparten.
    let a = t188_socket(1, true);
    let b = t188_socket(1, true);
    r[10] = t188_bind(a, 8099);
    r[11] = t188_bind(b, 8099);
    t223_cerrar(a); t223_cerrar(b);
    // getsockopt de SO_REUSEADDR.
    let x = t188_socket(1, false);
    let antes = t188_reuse(x);
    let uno = 1i32.to_ne_bytes();
    let _ = sc::sys_setsockopt(x, 1, 2, uno.as_ptr(), 4);
    let despues = t188_reuse(x);
    t223_cerrar(x);
    let esperado = [0i64, -98, 0, 0, -98, 0, 0, 0, 0, -98, 0, 0];
    let detalle = alloc::format!("TCP {} {} y tras cerrar {}, UDP {} {} y tras cerrar {}, UDP con SO_REUSEADDR {} {}, TCP con SO_REUSEADDR y el primero escuchando {} {}, sin escuchar {} {}, getsockopt SO_REUSEADDR {} y {}",
        r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8], r[9], r[10], r[11], antes, despues);
    if r == esperado && antes == 0 && despues == 1 { Ok(detalle) } else { Err(detalle) }
}

// ── T-180: el errno de chdir y de la ruta vacía (TEST 5017) ────────────────

/// TEST 5017. Linux: chdir a una ruta que no existe da ENOENT (también si falta
/// un directorio del camino); a un fichero, o a través de uno, ENOTDIR; la ruta
/// vacía da ENOENT en todas las llamadas que buscan una ruta. Un chdir que
/// falla no cambia el directorio actual.
pub(crate) fn t180_errno() -> Result<alloc::string::String, alloc::string::String> {
    use portix_rt::syscall as sc;
    let _ = sc::sys_unlink(b"/tmp/t180_f\0".as_ptr());
    let fd = sc::sys_open(b"/tmp/t180_f\0".as_ptr(), 0x42); // O_CREAT | O_RDWR
    if fd < 0 { return Err(alloc::format!("no se pudo crear /tmp/t180_f: {}", fd)); }
    let _ = sc::sys_close(fd as i32);
    let mut antes = [0u8; 128];
    let n_antes = sc::sys_getcwd(antes.as_mut_ptr(), antes.len());
    let mut st = [0u8; 144];
    let mut fst = portix_rt::fs::Stat::default();
    let mut lst = portix_rt::fs::Stat::default();
    let casos: [(&str, i64, i64); 19] = [
        ("chdir(/tmp/t180_nx)", sc::sys_chdir(b"/tmp/t180_nx\0".as_ptr()), -2),
        ("chdir(/tmp/t180_nx/sub)", sc::sys_chdir(b"/tmp/t180_nx/sub\0".as_ptr()), -2),
        ("chdir(/tmp/t180_f)", sc::sys_chdir(b"/tmp/t180_f\0".as_ptr()), -20),
        ("chdir(/tmp/t180_f/sub)", sc::sys_chdir(b"/tmp/t180_f/sub\0".as_ptr()), -20),
        ("chdir('')", sc::sys_chdir(b"\0".as_ptr()), -2),
        ("stat('')", sc::sys_stat(b"\0".as_ptr(), st.as_mut_ptr()), -2),
        ("lstat('')", sc::sys_lstat(b"\0".as_ptr(), &mut lst), -2),
        ("open('')", sc::sys_open(b"\0".as_ptr(), 0), -2),
        ("openat(AT_FDCWD, '')", sc::sys_openat(-100, b"\0".as_ptr(), 0), -2),
        ("fstatat(AT_FDCWD, '', 0)", sc::sys_fstatat(-100, b"\0".as_ptr(), &mut fst, 0) as i64, -2),
        ("access('')", sc::sys_access(b"\0".as_ptr(), 0), -2),
        ("unlink('')", sc::sys_unlink(b"\0".as_ptr()), -2),
        ("rmdir('')", sc::sys_rmdir(b"\0".as_ptr()), -2),
        ("mkdir('')", sc::sys_mkdir(b"\0".as_ptr(), 0o755), -2),
        ("rename('', /tmp/t180_r)", sc::sys_rename(b"\0".as_ptr(), b"/tmp/t180_r\0".as_ptr()), -2),
        ("rename(/tmp/t180_f, '')", sc::sys_rename(b"/tmp/t180_f\0".as_ptr(), b"\0".as_ptr()), -2),
        ("truncate('')", sc::sys_truncate(b"\0".as_ptr(), 0), -2),
        ("chmod('')", sc::sys_chmod(b"\0".as_ptr(), 0o644), -2),
        ("readlink('')", sc::sys_readlink(b"\0".as_ptr(), st.as_mut_ptr(), 16), -2),
    ];
    let mut despues = [0u8; 128];
    let n_despues = sc::sys_getcwd(despues.as_mut_ptr(), despues.len());
    let _ = sc::sys_unlink(b"/tmp/t180_f\0".as_ptr());
    let mut mal = alloc::string::String::new();
    for (nombre, obtenido, esperado) in casos.iter() {
        if obtenido != esperado {
            mal.push_str(&alloc::format!(" {} da {} (Linux: {});", nombre, obtenido, esperado));
        }
    }
    if n_antes != n_despues || antes != despues {
        mal.push_str(" un chdir que falla cambio el directorio actual;");
    }
    // Una ruta de 72 bytes entra entera en el cwd y getcwd la devuelve igual;
    // antes el cwd medía 64 bytes y chdir la cortaba en silencio a 63 (el
    // proceso quedaba en otro directorio).
    let larga = b"/tmp/t180_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\0";
    let n_larga = larga.len() - 1;
    let _ = sc::sys_rmdir(larga.as_ptr());
    let r_mk = sc::sys_mkdir(larga.as_ptr(), 0o755);
    let r_larga = sc::sys_chdir(larga.as_ptr());
    let mut tras = [0u8; 128];
    let n_tras = sc::sys_getcwd(tras.as_mut_ptr(), tras.len());
    let _ = sc::sys_chdir(antes.as_ptr());
    let _ = sc::sys_rmdir(larga.as_ptr());
    if r_mk != 0 { mal.push_str(&alloc::format!(" mkdir de la ruta larga da {};", r_mk)); }
    else if r_larga != 0 || n_tras != (n_larga + 1) as i64 || &tras[..n_larga] != &larga[..n_larga] {
        let visto = core::str::from_utf8(&tras[..tras.iter().position(|&c| c == 0).unwrap_or(0)]).unwrap_or("?");
        mal.push_str(&alloc::format!(" chdir a una ruta de {} bytes da {} y getcwd {} '{}';", n_larga, r_larga, n_tras, visto));
    }
    // Y el caso bueno: chdir(/tmp) da 0 y getcwd dice /tmp.
    let r_tmp = sc::sys_chdir(b"/tmp\0".as_ptr());
    let mut en_tmp = [0u8; 128];
    let n_tmp = sc::sys_getcwd(en_tmp.as_mut_ptr(), en_tmp.len());
    let _ = sc::sys_chdir(antes.as_ptr());
    if r_tmp != 0 || n_tmp != 5 || &en_tmp[..5] != b"/tmp\0" {
        mal.push_str(&alloc::format!(" chdir(/tmp) da {} y getcwd {};", r_tmp, n_tmp));
    }
    if !mal.is_empty() { return Err(mal); }
    Ok(alloc::string::String::from("ENOENT sin la ruta, ENOTDIR con un fichero en el camino, cwd de 72 bytes entero, ENOENT con la ruta vacia en las 15 llamadas que buscan una ruta"))
}

// ── T-187: access mira el modo (TEST 4980) ───────────────────────────────────

const T187_RUTAS: [&[u8]; 10] = [
    b"/tmp/t187_a\0", b"/tmp/t187_b\0", b"/tmp/t187_c\0", b"/tmp/t187_g\0", b"/tmp/t187_s\0",
    b"/tmp/t187_o\0", b"/tmp/t187_x\0", b"/tmp/t187_n\0", b"/t187_e.dat\0", b"/tmp/t187_d\0",
];

fn t187_acc(ruta: &[u8], modo: i32) -> i64 { portix_rt::syscall::sys_access(ruta.as_ptr(), modo) }

/// Crea `ruta` (fichero, o directorio si `dir`) con dueno, grupo y modo; true si quedo asi.
fn t187_preparar(ruta: &[u8], dir: bool, uid: u32, gid: u32, modo: u32) -> bool {
    use portix_rt::syscall as sc;
    if dir {
        if sc::sys_mkdir(ruta.as_ptr(), 0o755) != 0 { return false; }
    } else {
        let fd = sc::sys_open(ruta.as_ptr(), 0x42);
        if fd < 0 { return false; }
        let _ = sc::sys_close(fd as i32);
    }
    sc::sys_chown(ruta.as_ptr(), uid, gid) == 0 && sc::sys_chmod(ruta.as_ptr(), modo) == 0
}

fn t187_limpiar() {
    use portix_rt::syscall as sc;
    for r in &T187_RUTAS[..9] { let _ = sc::sys_unlink(r.as_ptr()); }
    let _ = sc::sys_rmdir(T187_RUTAS[9].as_ptr());
}

/// Hijo con uid real `ruid`, efectivo y guardado `euid`, gid 1002 y grupo
/// suplementario 1003; devuelve lo que diga `sonda` o u32::MAX si no informa.
pub(crate) fn t187_como(ruid: u32, euid: u32, sonda: fn() -> u32) -> u32 {
    use portix_rt::syscall as sc;
    let mut pr = [0i32; 2];
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { return u32::MAX; }
    let p = sc::sys_fork();
    if p == 0 {
        let _ = sc::sys_close(pr[0]);
        let sup = [1003u32];
        let ok = sc::sys_setgroups(1, sup.as_ptr()) == 0
            && sc::sys_setresgid(1002, 1002, 1002) == 0
            && sc::sys_setresuid(ruid, euid, euid) == 0;
        let f = if ok { sonda() } else { u32::MAX - 1 };
        let _ = sc::sys_write(pr[1], f.to_le_bytes().as_ptr(), 4);
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(pr[1]);
    let mut fb = [0u8; 4];
    let mut got = 0usize;
    while got < 4 {
        let k = sc::sys_read(pr[0], fb[got..].as_mut_ptr(), 4 - got);
        if k <= 0 { break; }
        got += k as usize;
    }
    let _ = sc::sys_close(pr[0]);
    if p > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(p as i32, &mut st, 0); }
    if got == 4 { u32::from_le_bytes(fb) } else { u32::MAX }
}

/// Como uid 1001 (real y efectivo), gid 1002, suplementario 1003.
fn t187_sonda_1001() -> u32 {
    use portix_rt::syscall as sc;
    let (r, w, x) = (4, 2, 1);
    let mut f = 0u32;
    if t187_acc(b"/tmp/t187_a\0", 0) != 0 { f |= 1 << 0; }
    if t187_acc(b"/tmp/t187_a\0", r) != -13 { f |= 1 << 1; }
    if t187_acc(b"/tmp/t187_b\0", r) != 0 { f |= 1 << 2; }
    if t187_acc(b"/tmp/t187_b\0", w) != -13 || t187_acc(b"/tmp/t187_b\0", r | w) != -13 { f |= 1 << 3; }
    if t187_acc(b"/tmp/t187_b\0", x) != -13 || t187_acc(b"/tmp/t187_c\0", r | x) != 0 { f |= 1 << 4; }
    if t187_acc(b"/tmp/t187_g\0", r) != 0 || t187_acc(b"/tmp/t187_g\0", w) != -13 { f |= 1 << 5; }
    if t187_acc(b"/tmp/t187_s\0", r) != 0 || t187_acc(b"/tmp/t187_s\0", w) != -13 { f |= 1 << 6; }
    // 0407 con dueno 1001: cuenta la clase de dueno (solo r), no la de otros.
    if t187_acc(b"/tmp/t187_o\0", r) != 0 || t187_acc(b"/tmp/t187_o\0", w) != -13 { f |= 1 << 7; }
    if t187_acc(b"/t187_e.dat\0", r) != -13 { f |= 1 << 8; }
    if sc::sys_faccessat(-100, b"/tmp/t187_a\0".as_ptr(), r, 0) != -13
        || sc::sys_faccessat2(-100, b"/tmp/t187_a\0".as_ptr(), r, 0) != -13 { f |= 1 << 9; }
    if t187_acc(b"/tmp/t187_d\0", x) != -13 { f |= 1 << 10; }
    f
}

/// uid real 1001 y efectivo 0: access usa el real, AT_EACCESS el efectivo.
fn t187_sonda_real_1001() -> u32 {
    let mut f = 0u32;
    if t187_acc(b"/tmp/t187_a\0", 4) != -13 { f |= 1; }
    if portix_rt::syscall::sys_faccessat2(-100, b"/tmp/t187_a\0".as_ptr(), 4, 0x200) != 0 { f |= 2; }
    f
}

/// uid real 0 y efectivo 1001: al reves.
fn t187_sonda_real_0() -> u32 {
    let mut f = 0u32;
    if t187_acc(b"/tmp/t187_a\0", 4) != 0 { f |= 1; }
    if portix_rt::syscall::sys_faccessat2(-100, b"/tmp/t187_a\0".as_ptr(), 4, 0x200) != -13 { f |= 2; }
    f
}

pub(crate) fn t187_access() -> u32 {
    t187_limpiar();
    let montado = t187_preparar(b"/tmp/t187_a\0", false, 0, 0, 0o600)
        && t187_preparar(b"/tmp/t187_b\0", false, 0, 0, 0o644)
        && t187_preparar(b"/tmp/t187_c\0", false, 0, 0, 0o755)
        && t187_preparar(b"/tmp/t187_g\0", false, 0, 1002, 0o640)
        && t187_preparar(b"/tmp/t187_s\0", false, 0, 1003, 0o040)
        && t187_preparar(b"/tmp/t187_o\0", false, 1001, 0, 0o407)
        && t187_preparar(b"/tmp/t187_x\0", false, 0, 0, 0o100)
        && t187_preparar(b"/tmp/t187_n\0", false, 0, 0, 0o600)
        && t187_preparar(b"/t187_e.dat\0", false, 0, 0, 0o600)
        && t187_preparar(b"/tmp/t187_d\0", true, 0, 0, 0o700);
    let mut f = 0u32;
    if !montado {
        t187_limpiar();
        return 1 << 5;
    }
    let (r, w, x) = (4, 2, 1);
    if t187_acc(b"/tmp/t187_a\0", r | w) != 0 || t187_acc(b"/t187_e.dat\0", r | w) != 0 { f |= 1 << 0; }
    if t187_acc(b"/tmp/t187_n\0", x) != -13 { f |= 1 << 1; }
    if t187_acc(b"/tmp/t187_x\0", r | w | x) != 0 || t187_acc(b"/tmp/t187_d\0", r | w | x) != 0 { f |= 1 << 2; }
    // [T-245] En la ISO no hay FAT en /boot (EROFS se prueba en el disco): ahí access da ENOENT.
    let boot_ok = if booted_from_iso() {
        iso_boot_dir_is_plain() && t187_acc(b"/boot/kernel.bin\0", r) == -2
    } else {
        t187_acc(b"/boot/kernel.bin\0", w) == -30 && t187_acc(b"/boot/kernel.bin\0", r) == 0
    };
    if !boot_ok { f |= 1 << 3; }
    if t187_acc(b"/dev/null\0", r | w) != 0 { f |= 1 << 4; }
    let a = t187_como(1001, 1001, t187_sonda_1001);
    let b = t187_como(1001, 0, t187_sonda_real_1001);
    let c = t187_como(0, 1001, t187_sonda_real_0);
    if a >= u32::MAX - 1 || b >= u32::MAX - 1 || c >= u32::MAX - 1 { f |= 1 << 30; }
    else { f |= (a << 8) | ((b & 3) << 20) | ((c & 3) << 22); }
    println!("[T4980-SONDA] root={:#x} uid1001={:#x} real1001_ef0={:#x} real0_ef1001={:#x}", f & 0xff, a, b, c);
    t187_limpiar();
    f
}

// ── T-189: permisos de ficheros con la regla de Linux (TEST 4981) ────────────

fn t189_abrir(ruta: &[u8], flags: u32) -> i64 {
    let fd = portix_rt::syscall::sys_open(ruta.as_ptr(), flags);
    if fd >= 0 { let _ = portix_rt::syscall::sys_close(fd as i32); }
    fd
}

/// Permisos (sin el tipo) y dueno de `ruta`, o None.
fn t189_modo(ruta: &str) -> Option<(u32, u32)> {
    portix_rt::stat(ruta).ok().map(|st| (st.st_mode & 0o7777, st.st_uid))
}

/// Estado de salida de `ruta` ejecutada en un hijo: el codigo de salida, o
/// 100 + errno si execve volvio; u32::MAX si no se supo.
fn t189_ejecutar(ruta: &[u8]) -> u32 {
    use portix_rt::syscall as sc;
    let p = sc::sys_fork();
    if p == 0 {
        let argv: [*const u8; 2] = [ruta.as_ptr(), core::ptr::null()];
        let r = sc::sys_execve(ruta.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
        sc::sys_exit((100 - r) as i32);
    }
    if p < 0 { return u32::MAX; }
    let mut st = 0i32;
    if sc::sys_waitpid(p as i32, &mut st, 0) < 0 { return u32::MAX; }
    ((st >> 8) & 0xff) as u32
}

fn t189_limpiar() {
    use portix_rt::syscall as sc;
    for r in [&b"/tmp/t189_d/f\0"[..], b"/tmp/t189_d/p\0", b"/tmp/t189_d/n\0", b"/tmp/t189_d/l\0",
              b"/tmp/t189_d/s\0", b"/tmp/t189_d/o\0", b"/tmp/t189_d/rr\0", b"/tmp/t189_y\0",
              b"/tmp/t189_nx/f\0", b"/tmp/t189_sx\0", b"/tmp/t189_r\0", b"/tmp/t189_r2\0",
              b"/tmp/t189_m\0", b"/tmp/t189_c\0", b"/t189_c.dat\0"] {
        let _ = sc::sys_unlink(r.as_ptr());
    }
    for r in [&b"/tmp/t189_d/m\0"[..], b"/tmp/t189_d/sd\0", b"/tmp/t189_d\0", b"/tmp/t189_nx\0",
              b"/tmp/t189_md\0", b"/tmp/t189_cd\0", b"/t189_cd\0"] {
        let _ = sc::sys_rmdir(r.as_ptr());
    }
}

/// Fichero `ruta` de root con `modo` y `datos`.
fn t189_fichero(ruta: &[u8], modo: u32, datos: &[u8]) -> bool {
    use portix_rt::syscall as sc;
    let fd = sc::sys_open(ruta.as_ptr(), 0x241);
    if fd < 0 { return false; }
    let ok = datos.is_empty() || sc::sys_write(fd as i32, datos.as_ptr(), datos.len()) == datos.len() as i64;
    let _ = sc::sys_close(fd as i32);
    ok && sc::sys_chown(ruta.as_ptr(), 0, 0) == 0 && sc::sys_chmod(ruta.as_ptr(), modo) == 0
}

fn t189_dir(ruta: &[u8], modo: u32) -> bool {
    use portix_rt::syscall as sc;
    sc::sys_mkdir(ruta.as_ptr(), 0o755) == 0 && sc::sys_chown(ruta.as_ptr(), 0, 0) == 0
        && sc::sys_chmod(ruta.as_ptr(), modo) == 0
}

/// Como uid 1001 (gid 1002, suplementario 1003).
fn t189_sonda_1001() -> u32 {
    use portix_rt::syscall as sc;
    let _ = sc::sys_umask(0o022);
    let mut f = 0u32;
    if t189_abrir(b"/tmp/t189_d/p\0", 0) != -13 { f |= 1 << 0; }
    if t189_abrir(b"/tmp/t189_d/f\0", 1) != -13 || t189_abrir(b"/tmp/t189_d/f\0", 0) < 0 { f |= 1 << 1; }
    if t189_abrir(b"/tmp/t189_d/f\0", 2) != -13 || t189_abrir(b"/tmp/t189_d/f\0", 0x200) != -13 { f |= 1 << 2; }
    if t189_abrir(b"/tmp/t189_d/n\0", 0x41) != -13 || sc::sys_mkdir(b"/tmp/t189_d/m\0".as_ptr(), 0o755) != -13 { f |= 1 << 3; }
    if sc::sys_unlink(b"/tmp/t189_d/f\0".as_ptr()) != -13
        || sc::sys_rename(b"/tmp/t189_d/f\0".as_ptr(), b"/tmp/t189_y\0".as_ptr()) != -13 { f |= 1 << 4; }
    if sc::sys_rmdir(b"/tmp/t189_d/sd\0".as_ptr()) != -13
        || sc::sys_link(b"/tmp/t189_d/f\0".as_ptr(), b"/tmp/t189_d/l\0".as_ptr()) != -13
        || sc::sys_symlink(b"f\0".as_ptr(), b"/tmp/t189_d/s\0".as_ptr()) != -13
        || sc::sys_mknod(b"/tmp/t189_d/o\0".as_ptr(), 0o010644, 0) != -13 { f |= 1 << 5; }
    if t189_abrir(b"/tmp/t189_nx/f\0", 0) != -13 || sc::sys_chdir(b"/tmp/t189_nx\0".as_ptr()) != -13 { f |= 1 << 6; }
    if t189_ejecutar(b"/tmp/t189_sx\0") != 113 { f |= 1 << 7; }
    if t189_ejecutar(b"/bin/false\0") != 1 { f |= 1 << 8; }
    if sc::sys_unlink(b"/tmp/t189_r\0".as_ptr()) != -1
        || sc::sys_rename(b"/tmp/t189_r\0".as_ptr(), b"/tmp/t189_r2\0".as_ptr()) != -1 { f |= 1 << 9; }
    let fd = sc::sys_open_mode(b"/tmp/t189_m\0".as_ptr(), 0xC1, 0o600);
    if fd >= 0 { let _ = sc::sys_close(fd as i32); }
    if fd < 0 || t189_modo("/tmp/t189_m") != Some((0o600, 1001)) || sc::sys_unlink(b"/tmp/t189_m\0".as_ptr()) != 0 { f |= 1 << 10; }
    if sc::sys_mkdir(b"/tmp/t189_md\0".as_ptr(), 0o700) != 0 || t189_modo("/tmp/t189_md") != Some((0o700, 1001))
        || sc::sys_rmdir(b"/tmp/t189_md\0".as_ptr()) != 0 { f |= 1 << 11; }
    if sc::sys_truncate(b"/tmp/t189_d/f\0".as_ptr(), 0) != -13 { f |= 1 << 12; }
    if sc::sys_access(b"/tmp/t189_nx/f\0".as_ptr(), 0) != -13 { f |= 1 << 13; }
    f
}

pub(crate) fn t189_dac() -> u32 {
    use portix_rt::syscall as sc;
    t189_limpiar();
    let montado = t189_dir(b"/tmp/t189_d\0", 0o755)
        && t189_fichero(b"/tmp/t189_d/f\0", 0o644, b"datos")
        && t189_fichero(b"/tmp/t189_d/p\0", 0o600, b"")
        && t189_dir(b"/tmp/t189_d/sd\0", 0o755)
        && t189_dir(b"/tmp/t189_nx\0", 0o700)
        && t189_fichero(b"/tmp/t189_nx/f\0", 0o644, b"")
        && t189_fichero(b"/tmp/t189_sx\0", 0o644, b"#!/bin/sh\nexit 0\n")
        && t189_fichero(b"/tmp/t189_r\0", 0o666, b"");
    if !montado {
        t189_limpiar();
        return 1 << 29;
    }
    let mut f = 0u32;
    if t189_ejecutar(b"/tmp/t189_sx\0") != 113 { f |= 1 << 16; }
    if t189_modo("/tmp") != Some((0o1777, 0)) { f |= 1 << 17; }
    if t189_abrir(b"/tmp/t189_d/rr\0", 0x41) < 0 || sc::sys_unlink(b"/tmp/t189_d/rr\0".as_ptr()) != 0 { f |= 1 << 18; }
    let viejo = sc::sys_umask(0o022);
    let mut modos = true;
    for (fich, dir) in [("/tmp/t189_c", "/tmp/t189_cd"), ("/t189_c.dat", "/t189_cd")] {
        let mut fz = alloc::vec::Vec::from(fich.as_bytes()); fz.push(0);
        let mut dz = alloc::vec::Vec::from(dir.as_bytes()); dz.push(0);
        let fd = sc::sys_open_mode(fz.as_ptr(), 0x241, 0o750);
        if fd >= 0 { let _ = sc::sys_close(fd as i32); }
        let _ = sc::sys_mkdir(dz.as_ptr(), 0o710);
        if fd < 0 || t189_modo(fich) != Some((0o750, 0)) || t189_modo(dir) != Some((0o710, 0)) { modos = false; }
    }
    let _ = sc::sys_umask(viejo);
    if !modos { f |= 1 << 19; }
    let a = t187_como(1001, 1001, t189_sonda_1001);
    if a >= u32::MAX - 1 { f |= 1 << 30; } else { f |= a; }
    println!("[T4981-SONDA] root={:#x} uid1001={:#x} tmp={:?}", f & 0xff_0000, a, t189_modo("/tmp"));
    t189_limpiar();
    f
}

// [T-112] El escritorio de la sesión (portix-wm, lanzado por init) escucha en /tmp/wayland-0
// y, con la consola delante, está parado. Las sondas que lanzan su propio `portix-wl --serve`
// borran antes la ruta: hasta que su servidor la vuelva a crear, connect da ENOENT y el
// cliente reintenta, en vez de conectar con el escritorio parado, que no contesta nunca.
pub(crate) fn release_wayland_socket() {
    let _ = portix_rt::syscall::sys_unlink(b"/tmp/wayland-0\0".as_ptr());
}

// ── [T-181] Cliente Wayland minimo para la TEST 4988 ────────────────────────

/// Mensaje Wayland: objeto, (tamano << 16 | opcode) y argumentos de 32 bits.
pub(crate) fn t181_msg(out: &mut Vec<u8>, obj: u32, op: u16, args: &[u32]) {
    let size = 8 + 4 * args.len() as u32;
    out.extend_from_slice(&obj.to_le_bytes());
    out.extend_from_slice(&((size << 16) | op as u32).to_le_bytes());
    for a in args { out.extend_from_slice(&a.to_le_bytes()); }
}

/// wl_registry.bind(name, interface, version, new_id): new_id sin tipo.
pub(crate) fn t181_bind(out: &mut Vec<u8>, name: u32, iface: &str, version: u32, id: u32) {
    let mut cuerpo: Vec<u8> = Vec::new();
    cuerpo.extend_from_slice(&name.to_le_bytes());
    cuerpo.extend_from_slice(&(iface.len() as u32 + 1).to_le_bytes());
    cuerpo.extend_from_slice(iface.as_bytes());
    cuerpo.push(0);
    while cuerpo.len() % 4 != 0 { cuerpo.push(0); }
    cuerpo.extend_from_slice(&version.to_le_bytes());
    cuerpo.extend_from_slice(&id.to_le_bytes());
    let size = 8 + cuerpo.len() as u32;
    out.extend_from_slice(&2u32.to_le_bytes()); // wl_registry = 2
    out.extend_from_slice(&(size << 16).to_le_bytes()); // opcode 0
    out.extend_from_slice(&cuerpo);
}

pub(crate) fn t181_u32(b: &[u8], i: usize) -> u32 {
    if b.len() < i + 4 { return 0; }
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

pub(crate) fn t181_dormir_ms(ms: i64) {
    let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: ms * 1_000_000 };
    let _ = portix_rt::syscall::sys_nanosleep(&ts, core::ptr::null_mut());
}

pub(crate) fn t181_enviar(fd: i32, datos: &[u8]) -> Result<(), alloc::string::String> {
    let mut hecho = 0usize;
    while hecho < datos.len() {
        let n = portix_rt::syscall::sys_write(fd, datos[hecho..].as_ptr(), datos.len() - hecho);
        if n <= 0 { return Err(alloc::format!("write={}", n)); }
        hecho += n as usize;
    }
    Ok(())
}

/// Eventos (objeto, opcode, argumentos) hasta el wl_callback.done de `cb`.
/// Un wl_display.error o el cierre del servidor son error.
pub(crate) fn t181_leer_hasta(fd: i32, cb: u32) -> Result<Vec<(u32, u16, Vec<u8>)>, alloc::string::String> {
    use portix_rt::syscall as sc;
    let mut buf: Vec<u8> = Vec::new();
    let mut eventos: Vec<(u32, u16, Vec<u8>)> = Vec::new();
    for _ in 0..50 {
        let mut p = sc::PollFd { fd, events: sc::POLLIN, revents: 0 };
        if sc::sys_poll(&mut p, 1, 100) <= 0 { continue; }
        let mut tmp = [0u8; 4096];
        let n = sc::sys_read(fd, tmp.as_mut_ptr(), tmp.len());
        if n == 0 { return Err(alloc::string::String::from("el servidor cerro la conexion")); }
        if n < 0 { if n == -11 || n == -4 { continue; } return Err(alloc::format!("read={}", n)); }
        buf.extend_from_slice(&tmp[..n as usize]);
        loop {
            if buf.len() < 8 { break; }
            let obj = t181_u32(&buf, 0);
            let w = t181_u32(&buf, 4);
            let size = (w >> 16) as usize;
            if size < 8 { return Err(alloc::format!("mensaje de {} bytes", size)); }
            if buf.len() < size { break; }
            let args = buf[8..size].to_vec();
            buf.drain(..size);
            let op = (w & 0xffff) as u16;
            if obj == 1 && op == 0 {
                return Err(alloc::format!("wl_display.error objeto={} codigo={}", t181_u32(&args, 0), t181_u32(&args, 4)));
            }
            let fin = obj == cb && op == 0;
            eventos.push((obj, op, args));
            if fin { return Ok(eventos); }
        }
    }
    Err(alloc::format!("sin wl_callback.done de {} en 5 s", cb))
}

/// (modo de la decoracion, serial del xdg_surface.configure posterior) de una
/// tanda de eventos; exige el orden decoracion -> xdg_surface.
fn t181_par(ev: &[(u32, u16, Vec<u8>)], deco: u32, xdg: u32) -> Option<(u32, u32)> {
    let i = ev.iter().position(|(o, op, _)| *o == deco && *op == 0)?;
    let j = ev.iter().position(|(o, op, _)| *o == xdg && *op == 0)?;
    if j < i { return None; }
    Some((t181_u32(&ev[i].2, 0), t181_u32(&ev[j].2, 0)))
}

pub(crate) fn t181_cliente() -> Result<alloc::string::String, alloc::string::String> {
    use portix_rt::syscall as sc;
    use alloc::format;
    // El servidor recien lanzado tarda en escuchar: reintentos durante 5 s.
    let mut fd = -1i32;
    for _ in 0..500 {
        let s = sc::sys_socket(1, 1, 0);
        if s < 0 { return Err(format!("socket={}", s)); }
        let mut addr = [0u8; 110];
        addr[0] = 1;
        let ruta = b"/tmp/wayland-0";
        addr[2..2 + ruta.len()].copy_from_slice(ruta);
        if sc::sys_connect(s as i32, addr.as_ptr(), (2 + ruta.len() + 1) as u32) == 0 { fd = s as i32; break; }
        let _ = sc::sys_close(s as i32);
        t181_dormir_ms(10);
    }
    if fd < 0 { return Err(alloc::string::String::from("portix-wl no escucha en /tmp/wayland-0 en 5 s")); }
    let r = (|| -> Result<alloc::string::String, alloc::string::String> {
        // 1. Registro: los globales llegan antes del done del sync.
        let mut out = Vec::new();
        t181_msg(&mut out, 1, 1, &[2]); // wl_display.get_registry -> 2
        t181_msg(&mut out, 1, 0, &[3]); // wl_display.sync -> 3
        t181_enviar(fd, &out)?;
        let ev = t181_leer_hasta(fd, 3)?;
        let mut globales: Vec<(u32, alloc::string::String, u32)> = Vec::new();
        for (o, op, a) in ev.iter() {
            if *o != 2 || *op != 0 { continue; }
            let name = t181_u32(a, 0);
            let len = t181_u32(a, 4) as usize;
            if len == 0 || a.len() < 8 + len + 4 { continue; }
            let iface = core::str::from_utf8(&a[8..8 + len - 1]).unwrap_or("").into();
            let off = 8 + ((len + 3) & !3);
            globales.push((name, iface, t181_u32(a, off)));
        }
        let buscar = |n: &str| globales.iter().find(|(_, i, _)| i == n).map(|(nm, _, v)| (*nm, *v));
        let (Some(comp), Some(wm)) = (buscar("wl_compositor"), buscar("xdg_wm_base")) else {
            return Err(format!("faltan wl_compositor o xdg_wm_base ({} globales)", globales.len()));
        };
        let Some(deco_mgr) = buscar("zxdg_decoration_manager_v1") else {
            let nombres: Vec<&str> = globales.iter().map(|(_, i, _)| i.as_str()).collect();
            return Err(format!("zxdg_decoration_manager_v1 no anunciado; globales: {}", nombres.join(",")));
        };
        // 2. Ventana con decoracion pedida en el servidor, y primer commit.
        let mut out = Vec::new();
        t181_bind(&mut out, comp.0, "wl_compositor", comp.1.min(4), 4);
        t181_bind(&mut out, wm.0, "xdg_wm_base", wm.1.min(2), 5);
        t181_bind(&mut out, deco_mgr.0, "zxdg_decoration_manager_v1", 1, 6);
        t181_msg(&mut out, 4, 0, &[7]);      // create_surface -> 7
        t181_msg(&mut out, 5, 2, &[8, 7]);   // get_xdg_surface -> 8
        t181_msg(&mut out, 8, 1, &[9]);      // get_toplevel -> 9
        t181_msg(&mut out, 6, 1, &[10, 9]);  // get_toplevel_decoration -> 10
        t181_msg(&mut out, 10, 1, &[2]);     // set_mode(server_side)
        t181_msg(&mut out, 7, 6, &[]);       // wl_surface.commit
        t181_msg(&mut out, 1, 0, &[11]);     // sync -> 11
        t181_enviar(fd, &out)?;
        let ev = t181_leer_hasta(fd, 11)?;
        let Some((modo1, serie1)) = t181_par(&ev, 10, 8) else {
            return Err(format!("sin configure de la decoracion antes del xdg_surface.configure tras el primer commit ({} eventos)", ev.len()));
        };
        if modo1 != 2 { return Err(format!("modo tras set_mode(server_side) = {}", modo1)); }
        // 3. ack_configure; set_mode(client_side): el servidor sigue en server_side.
        let mut out = Vec::new();
        t181_msg(&mut out, 8, 4, &[serie1]); // ack_configure
        t181_msg(&mut out, 10, 1, &[1]);     // set_mode(client_side)
        t181_msg(&mut out, 1, 0, &[12]);
        t181_enviar(fd, &out)?;
        let ev = t181_leer_hasta(fd, 12)?;
        let Some((modo2, serie2)) = t181_par(&ev, 10, 8) else {
            return Err(alloc::string::String::from("set_mode(client_side) sin configure de la decoracion y del xdg_surface"));
        };
        // 4. unset_mode: el servidor elige, server_side.
        let mut out = Vec::new();
        t181_msg(&mut out, 8, 4, &[serie2]);
        t181_msg(&mut out, 10, 2, &[]);      // unset_mode
        t181_msg(&mut out, 1, 0, &[13]);
        t181_enviar(fd, &out)?;
        let ev = t181_leer_hasta(fd, 13)?;
        let Some((modo3, serie3)) = t181_par(&ev, 10, 8) else {
            return Err(alloc::string::String::from("unset_mode sin configure de la decoracion y del xdg_surface"));
        };
        if modo2 != 2 || modo3 != 2 || serie2 == serie1 || serie3 == serie2 {
            return Err(format!("modos {}/{}/{} series {}/{}/{}", modo1, modo2, modo3, serie1, serie2, serie3));
        }
        // 5. Se destruye la decoracion y se cierra.
        let mut out = Vec::new();
        t181_msg(&mut out, 8, 4, &[serie3]);
        t181_msg(&mut out, 10, 0, &[]);
        t181_msg(&mut out, 1, 0, &[14]);
        t181_enviar(fd, &out)?;
        let _ = t181_leer_hasta(fd, 14)?;
        Ok(format!("modos {}/{}/{}, series {}/{}/{}", modo1, modo2, modo3, serie1, serie2, serie3))
    })();
    let _ = sc::sys_close(fd);
    r
}
