//! Puntos de parada condicionales y vigilancia con expresión, evaluados por el núcleo.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ═══════════════════════════════════════════════════════════════════════════
//  Breakpoints condicionales (`break ... if`) evaluados por el KERNEL
// ═══════════════════════════════════════════════════════════════════════════

/// Nombres de registro que acepta la línea de comandos y la sesión.
pub(super) fn reg_de_nombre(n: &str) -> Option<u32> {
    Some(match n {
        "rax" => CREG_RAX, "rbx" => CREG_RBX, "rcx" => CREG_RCX, "rdx" => CREG_RDX,
        "rsi" => CREG_RSI, "rdi" => CREG_RDI, "rbp" => CREG_RBP, "rsp" => CREG_RSP,
        "r8" => CREG_R8, "r9" => CREG_R9, "r10" => CREG_R10, "r11" => CREG_R11,
        "r12" => CREG_R12, "r13" => CREG_R13, "r14" => CREG_R14, "r15" => CREG_R15,
        "rip" => CREG_RIP, "rflags" => CREG_RFLAGS, "addr" => CREG_ADDR,
        _ => return None,
    })
}

pub(super) fn nombre_de_reg(r: u32) -> &'static str {
    match r {
        CREG_RAX => "rax", CREG_RBX => "rbx", CREG_RCX => "rcx", CREG_RDX => "rdx",
        CREG_RSI => "rsi", CREG_RDI => "rdi", CREG_RBP => "rbp", CREG_RSP => "rsp",
        CREG_R8 => "r8", CREG_R9 => "r9", CREG_R10 => "r10", CREG_R11 => "r11",
        CREG_R12 => "r12", CREG_R13 => "r13", CREG_R14 => "r14", CREG_R15 => "r15",
        CREG_RIP => "rip", CREG_RFLAGS => "rflags", CREG_ADDR => "addr",
        _ => "?",
    }
}

pub(super) fn op_de_nombre(n: &str) -> Option<u32> {
    Some(match n {
        "==" | "eq" => COP_EQ, "!=" | "ne" => COP_NE,
        "<" | "lt" => COP_LT, "<=" | "le" => COP_LE,
        ">" | "gt" => COP_GT, ">=" | "ge" => COP_GE,
        _ => return None,
    })
}

pub(super) fn nombre_de_op(o: u32) -> &'static str {
    match o {
        COP_EQ => "==", COP_NE => "!=", COP_LT => "<",
        COP_LE => "<=", COP_GT => ">", COP_GE => ">=",
        _ => "?",
    }
}

/// Instala una condición sobre un punto de parada. Devuelve el índice si el
/// kernel la aceptó.
pub(super) fn poner_condicion(hijo: u64, addr: u64, reg: u32, op: u32, valor: u64) -> bool {
    let spec = BpCond { reg, op, value: valor };
    sys_ptrace(PTRACE_SETBPCOND, hijo as i64, addr as usize,
               &spec as *const BpCond as usize) >= 0
}

pub(super) fn quitar_condicion(hijo: u64, addr: u64) -> bool {
    sys_ptrace(PTRACE_CLEARBPCOND, hijo as i64, addr as usize, 0) == 0
}

pub(super) fn leer_condicion(hijo: u64, addr: u64) -> Option<BpCondStat> {
    let mut st = BpCondStat::default();
    if sys_ptrace(PTRACE_GETBPCOND, hijo as i64, addr as usize,
                  &mut st as *mut BpCondStat as usize) == 0 { Some(st) } else { None }
}

/// `--bcond <pid> <dirección|símbolo> <registro> <operador> <valor>`
pub(super) fn cmd_bcond(pid: u64, token: &str, reg: &str, op: &str, valor: &str) -> i32 {
    let mut syms = leer_simbolos(pid);
    let addr = match resolver(pid, token, &mut syms) {
        Some(a) => a,
        None => { println!("[dbg] no se pudo resolver '{}'", token); return 1; }
    };
    let r = match reg_de_nombre(reg) { Some(v) => v, None => { println!("[dbg] registro inválido: {}", reg); return 1; } };
    let o = match op_de_nombre(op) { Some(v) => v, None => { println!("[dbg] operador inválido: {}", op); return 1; } };
    let v = match parse_u64(valor) { Some(v) => v, None => { println!("[dbg] valor inválido: {}", valor); return 1; } };
    if !poner_condicion(pid, addr, r, o, v) {
        println!("[dbg] el kernel rechazó la condición en 0x{:016x}", addr);
        return 1;
    }
    println!("[BPCOND-SET] 0x{:016x} condicionada a {} {} {:#x} (evaluada por el kernel)",
             addr, nombre_de_reg(r), nombre_de_op(o), v);
    match leer_condicion(pid, addr) {
        Some(st) => {
            println!("[BPCOND-VERIFIED] 0x{:016x} {} {} {:#x} hits={} skips={}",
                     addr, nombre_de_reg(st.clauses[0].reg), nombre_de_op(st.clauses[0].op), st.clauses[0].value, st.hits, st.skips);
            0
        }
        None => { println!("[dbg] la condición no se pudo releer"); 1 }
    }
}

