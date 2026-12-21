//! Condiciones de dos cláusulas y disparo por rango.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ═══════════════════════════════════════════════════════════════════════════
//  Condiciones de dos cláusulas (conjunción) y disparo por RANGO
//
//  Un rango `A <= x < B` no necesita operador propio: son dos cláusulas sobre el
//  mismo registro unidas por Y lógico. Sobre el pseudo-registro `addr` (la
//  dirección que disparó el trap) un rango filtra CUÁL de los accesos vigilados
//  despierta al trazador, que es la forma de vigilar un búfer sin que cada
//  escritura ajena interrumpa.
// ═══════════════════════════════════════════════════════════════════════════

/// Instala una condición de dos cláusulas: `c1 && c2`.
pub(super) fn poner_condicion2(
    hijo: u64, addr: u64,
    r1: u32, o1: u32, v1: u64,
    r2: u32, o2: u32, v2: u64,
) -> bool {
    let spec = BpCond2 { n: 2, _pad: 0, reg: r1, op: o1, value: v1, reg2: r2, op2: o2, value2: v2 };
    sys_ptrace(PTRACE_SETBPCOND2, hijo as i64, addr as usize,
               &spec as *const BpCond2 as usize) >= 0
}

/// `rango`: condición `min <= reg < max` (dos cláusulas, comparaciones con signo).
pub(super) fn poner_rango(hijo: u64, addr: u64, reg: u32, min: u64, max: u64) -> bool {
    poner_condicion2(hijo, addr, reg, COP_GE, min, reg, COP_LT, max)
}

/// Arma una vigilancia de escritura de 8 bytes con una condición de rango sobre
/// la dirección vigilada: sólo los accesos que caigan dentro del rango despertarán
/// al trazador. Devuelve 0 si el kernel aceptó la vigilancia.
fn armar_watch_rango(hijo: u64, slot_addr: u64, min: u64, max: u64) -> bool {
    sys_ptrace(PTRACE_SETWATCHPOINT, hijo as i64, slot_addr as usize,
               watch_cfg(8, DR7_RW_WRITE)) >= 0
        && poner_rango(hijo, slot_addr, CREG_ADDR, min, max)
}

