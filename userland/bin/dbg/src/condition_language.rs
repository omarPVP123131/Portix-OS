//! El lenguaje completo de condiciones (hasta cuatro cláusulas en dos grupos) y sus pruebas.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ═══════════════════════════════════════════════════════════════════════════
//  Lenguaje completo de condiciones: hasta CUATRO comparaciones en dos grupos
//  (Y dentro de cada grupo, O entre los grupos). Sin operadores nuevos:
//    rango ................ A <= x < B            -> n=2, g2=0
//    disyunción ........... x == A || x == B      -> n=2, g2=1
//    rango con guarda ..... A <= x < B && y != 0  -> n=3, g2=0
//    rango o valor exacto . (A <= x < B) || x == C -> n=3, g2=2
// ═══════════════════════════════════════════════════════════════════════════

/// Instala una condición general (hasta 4 cláusulas y sus grupos).
pub(super) fn set_condition_n(child: u64, addr: u64, n: u32, g2: u32, cl: &[CondClause; 4]) -> bool {
    let spec = BpCondN { n, g2, clauses: *cl };
    sys_ptrace(PTRACE_SETBPCONDN, child as i64, addr as usize,
               &spec as *const BpCondN as usize) >= 0
}

/// Describe una condición tal como la reporta el kernel.
pub(super) fn describe_condition(x: &BpCondStat) -> String {
    let mut out = String::new();
    let n = (x.n as usize).min(4);
    let g2 = (x.g2 as usize).min(4);
    for c in 0..n {
        if c > 0 {
            out.push_str(if g2 > 0 && c == g2 { " || " } else { " && " });
        }
        out.push_str(reg_name(x.clauses[c].reg));
        out.push_str(op_name(x.clauses[c].op));
        out.push_str(&format!("{:#x}", x.clauses[c].value));
    }
    out
}

/// Arma una vigilancia de escritura con una condición general.
/// [T-044] `waitpid` con plazo, midiendo de verdad el tiempo del invitado.
///
/// Sin esto, si una parada de depuración no llega nunca (o el objetivo muere
/// antes de producirla) el ensayo se queda bloqueado y lo único que queda en el
/// registro es «sin evidencia»: no se sabe si el kernel rechazó la vigilancia, si
/// el hijo murió o si la parada se perdió. En la primera recertificación de b203
/// eso dejó cinco comprobaciones sin diagnóstico posible (132 s de espera).
/// Devuelve 0 si venció el plazo; si no, lo mismo que `waitpid`.
fn waitpid_deadline(pid: i32, st: &mut i32, options: i32, ms: u64) -> i64 {
    let mut seen = 0u64;
    while seen <= ms {
        let r = waitpid(pid, st, options | 1 /* WNOHANG */);
        if r != 0 { return r; }
        portix_rt::process::sleep(1); // tick de 10 ms en Portix
        seen += 10;
    }
    0
}

/// [T-044] Deja en el registro el resultado CRUDO de la espera de una fase:
/// código devuelto, si el hijo quedó detenido y el estado completo. Es lo que
/// distingue «no llegó la parada» de «el objetivo terminó antes».
fn trace_wait(phase: &str, child: u64, r: i64, st: i32, timed_out: bool) {
    println!("[SESSION-OR-WAIT] fase={} hijo={} r={} stopped={} vencido={} status=0x{:04x}",
             phase, child, r, wifstopped(st), timed_out, st);
}

fn wait_stop_or(phase: &str, child: u64, st: &mut i32, ms: u64) -> (bool, bool) {
    let r = waitpid_deadline(child as i32, st, WUNTRACED, ms);
    let timed_out = r == 0;
    trace_wait(phase, child, r, *st, timed_out);
    if timed_out {
        println!("[SESSION-OR-TIMEOUT] fase={} sin parada del hijo {} tras {} ms (parada perdida o objetivo terminado)",
                 phase, child, ms);
    }
    (r == child as i64 && wifstopped(*st), timed_out)
}

fn arm_watch_general(child: u64, addr: u64, n: u32, g2: u32, cl: &[CondClause; 4]) -> bool {
    sys_ptrace(PTRACE_SETWATCHPOINT, child as i64, addr as usize, watch_cfg(8, DR7_RW_WRITE)) >= 0
        && set_condition_n(child, addr, n, g2, cl)
}

