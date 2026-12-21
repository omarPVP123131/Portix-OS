//! Inspección: símbolos, volcado, desensamblado y lo que publica /proc del proceso.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ═══════════════════════════════════════════════════════════════════════════
//  Inspección: símbolos, volcado hexadecimal y desensamblado simbólico
// ═══════════════════════════════════════════════════════════════════════════

fn cmd_symbols(pid: u64, filtro: Option<&str>) -> i32 {
    let texto = match leer_proc(pid, "symbols") {
        Some(t) => t,
        None => {
            println!("[dbg] /proc/{}/symbols no disponible", pid);
            return 1;
        }
    };
    let mut mostrados = 0;
    for l in texto.lines() {
        if let Some(f) = filtro {
            if !l.contains(f) && !l.starts_with("Tabla") && !l.starts_with("Desplazamiento") && !l.starts_with("DIRECCION") { continue; }
        }
        println!("  {}", l);
        mostrados += 1;
    }
    println!("[SYMBOLS-OK] {} línea(s) publicadas por el kernel para PID {}", mostrados, pid);
    0
}

fn cmd_peek(pid: u64, token: &str, n: usize) -> i32 {
    let mut syms = Vec::new();
    let addr = match resolver(pid, token, &mut syms) {
        Some(a) => a,
        None => {
            println!("[dbg] no se pudo resolver '{}'", token);
            return 1;
        }
    };
    let datos = leer_bytes(pid, addr, n);
    if datos.is_empty() {
        println!("[dbg] PEEKTEXT no devolvió datos en 0x{:x}", addr);
        return 1;
    }
    println!("VOLCADO DE MEMORIA DEL OBJETIVO PID {} EN 0x{:016x} ({} bytes)", pid, addr, datos.len());
    for (i, trozo) in datos.chunks(16).enumerate() {
        let dir = addr + (i * 16) as u64;
        let mut hex = String::new();
        let mut asc = String::new();
        for b in trozo {
            hex.push_str(&format!("{:02x} ", b));
            asc.push(if *b >= 0x20 && *b < 0x7F { *b as char } else { '.' });
        }
        println!("  0x{:016x}  {:<48} |{}|", dir, hex, asc);
    }
    println!("[PEEK-OK] {} bytes leídos del espacio de direcciones del proceso objetivo", datos.len());
    0
}

fn cmd_disasm(pid: u64, token: &str, n: usize) -> i32 {
    let mut syms = Vec::new();
    let mut addr = match resolver(pid, token, &mut syms) {
        Some(a) => a,
        None => {
            println!("[dbg] no se pudo resolver '{}'", token);
            return 1;
        }
    };
    println!("DESENSAMBLADO SIMBOLICO DE PID {} DESDE 0x{:016x} ({} instrucciones)", pid, addr, n);
    if let Some(s) = simbolizar(&syms, addr) {
        println!("  destino: <{}>", s);
    }
    let mut decodificadas = 0;
    for _ in 0..n {
        let bytes = leer_bytes(pid, addr, VENTANA);
        if bytes.is_empty() {
            println!("  0x{:016x}  <memoria no mapeada>", addr);
            break;
        }
        let ins = decodificar(&bytes, addr);
        let mut hex = String::new();
        for b in bytes.iter().take(ins.len.min(8)) {
            hex.push_str(&format!("{:02x} ", b));
        }
        let mut anotacion = String::new();
        if let Some(destino) = ins.destino {
            if let Some(s) = simbolizar(&syms, destino) {
                anotacion = format!("   <{}>", s);
            }
        } else if let Some(rel) = ins.rip_rel {
            let objetivo = (addr as i64 + ins.len as i64 + rel) as u64;
            if let Some(s) = simbolizar(&syms, objetivo) {
                anotacion = format!("   ; [rip] -> 0x{:x} <{}>", objetivo, s);
            }
        }
        println!("  0x{:016x}  {:<26} {}{}", addr, hex, ins.texto, anotacion);
        addr += ins.len.max(1) as u64;
        decodificadas += 1;
    }
    println!("[DISASM-OK] {} instrucciones decodificadas del binario real del proceso", decodificadas);
    0
}

