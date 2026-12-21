//! Sondas de mount (T-090), de los discos NVMe y GPT (T-209, T-105) y de TLS por hilo.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

/// Letra del disco de prueba: el `sdX` cuya partición 1 es la ext2 con
/// etiqueta PORTIX_T090 (superbloque a 1024 bytes, etiqueta en el 120).
fn t090_disk() -> Option<char> {
    for l in b'a'..=b'h' {
        let path = alloc::format!("/dev/sd{}1", l as char);
        if let Ok(b) = t090_read_node(&path, 2048) {
            if b.len() >= 1160 && b[1080] == 0x53 && b[1081] == 0xEF && &b[1144..1155] == b"PORTIX_T090" && b[1155] == 0 {
                return Some(l as char);
            }
        }
    }
    None
}

fn t090_mount(source: &str, point: &str, kind: &str, flags: u64) -> i32 {
    portix_rt::syscall::sys_mount(t090_cstr(source).as_ptr(), t090_cstr(point).as_ptr(), t090_cstr(kind).as_ptr(), flags, 0)
}
fn t090_umount(point: &str) -> i32 { portix_rt::syscall::sys_umount2(t090_cstr(point).as_ptr(), 0) }
fn t090_reason() -> String { read_text_file("/proc/self/motivo_montaje") }
/// La línea de /proc/self/mountinfo del punto, si está montado.
fn t090_line(point: &str) -> Option<String> {
    read_text_file("/proc/self/mountinfo").lines()
        .find(|l| l.split(' ').nth(4) == Some(point)).map(String::from)
}
/// Deja el punto sin montajes (de una pasada anterior que falló a medias).
fn t090_cleanup() {
    let _ = portix_rt::fs::mkdir("/mnt", 0o755);
    for p in [T090_POINT, T090_POINT_B] { for _ in 0..4 { if t090_umount(p) != 0 { break; } } }
    let _ = portix_rt::fs::mkdir(T090_POINT, 0o755);
    let _ = portix_rt::fs::mkdir(T090_POINT_B, 0o755);
}
/// Sectores escritos en `sdX` según /proc/diskstats (campo 10).
fn t090_writes(disk: char) -> Option<u64> {
    let name = alloc::format!("sd{}", disk);
    read_text_file("/proc/diskstats").lines().find_map(|l| {
        let c: Vec<&str> = l.split_whitespace().collect();
        if c.get(2) == Some(&name.as_str()) { c.get(9).and_then(|x| x.parse().ok()) } else { None }
    })
}

/// TEST 5007 (T-090): los nodos de bloque son reales. `/dev/sdX` y
/// `/dev/sdXN` salen del registro de discos y de la MBR: S_IFBLK, mayor 8 y
/// menor 16·n+p, en el listado de /dev, y leerlos da los sectores de esa
/// partición (su superbloque ext2). Antes sólo había un `sda` fijo.
pub(crate) fn t090_nodes() -> Result<String, String> {
    use portix_rt::syscall as sc;
    let Some(d) = t090_disk() else {
        return Err(alloc::format!(" ningun /dev/sdX1 con la ext2 PORTIX_T090 (falta el disco del runner o los nodos de particion); /dev/sdc1: {:?}",
            t090_read_node("/dev/sdc1", 16).map(|v| v.len())));
    };
    let n = (d as u8 - b'a') as u64;
    let mut failures = String::new();
    for p in 0..4u64 {
        let path = if p == 0 { alloc::format!("/dev/sd{}", d) } else { alloc::format!("/dev/sd{}{}", d, p) };
        match portix_rt::fs::stat(&path) {
            Ok(st) => {
                let rdev = st.st_rdev;
                let (major, minor) = ((rdev >> 8) & 0xfff, (rdev & 0xff) | ((rdev >> 12) & !0xff));
                if st.st_mode & 0o170000 != 0o060000 || major != 8 || minor != 16 * n + p {
                    failures.push_str(&alloc::format!(" {}: modo {:o} rdev {}:{} (se esperaba S_IFBLK 8:{});", path, st.st_mode, major, minor, 16 * n + p));
                }
            }
            Err(e) => failures.push_str(&alloc::format!(" stat({}) = {};", path, e)),
        }
    }
    let p4 = alloc::format!("/dev/sd{}4", d);
    if portix_rt::fs::stat(&p4).is_ok() { failures.push_str(&alloc::format!(" {} existe y la MBR solo tiene 3 particiones;", p4)); }
    // fstat de un descriptor del nodo: la misma identidad.
    let r1 = alloc::format!("/dev/sd{}1", d);
    let fd = sc::sys_open(t090_cstr(&r1).as_ptr(), 0);
    let mut st = portix_rt::fs::Stat::default();
    if fd < 0 || portix_rt::fs::fstat(fd as i32, &mut st).is_err() || st.st_rdev != (8 << 8) | (16 * n + 1) {
        failures.push_str(&alloc::format!(" fstat de {} (fd {}) rdev {:#x};", r1, fd, st.st_rdev));
    }
    if fd >= 0 { let _ = sc::sys_close(fd as i32); }
    // p2 es ext4 con su etiqueta: cada nodo lee desde su LBA.
    match t090_read_node(&alloc::format!("/dev/sd{}2", d), 2048) {
        Ok(b) if b.len() >= 1160 && &b[1144..1160] == b"PORTIX_T090_EXT4" => {}
        other => failures.push_str(&alloc::format!(" /dev/sd{}2 no lee el superbloque de su ext4: {:?};", d, other.map(|v| v.len()))),
    }
    // El listado de /dev los contiene (d_type DT_BLK).
    let mut buf = alloc::vec![0u8; 8192];
    let nb = sc::sys_getdents(b"/dev\0".as_ptr(), buf.as_mut_ptr(), buf.len());
    let mut seen_count = 0;
    let mut o = 0usize;
    while nb > 0 && o + 19 < nb as usize {
        let rl = u16::from_le_bytes([buf[o + 16], buf[o + 17]]) as usize;
        if rl == 0 { break; }
        let name: Vec<u8> = buf[o + 19..o + rl].iter().take_while(|&&b| b != 0).copied().collect();
        let kind = buf[o + 18];
        for p in 1..4 { if name == alloc::format!("sd{}{}", d, p).into_bytes() && kind == 6 { seen_count += 1; } }
        o += rl;
    }
    if seen_count != 3 { failures.push_str(&alloc::format!(" getdents(/dev) da {} de las 3 particiones de sd{} como DT_BLK ({} bytes);", seen_count, d, nb)); }
    if !failures.is_empty() { return Err(failures); }
    Ok(alloc::format!("/dev/sd{} y sd{}1..3 son S_IFBLK 8:{}..{}, salen en /dev y cada uno lee su particion", d, d, 16 * n, 16 * n + 3))
}

