//! strace — Traza las llamadas al sistema de una orden con el trazador del
//! núcleo (`/proc/syscalls`).
//!
//! [2.2.0] Antes imprimía siempre la misma traza inventada (`brk`,
//! `arch_prctl`, «Hello from Portix!»…) fuera cual fuera la orden. Ahora:
//! vacía y activa el trazador, ejecuta la orden, lo apaga y lista las llamadas
//! de ese proceso que quedan en el anillo del núcleo (512 entradas). El
//! núcleo sólo guarda el primer argumento de cada llamada, su retorno y su
//! coste; eso es lo que se muestra. Los procesos hijos de la orden no se
//! siguen.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use portix_rt::fs;
use portix_rt::println;
use portix_rt::syscall::{sys_close, sys_execve, sys_fork, sys_open, sys_waitpid};

const NODE: &str = "/proc/syscalls";

fn arg(argv: *const *const u8, i: usize) -> &'static str {
    unsafe {
        let p = *argv.add(i);
        if p.is_null() {
            return "";
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        core::str::from_utf8(core::slice::from_raw_parts(p, n)).unwrap_or("")
    }
}

/// Escribe una orden de control en `/proc/syscalls`.
fn control(order: &str) -> bool {
    match fs::File::open(NODE, 1) {
        Ok(f) => f.write(order.as_bytes()).is_ok(),
        Err(_) => false,
    }
}

fn exists(path: &str) -> bool {
    let mut c = Vec::from(path.as_bytes());
    c.push(0);
    let fd = sys_open(c.as_ptr(), 0);
    if fd >= 0 {
        sys_close(fd as i32);
        true
    } else {
        false
    }
}

/// Ruta del ejecutable: tal cual si lleva «/»; si no, se busca como hace el shell.
fn resolve(order: &str) -> Option<String> {
    if order.contains('/') {
        return if exists(order) { Some(String::from(order)) } else { None };
    }
    for dir in ["/bin", "/usr/bin", "/portix/bin", "/usr/local/bin", "/sbin", "/usr/sbin"] {
        let r = format!("{}/{}", dir, order);
        if exists(&r) {
            return Some(r);
        }
    }
    None
}

fn usage() {
    println!("Uso: strace <orden> [argumentos...]");
    println!("  Ejecuta la orden con el trazador de llamadas al sistema del nucleo y");
    println!("  muestra las suyas: nombre, primer argumento, retorno y coste.");
    println!("  No sigue a los hijos de la orden; el anillo guarda las ultimas 512.");
}

#[no_mangle]
pub fn main(argc: usize, argv: *const *const u8) -> i32 {
    if argc < 2 || argv.is_null() {
        println!("strace: falta la orden a ejecutar (strace --help)");
        return 1;
    }
    match arg(argv, 1) {
        "--help" | "-h" => {
            usage();
            return 0;
        }
        "--version" | "-V" => {
            println!("strace de Portix {} (trazador del nucleo, /proc/syscalls)", portix_rt::PORTIX_VERSION);
            return 0;
        }
        _ => {}
    }

    let order = arg(argv, 1);
    let path = match resolve(order) {
        Some(r) => r,
        None => {
            println!("strace: {}: no se encuentra el ejecutable", order);
            return 127;
        }
    };

    // Argumentos y entorno del hijo (cadenas con NUL; los Vec no se mueven).
    let mut args: Vec<Vec<u8>> = Vec::new();
    for i in 1..argc {
        let mut v = Vec::from(arg(argv, i).as_bytes());
        v.push(0);
        args.push(v);
    }
    let mut child_argv: Vec<*const u8> = args.iter().map(|v| v.as_ptr()).collect();
    child_argv.push(core::ptr::null());
    let env: Vec<Vec<u8>> = portix_rt::env::environ()
        .map(|kv| {
            let mut v = Vec::from(kv.as_bytes());
            v.push(0);
            v
        })
        .collect();
    let mut child_envp: Vec<*const u8> = env.iter().map(|v| v.as_ptr()).collect();
    child_envp.push(core::ptr::null());
    let mut path_c = Vec::from(path.as_bytes());
    path_c.push(0);

    if !control("clear") || !control("on") {
        println!("strace: no se puede controlar el trazador ({})", NODE);
        return 1;
    }

    let pid = sys_fork();
    if pid < 0 {
        let _ = control("off");
        println!("strace: fork fallo ({})", pid);
        return 1;
    }
    if pid == 0 {
        let r = sys_execve(path_c.as_ptr(), child_argv.as_ptr() as *const u8, child_envp.as_ptr() as *const u8);
        println!("strace: execve {} fallo ({})", path, r);
        portix_rt::syscall::sys_exit(127);
    }

    let mut state: i32 = 0;
    let w = sys_waitpid(pid as i32, &mut state as *mut i32, 0);
    let _ = control("off");

    let _ = control(&format!("pid {}", pid));
    let report = fs::read(NODE).ok();
    let _ = control("pid 0");

    let report = match report {
        Some(b) => b,
        None => {
            println!("strace: no se pudo leer {}", NODE);
            return 1;
        }
    };
    let text = core::str::from_utf8(&report).unwrap_or("");

    // Tabla del informe: «seq pid abi syscall arg0 ciclos ns ret».
    let mut in_table = false;
    let mut n = 0usize;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with("(el anillo se ha llenado") {
            println!("strace: {}", l.trim_matches(|c| c == '(' || c == ')'));
            continue;
        }
        if l.starts_with("seq") && l.contains("syscall") {
            in_table = true;
            continue;
        }
        if !in_table {
            continue;
        }
        if l.is_empty() {
            break;
        }
        let c: Vec<&str> = l.split_whitespace().collect();
        if c.len() < 8 {
            continue;
        }
        let (abi, name, arg0, ns, ret) = (c[2], c[3], c[4], c[6], c[7]);
        let mark = if abi == "Portix" { " [portix]" } else { "" };
        println!("{}({}, ...) = {}  <{} ns>{}", name, arg0, ret, ns, mark);
        n += 1;
    }
    if n == 0 {
        println!("strace: el trazador no registro llamadas del pid {}", pid);
    }

    if w < 0 {
        println!("+++ waitpid fallo ({}) +++", w);
        return 1;
    }
    if portix_rt::wifexited(state) {
        let code = portix_rt::wexitstatus(state);
        println!("+++ exited with {} +++", code);
        code
    } else {
        let s = portix_rt::wtermsig(state);
        println!("+++ killed by signal {} +++", s);
        128 + s
    }
}