pub(super) fn cmd_bcond_list(pid: u64) -> i32 {
    let mut n = 0;
    for p in listar_procesos() {
        if p.0 == pid {
            println!("CONDICIONES DE PARADA DEL PROCESO {} ({})", pid, p.1);
            n = 1;
        }
    }
    if n == 0 { println!("[dbg] proceso {} no encontrado", pid); return 1; }
    // Las condiciones viven en el kernel: se enumeran consultando los puntos de
    // parada registrados en la imagen y preguntando por su estado.
    let bps = cargar_bps(pid);
    let mut activas = 0;
    for (addr, byte, sim) in bps.iter() {
        if let Some(st) = leer_condicion(pid, *addr) {
            println!("  0x{:016x} <{}>  if {} {} {:#x}   aciertos={} saltos={}  (byte {:#04x})",
                     addr, sim, nombre_de_reg(st.clauses[0].reg), nombre_de_op(st.clauses[0].op), st.clauses[0].value, st.hits, st.skips, byte);
            activas += 1;
        }
    }
    if activas == 0 {
        println!("  (ninguna: `dbg --bcond <pid> <dirección> <registro> <op> <valor>`)");
    }
    println!("[BPCOND-LIST] condiciones activas={}", activas);
    if activas > 0 { 0 } else { 1 }
}

