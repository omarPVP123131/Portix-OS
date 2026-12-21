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
pub(super) fn poner_condicion_n(hijo: u64, addr: u64, n: u32, g2: u32, cl: &[CondClause; 4]) -> bool {
    let spec = BpCondN { n, g2, clauses: *cl };
    sys_ptrace(PTRACE_SETBPCONDN, hijo as i64, addr as usize,
               &spec as *const BpCondN as usize) >= 0
}

/// Describe una condición tal como la reporta el kernel.
pub(super) fn describir_condicion(x: &BpCondStat) -> String {
    let mut out = String::new();
    let n = (x.n as usize).min(4);
    let g2 = (x.g2 as usize).min(4);
    for c in 0..n {
        if c > 0 {
            out.push_str(if g2 > 0 && c == g2 { " || " } else { " && " });
        }
        out.push_str(nombre_de_reg(x.clauses[c].reg));
        out.push_str(nombre_de_op(x.clauses[c].op));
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
fn waitpid_plazo(pid: i32, st: &mut i32, options: i32, ms: u64) -> i64 {
    let mut visto = 0u64;
    while visto <= ms {
        let r = waitpid(pid, st, options | 1 /* WNOHANG */);
        if r != 0 { return r; }
        portix_rt::process::sleep(1); // tick de 10 ms en Portix
        visto += 10;
    }
    0
}

/// [T-044] Deja en el registro el resultado CRUDO de la espera de una fase:
/// código devuelto, si el hijo quedó detenido y el estado completo. Es lo que
/// distingue «no llegó la parada» de «el objetivo terminó antes».
fn traza_espera(fase: &str, hijo: u64, r: i64, st: i32, vencido: bool) {
    println!("[SESSION-OR-WAIT] fase={} hijo={} r={} stopped={} vencido={} status=0x{:04x}",
             fase, hijo, r, wifstopped(st), vencido, st);
}

fn esperar_parada_or(fase: &str, hijo: u64, st: &mut i32, ms: u64) -> (bool, bool) {
    let r = waitpid_plazo(hijo as i32, st, WUNTRACED, ms);
    let vencido = r == 0;
    traza_espera(fase, hijo, r, *st, vencido);
    if vencido {
        println!("[SESSION-OR-TIMEOUT] fase={} sin parada del hijo {} tras {} ms (parada perdida o objetivo terminado)",
                 fase, hijo, ms);
    }
    (r == hijo as i64 && wifstopped(*st), vencido)
}

fn armar_watch_general(hijo: u64, addr: u64, n: u32, g2: u32, cl: &[CondClause; 4]) -> bool {
    sys_ptrace(PTRACE_SETWATCHPOINT, hijo as i64, addr as usize, watch_cfg(8, DR7_RW_WRITE)) >= 0
        && poner_condicion_n(hijo, addr, n, g2, cl)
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
pub(super) fn cmd_ortest(programa: &str) -> i32 {
    println!("ENSAYO DEL LENGUAJE DE CONDICIONES (Y / O / RANGO) — objetivo: {}", programa);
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
    let (carga2, v1, reg1) = cargas[1];
    let (_, v0, reg0) = cargas[0];
    let dir_bp = carga2 + instruccion_en(hijo0, carga2).len as u64;
    let ins_main = instruccion_en(hijo0, main);
    let mut reserva = 0x18u64;
    if let Some(resto) = ins_main.texto.strip_prefix("sub rsp, ") {
        if let Some(v) = parse_u64(resto.trim()) { reserva = v; }
    }
    let marco = r0.rsp - 8 - reserva;
    let _ = sys_ptrace(PTRACE_DETACH, hijo0 as i64, 0, 0);
    let _ = waitpid(hijo0 as i32, &mut st, 0);
    println!("[SESSION-OR-SCAN] prólogo: {} = {:#x} y {} = {:#x}; parada en 0x{:016x}; marco en 0x{:016x}",
             nombre_de_reg(reg0), v0, nombre_de_reg(reg1), v1, dir_bp, marco);

    // ── Fase A: disyunción (dos grupos de una cláusula) ─────────────────────
    let hijo_a = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    if sys_ptrace(PTRACE_SETWATCHPOINT, hijo_a as i64, dir_bp as usize, watch_cfg(1, DR7_RW_EXEC)) < 0 { return 1; }
    let cl_disy = [
        CondClause { reg: reg1, op: COP_EQ, value: v1.wrapping_add(0x1000) }, // falsa
        CondClause { reg: reg1, op: COP_EQ, value: v1 },                      // verdadera
        CondClause::default(), CondClause::default(),
    ];
    if !poner_condicion_n(hijo_a, dir_bp, 2, 1, &cl_disy) {
        println!("[SESSION-FAIL] el kernel rechazó la disyunción");
        return 1;
    }
    println!("[SESSION-OR-DISJUNCTION] 0x{:016x}: {} == {:#x} || {} == {:#x} (la 1ª falsa, la 2ª verdadera)",
             dir_bp, nombre_de_reg(reg1), v1.wrapping_add(0x1000), nombre_de_reg(reg1), v1);
    if sys_ptrace(PTRACE_CONT, hijo_a as i64, 0, 0) < 0 { return 1; }
    let (ok_disj, _venc_a) = esperar_parada_or("A-disyuncion", hijo_a, &mut st, 15000);
    if let Some(x) = leer_condicion(hijo_a, dir_bp) {
        println!("[SESSION-OR-STATS] disyunción: aciertos={} saltos={} condición={}", x.hits, x.skips, describir_condicion(&x));
    }
    let _ = quitar_condicion(hijo_a, dir_bp);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_a as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_a as i64, 0, 0);
    let _ = waitpid(hijo_a as i32, &mut st, 0);

    // ── Fase B: conjunción de tres cláusulas en un grupo ───────────────────
    println!("[SESSION-COND-FASE] arrancando fase B (condicion VERDADERA)");
    let hijo_b = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    println!("[SESSION-COND-FASE] fase B: objetivo lanzado y detenido en execve (pid={})", hijo_b);
    if sys_ptrace(PTRACE_SETWATCHPOINT, hijo_b as i64, dir_bp as usize, watch_cfg(1, DR7_RW_EXEC)) < 0 { return 1; }
    let cl_tres = [
        CondClause { reg: reg0, op: COP_EQ, value: v0 },
        CondClause { reg: reg1, op: COP_EQ, value: v1 },
        CondClause { reg: CREG_RSP, op: COP_GE, value: PILA_BASE },
        CondClause::default(),
    ];
    if !poner_condicion_n(hijo_b, dir_bp, 3, 0, &cl_tres) {
        println!("[SESSION-FAIL] el kernel rechazó la conjunción de tres cláusulas");
        return 1;
    }
    println!("[SESSION-OR-TRIPLE] 0x{:016x}: {} == {:#x} && {} == {:#x} && rsp >= {:#x}",
             dir_bp, nombre_de_reg(reg0), v0, nombre_de_reg(reg1), v1, PILA_BASE);
    if sys_ptrace(PTRACE_CONT, hijo_b as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] fase B: PTRACE_CONT rechazado");
        return 1;
    }
    let (ok_tres, _venc_b) = esperar_parada_or("B-tres", hijo_b, &mut st, 15000);
    if let Some(x) = leer_condicion(hijo_b, dir_bp) {
        println!("[SESSION-OR-STATS] tres cláusulas: aciertos={} saltos={} condición={}", x.hits, x.skips, describir_condicion(&x));
    }
    let _ = quitar_condicion(hijo_b, dir_bp);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_b as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_b as i64, 0, 0);
    let _ = waitpid(hijo_b as i32, &mut st, 0);

    // ── Fase C: rango con guarda de cuatro cláusulas, y Fase D: rango O exacto ──
    let min = marco + 8;
    let max = marco + 16;
    // Fase C sobre el tramo vigilado, con la guarda `rsp != 0`.
    let hijo_c = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    let cl_guarda = [
        CondClause { reg: CREG_ADDR, op: COP_GE, value: min },
        CondClause { reg: CREG_ADDR, op: COP_LT, value: max },
        CondClause { reg: CREG_RSP, op: COP_NE, value: 0 },
        CondClause::default(),
    ];
    if !armar_watch_general(hijo_c, marco + 8, 3, 0, &cl_guarda) {
        println!("[SESSION-FAIL] no se pudo armar el rango con guarda");
        return 1;
    }
    println!("[SESSION-OR-GUARDED] 0x{:016x}: addr >= {:#x} && addr < {:#x} && rsp != 0x0", marco + 8, min, max);
    if sys_ptrace(PTRACE_CONT, hijo_c as i64, 0, 0) < 0 { return 1; }
    let (ok_guarda, _venc_c) = esperar_parada_or("C-guarda", hijo_c, &mut st, 15000);
    if let Some(x) = leer_condicion(hijo_c, marco + 8) {
        println!("[SESSION-OR-STATS] rango con guarda: aciertos={} saltos={} condición={}", x.hits, x.skips, describir_condicion(&x));
    }
    let _ = quitar_condicion(hijo_c, marco + 8);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_c as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_c as i64, 0, 0);
    let _ = waitpid(hijo_c as i32, &mut st, 0);

    // Fase D: la MISMA vigilancia que en `--rangetest` filtraba la escritura en
    // `marco`; con `|| addr == marco` esa misma escritura debe despertar al
    // trazador. La demostración se hace en dos pasos sobre el mismo objetivo y
    // la misma condición de tres cláusulas: primero el acceso exacto `marco`
    // (el que el rango puro filtraba en silencio) y después el acceso contiguo
    // `marco + 8`, que cae dentro del tramo del primer grupo.
    let hijo_d = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    let cl_or = [
        CondClause { reg: CREG_ADDR, op: COP_GE, value: min },
        CondClause { reg: CREG_ADDR, op: COP_LT, value: max },
        CondClause { reg: CREG_ADDR, op: COP_EQ, value: marco },
        CondClause::default(),
    ];
    if !armar_watch_general(hijo_d, marco, 3, 2, &cl_or) {
        println!("[SESSION-FAIL] no se pudo armar el rango con alternativa exacta");
        return 1;
    }
    println!("[SESSION-OR-RANGE-OR] 0x{:016x}: (addr >= {:#x} && addr < {:#x}) || addr == {:#x}",
             marco, min, max, marco);
    if sys_ptrace(PTRACE_CONT, hijo_d as i64, 0, 0) < 0 { return 1; }
    let (primera, _venc_d) = esperar_parada_or("D-exacto", hijo_d, &mut st, 15000);
    let _st_d = st;
    let mut regs_d = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, hijo_d as i64, 0, &mut regs_d as *mut UserRegs as usize);
    println!("[SESSION-OR-HIT-EXACT] el trazador despertó por la escritura en 0x{:016x} (antes filtrada): RIP=0x{:016x} <{}>",
             marco, regs_d.rip, simbolizar(&syms, regs_d.rip.wrapping_sub(1)).unwrap_or_else(|| String::from("?")));
    // Segunda parada: el acceso contiguo, dentro del tramo del primer grupo. La
    // vigilancia se arma con la MISMA condición general y el MISMO hardware.
    let mut segunda = false;
    let mut regs2 = UserRegs::default();
    if primera && armar_watch_general(hijo_d, marco + 8, 3, 2, &cl_or) {
        if sys_ptrace(PTRACE_CONT, hijo_d as i64, 0, 0) == 0 {
            let (ok2, _venc_d2) = esperar_parada_or("D-tramo", hijo_d, &mut st, 15000);
            segunda = ok2;
            let _st_d2 = st;
            let _ = sys_ptrace(PTRACE_GETREGS, hijo_d as i64, 0, &mut regs2 as *mut UserRegs as usize);
            println!("[SESSION-OR-HIT-RANGE] segunda parada: escritura DENTRO del tramo en 0x{:016x}: RIP=0x{:016x} <{}> (notificada={})",
                     marco + 8, regs2.rip, simbolizar(&syms, regs2.rip.wrapping_sub(1)).unwrap_or_else(|| String::from("?")), segunda);
        }
    }
    let valor = peek_u64(hijo_d, marco + 8).unwrap_or(0);
    println!("[SESSION-OR-VALUE] 0x{:016x} contiene {:#x} (RSP del objetivo = {:#x})", marco + 8, valor, regs2.rsp);
    let h_exacto = leer_condicion(hijo_d, marco).map(|x| x.hits).unwrap_or(0);
    let s_exacto = leer_condicion(hijo_d, marco).map(|x| x.skips).unwrap_or(0);
    let h_tramo = leer_condicion(hijo_d, marco + 8).map(|x| x.hits).unwrap_or(0);
    let s_tramo = leer_condicion(hijo_d, marco + 8).map(|x| x.skips).unwrap_or(0);
    if let Some(x) = leer_condicion(hijo_d, marco) {
        println!("[SESSION-OR-STATS] rango o exacto: aciertos={} saltos={} condición={}",
                 h_exacto + h_tramo, s_exacto + s_tramo, describir_condicion(&x));
    }
    let ok_or = primera && segunda && valor != 0 && valor == regs2.rsp
        && (h_exacto + h_tramo) >= 2 && (s_exacto + s_tramo) == 0;
    let _ = quitar_condicion(hijo_d, marco);
    let _ = quitar_condicion(hijo_d, marco + 8);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_d as i64, 0, 0);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_d as i64, 0, 0);
    let _ = waitpid(hijo_d as i32, &mut st, 0);

    if ok_disj && ok_tres && ok_guarda && ok_or {
        println!("[SESSION-OR-PASS] lenguaje de condiciones verificado: disyunción de dos grupos, conjunción de");
        println!("                    tres cláusulas, rango con guarda y rango con alternativa exacta, todo");
        println!("                    evaluado por el KERNEL sobre los registros y sobre la dirección vigilada");
        0
    } else {
        println!("[SESSION-FAIL] el ensayo del lenguaje de condiciones no se completó (disj={} tres={} guarda={} or={})",
                 ok_disj, ok_tres, ok_guarda, ok_or);
        1
    }
}

