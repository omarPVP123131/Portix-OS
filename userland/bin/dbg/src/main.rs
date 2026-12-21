// userland/bin/dbg/src/main.rs — Depurador de Ring 3 de Portix OS (v3.0.0)
//
// Ciclo de mantenimiento v6.x: el depurador deja de ser una demostración y
// pasa a operar sobre información real del sistema:
//
//   * PTRACE_PEEKTEXT/POKEDATA operan sobre el espacio de direcciones del
//     PROCESO OBJETIVO (el kernel los resuelve con el CR3 del objetivo y
//     atraviesa el bit de sólo lectura de la página, como un depurador real).
//   * `/proc/<pid>/symbols` publica la tabla `.symtab` del ejecutable, de modo
//     que el depurador resuelve nombres, direcciones y desensambla con
//     simbolización de destinos.
//   * Puntos de parada persistentes con semántica de depurador real: el byte
//     0xCC pertenece al PROGRAMA, así que el registro (dirección + byte
//     original) vive en `/tmp/dbg-<imagen>.bps` y se rearma automáticamente
//     sobre el objetivo vivo, verificando cada paso con PTRACE_PEEKTEXT.
//   * Puntos de vigilancia por HARDWARE (DR0-DR3 del CPU) vía las extensiones
//     PTRACE_SETWATCHPOINT/CLEARWATCHPOINTS/GETWATCHPOINTS.
#![no_std]
#![no_main]

extern crate alloc;

mod disasm;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use disasm::{decodificar, Instruccion, VENTANA};
use portix_rt::{
    println, print, fork, waitpid, fs,
    process::{WUNTRACED, wifexited, wexitstatus, wifstopped, wstopsig, wtermsig},
    syscall::{
        sys_ptrace, UserRegs,
        PTRACE_TRACEME, PTRACE_PEEKDATA, PTRACE_POKEDATA, PTRACE_PEEKTEXT,
        PTRACE_CONT, PTRACE_SINGLESTEP, PTRACE_SETREGS,
        PTRACE_GETREGS, PTRACE_ATTACH, PTRACE_DETACH,
        PTRACE_SETWATCHPOINT, PTRACE_CLEARWATCHPOINTS, PTRACE_GETWATCHPOINTS,
        watch_cfg, DR7_RW_WRITE, DR7_RW_RW, DR7_RW_EXEC,
        PTRACE_SETBPCOND, PTRACE_GETBPCOND, PTRACE_CLEARBPCOND, PTRACE_SETBPCIGNORE,
        PTRACE_SETBPCOND2, BpCond2, PTRACE_SETBPCONDN, BpCondN, CondClause,
        PTRACE_GETTRAPINFO, TrapInfo, split_watch_range,
        BpCond, BpCondStat,
        CREG_RAX, CREG_RBX, CREG_RCX, CREG_RDX, CREG_RSI, CREG_RDI, CREG_RBP,
        CREG_RSP, CREG_R8, CREG_R9, CREG_R10, CREG_R11, CREG_R12, CREG_R13,
        CREG_R14, CREG_R15, CREG_RIP, CREG_RFLAGS, CREG_ADDR,
        COP_EQ, COP_NE, COP_LT, COP_LE, COP_GT, COP_GE,
    }
};

// Submódulos separados de este fichero (T-269); se reexportan enteros.
mod target;
mod breakpoints;
mod watchpoints;
mod inspect;
mod stepping;
mod conditions;
mod ranges;
mod condition_language;
use target::*;
use breakpoints::*;
use watchpoints::*;
use inspect::*;
use stepping::*;
use conditions::*;
use ranges::*;
use condition_language::*;

// ═══════════════════════════════════════════════════════════════════════════
//  Utilidades de línea de comandos y de texto
// ═══════════════════════════════════════════════════════════════════════════

fn parse_args(argc: i32, argv: *const *const u8) -> Vec<String> {
    let mut args = Vec::new();
    for i in 0..argc {
        unsafe {
            let ptr = *argv.add(i as usize);
            if ptr.is_null() { break; }
            let mut len = 0;
            while *ptr.add(len) != 0 { len += 1; }
            let bytes = core::slice::from_raw_parts(ptr, len);
            if let Ok(s) = core::str::from_utf8(bytes) {
                args.push(s.to_string());
            }
        }
    }
    args
}

