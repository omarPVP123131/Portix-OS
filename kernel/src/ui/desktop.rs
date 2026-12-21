// ui/escritorio.rs — La sesión de escritorio que lanza `init` y el cambio entre ella y la
// consola de texto (T-112, parte 2).
//
// `init` lanza `portix-wm --session` al arrancar. Cuando ese proceso (hijo de init) mapea el
// framebuffer, queda registrado aquí como «la sesión»:
//
//   * Ctrl+Alt+F2 (o un programa que toma la pantalla desde la consola): la sesión se para con
//     SIGSTOP, suelta el teclado y, en cuanto está parada, la consola se repinta entera.
//   * Ctrl+Alt+F1 (u `escritorio` en la consola): la sesión recupera el teclado y la pantalla y
//     sigue con SIGCONT; portix-wm lo ve y se repinta.
//   * Si la sesión termina, la pantalla vuelve sola a la consola (`soltar_pantalla`) y lo que
//     haga después lo decide init (reintentar o dejar la consola con un aviso).
//
// Solo hay una sesión: no se cambia en caliente entre dos escritorios.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::drivers::serial;
use crate::process::signals::{SIGCONT, SIGSTOP};

/// Pid de la sesión de escritorio (0: no hay).
static SESSION: AtomicU64 = AtomicU64::new(0);
/// La sesión tiene la pantalla y el teclado.
static IN_FRONT: AtomicBool = AtomicBool::new(false);
/// Pid de la sesión que se está parando para dar la pantalla a la consola (0: ninguna).
static STOPPING: AtomicU64 = AtomicU64::new(0);
/// Tick a partir del cual la consola se repinta aunque la sesión aún no conste como parada.
static DEADLINE: AtomicU64 = AtomicU64::new(0);
/// Ticks (100 Hz) que se espera a que la sesión se pare antes de repintar igualmente.
const STOP_WAIT: u64 = 50;

/// Pid de la sesión de escritorio, o 0.
pub fn session() -> u64 { SESSION.load(Ordering::Acquire) }

/// ¿Tiene la sesión la pantalla?
pub fn in_front() -> bool { IN_FRONT.load(Ordering::Acquire) }

fn line(text: &str, pid: u64, end: &str) {
    let _l = serial::block();
    serial::write_str(text);
    serial::write_usize(pid as usize);
    serial::write_str(end);
}

/// `sys_mmap_device`: `pid` acaba de mapear el framebuffer. Si lo lanzó init, es la sesión.
pub fn on_screen_mapped(pid: u64) {
    let parent = crate::process::with_process(pid, |p| p.ppid).unwrap_or(0);
    if parent == crate::process::INIT_PID {
        if SESSION.load(Ordering::Acquire) != pid {
            SESSION.store(pid, Ordering::Release);
            IN_FRONT.store(true, Ordering::Release);
            line("[ESCRITORIO] sesion de escritorio pid=", pid, " al frente (Ctrl+Alt+F2: consola)\n");
        }
        return;
    }
    // Otro programa toma la pantalla con la sesión delante (por ejemplo, `run` desde la serie):
    // la sesión se para para que no pinten dos a la vez. Los hijos de la sesión (DOOM desde el
    // menú) pintan con ella.
    let s = session();
    if s == 0 || s == pid || parent == s { return; }
    if IN_FRONT.swap(false, Ordering::AcqRel) {
        stop(s);
        // La pantalla es del otro programa: se suelta sin esperar y sin repintar la consola.
        STOPPING.store(0, Ordering::Release);
        crate::ui::terminal_r3::release_screen(s);
        line("[ESCRITORIO] otro programa toma la pantalla; sesion pid=", s, " parada\n");
    }
}

/// `process_exit`: si era la sesión, ya no hay escritorio.
pub fn on_exit(pid: u64) {
    if pid == 0 || SESSION.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire).is_err() { return; }
    IN_FRONT.store(false, Ordering::Release);
    let _ = STOPPING.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire);
    line("[ESCRITORIO] la sesion de escritorio pid=", pid, " termino; la consola queda al frente\n");
}

fn stop(pid: u64) {
    crate::process::signals::raise_for_pid(pid, SIGSTOP);
    crate::syscall::release_keyboard(pid);
}

/// Ctrl+Alt+F2. Devuelve false si no había una sesión delante.
pub fn to_console() -> bool {
    let pid = session();
    if pid == 0 || !IN_FRONT.swap(false, Ordering::AcqRel) { return false; }
    stop(pid);
    DEADLINE.store(crate::time::pit::ticks() + STOP_WAIT, Ordering::Release);
    STOPPING.store(pid, Ordering::Release);
    true
}

/// Bucle principal: cuando la sesión que se estaba parando ya no corre, la consola se repinta.
/// Hasta entonces portix-wm podría pintar encima de la consola.
pub fn watch() {
    let pid = STOPPING.load(Ordering::Acquire);
    if pid == 0 { return; }
    let stopped = crate::process::with_process(pid, |p| p.state == crate::process::ProcessState::Stopped)
        .unwrap_or(true);
    if !stopped && crate::time::pit::ticks() < DEADLINE.load(Ordering::Acquire) { return; }
    if STOPPING.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        crate::ui::terminal_r3::release_screen(pid);
        line("[ESCRITORIO] consola al frente; sesion pid=", pid,
              if stopped { " parada (Ctrl+Alt+F1: escritorio)\n" } else { " sin parar a tiempo\n" });
    }
}

/// Por qué no se pudo volver al escritorio.
pub enum Missing {
    /// No hay sesión de escritorio.
    Session,
    /// Otro programa tiene la pantalla.
    Screen,
}

/// Ctrl+Alt+F1 o `escritorio`: la sesión vuelve a tener la pantalla y el teclado.
pub fn to_desktop() -> Result<(), Missing> {
    let pid = session();
    if pid == 0 { return Err(Missing::Session); }
    if in_front() { return Ok(()); }
    // Si aún se estaba parando, la parada se anula: la pantalla nunca llegó a la consola.
    let stopping = STOPPING.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire).is_ok();
    if !stopping && crate::ui::terminal_r3::in_graphics_mode() { return Err(Missing::Screen); }
    // Lo tecleado en la consola no es para el escritorio.
    crate::syscall::give_keyboard(pid);
    crate::ui::terminal_r3::hand_over_screen(pid);
    IN_FRONT.store(true, Ordering::Release);
    crate::process::signals::raise_for_pid(pid, SIGCONT);
    line("[ESCRITORIO] escritorio al frente; sesion pid=", pid, " reanudada\n");
    Ok(())
}