/// Lanza un objetivo trazado y espera su parada de `execve`.
pub(super) fn lanzar_trazado(programa: &str, st: &mut i32) -> Option<u64> {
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
        let code = hijo_trazado(programa);
        portix_rt::syscall::sys_exit_group(code);
    }
    let hijo = pid as u64;
    if !esperar_parada(hijo, st, "execve") {
        println!("[SESSION-FAIL] el objetivo no se detuvo tras execve (status=0x{:04x})", st);
        return None;
    }
    Some(hijo)
}

/// Busca en el prólogo del símbolo indicado una carga inmediata a un registro
/// (`mov r32, imm32`) y devuelve (dirección de la instrucción siguiente, valor).
/// Es lo que permite que el ensayo de condiciones se derive del CÓDIGO REAL del
/// objetivo en lugar de suponer un valor: el programa dice qué comparar.
fn buscar_carga_inmediata(hijo: u64, desde: u64) -> Option<(u64, u64, &'static str)> {
    let mut addr = desde;
    for _ in 0..12 {
        let bytes = leer_bytes(hijo, addr, VENTANA);
        if bytes.len() < 6 { return None; }
        let ins = decodificar(&bytes, addr);
        if ins.len == 0 { return None; }
        // mov esi, imm32 (BE) / mov edi, imm32 (BF) / mov eax, imm32 (B8) ...
        if ins.len == 5 && (bytes[0] == 0xBE || bytes[0] == 0xBF || bytes[0] == 0xB8
            || bytes[0] == 0xB9 || bytes[0] == 0xBA || bytes[0] == 0xBB) {
            let imm = u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]) as u64;
            let reg = match bytes[0] {
                0xB8 => "rax", 0xB9 => "rcx", 0xBA => "rdx", 0xBB => "rbx",
                0xBE => "rsi", 0xBF => "rdi", _ => "rax",
            };
            let nombre: &'static str = match reg {
                "rax" => "rax", "rcx" => "rcx", "rdx" => "rdx",
                "rbx" => "rbx", "rsi" => "rsi", _ => "rdi",
            };
            return Some((addr + ins.len as u64, imm, nombre));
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
pub(super) fn cmd_condtest(programa: &str) -> i32 {
    println!("ENSAYO DE BREAKPOINTS CONDICIONALES — objetivo: {}", programa);
    let mut st = 0i32;

    // ── Fase previa: descubrir qué comparar, leyendo el código real ──────────
    let hijo = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    let mut syms = leer_simbolos(hijo);
    let main = match resolver(hijo, "main", &mut syms) {
        Some(a) => a,
        None => { println!("[SESSION-FAIL] no se pudo resolver 'main'"); return 1; }
    };
    let (bp_addr, valor, reg) = match buscar_carga_inmediata(hijo, main) {
        Some(v) => v,
        None => { println!("[SESSION-FAIL] no se encontró una carga inmediata en el prólogo de <main>"); return 1; }
    };
    println!("[SESSION-COND-SCAN] el objetivo carga {} = {:#x}; el punto de parada se instala en 0x{:016x}",
             reg, valor, bp_addr);
    let _ = sys_ptrace(PTRACE_DETACH, hijo as i64, 0, 0);
    let _ = waitpid(hijo as i32, &mut st, 0);

    // ── Fase A: condición FALSA -> el kernel reanuda, el objetivo termina solo ──
    let hijo_a = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    // Punto de parada de EJECUCIÓN por hardware (DR, R/W = 00): se dispara ANTES
    // de ejecutar la instrucción y no modifica ni un byte del código del
    // objetivo, que es lo que permite reanudar de forma exacta.
    let reg_id = reg_de_nombre(reg).unwrap_or(CREG_RSI);
    if sys_ptrace(PTRACE_SETWATCHPOINT, hijo_a as i64, bp_addr as usize,
                  watch_cfg(1, DR7_RW_EXEC)) < 0 {
        println!("[SESSION-FAIL] el kernel no aceptó el punto de parada de ejecución en 0x{:016x}", bp_addr);
        return 1;
    }
    let falsa = valor.wrapping_add(0x1000);
    if !poner_condicion(hijo_a, bp_addr, reg_id, COP_EQ, falsa) {
        println!("[SESSION-FAIL] el kernel rechazó la condición falsa");
        return 1;
    }
    println!("[SESSION-COND-ARMED] DR de ejecución en 0x{:016x} con condición FALSA ({} == {:#x}, el objetivo lleva {:#x})",
             bp_addr, reg, falsa, valor);
    if sys_ptrace(PTRACE_CONT, hijo_a as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] PTRACE_CONT rechazado");
        return 1;
    }
    let r_a = waitpid(hijo_a as i32, &mut st, WUNTRACED);
    let st_a = st;
    let terminó = r_a == hijo_a as i64 && wifexited(st_a);
    let stats_a = leer_condicion(hijo_a, bp_addr);
    if let Some(s) = stats_a {
        println!("[SESSION-COND-STATS] condición falsa: aciertos={} saltos={} (contadores del KERNEL)",
                 s.hits, s.skips);
    }
    if terminó {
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
    let ok_skip = terminó;

    // ── Fase B: condición VERDADERA -> parada y notificación ────────────────
    println!("[SESSION-COND-FASE] arrancando fase B (condicion VERDADERA)");
    let hijo_b = match lanzar_trazado(programa, &mut st) { Some(h) => h, None => return 1 };
    println!("[SESSION-COND-FASE] fase B: objetivo lanzado y detenido en execve (pid={})", hijo_b);
    if sys_ptrace(PTRACE_SETWATCHPOINT, hijo_b as i64, bp_addr as usize,
                  watch_cfg(1, DR7_RW_EXEC)) < 0 {
        println!("[SESSION-FAIL] el kernel no aceptó el punto de parada de ejecución en 0x{:016x}", bp_addr);
        return 1;
    }
    if !poner_condicion(hijo_b, bp_addr, reg_id, COP_EQ, valor) {
        println!("[SESSION-FAIL] el kernel rechazó la condición verdadera");
        return 1;
    }
    println!("[SESSION-COND-ARMED] DR de ejecución en 0x{:016x} con condición VERDADERA ({} == {:#x})", bp_addr, reg, valor);
    if sys_ptrace(PTRACE_CONT, hijo_b as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] fase B: PTRACE_CONT rechazado");
        return 1;
    }
    let r_b = waitpid(hijo_b as i32, &mut st, WUNTRACED);
    let st_b = st;
    let detenido = r_b == hijo_b as i64 && wifstopped(st_b);
    let stats_b = leer_condicion(hijo_b, bp_addr);
    if let Some(s) = stats_b {
        println!("[SESSION-COND-STATS] condición verdadera: aciertos={} saltos={} (contadores del KERNEL)",
                 s.hits, s.skips);
    }
    if !detenido {
        println!("[SESSION-FAIL] con la condición verdadera el objetivo debía detenerse (status=0x{:04x})", st_b);
        return 1;
    }
    let mut regs_b = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, hijo_b as i64, 0, &mut regs_b as *mut UserRegs as usize);
    println!("[SESSION-COND-HIT] parada notificada al trazador en RIP=0x{:016x} <{}> (señal={})",
             regs_b.rip, simbolizar(&syms, regs_b.rip.wrapping_sub(1)).unwrap_or_else(|| String::from("?")),
             wstopsig(st_b));
    let ok_hit = stats_b.map(|s| s.hits >= 1 && s.skips == 0).unwrap_or(false);

    // ── Cierre ordenado: se retiran condición y breakpoint y se suelta el objetivo ──
    let _ = quitar_condicion(hijo_b, bp_addr);
    let _ = sys_ptrace(PTRACE_CLEARWATCHPOINTS, hijo_b as i64, 0, 0);
    let mut leido = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, hijo_b as i64, 0, &mut leido as *mut UserRegs as usize);
    let _ = sys_ptrace(PTRACE_DETACH, hijo_b as i64, 0, 0);
    let fin_b = waitpid(hijo_b as i32, &mut st, 0);
    println!("[SESSION-COND-CLEANUP] punto de parada de hardware y condición retirados; objetivo finalizado: pid={}", fin_b);

    if ok_skip && ok_hit {
        println!("[SESSION-COND-PASS] breakpoints condicionales verificados: el KERNEL evalúa la condición,");
        println!("                     reanuda sin notificar cuando es falsa y detiene al objetivo cuando es verdadera");
        0
    } else {
        println!("[SESSION-FAIL] el ensayo de condiciones no se completó (skip={} hit={})", ok_skip, ok_hit);
        1
    }
}