/// Nombre publicado por `/proc/<pid>/status` (campo `Name:`).
fn nombre_de_proceso(pid: u64) -> Option<String> {
    let txt = leer_proc(pid, "status")?;
    for linea in txt.lines() {
        let t = linea.trim_start();
        if let Some(resto) = t.strip_prefix("Name:") {
            return Some(resto.trim().to_string());
        }
    }
    None
}

/// Procesos vivos (PID, nombre) enumerados a través del directorio `/proc`.
fn listar_procesos() -> Vec<(u64, String)> {
    let mut out: Vec<(u64, String)> = Vec::new();
    let mut buf = [0u8; 2048];
    let n = portix_rt::syscall::sys_getdents(b"/proc\0".as_ptr(), buf.as_mut_ptr(), buf.len());
    if n <= 0 { return out; }
    let total = n as usize;
    let mut off = 0usize;
    while off + 19 <= total {
        let reclen = u16::from_le_bytes([buf[off + 16], buf[off + 17]]) as usize;
        if reclen == 0 || off + reclen > total { break; }
        let ns = off + 19;
        let mut ne = ns;
        while ne < off + reclen && buf[ne] != 0 { ne += 1; }
        if let Ok(nombre) = core::str::from_utf8(&buf[ns..ne]) {
            if let Ok(pid) = nombre.parse::<u64>() {
                if let Some(n) = nombre_de_proceso(pid) {
                    out.push((pid, n));
                }
            }
        }
        off += reclen;
    }
    out
}

/// Resuelve el objetivo de depuración. Admite tres formas, igual que las
/// herramientas reales del ecosistema Unix:
///   * `self`      → el propio depurador (equivalente a `gdb -p $$`);
///   * un número   → ese PID literal;
///   * un NOMBRE   → primer proceso vivo con ese nombre (equivalente a
///                   `gdb -p $(pgrep -o nombre)`), eligiendo el PID más bajo
///                   —el proceso más antiguo y por tanto el más estable— y
///                   descartando al propio depurador.
fn parse_pid(s: &str) -> Option<u64> {
    if s == "self" || s == "propio" { return Some(portix_rt::syscall::sys_getpid()); }
    if let Some(p) = parse_u64(s) { return Some(p); }
    let propio = portix_rt::syscall::sys_getpid();
    let mut mejor: Option<u64> = None;
    for (pid, nombre) in listar_procesos() {
        if pid == propio || nombre != s { continue; }
        mejor = match mejor { Some(m) if m <= pid => Some(m), _ => Some(pid) };
    }
    mejor
}

fn parse_u64(s: &str) -> Option<u64> {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<u64>().ok()
    }
}

fn print_registers(regs: &UserRegs) {
    println!("Registers (x86_64):");
    println!("  RAX: {:#018x}  RBX: {:#018x}", regs.rax, regs.rbx);
    println!("  RCX: {:#018x}  RDX: {:#018x}", regs.rcx, regs.rdx);
    println!("  RSI: {:#018x}  RDI: {:#018x}", regs.rsi, regs.rdi);
    println!("  RBP: {:#018x}  RSP: {:#018x}", regs.rbp, regs.rsp);
    println!("  R8:  {:#018x}  R9:  {:#018x}", regs.r8, regs.r9);
    println!("  R10: {:#018x}  R11: {:#018x}", regs.r10, regs.r11);
    println!("  R12: {:#018x}  R13: {:#018x}", regs.r12, regs.r13);
    println!("  R14: {:#018x}  R15: {:#018x}", regs.r14, regs.r15);
    println!("  RIP: {:#018x}  EFLAGS: {:#010x}", regs.rip, regs.eflags);
    println!("  FS:  {:#018x}  GS:     {:#018x}", regs.fs_base, regs.gs_base);
}

// ═══════════════════════════════════════════════════════════════════════════
//  Trazador del kernel
// ═══════════════════════════════════════════════════════════════════════════

fn control_tracer(arg: &str) -> i32 {
    let file = match fs::File::open("/proc/syscalls", 1) {
        Ok(f) => f,
        Err(e) => {
            println!("[dbg] No se pudo abrir /proc/syscalls para escritura (error {})", e);
            return 1;
        }
    };
    match file.write(arg.as_bytes()) {
        Ok(n) => {
            println!("[dbg] Trazador: comando '{}' aplicado ({} bytes escritos en /proc/syscalls)", arg, n);
            0
        }
        Err(e) => {
            println!("[dbg] Trazador: comando rechazado por el kernel (error {})", e);
            1
        }
    }
}

