//! Puntos de vigilancia por hardware (DR0-DR3) y sus órdenes.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ═══════════════════════════════════════════════════════════════════════════
//  Vigilancia por hardware (DR0-DR3)
// ═══════════════════════════════════════════════════════════════════════════

pub(super) fn cmd_watch(pid: u64, token: &str, len: u64, rw: u64) -> i32 {
    let mut syms = Vec::new();
    let addr = match resolver(pid, token, &mut syms) {
        Some(a) => a,
        None => {
            println!("[dbg] no se pudo resolver '{}'", token);
            return 1;
        }
    };
    let nombre = simbolizar(&syms, addr).unwrap_or_else(|| String::from(token));
    // [FRENTE C] Un búfer mayor de 8 bytes (o no alineado) no cabe en una
    // ranura: se reparte en trozos alineados de 8/4/2/1 bytes entre DR0-DR3.
    let trozos = match split_watch_range(addr, len.max(1), 4) {
        Some(t) => t,
        None => {
            println!("[WATCH-FAIL] el búfer de {} B en 0x{:016x} necesita más de 4 ranuras de hardware (máximo 32 B alineados)", len, addr);
            return 1;
        }
    };
    if trozos.len() > 1 {
        return cmd_watch_bufer(pid, addr, len, rw, &nombre, &trozos);
    }
    let cfg = watch_cfg(len, rw);
    let slot = sys_ptrace(PTRACE_SETWATCHPOINT, pid as i64, addr as usize, cfg);
    if slot < 0 {
        println!("[WATCH-FAIL] el kernel rechazó la vigilancia (error {})", slot);
        return 1;
    }
    // La vigilancia pertenece al PROGRAMA vigilado: se registra por imagen para
    // que el depurador pueda rearmarla si el objetivo se reinicia.
    let mut wps = cargar_wps(pid);
    let mut reemplazado = false;
    for e in wps.iter_mut() {
        if e.0 == addr { e.1 = len; e.2 = rw; e.3 = nombre.clone(); reemplazado = true; }
    }
    if !reemplazado { wps.push((addr, len, rw, nombre.clone())); }
    let bps = cargar_bps(pid);
    if !guardar_estado(pid, &bps, &wps) {
        println!("[dbg] aviso: no se pudo persistir la vigilancia en {}", ruta_estado(pid));
    }
    let activos = leer_watch(pid);
    println!("[WATCH-ARMED] pid={} imagen='{}' ranura=DR{} addr=0x{:016x} <{}> longitud={}B acceso={} (ranuras activas en el CPU={})",
             pid, clave_imagen(pid), slot, addr, nombre, len,
             if rw == DR7_RW_WRITE { "escritura" } else { "lectura/escritura" }, activos.len());
    0
}

/// [FRENTE C] Arma un búfer completo repartido entre varias ranuras DR0-DR3.
fn cmd_watch_bufer(pid: u64, addr: u64, len: u64, rw: u64, nombre: &str, trozos: &[(u64, u64)]) -> i32 {
    let previos = leer_watch(pid).len();
    if previos + trozos.len() > 4 {
        println!("[WATCH-FAIL] el búfer necesita {} ranuras y sólo quedan {} libres (DR0-DR3)", trozos.len(), 4 - previos);
        return 1;
    }
    let mut ranuras: Vec<(i64, u64, u64)> = Vec::new();
    for (a, l) in trozos.iter() {
        let slot = sys_ptrace(PTRACE_SETWATCHPOINT, pid as i64, *a as usize, watch_cfg(*l, rw));
        if slot < 0 {
            println!("[WATCH-FAIL] el kernel rechazó el trozo 0x{:016x}+{} (error {})", a, l, slot);
            let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, pid as i64, 0, 0);
            return 1;
        }
        ranuras.push((slot, *a, *l));
    }
    let mut wps = cargar_wps(pid);
    for (_, a, l) in ranuras.iter() {
        if !wps.iter().any(|e| e.0 == *a) { wps.push((*a, *l, rw, String::from(nombre))); }
    }
    let bps = cargar_bps(pid);
    let _ = guardar_estado(pid, &bps, &wps);
    let activos = leer_watch(pid);
    println!("[WATCH-ARMED] pid={} imagen='{}' búfer de {} B en 0x{:016x} <{}> acceso={} repartido en {} ranuras (activas en el CPU={})",
             pid, clave_imagen(pid), len, addr, nombre,
             if rw == DR7_RW_WRITE { "escritura" } else { "lectura/escritura" }, ranuras.len(), activos.len());
    for (slot, a, l) in ranuras.iter() {
        println!("  DR{} -> [0x{:016x}, 0x{:016x})  desplazamiento=+{}  longitud={}B", slot, a, a + l, a - addr, l);
    }
    0
}

