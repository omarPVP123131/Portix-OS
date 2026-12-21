//! La sesión de depuración (fork, PTRACE_TRACEME, parada) y el control de ejecución.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ═══════════════════════════════════════════════════════════════════════════
//  Sesión de depuración interactiva (modelo `gdb`): bifurcar, trazar y parar
//
//  Secuencia verificable end-to-end:
//    1. `fork` + `PTRACE_TRACEME` en el hijo + `execve` del programa objetivo;
//    2. PARADA DE EXECVE notificada al trazador (waitpid -> WIFSTOPPED);
//    3. el trazador lee los registros del objetivo detenido y resuelve `main`
//       con la tabla de símbolos que el kernel publica en /proc/<pid>/symbols;
//    4. instala un INT3 (0xCC) en la imagen y CONTINÚA;
//    5. el objetivo se detiene al alcanzarlo: parada notificada con SIGTRAP,
//       RIP corregido al byte siguiente y simbolizado;
//    6. PASO A PASO: una instrucción y otra parada; el avance del RIP debe
//       coincidir con la longitud de la instrucción decodificada;
//    7. restauración del byte original, desenganche y salida real del hijo.
// ═══════════════════════════════════════════════════════════════════════════

/// Ejecuta el hijo trazado y devuelve su código de salida, o -1 si el exec falló.
pub(super) fn hijo_trazado(programa: &str) -> i32 {
    // El hijo pide ser trazado ANTES de reemplazar su imagen: así el `execve`
    // provoca la parada inicial que el trazador observa.
    let _ = sys_ptrace(PTRACE_TRACEME, 0, 0, 0);
    let mut path = String::from(programa);
    if !path.starts_with('/') { path = format!("/bin/{}", programa); }
    path.push('\0');
    let argv: [*const u8; 2] = [path.as_ptr(), core::ptr::null()];
    let r = portix_rt::syscall::sys_execve(path.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
    println!("[dbg] el hijo no pudo ejecutar '{}' (error {})", programa, r);
    127
}

pub(super) fn esperar_parada(pid: u64, status: &mut i32, etiqueta: &str) -> bool {
    let r = waitpid(pid as i32, status, WUNTRACED);
    let st = *status;
    let ok = r == pid as i64 && wifstopped(st);
    println!("[dbg] {}: waitpid -> pid={} status=0x{:04x} ({}: señal={})", etiqueta, r, st,
             if wifstopped(st) { "DETENIDO" } else if wifexited(st) { "TERMINADO" } else { "otro" },
             if wifstopped(st) { wstopsig(st) } else { 0 });
    ok
}

// ═══════════════════════════════════════════════════════════════════════════
//  Control de ejecución del objetivo: paso a paso, paso sobre llamada y pila
// ═══════════════════════════════════════════════════════════════════════════

/// Rango del segmento de código de las imágenes de usuario y de su pila (ver
/// `elf.rs`: el texto se carga en 0x2000_0000 y la pila crece bajo STACK_TOP).
/// Se usan para validar los candidatos de retorno en el backtrace.
const TEXTO_BASE: u64 = 0x2000_0000;
const TEXTO_FIN: u64 = 0x2100_0000;
pub(super) const PILA_BASE: u64 = 0x7EFF_FFF0_0000;
const PILA_FIN: u64 = 0x7F00_0000_0000;

fn es_codigo(a: u64) -> bool { a >= TEXTO_BASE && a < TEXTO_FIN }
pub(super) fn es_pila(a: u64) -> bool { a >= PILA_BASE && a < PILA_FIN }

pub(super) fn instruccion_en(pid: u64, addr: u64) -> Instruccion {
    let bytes = leer_bytes(pid, addr, VENTANA);
    decodificar(&bytes, addr)
}

/// Ejecuta EXACTAMENTE una instrucción del objetivo usando el Trap Flag real
/// del procesador (`PTRACE_SINGLESTEP` escribe TF en el frame IRET) y relata la
/// instrucción ejecutada, con su símbolo y su longitud.
fn paso_instruccion(hijo: u64, st: &mut i32, syms: &[Simbolo]) -> bool {
    let mut r0 = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, hijo as i64, 0, &mut r0 as *mut UserRegs as usize) < 0 {
        return false;
    }
    let ins = instruccion_en(hijo, r0.rip);
    if sys_ptrace(PTRACE_SINGLESTEP, hijo as i64, 0, 0) < 0 {
        println!("[SESSION-FAIL] PTRACE_SINGLESTEP rechazado");
        return false;
    }
    if !esperar_parada(hijo, st, "paso") {
        println!("[SESSION-FAIL] el objetivo no se detuvo tras el paso");
        return false;
    }
    let mut r1 = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, hijo as i64, 0, &mut r1 as *mut UserRegs as usize);
    let nombre = simbolizar(syms, r0.rip).unwrap_or_else(|| String::from("?"));
    println!("[SESSION-STEP] 0x{:016x} <{}>: {} ({} B) -> RIP=0x{:016x}",
             r0.rip, nombre, ins.texto, ins.len, r1.rip);
    true
}

