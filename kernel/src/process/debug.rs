//! Depuración: puntos de vigilancia, trazado, condiciones de breakpoint y trampas.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  Puntos de vigilancia por hardware (DR0-DR3)
// ─────────────────────────────────────────────────────────────────────────────

/// Instala un punto de vigilancia en la primera ranura libre del proceso.
/// Devuelve el índice de ranura o -errno (-ENOSPC si las cuatro están ocupadas).
pub fn set_watchpoint(pid: u64, addr: u64, len_code: u8, rw: u8) -> i64 {
    if addr == 0 { return -22; }
    // [T-174] Camino de syscall: espera el cerrojo de la tabla, como
    // `clear_watchpoints` (T-167). Con `try_lock`, la tabla en manos de otra
    // CPU daba EAGAIN.
    let mut guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter_mut() {
        let pp = p.as_mut_ptr();
        unsafe {
            if (*pp).pid != pid || (*pp).state == ProcessState::Dead { continue; }
            let n = ((*pp).watch_count as usize).min(4);
            for i in 0..n {
                if (*pp).watch_addr[i] == addr {
                    (*pp).watch_len[i] = len_code;
                    (*pp).watch_rw[i] = rw;
                    return i as i64;
                }
            }
            if n >= 4 { return -28; } // -ENOSPC
            (*pp).watch_addr[n] = addr;
            (*pp).watch_len[n] = len_code;
            (*pp).watch_rw[n] = rw;
            (*pp).watch_count = (n + 1) as u8;
            // Si el proceso es el que está en ejecución, se programa ya mismo.
            // Si el proceso ya está en ejecución, la vigilancia se programa en
            // el propio CPU al instante; si no, se cargará al conmutar contexto.
            if (*pp).pid == crate::arch::percpu::pid_actual() {
                crate::arch::debug_regs::apply_for(&*pp);
            }
            return n as i64;
        }
    }
    -3 // -ESRCH
}

/// [T-167] Camino de syscall (PTRACE_CLEARWATCHPOINTS): espera el cerrojo de la
/// tabla. Antes usaba `try_lock` y, si otra CPU tenía la tabla (su
/// planificador, desde la IRQ del temporizador), devolvía `false` y la syscall
/// daba ESRCH con el objetivo vivo. Es seguro esperar: las ISR toman la tabla
/// con `try_lock`, así que la CPU que la tiene la suelta sin depender de ésta.
/// [T-186] `ipc::notify_irq` ya no la toma (era la excepción): la IRQ sólo
/// suma un aviso pendiente y el tick lo entrega con `try_lock`.
pub fn clear_watchpoints(pid: u64) -> bool {
    let mut guard = PROCESS_TABLE.lock();
    limpiar_vigilancia(&mut guard, pid)
}

/// [T-167] Desde la trampa de depuración (contexto de excepción) se conserva
/// `try_lock`: si la tabla está ocupada, el proceso muere igual con SIGTRAP y
/// sus registros de depuración se descartan con él.
pub fn clear_watchpoints_desde_trampa(pid: u64) -> bool {
    match PROCESS_TABLE.try_lock() {
        Some(mut guard) => limpiar_vigilancia(&mut guard, pid),
        None => false,
    }
}

fn limpiar_vigilancia(guard: &mut ProcessTable, pid: u64) -> bool {
    for p in guard.processes.iter_mut() {
        let pp = p.as_mut_ptr();
        unsafe {
            if (*pp).pid == pid {
                (*pp).watch_count = 0;
            (*pp).bp_cond_count = 0;
            (*pp).bp_cond_rearm = 0xFF;
            (*pp).bp_cond_ignore = [0u32; 4];
                (*pp).watch_addr = [0u64; 4];
                (*pp).watch_len = [0u8; 4];
                (*pp).watch_rw = [0u8; 4];
                if (*pp).pid == crate::arch::percpu::pid_actual() {
                    crate::arch::debug_regs::disable_all();
                }
                return true;
            }
        }
    }
    false
}

/// [T-174] Camino de syscall (PTRACE_GETWATCHPOINTS): espera el cerrojo. Con
/// `try_lock`, la tabla ocupada por otra CPU devolvía un conjunto vacío sin
/// decir nada, indistinguible de «sin puntos».
pub fn get_watchpoints(pid: u64) -> (usize, [u64; 4], [u8; 4], [u8; 4]) {
    let mut out = (0usize, [0u64; 4], [0u8; 4], [0u8; 4]);
    let guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter() {
        let pp = p.as_ptr();
        unsafe {
            if (*pp).pid == pid {
                out = ((*pp).watch_count as usize, (*pp).watch_addr, (*pp).watch_len, (*pp).watch_rw);
                break;
            }
        }
    }
    out
}