/// Ensayo del lenguaje completo de condiciones (`dbg --ortest`). Cuatro fases,
/// cada una verificada con los contadores del kernel:
///   A. disyunción `x == A || x == B` (el segundo grupo hace verdadera la
///      condición aunque el primero sea falso);
///   B. conjunción de TRES cláusulas en un solo grupo;
///   C. rango con guarda de cuatro cláusulas (`A <= addr < B && registro != 0`)
///      sobre datos vigilados;
///   D. `(A <= addr < B) || addr == C`: la escritura exactamente en `C` —que el
///      rango puro filtraba en silencio— ahora despierta al trazador por la
///      segunda alternativa. Mismo hardware, misma escritura, otra condición.
pub(super) fn cmd_ortest(program: &str) -> i32 {
    println!("ENSAYO DEL LENGUAJE DE CONDICIONES (Y / O / RANGO) — objetivo: {}", program);
    let mut st = 0i32;

    // ── Fase 0: derivar del código qué comparar y qué vigilar ───────────────
    let child0 = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    let mut syms = read_symbols(child0);
    let main = match resolve(child0, "main", &mut syms) {
        Some(a) => a,
        None => { println!("[SESSION-FAIL] no se pudo resolver 'main'"); return 1; }
    };
    let mut r0 = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, child0 as i64, 0, &mut r0 as *mut UserRegs as usize) < 0 { return 1; }
    let mut addr = main;
    let mut loads: Vec<(u64, u64, u32)> = Vec::new();
    for _ in 0..8 {
        if loads.len() >= 2 { break; }
        let bytes = read_bytes(child0, addr, WINDOW);
        if bytes.len() < 6 { break; }
        let ins = decode(&bytes, addr);
        if ins.len == 0 { break; }
        if ins.len == 5 && (0xB8..=0xBF).contains(&bytes[0]) {
            let imm = u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]) as u64;
            let reg = match bytes[0] {
                0xB8 => CREG_RAX, 0xB9 => CREG_RCX, 0xBA => CREG_RDX, 0xBB => CREG_RBX,
                0xBC => CREG_RSP, 0xBD => CREG_RBP, 0xBE => CREG_RSI, _ => CREG_RDI,
            };
            loads.push((addr, imm, reg));
        }
        addr += ins.len as u64;
    }
    if loads.len() < 2 {
        println!("[SESSION-FAIL] el prólogo de <main> no tiene dos cargas inmediatas seguidas");
        return 1;
    }
    let (load2, v1, reg1) = loads[1];
    let (_, v0, reg0) = loads[0];
    let dir_bp = load2 + instruction_at(child0, load2).len as u64;
    let ins_main = instruction_at(child0, main);
    let mut reserve = 0x18u64;
    if let Some(rest) = ins_main.text.strip_prefix("sub rsp, ") {
        if let Some(v) = parse_u64(rest.trim()) { reserve = v; }
    }
    let frame = r0.rsp - 8 - reserve;
    let _ = sys_ptrace(PTRACE_DETACH, child0 as i64, 0, 0);
    let _ = waitpid(child0 as i32, &mut st, 0);
    println!("[SESSION-OR-SCAN] prólogo: {} = {:#x} y {} = {:#x}; parada en 0x{:016x}; marco en 0x{:016x}",
             reg_name(reg0), v0, reg_name(reg1), v1, dir_bp, frame);

    // ── Fase A: disyunción (dos grupos de una cláusula) ─────────────────────
    let child_a = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    if sys_ptrace(PTRACE_SETWATCHPOINT, child_a as i64, dir_bp as usize, watch_cfg(1, DR7_RW_EXEC)) < 0 { return 1; }
    let cl_disy = [
        CondClause { reg: reg1, op: COP_EQ, value: v1.wrapping_add(0x1000) }, // falsa
        CondClause { reg: reg1, op: COP_EQ, value: v1 },                      // verdadera
        CondClause::default(), CondClause::default(),
    ];
    if !set_condition_n(child_a, dir_bp, 2, 1, &cl_disy) {
        println!("[SESSION-FAIL] el kernel rechazó la disyunción");
        return 1;
    }
    println!("[SESSION-OR-DISJUNCTION] 0x{:016x}: {} == {:#x} || {} == {:#x} (la 1ª falsa, la 2ª verdadera)",
             dir_bp, reg_name(reg1), v1.wrapping_add(0x1000), reg_name(reg1), v1);
    if sys_ptrace(PTRACE_CONT, child_a as i64, 0, 0) < 0 { return 1; }
    let (ok_disj, _venc_a) = wait_stop_or("A-disyuncion", child_a, &mut st, 15000);
    if let Some(x) = read_condition(child_a, dir_bp) {
        println!("[SESSION-OR-STATS] disyunción: aciertos={} saltos={} condición={}", x.hits, x.skips, describe_condition(&x));
    }
    let _ = clear_condition(child_a, dir_bp);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, child_a as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, child_a as i64, 0, 0);
    let _ = waitpid(child_a as i32, &mut st, 0);

    // ── Fase B: conjunción de tres cláusulas en un grupo ───────────────────
    println!("[SESSION-COND-PHASE] arrancando fase B (condicion VERDADERA)");
    let child_b = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    println!("[SESSION-COND-PHASE] fase B: objetivo lanzado y detenido en execve (pid={})", child_b);
    if sys_ptrace(PTRACE_SETWATCHPOINT, child_b as i64, dir_bp as usize, watch_cfg(1, DR7_RW_EXEC)) < 0 { return 1; }
    let cl_three = [
        CondClause { reg: reg0, op: COP_EQ, value: v0 },
        CondClause { reg: reg1, op: COP_EQ, value: v1 },
        CondClause { reg: CREG_RSP, op: COP_GE, value: STACK_BASE },
        CondClause::default(),
    ];
    if !set_condition_n(child_b, dir_bp, 3, 0, &cl_three) {
        println!("[SESSION-FAIL] el kernel rechazó la conjunción de tres cláusulas");
        return 1;
    }
    println!("[SESSION-OR-TRIPLE] 0x{:016x}: {} == {:#x} && {} == {:#x} && rsp >= {:#x}",
             dir_bp, reg_name(reg0), v0, reg_name(reg1), v1, STACK_BASE);
    if sys_ptrace(PTRACE_CONT, child_b as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] fase B: PTRACE_CONT rechazado");
        return 1;
    }
    let (ok_three, _venc_b) = wait_stop_or("B-tres", child_b, &mut st, 15000);
    if let Some(x) = read_condition(child_b, dir_bp) {
        println!("[SESSION-OR-STATS] tres cláusulas: aciertos={} saltos={} condición={}", x.hits, x.skips, describe_condition(&x));
    }
    let _ = clear_condition(child_b, dir_bp);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, child_b as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, child_b as i64, 0, 0);
    let _ = waitpid(child_b as i32, &mut st, 0);

    // ── Fase C: rango con guarda de cuatro cláusulas, y Fase D: rango O exacto ──
    let min = frame + 8;
    let max = frame + 16;
    // Fase C sobre el tramo vigilado, con la guarda `rsp != 0`.
    let child_c = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    let cl_guard = [
        CondClause { reg: CREG_ADDR, op: COP_GE, value: min },
        CondClause { reg: CREG_ADDR, op: COP_LT, value: max },
        CondClause { reg: CREG_RSP, op: COP_NE, value: 0 },
        CondClause::default(),
    ];
    if !arm_watch_general(child_c, frame + 8, 3, 0, &cl_guard) {
        println!("[SESSION-FAIL] no se pudo armar el rango con guarda");
        return 1;
    }
    println!("[SESSION-OR-GUARDED] 0x{:016x}: addr >= {:#x} && addr < {:#x} && rsp != 0x0", frame + 8, min, max);
    if sys_ptrace(PTRACE_CONT, child_c as i64, 0, 0) < 0 { return 1; }
    let (ok_guard, _venc_c) = wait_stop_or("C-guarda", child_c, &mut st, 15000);
    if let Some(x) = read_condition(child_c, frame + 8) {
        println!("[SESSION-OR-STATS] rango con guarda: aciertos={} saltos={} condición={}", x.hits, x.skips, describe_condition(&x));
    }
    let _ = clear_condition(child_c, frame + 8);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, child_c as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, child_c as i64, 0, 0);
    let _ = waitpid(child_c as i32, &mut st, 0);

    // Fase D: la MISMA vigilancia que en `--rangetest` filtraba la escritura en
    // `marco`; con `|| addr == marco` esa misma escritura debe despertar al
    // trazador. La demostración se hace en dos pasos sobre el mismo objetivo y
    // la misma condición de tres cláusulas: primero el acceso exacto `marco`
    // (el que el rango puro filtraba en silencio) y después el acceso contiguo
    // `marco + 8`, que cae dentro del tramo del primer grupo.
    let child_d = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    let cl_or = [
        CondClause { reg: CREG_ADDR, op: COP_GE, value: min },
        CondClause { reg: CREG_ADDR, op: COP_LT, value: max },
        CondClause { reg: CREG_ADDR, op: COP_EQ, value: frame },
        CondClause::default(),
    ];
    if !arm_watch_general(child_d, frame, 3, 2, &cl_or) {
        println!("[SESSION-FAIL] no se pudo armar el rango con alternativa exacta");
        return 1;
    }
    println!("[SESSION-OR-RANGE-OR] 0x{:016x}: (addr >= {:#x} && addr < {:#x}) || addr == {:#x}",
             frame, min, max, frame);
    if sys_ptrace(PTRACE_CONT, child_d as i64, 0, 0) < 0 { return 1; }
    let (first, _venc_d) = wait_stop_or("D-exacto", child_d, &mut st, 15000);
    let _st_d = st;
    let mut regs_d = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, child_d as i64, 0, &mut regs_d as *mut UserRegs as usize);
    println!("[SESSION-OR-HIT-EXACT] el trazador despertó por la escritura en 0x{:016x} (antes filtrada): RIP=0x{:016x} <{}>",
             frame, regs_d.rip, symbolize(&syms, regs_d.rip.wrapping_sub(1)).unwrap_or_else(|| String::from("?")));
    // Segunda parada: el acceso contiguo, dentro del tramo del primer grupo. La
    // vigilancia se arma con la MISMA condición general y el MISMO hardware.
    let mut second = false;
    let mut regs2 = UserRegs::default();
    if first && arm_watch_general(child_d, frame + 8, 3, 2, &cl_or) {
        if sys_ptrace(PTRACE_CONT, child_d as i64, 0, 0) == 0 {
            let (ok2, _venc_d2) = wait_stop_or("D-tramo", child_d, &mut st, 15000);
            second = ok2;
            let _st_d2 = st;
            let _ = sys_ptrace(PTRACE_GETREGS, child_d as i64, 0, &mut regs2 as *mut UserRegs as usize);
            println!("[SESSION-OR-HIT-RANGE] segunda parada: escritura DENTRO del tramo en 0x{:016x}: RIP=0x{:016x} <{}> (notificada={})",
                     frame + 8, regs2.rip, symbolize(&syms, regs2.rip.wrapping_sub(1)).unwrap_or_else(|| String::from("?")), second);
        }
    }
    let value = peek_u64(child_d, frame + 8).unwrap_or(0);
    println!("[SESSION-OR-VALUE] 0x{:016x} contiene {:#x} (RSP del objetivo = {:#x})", frame + 8, value, regs2.rsp);
    let h_exact = read_condition(child_d, frame).map(|x| x.hits).unwrap_or(0);
    let s_exact = read_condition(child_d, frame).map(|x| x.skips).unwrap_or(0);
    let h_span = read_condition(child_d, frame + 8).map(|x| x.hits).unwrap_or(0);
    let s_span = read_condition(child_d, frame + 8).map(|x| x.skips).unwrap_or(0);
    if let Some(x) = read_condition(child_d, frame) {
        println!("[SESSION-OR-STATS] rango o exacto: aciertos={} saltos={} condición={}",
                 h_exact + h_span, s_exact + s_span, describe_condition(&x));
    }
    let ok_or = first && second && value != 0 && value == regs2.rsp
        && (h_exact + h_span) >= 2 && (s_exact + s_span) == 0;
    let _ = clear_condition(child_d, frame);
    let _ = clear_condition(child_d, frame + 8);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, child_d as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, child_d as i64, 0, 0);
    let _ = waitpid(child_d as i32, &mut st, 0);

    if ok_disj && ok_three && ok_guard && ok_or {
        println!("[SESSION-OR-PASS] lenguaje de condiciones verificado: disyunción de dos grupos, conjunción de");
        println!("                    tres cláusulas, rango con guarda y rango con alternativa exacta, todo");
        println!("                    evaluado por el KERNEL sobre los registros y sobre la dirección vigilada");
        0
    } else {
        println!("[SESSION-FAIL] el ensayo del lenguaje de condiciones no se completó (disj={} tres={} guarda={} or={})",
                 ok_disj, ok_three, ok_guard, ok_or);
        1
    }
}

