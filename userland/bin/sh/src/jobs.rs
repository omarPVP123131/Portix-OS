//! Control de trabajos POSIX: grupos de procesos, terminal, `jobs`/`fg`/`bg`/`wait`.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  [CONTROL DE TRABAJOS] POSIX: cada trabajo es un grupo de procesos propio;
//  el de primer plano posee la terminal (TIOCSPGRP) y recibe ^C/^Z; `&`
//  lanza en segundo plano; `jobs`/`fg`/`bg`/`wait`/`kill %n` lo gestionan
//  con `waitpid(WUNTRACED)` y SIGCONT reales.
// ─────────────────────────────────────────────────────────────────────────────
const WNOHANG: i32 = 1;
const WUNTRACED: i32 = 2;
const SIGINT: i32 = 2; const SIGKILL: i32 = 9; const SIGTERM: i32 = 15;
pub(super) const SIGCONT: i32 = 18; pub(super) const SIGSTOP: i32 = 19; pub(super) const SIGTSTP: i32 = 20;
const TIOCSPGRP: u64 = 0x5410;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum EstadoTrabajo { Ejecutando, Detenido, Hecho(i32) }

pub(super) struct Trabajo { pub(super) id: usize, pub(super) pid: i32, cmd: String, pub(super) estado: EstadoTrabajo }

static mut TRABAJOS: Vec<Trabajo> = Vec::new();
/// Verdadero dentro de un subshell de segundo plano: no se crean grupos nuevos ni se toca la terminal.
static EN_SEGUNDO_PLANO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub(super) static SHELL_PGID: AtomicI32 = AtomicI32::new(0);

pub(super) fn trabajos() -> &'static mut Vec<Trabajo> { unsafe { &mut *core::ptr::addr_of_mut!(TRABAJOS) } }
pub(super) fn en_segundo_plano() -> bool { EN_SEGUNDO_PLANO.load(Ordering::Relaxed) }

/// Señales de control de terminal: el shell interactivo las ignora; los hijos las restauran antes de `execve`.
const SENALES_TTY: [i32; 5] = [SIGINT, 3 /*SIGQUIT*/, SIGTSTP, 21 /*SIGTTIN*/, 22 /*SIGTTOU*/];
pub(super) fn disposicion_tty(ignorar: bool) {
    let act = portix_rt::syscall::SigAction { sa_handler: if ignorar { portix_rt::syscall::SIG_IGN } else { portix_rt::syscall::SIG_DFL }, sa_flags: 0, sa_mask: 0 };
    for s in SENALES_TTY { let _ = portix_rt::syscall::sys_sigaction(s, &act, core::ptr::null_mut()); }
}

/// Control de trabajos activo: sólo si al arrancar el shell era dueño de la
/// terminal (como `set -m` en un shell interactivo). Un `sh -c` lanzado por
/// otro programa (tubería, servidor de ventanas…) no crea grupos de procesos
/// ni toca la terminal; si lo hiciera recibiría SIGTTOU del núcleo.
pub(super) static CONTROL_TRABAJOS: AtomicBool = AtomicBool::new(false);
pub(super) fn control_trabajos() -> bool { CONTROL_TRABAJOS.load(Ordering::Relaxed) }

pub(super) fn tcsetpgrp(pgid: i32) {
    if !control_trabajos() || en_segundo_plano() || pgid <= 0 { return; }
    let pg: u32 = pgid as u32;
    let _ = portix_rt::syscall::sys_ioctl(0, TIOCSPGRP, &pg as *const u32 as usize);
}

fn wifstopped(st: i32) -> bool { st & 0xff == 0x7f }
fn wstopsig(st: i32) -> i32 { (st >> 8) & 0xff }

pub(super) fn nombre_senal(sig: i32) -> &'static str {
    match sig { 2 => "SIGINT", 9 => "SIGKILL", 15 => "SIGTERM", 18 => "SIGCONT", 19 => "SIGSTOP", 20 => "SIGTSTP", 21 => "SIGTTIN", 22 => "SIGTTOU", _ => "SIG?" }
}

pub(super) fn parse_senal(s: &str) -> Option<i32> {
    let t = s.trim_start_matches('-').trim_start_matches("SIG");
    match t {
        "INT" => Some(SIGINT), "KILL" => Some(SIGKILL), "TERM" => Some(SIGTERM),
        "CONT" => Some(SIGCONT), "STOP" => Some(SIGSTOP), "TSTP" => Some(SIGTSTP),
        "HUP" => Some(1), "QUIT" => Some(3), "USR1" => Some(10), "USR2" => Some(12),
        _ => t.parse::<i32>().ok(),
    }
}

fn registrar_trabajo(pid: i32, cmd: &str, estado: EstadoTrabajo) -> usize {
    let id = trabajos().iter().map(|t| t.id).max().unwrap_or(0) + 1;
    trabajos().push(Trabajo { id, pid, cmd: String::from(cmd), estado });
    id
}

/// Actualiza el estado de los trabajos sin bloquear (`WNOHANG | WUNTRACED`).
pub(super) fn refrescar_trabajos() {
    for t in trabajos().iter_mut() {
        if let EstadoTrabajo::Hecho(_) = t.estado { continue; }
        let mut st = 0;
        let r = waitpid(t.pid, &mut st, WNOHANG | WUNTRACED);
        if r == t.pid as i64 {
            if wifstopped(st) {
                if t.estado != EstadoTrabajo::Detenido {
                    println!("[{}]+  Detenido ({})       {}", t.id, nombre_senal(wstopsig(st)), t.cmd);
                }
                t.estado = EstadoTrabajo::Detenido;
            } else {
                t.estado = EstadoTrabajo::Hecho(codigo_de_estado(st));
            }
        } else if r < 0 {
            t.estado = EstadoTrabajo::Hecho(0);
        }
    }
}

