//! uname — Datos del sistema, leídos del núcleo con la llamada uname.
//!
//! [2.2.0] Antes imprimía siempre «Portix <versión fija> x86_64 GNU/Portix (100% Rust
//! Bare-Metal)»: versión escrita a mano (se quedaba vieja) y un «GNU/Portix»
//! que no corresponde (el userland nativo no es GNU). Ahora lee `sys_uname` y
//! acepta las opciones de Linux: -a -s -n -r -v -m -o.
#![no_std]
#![no_main]

use portix_rt::println;
use portix_rt::syscall::{sys_uname, UtsName};

fn campo(b: &[u8; 65]) -> &str {
    let n = b.iter().position(|&c| c == 0).unwrap_or(65);
    core::str::from_utf8(&b[..n]).unwrap_or("?")
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let mut uts = UtsName { sysname: [0; 65], nodename: [0; 65], release: [0; 65], version: [0; 65], machine: [0; 65], domainname: [0; 65] };
    let r = sys_uname(&mut uts);
    if r < 0 {
        println!("uname: la llamada uname fallo (error {})", r);
        return 1;
    }
    // Orden de Linux: s n r v m o
    let mut sel = [false; 6];
    for i in 1..argc as usize {
        let a = unsafe { *argv.add(i) };
        if a.is_null() { break; }
        let mut len = 0;
        while unsafe { *a.add(len) } != 0 { len += 1; }
        let arg = unsafe { core::slice::from_raw_parts(a, len) };
        match arg {
            b"--version" => { println!("uname de Portix {}", portix_rt::PORTIX_VERSION); return 0; }
            b"--help" => { println!("Uso: uname [-asnrvmo]"); return 0; }
            b"--all" => sel = [true; 6],
            _ if arg.len() > 1 && arg[0] == b'-' => {
                for &c in &arg[1..] {
                    match c {
                        b'a' => sel = [true; 6],
                        b's' => sel[0] = true,
                        b'n' => sel[1] = true,
                        b'r' => sel[2] = true,
                        b'v' => sel[3] = true,
                        b'm' | b'p' | b'i' => sel[4] = true,
                        b'o' => sel[5] = true,
                        _ => { println!("uname: opcion no valida -- '{}'", c as char); return 1; }
                    }
                }
            }
            _ => { println!("uname: operando extra"); return 1; }
        }
    }
    if !sel.iter().any(|&x| x) { sel[0] = true; }
    let partes = [campo(&uts.sysname), campo(&uts.nodename), campo(&uts.release), campo(&uts.version), campo(&uts.machine), "Portix"];
    let mut primero = true;
    for (k, p) in partes.iter().enumerate() {
        if !sel[k] { continue; }
        if !primero { portix_rt::print!(" "); }
        portix_rt::print!("{}", p);
        primero = false;
    }
    println!("");
    0
}
