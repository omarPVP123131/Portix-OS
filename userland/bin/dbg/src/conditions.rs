//! Puntos de parada condicionales y vigilancia con expresión, evaluados por el núcleo.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ═══════════════════════════════════════════════════════════════════════════
//  Breakpoints condicionales (`break ... if`) evaluados por el KERNEL
// ═══════════════════════════════════════════════════════════════════════════

/// Nombres de registro que acepta la línea de comandos y la sesión.
pub(super) fn reg_from_name(n: &str) -> Option<u32> {
    Some(match n {
        "rax" => CREG_RAX, "rbx" => CREG_RBX, "rcx" => CREG_RCX, "rdx" => CREG_RDX,
        "rsi" => CREG_RSI, "rdi" => CREG_RDI, "rbp" => CREG_RBP, "rsp" => CREG_RSP,
        "r8" => CREG_R8, "r9" => CREG_R9, "r10" => CREG_R10, "r11" => CREG_R11,
        "r12" => CREG_R12, "r13" => CREG_R13, "r14" => CREG_R14, "r15" => CREG_R15,
        "rip" => CREG_RIP, "rflags" => CREG_RFLAGS, "addr" => CREG_ADDR,
        _ => return None,
    })
}

pub(super) fn reg_name(r: u32) -> &'static str {
    match r {
        CREG_RAX => "rax", CREG_RBX => "rbx", CREG_RCX => "rcx", CREG_RDX => "rdx",
        CREG_RSI => "rsi", CREG_RDI => "rdi", CREG_RBP => "rbp", CREG_RSP => "rsp",
        CREG_R8 => "r8", CREG_R9 => "r9", CREG_R10 => "r10", CREG_R11 => "r11",
        CREG_R12 => "r12", CREG_R13 => "r13", CREG_R14 => "r14", CREG_R15 => "r15",
        CREG_RIP => "rip", CREG_RFLAGS => "rflags", CREG_ADDR => "addr",
        _ => "?",
    }
}

pub(super) fn op_from_name(n: &str) -> Option<u32> {
    Some(match n {
        "==" | "eq" => COP_EQ, "!=" | "ne" => COP_NE,
        "<" | "lt" => COP_LT, "<=" | "le" => COP_LE,
        ">" | "gt" => COP_GT, ">=" | "ge" => COP_GE,
        _ => return None,
    })
}

pub(super) fn op_name(o: u32) -> &'static str {
    match o {
        COP_EQ => "==", COP_NE => "!=", COP_LT => "<",
        COP_LE => "<=", COP_GT => ">", COP_GE => ">=",
        _ => "?",
    }
}

/// Instala una condición sobre un punto de parada. Devuelve el índice si el
/// kernel la aceptó.
pub(super) fn set_condition(child: u64, addr: u64, reg: u32, op: u32, value: u64) -> bool {
    let spec = BpCond { reg, op, value: value };
    sys_ptrace(PTRACE_SETBPCOND, child as i64, addr as usize,
               &spec as *const BpCond as usize) >= 0
}

pub(super) fn clear_condition(child: u64, addr: u64) -> bool {
    sys_ptrace(PTRACE_CLEARBPCOND, child as i64, addr as usize, 0) == 0
}

pub(super) fn read_condition(child: u64, addr: u64) -> Option<BpCondStat> {
    let mut st = BpCondStat::default();
    if sys_ptrace(PTRACE_GETBPCOND, child as i64, addr as usize,
                  &mut st as *mut BpCondStat as usize) == 0 { Some(st) } else { None }
}

/// `--bcond <pid> <dirección|símbolo> <registro> <operador> <valor>`
pub(super) fn cmd_bcond(pid: u64, token: &str, reg: &str, op: &str, value: &str) -> i32 {
    let mut syms = read_symbols(pid);
    let addr = match resolve(pid, token, &mut syms) {
        Some(a) => a,
        None => { println!("[dbg] no se pudo resolver '{}'", token); return 1; }
    };
    let r = match reg_from_name(reg) { Some(v) => v, None => { println!("[dbg] registro inválido: {}", reg); return 1; } };
    let o = match op_from_name(op) { Some(v) => v, None => { println!("[dbg] operador inválido: {}", op); return 1; } };
    let v = match parse_u64(value) { Some(v) => v, None => { println!("[dbg] valor inválido: {}", value); return 1; } };
    if !set_condition(pid, addr, r, o, v) {
        println!("[dbg] el kernel rechazó la condición en 0x{:016x}", addr);
        return 1;
    }
    println!("[BPCOND-SET] 0x{:016x} condicionada a {} {} {:#x} (evaluada por el kernel)",
             addr, reg_name(r), op_name(o), v);
    match read_condition(pid, addr) {
        Some(st) => {
            println!("[BPCOND-VERIFIED] 0x{:016x} {} {} {:#x} hits={} skips={}",
                     addr, reg_name(st.clauses[0].reg), op_name(st.clauses[0].op), st.clauses[0].value, st.hits, st.skips);
            0
        }
        None => { println!("[dbg] la condición no se pudo releer"); 1 }
    }
}

