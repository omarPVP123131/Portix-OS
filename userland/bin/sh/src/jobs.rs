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
pub(super) enum JobState { Running, Stopped, Done(i32) }

pub(super) struct Job { pub(super) id: usize, pub(super) pid: i32, cmd: String, pub(super) state: JobState }

static mut JOBS: Vec<Job> = Vec::new();
/// Verdadero dentro de un subshell de segundo plano: no se crean grupos nuevos ni se toca la terminal.
static IN_BACKGROUND: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub(super) static SHELL_PGID: AtomicI32 = AtomicI32::new(0);

pub(super) fn jobs() -> &'static mut Vec<Job> { unsafe { &mut *core::ptr::addr_of_mut!(JOBS) } }
pub(super) fn in_background() -> bool { IN_BACKGROUND.load(Ordering::Relaxed) }

/// Señales de control de terminal: el shell interactivo las ignora; los hijos las restauran antes de `execve`.
const TTY_SIGNALS: [i32; 5] = [SIGINT, 3 /*SIGQUIT*/, SIGTSTP, 21 /*SIGTTIN*/, 22 /*SIGTTOU*/];
pub(super) fn tty_disposition(ignore: bool) {
    let act = portix_rt::syscall::SigAction { sa_handler: if ignore { portix_rt::syscall::SIG_IGN } else { portix_rt::syscall::SIG_DFL }, sa_flags: 0, sa_mask: 0 };
    for s in TTY_SIGNALS { let _ = portix_rt::syscall::sys_sigaction(s, &act, core::ptr::null_mut()); }
}

/// Control de trabajos activo: sólo si al arrancar el shell era dueño de la
/// terminal (como `set -m` en un shell interactivo). Un `sh -c` lanzado por
/// otro programa (tubería, servidor de ventanas…) no crea grupos de procesos
/// ni toca la terminal; si lo hiciera recibiría SIGTTOU del núcleo.
pub(super) static JOB_CONTROL: AtomicBool = AtomicBool::new(false);
pub(super) fn job_control() -> bool { JOB_CONTROL.load(Ordering::Relaxed) }

pub(super) fn tcsetpgrp(pgid: i32) {
    if !job_control() || in_background() || pgid <= 0 { return; }
    let pg: u32 = pgid as u32;
    let _ = portix_rt::syscall::sys_ioctl(0, TIOCSPGRP, &pg as *const u32 as usize);
}

fn wifstopped(st: i32) -> bool { st & 0xff == 0x7f }
fn wstopsig(st: i32) -> i32 { (st >> 8) & 0xff }

pub(super) fn signal_name(sig: i32) -> &'static str {
    match sig { 2 => "SIGINT", 9 => "SIGKILL", 15 => "SIGTERM", 18 => "SIGCONT", 19 => "SIGSTOP", 20 => "SIGTSTP", 21 => "SIGTTIN", 22 => "SIGTTOU", _ => "SIG?" }
}

pub(super) fn parse_signal(s: &str) -> Option<i32> {
    let t = s.trim_start_matches('-').trim_start_matches("SIG");
    match t {
        "INT" => Some(SIGINT), "KILL" => Some(SIGKILL), "TERM" => Some(SIGTERM),
        "CONT" => Some(SIGCONT), "STOP" => Some(SIGSTOP), "TSTP" => Some(SIGTSTP),
        "HUP" => Some(1), "QUIT" => Some(3), "USR1" => Some(10), "USR2" => Some(12),
        _ => t.parse::<i32>().ok(),
    }
}

fn register_job(pid: i32, cmd: &str, state: JobState) -> usize {
    let id = jobs().iter().map(|t| t.id).max().unwrap_or(0) + 1;
    jobs().push(Job { id, pid, cmd: String::from(cmd), state });
    id
}

/// Actualiza el estado de los trabajos sin bloquear (`WNOHANG | WUNTRACED`).
pub(super) fn refresh_jobs() {
    for t in jobs().iter_mut() {
        if let JobState::Done(_) = t.state { continue; }
        let mut st = 0;
        let r = waitpid(t.pid, &mut st, WNOHANG | WUNTRACED);
        if r == t.pid as i64 {
            if wifstopped(st) {
                if t.state != JobState::Stopped {
                    println!("[{}]+  Detenido ({})       {}", t.id, signal_name(wstopsig(st)), t.cmd);
                }
                t.state = JobState::Stopped;
            } else {
                t.state = JobState::Done(exit_code_of(st));
            }
        } else if r < 0 {
            t.state = JobState::Done(0);
        }
    }
}

