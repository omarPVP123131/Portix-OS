//! lscpu — Arquitectura de la CPU leída de /proc/cpuinfo.
//!
//! [2.2.0] Antes imprimía una tabla fija (4 CPU «GenuineIntel», cachés de
//! 16 MiB, «QEMU/KVM Hypervisor») fuera cual fuera la máquina. Ahora todo sale
//! de /proc/cpuinfo, que el núcleo rellena con CPUID, la LAPIC y el TSC medido.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use portix_rt::println;

fn campo<'a>(bloque: &'a str, clave: &str) -> Option<&'a str> {
    for l in bloque.lines() {
        if let Some((k, v)) = l.split_once(':') {
            if k.trim() == clave {
                return Some(v.trim());
            }
        }
    }
    None
}

#[no_mangle]
pub fn main(argc: usize, argv: *const *const u8) -> i32 {
    if argc > 1 && !argv.is_null() {
        let p = unsafe { *argv.add(1) };
        if !p.is_null() {
            let mut n = 0;
            while unsafe { *p.add(n) } != 0 { n += 1; }
            match core::str::from_utf8(unsafe { core::slice::from_raw_parts(p, n) }).unwrap_or("") {
                "--version" | "-V" => {
                    println!("lscpu de Portix {} (lee /proc/cpuinfo)", portix_rt::PORTIX_VERSION);
                    return 0;
                }
                "--help" | "-h" => {
                    println!("Uso: lscpu");
                    println!("  Muestra la arquitectura de la CPU a partir de /proc/cpuinfo.");
                    return 0;
                }
                otro => {
                    println!("lscpu: opcion no reconocida: {}", otro);
                    return 1;
                }
            }
        }
    }

    let texto: String = match portix_rt::fs::read("/proc/cpuinfo") {
        Ok(b) => String::from(core::str::from_utf8(&b).unwrap_or("")),
        Err(e) => {
            println!("lscpu: no se pudo leer /proc/cpuinfo (error {})", e);
            return 1;
        }
    };
    let bloques: Vec<&str> = texto.split("\n\n").filter(|b| b.contains("processor")).collect();
    let Some(primero) = bloques.first() else {
        println!("lscpu: /proc/cpuinfo no describe ninguna CPU");
        return 1;
    };
    let n = bloques.len();
    let d = |k: &str| campo(primero, k).unwrap_or("-");

    println!("Architecture:            x86_64");
    println!("CPU op-mode(s):          32-bit, 64-bit");
    println!("Byte Order:              Little Endian");
    println!("CPU(s):                  {}", n);
    if n == 1 {
        println!("On-line CPU(s) list:     0");
    } else {
        println!("On-line CPU(s) list:     0-{}", n - 1);
    }
    println!("Vendor ID:               {}", d("vendor_id"));
    println!("Model name:              {}", d("model name"));
    println!("CPU family:              {}", d("cpu family"));
    println!("Model:                   {}", d("model"));
    println!("Stepping:                {}", d("stepping"));
    println!("Core(s) per socket:      {}", d("cpu cores"));
    println!("Socket(s):               1");
    println!("CPU MHz:                 {}", d("cpu MHz"));
    println!("Flags:                   {}", d("flags"));
    0
}