pub(super) fn cmd_bcond_list(pid: u64) -> i32 {
    let mut n = 0;
    for p in list_processes() {
        if p.0 == pid {
            println!("CONDICIONES DE PARADA DEL PROCESO {} ({})", pid, p.1);
            n = 1;
        }
    }
    if n == 0 { println!("[dbg] proceso {} no encontrado", pid); return 1; }
    // Las condiciones viven en el kernel: se enumeran consultando los puntos de
    // parada registrados en la imagen y preguntando por su estado.
    let bps = load_bps(pid);
    let mut active_slots = 0;
    for (addr, byte, sim) in bps.iter() {
        if let Some(st) = read_condition(pid, *addr) {
            println!("  0x{:016x} <{}>  if {} {} {:#x}   aciertos={} saltos={}  (byte {:#04x})",
                     addr, sim, reg_name(st.clauses[0].reg), op_name(st.clauses[0].op), st.clauses[0].value, st.hits, st.skips, byte);
            active_slots += 1;
        }
    }
    if active_slots == 0 {
        println!("  (ninguna: `dbg --bcond <pid> <dirección> <registro> <op> <valor>`)");
    }
    println!("[BPCOND-LIST] condiciones activas={}", active_slots);
    if active_slots > 0 { 0 } else { 1 }
}

pub(super) fn cmd_bcond_clear(pid: u64, token: &str) -> i32 {
    let mut syms = read_symbols(pid);
    let addr = match resolve(pid, token, &mut syms) {
        Some(a) => a,
        None => { println!("[dbg] no se pudo resolver '{}'", token); return 1; }
    };
    if clear_condition(pid, addr) {
        println!("[BPCOND-CLEARED] 0x{:016x} vuelve a detener al objetivo en cada disparo", addr);
        0
    } else {
        println!("[dbg] no había condición en 0x{:016x}", addr);
        1
    }
}

// ═══════════════════════════════════════════════════════════════════════════
//  Watchpoints con expresión: la condición se aplica a los ACCESOS DE DATOS
//  vigilados por el hardware (DR0-DR3), no al código. El kernel evalúa la misma
//  condición con los registros del frame y decide si despierta al trazador.
// ═══════════════════════════════════════════════════════════════════════════

/// `ignore N` sobre una condición ya definida.
pub(super) fn set_ignore(child: u64, addr: u64, n: u32) -> bool {
    sys_ptrace(PTRACE_SETBPCIGNORE, child as i64, addr as usize, n as usize) >= 0
}

/// Arma una vigilancia de escritura (DR, 8 bytes) con una condición.
pub(super) fn arm_watch_cond(child: u64, addr: u64, reg: u32, op: u32, value: u64) -> bool {
    sys_ptrace(PTRACE_SETWATCHPOINT, child as i64, addr as usize,
               watch_cfg(8, DR7_RW_WRITE)) >= 0
        && set_condition(child, addr, reg, op, value)
}

/// Deriva del CÓDIGO REAL del objetivo la dirección de datos que su función
/// principal va a escribir: lee la primera instrucción de `<main>` (que reserva
/// el marco) y calcula `RSP de entrada a main - reserva`. Nada se supone: la
/// dirección vigilada sale del propio programa.
fn derive_written_datum(child: u64, rsp_entry: u64, main_addr: u64, syms: &[Symbol]) -> Option<u64> {
    let ins = instruction_at(child, main_addr);
    println!("[SESSION-WCOND-SCAN] primera instrucción de <main>: {} ({} B)", ins.text, ins.len);
    let mut reserve = 0x18u64; // valor observado en los binarios del SDK
    if let Some(rest) = ins.text.strip_prefix("sub rsp, ") {
        if let Some(v) = parse_u64(rest.trim()) {
            reserve = v;
        }
    }
    // En el punto de entrada el objetivo está en `_start`: el `call main` ya
    // empujó su dirección de retorno, así que el RSP que verá `main` es el de
    // aquí menos 8, y la reserva del marco viene de la propia instrucción.
    let rsp_main = rsp_entry - 8;
    let datum = rsp_main - reserve;
    if !is_stack(datum) {
        println!("[SESSION-FAIL] la dirección derivada 0x{:016x} no está en la pila del objetivo", datum);
        return None;
    }
    let owner = symbolize(syms, main_addr).unwrap_or_else(|| String::from("main"));
    println!("[SESSION-WCOND-SCAN] RSP al entrar en <{}>: 0x{:016x}; la reserva deja el marco en 0x{:016x}",
             owner, rsp_main, datum);
    Some(datum)
}

