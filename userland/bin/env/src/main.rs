#![no_std]
#![no_main]

//! `env`: muestra el entorno heredado o ejecuta un programa con un entorno
//! modificado. No inventa variables: las entradas provienen de `envp`.

extern crate alloc;

use alloc::{string::{String, ToString}, vec::Vec};
use portix_rt::println;

fn cadenas(argv: *const *const u8, argc: usize) -> Option<Vec<String>> {
    if argv.is_null() {
        return Some(Vec::new());
    }
    let mut args = Vec::new();
    for i in 0..argc {
        let ptr = unsafe { *argv.add(i) };
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while unsafe { *ptr.add(len) } != 0 {
            len += 1;
            if len > 131_072 {
                return None;
            }
        }
        let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
        args.push(core::str::from_utf8(bytes).ok()?.to_string());
    }
    Some(args)
}

fn quitar(entorno: &mut Vec<String>, nombre: &str) {
    entorno.retain(|entrada| {
        entrada.split_once('=').map(|(k, _)| k) != Some(nombre)
    });
}

fn valor<'a>(entorno: &'a [String], nombre: &str) -> Option<&'a str> {
    entorno.iter().find_map(|entrada| {
        let (k, v) = entrada.split_once('=')?;
        (k == nombre).then_some(v)
    })
}

fn nul(texto: &str) -> Vec<u8> {
    let mut bytes = texto.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn ejecutar(comando: &str, args: &[String], entorno: &[String]) -> i32 {
    let argv_storage: Vec<Vec<u8>> = args.iter().map(|arg| nul(arg)).collect();
    let mut argv: Vec<*const u8> = argv_storage.iter().map(|arg| arg.as_ptr()).collect();
    argv.push(core::ptr::null());

    let env_storage: Vec<Vec<u8>> = entorno.iter().map(|entrada| nul(entrada)).collect();
    let mut envp: Vec<*const u8> = env_storage.iter().map(|entrada| entrada.as_ptr()).collect();
    envp.push(core::ptr::null());

    let mut candidatos = Vec::new();
    if comando.contains('/') {
        candidatos.push(comando.to_string());
    } else {
        let path = valor(entorno, "PATH").unwrap_or("/bin:/usr/bin");
        for directorio in path.split(':') {
            let directorio = if directorio.is_empty() { "." } else { directorio };
            let mut ruta = String::from(directorio);
            if !ruta.ends_with('/') {
                ruta.push('/');
            }
            ruta.push_str(comando);
            candidatos.push(ruta);
        }
    }

    let mut ultimo_error = -2i64; // ENOENT
    for ruta in candidatos {
        let ruta_nul = nul(&ruta);
        let resultado = portix_rt::syscall::sys_execve(
            ruta_nul.as_ptr(),
            argv.as_ptr() as *const u8,
            envp.as_ptr() as *const u8,
        );
        if resultado == -2 || resultado == -20 { // ENOENT / ENOTDIR: probar PATH
            ultimo_error = resultado;
            continue;
        }
        // execve solo regresa si falló.
        println!("env: '{}': error {}", comando, -resultado);
        return 126;
    }
    println!("env: '{}': no se encontró el programa (error {})", comando, -ultimo_error);
    127
}

#[no_mangle]
pub fn main(argc: usize, argv: *const *const u8, envp: *const *const u8) -> i32 {
    portix_rt::set_environ(envp);
    let args = match cadenas(argv, argc) {
        Some(args) => args,
        None => {
            println!("env: argumentos inválidos");
            return 125;
        }
    };

    let mut entorno: Vec<String> = portix_rt::environ()
        .filter(|entrada| entrada.contains('='))
        .map(String::from)
        .collect();

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--" => {
                i += 1;
                break;
            }
            "-i" | "--ignore-environment" | "-" => {
                entorno.clear();
                i += 1;
            }
            "-u" | "--unset" => {
                if i + 1 >= args.len() {
                    println!("env: la opción {} requiere un nombre", args[i]);
                    return 125;
                }
                quitar(&mut entorno, &args[i + 1]);
                i += 2;
            }
            "--help" => {
                println!("Uso: env [-i] [-u NOMBRE]... [NOMBRE=VALOR]... [PROGRAMA [ARG]...]");
                println!("Sin PROGRAMA imprime el entorno heredado.");
                return 0;
            }
            opcion if opcion.starts_with("--unset=") => {
                quitar(&mut entorno, &opcion[8..]);
                i += 1;
            }
            opcion if opcion.starts_with('-') => {
                println!("env: opción no soportada: {}", opcion);
                return 125;
            }
            _ => break,
        }
    }

    while i < args.len() {
        if let Some((nombre, _)) = args[i].split_once('=') {
            if nombre.is_empty() {
                println!("env: nombre de variable vacío");
                return 125;
            }
            quitar(&mut entorno, nombre);
            entorno.push(args[i].clone());
            i += 1;
        } else {
            break;
        }
    }

    if i == args.len() {
        for entrada in &entorno {
            println!("{}", entrada);
        }
        return 0;
    }

    ejecutar(&args[i], &args[i..], &entorno)
}