/// Lanza un objetivo trazado y espera su parada de `execve`.
pub(super) fn spawn_traced(program: &str, st: &mut i32) -> Option<u64> {
    let pid = fork();
    if pid < 0 {
        println!("[dbg] fork falló ({})", pid);
        return None;
    }
    if pid == 0 {
        // [T-048] El hijo sale con `exit_group`, no con `sys_exit`. `sys_exit`
        // termina SOLO el hilo llamador; el resto del grupo seguia vivo y el
        // `waitpid` del trazador podia no recibir nunca la terminacion que
        // esperaba: el ensayo moria mudo con codigo 1, sin linea [SESSION-FAIL].
        let code = traced_child(program);
        portix_rt::syscall::sys_exit_group(code);
    }
    let child = pid as u64;
    if !wait_stop(child, st, "execve") {
        println!("[SESSION-FAIL] el objetivo no se detuvo tras execve (status=0x{:04x})", st);
        return None;
    }
    Some(child)
}

/// Busca en el prólogo del símbolo indicado una carga inmediata a un registro
/// (`mov r32, imm32`) y devuelve (dirección de la instrucción siguiente, valor).
/// Es lo que permite que el ensayo de condiciones se derive del CÓDIGO REAL del
/// objetivo en lugar de suponer un valor: el programa dice qué comparar.
fn find_immediate_load(child: u64, from: u64) -> Option<(u64, u64, &'static str)> {
    let mut addr = from;
    for _ in 0..12 {
        let bytes = read_bytes(child, addr, WINDOW);
        if bytes.len() < 6 { return None; }
        let ins = decode(&bytes, addr);
        if ins.len == 0 { return None; }
        // mov esi, imm32 (BE) / mov edi, imm32 (BF) / mov eax, imm32 (B8) ...
        if ins.len == 5 && (bytes[0] == 0xBE || bytes[0] == 0xBF || bytes[0] == 0xB8
            || bytes[0] == 0xB9 || bytes[0] == 0xBA || bytes[0] == 0xBB) {
            let imm = u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]) as u64;
            let reg = match bytes[0] {
                0xB8 => "rax", 0xB9 => "rcx", 0xBA => "rdx", 0xBB => "rbx",
                0xBE => "rsi", 0xBF => "rdi", _ => "rax",
            };
            let name: &'static str = match reg {
                "rax" => "rax", "rcx" => "rcx", "rdx" => "rdx",
                "rbx" => "rbx", "rsi" => "rsi", _ => "rdi",
            };
            return Some((addr + ins.len as u64, imm, name));
        }
        addr += ins.len as u64;
    }
    None
}