fn ayuda() -> i32 {
    println!("Portix Debugger (dbg) {} — depurador de Ring 3 simbolizado", portix_rt::PORTIX_VERSION);
    println!("usage: dbg <executable> [args]        lanza un binario bajo el depurador (ptrace)");
    println!("       dbg -p <pid>                   se engancha a un proceso vivo (PTRACE_ATTACH)");
    println!("       dbg <pid|self|nombre> [accion]    inspecciona un proceso vivo via /proc");
    println!("           status|cmdline|maps|profiler|syscalls");
    println!("           symbols [filtro]           tabla .symtab publicada por el kernel");
    println!("           peek <dir> [n]             volcado hexadecimal de la memoria del objetivo");
    println!("           disasm <simbolo|dir> [n]   desensamblado con simbolizacion de destinos");
    println!("       dbg --break <pid|self|nombre> <sim|dir>   instala un INT3 persistente en el objetivo");
    println!("       dbg --bp-list <pid>            verifica los puntos de parada instalados");
    println!("       dbg --bp-clear <pid>           restaura los bytes originales");
    println!("       dbg --watch <pid|self|nombre> <sim|dir> <len> [w|rw]   vigilancia por hardware (DR0-DR3)");
    println!("       dbg --watch-list <pid> | --watch-clear <pid>");
    println!("       dbg --trace [on|off|clear]     controla el trazador de syscalls del kernel");
    println!("       dbg --version                  version y capacidades");
    0
}