/// CR3 del proceso indicado (para el acceso a memoria del depurador).
/// [T-167] Espera el cerrojo: con `try_lock`, la tabla ocupada por otra CPU
/// se leía como «no existe» y PTRACE_PEEK*/POKE* daban ESRCH con el objetivo
/// vivo (la TEST 4948 falló así una vez). Sólo lo llaman syscalls.
pub fn get_process_cr3(pid: u64) -> Option<u64> {
    let guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter() {
        let pp = p.as_ptr() as *const Process;
        unsafe {
            // [T-207] Un Zombie no tiene espacio que leer (ESRCH, como Linux).
            if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                if (*pp).state == ProcessState::Zombie || (*pp).cr3 == 0 { return None; }
                return Some((*pp).cr3);
            }
        }
    }
    None
}

pub fn set_process_traced(pid: u64, tracer: u64) -> bool {
    let mut ptab = PROCESS_TABLE.lock();
    for p in &mut ptab.processes {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                proc.ptrace_traced = true;
                proc.ptrace_tracer = tracer;
                return true;
            }
        }
    }
    false
}

pub fn set_process_singlestep(pid: u64, enable: bool) -> bool {
    let mut ptab = PROCESS_TABLE.lock();
    for p in &mut ptab.processes {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                proc.ptrace_singlestep = enable;
                if enable {
                    proc.regs.eflags |= 0x100;
                } else {
                    proc.regs.eflags &= !0x100;
                }
                return true;
            }
        }
    }
    false
}

/// [CICLO v6.x] Hay una sesión de depuración ACTIVA: el proceso se declaró
/// trazable, su trazador es otro proceso vivo y éste ya ha operado sobre él.
/// Sólo en ese caso el trap detiene al objetivo y se notifica por `waitpid`;
/// si el proceso únicamente verificó el ABI de `TRACEME`, conserva el
/// comportamiento normal (SIGTRAP entregado a su manejador).
// ═══════════════════════════════════════════════════════════════════════════
//  Condiciones de puntos de parada (breakpoints condicionales)
//
//  A diferencia de un `if` en el trazador (que obligaría a despertarlo en cada
//  paso), la condición se evalúa DENTRO del manejo del trap, con los registros
//  reales del frame, y el kernel decide: si no se cumple, reanuda al objetivo
//  sin notificar a nadie. Es la semántica de `break ... if <cond>` de un
//  depurador de verdad, y la única forma de que el coste no dependa del
//  trazador.
// ═══════════════════════════════════════════════════════════════════════════

pub const COND_OP_EQ: u8 = 0;
pub const COND_OP_NE: u8 = 1;
pub const COND_OP_LT: u8 = 2;
pub const COND_OP_LE: u8 = 3;
pub const COND_OP_GT: u8 = 4;
pub const COND_OP_GE: u8 = 5;

/// Índices de registro usados por las condiciones (deben coincidir con
/// `portix-rt::syscall`, que es quien los publica al usuario).
pub const COND_REG_RAX: u8 = 0;
pub const COND_REG_RBX: u8 = 1;
pub const COND_REG_RCX: u8 = 2;
pub const COND_REG_RDX: u8 = 3;
pub const COND_REG_RSI: u8 = 4;
pub const COND_REG_RDI: u8 = 5;
pub const COND_REG_RBP: u8 = 6;
pub const COND_REG_RSP: u8 = 7;
pub const COND_REG_R8: u8 = 8;
pub const COND_REG_RIP: u8 = 16;
pub const COND_REG_RFLAGS: u8 = 17;
/// Pseudo-registro `addr`: en un accceso vigilado resuelve a la dirección que
/// disparó el trap. No es un registro del procesador: es la dirección del
/// evento, y permite expresar rangos sobre lo que se está vigilando.
pub const COND_REG_ADDR: u8 = 18;