/// TEST 5008 (T-090): mount monta de verdad la partición pedida. Por nodo se
/// ve su arbol/hola.txt, se escribe un fichero, mountinfo dice el origen,
/// umount2 vuelca (el dato está en los sectores crudos de la partición) y
/// suelta (el punto queda vacío); por LABEL= y por UUID= vuelve a montarse
/// y el dato sigue. Antes `mount` añadía una entrada vacía sin leer nada.
pub(crate) fn t090_mount_test() -> Result<String, String> {
    use portix_rt::syscall as sc;
    t090_cleanup();
    let Some(d) = t090_disk() else { return Err(String::from(" sin el disco de prueba (TEST 5007)")); };
    let dev = alloc::format!("/dev/sd{}1", d);
    let mut failures = String::new();
    let r = t090_mount(&dev, T090_POINT, "ext2", 0);
    if r != 0 { return Err(alloc::format!(" mount({}) = {}; motivo: {}", dev, r, t090_reason().trim_end())); }
    let hello = alloc::format!("{}/arbol/hola.txt", T090_POINT);
    match portix_rt::fs::stat(&hello) {
        Ok(st) if st.st_size as usize == T090_HELLO.len() && st.st_mode & 0o170000 == 0o100000 => {}
        other => failures.push_str(&alloc::format!(" stat({}) = {:?};", hello, other.map(|s| s.st_size))),
    }
    let got = read_text_file(&hello);
    if got != T090_HELLO { failures.push_str(&alloc::format!(" {} dice {:?};", hello, got)); }
    let written = alloc::format!("{}/escrito.txt", T090_POINT);
    if let Err(e) = portix_rt::fs::write(&written, T090_MARK.as_bytes()) { failures.push_str(&alloc::format!(" escribir {} = {};", written, e)); }
    let line = t090_line(T090_POINT).unwrap_or_default();
    if !line.contains(&alloc::format!(" - ext2 {} rw", dev)) { failures.push_str(&alloc::format!(" mountinfo: {:?};", line)); }
    let u = t090_umount(T090_POINT);
    if u != 0 { failures.push_str(&alloc::format!(" umount2 = {} ({});", u, t090_reason().trim_end())); }
    if t090_line(T090_POINT).is_some() { failures.push_str(" tras umount2 sigue en mountinfo;"); }
    if portix_rt::fs::stat(&written).is_ok() { failures.push_str(" tras umount2 el fichero sigue visible en el punto;"); }
    // El volcado llegó al disco: la marca está en los sectores crudos.
    let (on_disk, nread) = t090_find_in_node(&dev, T090_MARK.as_bytes());
    if !on_disk { failures.push_str(&alloc::format!(" la marca no esta en los {} bytes crudos de {} tras umount2;", nread, dev)); }
    // Otra vez, por etiqueta y por UUID, resueltos en el núcleo.
    for source in [alloc::format!("LABEL=PORTIX_T090"), alloc::format!("UUID={}", T090_UUID)] {
        let r = t090_mount(&source, T090_POINT, "ext2", 0);
        if r != 0 { failures.push_str(&alloc::format!(" mount({}) = {} ({});", source, r, t090_reason().trim_end())); continue; }
        let l = t090_line(T090_POINT).unwrap_or_default();
        if !l.contains(&alloc::format!(" - ext2 {} ", dev)) { failures.push_str(&alloc::format!(" {}: mountinfo {:?};", source, l)); }
        let m = read_text_file(&written);
        if m != T090_MARK { failures.push_str(&alloc::format!(" {}: escrito.txt dice {:?};", source, m)); }
        if t090_umount(T090_POINT) != 0 { failures.push_str(&alloc::format!(" umount2 tras {} fallo;", source)); }
    }
    if !failures.is_empty() { t090_cleanup(); return Err(failures); }
    Ok(alloc::format!("{} se monta por nodo, LABEL= y UUID=; hola.txt se lee, lo escrito queda en el disco tras umount2 y vuelve a verse", dev))
}

/// TEST 5009 (T-090): cada error con su errno y su motivo en
/// /proc/self/motivo_montaje, y nunca una entrada vacía: nodo inexistente
/// ENOENT, de caracteres o fichero ENOTBLK, ext4 con extents EINVAL, vfat
/// sobre un dispositivo EINVAL (T-212), etiqueta desconocida ENOENT.
pub(crate) fn t090_errors() -> Result<String, String> {
    t090_cleanup();
    let Some(d) = t090_disk() else { return Err(String::from(" sin el disco de prueba (TEST 5007)")); };
    let p2 = alloc::format!("/dev/sd{}2", d);
    let p1 = alloc::format!("/dev/sd{}1", d);
    let cases: [(&str, &str, i32, &str); 6] = [
        ("/dev/sdz9", "ext2", -2, "no existe"),
        ("/dev/null", "ext2", -15, "no de bloques"),
        ("/etc", "ext2", -15, "no un dispositivo de bloques"),
        (p2.as_str(), "ext2", -22, "extents"),
        ("LABEL=NO_EXISTE_T090", "ext2", -2, "LABEL=NO_EXISTE_T090"),
        (p1.as_str(), "vfat", -22, "T-212"),
    ];
    let mut failures = String::new();
    let mut seen_count = Vec::new();
    for (source, kind, expected, in_reason) in cases.iter() {
        let r = t090_mount(source, T090_POINT, kind, 0);
        let m = t090_reason();
        if r != *expected || !m.contains(in_reason) || !m.contains(&alloc::format!("({})", r)) {
            failures.push_str(&alloc::format!(" mount({}, {}) = {} (se esperaba {}); motivo {:?};", source, kind, r, expected, m.trim_end()));
        }
        if r == 0 { let _ = t090_umount(T090_POINT); }
        seen_count.push(alloc::format!("{}={}", source, r));
        if let Some(l) = t090_line(T090_POINT) { failures.push_str(&alloc::format!(" tras mount({}) queda en mountinfo: {:?};", source, l)); let _ = t090_umount(T090_POINT); }
    }
    if !failures.is_empty() { return Err(failures); }
    Ok(alloc::format!("{} con su motivo y sin entrada en mountinfo", seen_count.join(" ")))
}