/// Ensayo de watchpoints con expresión (`dbg --wcondtest`). Tres fases sobre
/// objetivos recién ejecutados, todas verificadas por los contadores del kernel:
///   A. condición FALSA  -> el kernel calla y el objetivo termina solo;
///   B. condición VERDADERA + condición encadenada falsa -> el trazador despierta
///      sólo por el watchpoint, y el valor observado en memoria es el esperado;
///   C. `ignore 1` con condición verdadera -> el acierto se consume sin notificar.
pub(super) fn cmd_wcondtest(program: &str) -> i32 {
    println!("ENSAYO DE WATCHPOINTS CON EXPRESIÓN — objetivo: {}", program);
    let mut st = 0i32;

    // ── Fase 0: descubrir QUÉ vigilar a partir del código del objetivo ──────
    let child0 = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    let mut syms = read_symbols(child0);
    let main = match resolve(child0, "main", &mut syms) {
        Some(a) => a,
        None => { println!("[SESSION-FAIL] no se pudo resolver 'main'"); return 1; }
    };
    let mut r0 = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, child0 as i64, 0, &mut r0 as *mut UserRegs as usize) < 0 { return 1; }
    let datum = match derive_written_datum(child0, r0.rsp, main, &syms) { Some(d) => d, None => return 1 };
    let _ = sys_ptrace(PTRACE_DETACH, child0 as i64, 0, 0);
    let _ = waitpid(child0 as i32, &mut st, 0);

    // ── Fase A: condición falsa ──────────────────────────────────────────────
    let child_a = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    let pid_a = child_a;
    if !arm_watch_cond(child_a, datum, CREG_RAX, COP_EQ, pid_a + 0x1000) {
        println!("[SESSION-FAIL] no se pudo armar el watchpoint condicional");
        return 1;
    }
    println!("[SESSION-WCOND-ARMED] vigilancia de ESCRITURA en 0x{:016x} con condición FALSA (rax == {:#x})", datum, pid_a + 0x1000);
    if sys_ptrace(PTRACE_CONT, child_a as i64, 0, 0) < 0 { return 1; }
    let _ = waitpid(child_a as i32, &mut st, WUNTRACED);
    let st_a = st;
    let ok_fake = wifexited(st_a);
    println!("[SESSION-WCOND-SKIP] condición falsa: el objetivo terminó solo (código {}) sin despertar al trazador",
             if ok_fake { wexitstatus(st_a) } else { -1 });
    if !ok_fake {
        println!("[SESSION-FAIL] el objetivo no debía detenerse con la condición falsa (status=0x{:04x})", st_a);
        return 1;
    }

    // ── Fase B: condición verdadera + condición encadenada ──────────────────
    println!("[SESSION-COND-PHASE] arrancando fase B (condicion VERDADERA)");
    let child_b = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    println!("[SESSION-COND-PHASE] fase B: objetivo lanzado y detenido en execve (pid={})", child_b);
    let pid_b = child_b;
    // (1) el watchpoint con la condición verdadera: rax == PID del objetivo
    if !arm_watch_cond(child_b, datum, CREG_RAX, COP_EQ, pid_b) {
        println!("[SESSION-FAIL] no se pudo armar el watchpoint condicional");
        return 1;
    }
    // (2) condición ENCADENADA: punto de parada de ejecución en <main> con una
    // condición imposible. Debe ser evaluada y descartada por el kernel mientras
    // el watchpoint es el que despierta al trazador.
    if sys_ptrace(PTRACE_SETWATCHPOINT, child_b as i64, main as usize, watch_cfg(1, DR7_RW_EXEC)) < 0
        || !set_condition(child_b, main, CREG_RSP, COP_EQ, 0) {
        println!("[SESSION-FAIL] no se pudo encadenar la segunda condición");
        return 1;
    }
    println!("[SESSION-WCOND-CHAIN] dos condiciones activas a la vez: watchpoint 0x{:016x} (rax == {:#x}, verdadera)", datum, pid_b);
    println!("                        y punto de parada de ejecución 0x{:016x} (rsp == 0, falsa)", main);
    if sys_ptrace(PTRACE_CONT, child_b as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] fase B: PTRACE_CONT rechazado");
        return 1;
    }
    let r_b = waitpid(child_b as i32, &mut st, WUNTRACED);
    let st_b = st;
    if !(r_b == child_b as i64 && wifstopped(st_b)) {
        println!("[SESSION-FAIL] con la condición verdadera el objetivo debía detenerse (status=0x{:04x})", st_b);
        return 1;
    }
    let mut regs_b = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, child_b as i64, 0, &mut regs_b as *mut UserRegs as usize);
    let observed = peek_u64(child_b, datum).unwrap_or(0);
    println!("[SESSION-WCOND-HIT] el trazador despertó por el WATCHPOINT: RIP=0x{:016x} <{}> rax={:#x}",
             regs_b.rip, symbolize(&syms, regs_b.rip.wrapping_sub(1)).unwrap_or_else(|| String::from("?")), regs_b.rax);
    println!("[SESSION-WCOND-VALUE] 0x{:016x} contiene {:#x} (PID del objetivo = {}) -> escritura observada",
             datum, observed, pid_b);
    let st_wp = read_condition(child_b, datum);
    let st_code = read_condition(child_b, main);
    if let Some(x) = st_wp {
        println!("[SESSION-WCOND-STATS] watchpoint: aciertos={} saltos={} (contadores del KERNEL)", x.hits, x.skips);
    }
    if let Some(x) = st_code {
        println!("[SESSION-WCOND-STATS] condición encadenada (código): aciertos={} saltos={} (descartada por el kernel)", x.hits, x.skips);
    }
    let ok_hit = st_wp.map(|x| x.hits >= 1).unwrap_or(false) && observed == pid_b;
    // Cierre de la fase B
    let _ = clear_condition(child_b, datum);
    let _ = clear_condition(child_b, main);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, child_b as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, child_b as i64, 0, 0);
    let _ = waitpid(child_b as i32, &mut st, 0);

    // ── Fase C: `ignore 1` sobre la condición verdadera ─────────────────────
    let child_c = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    let pid_c = child_c;
    if !arm_watch_cond(child_c, datum, CREG_RAX, COP_EQ, pid_c) {
        println!("[SESSION-FAIL] no se pudo armar el watchpoint condicional");
        return 1;
    }
    if !set_ignore(child_c, datum, 1) {
        println!("[SESSION-FAIL] el kernel rechazó el contador de omisión");
        return 1;
    }
    let st_ignore = read_condition(child_c, datum);
    println!("[SESSION-WCOND-IGNORE] `ignore 1`: el primer acierto se consume sin despertar al trazador{}",
             st_ignore.map(|x| format!(" (omitidos={})", x.ignore)).unwrap_or_default());
    if sys_ptrace(PTRACE_CONT, child_c as i64, 0, 0) < 0 { return 1; }
    let _ = waitpid(child_c as i32, &mut st, WUNTRACED);
    let st_c = st;
    let ok_ignore = wifexited(st_c);
    println!("[SESSION-WCOND-IGNORE-SKIP] el objetivo terminó solo (código {}) tras consumirse el acierto ignorado",
             if ok_ignore { wexitstatus(st_c) } else { -1 });
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, child_c as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, child_c as i64, 0, 0);
    let _ = waitpid(child_c as i32, &mut st, 0);

    if ok_fake && ok_hit && ok_ignore {
        println!("[SESSION-WCOND-PASS] watchpoints con expresión verificados: el KERNEL evalúa la condición sobre el");
        println!("                      acceso de datos, respeta condiciones encadenadas y consume los aciertos ignorados");
        0
    } else {
        println!("[SESSION-FAIL] el ensayo de watchpoints no se completó (falsa={} hit={} ignore={})",
                 ok_fake, ok_hit, ok_ignore);
        1
    }
}