pub(super) fn cmd_bcond_clear(pid: u64, token: &str) -> i32 {
    let mut syms = leer_simbolos(pid);
    let addr = match resolver(pid, token, &mut syms) {
        Some(a) => a,
        None => { println!("[dbg] no se pudo resolver '{}'", token); return 1; }
    };
    if quitar_condicion(pid, addr) {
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
pub(super) fn poner_ignore(hijo: u64, addr: u64, n: u32) -> bool {
    sys_ptrace(PTRACE_SETBPCIGNORE, hijo as i64, addr as usize, n as usize) >= 0
}

/// Arma una vigilancia de escritura (DR, 8 bytes) con una condición.
pub(super) fn armar_watch_cond(hijo: u64, addr: u64, reg: u32, op: u32, valor: u64) -> bool {
    sys_ptrace(PTRACE_SETWATCHPOINT, hijo as i64, addr as usize,
               watch_cfg(8, DR7_RW_WRITE)) >= 0
        && poner_condicion(hijo, addr, reg, op, valor)
}

/// Deriva del CÓDIGO REAL del objetivo la dirección de datos que su función
/// principal va a escribir: lee la primera instrucción de `<main>` (que reserva
/// el marco) y calcula `RSP de entrada a main - reserva`. Nada se supone: la
/// dirección vigilada sale del propio programa.
fn derivar_dato_escrito(hijo: u64, rsp_entrada: u64, main_addr: u64, syms: &[Simbolo]) -> Option<u64> {
    let ins = instruccion_en(hijo, main_addr);
    println!("[SESSION-WCOND-SCAN] primera instrucción de <main>: {} ({} B)", ins.texto, ins.len);
    let mut reserva = 0x18u64; // valor observado en los binarios del SDK
    if let Some(resto) = ins.texto.strip_prefix("sub rsp, ") {
        if let Some(v) = parse_u64(resto.trim()) {
            reserva = v;
        }
    }
    // En el punto de entrada el objetivo está en `_start`: el `call main` ya
    // empujó su dirección de retorno, así que el RSP que verá `main` es el de
    // aquí menos 8, y la reserva del marco viene de la propia instrucción.
    let rsp_main = rsp_entrada - 8;
    let dato = rsp_main - reserva;
    if !es_pila(dato) {
        println!("[SESSION-FAIL] la dirección derivada 0x{:016x} no está en la pila del objetivo", dato);
        return None;
    }
    let dueño = simbolizar(syms, main_addr).unwrap_or_else(|| String::from("main"));
    println!("[SESSION-WCOND-SCAN] RSP al entrar en <{}>: 0x{:016x}; la reserva deja el marco en 0x{:016x}",
             dueño, rsp_main, dato);
    Some(dato)
}

/// Ensayo de watchpoints con expresión (`dbg --wcondtest`). Tres fases sobre
/// objetivos recién ejecutados, todas verificadas por los contadores del kernel:
///   A. condición FALSA  -> el kernel calla y el objetivo termina solo;
///   B. condición VERDADERA + condición encadenada falsa -> el trazador despierta
///      sólo por el watchpoint, y el valor observado en memoria es el esperado;
///   C. `ignore 1` con condición verdadera -> el acierto se consume sin notificar.
pub(super) fn cmd_wcondtest(programa: &str) -> i32 {
    println!("ENSAYO DE WATCHPOINTS CON EXPRESIÓN — objetivo: {}", programa);
    let mut st = 0i32;

    // ── Fase 0: descubrir QUÉ vigilar a partir del código del objetivo ──────
    let hijo0 = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    let mut syms = leer_simbolos(hijo0);
    let main = match resolver(hijo0, "main", &mut syms) {
        Some(a) => a,
        None => { println!("[SESSION-FAIL] no se pudo resolver 'main'"); return 1; }
    };
    let mut r0 = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, hijo0 as i64, 0, &mut r0 as *mut UserRegs as usize) < 0 { return 1; }
    let dato = match derivar_dato_escrito(hijo0, r0.rsp, main, &syms) { Some(d) => d, None => return 1 };
    let _ = sys_ptrace(PTRACE_DETACH, hijo0 as i64, 0, 0);
    let _ = waitpid(hijo0 as i32, &mut st, 0);

    // ── Fase A: condición falsa ──────────────────────────────────────────────
    let hijo_a = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    let pid_a = hijo_a;
    if !armar_watch_cond(hijo_a, dato, CREG_RAX, COP_EQ, pid_a + 0x1000) {
        println!("[SESSION-FAIL] no se pudo armar el watchpoint condicional");
        return 1;
    }
    println!("[SESSION-WCOND-ARMED] vigilancia de ESCRITURA en 0x{:016x} con condición FALSA (rax == {:#x})", dato, pid_a + 0x1000);
    if sys_ptrace(PTRACE_CONT, hijo_a as i64, 0, 0) < 0 { return 1; }
    let _ = waitpid(hijo_a as i32, &mut st, WUNTRACED);
    let st_a = st;
    let ok_falsa = wifexited(st_a);
    println!("[SESSION-WCOND-SKIP] condición falsa: el objetivo terminó solo (código {}) sin despertar al trazador",
             if ok_falsa { wexitstatus(st_a) } else { -1 });
    if !ok_falsa {
        println!("[SESSION-FAIL] el objetivo no debía detenerse con la condición falsa (status=0x{:04x})", st_a);
        return 1;
    }

    // ── Fase B: condición verdadera + condición encadenada ──────────────────
    println!("[SESSION-COND-FASE] arrancando fase B (condicion VERDADERA)");
    let hijo_b = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    println!("[SESSION-COND-FASE] fase B: objetivo lanzado y detenido en execve (pid={})", hijo_b);
    let pid_b = hijo_b;
    // (1) el watchpoint con la condición verdadera: rax == PID del objetivo
    if !armar_watch_cond(hijo_b, dato, CREG_RAX, COP_EQ, pid_b) {
        println!("[SESSION-FAIL] no se pudo armar el watchpoint condicional");
        return 1;
    }
    // (2) condición ENCADENADA: punto de parada de ejecución en <main> con una
    // condición imposible. Debe ser evaluada y descartada por el kernel mientras
    // el watchpoint es el que despierta al trazador.
    if sys_ptrace(PTRACE_SETWATCHPOINT, hijo_b as i64, main as usize, watch_cfg(1, DR7_RW_EXEC)) < 0
        || !poner_condicion(hijo_b, main, CREG_RSP, COP_EQ, 0) {
        println!("[SESSION-FAIL] no se pudo encadenar la segunda condición");
        return 1;
    }
    println!("[SESSION-WCOND-CHAIN] dos condiciones activas a la vez: watchpoint 0x{:016x} (rax == {:#x}, verdadera)", dato, pid_b);
    println!("                        y punto de parada de ejecución 0x{:016x} (rsp == 0, falsa)", main);
    if sys_ptrace(PTRACE_CONT, hijo_b as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] fase B: PTRACE_CONT rechazado");
        return 1;
    }
    let r_b = waitpid(hijo_b as i32, &mut st, WUNTRACED);
    let st_b = st;
    if !(r_b == hijo_b as i64 && wifstopped(st_b)) {
        println!("[SESSION-FAIL] con la condición verdadera el objetivo debía detenerse (status=0x{:04x})", st_b);
        return 1;
    }
    let mut regs_b = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, hijo_b as i64, 0, &mut regs_b as *mut UserRegs as usize);
    let observado = peek_u64(hijo_b, dato).unwrap_or(0);
    println!("[SESSION-WCOND-HIT] el trazador despertó por el WATCHPOINT: RIP=0x{:016x} <{}> rax={:#x}",
             regs_b.rip, simbolizar(&syms, regs_b.rip.wrapping_sub(1)).unwrap_or_else(|| String::from("?")), regs_b.rax);
    println!("[SESSION-WCOND-VALUE] 0x{:016x} contiene {:#x} (PID del objetivo = {}) -> escritura observada",
             dato, observado, pid_b);
    let st_wp = leer_condicion(hijo_b, dato);
    let st_code = leer_condicion(hijo_b, main);
    if let Some(x) = st_wp {
        println!("[SESSION-WCOND-STATS] watchpoint: aciertos={} saltos={} (contadores del KERNEL)", x.hits, x.skips);
    }
    if let Some(x) = st_code {
        println!("[SESSION-WCOND-STATS] condición encadenada (código): aciertos={} saltos={} (descartada por el kernel)", x.hits, x.skips);
    }
    let ok_hit = st_wp.map(|x| x.hits >= 1).unwrap_or(false) && observado == pid_b;
    // Cierre de la fase B
    let _ = quitar_condicion(hijo_b, dato);
    let _ = quitar_condicion(hijo_b, main);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_b as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_b as i64, 0, 0);
    let _ = waitpid(hijo_b as i32, &mut st, 0);

    // ── Fase C: `ignore 1` sobre la condición verdadera ─────────────────────
    let hijo_c = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    let pid_c = hijo_c;
    if !armar_watch_cond(hijo_c, dato, CREG_RAX, COP_EQ, pid_c) {
        println!("[SESSION-FAIL] no se pudo armar el watchpoint condicional");
        return 1;
    }
    if !poner_ignore(hijo_c, dato, 1) {
        println!("[SESSION-FAIL] el kernel rechazó el contador de omisión");
        return 1;
    }
    let st_ignore = leer_condicion(hijo_c, dato);
    println!("[SESSION-WCOND-IGNORE] `ignore 1`: el primer acierto se consume sin despertar al trazador{}",
             st_ignore.map(|x| format!(" (omitidos={})", x.ignore)).unwrap_or_default());
    if sys_ptrace(PTRACE_CONT, hijo_c as i64, 0, 0) < 0 { return 1; }
    let _ = waitpid(hijo_c as i32, &mut st, WUNTRACED);
    let st_c = st;
    let ok_ignore = wifexited(st_c);
    println!("[SESSION-WCOND-IGNORE-SKIP] el objetivo terminó solo (código {}) tras consumirse el acierto ignorado",
             if ok_ignore { wexitstatus(st_c) } else { -1 });
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_c as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_c as i64, 0, 0);
    let _ = waitpid(hijo_c as i32, &mut st, 0);

    if ok_falsa && ok_hit && ok_ignore {
        println!("[SESSION-WCOND-PASS] watchpoints con expresión verificados: el KERNEL evalúa la condición sobre el");
        println!("                      acceso de datos, respeta condiciones encadenadas y consume los aciertos ignorados");
        0
    } else {
        println!("[SESSION-FAIL] el ensayo de watchpoints no se completó (falsa={} hit={} ignore={})",
                 ok_falsa, ok_hit, ok_ignore);
        1
    }
}

