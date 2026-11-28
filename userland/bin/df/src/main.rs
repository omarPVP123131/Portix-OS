#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use portix_rt::{println, statvfs, syscall::Statvfs, File, O_RDONLY};

/// Montajes reales de /proc/mounts: (origen, punto). Hasta 2.0.0 `df`
/// imprimía `/dev/ata0` fijo, cifras inventadas si statvfs fallaba y una
/// línea de /tmp con números constantes.
fn montajes() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(f) = File::open("/proc/mounts", O_RDONLY) else { return out; };
    let mut datos = Vec::new();
    let mut buf = [0u8; 1024];
    while let Ok(n) = f.read(&mut buf) {
        if n == 0 { break; }
        datos.extend_from_slice(&buf[..n]);
    }
    let texto = core::str::from_utf8(&datos).unwrap_or("");
    for l in texto.lines() {
        let mut c = l.split(' ');
        if let (Some(o), Some(p), Some(t)) = (c.next(), c.next(), c.next()) {
            if t == "proc" || t == "devtmpfs" { continue; }
            out.push((String::from(o), String::from(p)));
        }
    }
    out
}

#[no_mangle]
pub fn main(_argc: usize, _argv: *const *const u8) -> i32 {
    println!("Filesystem     1K-blocks      Used Available Use% Mounted on");
    let mut lista = montajes();
    if lista.is_empty() {
        lista.push((String::from("/"), String::from("/")));
    }
    let mut rc = 0;
    for (origen, punto) in lista {
        let mut st = Statvfs::default();
        if statvfs(&punto, &mut st).is_ok() && st.f_blocks > 0 {
            let bsize = if st.f_frsize > 0 { st.f_frsize } else { 4096 } as u64;
            let total_kb = (st.f_blocks * bsize) / 1024;
            let free_kb = (st.f_bavail * bsize) / 1024;
            let used_kb = total_kb.saturating_sub((st.f_bfree * bsize) / 1024);
            let pct = if total_kb > 0 { (used_kb * 100 + total_kb - 1) / total_kb } else { 0 };
            println!("{:<14} {:>10} {:>9} {:>9} {:>3}% {}", origen, total_kb, used_kb, free_kb, pct, punto);
        } else if punto == "/" {
            println!("df: /: no se pudo consultar el sistema de ficheros");
            rc = 1;
        }
    }
    rc
}