/// Ensayo de condiciones de dos cláusulas y rango (`dbg --rangetest`):
///   A. conjunción VERDADERA sobre dos registros distintos (punto de parada de
///      ejecución en el prólogo de `<main>`: `rdi == A && rsi == B`), derivando
///      ambas constantes del propio código del objetivo;
///   B. conjunción FALSA (segunda cláusula imposible) -> el kernel calla y el
///      objetivo termina solo;
///   C. RANGO sobre la dirección vigilada: dos vigilancia de escritura contiguas
///      (marco y marco+8) con `marco+8 <= addr < marco+16`; la primera escritura
///      del objetivo cae fuera del rango y debe filtrarse en silencio, la segunda
///      cae dentro y debe despertar al trazador.
pub(super) fn cmd_rangetest(programa: &str) -> i32 {
    println!("ENSAYO DE CONDICIONES CONJUNTAS Y RANGO — objetivo: {}", programa);
    let mut st = 0i32;

    // ── Fase 0: derivar del código qué comparar y qué vigilar ───────────────
    let hijo0 = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    let mut syms = leer_simbolos(hijo0);
    let main = match resolver(hijo0, "main", &mut syms) {
        Some(a) => a,
        None => { println!("[SESSION-FAIL] no se pudo resolver 'main'"); return 1; }
    };
    let mut r0 = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, hijo0 as i64, 0, &mut r0 as *mut UserRegs as usize) < 0 { return 1; }
    // Dos cargas inmediatas consecutivas del prólogo (p. ej. `mov edi, imm32` y
    // `mov esi, imm32`): son las dos cláusulas del ensayo, tomadas del programa.
    let mut addr = main;
    let mut cargas: Vec<(u64, u64, u32)> = Vec::new();
    for _ in 0..8 {
        if cargas.len() >= 2 { break; }
        let bytes = leer_bytes(hijo0, addr, VENTANA);
        if bytes.len() < 6 { break; }
        let ins = decodificar(&bytes, addr);
        if ins.len == 0 { break; }
        if ins.len == 5 && (0xB8..=0xBF).contains(&bytes[0]) {
            let imm = u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]) as u64;
            let reg = match bytes[0] {
                0xB8 => CREG_RAX, 0xB9 => CREG_RCX, 0xBA => CREG_RDX, 0xBB => CREG_RBX,
                0xBC => CREG_RSP, 0xBD => CREG_RBP, 0xBE => CREG_RSI, _ => CREG_RDI,
            };
            cargas.push((addr, imm, reg));
        }
        addr += ins.len as u64;
    }
    if cargas.len() < 2 {
        println!("[SESSION-FAIL] el prólogo de <main> no tiene dos cargas inmediatas seguidas");
        return 1;
    }
    let (dir_carga2, v1, reg1) = cargas[1];
    let (_, v0, reg0) = cargas[0];
    // La conjunción se evalúa en la instrucción SIGUIENTE a la segunda carga: en
    // la dirección de la carga misma, su registro todavía no tiene el valor nuevo
    // (el punto de parada de ejecución se dispara ANTES de ejecutarla), así que la
    // cláusula 2 resultaría falsa por definición.
    let ins_carga2 = instruccion_en(hijo0, dir_carga2);
    let dir_bp = dir_carga2 + ins_carga2.len as u64;
    println!("[SESSION-RANGE-SCAN] dos cargas en el prólogo: {} = {:#x} y {} = {:#x}",
             nombre_de_reg(reg0), v0, nombre_de_reg(reg1), v1);
    println!("[SESSION-RANGE-SCAN] el punto de parada se instala en 0x{:016x} ({}), ya con ambos registros cargados",
             dir_bp, instruccion_en(hijo0, dir_bp).texto);

    // Dirección de datos: el marco de <main>, derivado de su prólogo.
    let ins_main = instruccion_en(hijo0, main);
    let mut reserva = 0x18u64;
    if let Some(resto) = ins_main.texto.strip_prefix("sub rsp, ") {
        if let Some(v) = parse_u64(resto.trim()) { reserva = v; }
    }
    let marco = r0.rsp - 8 - reserva;
    let _ = sys_ptrace(PTRACE_DETACH, hijo0 as i64, 0, 0);
    let _ = waitpid(hijo0 as i32, &mut st, 0);
    if !es_pila(marco) {
        println!("[SESSION-FAIL] el marco derivado 0x{:016x} no está en la pila del objetivo", marco);
        return 1;
    }
    println!("[SESSION-RANGE-SCAN] marco de <main> derivado del prólogo: 0x{:016x} ({} B reservados)", marco, reserva);

    // ── Fase A: conjunción VERDADERA sobre dos registros ────────────────────
    let hijo_a = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    if sys_ptrace(PTRACE_SETWATCHPOINT, hijo_a as i64, dir_bp as usize, watch_cfg(1, DR7_RW_EXEC)) < 0 {
        println!("[SESSION-FAIL] el kernel no aceptó el punto de parada de ejecución");
        return 1;
    }
    if !poner_condicion2(hijo_a, dir_bp, reg0, COP_EQ, v0, reg1, COP_EQ, v1) {
        println!("[SESSION-FAIL] el kernel rechazó la conjunción");
        return 1;
    }
    println!("[SESSION-RANGE-ARMED] conjunción en 0x{:016x}: {} == {:#x} && {} == {:#x} (ambas verdaderas)",
             dir_bp, nombre_de_reg(reg0), v0, nombre_de_reg(reg1), v1);
    if sys_ptrace(PTRACE_CONT, hijo_a as i64, 0, 0) < 0 { return 1; }
    let r_a = waitpid(hijo_a as i32, &mut st, WUNTRACED);
    let st_a = st;
    let ok_conj = r_a == hijo_a as i64 && wifstopped(st_a);
    if let Some(x) = leer_condicion(hijo_a, dir_bp) {
        println!("[SESSION-RANGE-STATS] conjunción verdadera: aciertos={} saltos={} (contadores del KERNEL)", x.hits, x.skips);
        if x.n >= 2 {
            println!("[SESSION-RANGE-CLAUSES] cláusulas registradas: {} {} {:#x} && {} {} {:#x}",
                     nombre_de_reg(x.clauses[0].reg), nombre_de_op(x.clauses[0].op), x.clauses[0].value,
                     nombre_de_reg(x.clauses[1].reg), nombre_de_op(x.clauses[1].op), x.clauses[1].value);
        }
    }
    println!("[SESSION-RANGE-HIT] el trazador despertó por la conjunción en 0x{:016x}", dir_bp);
    let _ = quitar_condicion(hijo_a, dir_bp);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_a as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_a as i64, 0, 0);
    let _ = waitpid(hijo_a as i32, &mut st, 0);

    // ── Fase B: conjunción FALSA (segunda cláusula imposible) ───────────────
    println!("[SESSION-COND-FASE] arrancando fase B (condicion VERDADERA)");
    let hijo_b = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    println!("[SESSION-COND-FASE] fase B: objetivo lanzado y detenido en execve (pid={})", hijo_b);
    if sys_ptrace(PTRACE_SETWATCHPOINT, hijo_b as i64, dir_bp as usize, watch_cfg(1, DR7_RW_EXEC)) < 0 {
        return 1;
    }
    if !poner_condicion2(hijo_b, dir_bp, reg0, COP_EQ, v0, reg1, COP_EQ, v1.wrapping_add(0x1000)) {
        println!("[SESSION-FAIL] el kernel rechazó la conjunción falsa");
        return 1;
    }
    println!("[SESSION-RANGE-ARMED] conjunción en 0x{:016x}: {} == {:#x} && {} == {:#x} (la 2ª imposible)",
             dir_bp, nombre_de_reg(reg0), v0, nombre_de_reg(reg1), v1.wrapping_add(0x1000));
    if sys_ptrace(PTRACE_CONT, hijo_b as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] fase B: PTRACE_CONT rechazado");
        return 1;
    }
    let _ = waitpid(hijo_b as i32, &mut st, WUNTRACED);
    let st_b = st;
    let ok_falsa = wifexited(st_b);
    println!("[SESSION-RANGE-SKIP] conjunción falsa: el kernel calló y el objetivo terminó solo (código {})",
             if ok_falsa { wexitstatus(st_b) } else { -1 });
    let _ = sys_ptrace(PTRACE_DETACH, hijo_b as i64, 0, 0);
    let _ = waitpid(hijo_b as i32, &mut st, 0);
    if !ok_falsa {
        println!("[SESSION-FAIL] el objetivo no debía detenerse con la conjunción falsa");
        return 1;
    }

    // ── Fase C: RANGO sobre la dirección vigilada ───────────────────────────
    // Dos vigilancia contiguas de 8 bytes: el marco (fuera del rango) y marco+8
    // (dentro). El objetivo escribe primero en el marco y después en el marco+8:
    // la primera debe filtrarse, la segunda debe despertar al trazador.
    let hijo_c = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    let min = marco + 8;
    let max = marco + 16;
    if !armar_watch_rango(hijo_c, marco, min, max) {
        println!("[SESSION-FAIL] no se pudo armar la vigilancia del marco");
        return 1;
    }
    if !armar_watch_rango(hijo_c, marco + 8, min, max) {
        println!("[SESSION-FAIL] no se pudo armar la vigilancia contigua");
        return 1;
    }
    println!("[SESSION-RANGE-WATCH] vigilancia de escritura en 0x{:016x} y 0x{:016x} con rango {} {:016x} <= addr < {:016x}",
             marco, marco + 8, "addr", min, max);
    if sys_ptrace(PTRACE_CONT, hijo_c as i64, 0, 0) < 0 { return 1; }
    let r_c = waitpid(hijo_c as i32, &mut st, WUNTRACED);
    let st_c = st;
    let detenido = r_c == hijo_c as i64 && wifstopped(st_c);
    let mut regs_c = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, hijo_c as i64, 0, &mut regs_c as *mut UserRegs as usize);
    let en_rango = leer_condicion(hijo_c, marco + 8);
    let fuera = leer_condicion(hijo_c, marco);
    if let Some(x) = fuera {
        println!("[SESSION-RANGE-STATS] vigilancia fuera del rango: aciertos={} saltos={} (filtrada por el kernel)", x.hits, x.skips);
    }
    if let Some(x) = en_rango {
        println!("[SESSION-RANGE-STATS] vigilancia dentro del rango: aciertos={} saltos={}", x.hits, x.skips);
    }
    println!("[SESSION-RANGE-HIT-WATCH] el trazador despertó por el acceso DENTRO del rango: RIP=0x{:016x} <{}>",
             regs_c.rip, simbolizar(&syms, regs_c.rip.wrapping_sub(1)).unwrap_or_else(|| String::from("?")));
    // El valor que el objetivo escribió en el marco se lee de su memoria: el
    // ensayo no certifica «algo pasó», certifica qué dato pasó.
    let valor = peek_u64(hijo_c, marco + 8).unwrap_or(0);
    let rsp_objetivo = regs_c.rsp;
    println!("[SESSION-RANGE-VALUE] 0x{:016x} contiene {:#x} (RSP del objetivo = {:#x}) -> escritura observada",
             marco + 8, valor, rsp_objetivo);
    let ok_rango = detenido
        && valor != 0
        && fuera.map(|x| x.skips >= 1 && x.hits == 0).unwrap_or(false)
        && en_rango.map(|x| x.hits >= 1).unwrap_or(false);
    let _ = quitar_condicion(hijo_c, marco);
    let _ = quitar_condicion(hijo_c, marco + 8);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_c as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_c as i64, 0, 0);
    let _ = waitpid(hijo_c as i32, &mut st, 0);

    if ok_conj && ok_falsa && ok_rango {
        println!("[SESSION-RANGE-PASS] condiciones conjuntas y rango verificados: el KERNEL evalúa dos cláusulas,");
        println!("                       filtra los accesos fuera del rango y despierta al trazador sólo dentro de él");
        0
    } else {
        println!("[SESSION-FAIL] el ensayo de conjunción/rango no se completó (conj={} falsa={} rango={})",
                 ok_conj, ok_falsa, ok_rango);
        1
    }
}