/// [FRENTE C] Lee del kernel qué ranura disparó la última parada por #DB.
fn leer_trapinfo(pid: u64) -> Option<TrapInfo> {
    let mut ti = TrapInfo::default();
    let r = sys_ptrace(PTRACE_GETTRAPINFO, pid as i64, 0, &mut ti as *mut TrapInfo as usize);
    if r < 0 { None } else { Some(ti) }
}

/// Ensayo del búfer repartido (`dbg --buftest [programa]`): un búfer de 32 B
/// en el marco de <main> se vigila con las CUATRO ranuras del procesador; cada
/// parada se atribuye, con el DR6 real, al trozo exacto del búfer que el
/// programa tocó. Después, el mismo búfer vigilado sólo en su mitad alta debe
/// dejar pasar en silencio las escrituras en la mitad baja.
pub(super) fn cmd_buftest(programa: &str) -> i32 {
    println!("ENSAYO DE BÚFER REPARTIDO ENTRE DR0-DR3 — objetivo: {}", programa);
    let mut st = 0i32;

    // ── Fase 0: el marco de <main>, derivado de su prólogo ──────────────────
    let hijo0 = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    let mut syms = leer_simbolos(hijo0);
    let main = match resolver(hijo0, "main", &mut syms) {
        Some(a) => a,
        None => { println!("[SESSION-FAIL] no se pudo resolver 'main'"); return 1; }
    };
    let mut r0 = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, hijo0 as i64, 0, &mut r0 as *mut UserRegs as usize) < 0 { return 1; }
    let ins_main = instruccion_en(hijo0, main);
    let mut reserva = 0x18u64;
    if let Some(resto) = ins_main.texto.strip_prefix("sub rsp, ") {
        if let Some(v) = parse_u64(resto.trim()) { reserva = v; }
    }
    let marco = (r0.rsp - 8 - reserva) & !7;
    let _ = sys_ptrace(PTRACE_DETACH, hijo0 as i64, 0, 0);
    let _ = waitpid(hijo0 as i32, &mut st, 0);
    const TAM: u64 = 32;
    if !es_pila(marco) || !es_pila(marco + TAM - 1) {
        println!("[SESSION-FAIL] el búfer 0x{:016x}+{} no está en la pila del objetivo", marco, TAM);
        return 1;
    }
    let trozos = match split_watch_range(marco, TAM, 4) {
        Some(t) => t,
        None => { println!("[SESSION-FAIL] el búfer no se puede repartir en 4 ranuras"); return 1; }
    };
    println!("[SESSION-BUF-SCAN] marco de <main> derivado del prólogo: 0x{:016x} ({} B reservados); búfer vigilado = [0x{:016x}, 0x{:016x})",
             marco, reserva, marco, marco + TAM);

    // ── Fase A: las cuatro ranuras cubren el búfer completo ─────────────────
    let hijo_a = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    let mut ranuras: Vec<(i64, u64, u64)> = Vec::new();
    for (a, l) in trozos.iter() {
        let slot = sys_ptrace(PTRACE_SETWATCHPOINT, hijo_a as i64, *a as usize, watch_cfg(*l, DR7_RW_WRITE));
        if slot < 0 { println!("[SESSION-FAIL] el kernel rechazó el trozo 0x{:016x}", a); return 1; }
        ranuras.push((slot, *a, *l));
    }
    let activas = leer_watch(hijo_a);
    println!("[SESSION-BUF-ARMED] {} ranuras armadas sobre el búfer ({} confirmadas por el kernel):", ranuras.len(), activas.len());
    for (slot, a, l) in ranuras.iter() {
        println!("  DR{} -> [0x{:016x}, 0x{:016x})  desplazamiento=+{}", slot, a, a + l, a - marco);
    }
    let mut golpes: Vec<(u64, u64, u64, u64)> = Vec::new(); // (ranura, desplazamiento, valor, rip)
    let mut mascara = 0u8;
    let mut atribuidos_bien = true;
    let mut salida_a: Option<i32> = None;
    for _ in 0..64 {
        if sys_ptrace(PTRACE_CONT, hijo_a as i64, 0, 0) < 0 { break; }
        let r = waitpid(hijo_a as i32, &mut st, WUNTRACED);
        if r != hijo_a as i64 { break; }
        if wifexited(st) { salida_a = Some(wexitstatus(st)); break; }
        if !wifstopped(st) { break; }
        let mut regs = UserRegs::default();
        let _ = sys_ptrace(PTRACE_GETREGS, hijo_a as i64, 0, &mut regs as *mut UserRegs as usize);
        match leer_trapinfo(hijo_a) {
            Some(ti) if ti.slot < 4 => {
                let dentro = ti.watch_addr >= marco && ti.watch_addr < marco + TAM;
                if !dentro { atribuidos_bien = false; }
                let desp = ti.watch_addr.wrapping_sub(marco);
                let valor = peek_u64(hijo_a, ti.watch_addr).unwrap_or(0);
                mascara |= 1 << ti.slot;
                println!("[SESSION-BUF-HIT] #{} ranura=DR{} (DR6={:#x}) trozo=[+{}, +{}) valor={:#x} RIP=0x{:016x} <{}>",
                         golpes.len() + 1, ti.slot, ti.dr6, desp, desp + 8, valor, regs.rip,
                         simbolizar(&syms, regs.rip).unwrap_or_else(|| String::from("?")));
                golpes.push((ti.slot, desp, valor, regs.rip));
            }
            _ => {
                println!("[SESSION-BUF-STOP] parada sin ranura atribuible (RIP=0x{:016x}); se reanuda", regs.rip);
            }
        }
    }
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_a as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_a as i64, 0, 0);
    if salida_a.is_none() { let _ = waitpid(hijo_a as i32, &mut st, 0); }
    let ranuras_distintas = mascara.count_ones();
    println!("[SESSION-BUF-STATS] paradas={} ranuras distintas que dispararon={} (máscara DR={:#06b}) todas dentro del búfer={} salida del objetivo={:?}",
             golpes.len(), ranuras_distintas, mascara, atribuidos_bien, salida_a);
    let ok_a = golpes.len() >= 2 && ranuras_distintas >= 2 && atribuidos_bien && activas.len() == trozos.len();

    // ── Fase B: sólo la mitad alta del búfer: la mitad baja debe callar ─────
    println!("[SESSION-COND-FASE] arrancando fase B (condicion VERDADERA)");
    let hijo_b = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    println!("[SESSION-COND-FASE] fase B: objetivo lanzado y detenido en execve (pid={})", hijo_b);
    let bajo_tocado: Vec<u64> = golpes.iter().filter(|g| g.1 < TAM / 2).map(|g| g.1).collect();
    for (a, l) in trozos.iter().filter(|(a, _)| *a >= marco + TAM / 2) {
        if sys_ptrace(PTRACE_SETWATCHPOINT, hijo_b as i64, *a as usize, watch_cfg(*l, DR7_RW_WRITE)) < 0 { return 1; }
    }
    println!("[SESSION-BUF-HALF] vigilada sólo la mitad alta [0x{:016x}, 0x{:016x}); la fase A tocó desplazamientos bajos {:?}",
             marco + TAM / 2, marco + TAM, bajo_tocado);
    let mut paradas_b = 0usize;
    let mut paradas_b_bajas = 0usize;
    let mut salida_b: Option<i32> = None;
    for _ in 0..64 {
        if sys_ptrace(PTRACE_CONT, hijo_b as i64, 0, 0) < 0 { break; }
        let r = waitpid(hijo_b as i32, &mut st, WUNTRACED);
        if r != hijo_b as i64 { break; }
        if wifexited(st) { salida_b = Some(wexitstatus(st)); break; }
        if !wifstopped(st) { break; }
        paradas_b += 1;
        if let Some(ti) = leer_trapinfo(hijo_b) {
            if ti.slot < 4 && ti.watch_addr < marco + TAM / 2 { paradas_b_bajas += 1; }
        }
    }
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_b as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_b as i64, 0, 0);
    if salida_b.is_none() { let _ = waitpid(hijo_b as i32, &mut st, 0); }
    println!("[SESSION-BUF-SILENT] con la mitad baja sin vigilar: paradas={} (atribuidas a la mitad baja={}) salida del objetivo={:?}",
             paradas_b, paradas_b_bajas, salida_b);
    let ok_b = paradas_b_bajas == 0 && !bajo_tocado.is_empty() && paradas_b < golpes.len();

    if ok_a && ok_b {
        println!("[SESSION-BUF-PASS] búfer de {} B repartido entre {} ranuras DR0-DR3: cada parada atribuida por el DR6 real", TAM, trozos.len());
        println!("                   al trozo tocado, y los trozos sin ranura no detienen al objetivo");
        0
    } else {
        println!("[SESSION-FAIL] el ensayo del búfer repartido no se completó (completo={} mitad={})", ok_a, ok_b);
        1
    }
}

