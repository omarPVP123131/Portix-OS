// ui/escritorio.rs — La sesión de escritorio que lanza `init` y el cambio entre ella y la
// consola de texto (T-112, parte 2).
//
// `init` lanza `portix-wm --sesion` al arrancar. Cuando ese proceso (hijo de init) mapea el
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
static SESION: AtomicU64 = AtomicU64::new(0);
/// La sesión tiene la pantalla y el teclado.
static AL_FRENTE: AtomicBool = AtomicBool::new(false);
/// Pid de la sesión que se está parando para dar la pantalla a la consola (0: ninguna).
static PARANDO: AtomicU64 = AtomicU64::new(0);
/// Tick a partir del cual la consola se repinta aunque la sesión aún no conste como parada.
static PLAZO: AtomicU64 = AtomicU64::new(0);
/// Ticks (100 Hz) que se espera a que la sesión se pare antes de repintar igualmente.
const ESPERA_PARADA: u64 = 50;

/// Pid de la sesión de escritorio, o 0.
pub fn sesion() -> u64 { SESION.load(Ordering::Acquire) }

/// ¿Tiene la sesión la pantalla?
pub fn al_frente() -> bool { AL_FRENTE.load(Ordering::Acquire) }

fn linea(texto: &str, pid: u64, fin: &str) {
    let _l = serial::bloque();
    serial::write_str(texto);
    serial::write_usize(pid as usize);
    serial::write_str(fin);
}

/// `sys_mmap_device`: `pid` acaba de mapear el framebuffer. Si lo lanzó init, es la sesión.
pub fn al_mapear_pantalla(pid: u64) {
    let padre = crate::process::with_process(pid, |p| p.ppid).unwrap_or(0);
    if padre == crate::process::INIT_PID {
        if SESION.load(Ordering::Acquire) != pid {
            SESION.store(pid, Ordering::Release);
            AL_FRENTE.store(true, Ordering::Release);
            linea("[ESCRITORIO] sesion de escritorio pid=", pid, " al frente (Ctrl+Alt+F2: consola)\n");
        }
        return;
    }
    // Otro programa toma la pantalla con la sesión delante (por ejemplo, `run` desde la serie):
    // la sesión se para para que no pinten dos a la vez. Los hijos de la sesión (DOOM desde el
    // menú) pintan con ella.
    let s = sesion();
    if s == 0 || s == pid || padre == s { return; }
    if AL_FRENTE.swap(false, Ordering::AcqRel) {
        parar(s);
        // La pantalla es del otro programa: se suelta sin esperar y sin repintar la consola.
        PARANDO.store(0, Ordering::Release);
        crate::ui::terminal_r3::soltar_pantalla(s);
        linea("[ESCRITORIO] otro programa toma la pantalla; sesion pid=", s, " parada\n");
    }
}

/// `process_exit`: si era la sesión, ya no hay escritorio.
pub fn al_terminar(pid: u64) {
    if pid == 0 || SESION.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire).is_err() { return; }
    AL_FRENTE.store(false, Ordering::Release);
    let _ = PARANDO.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire);
    linea("[ESCRITORIO] la sesion de escritorio pid=", pid, " termino; la consola queda al frente\n");
}

fn parar(pid: u64) {
    crate::process::signals::raise_for_pid(pid, SIGSTOP);
    crate::syscall::release_keyboard(pid);
}

/// Ctrl+Alt+F2. Devuelve false si no había una sesión delante.
pub fn a_la_consola() -> bool {
    let pid = sesion();
    if pid == 0 || !AL_FRENTE.swap(false, Ordering::AcqRel) { return false; }
    parar(pid);
    PLAZO.store(crate::time::pit::ticks() + ESPERA_PARADA, Ordering::Release);
    PARANDO.store(pid, Ordering::Release);
    true
}

/// Bucle principal: cuando la sesión que se estaba parando ya no corre, la consola se repinta.
/// Hasta entonces portix-wm podría pintar encima de la consola.
pub fn vigilar() {
    let pid = PARANDO.load(Ordering::Acquire);
    if pid == 0 { return; }
    let parada = crate::process::with_process(pid, |p| p.state == crate::process::ProcessState::Stopped)
        .unwrap_or(true);
    if !parada && crate::time::pit::ticks() < PLAZO.load(Ordering::Acquire) { return; }
    if PARANDO.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        crate::ui::terminal_r3::soltar_pantalla(pid);
        linea("[ESCRITORIO] consola al frente; sesion pid=", pid,
              if parada { " parada (Ctrl+Alt+F1: escritorio)\n" } else { " sin parar a tiempo\n" });
    }
}

/// Por qué no se pudo volver al escritorio.
pub enum NoHay {
    /// No hay sesión de escritorio.
    Sesion,
    /// Otro programa tiene la pantalla.
    Pantalla,
}

/// Ctrl+Alt+F1 o `escritorio`: la sesión vuelve a tener la pantalla y el teclado.
pub fn al_escritorio() -> Result<(), NoHay> {
    let pid = sesion();
    if pid == 0 { return Err(NoHay::Sesion); }
    if al_frente() { return Ok(()); }
    // Si aún se estaba parando, la parada se anula: la pantalla nunca llegó a la consola.
    let parando = PARANDO.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire).is_ok();
    if !parando && crate::ui::terminal_r3::en_modo_grafico() { return Err(NoHay::Pantalla); }
    // Lo tecleado en la consola no es para el escritorio.
    crate::syscall::give_keyboard(pid);
    crate::ui::terminal_r3::ceder_pantalla(pid);
    AL_FRENTE.store(true, Ordering::Release);
    crate::process::signals::raise_for_pid(pid, SIGCONT);
    linea("[ESCRITORIO] escritorio al frente; sesion pid=", pid, " reanudada\n");
    Ok(())
}
