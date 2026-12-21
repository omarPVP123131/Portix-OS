// userland/bin/python/src/main.rs — Intérprete pequeño de un subconjunto de
// Python, propio de Portix.
//
// [2.2.0] No es CPython. Antes decía ser «Python 3.12.0» y su «modo
// interactivo» no leía nada: ejecutaba una demo fija y salía. Ahora se presenta
// como lo que es y el REPL lee la entrada de verdad. El Python completo es el
// CPython de Debian: `pkg deb-add python3` y `/usr/bin/python3`.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use portix_rt::println;

// Submódulos separados de este fichero (T-269); se reexportan enteros.
mod value;
mod evaluator;
mod interpreter;
mod parsing;
use value::*;
use evaluator::*;
use interpreter::*;
use parsing::*;

// ── Autodiagnóstico de Conformidad de Python ──────────────────────────────────

fn run_self_diagnostic() -> i32 {
    println!("=== Suite de Autodiagnóstico del Intérprete Python (Portix OS) ===");
    let mut interp = PyInterpreter::new();

    // 1. Aritmética y precedencia
    let _res = interp.execute_code("a = 42 + 58\nb = 12 * 12\nc = (15 * 4) + (100 // 2)\nd = 2 ** 10").unwrap();
    let a = interp.env.get("a").unwrap();
    let b = interp.env.get("b").unwrap();
    let c = interp.env.get("c").unwrap();
    let d = interp.env.get("d").unwrap();
    if a != PyValue::Int(100) || b != PyValue::Int(144) || c != PyValue::Int(110) || d != PyValue::Int(1024) {
        println!("  [FAIL] Test 1: Aritmética falló: a={:?} b={:?} c={:?} d={:?}", a, b, c, d);
        return 1;
    }
    println!("  [OK] Test 1: Aritmética básica y precedencia: 42+58=100, 12*12=144, 2**10=1024");

    // 2. Cadenas, Listas y Diccionarios
    let _ = interp.execute_code("s = 'hola ' + 'portix'\nl = [10, 20, 30]\nd = {'lenguaje': 'Python', 'version': 3}").unwrap();
    let s = interp.env.get("s").unwrap();
    let l = interp.env.get("l").unwrap();
    let dict = interp.env.get("d").unwrap();
    // [T-105] El diccionario también se compara: antes se leía y se descartaba.
    let expected_dict = PyValue::Dict(vec![
        (String::from("lenguaje"), PyValue::Str(String::from("Python"))),
        (String::from("version"), PyValue::Int(3)),
    ]);
    if s != PyValue::Str(String::from("hola portix")) ||
       l != PyValue::List(vec![PyValue::Int(10), PyValue::Int(20), PyValue::Int(30)]) ||
       dict != expected_dict {
        println!("  [FAIL] Test 2: Estructuras falló: s={:?} l={:?} d={:?}", s, l, dict);
        return 1;
    }
    println!("  [OK] Test 2: Cadenas, listas y diccionarios nativos verificados ('hola portix', [10, 20, 30], {{lenguaje: Python, version: 3}})");

    // 3. Funciones definidas por el usuario
    let code_func = "def duplicar(x):\n    return x * 2\nres = duplicar(21)";
    let _ = interp.execute_code(code_func).unwrap();
    let res_fn = interp.env.get("res").unwrap();
    if res_fn != PyValue::Int(42) {
        println!("  [FAIL] Test 3: Funciones falló: res={:?}", res_fn);
        return 1;
    }
    println!("  [OK] Test 3: Funciones de usuario 'def duplicar(x): return x * 2' -> 42");

    // 4. Bucle for y acumulador
    let code_loop = "total = 0\nfor i in range(1, 11):\n    total += i";
    let _ = interp.execute_code(code_loop).unwrap();
    let total = interp.env.get("total").unwrap();
    if total != PyValue::Int(55) {
        println!("  [FAIL] Test 4: Bucle for falló: total={:?}", total);
        return 1;
    }
    println!("  [OK] Test 4: Bucle 'for i in range(1, 11)' sumatorio -> 55");

    // 5. Módulo math
    let code_math = "import math\nsq = math.sqrt(144)\nfact = math.factorial(6)";
    let _ = interp.execute_code(code_math).unwrap();
    let sq = interp.env.get("sq").unwrap();
    let fact = interp.env.get("fact").unwrap();
    if sq != PyValue::Float(12.0) || fact != PyValue::Int(720) {
        println!("  [FAIL] Test 5: Módulo math falló: sq={:?} fact={:?}", sq, fact);
        return 1;
    }
    println!("  [OK] Test 5: Módulo math nativo: math.sqrt(144)=12.0, math.factorial(6)=720");

    println!("TODAS LAS PRUEBAS DE CONFORMIDAD DE PYTHON SUPERADAS [100% PASS]");
    0
}

