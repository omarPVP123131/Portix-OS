//! netstat — Conexiones TCP e interfaces de red, leídas de /proc/net.
//!
//! [2.2.0] Antes imprimía una tabla fija (puertos 80 y 443 «LISTEN», una
//! conexión ESTABLISHED, sockets UNIX y contadores 1024/256 inventados) fuera
//! cual fuera el estado de la red. Ahora lee /proc/net/tcp y /proc/net/dev,
//! que el núcleo genera con el formato de Linux a partir de su pila TCP y de
//! los contadores de la tarjeta. Portix aún no publica sockets UDP ni UNIX.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use portix_rt::println;

fn read(path: &str) -> Option<String> {
    portix_rt::fs::read(path).ok().map(|b| String::from(core::str::from_utf8(&b).unwrap_or("")))
}

/// «0F02000A:0050» (IPv4 en hex little endian y puerto) → «10.0.2.15:80».
fn address(field: &str, numeric: bool) -> String {
    let Some((ip, port)) = field.split_once(':') else { return String::from(field) };
    let ip = u32::from_str_radix(ip, 16).unwrap_or(0).to_le_bytes();
    let port = u16::from_str_radix(port, 16).unwrap_or(0);
    let p = if port == 0 { String::from("*") } else if !numeric && port == 80 { String::from("http") } else { format!("{}", port) };
    format!("{}.{}.{}.{}:{}", ip[0], ip[1], ip[2], ip[3], p)
}

fn state(hex: &str) -> &'static str {
    match u8::from_str_radix(hex, 16).unwrap_or(0) {
        0x01 => "ESTABLISHED", 0x02 => "SYN_SENT", 0x03 => "SYN_RECV", 0x04 => "FIN_WAIT1",
        0x05 => "FIN_WAIT2", 0x06 => "TIME_WAIT", 0x07 => "CLOSE", 0x08 => "CLOSE_WAIT",
        0x09 => "LAST_ACK", 0x0A => "LISTEN", 0x0B => "CLOSING", _ => "UNKNOWN",
    }
}

fn interfaces() -> i32 {
    let Some(t) = read("/proc/net/dev") else {
        println!("netstat: no se pudo leer /proc/net/dev");
        return 1;
    };
    println!("Kernel Interface table");
    println!("Iface        RX-OK RX-bytes      TX-OK TX-bytes   TX-ERR");
    let mut n = 0;
    for l in t.lines().skip(2) {
        let Some((name, rest)) = l.split_once(':') else { continue };
        let c: Vec<&str> = rest.split_whitespace().collect();
        if c.len() < 11 { continue; }
        println!("{:<8} {:>9} {:>8} {:>10} {:>8} {:>8}", name.trim(), c[1], c[0], c[9], c[8], c[10]);
        n += 1;
    }
    if n == 0 {
        println!("(sin tarjeta de red activa)");
    }
    0
}

fn connections(all: bool, numeric: bool, listening: bool) -> i32 {
    let Some(t) = read("/proc/net/tcp") else {
        println!("netstat: no se pudo leer /proc/net/tcp");
        return 1;
    };
    println!("Active Internet connections ({})", if listening { "only servers" } else if all { "servers and established" } else { "w/o servers" });
    println!("Proto Recv-Q Send-Q Local Address           Foreign Address         State");
    for l in t.lines().skip(1) {
        let c: Vec<&str> = l.split_whitespace().collect();
        if c.len() < 5 { continue; }
        let est = state(c[3]);
        if !all && est == "LISTEN" { continue; }
        if listening && est != "LISTEN" { continue; }
        let (tx, rx) = c[4].split_once(':').unwrap_or(("0", "0"));
        let tx = u32::from_str_radix(tx, 16).unwrap_or(0);
        let rx = u32::from_str_radix(rx, 16).unwrap_or(0);
        println!("tcp   {:>6} {:>6} {:<23} {:<23} {}", rx, tx, address(c[1], numeric), address(c[2], numeric), est);
    }
    0
}

#[no_mangle]
pub fn main(argc: usize, argv: *const *const u8) -> i32 {
    let (mut ifaces, mut all, mut numeric, mut listening) = (false, false, false, false);
    for i in 1..argc {
        let p = unsafe { *argv.add(i) };
        if p.is_null() { continue; }
        let mut n = 0;
        while unsafe { *p.add(n) } != 0 { n += 1; }
        let a = core::str::from_utf8(unsafe { core::slice::from_raw_parts(p, n) }).unwrap_or("");
        match a {
            "--version" | "-V" => {
                println!("netstat de Portix {} (lee /proc/net/tcp y /proc/net/dev)", portix_rt::PORTIX_VERSION);
                return 0;
            }
            "--help" | "-h" => {
                println!("Uso: netstat [-a] [-l] [-n] [-t] | netstat -i");
                println!("  -a  incluye los puertos en escucha   -l  solo los puertos en escucha");
                println!("  -n  puertos numericos");
                println!("  -i  tabla de interfaces (paquetes, bytes y errores de envio)");
                return 0;
            }
            "-i" | "--interfaces" => ifaces = true,
            "-t" | "--tcp" => {}
            _ if a.starts_with('-') && a.len() > 1 && !a.starts_with("--") => {
                for ch in a[1..].chars() {
                    match ch {
                        'a' => all = true,
                        'n' => numeric = true,
                        'i' => ifaces = true,
                        'l' => { listening = true; all = true; }
                        't' | 'p' | 'e' => {}
                        _ => { println!("netstat: opcion no reconocida: -{}", ch); return 1; }
                    }
                }
            }
            "--all" => all = true,
            "--numeric" => numeric = true,
            _ => { println!("netstat: opcion no reconocida: {}", a); return 1; }
        }
    }
    if ifaces { interfaces() } else { connections(all, numeric, listening) }
}