/// TEST 5010 (T-090): solo lectura. Con MS_RDONLY se lee, escribir da EROFS
/// y no se escribe ni un sector (diskstats del disco igual); la ext2 con
/// huge_file (ro_compat desconocida) monta sola de solo lectura y mountinfo
/// dice por qué. Antes MS_RDONLY se ignoraba y huge_file no montaba.
pub(crate) fn t090_read_only() -> Result<String, String> {
    use portix_rt::syscall as sc;
    t090_cleanup();
    let Some(d) = t090_disk() else { return Err(String::from(" sin el disco de prueba (TEST 5007)")); };
    let p1 = alloc::format!("/dev/sd{}1", d);
    let p3 = alloc::format!("/dev/sd{}3", d);
    let mut failures = String::new();
    let before = t090_writes(d);
    let r = t090_mount(&p1, T090_POINT, "ext2", 1); // MS_RDONLY
    if r != 0 { return Err(alloc::format!(" mount({}, MS_RDONLY) = {} ({})", p1, r, t090_reason().trim_end())); }
    let hello = alloc::format!("{}/arbol/hola.txt", T090_POINT);
    if read_text_file(&hello) != T090_HELLO { failures.push_str(" de solo lectura no se lee hola.txt;"); }
    let new = t090_cstr(&alloc::format!("{}/nuevo.txt", T090_POINT));
    let c = sc::sys_open(new.as_ptr(), 0o101); // O_WRONLY|O_CREAT
    if c != -30 { failures.push_str(&alloc::format!(" crear en MS_RDONLY = {} (se esperaba -30 EROFS);", c)); if c >= 0 { let _ = sc::sys_close(c as i32); } }
    let fd = sc::sys_open(t090_cstr(&hello).as_ptr(), 1);
    let w = if fd >= 0 { let w = sc::sys_write(fd as i32, b"x".as_ptr(), 1); let _ = sc::sys_close(fd as i32); w } else { fd };
    if w != -30 { failures.push_str(&alloc::format!(" escribir hola.txt en MS_RDONLY = {} (se esperaba -30);", w)); }
    let l = t090_line(T090_POINT).unwrap_or_default();
    if !l.contains(" ro,") || !l.ends_with(" ro") { failures.push_str(&alloc::format!(" mountinfo de MS_RDONLY: {:?};", l)); }
    if t090_umount(T090_POINT) != 0 { failures.push_str(" umount2 de MS_RDONLY fallo;"); }
    let after = t090_writes(d);
    if before.is_none() || before != after { failures.push_str(&alloc::format!(" MS_RDONLY escribio en el disco: sectores escritos {:?} -> {:?};", before, after)); }
    // huge_file: solo lectura automático, con el motivo en mountinfo.
    let r = t090_mount(&p3, T090_POINT, "ext2", 0);
    let m = t090_reason();
    if r != 0 { failures.push_str(&alloc::format!(" mount({}) = {} ({});", p3, r, m.trim_end())); }
    else {
        let l = t090_line(T090_POINT).unwrap_or_default();
        if !l.contains(" ro,") || !l.contains("portix_ro_auto=") || !l.contains("huge_file") {
            failures.push_str(&alloc::format!(" mountinfo de huge_file: {:?};", l));
        }
        if !m.contains("solo lectura automático") { failures.push_str(&alloc::format!(" motivo de huge_file: {:?};", m.trim_end())); }
        let c = sc::sys_open(new.as_ptr(), 0o101);
        if c != -30 { failures.push_str(&alloc::format!(" crear en la ext2 con huge_file = {} (se esperaba -30);", c)); if c >= 0 { let _ = sc::sys_close(c as i32); } }
        if t090_umount(T090_POINT) != 0 { failures.push_str(" umount2 de huge_file fallo;"); }
    }
    if !failures.is_empty() { t090_cleanup(); return Err(failures); }
    Ok(alloc::format!("MS_RDONLY lee, da EROFS y no escribe ningun sector ({:?} -> {:?}); huge_file monta de solo lectura con el motivo en mountinfo", before, after))
}