/// Paso a NIVEL de llamada (`next`): si la instrucción actual es un `call`, se
/// planta un breakpoint temporal en la dirección de RETORNO y se reanuda, de
/// modo que la llamada se ejecuta completa y el objetivo se detiene al volver.
/// Si no es una llamada, se comporta como un paso normal.
fn paso_sobre_llamada(hijo: u64, st: &mut i32, syms: &[Simbolo]) -> bool {
    let mut r0 = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, hijo as i64, 0, &mut r0 as *mut UserRegs as usize) < 0 {
        return false;
    }
    let ins = instruccion_en(hijo, r0.rip);
    if !ins.texto.starts_with("call") {
        println!("[SESSION-NEXT] 0x{:016x}: {} no es una llamada -> paso simple", r0.rip, ins.texto);
        return paso_instruccion(hijo, st, syms);
    }
    let retorno = r0.rip + ins.len as u64;
    let orig = peek_u64(hijo, retorno).map(|v| (v & 0xFF) as u8).unwrap_or(0);
    if !poke_u64(hijo, retorno, (peek_u64(hijo, retorno).unwrap_or(0) & !0xFF) | 0xCC) {
        println!("[SESSION-FAIL] no se pudo plantar el breakpoint temporal en 0x{:016x}", retorno);
        return false;
    }
    println!("[SESSION-NEXT] 0x{:016x}: {} ({} B) -> breakpoint temporal en el retorno 0x{:016x}",
             r0.rip, ins.texto, ins.len, retorno);
    if sys_ptrace(PTRACE_CONT, hijo as i64, 0, 0) < 0 {
        return false;
    }
    if !esperar_parada(hijo, st, "retorno de llamada") {
        println!("[SESSION-FAIL] el objetivo no se detuvo al retornar de la llamada");
        return false;
    }
    // El breakpoint temporal se retira SIEMPRE: no dejar basura en el código del
    // objetivo es la regla de oro de un depurador.
    let mut r1 = UserRegs::default();
    let _ = sys_ptrace(PTRACE_GETREGS, hijo as i64, 0, &mut r1 as *mut UserRegs as usize);
    if let Some(v) = peek_u64(hijo, retorno) {
        let _ = poke_u64(hijo, retorno, (v & !0xFF) | orig as u64);
    }
    if r1.rip == retorno + 1 {
        r1.rip = retorno;
        let _ = sys_ptrace(PTRACE_SETREGS, hijo as i64, 0, &r1 as *const UserRegs as usize);
        let nombre = simbolizar(syms, r1.rip).unwrap_or_else(|| String::from("?"));
        println!("[SESSION-NEXT] llamada completada: parada en el retorno 0x{:016x} <{}> (byte temporal restaurado, RIP rebobinado)",
                 retorno, nombre);
    } else {
        println!("[SESSION-NEXT] el objetivo se detuvo en 0x{:016x} y no en el retorno 0x{:016x} (byte temporal restaurado)",
                 r1.rip, retorno);
    }
    true
}