// ── Punto de Entrada CLI ──────────────────────────────────────────────────────

fn get_arg(idx: usize, argc: i32, argv: *const *const u8) -> Option<String> {
    if idx >= argc as usize { return None; }
    unsafe {
        let ptr = *argv.add(idx);
        if ptr.is_null() { return None; }
        let mut len = 0;
        while *ptr.add(len) != 0 { len += 1; }
        let bytes = core::slice::from_raw_parts(ptr, len);
        core::str::from_utf8(bytes).ok().map(String::from)
    }
}

fn read_file_string(path: &str) -> Option<String> {
    let f = portix_rt::File::open(path, portix_rt::O_RDONLY).ok()?;
    let mut content = Vec::new();
    let mut buf = [0u8; 512];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => content.extend_from_slice(&buf[..n]),
            Err(_) => return None,
        }
    }
    String::from_utf8(content).ok()
}

/// Una línea de la entrada estándar (sin el salto); None en EOF.
fn leer_linea() -> Option<String> {
    let mut linea: Vec<u8> = Vec::new();
    let mut b = [0u8; 1];
    loop {
        let n = portix_rt::syscall::sys_read(0, b.as_mut_ptr(), 1);
        if n <= 0 {
            return if linea.is_empty() { None } else { String::from_utf8(linea).ok() };
        }
        if b[0] == b'\n' { return String::from_utf8(linea).ok(); }
        linea.push(b[0]);
    }
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let arg1 = get_arg(1, argc, argv);

    match arg1.as_deref() {
        Some("-V") | Some("--version") => {
            println!("portix-python {} (subconjunto de Python propio de Portix; no es CPython)", portix_rt::PORTIX_VERSION);
            0
        }
        Some("--test") => {
            run_self_diagnostic()
        }
        Some("-c") => {
            let code = get_arg(2, argc, argv).unwrap_or_default();
            let mut interp = PyInterpreter::new();
            match interp.execute_code(&code) {
                Ok(Some(val)) => {
                    if val != PyValue::None {
                        println!("{}", val.to_str());
                    }
                    0
                }
                Ok(None) => 0,
                Err(e) => {
                    println!("{}", e);
                    1
                }
            }
        }
        Some(path) => {
            if let Some(code) = read_file_string(path) {
                let mut interp = PyInterpreter::new();
                match interp.execute_code(&code) {
                    Ok(_) => 0,
                    Err(e) => {
                        println!("Traceback (most recent call last):");
                        println!("  File \"{}\", line 1", path);
                        println!("{}", e);
                        1
                    }
                }
            } else {
                println!("python: can't open file '{}': [Errno 2] No such file or directory", path);
                1
            }
        }
        None => {
            // Modo interactivo: una línea, una ejecución, hasta EOF o exit().
            println!("portix-python {} (subconjunto de Python; el completo: pkg deb-add python3)", portix_rt::PORTIX_VERSION);
            println!("exit() o Ctrl-D para salir.");
            let mut interp = PyInterpreter::new();
            loop {
                portix_rt::print!(">>> ");
                let Some(linea) = leer_linea() else { println!(""); break; };
                let l = linea.trim();
                if l.is_empty() { continue; }
                if l == "exit()" || l == "quit()" { break; }
                match interp.execute_code(l) {
                    Ok(Some(v)) if v != PyValue::None => println!("{}", v.to_str()),
                    Ok(_) => {}
                    Err(e) => println!("{}", e),
                }
            }
            0
        }
    }
}