// ═══════════════════════════════════════════════════════════════════════════
//  Entrada
// ═══════════════════════════════════════════════════════════════════════════

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let args = parse_args(argc, argv);
    if args.len() < 2 {
        return ayuda();
    }

    if args[1] == "--version" || args[1] == "version" {
        println!("portix-dbg {} (depurador simbolizado de Ring 3 + telemetria del kernel)", portix_rt::PORTIX_VERSION);
        println!("  simbolos            : /proc/<pid>/symbols (tabla .symtab del ELF en runtime)");
        println!("  memoria del objetivo: PTRACE_PEEKTEXT/POKEDATA sobre el CR3 del proceso");
        println!("  puntos de parada    : INT3 persistente en la imagen (/tmp/dbg-<pid>.bps)");
        println!("  objetivo            : <pid> | self | <nombre de proceso vivo> (via /proc)");
        println!("  vigilancia hardware : DR0-DR3 via PTRACE_SETWATCHPOINT (extension de Portix)");
        println!("  desensamblado       : decodificador x86-64 con simbolizacion de destinos");
        println!("  sesion interactiva  : --session <programa> [símbolo] [comandos] (fork+TRACEME+exec, paradas por waitpid)");
        println!("  comandos de sesion  : step|next|bt|regs|mem <dir> [n]|cond <reg> <op> <valor>|conds|cont|quit");
        println!("  condiciones (kernel): --condtest [programa] | --bcond <pid> <dir> <reg> <op> <valor> | --bcond-list <pid>");
        println!("  datos con expresión  : --wcondtest [programa] | --wcond <pid> <dir> <reg> <op> <valor> [ignore N]");
        println!("  conjunción y rango   : --rangetest [programa] | --range <pid> <dir> <reg|addr> <min> <max>");
        println!("  lenguaje completo    : --ortest [programa] (Y, O, rango, rango con guarda)");
        println!("  búfer repartido      : --buftest [programa] | --watch <pid> <dir> <hasta 32> (trozos alineados en DR0-DR3)");
        println!("  perfiles de CPU     : /proc/profiler (muestreo a 100 Hz por funcion del ELF)");
        println!("  trazas de syscalls  : /proc/syscalls (trazador TSC)");
        return 0;
    }

    if args[1] == "--session" || args[1] == "--run" {
        if args.len() < 3 { println!("usage: dbg --session <programa> [simbolo_inicial]"); return 1; }
        let objetivo = args[2].clone();
        let simbolo = if args.len() >= 4 { args[3].clone() } else { String::from("main") };
        // El shell entrega los argumentos ya separados: se recompone la lista de
        // comandos con todo lo que venga a partir del cuarto argumento, de modo
        // que `mem 0x20000000 32` llegue íntegro al intérprete.
        let comandos = if args.len() >= 5 { args[4..].join(" ") } else { String::new() };
        return cmd_session(&objetivo, &simbolo, &comandos);
    }

    if args[1] == "--trace" {
        let arg = if args.len() >= 3 { args[2].as_str() } else { "" };
        if arg.is_empty() {
            let _ = dump_proc_file("/proc/syscalls");
            return 0;
        }
        return control_tracer(arg);
    }

    if args[1] == "--ortest" {
        let objetivo = if args.len() >= 3 { args[2].clone() } else { String::from("hello") };
        return cmd_ortest(&objetivo);
    }
    if args[1] == "--buftest" {
        let objetivo = if args.len() >= 3 { args[2].clone() } else { String::from("hello") };
        return cmd_buftest(&objetivo);
    }
    if args[1] == "--rangetest" {
        let objetivo = if args.len() >= 3 { args[2].clone() } else { String::from("hello") };
        return cmd_rangetest(&objetivo);
    }
    if args[1] == "--range" {
        if args.len() < 7 {
            println!("usage: dbg --range <pid> <dirección> <registro|addr> <min> <max>");
            return 1;
        }
        let pid = match parse_pid(&args[2]) { Some(p) if p > 0 => p, _ => { println!("[dbg] pid invalido"); return 1; } };
        return cmd_range(pid, &args[3], &args[4], &args[5], &args[6]);
    }
    if args[1] == "--wcondtest" {
        let objetivo = if args.len() >= 3 { args[2].clone() } else { String::from("hello") };
        return cmd_wcondtest(&objetivo);
    }
    if args[1] == "--wcond" {
        if args.len() < 7 {
            println!("usage: dbg --wcond <pid> <dirección> <registro> <op> <valor> [ignore N]");
            return 1;
        }
        let pid = match parse_pid(&args[2]) { Some(p) if p > 0 => p, _ => { println!("[dbg] pid invalido"); return 1; } };
        let ign = if args.len() >= 8 { parse_u64(&args[7]).unwrap_or(0) as u32 } else { 0 };
        return cmd_wcond(pid, &args[3], &args[4], &args[5], &args[6], ign);
    }
    if args[1] == "--condtest" {
        let objetivo = if args.len() >= 3 { args[2].clone() } else { String::from("hello") };
        return cmd_condtest(&objetivo);
    }
    if args[1] == "--bcond" {
        if args.len() < 7 {
            println!("usage: dbg --bcond <pid> <dirección|símbolo> <registro> <op> <valor>");
            return 1;
        }
        let pid = match parse_pid(&args[2]) { Some(p) if p > 0 => p, _ => { println!("[dbg] pid invalido"); return 1; } };
        return cmd_bcond(pid, &args[3], &args[4], &args[5], &args[6]);
    }
    if args[1] == "--bcond-list" {
        if args.len() < 3 { println!("usage: dbg --bcond-list <pid>"); return 1; }
        let pid = match parse_pid(&args[2]) { Some(p) => p, _ => { println!("[dbg] pid invalido"); return 1; } };
        return cmd_bcond_list(pid);
    }
    if args[1] == "--bcond-clear" {
        if args.len() < 4 { println!("usage: dbg --bcond-clear <pid> <dirección|símbolo>"); return 1; }
        let pid = match parse_pid(&args[2]) { Some(p) => p, _ => { println!("[dbg] pid invalido"); return 1; } };
        return cmd_bcond_clear(pid, &args[3]);
    }
    if args[1] == "--break" || args[1] == "--bp" {
        if args.len() < 4 { println!("usage: dbg --break <pid> <simbolo|direccion>"); return 1; }
        let pid = match parse_pid(&args[2]) { Some(p) if p > 0 => p, _ => { println!("[dbg] pid invalido"); return 1; } };
        return cmd_break(pid, &args[3]);
    }
    if args[1] == "--bp-list" {
        if args.len() < 3 { println!("usage: dbg --bp-list <pid>"); return 1; }
        let pid = parse_pid(&args[2]).unwrap_or(0);
        return cmd_bp_list(pid);
    }
    if args[1] == "--bp-clear" {
        if args.len() < 3 { println!("usage: dbg --bp-clear <pid>"); return 1; }
        let pid = parse_pid(&args[2]).unwrap_or(0);
        return cmd_bp_clear(pid);
    }
    if args[1] == "--watch" {
        if args.len() < 5 { println!("usage: dbg --watch <pid> <simbolo|direccion> <longitud> [w|rw]"); return 1; }
        let pid = parse_pid(&args[2]).unwrap_or(0);
        let len = parse_u64(&args[4]).unwrap_or(8);
        let rw = if args.len() >= 6 && args[5] == "rw" { DR7_RW_RW } else { DR7_RW_WRITE };
        return cmd_watch(pid, &args[3], len, rw);
    }
    if args[1] == "--watch-list" {
        if args.len() < 3 { println!("usage: dbg --watch-list <pid>"); return 1; }
        return cmd_watch_list(parse_pid(&args[2]).unwrap_or(0));
    }
    if args[1] == "--watch-clear" {
        if args.len() < 3 { println!("usage: dbg --watch-clear <pid>"); return 1; }
        return cmd_watch_clear(parse_pid(&args[2]).unwrap_or(0));
    }

    // Inspección de un proceso por PID, `self` o NOMBRE
    if args[1] == "self" || args[1] == "propio" || args[1].parse::<u64>().is_err() {
        if let Some(pid) = parse_pid(&args[1]) {
            let what = if args.len() >= 3 { args[2].as_str() } else { "all" };
            let extra: Vec<String> = args.iter().skip(3).cloned().collect();
            return inspect_process(pid, what, &extra);
        }
    }
    if let Ok(pid) = args[1].parse::<u64>() {
        let what = if args.len() >= 3 { args[2].as_str() } else { "all" };
        let extra: Vec<String> = args.iter().skip(3).cloned().collect();
        return inspect_process(pid, what, &extra);
    }

    if args[1] == "-p" {
        if args.len() < 3 { println!("fatal: missing pid argument"); return 1; }
        let pid: i64 = args[2].parse().unwrap_or(0);
        if pid <= 0 { println!("fatal: invalid pid {}", args[2]); return 1; }
        println!("[dbg] Attaching to process PID={}...", pid);
        let ret = sys_ptrace(PTRACE_ATTACH, pid, 0, 0);
        if ret < 0 { println!("[dbg] Failed to attach: error {}", ret); return 1; }
        println!("[dbg] Attached to PID={}. Reading registers...", pid);
        let mut regs = UserRegs::default();
        if sys_ptrace(PTRACE_GETREGS, pid, 0, &mut regs as *mut _ as usize) == 0 {
            print_registers(&regs);
            let syms = leer_simbolos(pid as u64);
            if let Some(s) = simbolizar(&syms, regs.rip) {
                println!("[dbg] RIP resuelto: <{}>", s);
            }
        }
        let _ = sys_ptrace(PTRACE_DETACH, pid, 0, 0);
        println!("[dbg] Detached from PID={}", pid);
        return 0;
    }

    // Sesión completa bajo el depurador
    let target_bin = &args[1];
    println!("[dbg] Loading target executable '{}'...", target_bin);
    let child = fork();
    if child == 0 {
        let _ = sys_ptrace(PTRACE_TRACEME, 0, 0, 0);
        let mut path_c = Vec::from(target_bin.as_bytes());
        path_c.push(0);
        let argv: [*const u8; 2] = [path_c.as_ptr(), core::ptr::null()];
        portix_rt::syscall::sys_execve(path_c.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
        portix_rt::exit(127);
    } else if child > 0 {
        let mut status: i32 = 0;
        let _ = waitpid(child as i32, &mut status, 0);
        println!("[dbg] Process PID={} started under debugger.", child);
        let mut regs = UserRegs::default();
        let pid = child as u64;
        if sys_ptrace(PTRACE_GETREGS, child as i64, 0, &mut regs as *mut _ as usize) == 0 {
            print_registers(&regs);
            let syms = leer_simbolos(pid);
            println!("[dbg] Imagen del hijo: {} simbolos publicados por el kernel", syms.len());
            if let Some(s) = simbolizar(&syms, regs.rip) {
                println!("[dbg] Punto de entrada resuelto a <{}>", s);
            }
        }
        let bp_addr = regs.rip as usize;
        println!("[dbg] Setting software breakpoint (INT3) at RIP={:#x}...", bp_addr);
        let old_word = sys_ptrace(PTRACE_PEEKDATA, child as i64, bp_addr, 0);
        let _ = sys_ptrace(PTRACE_POKEDATA, child as i64, bp_addr, 0xCC);
        println!("[dbg] Single stepping process PID={}...", child);
        let _ = sys_ptrace(PTRACE_SINGLESTEP, child as i64, 0, 0);
        let _ = sys_ptrace(PTRACE_CONT, child as i64, 0, 0);
        let _ = old_word;
        println!("[dbg] Debug session completed successfully for PID={}.", child);
        0
    } else {
        println!("[dbg] fork() failed");
        1
    }
}
