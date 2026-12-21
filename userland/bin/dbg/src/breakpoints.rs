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
pub(super) fn clave_imagen(pid: u64) -> String {
    match nombre_de_proceso(pid) {
        Some(n) if !n.is_empty() => n,
        _ => format!("pid{}", pid),
    }
}

pub(super) fn ruta_estado(pid: u64) -> String {
    format!("/tmp/dbg-{}.bps", clave_imagen(pid))
}

/// Lectura cruda del almacén: cada línea declara su clase de registro.
///   `B <direccion> <byte_original> <nombre>`   punto de parada INT3
///   `W <direccion> <longitud> <rw> <nombre>`   punto de vigilancia por hardware
fn cargar_lineas(pid: u64) -> Vec<(char, u64, u64, u64, String)> {
    let mut v = Vec::new();
    if let Ok(f) = fs::File::open(&ruta_estado(pid), 0) {
        let mut buf = [0u8; 1024];
        if let Ok(n) = f.read(&mut buf) {
            if let Ok(txt) = core::str::from_utf8(&buf[..n]) {
                for l in txt.lines() {
                    let mut it = l.split_whitespace();
                    let clase = it.next().unwrap_or("B").chars().next().unwrap_or('B');
                    let a = it.next().and_then(parse_u64);
                    let b = it.next().and_then(parse_u64);
                    match (clase, a, b) {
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

pub(super) fn cargar_bps(pid: u64) -> Vec<(u64, u8, String)> {
    cargar_lineas(pid).into_iter()
        .filter(|e| e.0 == 'B')
        .map(|e| (e.1, e.2 as u8, e.4))
        .collect()
}

pub(super) fn cargar_wps(pid: u64) -> Vec<(u64, u64, u64, String)> {
    cargar_lineas(pid).into_iter()
        .filter(|e| e.0 == 'W')
        .map(|e| (e.1, e.2, e.3, e.4))
        .collect()
}

pub(super) fn guardar_estado(pid: u64, bps: &[(u64, u8, String)], wps: &[(u64, u64, u64, String)]) -> bool {
    let ruta = ruta_estado(pid);
    // O_WRONLY | O_CREAT | O_TRUNC
    let f = match fs::File::open(&ruta, 0x1 | 0x40 | 0x200) {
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
    let addr = match resolver(pid, token, &mut syms) {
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
    let nombre = simbolizar(&syms, addr).unwrap_or_else(|| String::from(token));
    if orig == 0xCC {
        println!("[BP-SET] 0x{:016x} <{}> ya tenía un INT3 instalado (idempotente)", addr, nombre);
    } else {
        // Sustituye el byte más bajo por 0xCC conservando el resto de la palabra
        if !poke_u64(pid, addr, (actual & !0xFF) | 0xCC) {
            println!("[BP-SET-FAIL] POKEDATA rechazado en 0x{:x}", addr);
            return 1;
        }
    }
    let verif = peek_u64(pid, addr).map(|v| (v & 0xFF) as u8).unwrap_or(0);
    println!("[BP-SET] pid={} addr=0x{:016x} <{}> byte_original={:#04x} byte_actual={:#04x}",
             pid, addr, nombre, orig, verif);
    if verif != 0xCC {
        println!("[BP-SET-FAIL] la verificación de lectura no devolvió 0xCC");
        return 1;
    }
    let mut lista = cargar_bps(pid);
    let wps = cargar_wps(pid);
    let mut reemplazado = false;
    for e in lista.iter_mut() {
        if e.0 == addr { e.1 = orig; e.2 = nombre.clone(); reemplazado = true; }
    }
    if !reemplazado { lista.push((addr, orig, nombre.clone())); }
    if !guardar_estado(pid, &lista, &wps) {
        println!("[dbg] aviso: no se pudo persistir el estado en {}", ruta_estado(pid));
    }
    println!("[BP-SET-PASS] punto de parada persistente instalado en 0x{:016x}", addr);
    0
}

pub(super) fn cmd_bp_list(pid: u64) -> i32 {
    let lista = cargar_bps(pid);
    if lista.is_empty() {
        println!("[dbg] no hay puntos de parada registrados para pid={} (archivo {})", pid, ruta_estado(pid));
        return 0;
    }
    println!("PUNTOS DE PARADA DE {} (imagen '{}', estado persistente + verificación en memoria)",
             pid, clave_imagen(pid));
    let mut ok = 0;
    for (addr, orig, nombre) in lista.iter() {
        let mut vivo = peek_u64(pid, *addr).map(|v| (v & 0xFF) as u8).unwrap_or(0xFF);
        let mut rearmado = false;
        // Rearme: el 0xCC pertenece al programa, así que se reinstala en el
        // espacio de direcciones del objetivo actual si aún no está puesto.
        if vivo != 0xCC {
            if let Some(v) = peek_u64(pid, *addr) {
                if poke_u64(pid, *addr, (v & !0xFF) | 0xCC) {
                    vivo = peek_u64(pid, *addr).map(|x| (x & 0xFF) as u8).unwrap_or(0);
                    rearmado = vivo == 0xCC;
                }
            }
        }
        let estado = if vivo == 0xCC { "INT3 ACTIVO" } else { "ausente" };
        println!("  0x{:016x}  <{}>  original={:#04x}  memoria={:#04x}  {}{}",
                 addr, nombre, orig, vivo, estado, if rearmado { " (rearmado)" } else { "" });
        if vivo == 0xCC { ok += 1; }
    }
    println!("[BP-VERIFIED] {}/{} puntos de parada presentes en la imagen del proceso", ok, lista.len());
    if ok == lista.len() { 0 } else { 1 }
}

pub(super) fn cmd_bp_clear(pid: u64) -> i32 {
    let lista = cargar_bps(pid);
    if lista.is_empty() {
        println!("[dbg] nada que restaurar para pid={}", pid);
        return 0;
    }
    let mut restaurados = 0;
    for (addr, orig, nombre) in lista.iter() {
        if let Some(v) = peek_u64(pid, *addr) {
            if (v & 0xFF) as u8 == 0xCC {
                if poke_u64(pid, *addr, (v & !0xFF) | (*orig as u64)) {
                    let fin = peek_u64(pid, *addr).map(|x| (x & 0xFF) as u8).unwrap_or(0xFF);
                    if fin == *orig { restaurados += 1; }
                    println!("  0x{:016x} <{}> 0xCC -> {:#04x} (verificado por PEEK)", addr, nombre, fin);
                }
            } else {
                restaurados += 1;
            }
        }
    }
    let wps = cargar_wps(pid);
    let _ = guardar_estado(pid, &[], &wps);
    println!("[BP-RESTORED] {}/{} byte(s) originales devueltos a la imagen '{}' (pid={})",
             restaurados, lista.len(), clave_imagen(pid), pid);
    0
}