/// Pila de llamadas del objetivo. Primero intenta la cadena clásica de frame
/// pointers (`RBP` -> [RBP] = RBP anterior, [RBP+8] = dirección de retorno); si
/// el código no conserva marco (habitual en binarios optimizados), barre el
/// marco de pila buscando valores que caigan en el segmento de código. Se
/// declara siempre qué estrategia se usó: un backtrace heurístico no debe
/// disfrazarse de exacto.
fn backtrace(hijo: u64, syms: &[Simbolo], max: usize) -> usize {
    let mut r = UserRegs::default();
    if sys_ptrace(PTRACE_GETREGS, hijo as i64, 0, &mut r as *mut UserRegs as usize) < 0 {
        return 0;
    }
    println!("[SESSION-BT] pila de llamadas del objetivo (RIP=0x{:016x} RSP=0x{:016x} RBP=0x{:016x})",
             r.rip, r.rsp, r.rbp);
    let nombre_de = |a: u64| simbolizar(syms, a).unwrap_or_else(|| String::from("?"));
    let mut marcos = 1usize;

    let cadena_valida = es_pila(r.rbp)
        && peek_u64(hijo, r.rbp + 8).map(es_codigo).unwrap_or(false)
        && r.rbp >= r.rsp;
    if !cadena_valida {
        println!("[SESSION-BT] estrategia: barrido del marco de pila (el objetivo no conserva frame pointer)");
        println!("[SESSION-BT]   #0  0x{:016x} <{}>  (punto de parada)", r.rip, nombre_de(r.rip));
        let mut off = 0u64;
        while off < 512 && marcos < max {
            if let Some(v) = peek_u64(hijo, r.rsp + off) {
                if es_codigo(v) && v != r.rip {
                    println!("[SESSION-BT]   #{}  0x{:016x} <{}>  (pila+0x{:x})", marcos, v, nombre_de(v), off);
                    marcos += 1;
                }
            }
            off += 8;
        }
        if marcos == 1 {
            println!("[SESSION-BT]   (sin direcciones de retorno reconocibles en el marco actual)");
        }
        return marcos;
    }

    println!("[SESSION-BT] estrategia: cadena de frame pointers (RBP)");
    println!("[SESSION-BT]   #0  0x{:016x} <{}>  (punto de parada)", r.rip, nombre_de(r.rip));
    let mut rbp = r.rbp;
    while marcos < max && es_pila(rbp) {
        let ret = match peek_u64(hijo, rbp + 8) { Some(v) => v, None => break };
        if !es_codigo(ret) { break; }
        println!("[SESSION-BT]   #{}  0x{:016x} <{}>  (marco RBP=0x{:016x})", marcos, ret, nombre_de(ret), rbp);
        marcos += 1;
        match peek_u64(hijo, rbp) {
            Some(sig) if sig > rbp && es_pila(sig) => rbp = sig,
            _ => break,
        }
    }
    marcos
}