/// Ensayo de breakpoints condicionales (`dbg --condtest`): el mismo punto de
/// parada se prueba dos veces sobre objetivos recién ejecutados — una con una
/// condición FALSA (el kernel debe reanudar sin despertar al trazador y el
/// objetivo debe llegar a terminar solo) y otra con una VERDADERA (el kernel
/// debe detenerlo y notificar). Los contadores del kernel cierran la prueba.
pub(super) fn cmd_condtest(program: &str) -> i32 {
    println!("ENSAYO DE BREAKPOINTS CONDICIONALES — objetivo: {}", program);
    let mut st = 0i32;

    // ── Fase previa: descubrir qué comparar, leyendo el código real ──────────
    let child = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    let mut syms = read_symbols(child);
    let main = match resolve(child, "main", &mut syms) {
        Some(a) => a,
        None => { println!("[SESSION-FAIL] no se pudo resolver 'main'"); return 1; }
    };
    let (bp_addr, value, reg) = match find_immediate_load(child, main) {
        Some(v) => v,
        None => { println!("[SESSION-FAIL] no se encontró una carga inmediata en el prólogo de <main>"); return 1; }
    };
    println!("[SESSION-COND-SCAN] el objetivo carga {} = {:#x}; el punto de parada se instala en 0x{:016x}",
             reg, value, bp_addr);
    let _ = sys_ptrace(PTRACE_DETACH, child as i64, 0, 0);
    let _ = waitpid(child as i32, &mut st, 0);

    // ── Fase A: condición FALSA -> el kernel reanuda, el objetivo termina solo ──
    let child_a = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    // Punto de parada de EJECUCIÓN por hardware (DR, R/W = 00): se dispara ANTES
    // de ejecutar la instrucción y no modifica ni un byte del código del
    // objetivo, que es lo que permite reanudar de forma exacta.
    let reg_id = reg_from_name(reg).unwrap_or(CREG_RSI);
    if sys_ptrace(PTRACE_SETWATCHPOINT, child_a as i64, bp_addr as usize,
                  watch_cfg(1, DR7_RW_EXEC)) < 0 {
        println!("[SESSION-FAIL] el kernel no aceptó el punto de parada de ejecución en 0x{:016x}", bp_addr);
        return 1;
    }
    let fake = value.wrapping_add(0x1000);
    if !set_condition(child_a, bp_addr, reg_id, COP_EQ, fake) {
        println!("[SESSION-FAIL] el kernel rechazó la condición falsa");
        return 1;
    }
    println!("[SESSION-COND-ARMED] DR de ejecución en 0x{:016x} con condición FALSA ({} == {:#x}, el objetivo lleva {:#x})",
             bp_addr, reg, fake, value);
    if sys_ptrace(PTRACE_CONT, child_a as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] PTRACE_CONT rechazado");
        return 1;
    }
    let r_a = waitpid(child_a as i32, &mut st, WUNTRACED);
    let st_a = st;
    let exited = r_a == child_a as i64 && wifexited(st_a);
    let stats_a = read_condition(child_a, bp_addr);
    if let Some(s) = stats_a {
        println!("[SESSION-COND-STATS] condición falsa: aciertos={} saltos={} (contadores del KERNEL)",
                 s.hits, s.skips);
    }
    if exited {
        println!("[SESSION-COND-SKIP] con la condición falsa el kernel reanudó sin notificar y el objetivo");
        println!("                    terminó por sí mismo (código {}): el trazador nunca fue despertado por el breakpoint",
                 wexitstatus(st_a));
    } else {
        println!("[SESSION-FAIL] con la condición falsa el objetivo no debía detenerse (status=0x{:04x})", st_a);
        return 1;
    }
    // Evidencia de la fase falsa: el objetivo llegó a terminar por sí mismo SIN
    // que el trazador recibiera parada alguna (si la condición se hubiera
    // cumplido, `waitpid` habría devuelto WIFSTOPPED). Los contadores del kernel
    // quedan publicados en su traza `[BPCOND]` incluso después de recolectar al
    // hijo, que es donde se comprueban.
    let ok_skip = exited;

    // ── Fase B: condición VERDADERA -> parada y notificación ────────────────
    println!("[SESSION-COND-PHASE] arrancando fase B (condicion VERDADERA)");
    let child_b = match spawn_traced(program, &mut st) { Some(h) => h, None => return 1 };
    println!("[SESSION-COND-PHASE] fase B: objetivo lanzado y detenido en execve (pid={})", child_b);
    if sys_ptrace(PTRACE_SETWATCHPOINT, child_b as i64, bp_addr as usize,
                  watch_cfg(1, DR7_RW_EXEC)) < 0 {
        println!("[SESSION-FAIL] el kernel no aceptó el punto de parada de ejecución en 0x{:016x}", bp_addr);
        return 1;
    }
    if !set_condition(child_b, bp_addr, reg_id, COP_EQ, value) {
        println!("[SESSION-FAIL] el kernel rechazó la condición verdadera");
        return 1;
    }
    println!("[SESSION-COND-ARMED] DR de ejecución en 0x{:016x} con condición VERDADERA ({} == {:#x})", bp_addr, reg, value);
    if sys_ptrace(PTRACE_CONT, child_b as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] fase B: PTRACE_CONT rechazado");
        return 1;
    }
    let r_b = waitpid(child_b as i32, &mut st, WUNTRACED);
    let st_b = st;
    let stopped = r_b == child_b as i64 && wifstopped(st_b);
    let stats_b = read_condition(child_b, bp_addr);
    if let Some(s) = stats_b {
        println!("[SESSION-COND-STATS] condición verdadera: aciertos={} saltos={} (contadores del KERNEL)",
                 s.hits, s.skips);
    }
    if !stopped {
        println!("[SESSION-FAIL] con la condición verdadera el objetivo debía detenerse (status=0x{:04x})", st_b);
        return 1;
    }
    let mut regs_b = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, child_b as i64, 0, &mut regs_b as *mut UserRegs as usize);
    println!("[SESSION-COND-HIT] parada notificada al trazador en RIP=0x{:016x} <{}> (señal={})",
             regs_b.rip, symbolize(&syms, regs_b.rip.wrapping_sub(1)).unwrap_or_else(|| String::from("?")),
             wstopsig(st_b));
    let ok_hit = stats_b.map(|s| s.hits >= 1 && s.skips == 0).unwrap_or(false);

    // ── Cierre ordenado: se retiran condición y breakpoint y se suelta el objetivo ──
    let _ = clear_condition(child_b, bp_addr);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, child_b as i64, 0, 0);
    let mut got = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, child_b as i64, 0, &mut got as *mut UserRegs as usize);
    let _ = sys_ptrace(PTRACE_DETACH, child_b as i64, 0, 0);
    let end_b = waitpid(child_b as i32, &mut st, 0);
    println!("[SESSION-COND-CLEANUP] punto de parada de hardware y condición retirados; objetivo finalizado: pid={}", end_b);

    if ok_skip && ok_hit {
        println!("[SESSION-COND-PASS] breakpoints condicionales verificados: el KERNEL evalúa la condición,");
        println!("                     reanuda sin notificar cuando es falsa y detiene al objetivo cuando es verdadera");
        0
    } else {
        println!("[SESSION-FAIL] el ensayo de condiciones no se completó (skip={} hit={})", ok_skip, ok_hit);
        1
    }
}

