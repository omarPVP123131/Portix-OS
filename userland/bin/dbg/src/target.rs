//! El proceso objetivo: su tabla de símbolos (/proc/<pid>/symbols) y el acceso a su memoria.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ═══════════════════════════════════════════════════════════════════════════
//  Tabla de símbolos del proceso (/proc/<pid>/symbols)
// ═══════════════════════════════════════════════════════════════════════════

pub(super) struct Symbol {
    addr: u64,
    size: u64,
    name: String,
}

pub(super) fn read_proc(pid: u64, file: &str) -> Option<String> {
    let path = format!("/proc/{}/{}", pid, file);
    let f = fs::File::open(&path, 0).ok()?;
    let mut out = String::new();
    let mut buf = [0u8; 1024];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                match core::str::from_utf8(&buf[..n]) {
                    Ok(s) => out.push_str(s),
                    Err(_) => break,
                }
                if out.len() > 262_144 { break; }
            }
            Err(_) => break,
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

pub(super) fn read_symbols(pid: u64) -> Vec<Symbol> {
    let mut out = Vec::new();
    let text = match read_proc(pid, "symbols") {
        Some(t) => t,
        None => return out,
    };
    for line in text.lines() {
        if !line.starts_with("0x") { continue; }
        let mut it = line.split_whitespace();
        let a = it.next().and_then(parse_u64);
        let s = it.next().and_then(|x| x.parse::<u64>().ok());
        let n = it.next();
        if let (Some(addr), Some(size), Some(name)) = (a, s, n) {
            out.push(Symbol { addr, size, name: name.to_string() });
        }
    }
    out
}

/// Resuelve una dirección a "simbolo+0xNN".
pub(super) fn symbolize(syms: &[Symbol], addr: u64) -> Option<String> {
    for s in syms {
        let end = s.addr.saturating_add(s.size.max(1));
        if addr >= s.addr && addr < end {
            let off = addr - s.addr;
            return Some(if off == 0 { s.name.clone() } else { format!("{}+{:#x}", s.name, off) });
        }
    }
    None
}

fn find_symbol<'a>(syms: &'a [Symbol], patron: &str) -> Option<&'a Symbol> {
    // Coincidencia exacta primero; si no, el primer símbolo cuyo nombre acabe
    // en `::<patrón>` o sea igual al último segmento.
    for s in syms {
        if s.name == patron { return Some(s); }
    }
    for s in syms {
        if s.name.ends_with(&format!("::{}", patron)) { return Some(s); }
    }
    for s in syms {
        if s.name.contains(patron) { return Some(s); }
    }
    None
}

/// Traduce un token de la línea de órdenes (dirección o símbolo) a dirección.
pub(super) fn resolve(pid: u64, token: &str, syms: &mut Vec<Symbol>) -> Option<u64> {
    if let Some(a) = parse_u64(token) {
        if a >= 0x1000 { return Some(a); }
    }
    if syms.is_empty() { *syms = read_symbols(pid); }
    find_symbol(syms, token).map(|s| s.addr)
}

// ═══════════════════════════════════════════════════════════════════════════
//  Acceso a la memoria del proceso objetivo
// ═══════════════════════════════════════════════════════════════════════════

/// Lee una palabra de 64 bits del objetivo. La salida se entrega por puntero
/// (`data`) porque el valor leído puede ser negativo como i64 y ese valor no
/// debe confundirse con un código de error del kernel.
pub(super) fn peek_u64(pid: u64, addr: u64) -> Option<u64> {
    let mut out: u64 = 0;
    let r = sys_ptrace(PTRACE_PEEKTEXT, pid as i64, addr as usize, &mut out as *mut u64 as usize);
    if r == 0 { Some(out) } else { None }
}

pub(super) fn poke_u64(pid: u64, addr: u64, val: u64) -> bool {
    sys_ptrace(PTRACE_POKEDATA, pid as i64, addr as usize, val as usize) == 0
}

/// Lee `n` bytes del objetivo (palabra a palabra, como hace `ptrace`).
pub(super) fn read_bytes(pid: u64, addr: u64, n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < n {
        let a = addr + i as u64;
        match peek_u64(pid, a) {
            Some(v) => {
                let b = v.to_ne_bytes();
                for k in 0..8 { if i + k < n { out.push(b[k]); } }
            }
            None => break,
        }
        i += 8;
    }
    out
}