fn reg_de_condicion(reg: u8, f: &crate::arch::isr_handlers::CrashFrame, addr: u64) -> u64 {
    match reg {
        COND_REG_RAX => f.rax,
        COND_REG_RBX => f.rbx,
        COND_REG_RCX => f.rcx,
        COND_REG_RDX => f.rdx,
        COND_REG_RSI => f.rsi,
        COND_REG_RDI => f.rdi,
        COND_REG_RBP => f.rbp,
        COND_REG_RSP => f.rsp,
        8 => f.r8,
        9 => f.r9,
        10 => f.r10,
        11 => f.r11,
        12 => f.r12,
        13 => f.r13,
        14 => f.r14,
        15 => f.r15,
        COND_REG_RIP => f.rip,
        COND_REG_RFLAGS => f.rflags,
        COND_REG_ADDR => addr,
        _ => 0,
    }
}

/// Nombre simbólico del registro, para el relato del kernel.
pub fn cond_reg_name(reg: u8) -> &'static str {
    match reg {
        COND_REG_RAX => "rax", COND_REG_RBX => "rbx", COND_REG_RCX => "rcx",
        COND_REG_RDX => "rdx", COND_REG_RSI => "rsi", COND_REG_RDI => "rdi",
        COND_REG_RBP => "rbp", COND_REG_RSP => "rsp",
        8 => "r8", 9 => "r9", 10 => "r10", 11 => "r11",
        12 => "r12", 13 => "r13", 14 => "r14", 15 => "r15",
        COND_REG_RIP => "rip", COND_REG_RFLAGS => "rflags", COND_REG_ADDR => "addr",
        _ => "?",
    }
}

pub fn cond_op_name(op: u8) -> &'static str {
    match op {
        COND_OP_EQ => "==", COND_OP_NE => "!=", COND_OP_LT => "<",
        COND_OP_LE => "<=", COND_OP_GT => ">", COND_OP_GE => ">=",
        _ => "?",
    }
}

fn evaluar_op(op: u8, actual: u64, valor: u64) -> bool {
    match op {
        COND_OP_NE => actual != valor,
        COND_OP_LT => (actual as i64) < (valor as i64),
        COND_OP_LE => (actual as i64) <= (valor as i64),
        COND_OP_GT => (actual as i64) > (valor as i64),
        COND_OP_GE => (actual as i64) >= (valor as i64),
        _ => actual == valor,
    }
}

/// Define (o reemplaza) la condición de un punto de parada en una dirección.
pub fn set_bp_cond(pid: u64, addr: u64, reg: u8, op: u8, value: u64) -> i64 {
    set_bp_condn(pid, addr, 1, 0, &[(reg, op, value), (0, 0, 0), (0, 0, 0), (0, 0, 0)])
}

/// Define una condición de DOS cláusulas unidas por Y lógico: se cumple si se
/// cumplen ambas. Es la forma de expresar un rango (`reg >= A` y `reg < B`).
pub fn set_bp_cond2(
    pid: u64, addr: u64,
    reg: u8, op: u8, value: u64,
    reg2: u8, op2: u8, value2: u64,
) -> i64 {
    set_bp_condn(pid, addr, 2, 0, &[(reg, op, value), (reg2, op2, value2), (0, 0, 0), (0, 0, 0)])
}

/// Forma general del lenguaje de condiciones: hasta CUATRO comparaciones
/// (`n` cláusulas) repartidas en DOS grupos; las cláusulas de un mismo grupo se
/// unen por Y lógico y los grupos por O lógico. `g2` es el índice de la primera
/// cláusula del segundo grupo (0 = no hay segundo grupo).
///
/// Con esto se expresa sin operadores nuevos:
///   * un rango ................ `A <= x < B`        -> n=2, g2=0
///   * una disyunción .......... `x == A || x == B`  -> n=2, g2=1
///   * un rango con guarda ..... `A <= x < B && y != 0` -> n=3, g2=0
///   * rango o valor exacto .... `(A <= x < B) || x == C` -> n=3, g2=2
pub fn set_bp_condn(pid: u64, addr: u64, n: u8, g2: u8, cl: &[(u8, u8, u64); 4]) -> i64 {
    if addr == 0 { return -22; }
    let n = n.clamp(1, 4);
    let g2 = if g2 >= n { 0 } else { g2 };
    // [T-174] Camino de syscall: espera el cerrojo de la tabla, como
    // `clear_watchpoints` (T-167). Con `try_lock`, la tabla en manos de otra
    // CPU daba EAGAIN.
    let mut guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid != pid || (*pp).state == ProcessState::Dead { continue; }
            let usadas = ((*pp).bp_cond_count as usize).min(4);
            let mut slot = usadas;
            for i in 0..usadas {
                if (*pp).bp_cond_addr[i] == addr { slot = i; break; }
            }
            if slot >= 4 { return -28; } // -ENOSPC
            (*pp).bp_cond_addr[slot] = addr;
            (*pp).bp_cond_clauses[slot] = n;
            (*pp).bp_cond_g2[slot] = g2;
            for c in 0..4usize {
                let (r, o, v) = cl[c];
                (*pp).bp_cond_regs[slot][c] = r;
                (*pp).bp_cond_ops[slot][c] = o;
                (*pp).bp_cond_vals[slot][c] = v;
            }
            (*pp).bp_cond_hits[slot] = 0;
            (*pp).bp_cond_skips[slot] = 0;
            (*pp).bp_cond_ignore[slot] = 0;
            if slot == usadas {
                (*pp).bp_cond_count = (usadas + 1) as u8;
            }
            return slot as i64;
        }
    }
    -3 // -ESRCH
}