/// TEST 5011 (T-090): EBUSY con motivo. El mismo volumen dos veces (o el de
/// la raíz) da EBUSY; umount2 con un fichero abierto, con el directorio de
/// trabajo dentro o con otro proceso usándolo da EBUSY y el motivo nombra el
/// PID; sin nadie dentro desmonta.
pub(crate) fn t090_busy() -> Result<String, String> {
    use portix_rt::syscall as sc;
    t090_cleanup();
    let Some(d) = t090_disk() else { return Err(String::from(" sin el disco de prueba (TEST 5007)")); };
    let p1 = alloc::format!("/dev/sd{}1", d);
    let mut failures = String::new();
    let r = t090_mount(&p1, T090_POINT, "ext2", 0);
    if r != 0 { return Err(alloc::format!(" mount({}) = {} ({})", p1, r, t090_reason().trim_end())); }
    let yo = portix_rt::process::getpid();
    // El mismo volumen otra vez, por etiqueta y en otro punto.
    let r2 = t090_mount("LABEL=PORTIX_T090", T090_POINT_B, "ext2", 0);
    let m = t090_reason();
    if r2 != -16 || !m.contains(&alloc::format!("ya está montado en {}", T090_POINT)) { failures.push_str(&alloc::format!(" doble mount = {} ({:?});", r2, m.trim_end())); }
    if r2 == 0 { let _ = t090_umount(T090_POINT_B); }
    // El volumen de la raíz (su origen en /proc/mounts).
    // [T-245] Vale cualquier nodo de bloque: `/dev/sda3` en el disco, `/dev/ram0` en la ISO.
    let root = root_mount_source();
    if root.starts_with("/dev/") && t090_is_block_node(&root) {
        let rr = t090_mount(&root, T090_POINT_B, "ext2", 0);
        if rr != -16 { failures.push_str(&alloc::format!(" mount de la raiz {} = {} ({});", root, rr, t090_reason().trim_end())); if rr == 0 { let _ = t090_umount(T090_POINT_B); } }
    } else { failures.push_str(&alloc::format!(" el origen de / en /proc/mounts no es un nodo: {:?};", root)); }
    // Un fichero abierto por este proceso.
    let hello = t090_cstr(&alloc::format!("{}/arbol/hola.txt", T090_POINT));
    let fd = sc::sys_open(hello.as_ptr(), 0);
    let u = t090_umount(T090_POINT);
    let m = t090_reason();
    if u != -16 || !m.contains(&alloc::format!("PID {}", yo)) || !m.contains("hola.txt") { failures.push_str(&alloc::format!(" umount2 con fd abierto = {} ({:?});", u, m.trim_end())); }
    if fd >= 0 { let _ = sc::sys_close(fd as i32); }
    // El directorio de trabajo dentro.
    let _ = portix_rt::fs::chdir(&alloc::format!("{}/arbol", T090_POINT));
    let u = t090_umount(T090_POINT);
    let m = t090_reason();
    let _ = portix_rt::fs::chdir("/");
    if u != -16 || !m.contains(&alloc::format!("PID {}", yo)) || !m.contains("directorio de trabajo") { failures.push_str(&alloc::format!(" umount2 con cwd dentro = {} ({:?});", u, m.trim_end())); }
    // Otro proceso con un fichero abierto.
    let h = sc::sys_fork();
    if h == 0 {
        let f = sc::sys_open(hello.as_ptr(), 0);
        if f < 0 { sc::sys_exit(3); }
        loop { sc::sys_sleep(5); }
    }
    if h > 0 {
        sc::sys_sleep(20);
        let u = t090_umount(T090_POINT);
        let m = t090_reason();
        if u != -16 || !m.contains(&alloc::format!("PID {}", h)) { failures.push_str(&alloc::format!(" umount2 con el hijo {} dentro = {} ({:?});", h, u, m.trim_end())); }
        let _ = sc::sys_kill(h as i32, 9);
        let _ = t207_wait4(h);
    } else { failures.push_str(&alloc::format!(" fork = {};", h)); }
    let u = t090_umount(T090_POINT);
    if u != 0 { failures.push_str(&alloc::format!(" umount2 sin nadie dentro = {} ({});", u, t090_reason().trim_end())); }
    if !failures.is_empty() { t090_cleanup(); return Err(failures); }
    Ok(alloc::format!("doble mount y raiz EBUSY; umount2 con fd, cwd o el hijo {} dentro EBUSY nombrando el PID; luego desmonta", h))
}
/// TEST 5001: el lider sale con un hilo aun girando sobre su CR3: el
/// espacio se libera en cuanto el hilo lo suelta, sin que nadie lo recoja.
pub(crate) fn t207_thread_in_cr3() -> Result<String, String> {
    use portix_rt::syscall as sc;
    const PAGES: i64 = 512;
    let l0 = t207_free_frames();
    let c = sc::sys_fork();
    if c == 0 { t207_child(47, true, false); }
    if c <= 0 { return Err(alloc::format!("fork = {}", c)); }
    let z = t207_wait_zombies(&[c]);
    // Hasta 1 s para que el hilo suelte el CR3 y se reintente la liberacion.
    let mut released = None;
    let mut ticks = 0u64;
    let t0 = sc::sys_uptime();
    for _ in 0..50 {
        released = t207_field(&read_text_file(&alloc::format!("/proc/{}/status", c)), "Liberado:");
        if released.map_or(false, |l| l >= PAGES) { ticks = sc::sys_uptime().wrapping_sub(t0); break; }
        sc::sys_sleep(2);
    }
    let l1 = t207_free_frames();
    let (w, st, _) = t207_wait4(c);
    let mut failures = alloc::string::String::new();
    if !z { failures.push_str(" no llego a Zombie en 2 s;"); }
    if !released.map_or(false, |l| l >= PAGES) {
        failures.push_str(&alloc::format!(" el Zombie con un hilo que estaba sobre su CR3 no libero su espacio en 1 s (Liberado={:?}, retiene {} paginas);", released, l0 - l1));
    }
    if w != c || st & 0x7f != 0 || (st >> 8) & 0xff != 47 { failures.push_str(&alloc::format!(" wait4={} estado={:#x};", w, st)); }
    if !failures.is_empty() { return Err(failures); }
    Ok(alloc::format!("liberado {} marcos {} ticks despues de verlo Zombie; estado 47", released.unwrap_or(0), ticks))
}


// ── [T-209] NVMe como disco de bloques ─────────────────────────────────────
// El runner pone en el controlador NVMe el namespace 1 (disco de silicio con
// la firma del anfitrion en el bloque 0, de 512 B) y el 2, de 4096 B, con una
// MBR en bloques de 4096 y una ext2 de bloques de 1 KiB en la particion 1
// (scripts/rutas_imagenes.py, crear_disco_t209).

const T209_POINT: &str = "/mnt/t209";
const T209_UUID: &str = "2d09a7c4-1e3b-4f5a-8c6d-9b0e7f1a2c34";
const T209_HELLO: &str = "hola desde la ext2 de 1 KiB en un NVMe de 4 KiB (T-209)\n";
const T209_MARK: &str = "T-209 escribe 1 KiB dentro de un bloque NVMe de 4096 y sobrevive al umount";

/// (modo, mayor, menor) de un nodo, o el errno.
fn t209_identity(path: &str) -> Result<(u32, u64, u64), i64> {
    let st = portix_rt::fs::stat(path).map_err(|e| e as i64)?;
    let rdev = st.st_rdev;
    Ok((st.st_mode & 0o170000, (rdev >> 8) & 0xfff, (rdev & 0xff) | ((rdev >> 12) & !0xff)))
}

/// Firmas que el runner escribe en el disco GPT de prueba (scripts/rutas_imagenes.py).
const T105_GPT_P1_HEAD: &[u8] = b"PORTIX-T105-GPT-P1-INICIO";
const T105_GPT_P1_TAIL: &[u8] = b"PORTIX-T105-GPT-P1-FIN";
const T105_GPT_P5_HEAD: &[u8] = b"PORTIX-T105-GPT-P5-INICIO";
const T105_GPT_P5_TAIL: &[u8] = b"PORTIX-T105-GPT-P5-FIN";
const T105_GPT_OUTSIDE: &[u8] = b"PORTIX-T105-GPT-FUERA";
const T105_GPT_P1_BYTES: usize = 2048 * 512;
const T105_GPT_P5_BYTES: usize = 128 * 512;

