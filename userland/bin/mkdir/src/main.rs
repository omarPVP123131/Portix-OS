#![no_std]
#![no_main]

use portix_rt::{mkdir, println};

// [Defecto 1] mkdir POSIX: interpreta -p, -m MODO y --, acepta varias rutas y
// no da por creado nada que no lo esté. Compatibilidad conservada: sin
// operandos crea "testdir" (comportamiento histórico que la suite ELF espera).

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
        while *ptr.add(len) != 0 {
            len += 1;
        }
        core::str::from_utf8(core::slice::from_raw_parts(ptr, len)).ok()
    }
}

fn parse_octal(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 4 {
        return None;
    }
    let mut v: u32 = 0;
    for b in s.bytes() {
        if !(b'0'..=b'7').contains(&b) {
            return None;
        }
        v = v * 8 + (b - b'0') as u32;
    }
    Some(v)
}

// mkdir -p: crea cada componente del camino; EEXIST (-17) se tolera.
fn mkdir_p(path: &str, mode: u32) -> i64 {
    let bytes = path.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'/' && i > 0 {
            if let Ok(pref) = core::str::from_utf8(&bytes[..i]) {
                let r = mkdir(pref, mode | 0o300); // padres siempre con w+x para poder descender
                if r < 0 && r != -17 {
                    return r;
                }
            }
        }
        i += 1;
    }
    let r = mkdir(path, mode);
    if r < 0 && r != -17 {
        return r;
    }
    0
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let mut parents = false;
    let mut mode: u32 = 0o777;
    let mut end_opts = false;
    let mut n_paths = 0;
    let mut rc = 0;

    let mut i = 1;
    while i < argc {
        let s = match arg_str(i, argc, argv) {
            Some(s) => s,
            None => break,
        };
        if !end_opts && s == "--" {
            end_opts = true;
        } else if !end_opts && s.len() > 1 && s.as_bytes()[0] == b'-' {
            let chars = s.as_bytes();
            let mut k = 1;
            while k < chars.len() {
                match chars[k] {
                    b'p' => parents = true,
                    b'm' => {
                        // -m MODO (argumento siguiente) o -mMODO (pegado), octal
                        let rest = &s[k + 2..];
                        let m = if !rest.is_empty() {
                            parse_octal(rest)
                        } else {
                            i += 1;
                            arg_str(i, argc, argv).and_then(parse_octal)
                        };
                        match m {
                            Some(v) => {
                                mode = v;
                                k = chars.len(); // -m consume el resto del grupo
                                continue;
                            }
                            None => {
                                println!("mkdir: modo invalido");
                                return 1;
                            }
                        }
                    }
                    _ => {
                        println!("mkdir: opcion no reconocida '-{}'", chars[k] as char);
                        return 1;
                    }
                }
                k += 1;
            }
        } else {
            n_paths += 1;
            let r = if parents {
                mkdir_p(s, mode)
            } else {
                mkdir(s, mode)
            };
            if r < 0 {
                println!("mkdir: no se pudo crear el directorio '{}': errno {}", s, -r);
                rc = 1;
            }
        }
        i += 1;
    }

    // Compatibilidad histórica: sin operandos, crea "testdir" (la prueba ELF
    // "run mkdir" espera "creado con exito").
    if n_paths == 0 {
        let target = "testdir";
        println!("[MKDIR] Creando directorio '{}'...", target);
        let ret = mkdir(target, mode);
        if ret < 0 {
            println!("mkdir: fallo al crear directorio '{}' (err={})", target, ret);
            return 1;
        }
        println!("[MKDIR] Directorio '{}' creado con exito!", target);
        return 0;
    }
    rc
}