// ═══════════════════════════════════════════════════════════════════════════
//  Inspección de procesos mediante el sistema de archivos /proc
// ═══════════════════════════════════════════════════════════════════════════

pub(super) fn dump_proc_file(path: &str) -> usize {
    let file = match fs::File::open(path, 0) {
        Ok(f) => f,
        Err(e) => {
            println!("  [dbg] {}: no disponible (error {})", path, e);
            return 0;
        }
    };
    let mut buf = [0u8; 4096];
    let mut lines = 0usize;
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
                for line in text.split('\n') {
                    let l = line.trim_end_matches('\r');
                    if !l.is_empty() { println!("  {}", l); lines += 1; }
                }
            }
            Err(_) => break,
        }
    }
    lines
}

fn dump_profiler_for(pid: u64) -> bool {
    let file = match fs::File::open("/proc/profiler", 0) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut buf = [0u8; 4096];
    let needle = format!("    {} ", pid);
    let mut found = false;
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
                for line in text.split('\n') {
                    let l = line.trim_end_matches('\r');
                    if l.starts_with(&needle) || l.contains("Muestras totales")
                        || l.contains("Granularidad") || l.contains("Estado ")
                    {
                        println!("  {}", l);
                        if l.starts_with(&needle) { found = true; }
                    }
                }
            }
            Err(_) => break,
        }
    }
    found
}

pub(super) fn inspect_process(pid: u64, what: &str, extra: &[String]) -> i32 {
    let mut code = 0;
    match what {
        "all" | "" => {
            println!("[dbg] Inspeccion de PID={} (estado, cmdline, mapa de memoria)", pid);
            if dump_proc_file(&format!("/proc/{}/status", pid)) == 0 { code = 1; }
            let _ = dump_proc_file(&format!("/proc/{}/cmdline", pid));
            if dump_proc_file(&format!("/proc/{}/maps", pid)) == 0 { code = 1; }
            let syms = leer_simbolos(pid);
            println!("[dbg] Simbolos publicados por el kernel: {}", syms.len());
            println!("[dbg] Perfil de CPU del profiler:");
            if !dump_profiler_for(pid) { println!("  (sin muestras acumuladas para este PID)"); }
        }
        "status" => { if dump_proc_file(&format!("/proc/{}/status", pid)) == 0 { code = 1; } }
        "cmdline" => { if dump_proc_file(&format!("/proc/{}/cmdline", pid)) == 0 { code = 1; } }
        "maps" => { if dump_proc_file(&format!("/proc/{}/maps", pid)) == 0 { code = 1; } }
        "symbols" | "syms" | "sym" => { code = cmd_symbols(pid, extra.first().map(|s| s.as_str())); }
        "peek" => {
            let tok = extra.first().map(|s| s.as_str()).unwrap_or("0x0");
            let n = extra.get(1).and_then(|s| parse_u64(s)).unwrap_or(64) as usize;
            code = cmd_peek(pid, tok, n.clamp(8, 512));
        }
        "disasm" | "dis" => {
            let tok = extra.first().map(|s| s.as_str()).unwrap_or("main");
            let n = extra.get(1).and_then(|s| parse_u64(s)).unwrap_or(12) as usize;
            code = cmd_disasm(pid, tok, n.clamp(1, 200));
        }
        "profiler" | "profile" => {
            println!("[dbg] Perfil de CPU de PID={} (/proc/profiler)", pid);
            if !dump_profiler_for(pid) { println!("  (sin muestras para este PID)"); }
        }
        "syscalls" | "trace" => {
            println!("[dbg] Trazas de llamadas al sistema (/proc/syscalls)");
            let _ = dump_proc_file("/proc/syscalls");
        }
        other => {
            println!("[dbg] Accion desconocida: '{}'", other);
            println!("[dbg] Acciones: status | cmdline | maps | symbols [filtro] | peek <dir> [n]");
            println!("[dbg]           disasm <simbolo|dir> [n] | profiler | syscalls");
            code = 1;
        }
    }
    code
}