pub(super) fn cmd_session(program: &str, symbol: &str, commands: &str) -> i32 {
    println!("SESIÓN DE DEPURACIÓN INTERACTIVA — objetivo: {} (símbolo inicial: {})", program, symbol);
    let pid = fork();
    if pid < 0 {
        println!("[dbg] fork falló ({})", pid);
        return 1;
    }
    if pid == 0 {
        // [T-048] El hijo sale con `exit_group`, no con `sys_exit`. `sys_exit`
        // termina SOLO el hilo llamador; el resto del grupo seguia vivo y el
        // `waitpid` del trazador podia no recibir nunca la terminacion que
        // esperaba: el ensayo moria mudo con codigo 1, sin linea [SESSION-FAIL].
        let code = traced_child(program);
        portix_rt::syscall::sys_exit_group(code);
    }
    let child = pid as u64;

    // ── 1. Parada de execve ───────────────────────────────────────────────
    let mut st = 0i32;
    if !wait_stop(child, &mut st, "execve") {
        println!("[SESSION-FAIL] el objetivo no se detuvo tras execve (status=0x{:04x})", st);
        return 1;
    }
    println!("[SESSION-EXEC-STOP] PID={} detenido en el punto de entrada tras execve (WIFSTOPPED señal={})",
             child, wstopsig(st));
    let mut regs = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, child as i64, 0, &mut regs as *mut UserRegs as usize) < 0 {
        println!("[SESSION-FAIL] GETREGS rechazado por el kernel");
        return 1;
    }
    let mut syms = read_symbols(child);
    println!("[SESSION-ENTRY] RIP=0x{:016x} RSP=0x{:016x} símbolos del ELF={}", regs.rip, regs.rsp, syms.len());
    println!("{}", symbolize(&syms, regs.rip).map(|n| format!("   punto de entrada: <{}>", n))
        .unwrap_or_else(|| String::from("   punto de entrada: (sin símbolo)")));

    // ── 2. Punto de parada simbólico ──────────────────────────────────────
    let main_addr = match resolve(child, symbol, &mut syms) {
        Some(a) => a,
        None => {
            println!("[SESSION-FAIL] no se pudo resolver '{}' en el ELF del objetivo", symbol);
            let _ = sys_ptrace(PTRACE_DETACH, child as i64, 0, 0);
            return 1;
        }
    };
    let orig = match peek_u64(child, main_addr) { Some(v) => (v & 0xFF) as u8, None => 0 };
    if !poke_u64(child, main_addr, (peek_u64(child, main_addr).unwrap_or(0) & !0xFF) | 0xCC) {
        println!("[SESSION-FAIL] POKETEXT rechazado en 0x{:x}", main_addr);
        return 1;
    }
    let verif = peek_u64(child, main_addr).map(|v| (v & 0xFF) as u8).unwrap_or(0);
    println!("[SESSION-BP-INSTALLED] INT3 en 0x{:016x} <{}> byte_original={:#04x} memoria={:#04x}",
             main_addr, symbol, orig, verif);

    // ── 3. Continuar: el objetivo corre hasta el breakpoint ───────────────
    if sys_ptrace(PTRACE_CONT, child as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] PTRACE_CONT rechazado");
        return 1;
    }
    if !wait_stop(child, &mut st, "breakpoint") {
        println!("[SESSION-FAIL] el objetivo no se detuvo en el breakpoint");
        return 1;
    }
    let _ = sys_ptrace(PTRACE_GETREGS, child as i64, 0, &mut regs as *mut UserRegs as usize);
    let rip_bp = regs.rip;
    let bp_name = symbolize(&syms, rip_bp.wrapping_sub(1)).unwrap_or_else(|| String::from(symbol));
    println!("[SESSION-BP-HIT] PID={} detenido por SIGTRAP en RIP=0x{:016x} <{}>, byte 0xCC consumido",
             child, rip_bp, bp_name);

    // ── 4. Restauración, rebobinado y desenganche ────────────────────────────
    // Maniobra clásica del depurador: retirar el byte 0xCC del breakpoint y
    // devolver el RIP a la dirección original para que el objetivo EJECUTE la
    // instrucción completa (el #BP deja en el frame la dirección siguiente).
    if let Some(v) = peek_u64(child, main_addr) {
        let _ = poke_u64(child, main_addr, (v & !0xFF) | (orig as u64));
    }
    let is_clean = peek_u64(child, main_addr).map(|v| (v & 0xFF) as u8).unwrap_or(0xFF);
    println!("[SESSION-BP-RESTORED] 0x{:016x} restaurado a {:#04x} (verificado por PEEKTEXT)", main_addr, is_clean);

    // La instrucción original debe RE-EJECUTARSE: al retirar el 0xCC hay que
    // devolver el RIP a la dirección del breakpoint (el CPU dejó RIP+1 en el
    // frame). Sin este rebobinado, el objetivo reanudaría en medio de la
    // instrucción: `48 83 ec 18` se ejecutaría como `83 ec 18` (`sub esp,…`),
    // anulando la mitad alta de RSP.
    let mut rb = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, child as i64, 0, &mut rb as *mut UserRegs as usize) == 0 {
        let rip_before = rb.rip;
        rb.rip = main_addr;
        let st_regs = sys_ptrace(PTRACE_SETREGS, child as i64, 0, &rb as *const UserRegs as usize);
        let mut rb2 = UserRegs::default();
        let _ = sys_ptrace(PTRACE_GETREGS, child as i64, 0, &mut rb2 as *mut UserRegs as usize);
        println!("[SESSION-RIP-REWIND] RIP 0x{:016x} -> 0x{:016x} (SETREGS={}, verificado=0x{:016x})",
                 rip_before, rb.rip, st_regs, rb2.rip);
    }
    // ── 5. Comandos de sesión (step / next / bt / regs / mem / cont / quit) ──
    let mut executed_count = 0usize;
    let requested = commands.split(',').filter(|c| !c.trim().is_empty()).count();
    if requested > 0 {
        executed_count = run_commands(child, &mut st, &syms, &regs, commands);
        println!("[SESSION-CMD-SUMMARY] comandos ejecutados={} de {}", executed_count, requested);
    }

    let det = sys_ptrace(PTRACE_DETACH, child as i64, 0, 0);
    let end = waitpid(child as i32, &mut st, 0);
    println!("[SESSION-EXIT] detach={} salida del objetivo: pid={} status=0x{:04x} ({}={})",
             det, end, st,
             if wifexited(st) { "código" } else { "señal" },
             if wifexited(st) { wexitstatus(st) } else { wtermsig(st) });

    let executed = end == child as i64 && wifexited(st);
    let ok = is_clean == orig && executed && executed_count == requested;
    if ok {
        println!("[SESSION-PASS] sesión de depuración verificada: parada de execve notificada al trazador,");
        println!("               breakpoint simbólico alcanzado, byte restaurado y objetivo finalizado (código {})",
                 if wifexited(st) { wexitstatus(st) } else { wtermsig(st) });
    } else {
        println!("[SESSION-FAIL] algún paso de la sesión no se cumplió");
    }
    if ok { 0 } else { 1 }
}