pub fn clear_bp_cond(pid: u64, addr: u64) -> i64 {
    // [T-174] Camino de syscall: espera el cerrojo de la tabla, como
    // `clear_watchpoints` (T-167). Con `try_lock`, la tabla en manos de otra
    // CPU daba EAGAIN.
    let mut guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid != pid || (*pp).state == ProcessState::Dead { continue; }
            let n = ((*pp).bp_cond_count as usize).min(4);
            for i in 0..n {
                if (*pp).bp_cond_addr[i] == addr {
                    // Compactación de la tabla de condiciones del proceso.
                    for j in i..n.saturating_sub(1) {
                        (*pp).bp_cond_addr[j] = (*pp).bp_cond_addr[j + 1];
                        (*pp).bp_cond_clauses[j] = (*pp).bp_cond_clauses[j + 1];
                        (*pp).bp_cond_g2[j] = (*pp).bp_cond_g2[j + 1];
                        (*pp).bp_cond_regs[j] = (*pp).bp_cond_regs[j + 1];
                        (*pp).bp_cond_ops[j] = (*pp).bp_cond_ops[j + 1];
                        (*pp).bp_cond_vals[j] = (*pp).bp_cond_vals[j + 1];
                        (*pp).bp_cond_hits[j] = (*pp).bp_cond_hits[j + 1];
                        (*pp).bp_cond_skips[j] = (*pp).bp_cond_skips[j + 1];
                        (*pp).bp_cond_ignore[j] = (*pp).bp_cond_ignore[j + 1];
                    }
                    (*pp).bp_cond_count = n.saturating_sub(1) as u8;
                    return 0;
                }
            }
            return -2; // -ENOENT
        }
    }
    -3
}

/// Define una condición de DOS cláusulas unidas por Y lógico: se cumple si se
/// cumplen ambas. Es la forma de expresar un rango (`reg >= A` y `reg < B`).
pub fn set_bp_cond_ignore(pid: u64, addr: u64, n: u32) -> i64 {
    // [T-174] Camino de syscall: espera el cerrojo de la tabla, como
    // `clear_watchpoints` (T-167). Con `try_lock`, la tabla en manos de otra
    // CPU daba EAGAIN.
    let mut guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid != pid || (*pp).state == ProcessState::Dead { continue; }
            let cnt = ((*pp).bp_cond_count as usize).min(4);
            for i in 0..cnt {
                if (*pp).bp_cond_addr[i] == addr {
                    (*pp).bp_cond_ignore[i] = n;
                    return i as i64;
                }
            }
            return -2; // -ENOENT
        }
    }
    -3
}

/// Contadores de una condición: (aciertos, saltos).
pub fn bp_cond_stats(pid: u64, addr: u64) -> Option<(u32, u32, u32, u8, u8, [(u8, u8, u64); 4])> {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        unsafe {
            let pp = &*p.as_ptr();
            if pp.pid != pid || pp.state == ProcessState::Dead { continue; }
            let n = (pp.bp_cond_count as usize).min(4);
            for i in 0..n {
                if pp.bp_cond_addr[i] == addr {
                    let mut cl = [(0u8, 0u8, 0u64); 4];
                    for c in 0..4usize {
                        cl[c] = (pp.bp_cond_regs[i][c], pp.bp_cond_ops[i][c], pp.bp_cond_vals[i][c]);
                    }
                    return Some((pp.bp_cond_hits[i], pp.bp_cond_skips[i], pp.bp_cond_ignore[i], pp.bp_cond_clauses[i], pp.bp_cond_g2[i], cl));
                }
            }
            return None;
        }
    }
    None
}
pub enum CondEval {
    /// No hay condición para esta dirección: el trap se trata como siempre.
    SinCondicion,
    /// Hay condición y se cumple: el trazador debe ser notificado.
    Verdadera,
    /// Hay condición y no se cumple: el kernel reanuda sin despertar a nadie.
    Falsa,
}

