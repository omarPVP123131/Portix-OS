#![no_std]
#![no_main]

extern crate alloc;

use portix_rt::{print, println};

// [Defecto 9/1] ls acepta opciones (-l, -a, ...) y rutas: las opciones se
// ignoran (formato único) y la primera ruta no-opción es la que se lista.
// Antes argv[1] era SIEMPRE la ruta: `ls -l /tmp` intentaba listar "-l".

fn arg_str<'a>(i: i32, argc: i32, argv: *const *const u8) -> Option<&'a str> {
    if i >= argc {
        return None;
    }
    unsafe {
        let ptr = *argv.offset(i as isize);
        if ptr.is_null() {
            return None;
        }
        let mut len = 0;
        while *ptr.add(len) != 0 && len < 127 {
            len += 1;
        }
        core::str::from_utf8(core::slice::from_raw_parts(ptr, len)).ok()
    }
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let mut path_buf = [0u8; 128];
    let mut path_len = 0usize;
    let mut end_opts = false;
    for i in 1..argc {
        let s = match arg_str(i, argc, argv) {
            Some(s) => s,
            None => break,
        };
        if !end_opts && s == "--" {
            end_opts = true;
            continue;
        }
        if !end_opts && s.len() > 1 && s.as_bytes()[0] == b'-' {
            continue; // opciones (-l, -a, ...) ignoradas: formato único
        }
        if path_len == 0 {
            let b = s.as_bytes();
            let l = b.len().min(127);
            path_buf[..l].copy_from_slice(&b[..l]);
            path_buf[l] = 0;
            path_len = l + 1;
            break;
        }
    }
    // [2.1.1] Sin ruta se lista el directorio actual, como en cualquier ls
    // (antes "/": `run ls` en /home/user enseñaba la raíz).
    let path: &[u8] = if path_len == 0 {
        b".\0"
    } else {
        &path_buf[..path_len]
    };

    // [2.1.1] getdents nativo no tiene desplazamiento y corta en silencio cuando
    // el búfer se llena (antes 2 KiB: /usr/bin salía a medias). Se dobla el
    // búfer mientras no quepa con holgura una entrada más (máx. 512 B).
    let mut cap = 16 * 1024usize;
    let (buf, n) = loop {
        let mut buf = alloc::vec![0u8; cap];
        let ret = portix_rt::syscall::sys_getdents(path.as_ptr(), buf.as_mut_ptr(), buf.len());
        if ret < 0 {
            println!("ls: fallo al listar directorio (errno {})", -ret);
            return 1;
        }
        let n = ret as usize;
        if n + 512 <= cap || cap >= 4 * 1024 * 1024 {
            break (buf, n);
        }
        cap *= 2;
    };
    if n == 0 {
        println!("(directorio vacio)");
        return 0;
    }

    let mut pos = 0usize;
    while pos + 19 < n {
        let d_reclen = u16::from_le_bytes([buf[pos + 16], buf[pos + 17]]) as usize;
        if d_reclen == 0 || pos + d_reclen > n {
            break;
        }
        let d_type = buf[pos + 18];
        let name_bytes = &buf[pos + 19..pos + d_reclen];
        let name_len = name_bytes.iter().position(|&b| b == 0).unwrap_or(name_bytes.len());
        if let Ok(name) = core::str::from_utf8(&name_bytes[..name_len]) {
            if !name.is_empty() {
                if d_type == 2 {
                    print!("{}/  ", name);
                } else {
                    print!("{}  ", name);
                }
            }
        }
        pos += d_reclen;
    }
    println!();
    0
}