pub(super) fn buscar_trabajo(arg: Option<&String>) -> Option<usize> {
    let lista = trabajos();
    if lista.is_empty() { return None; }
    match arg {
        None => Some(lista.len() - 1),
        Some(a) => {
            let n = a.trim_start_matches('%').parse::<usize>().ok()?;
            lista.iter().position(|t| t.id == n)
        }
    }
}

fn texto_estado(e: EstadoTrabajo) -> String {
    match e { EstadoTrabajo::Ejecutando => String::from("Ejecutando"), EstadoTrabajo::Detenido => String::from("Detenido"), EstadoTrabajo::Hecho(c) => alloc::format!("Hecho({})", c) }
}

pub(super) fn builtin_jobs() -> i32 {
    refrescar_trabajos();
    if trabajos().is_empty() { println!("[+] No hay trabajos en segundo plano activos."); return 0; }
    for t in trabajos().iter() {
        println!("[{}]  {:<11} {:<6} {}", t.id, texto_estado(t.estado), t.pid, t.cmd);
    }
    trabajos().retain(|t| !matches!(t.estado, EstadoTrabajo::Hecho(_)));
    0
}

/// Espera a un trabajo en primer plano; si lo detienen (^Z / SIGSTOP) lo registra.
pub(super) fn esperar_primer_plano(pid: i32, cmd: &str) -> i32 {
    let mut st = 0;
    let r = waitpid(pid, &mut st, WUNTRACED);
    tcsetpgrp(SHELL_PGID.load(Ordering::Relaxed));
    if r == pid as i64 && wifstopped(st) {
        let id = registrar_trabajo(pid, cmd, EstadoTrabajo::Detenido);
        println!("\n[{}]+  Detenido ({})       {}", id, nombre_senal(wstopsig(st)), cmd);
        return 128 + wstopsig(st);
    }
    codigo_de_estado(st)
}

pub(super) fn builtin_fg(arg: Option<&String>) -> i32 {
    refrescar_trabajos();
    let Some(i) = buscar_trabajo(arg) else { println!("fg: no hay tal trabajo"); return 1; };
    let (pid, cmd) = (trabajos()[i].pid, trabajos()[i].cmd.clone());
    if let EstadoTrabajo::Hecho(c) = trabajos()[i].estado { println!("fg: el trabajo [{}] ya termino ({})", trabajos()[i].id, c); trabajos().remove(i); return 1; }
    println!("{}", cmd);
    trabajos().remove(i);
    tcsetpgrp(pid);
    portix_rt::syscall::sys_kill(-pid, SIGCONT);
    esperar_primer_plano(pid, &cmd)
}

pub(super) fn builtin_bg(arg: Option<&String>) -> i32 {
    refrescar_trabajos();
    let Some(i) = buscar_trabajo(arg) else { println!("bg: no hay tal trabajo"); return 1; };
    let t = &mut trabajos()[i];
    if t.estado != EstadoTrabajo::Detenido { println!("bg: el trabajo [{}] no esta detenido", t.id); return 1; }
    portix_rt::syscall::sys_kill(-t.pid, SIGCONT);
    t.estado = EstadoTrabajo::Ejecutando;
    println!("[{}]+ {} &", t.id, t.cmd);
    0
}

pub(super) fn builtin_wait() -> i32 {
    let mut ultimo = 0;
    loop {
        refrescar_trabajos();
        let Some(i) = trabajos().iter().position(|t| t.estado == EstadoTrabajo::Ejecutando) else { break };
        let pid = trabajos()[i].pid;
        let mut st = 0;
        let r = waitpid(pid, &mut st, WUNTRACED);
        if r == pid as i64 && wifstopped(st) { trabajos()[i].estado = EstadoTrabajo::Detenido; continue; }
        ultimo = codigo_de_estado(st);
        trabajos()[i].estado = EstadoTrabajo::Hecho(ultimo);
    }
    for t in trabajos().iter() { if let EstadoTrabajo::Hecho(c) = t.estado { println!("[{}]+  Hecho({})            {}", t.id, c, t.cmd); } }
    trabajos().retain(|t| !matches!(t.estado, EstadoTrabajo::Hecho(_)));
    ultimo
}

/// `cmd &`: subshell en su propio grupo de procesos; la terminal sigue siendo nuestra.
pub(super) fn lanzar_segundo_plano(cmd: &str) -> i32 {
    let pid = fork();
    if pid < 0 { println!("portix-sh: no se pudo crear el trabajo"); return 1; }
    if pid == 0 {
        let me = portix_rt::syscall::sys_getpid() as u64;
        if control_trabajos() { let _ = portix_rt::syscall::sys_setpgid(0, me); }
        EN_SEGUNDO_PLANO.store(true, Ordering::Relaxed);
        disposicion_tty(false);
        let code = execute_command_line(cmd);
        exit(code);
    }
    if control_trabajos() { let _ = portix_rt::syscall::sys_setpgid(pid as u64, pid as u64); }
    let id = registrar_trabajo(pid as i32, cmd, EstadoTrabajo::Ejecutando);
    println!("[{}] {}", id, pid);
    0
}