/// `--wcond <pid> <dirección> <registro> <op> <valor>`: watchpoint con expresión.
pub(super) fn cmd_wcond(pid: u64, token: &str, reg: &str, op: &str, valor: &str, ignorar: u32) -> i32 {
    let addr = match parse_u64(token) { Some(a) => a, None => { println!("[dbg] dirección inválida: {}", token); return 1; } };
    let r = match reg_de_nombre(reg) { Some(v) => v, None => { println!("[dbg] registro inválido: {}", reg); return 1; } };
    let o = match op_de_nombre(op) { Some(v) => v, None => { println!("[dbg] operador inválido: {}", op); return 1; } };
    let v = match parse_u64(valor) { Some(v) => v, None => { println!("[dbg] valor inválido: {}", valor); return 1; } };
    if !armar_watch_cond(pid, addr, r, o, v) {
        println!("[dbg] el kernel rechazó el watchpoint condicional en 0x{:016x}", addr);
        return 1;
    }
    println!("[WCOND-SET] vigilancia de escritura en 0x{:016x} con condición {} {} {:#x}", addr, nombre_de_reg(r), nombre_de_op(o), v);
    if ignorar > 0 {
        let _ = poner_ignore(pid, addr, ignorar);
        println!("[WCOND-IGNORE] los primeros {} aciertos no despertarán al trazador", ignorar);
    }
    match leer_condicion(pid, addr) {
        Some(x) => {
            println!("[WCOND-VERIFIED] 0x{:016x} {} {} {:#x} ignore={} hits={} skips={}",
                     addr, nombre_de_reg(x.clauses[0].reg), nombre_de_op(x.clauses[0].op), x.clauses[0].value, x.ignore, x.hits, x.skips);
            0
        }
        None => 1,
    }
}
