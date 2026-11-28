#![no_std]
#![no_main]

use portix_rt::{println, File, O_RDONLY};

/// Copia `fd` a la salida estándar tal cual, byte a byte: binarios incluidos.
/// (Hasta 2.0.0 cada bloque de 512 bytes pasaba por `from_utf8` y los que no
/// eran UTF-8 válido se descartaban: `cat bash > copia` daba un fichero roto.)
fn volcar(fd: i32) -> bool {
    let mut buf = [0u8; 4096];
    loop {
        let n = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), buf.len());
        if n == 0 { return true; }
        if n < 0 { return false; }
        let mut off = 0usize;
        while off < n as usize {
            let w = portix_rt::syscall::sys_write(1, buf[off..].as_ptr(), n as usize - off);
            if w <= 0 { return false; }
            off += w as usize;
        }
    }
}

fn arg<'a>(argv: *const *const u8, i: usize) -> Option<&'a str> {
    unsafe {
        let ptr = *argv.add(i);
        if ptr.is_null() { return None; }
        let mut len = 0;
        while *ptr.add(len) != 0 { len += 1; }
        core::str::from_utf8(core::slice::from_raw_parts(ptr, len)).ok()
    }
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    // POSIX: sin argumentos (o con "-") copia la entrada estándar; con varios
    // ficheros los concatena en orden.
    if argc < 2 {
        return if volcar(0) { 0 } else { 1 };
    }
    let mut rc = 0;
    for i in 1..argc as usize {
        let Some(path) = arg(argv, i) else { rc = 1; continue; };
        if path == "-" || path.is_empty() {
            if !volcar(0) { rc = 1; }
            continue;
        }
        match File::open(path, O_RDONLY) {
            Ok(f) => {
                if !volcar(f.fd) {
                    println!("cat: error leyendo '{}'", path);
                    rc = 1;
                }
            }
            Err(e) => {
                println!("cat: no se pudo abrir '{}' (err={})", path, e);
                rc = 1;
            }
        }
    }
    rc
}