/// TEST 3031 (T-105, lote 5): una tabla GPT de verdad. El namespace 3 del NVMe
/// lleva una MBR protectora (una entrada 0xEE sobre todo el disco) y una GPT
/// con las entradas 1 (1 MiB desde el LBA 2048) y 5 (64 KiB desde el LBA 4096)
/// y las 2-4 vacias. Si el nucleo leyera la MBR saldria una sola particion
/// desde el LBA 1; con la GPT salen nvme0n3p1 y nvme0n3p5 con los menores de su
/// entrada (32 + 1 y 32 + 5) y ninguna otra. Cada nodo empieza en su primer
/// sector (firma de inicio), llega al ultimo (firma de fin) y se acaba ahi: la
/// lectura no ve lo que hay detras (la particion siguiente o una marca).
pub(crate) fn t105_gpt_partitions() -> Result<String, String> {
    let mut failures = String::new();
    for (path, minor) in [("/dev/nvme0n3", 32u64), ("/dev/nvme0n3p1", 33), ("/dev/nvme0n3p5", 37)] {
        match t209_identity(path) {
            Ok((mode, major, found)) if mode == 0o060000 && major == 259 && found == minor => {}
            other => failures.push_str(&alloc::format!(" {}: {:?} (se esperaba S_IFBLK 259:{});", path, other, minor)),
        }
    }
    for path in ["/dev/nvme0n3p2", "/dev/nvme0n3p3", "/dev/nvme0n3p4", "/dev/nvme0n3p6"] {
        if portix_rt::fs::stat(path).is_ok() {
            failures.push_str(&alloc::format!(" {} existe y su entrada de la GPT esta vacia;", path));
        }
    }
    if t209_diskstats("nvme0n3") != Some((259, 32)) {
        failures.push_str(&alloc::format!(" /proc/diskstats nvme0n3: {:?} (se esperaba 259 32);", t209_diskstats("nvme0n3")));
    }
    match t090_read_node("/dev/nvme0n3", 1024) {
        Ok(b) if b.len() == 1024 && b[0x1BE + 4] == 0xEE && b[510] == 0x55 && b[511] == 0xAA && &b[512..520] == b"EFI PART" => {}
        other => failures.push_str(&alloc::format!(" /dev/nvme0n3 no empieza por la MBR protectora y la cabecera GPT: {:?};", other.map(|v| v.len()))),
    }
    for (path, head) in [("/dev/nvme0n3p1", T105_GPT_P1_HEAD), ("/dev/nvme0n3p5", T105_GPT_P5_HEAD)] {
        match t090_read_node(path, 512) {
            Ok(b) if b.starts_with(head) => {}
            other => failures.push_str(&alloc::format!(" {} no empieza por su firma: {:?};", path, other.map(|v| v.len()))),
        }
    }
    for (path, tail, size) in [("/dev/nvme0n3p1", T105_GPT_P1_TAIL, T105_GPT_P1_BYTES), ("/dev/nvme0n3p5", T105_GPT_P5_TAIL, T105_GPT_P5_BYTES)] {
        let (found, read) = t090_find_in_node(path, tail);
        if !found || read != size {
            failures.push_str(&alloc::format!(" {}: firma de fin hallada={} tras {} bytes (se esperaba en el ultimo sector de {});", path, found, read, size));
        }
    }
    for (path, beyond, size) in [("/dev/nvme0n3p1", T105_GPT_P5_HEAD, T105_GPT_P1_BYTES), ("/dev/nvme0n3p5", T105_GPT_OUTSIDE, T105_GPT_P5_BYTES)] {
        let (found, read) = t090_find_in_node(path, beyond);
        if found || read != size {
            failures.push_str(&alloc::format!(" {}: lee {} bytes y ve lo de detras={} (se esperaba {} y nada mas);", path, read, found, size));
        }
    }
    if !failures.is_empty() { return Err(failures); }
    Ok(String::from("nvme0n3 259:32, nvme0n3p1 259:33 (1 MiB) y nvme0n3p5 259:37 (64 KiB), sin p2-p4 ni p6; cada una empieza y acaba donde dice su entrada"))
}

/// Linea de /proc/diskstats del disco `nombre`: (mayor, menor).
pub(crate) fn t209_diskstats(name: &str) -> Option<(u64, u64)> {
    read_text_file("/proc/diskstats").lines().find_map(|l| {
        let c: Vec<&str> = l.split_whitespace().collect();
        if c.get(2) == Some(&name) { Some((c.get(0)?.parse().ok()?, c.get(1)?.parse().ok()?)) } else { None }
    })
}

/// Contador `clave=N` de la linea «Traduccion a 512 B» de /proc/nvme.
fn t209_counter(key: &str) -> Option<u64> {
    let t = read_text_file("/proc/nvme");
    let l = t.lines().find(|l| l.starts_with("Traduccion a 512 B"))?;
    l.split_whitespace().find_map(|w| w.strip_prefix(key).and_then(|v| v.strip_prefix('=')).and_then(|v| v.parse().ok()))
}

/// Nombres de /dev con d_type DT_BLK.
fn t209_block_devs() -> Vec<String> {
    use portix_rt::syscall as sc;
    let mut buf = alloc::vec![0u8; 8192];
    let nb = sc::sys_getdents(b"/dev\0".as_ptr(), buf.as_mut_ptr(), buf.len());
    let mut v = Vec::new();
    let mut o = 0usize;
    while nb > 0 && o + 19 < nb as usize {
        let rl = u16::from_le_bytes([buf[o + 16], buf[o + 17]]) as usize;
        if rl == 0 { break; }
        let name: Vec<u8> = buf[o + 19..o + rl].iter().take_while(|&&b| b != 0).copied().collect();
        if buf[o + 18] == 6 { v.push(String::from_utf8_lossy(&name).into_owned()); }
        o += rl;
    }
    v
}

