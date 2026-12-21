#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use portix_rt::{println, stat, statvfs, syscall::Statvfs, File, O_RDONLY};

/// Montajes reales de /proc/mounts: (origen, punto). Hasta 2.0.0 `df`
/// imprimía `/dev/ata0` fijo, cifras inventadas si statvfs fallaba y una
/// línea de /tmp con números constantes.
fn mounts() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(f) = File::open("/proc/mounts", O_RDONLY) else { return out; };
    let mut data = Vec::new();
    let mut buf = [0u8; 1024];
    while let Ok(n) = f.read(&mut buf) {
        if n == 0 { break; }
        data.extend_from_slice(&buf[..n]);
    }
    let text = core::str::from_utf8(&data).unwrap_or("");
    for l in text.lines() {
        let mut c = l.split(' ');
        if let (Some(o), Some(p), Some(t)) = (c.next(), c.next(), c.next()) {
            if t == "proc" || t == "devtmpfs" { continue; }
            out.push((String::from(o), String::from(p)));
        }
    }
    out
}

/// Argumento `idx` de argv como &str (vacío si no es UTF-8).
fn arg<'a>(argv: *const *const u8, idx: usize) -> &'a str {
    let p = unsafe { *argv.add(idx) };
    if p.is_null() { return ""; }
    let mut n = 0;
    while unsafe { *p.add(n) } != 0 { n += 1; }
    core::str::from_utf8(unsafe { core::slice::from_raw_parts(p, n) }).unwrap_or("")
}

/// Montaje que corresponde a `que`, como GNU df: si es el origen de un montaje
/// (`/dev/ram0`), ese; si no, el punto de montaje más largo que contiene la ruta.
fn find(list: &[(String, String)], what: &str) -> Option<(String, String)> {
    if let Some(m) = list.iter().find(|(o, _)| o == what) {
        return Some(m.clone());
    }
    let mut best: Option<&(String, String)> = None;
    for m in list {
        let p = m.1.as_str();
        let contains = p == "/" || what == p
            || (what.starts_with(p) && what.as_bytes().get(p.len()) == Some(&b'/'));
        if contains && best.map_or(true, |b| p.len() > b.1.len()) {
            best = Some(m);
        }
    }
    best.cloned()
}

fn print_row(source: &str, point: &str) -> bool {
    let mut st = Statvfs::default();
    if statvfs(point, &mut st).is_ok() && st.f_blocks > 0 {
        let bsize = if st.f_frsize > 0 { st.f_frsize } else { 4096 } as u64;
        let total_kb = (st.f_blocks * bsize) / 1024;
        let free_kb = (st.f_bavail * bsize) / 1024;
        let used_kb = total_kb.saturating_sub((st.f_bfree * bsize) / 1024);
        let pct = if total_kb > 0 { (used_kb * 100 + total_kb - 1) / total_kb } else { 0 };
        println!("{:<14} {:>10} {:>9} {:>9} {:>3}% {}", source, total_kb, used_kb, free_kb, pct, point);
        true
    } else {
        false
    }
}

#[no_mangle]
pub fn main(argc: usize, argv: *const *const u8) -> i32 {
    let mut list = mounts();
    if list.is_empty() {
        list.push((String::from("/"), String::from("/")));
    }
    let requested: Vec<&str> = if argv.is_null() { Vec::new() } else {
        (1..argc).map(|i| arg(argv, i)).filter(|a| !a.is_empty() && !a.starts_with('-')).collect()
    };
    println!("Filesystem     1K-blocks      Used Available Use% Mounted on");
    let mut rc = 0;
    if requested.is_empty() {
        for (source, point) in &list {
            if !print_row(source, point) && point == "/" {
                println!("df: /: no se pudo consultar el sistema de ficheros");
                rc = 1;
            }
        }
        return rc;
    }
    for what in requested {
        let is_source = list.iter().any(|(o, _)| o == what);
        if !is_source && stat(what).is_err() {
            println!("df: {}: No existe el fichero o el directorio", what);
            rc = 1;
            continue;
        }
        // Un dispositivo que no es origen de ningún montaje no se atribuye a
        // /dev (devtmpfs no tiene cifras): se dice que no está montado.
        let m = find(&list, what);
        let es_disp = what.starts_with("/dev/")
            && !is_source
            && m.as_ref().map_or(true, |(_, p)| p == "/");
        if es_disp {
            println!("df: {}: el dispositivo no esta montado", what);
            rc = 1;
            continue;
        }
        match m {
            Some((source, point)) if print_row(&source, &point) => {}
            _ => {
                println!("df: {}: no se pudo consultar el sistema de ficheros", what);
                rc = 1;
            }
        }
    }
    rc
}