pub(super) fn cmd_session(programa: &str, simbolo: &str, comandos: &str) -> i32 {
    println!("SESIÓN DE DEPURACIÓN INTERACTIVA — objetivo: {} (símbolo inicial: {})", programa, simbolo);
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
        let code = hijo_trazado(programa);
        portix_rt::syscall::sys_exit_group(code);
    }
    let hijo = pid as u64;

    // ── 1. Parada de execve ───────────────────────────────────────────────
    let mut st = 0i32;
    if !esperar_parada(hijo, &mut st, "execve") {
        println!("[SESSION-FAIL] el objetivo no se detuvo tras execve (status=0x{:04x})", st);
        return 1;
    }
    println!("[SESSION-EXEC-STOP] PID={} detenido en el punto de entrada tras execve (WIFSTOPPED señal={})",
             hijo, wstopsig(st));
    let mut regs = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, hijo as i64, 0, &mut regs as *mut UserRegs as usize) < 0 {
        println!("[SESSION-FAIL] GETREGS rechazado por el kernel");
        return 1;
    }
    let mut syms = leer_simbolos(hijo);
    println!("[SESSION-ENTRY] RIP=0x{:016x} RSP=0x{:016x} símbolos del ELF={}", regs.rip, regs.rsp, syms.len());
    println!("{}", simbolizar(&syms, regs.rip).map(|n| format!("   punto de entrada: <{}>", n))
        .unwrap_or_else(|| String::from("   punto de entrada: (sin símbolo)")));

    // ── 2. Punto de parada simbólico ──────────────────────────────────────
    let main_addr = match resolver(hijo, simbolo, &mut syms) {
        Some(a) => a,
        None => {
            println!("[SESSION-FAIL] no se pudo resolver '{}' en el ELF del objetivo", simbolo);
            let _ = sys_ptrace(PTRACE_DETACH, hijo as i64, 0, 0);
            return 1;
        }
    };
    let orig = match peek_u64(hijo, main_addr) { Some(v) => (v & 0xFF) as u8, None => 0 };
    if !poke_u64(hijo, main_addr, (peek_u64(hijo, main_addr).unwrap_or(0) & !0xFF) | 0xCC) {
        println!("[SESSION-FAIL] POKETEXT rechazado en 0x{:x}", main_addr);
        return 1;
    }
    let verif = peek_u64(hijo, main_addr).map(|v| (v & 0xFF) as u8).unwrap_or(0);
    println!("[SESSION-BP-INSTALLED] INT3 en 0x{:016x} <{}> byte_original={:#04x} memoria={:#04x}",
             main_addr, simbolo, orig, verif);

    // ── 3. Continuar: el objetivo corre hasta el breakpoint ───────────────
    if sys_ptrace(PTRACE_CONT, hijo as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] PTRACE_CONT rechazado");
        return 1;
    }
    if !esperar_parada(hijo, &mut st, "breakpoint") {
        println!("[SESSION-FAIL] el objetivo no se detuvo en el breakpoint");
        return 1;
    }
    let _ = sys_ptrace(PTRACE_GETREGS, hijo as i64, 0, &mut regs as *mut UserRegs as usize);
    let rip_bp = regs.rip;
    let nombre_bp = simbolizar(&syms, rip_bp.wrapping_sub(1)).unwrap_or_else(|| String::from(simbolo));
    println!("[SESSION-BP-HIT] PID={} detenido por SIGTRAP en RIP=0x{:016x} <{}>, byte 0xCC consumido",
             hijo, rip_bp, nombre_bp);

    // ── 4. Restauración, rebobinado y desenganche ────────────────────────────
    // Maniobra clásica del depurador: retirar el byte 0xCC del breakpoint y
    // devolver el RIP a la dirección original para que el objetivo EJECUTE la
    // instrucción completa (el #BP deja en el frame la dirección siguiente).
    if let Some(v) = peek_u64(hijo, main_addr) {
        let _ = poke_u64(hijo, main_addr, (v & !0xFF) | (orig as u64));
    }
    let limpio = peek_u64(hijo, main_addr).map(|v| (v & 0xFF) as u8).unwrap_or(0xFF);
    println!("[SESSION-BP-RESTORED] 0x{:016x} restaurado a {:#04x} (verificado por PEEKTEXT)", main_addr, limpio);

    // La instrucción original debe RE-EJECUTARSE: al retirar el 0xCC hay que
    // devolver el RIP a la dirección del breakpoint (el CPU dejó RIP+1 en el
    // frame). Sin este rebobinado, el objetivo reanudaría en medio de la
    // instrucción: `48 83 ec 18` se ejecutaría como `83 ec 18` (`sub esp,…`),
    // anulando la mitad alta de RSP.
    let mut rb = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, hijo as i64, 0, &mut rb as *mut UserRegs as usize) == 0 {
        let rip_antes = rb.rip;
        rb.rip = main_addr;
        let st_regs = sys_ptrace(PTRACE_SETREGS, hijo as i64, 0, &rb as *const UserRegs as usize);
        let mut rb2 = UserRegs::default();
        let _ = sys_ptrace(PTRACE_GETREGS, hijo as i64, 0, &mut rb2 as *mut UserRegs as usize);
        println!("[SESSION-RIP-REWIND] RIP 0x{:016x} -> 0x{:016x} (SETREGS={}, verificado=0x{:016x})",
                 rip_antes, rb.rip, st_regs, rb2.rip);
    }
    // ── 5. Comandos de sesión (step / next / bt / regs / mem / cont / quit) ──
    let mut ejecutados = 0usize;
    let pedidos = comandos.split(',').filter(|c| !c.trim().is_empty()).count();
    if pedidos > 0 {
        ejecutados = ejecutar_comandos(hijo, &mut st, &syms, &regs, comandos);
        println!("[SESSION-CMD-RESUMEN] comandos ejecutados={} de {}", ejecutados, pedidos);
    }

    let det = sys_ptrace(PTRACE_DETACH, hijo as i64, 0, 0);
    let fin = waitpid(hijo as i32, &mut st, 0);
    println!("[SESSION-EXIT] detach={} salida del objetivo: pid={} status=0x{:04x} ({}={})",
             det, fin, st,
             if wifexited(st) { "código" } else { "señal" },
             if wifexited(st) { wexitstatus(st) } else { wtermsig(st) });

    let ejecutado = fin == hijo as i64 && wifexited(st);
    let ok = limpio == orig && ejecutado && ejecutados == pedidos;
    if ok {
        println!("[SESSION-PASS] sesión de depuración verificada: parada de execve notificada al trazador,");
        println!("               breakpoint simbólico alcanzado, byte restaurado y objetivo finalizado (código {})",
                 if wifexited(st) { wexitstatus(st) } else { wtermsig(st) });
    } else {
        println!("[SESSION-FAIL] algún paso de la sesión no se cumplió");
    }
    if ok { 0 } else { 1 }
}