/// TEST 5012 (T-209): /dev/nvme0n1 (namespace 1, 512 B) y /dev/nvme0n2 con
/// su particion nvme0n2p1 (namespace 2, 4096 B, MBR en bloques de 4096) son
/// S_IFBLK de mayor 259 con menores fijos 0, 16 y 17; salen en getdents de
/// /dev y en /proc/diskstats; leer nvme0n1 da la firma del anfitrion por el
/// camino de bloques; el fstat de un descriptor da la misma identidad. Antes
/// el NVMe no era un disco del registro: ninguno de esos nodos existia.
pub(crate) fn t209_nodes() -> Result<String, String> {
    use portix_rt::syscall as sc;
    let mut failures = String::new();
    for (path, minor) in [("/dev/nvme0n1", 0u64), ("/dev/nvme0n2", 16), ("/dev/nvme0n2p1", 17)] {
        match t209_identity(path) {
            Ok((mode, ma, me)) if mode == 0o060000 && ma == 259 && me == minor => {}
            other => failures.push_str(&alloc::format!(" {}: {:?} (se esperaba S_IFBLK 259:{});", path, other, minor)),
        }
    }
    for path in ["/dev/nvme0n1p1", "/dev/nvme0n2p2"] {
        if portix_rt::fs::stat(path).is_ok() { failures.push_str(&alloc::format!(" {} existe y no hay esa particion;", path)); }
    }
    let fd = sc::sys_open(t090_cstr("/dev/nvme0n2p1").as_ptr(), 0);
    let mut st = portix_rt::fs::Stat::default();
    if fd < 0 || portix_rt::fs::fstat(fd as i32, &mut st).is_err() || st.st_rdev != (259 << 8) | 17 {
        failures.push_str(&alloc::format!(" fstat de /dev/nvme0n2p1 (fd {}) rdev {:#x};", fd, st.st_rdev));
    }
    if fd >= 0 { let _ = sc::sys_close(fd as i32); }
    for (name, minor) in [("nvme0n1", 0u64), ("nvme0n2", 16)] {
        if t209_diskstats(name) != Some((259, minor)) {
            failures.push_str(&alloc::format!(" /proc/diskstats {}: {:?} (se esperaba 259 {});", name, t209_diskstats(name), minor));
        }
    }
    let list = t209_block_devs();
    for n in ["nvme0n1", "nvme0n2", "nvme0n2p1"] {
        if !list.iter().any(|x| x == n) { failures.push_str(&alloc::format!(" getdents(/dev) sin {} como DT_BLK;", n)); }
    }
    match t090_read_node("/dev/nvme0n1", 512) {
        Ok(b) if b.len() == 512 && b.starts_with(b"PORTIX-NVME-SILICIO-LBA0") => {}
        other => failures.push_str(&alloc::format!(" /dev/nvme0n1 no lee la firma del bloque 0: {:?};", other.map(|v| v.len()))),
    }
    if !failures.is_empty() { return Err(failures); }
    Ok(String::from("nvme0n1 259:0, nvme0n2 259:16 y nvme0n2p1 259:17 son S_IFBLK, salen en /dev y en diskstats y nvme0n1 lee la firma del anfitrion"))
}

/// TEST 5013 (T-209): el namespace 2 tiene bloques de 4096 y la particion 1
/// una ext2 de bloques de 1 KiB, que Linux no monta (el bloque del sistema
/// de ficheros es menor que el del disco). Aqui monta: se lee hola.txt, se
/// escribe un fichero, umount2 lo vuelca (la marca esta en los sectores
/// crudos) y vuelve a montar por LABEL= y por UUID=; /proc/nvme cuenta las
/// lecturas parciales y las escrituras con lectura, modificacion y escritura.
pub(crate) fn t209_4k() -> Result<String, String> {
    let _ = portix_rt::fs::mkdir("/mnt", 0o755);
    for _ in 0..4 { if t090_umount(T209_POINT) != 0 { break; } }
    let _ = portix_rt::fs::mkdir(T209_POINT, 0o755);
    let nvme = read_text_file("/proc/nvme");
    if !nvme.lines().any(|l| l.trim_start().starts_with("nvme0n2") && l.contains("bloques de 4096 B")) {
        return Err(alloc::format!(" /proc/nvme no da el namespace 2 de 4096 B: {:?}", nvme.lines().filter(|l| l.contains("nvme0n")).collect::<Vec<_>>()));
    }
    let (Some(lp0), Some(rmw0)) = (t209_counter("lecturas_parciales"), t209_counter("escrituras_rmw")) else {
        return Err(String::from(" /proc/nvme sin la linea «Traduccion a 512 B»"));
    };
    let dev = "/dev/nvme0n2p1";
    let mut failures = String::new();
    let r = t090_mount(dev, T209_POINT, "ext2", 0);
    if r != 0 { return Err(alloc::format!(" mount({}) = {}; motivo: {}", dev, r, t090_reason().trim_end())); }
    let hello = alloc::format!("{}/arbol/hola.txt", T209_POINT);
    let got = read_text_file(&hello);
    if got != T209_HELLO { failures.push_str(&alloc::format!(" {} dice {:?};", hello, got)); }
    let written = alloc::format!("{}/escrito.txt", T209_POINT);
    if let Err(e) = portix_rt::fs::write(&written, T209_MARK.as_bytes()) { failures.push_str(&alloc::format!(" escribir {} = {};", written, e)); }
    let line = t090_line(T209_POINT).unwrap_or_default();
    if !line.contains(&alloc::format!(" - ext2 {} rw", dev)) { failures.push_str(&alloc::format!(" mountinfo: {:?};", line)); }
    let u = t090_umount(T209_POINT);
    if u != 0 { failures.push_str(&alloc::format!(" umount2 = {} ({});", u, t090_reason().trim_end())); }
    let (on_disk, nread) = t090_find_in_node(dev, T209_MARK.as_bytes());
    if !on_disk { failures.push_str(&alloc::format!(" la marca no esta en los {} bytes crudos de {} tras umount2;", nread, dev)); }
    for source in [String::from("LABEL=PORTIX_T209"), alloc::format!("UUID={}", T209_UUID)] {
        let r = t090_mount(&source, T209_POINT, "ext2", 0);
        if r != 0 { failures.push_str(&alloc::format!(" mount({}) = {} ({});", source, r, t090_reason().trim_end())); continue; }
        let l = t090_line(T209_POINT).unwrap_or_default();
        if !l.contains(&alloc::format!(" - ext2 {} ", dev)) { failures.push_str(&alloc::format!(" {}: mountinfo {:?};", source, l)); }
        let m = read_text_file(&written);
        if m != T209_MARK { failures.push_str(&alloc::format!(" {}: escrito.txt dice {:?};", source, m)); }
        if source.starts_with("UUID=") && portix_rt::fs::unlink(&written) != 0 { failures.push_str(&alloc::format!(" {}: unlink(escrito.txt) fallo;", source)); }
        if t090_umount(T209_POINT) != 0 { failures.push_str(&alloc::format!(" umount2 tras {} fallo;", source)); }
    }
    let (lp1, rmw1) = (t209_counter("lecturas_parciales").unwrap_or(0), t209_counter("escrituras_rmw").unwrap_or(0));
    if lp1 <= lp0 || rmw1 <= rmw0 {
        failures.push_str(&alloc::format!(" /proc/nvme no conto la traduccion: lecturas_parciales {}->{} escrituras_rmw {}->{};", lp0, lp1, rmw0, rmw1));
    }
    if !failures.is_empty() { for _ in 0..4 { if t090_umount(T209_POINT) != 0 { break; } } return Err(failures); }
    Ok(alloc::format!("{} (ext2 de 1 KiB, namespace de 4096 B) se monta por nodo, LABEL= y UUID=; lo escrito llega al disco; lecturas_parciales +{} escrituras_rmw +{}",
        dev, lp1 - lp0, rmw1 - rmw0))
}
// ── [T-105, lote 3] Sondas de las pruebas convertidas de llamadas al sistema ──
// Cada sonda devuelve un mapa de bits de fallos (0 = todo bien). Las que corren en
// un hijo pasan por `t165_in_child`, que da u32::MAX si el hijo no contesta.