/// Evalúa, si existe, la condición asociada a la dirección `addr` (la del punto
/// de parada) contra los registros del frame que provocó el trap.
pub fn eval_bp_cond(pid: u64, addr: u64, f: &crate::arch::isr_handlers::CrashFrame) -> CondEval {
    let mut guard = match PROCESS_TABLE.try_lock() { Some(g) => g, None => return CondEval::SinCondicion };
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid != pid || (*pp).state == ProcessState::Dead { continue; }
            let total = ((*pp).bp_cond_count as usize).min(4);
            for i in 0..total {
                if (*pp).bp_cond_addr[i] != addr { continue; }
                let n = ((*pp).bp_cond_clauses[i] as usize).clamp(1, 4);
                let g2 = ((*pp).bp_cond_g2[i] as usize).min(4);
                // Y lógico dentro de cada grupo; el resultado es la O de los grupos.
                let mut grupo1 = true;
                let mut grupo2 = g2 > 0;
                crate::drivers::serial::write_str("[BPCOND] PID=");
                crate::drivers::serial::write_usize(pid as usize);
                crate::drivers::serial::write_str(" addr=");
                crate::drivers::serial::write_hex(addr as usize);
                for c in 0..n {
                    let reg = (*pp).bp_cond_regs[i][c];
                    let op = (*pp).bp_cond_ops[i][c];
                    let valor = (*pp).bp_cond_vals[i][c];
                    let actual = reg_de_condicion(reg, f, addr);
                    let cumple = evaluar_op(op, actual, valor);
                    let en_g2 = g2 > 0 && c >= g2;
                    if en_g2 { grupo2 = grupo2 && cumple; } else { grupo1 = grupo1 && cumple; }
                    crate::drivers::serial::write_str(if c == 0 { " " } else if en_g2 && c == g2 { " || " } else { " && " });
                    crate::drivers::serial::write_str(cond_reg_name(reg));
                    crate::drivers::serial::write_str(cond_op_name(op));
                    crate::drivers::serial::write_hex(valor as usize);
                    crate::drivers::serial::write_str(" actual=");
                    crate::drivers::serial::write_hex(actual as usize);
                }
                let cumple = grupo1 || grupo2;
                if cumple {
                    (*pp).bp_cond_hits[i] = (*pp).bp_cond_hits[i].wrapping_add(1);
                    // `ignore N`: las N primeras evaluaciones verdaderas se
                    // consumen sin despertar al trazador.
                    if (*pp).bp_cond_ignore[i] > 0 {
                        (*pp).bp_cond_ignore[i] -= 1;
                        (*pp).bp_cond_skips[i] = (*pp).bp_cond_skips[i].wrapping_add(1);
                        crate::drivers::serial::write_str(" -> CIERTA (grupo1=");
                        crate::drivers::serial::write_str(if grupo1 { "1" } else { "0" });
                        crate::drivers::serial::write_str(" grupo2=");
                        crate::drivers::serial::write_str(if grupo2 { "1" } else { "0" });
                        crate::drivers::serial::write_str(") pero IGNORADA (ignore restante=");
                        crate::drivers::serial::write_usize((*pp).bp_cond_ignore[i] as usize);
                        crate::drivers::serial::write_str("): reanudado por el kernel\n");
                        return CondEval::Falsa;
                    }
                    crate::drivers::serial::write_str(" -> CIERTA (aciertos=");
                    crate::drivers::serial::write_usize((*pp).bp_cond_hits[i] as usize);
                    crate::drivers::serial::write_str("): parada notificada al trazador\n");
                    return CondEval::Verdadera;
                }
                (*pp).bp_cond_skips[i] = (*pp).bp_cond_skips[i].wrapping_add(1);
                crate::drivers::serial::write_str(" -> FALSA (saltos=");
                crate::drivers::serial::write_usize((*pp).bp_cond_skips[i] as usize);
                crate::drivers::serial::write_str("): reanudado por el kernel sin notificar\n");
                return CondEval::Falsa;
            }
            return CondEval::SinCondicion;
        }
    }
    CondEval::SinCondicion
}