pub(super) fn find_job(arg: Option<&String>) -> Option<usize> {
    let list = jobs();
    if list.is_empty() { return None; }
    match arg {
        None => Some(list.len() - 1),
        Some(a) => {
            let n = a.trim_start_matches('%').parse::<usize>().ok()?;
            list.iter().position(|t| t.id == n)
        }
    }
}

fn status_text(e: JobState) -> String {
    match e { JobState::Running => String::from("Ejecutando"), JobState::Stopped => String::from("Detenido"), JobState::Done(c) => alloc::format!("Hecho({})", c) }
}

pub(super) fn builtin_jobs() -> i32 {
    refresh_jobs();
    if jobs().is_empty() { println!("[+] No hay trabajos en segundo plano activos."); return 0; }
    for t in jobs().iter() {
        println!("[{}]  {:<11} {:<6} {}", t.id, status_text(t.state), t.pid, t.cmd);
    }
    jobs().retain(|t| !matches!(t.state, JobState::Done(_)));
    0
}

/// Espera a un trabajo en primer plano; si lo detienen (^Z / SIGSTOP) lo registra.
pub(super) fn wait_foreground(pid: i32, cmd: &str) -> i32 {
    let mut st = 0;
    let r = waitpid(pid, &mut st, WUNTRACED);
    tcsetpgrp(SHELL_PGID.load(Ordering::Relaxed));
    if r == pid as i64 && wifstopped(st) {
        let id = register_job(pid, cmd, JobState::Stopped);
        println!("\n[{}]+  Detenido ({})       {}", id, signal_name(wstopsig(st)), cmd);
        return 128 + wstopsig(st);
    }
    exit_code_of(st)
}

pub(super) fn builtin_fg(arg: Option<&String>) -> i32 {
    refresh_jobs();
    let Some(i) = find_job(arg) else { println!("fg: no hay tal trabajo"); return 1; };
    let (pid, cmd) = (jobs()[i].pid, jobs()[i].cmd.clone());
    if let JobState::Done(c) = jobs()[i].state { println!("fg: el trabajo [{}] ya termino ({})", jobs()[i].id, c); jobs().remove(i); return 1; }
    println!("{}", cmd);
    jobs().remove(i);
    tcsetpgrp(pid);
    portix_rt::syscall::sys_kill(-pid, SIGCONT);
    wait_foreground(pid, &cmd)
}

pub(super) fn builtin_bg(arg: Option<&String>) -> i32 {
    refresh_jobs();
    let Some(i) = find_job(arg) else { println!("bg: no hay tal trabajo"); return 1; };
    let t = &mut jobs()[i];
    if t.state != JobState::Stopped { println!("bg: el trabajo [{}] no esta detenido", t.id); return 1; }
    portix_rt::syscall::sys_kill(-t.pid, SIGCONT);
    t.state = JobState::Running;
    println!("[{}]+ {} &", t.id, t.cmd);
    0
}

pub(super) fn builtin_wait() -> i32 {
    let mut last = 0;
    loop {
        refresh_jobs();
        let Some(i) = jobs().iter().position(|t| t.state == JobState::Running) else { break };
        let pid = jobs()[i].pid;
        let mut st = 0;
        let r = waitpid(pid, &mut st, WUNTRACED);
        if r == pid as i64 && wifstopped(st) { jobs()[i].state = JobState::Stopped; continue; }
        last = exit_code_of(st);
        jobs()[i].state = JobState::Done(last);
    }
    for t in jobs().iter() { if let JobState::Done(c) = t.state { println!("[{}]+  Hecho({})            {}", t.id, c, t.cmd); } }
    jobs().retain(|t| !matches!(t.state, JobState::Done(_)));
    last
}

/// `cmd &`: subshell en su propio grupo de procesos; la terminal sigue siendo nuestra.
pub(super) fn spawn_background(cmd: &str) -> i32 {
    let pid = fork();
    if pid < 0 { println!("portix-sh: no se pudo crear el trabajo"); return 1; }
    if pid == 0 {
        let me = portix_rt::syscall::sys_getpid() as u64;
        if job_control() { let _ = portix_rt::syscall::sys_setpgid(0, me); }
        IN_BACKGROUND.store(true, Ordering::Relaxed);
        tty_disposition(false);
        let code = execute_command_line(cmd);
        exit(code);
    }
    if job_control() { let _ = portix_rt::syscall::sys_setpgid(pid as u64, pid as u64); }
    let id = register_job(pid as i32, cmd, JobState::Running);
    println!("[{}] {}", id, pid);
    0
}