const ARCH_SET_FS: i32 = 0x1002;
const ARCH_GET_FS: i32 = 0x1003;
const PARENT_TLS_MARK: u64 = 0x5450_4152_454E_5401;
const CHILD_TLS_MARK: u64 = 0x5450_4849_4A4F_5402;
const CLONE_TLS_MARK: u64 = 0x5450_434C_4F4E_5403;
const CLONE_SETTLS: u64 = 0x0008_0000;
const SIGCHLD: u64 = 17;

/// Bloque al que apunta FS_BASE en las pruebas 2839-2841: la primera palabra es la marca.
#[repr(C, align(64))]
struct TlsBlock([u64; 8]);

static mut PARENT_TLS: TlsBlock = TlsBlock([PARENT_TLS_MARK, 0, 0, 0, 0, 0, 0, 0]);
static mut CHILD_TLS: TlsBlock = TlsBlock([CHILD_TLS_MARK, 0, 0, 0, 0, 0, 0, 0]);
static mut CLONE_TLS: TlsBlock = TlsBlock([CLONE_TLS_MARK, 0, 0, 0, 0, 0, 0, 0]);

fn current_fs_base() -> u64 {
    let mut base: u64 = 0;
    let _ = portix_rt::syscall::sys_arch_prctl(ARCH_GET_FS, &mut base as *mut u64 as usize);
    base
}

/// Lee `%fs:0` solo si la base es la esperada (con otra, la lectura podria fallar).
fn fs_word_if_base_is(expected_base: u64) -> Option<u64> {
    if current_fs_base() != expected_base {
        return None;
    }
    let value: u64;
    // SAFETY: FS_BASE apunta a uno de los TlsBlock estaticos de este proceso
    // (comprobado justo arriba), legible y de 64 bytes; solo se lee su palabra 0.
    unsafe {
        core::arch::asm!("mov {}, qword ptr fs:[0]", out(reg) value, options(nostack, readonly, preserves_flags));
    }
    Some(value)
}

fn sleep_and_yield(rounds: u32) {
    let pause = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 4_000_000 };
    for _ in 0..rounds {
        let _ = portix_rt::syscall::sys_nanosleep(&pause, core::ptr::null_mut());
        let _ = portix_rt::syscall::sys_sched_yield();
    }
}

/// TEST 2839 y 2841, lado del hijo: hereda la base del padre, pone la suya y la conserva.
fn child_fs_base_probe() -> u32 {
    let mut failures = 0u32;
    if current_fs_base() != core::ptr::addr_of!(PARENT_TLS) as u64 { failures |= 1 << 4; }
    let own_base = core::ptr::addr_of!(CHILD_TLS) as u64;
    if portix_rt::syscall::sys_arch_prctl(ARCH_SET_FS, own_base as usize) != 0 {
        return failures | 1 << 5;
    }
    sleep_and_yield(5);
    match fs_word_if_base_is(own_base) {
        None => failures |= 1 << 6,
        Some(word) if word != CHILD_TLS_MARK => failures |= 1 << 7,
        Some(_) => {}
    }
    failures
}

/// TEST 2839 y 2841: devuelve (fallos de la base, fallos de la lectura por %fs).
pub(crate) fn fs_base_switch_probe() -> (u32, u32) {
    let saved_base = current_fs_base();
    let own_base = core::ptr::addr_of!(PARENT_TLS) as u64;
    if portix_rt::syscall::sys_arch_prctl(ARCH_SET_FS, own_base as usize) != 0 {
        return (1, 1);
    }
    let (mut switch_failures, mut deref_failures) = (0u32, 0u32);
    if fs_word_if_base_is(own_base) != Some(PARENT_TLS_MARK) { deref_failures |= 1 << 1; }
    let child = t165_in_child(child_fs_base_probe);
    if child == u32::MAX {
        switch_failures |= 1 << 2;
    } else {
        switch_failures |= child & 0x70;
        deref_failures |= child & 0x80;
    }
    sleep_and_yield(5);
    match fs_word_if_base_is(own_base) {
        None => switch_failures |= 1 << 3,
        Some(word) if word != PARENT_TLS_MARK => deref_failures |= 1 << 2,
        Some(_) => {}
    }
    let _ = portix_rt::syscall::sys_arch_prctl(ARCH_SET_FS, saved_base as usize);
    (switch_failures, deref_failures)
}

/// TEST 2840: clone(CLONE_SETTLS | SIGCHLD) sin pila nueva (como fork).
pub(crate) fn clone_settls_probe() -> u32 {
    let parent_base = current_fs_base();
    let tls = core::ptr::addr_of!(CLONE_TLS) as u64;
    let ret: i64;
    // SAFETY: clone sin pila nueva ni punteros de tid, como fork: el hijo sigue en
    // una copia de esta misma pila y sale con sys_exit sin volver de la funcion.
    unsafe {
        core::arch::asm!(
            "syscall",
            inout("rax") 56u64 => ret,
            in("rdi") CLONE_SETTLS | SIGCHLD,
            in("rsi") 0u64,
            in("rdx") 0u64,
            in("r10") 0u64,
            in("r8") tls,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack)
        );
    }
    if ret == 0 {
        let code = match fs_word_if_base_is(tls) {
            None => 1,
            Some(word) if word != CLONE_TLS_MARK => 2,
            Some(_) => 0,
        };
        portix_rt::syscall::sys_exit(code);
    }
    if ret < 0 {
        return 1 << 4;
    }
    let mut failures = 0u32;
    let mut status = 0i32;
    if portix_rt::waitpid(ret as i32, &mut status, 0) != ret {
        failures |= 1 << 5;
    } else if portix_rt::wifsignaled(status) {
        failures |= 1 << 6;
    } else {
        failures |= (portix_rt::wexitstatus(status) as u32) & 0b11;
    }
    if current_fs_base() != parent_base { failures |= 1 << 7; }
    failures
}