pub fn bp_trap_addr(pid: u64, rip: u64, es_int3: bool, dr6: u64) -> u64 {
    if es_int3 {
        return rip.wrapping_sub(1);
    }
    if crate::arch::debug_regs::dr6_is_data_breakpoint(dr6) {
        if let Some(slot) = crate::arch::debug_regs::fired_slot(dr6) {
            let guard = PROCESS_TABLE.lock();
            for p in &guard.processes {
                unsafe {
                    let pp = &*p.as_ptr();
                    if pp.pid == pid && pp.state != ProcessState::Dead {
                        if slot < (pp.watch_count as usize).min(4) {
                            return pp.watch_addr[slot];
                        }
                        break;
                    }
                }
            }
        }
    }
    rip
}

/// ¿La ranura que disparó el trap es un punto de parada de ejecución?
pub fn bp_trap_es_ejecucion(pid: u64, dr6: u64) -> bool {
    let Some(slot) = crate::arch::debug_regs::fired_slot(dr6) else { return false };
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        unsafe {
            let pp = &*p.as_ptr();
            if pp.pid == pid && pp.state != ProcessState::Dead {
                return crate::arch::debug_regs::slot_is_exec(pp, slot);
            }
        }
    }
    false
}

/// Marca que la ranura `slot` debe volver a armarse en el próximo trap (tras
/// ejecutar UNA instrucción con el punto de parada de ejecución desactivado).
/// [FRENTE C] Guarda el DR6 de la parada en curso para que el trazador pueda
/// consultarlo (`PTRACE_GETTRAPINFO`).
pub fn anotar_dr6(pid: u64, dr6: u64) {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        unsafe {
            let pp = p.as_ptr() as *mut Process;
            if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                (*pp).stop_dr6 = dr6;
                return;
            }
        }
    }
}

/// [FRENTE C] Información de la última parada: (DR6, ranura que disparó o 0xFF,
/// dirección vigilada por esa ranura, código de longitud, RIP de la parada).
pub fn trap_info(pid: u64) -> Option<(u64, u8, u64, u8, u64)> {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        unsafe {
            let pp = &*p.as_ptr();
            if pp.pid == pid && pp.state != ProcessState::Dead {
                let dr6 = pp.stop_dr6;
                let n = (pp.watch_count as usize).min(4);
                let (slot, addr, len) = match crate::arch::debug_regs::fired_slot(dr6) {
                    Some(sl) if sl < n => (sl as u8, pp.watch_addr[sl], pp.watch_len[sl]),
                    _ => (0xFF, 0, 0),
                };
                return Some((dr6, slot, addr, len, pp.stop_addr));
            }
        }
    }
    None
}

pub fn marcar_rearmado(pid: u64, slot: usize) {
    let mut guard = match PROCESS_TABLE.try_lock() { Some(g) => g, None => return };
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                (*pp).bp_cond_rearm = slot as u8;
                return;
            }
        }
    }
}

/// Si hay un re-armado pendiente: devuelve la ranura, la re-arma y limpia el
/// estado. El trap que lo provoca (el paso de una instrucción) se consume.
pub fn tomar_rearmado(pid: u64) -> Option<usize> {
    let mut guard = match PROCESS_TABLE.try_lock() { Some(g) => g, None => return None };
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                let slot = (*pp).bp_cond_rearm;
                if slot == 0xFF {
                    return None;
                }
                (*pp).bp_cond_rearm = 0xFF;
                crate::arch::debug_regs::apply_for(&*pp);
                return Some(slot as usize);
            }
        }
    }
    None
}

pub fn is_process_actively_traced(pid: u64) -> bool {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                return proc.ptrace_traced
                    && proc.ptrace_tracer != 0
                    && proc.ptrace_tracer != pid
                    && proc.ptrace_engaged;
            }
        }
    }
    false
}

/// [CICLO v6.x] El proceso pidió el paso a paso PARA SÍ MISMO
/// (`ptrace(PTRACE_SINGLESTEP, propio_pid)`): es una auto-observación, así que
/// el trap resultante se consume en el kernel y la ejecución continúa, en
/// lugar de matar al proceso con un SIGTRAP que nadie pidió. Si además existe
/// un trazador externo activo, la parada se le entrega a él
/// (`is_process_actively_traced` tiene prioridad).
pub fn consume_self_singlestep(pid: u64) -> bool {
    let mut ptab = PROCESS_TABLE.lock();
    for p in ptab.processes.iter_mut() {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead && proc.ptrace_singlestep {
                proc.ptrace_singlestep = false;
                proc.stop_reported = true;
                return true;
            }
        }
    }
    false
}

pub fn is_process_traced(pid: u64) -> bool {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                return proc.ptrace_traced;
            }
        }
    }
    false
}