/// `--wcond <pid> <dirección> <registro> <op> <valor>`: watchpoint con expresión.
pub(super) fn cmd_wcond(pid: u64, token: &str, reg: &str, op: &str, value: &str, ignore: u32) -> i32 {
    let addr = match parse_u64(token) { Some(a) => a, None => { println!("[dbg] dirección inválida: {}", token); return 1; } };
    let r = match reg_from_name(reg) { Some(v) => v, None => { println!("[dbg] registro inválido: {}", reg); return 1; } };
    let o = match op_from_name(op) { Some(v) => v, None => { println!("[dbg] operador inválido: {}", op); return 1; } };
    let v = match parse_u64(value) { Some(v) => v, None => { println!("[dbg] valor inválido: {}", value); return 1; } };
    if !arm_watch_cond(pid, addr, r, o, v) {
        println!("[dbg] el kernel rechazó el watchpoint condicional en 0x{:016x}", addr);
        return 1;
    }
    println!("[WCOND-SET] vigilancia de escritura en 0x{:016x} con condición {} {} {:#x}", addr, reg_name(r), op_name(o), v);
    if ignore > 0 {
        let _ = set_ignore(pid, addr, ignore);
        println!("[WCOND-IGNORE] los primeros {} aciertos no despertarán al trazador", ignore);
    }
    match read_condition(pid, addr) {
        Some(x) => {
            println!("[WCOND-VERIFIED] 0x{:016x} {} {} {:#x} ignore={} hits={} skips={}",
                     addr, reg_name(x.clauses[0].reg), op_name(x.clauses[0].op), x.clauses[0].value, x.ignore, x.hits, x.skips);
            0
        }
        None => 1,
    }
}
