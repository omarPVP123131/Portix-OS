//! Puntos de parada persistentes: el registro de `/tmp/dbg-<imagen>.bps` y sus órdenes.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ═══════════════════════════════════════════════════════════════════════════
//  Puntos de parada persistentes
//
//  Semántica de depurador real: un punto de parada pertenece al PROGRAMA, no
//  al PID efímero que lo ejecuta. El registro vive en `/tmp/dbg-<imagen>.bps`
//  (imagen = nombre del proceso, tal como lo publica /proc/<pid>/status), de
//  modo que al reiniciarse el objetivo el punto de parada sigue existiendo y
//  se rearma automáticamente en el nuevo espacio de direcciones.
// ═══════════════════════════════════════════════════════════════════════════

/// Clave de persistencia: la imagen del objetivo (o `pidN` si no se puede leer).
pub(super) fn image_key(pid: u64) -> String {
    match process_name(pid) {
        Some(n) if !n.is_empty() => n,
        _ => format!("pid{}", pid),
    }
}

pub(super) fn state_path(pid: u64) -> String {
    format!("/tmp/dbg-{}.bps", image_key(pid))
}

/// Lectura cruda del almacén: cada línea declara su clase de registro.
///   `B <direccion> <byte_original> <nombre>`   punto de parada INT3
///   `W <direccion> <longitud> <rw> <nombre>`   punto de vigilancia por hardware
fn load_lines(pid: u64) -> Vec<(char, u64, u64, u64, String)> {
    let mut v = Vec::new();
    if let Ok(f) = fs::File::open(&state_path(pid), 0) {
        let mut buf = [0u8; 1024];
        if let Ok(n) = f.read(&mut buf) {
            if let Ok(txt) = core::str::from_utf8(&buf[..n]) {
                for l in txt.lines() {
                    let mut it = l.split_whitespace();
                    let class = it.next().unwrap_or("B").chars().next().unwrap_or('B');
                    let a = it.next().and_then(parse_u64);
                    let b = it.next().and_then(parse_u64);
                    match (class, a, b) {
                        ('B', Some(addr), Some(byte)) => {
                            let n = it.next().unwrap_or("-").to_string();
                            v.push(('B', addr, byte, 0, n));
                        }
                        ('W', Some(addr), Some(len)) => {
                            let rw = it.next().and_then(parse_u64).unwrap_or(1);
                            let n = it.next().unwrap_or("-").to_string();
                            v.push(('W', addr, len, rw, n));
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    v
}

pub(super) fn load_bps(pid: u64) -> Vec<(u64, u8, String)> {
    load_lines(pid).into_iter()
        .filter(|e| e.0 == 'B')
        .map(|e| (e.1, e.2 as u8, e.4))
        .collect()
}

pub(super) fn load_wps(pid: u64) -> Vec<(u64, u64, u64, String)> {
    load_lines(pid).into_iter()
        .filter(|e| e.0 == 'W')
        .map(|e| (e.1, e.2, e.3, e.4))
        .collect()
}

pub(super) fn save_state(pid: u64, bps: &[(u64, u8, String)], wps: &[(u64, u64, u64, String)]) -> bool {
    let path = state_path(pid);
    // O_WRONLY | O_CREAT | O_TRUNC
    let f = match fs::File::open(&path, 0x1 | 0x40 | 0x200) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut txt = String::new();
    for (a, b, n) in bps {
        txt.push_str(&format!("B 0x{:x} 0x{:02x} {}\n", a, b, n));
    }
    for (a, l, rw, n) in wps {
        txt.push_str(&format!("W 0x{:x} {} {} {}\n", a, l, rw, n));
    }
    f.write(txt.as_bytes()).map(|_| true).unwrap_or(false)
}

pub(super) fn cmd_break(pid: u64, token: &str) -> i32 {
    let mut syms = Vec::new();
    let addr = match resolve(pid, token, &mut syms) {
        Some(a) => a,
        None => {
            println!("[dbg] no se pudo resolver '{}' (¿símbolo inexistente?)", token);
            return 1;
        }
    };
    let actual = match peek_u64(pid, addr) {
        Some(v) => v,
        None => {
            println!("[dbg] PEEKTEXT 0x{:x} falló: el proceso no tiene esa página mapeada", addr);
            return 1;
        }
    };
    let orig = (actual & 0xFF) as u8;
    let name = symbolize(&syms, addr).unwrap_or_else(|| String::from(token));
    if orig == 0xCC {
        println!("[BP-SET] 0x{:016x} <{}> ya tenía un INT3 instalado (idempotente)", addr, name);
    } else {
        // Sustituye el byte más bajo por 0xCC conservando el resto de la palabra
        if !poke_u64(pid, addr, (actual & !0xFF) | 0xCC) {
            println!("[BP-SET-FAIL] POKEDATA rechazado en 0x{:x}", addr);
            return 1;
        }
    }
    let verif = peek_u64(pid, addr).map(|v| (v & 0xFF) as u8).unwrap_or(0);
    println!("[BP-SET] pid={} addr=0x{:016x} <{}> byte_original={:#04x} byte_actual={:#04x}",
             pid, addr, name, orig, verif);
    if verif != 0xCC {
        println!("[BP-SET-FAIL] la verificación de lectura no devolvió 0xCC");
        return 1;
    }
    let mut list = load_bps(pid);
    let wps = load_wps(pid);
    let mut replaced = false;
    for e in list.iter_mut() {
        if e.0 == addr { e.1 = orig; e.2 = name.clone(); replaced = true; }
    }
    if !replaced { list.push((addr, orig, name.clone())); }
    if !save_state(pid, &list, &wps) {
        println!("[dbg] aviso: no se pudo persistir el estado en {}", state_path(pid));
    }
    println!("[BP-SET-PASS] punto de parada persistente instalado en 0x{:016x}", addr);
    0
}

pub(super) fn cmd_bp_list(pid: u64) -> i32 {
    let list = load_bps(pid);
    if list.is_empty() {
        println!("[dbg] no hay puntos de parada registrados para pid={} (archivo {})", pid, state_path(pid));
        return 0;
    }
    println!("PUNTOS DE PARADA DE {} (imagen '{}', estado persistente + verificación en memoria)",
             pid, image_key(pid));
    let mut ok = 0;
    for (addr, orig, name) in list.iter() {
        let mut alive = peek_u64(pid, *addr).map(|v| (v & 0xFF) as u8).unwrap_or(0xFF);
        let mut rearmado = false;
        // Rearme: el 0xCC pertenece al programa, así que se reinstala en el
        // espacio de direcciones del objetivo actual si aún no está puesto.
        if alive != 0xCC {
            if let Some(v) = peek_u64(pid, *addr) {
                if poke_u64(pid, *addr, (v & !0xFF) | 0xCC) {
                    alive = peek_u64(pid, *addr).map(|x| (x & 0xFF) as u8).unwrap_or(0);
                    rearmado = alive == 0xCC;
                }
            }
        }
        let state = if alive == 0xCC { "INT3 ACTIVO" } else { "ausente" };
        println!("  0x{:016x}  <{}>  original={:#04x}  memoria={:#04x}  {}{}",
                 addr, name, orig, alive, state, if rearmado { " (rearmado)" } else { "" });
        if alive == 0xCC { ok += 1; }
    }
    println!("[BP-VERIFIED] {}/{} puntos de parada presentes en la imagen del proceso", ok, list.len());
    if ok == list.len() { 0 } else { 1 }
}

pub(super) fn cmd_bp_clear(pid: u64) -> i32 {
    let list = load_bps(pid);
    if list.is_empty() {
        println!("[dbg] nada que restaurar para pid={}", pid);
        return 0;
    }
    let mut restored_count = 0;
    for (addr, orig, name) in list.iter() {
        if let Some(v) = peek_u64(pid, *addr) {
            if (v & 0xFF) as u8 == 0xCC {
                if poke_u64(pid, *addr, (v & !0xFF) | (*orig as u64)) {
                    let end = peek_u64(pid, *addr).map(|x| (x & 0xFF) as u8).unwrap_or(0xFF);
                    if end == *orig { restored_count += 1; }
                    println!("  0x{:016x} <{}> 0xCC -> {:#04x} (verificado por PEEK)", addr, name, end);
                }
            } else {
                restored_count += 1;
            }
        }
    }
    let wps = load_wps(pid);
    let _ = save_state(pid, &[], &wps);
    println!("[BP-RESTORED] {}/{} byte(s) originales devueltos a la imagen '{}' (pid={})",
             restored_count, list.len(), image_key(pid), pid);
    0
}