/// Pagina de datos que el padre escribe antes del fork (TEST 2743).
#[repr(C, align(4096))]
struct KernelWritePage([u8; 4096]);

static mut KERNEL_WRITE_PAGE: KernelWritePage = KernelWritePage([0x11; 4096]);
const KERNEL_WRITE_LEN: usize = 256;

/// TEST 2743, lado del hijo: la primera escritura en la pagina es la del nucleo.
fn child_kernel_write_probe() -> u32 {
    use portix_rt::syscall as sc;
    let fd = sc::sys_open(b"/dev/zero\0".as_ptr(), 0);
    if fd < 0 { return 1 << 1; }
    let page = core::ptr::addr_of_mut!(KERNEL_WRITE_PAGE) as *mut u8;
    let n = sc::sys_read(fd as i32, page, KERNEL_WRITE_LEN);
    let _ = sc::sys_close(fd as i32);
    let mut failures = 0u32;
    if n != KERNEL_WRITE_LEN as i64 { failures |= 1 << 2; }
    // SAFETY: lectura dentro de la pagina estatica de 4096 bytes.
    if (0..KERNEL_WRITE_LEN).any(|i| unsafe { core::ptr::read_volatile(page.add(i)) } != 0) { failures |= 1 << 3; }
    failures
}

pub(crate) fn kernel_write_cow_probe() -> u32 {
    let page = core::ptr::addr_of_mut!(KERNEL_WRITE_PAGE) as *mut u8;
    // La pagina queda presente y escrita por el padre antes del fork.
    // SAFETY: escrituras dentro de la pagina estatica de 4096 bytes.
    for i in 0..4096 { unsafe { core::ptr::write_volatile(page.add(i), 0x11) } }
    let child = t165_in_child(child_kernel_write_probe);
    let mut failures = if child == u32::MAX { 1 } else { child };
    // SAFETY: lectura dentro de la pagina estatica de 4096 bytes.
    if (0..4096).any(|i| unsafe { core::ptr::read_volatile(page.add(i)) } != 0x11) { failures |= 1 << 4; }
    failures
}

/// TEST 2823: SO_PEERCRED de un socketpair AF_UNIX del propio proceso.
pub(crate) fn peercred_socketpair_probe() -> u32 {
    use portix_rt::syscall as sc;
    #[repr(C)]
    struct Ucred { pid: i32, uid: u32, gid: u32 }
    let mut pair = [-1i32; 2];
    if sc::sys_socketpair(1, 1, 0, pair.as_mut_ptr()) != 0 { return 1; }
    let mut cred = Ucred { pid: -1, uid: u32::MAX, gid: u32::MAX };
    let mut len: u32 = 64;
    let ret = sc::sys_getsockopt(pair[1], 1, 17, &mut cred as *mut Ucred as *mut u8, &mut len);
    let mut failures = 0u32;
    if ret != 0 { failures |= 1 << 1; }
    if len != 12 { failures |= 1 << 2; }
    if cred.pid as u64 != sc::sys_getpid() { failures |= 1 << 3; }
    if cred.uid as u64 != sc::sys_getuid() || cred.gid as u64 != sc::sys_getgid() { failures |= 1 << 4; }
    let _ = sc::sys_close(pair[0]);
    let _ = sc::sys_close(pair[1]);
    failures
}

pub(crate) const TCGETS: u64 = 0x5401;
pub(crate) const TCSETS: u64 = 0x5402;
pub(crate) const TIOCGPTN: u64 = 0x8004_5430;
pub(crate) const TIOCSPTLCK: u64 = 0x4004_5431;
pub(crate) const TERMIOS_SIZE: usize = 36;
const TERMIOS_LFLAG: usize = 12;
const TERMIOS_CC: usize = 17;
const CC_VTIME: usize = 5;
const CC_VMIN: usize = 6;
const CC_VERASE: usize = 2;
pub(crate) const LFLAG_ICANON: u32 = 0o2;
pub(crate) const LFLAG_ECHO: u32 = 0o10;
pub(crate) const ERASE_BYTE: u8 = 0x7F;
const POLLIN: i16 = 1;

pub(crate) fn is_readable(fd: i32) -> bool {
    let mut entry = portix_rt::syscall::PollFd { fd, events: POLLIN, revents: 0 };
    portix_rt::syscall::sys_poll(&mut entry, 1, 0) > 0 && entry.revents & POLLIN != 0
}

/// Lee lo que haya sin bloquear: 0 si poll no lo da por legible.
pub(crate) fn read_ready(fd: i32, buf: &mut [u8]) -> usize {
    if !is_readable(fd) { return 0; }
    let n = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), buf.len());
    if n > 0 { n as usize } else { 0 }
}

pub(crate) fn write_bytes(fd: i32, bytes: &[u8]) {
    let _ = portix_rt::syscall::sys_write(fd, bytes.as_ptr(), bytes.len());
}

/// Pone y quita bits de c_lflag, con VERASE = DEL, VMIN = 1 y VTIME = 0.
pub(crate) fn set_line_mode(slave: i32, base: &[u8; TERMIOS_SIZE], set: u32, clear: u32) -> bool {
    let mut termios = *base;
    let mut lflag = u32::from_le_bytes([termios[12], termios[13], termios[14], termios[15]]);
    lflag = (lflag | set) & !clear;
    termios[TERMIOS_LFLAG..TERMIOS_LFLAG + 4].copy_from_slice(&lflag.to_le_bytes());
    termios[TERMIOS_CC + CC_VERASE] = ERASE_BYTE;
    termios[TERMIOS_CC + CC_VMIN] = 1;
    termios[TERMIOS_CC + CC_VTIME] = 0;
    portix_rt::syscall::sys_ioctl(slave, TCSETS, termios.as_ptr() as usize) == 0
}

pub(crate) fn drain(fd: i32) {
    let mut scratch = [0u8; 64];
    for _ in 0..16 { if read_ready(fd, &mut scratch) == 0 { break; } }
}