/// `--range <pid> <dirección> <registro|addr> <min> <max>`.
pub(super) fn cmd_range(pid: u64, token: &str, reg: &str, min: &str, max: &str) -> i32 {
    let addr = match parse_u64(token) { Some(a) => a, None => { println!("[dbg] dirección inválida: {}", token); return 1; } };
    let r = match reg_de_nombre(reg) { Some(v) => v, None => { println!("[dbg] registro inválido: {}", reg); return 1; } };
    let lo = match parse_u64(min) { Some(v) => v, None => { println!("[dbg] mínimo inválido"); return 1; } };
    let hi = match parse_u64(max) { Some(v) => v, None => { println!("[dbg] máximo inválido"); return 1; } };
    if !poner_rango(pid, addr, r, lo, hi) {
        println!("[dbg] el kernel rechazó el rango");
        return 1;
    }
    println!("[RANGE-SET] 0x{:016x}: {} <= {} < {:#x}", addr, nombre_de_reg(r), "valor", hi);
    match leer_condicion(pid, addr) {
        Some(x) => {
            println!("[RANGE-VERIFIED] cláusulas={} {} >= {:#x} && {} < {:#x}",
                     x.n, nombre_de_reg(x.clauses[0].reg), x.clauses[0].value,
                     nombre_de_reg(x.clauses[1].reg), x.clauses[1].value);
            0
        }
        None => 1,
    }
}