/// Vigilancias que el kernel confirma para el objetivo: si es el proceso que
/// está en el CPU, corresponden a los registros DR0-DR3 leídos del procesador.
fn leer_watch(pid: u64) -> Vec<(u64, u64, u64)> {
    let mut out = Vec::new();
    let mut buf = [0u8; 41];
    let n = sys_ptrace(PTRACE_GETWATCHPOINTS, pid as i64, 0, buf.as_mut_ptr() as usize);
    if n <= 0 { return out; }
    for i in 0..(n as usize).min(4) {
        let mut b = [0u8; 8];
        b.copy_from_slice(&buf[1 + i * 8..9 + i * 8]);
        out.push((u64::from_ne_bytes(b), buf[33 + i] as u64, buf[37 + i] as u64));
    }
    out
}

pub(super) fn cmd_watch_list(pid: u64) -> i32 {
    let wps = cargar_wps(pid);
    if wps.is_empty() {
        println!("[dbg] la imagen '{}' no tiene vigilancias registradas (archivo {})", clave_imagen(pid), ruta_estado(pid));
        return 0;
    }
    let previos = leer_watch(pid);
    let mut rearmados = 0usize;
    for (addr, len, rw, _n) in wps.iter() {
        if !previos.iter().any(|(a, _, _)| a == addr) {
            if sys_ptrace(PTRACE_SETWATCHPOINT, pid as i64, *addr as usize, watch_cfg(*len, *rw)) >= 0 {
                rearmados += 1;
            }
        }
    }
    let activos = leer_watch(pid);
    println!("PUNTOS DE VIGILANCIA POR HARDWARE DE {} (imagen '{}', registros DR0-DR3)", pid, clave_imagen(pid));
    for (addr, len_code, rw) in activos.iter() {
        println!("  0x{:016x}  longitud={}B  acceso={}  (leído del CPU)", addr,
                 match *len_code { 0 => 1, 1 => 2, 3 => 4, _ => 8 },
                 if *rw == DR7_RW_WRITE { "escritura" } else { "lectura/escritura" });
    }
    println!("[WATCH-VERIFIED] {}/{} vigilancias activas en el objetivo{}",
             activos.len(), wps.len(), if rearmados > 0 { " (rearmadas sobre el programa)" } else { "" });
    if activos.len() >= wps.len() { 0 } else { 1 }
}

pub(super) fn cmd_watch_clear(pid: u64) -> i32 {
    let r = sys_ptrace(PTRACE_CLEARWATCHPOINTS, pid as i64, 0, 0);
    if r < 0 {
        println!("[WATCH-FAIL] CLEARWATCHPOINTS falló (error {})", r);
        return 1;
    }
    let bps = cargar_bps(pid);
    let _ = guardar_estado(pid, &bps, &[]);
    let restantes = leer_watch(pid);
    println!("[WATCH-CLEARED] vigilancias desarmadas en pid={} (quedan {} activas)", pid, restantes.len());
    0
}
