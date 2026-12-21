#![no_std]
#![no_main]

//! `env`: muestra el entorno heredado o ejecuta un programa con un entorno
//! modificado. No inventa variables: las entradas provienen de `envp`.

extern crate alloc;

use alloc::{string::{String, ToString}, vec::Vec};
use portix_rt::println;

fn strings(argv: *const *const u8, argc: usize) -> Option<Vec<String>> {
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

fn remove(env: &mut Vec<String>, name: &str) {
    env.retain(|entry| {
        entry.split_once('=').map(|(k, _)| k) != Some(name)
    });
}

fn value<'a>(env: &'a [String], name: &str) -> Option<&'a str> {
    env.iter().find_map(|entry| {
        let (k, v) = entry.split_once('=')?;
        (k == name).then_some(v)
    })
}

fn nul(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn execute(command: &str, args: &[String], env: &[String]) -> i32 {
    let argv_storage: Vec<Vec<u8>> = args.iter().map(|arg| nul(arg)).collect();
    let mut argv: Vec<*const u8> = argv_storage.iter().map(|arg| arg.as_ptr()).collect();
    argv.push(core::ptr::null());

    let env_storage: Vec<Vec<u8>> = env.iter().map(|entry| nul(entry)).collect();
    let mut envp: Vec<*const u8> = env_storage.iter().map(|entry| entry.as_ptr()).collect();
    envp.push(core::ptr::null());

    let mut candidates = Vec::new();
    if command.contains('/') {
        candidates.push(command.to_string());
    } else {
        let path = value(env, "PATH").unwrap_or("/bin:/usr/bin");
        for directory in path.split(':') {
            let directory = if directory.is_empty() { "." } else { directory };
            let mut full_path = String::from(directory);
            if !full_path.ends_with('/') {
                full_path.push('/');
            }
            full_path.push_str(command);
            candidates.push(full_path);
        }
    }

    let mut last_error = -2i64; // ENOENT
    for full_path in candidates {
        let path_nul = nul(&full_path);
        let result = portix_rt::syscall::sys_execve(
            path_nul.as_ptr(),
            argv.as_ptr() as *const u8,
            envp.as_ptr() as *const u8,
        );
        if result == -2 || result == -20 { // ENOENT / ENOTDIR: probar PATH
            last_error = result;
            continue;
        }
        // execve solo regresa si falló.
        println!("env: '{}': error {}", command, -result);
        return 126;
    }
    println!("env: '{}': no se encontró el programa (error {})", command, -last_error);
    127
}

#[no_mangle]
pub fn main(argc: usize, argv: *const *const u8, envp: *const *const u8) -> i32 {
    portix_rt::set_environ(envp);
    let args = match strings(argv, argc) {
        Some(args) => args,
        None => {
            println!("env: argumentos inválidos");
            return 125;
        }
    };

    let mut env: Vec<String> = portix_rt::environ()
        .filter(|entry| entry.contains('='))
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
                env.clear();
                i += 1;
            }
            "-u" | "--unset" => {
                if i + 1 >= args.len() {
                    println!("env: la opción {} requiere un nombre", args[i]);
                    return 125;
                }
                remove(&mut env, &args[i + 1]);
                i += 2;
            }
            "--help" => {
                println!("Uso: env [-i] [-u NOMBRE]... [NOMBRE=VALOR]... [PROGRAMA [ARG]...]");
                println!("Sin PROGRAMA imprime el entorno heredado.");
                return 0;
            }
            option if option.starts_with("--unset=") => {
                remove(&mut env, &option[8..]);
                i += 1;
            }
            option if option.starts_with('-') => {
                println!("env: opción no soportada: {}", option);
                return 125;
            }
            _ => break,
        }
    }

    while i < args.len() {
        if let Some((name, _)) = args[i].split_once('=') {
            if name.is_empty() {
                println!("env: nombre de variable vacío");
                return 125;
            }
            remove(&mut env, name);
            env.push(args[i].clone());
            i += 1;
        } else {
            break;
        }
    }

    if i == args.len() {
        for entry in &env {
            println!("{}", entry);
        }
        return 0;
    }

    execute(&args[i], &args[i..], &env)
}