/// Intérprete de comandos del depurador: la misma superficie que un depurador
/// de consola — paso a paso, paso a nivel de llamada, pila de llamadas,
/// registros, memoria, continuar y salir.
pub(super) fn ejecutar_comandos(
    hijo: u64, st: &mut i32, syms: &[Simbolo], regs_bp: &UserRegs, lista: &str,
) -> usize {
    let mut ejecutados = 0usize;
    for bruto in lista.split(',') {
        let cmd = bruto.trim();
        if cmd.is_empty() { continue; }
        let partes: Vec<&str> = cmd.split_whitespace().collect();
        println!("[SESSION-CMD] >> {}", cmd);
        match partes[0] {
            "step" | "s" => { if paso_instruccion(hijo, st, syms) { ejecutados += 1; } }
            "next" | "n" => { if paso_sobre_llamada(hijo, st, syms) { ejecutados += 1; } }
            "bt" => { if backtrace(hijo, syms, 8) > 0 { ejecutados += 1; } }
            "cond" => {
                // cond <registro> <op> <valor>: la condición se aplica al punto
                // de parada de la sesión y la evalúa el kernel en cada disparo.
                if partes.len() >= 4 {
                    let r = reg_de_nombre(partes[1]);
                    let o = op_de_nombre(partes[2]);
                    let v = parse_u64(partes[3]);
                    match (r, o, v) {
                        (Some(r), Some(o), Some(v)) => {
                            if poner_condicion(hijo, regs_bp.rip, r, o, v) {
                                println!("[SESSION-COND] condición activa en 0x{:016x}: {} {} {:#x}",
                                         regs_bp.rip, nombre_de_reg(r), nombre_de_op(o), v);
                                ejecutados += 1;
                            } else {
                                println!("[SESSION-FAIL] el kernel rechazó la condición");
                            }
                        }
                        _ => println!("[SESSION-CMD] uso: cond <registro> <op> <valor>"),
                    }
                } else {
                    println!("[SESSION-CMD] uso: cond <registro> <op> <valor>");
                }
            }
            "wcond" => {
                // wcond <dirección> <registro> <op> <valor> [ignore N]
                if partes.len() >= 5 {
                    let (a, r, o, v) = (parse_u64(partes[1]), reg_de_nombre(partes[2]),
                                        op_de_nombre(partes[3]), parse_u64(partes[4]));
                    match (a, r, o, v) {
                        (Some(a), Some(r), Some(o), Some(v)) => {
                            if armar_watch_cond(hijo, a, r, o, v) {
                                if partes.len() >= 7 && partes[5] == "ignore" {
                                    if let Some(n) = parse_u64(partes[6]) {
                                        let _ = poner_ignore(hijo, a, n as u32);
                                        println!("[SESSION-WCOND] ignore {} aplicado a 0x{:016x}", n, a);
                                    }
                                }
                                println!("[SESSION-WCOND] vigilancia de escritura en 0x{:016x} si {} {} {:#x}", a, nombre_de_reg(r), nombre_de_op(o), v);
                                ejecutados += 1;
                            } else {
                                println!("[SESSION-FAIL] el kernel rechazó el watchpoint condicional");
                            }
                        }
                        _ => println!("[SESSION-CMD] uso: wcond <dirección> <registro> <op> <valor> [ignore N]"),
                    }
                } else {
                    println!("[SESSION-CMD] uso: wcond <dirección> <registro> <op> <valor> [ignore N]");
                }
            }
            "ignore" => {
                if partes.len() >= 3 {
                    if let (Some(a), Some(n)) = (parse_u64(partes[1]), parse_u64(partes[2])) {
                        if poner_ignore(hijo, a, n as u32) {
                            println!("[SESSION-IGNORE] 0x{:016x}: los primeros {} aciertos no despertarán al trazador", a, n);
                            ejecutados += 1;
                        } else {
                            println!("[SESSION-FAIL] esa dirección no tiene condición registrada");
                        }
                    }
                } else {
                    println!("[SESSION-CMD] uso: ignore <dirección> <n>");
                }
            }
            "range" => {
                // range <registro|addr> <min> <max>
                if partes.len() >= 4 {
                    let (r, lo, hi) = (reg_de_nombre(partes[1]), parse_u64(partes[2]), parse_u64(partes[3]));
                    match (r, lo, hi) {
                        (Some(r), Some(lo), Some(hi)) => {
                            if poner_rango(hijo, regs_bp.rip, r, lo, hi) {
                                println!("[SESSION-RANGE] 0x{:016x}: {} <= {} < {:#x}", regs_bp.rip, nombre_de_reg(r), "valor", hi);
                                ejecutados += 1;
                            } else {
                                println!("[SESSION-FAIL] el kernel rechazó el rango");
                            }
                        }
                        _ => println!("[SESSION-CMD] uso: range <registro|addr> <min> <max>"),
                    }
                } else {
                    println!("[SESSION-CMD] uso: range <registro|addr> <min> <max>");
                }
            }
            "cond2" => {
                // cond2 <reg> <op> <val> <reg> <op> <val>
                if partes.len() >= 7 {
                    let (a, b, c) = (reg_de_nombre(partes[1]), op_de_nombre(partes[2]), parse_u64(partes[3]));
                    let (d, e, f) = (reg_de_nombre(partes[4]), op_de_nombre(partes[5]), parse_u64(partes[6]));
                    match (a, b, c, d, e, f) {
                        (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)) => {
                            if poner_condicion2(hijo, regs_bp.rip, a, b, c, d, e, f) {
                                println!("[SESSION-COND2] 0x{:016x}: {} {} {:#x} && {} {} {:#x}",
                                         regs_bp.rip, nombre_de_reg(a), nombre_de_op(b), c,
                                         nombre_de_reg(d), nombre_de_op(e), f);
                                ejecutados += 1;
                            } else {
                                println!("[SESSION-FAIL] el kernel rechazó la conjunción");
                            }
                        }
                        _ => println!("[SESSION-CMD] uso: cond2 <reg> <op> <val> <reg> <op> <val>"),
                    }
                } else {
                    println!("[SESSION-CMD] uso: cond2 <reg> <op> <val> <reg> <op> <val>");
                }
            }
            "condn" => {
                // condn <n> <g2> <reg> <op> <valor> [<reg> <op> <valor> ...]
                if partes.len() >= 6 {
                    let n = parse_u64(partes[1]).unwrap_or(1) as u32;
                    let g2 = parse_u64(partes[2]).unwrap_or(0) as u32;
                    let mut cl = [CondClause::default(); 4];
                    let mut ok = true;
                    for c in 0..(n.min(4) as usize) {
                        let base = 3 + c * 3;
                        if base + 2 >= partes.len() { ok = false; break; }
                        match (reg_de_nombre(partes[base]), op_de_nombre(partes[base + 1]), parse_u64(partes[base + 2])) {
                            (Some(r), Some(o), Some(v)) => cl[c] = CondClause { reg: r, op: o, value: v },
                            _ => { ok = false; break; }
                        }
                    }
                    if ok && poner_condicion_n(hijo, regs_bp.rip, n, g2, &cl) {
                        if let Some(x) = leer_condicion(hijo, regs_bp.rip) {
                            println!("[SESSION-CONDN] 0x{:016x}: {}", regs_bp.rip, describir_condicion(&x));
                        }
                        ejecutados += 1;
                    } else {
                        println!("[SESSION-FAIL] el kernel rechazó la condición general");
                    }
                } else {
                    println!("[SESSION-CMD] uso: condn <n> <g2> <reg> <op> <valor> [<reg> <op> <valor> ...]");
                }
            }
            "conds" => {
                let mut n = 0;
                let bps = cargar_bps(hijo);
                for (addr, _, sim) in bps.iter() {
                    if let Some(st) = leer_condicion(hijo, *addr) {
                        println!("[SESSION-CONDS] 0x{:016x} <{}> if {} {} {:#x}  aciertos={} saltos={}",
                                 addr, sim, nombre_de_reg(st.clauses[0].reg), nombre_de_op(st.clauses[0].op), st.clauses[0].value, st.hits, st.skips);
                        n += 1;
                    }
                }
                if n == 0 { println!("[SESSION-CONDS] (sin condiciones activas)"); }
                ejecutados += 1;
            }
            "regs" | "r" => {
                let mut r = *regs_bp;
                if sys_ptrace(PTRACE_GETREGS, hijo as i64, 0, &mut r as *mut UserRegs as usize) == 0 {
                    print_registers(&r);
                    ejecutados += 1;
                }
            }
            "mem" | "m" => {
                if partes.len() >= 2 {
                    if let Some(a) = parse_u64(partes[1]) {
                        let n = if partes.len() >= 3 { parse_u64(partes[2]).unwrap_or(32) as usize } else { 32 };
                        let bytes = leer_bytes(hijo, a, n);
                        println!("[SESSION-MEM] 0x{:016x} ({} B)", a, bytes.len());
                        for (i, b) in bytes.iter().enumerate() {
                            if i % 16 == 0 { print!("  0x{:016x}: ", a + i as u64); }
                            print!("{:02x} ", b);
                            if i % 16 == 15 { println!(""); }
                        }
                        if bytes.len() % 16 != 0 { println!(""); }
                        ejecutados += 1;
                    }
                } else {
                    println!("[SESSION-CMD] uso: mem <dirección> [bytes]");
                }
            }
            "cont" | "c" => {
                if sys_ptrace(PTRACE_CONT, hijo as i64, 0, 0) == 0 && esperar_parada(hijo, st, "continuar") {
                    ejecutados += 1;
                }
            }
            "quit" | "q" => {
                println!("[SESSION-CMD] salida solicitada");
                break;
            }
            otro => println!("[SESSION-CMD] comando desconocido: {} (step|next|bt|regs|mem|cont|quit)", otro),
        }
    }
    ejecutados
}
