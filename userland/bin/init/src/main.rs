//! [T-166] `/bin/init`: el pid 1 de Portix.
//!
//! El núcleo lo deja listo al arrancar (`kernel/src/main.rs`) y le reasigna los
//! huérfanos: cuando muere un proceso, sus hijos pasan a tener `ppid` 1
//! (`process::collect_orphans`). Cada vez que uno de ellos termina, o llega ya
//! Zombie, el núcleo le manda SIGCHLD; init los recoge con `waitpid` para que
//! no queden Zombie. Lo que hace se ve en `/proc/1/status` (SIGCHLD en
//! `SigCgt`), en que los huérfanos desaparecen y en que, mientras espera, no
//! gasta CPU (TEST 4999 y 5018).
//!
//! [T-112 L2] Además abre el escritorio: lanza `/bin/portix-wm --session` y lo
//! vigila.
//!   * Si se cierra a propósito (sale con 0, por ejemplo con «Salir»), no lo
//!     vuelve a abrir: queda la consola de texto del núcleo con un aviso.
//!   * Si muere de otra forma, lo abre otra vez. Tras 3 fallos en un minuto deja
//!     de intentarlo y avisa por la consola.
//!   * La orden `desktop` de la consola le manda SIGUSR1: vuelve a intentarlo
//!     desde cero.
//!
//! [T-229] Antes de abrir el escritorio aplica la distribución de teclado guardada
//! (`/etc/portix/keyboard`, la que se elige en la barra de portix-wm). `init --keyboard`
//! hace solo ese paso y sale: 0 si la aplicó.
//!
//! Solo escribe en la consola en esos casos (una línea): el resto del tiempo
//! corre en segundo plano mientras la consola o un programa están en primer
//! plano, y una línea suya se colaría en medio de su salida.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicBool, Ordering};

use portix_rt::process::{install_handler, sigprocmask, waitpid, wexitstatus, wifexited, WNOHANG};
use portix_rt::syscall::{self as sc, sys_rt_sigsuspend, SIGCHLD, SIGUSR1, SIG_BLOCK, SIG_SETMASK};

/// Bit de una señal en las máscaras de la ABI nativa (la señal N en el bit N).
const fn bit(signal: i32) -> u64 { 1 << signal }
/// Tamaño de la máscara que espera `rt_sigsuspend`.
const SIGSET_SIZE: usize = 8;
/// `waitpid(-1, …)`: cualquier hijo.
const ANY_CHILD: i32 = -1;

/// El escritorio y sus argumentos.
const DESKTOP_BIN: &[u8] = b"/bin/portix-wm\0";
const ARG0: &[u8] = b"portix-wm\0";
const ARG_SESSION: &[u8] = b"--session\0";
/// Fallos seguidos que se reintentan dentro de `FAILURE_WINDOW_MS`; al llegar a este número, se para.
const MAX_FAILURES: usize = 3;
const FAILURE_WINDOW_MS: u64 = 60_000;

/// `escritorio` en la consola (SIGUSR1): volver a intentarlo desde cero.
static REINTENTAR: AtomicBool = AtomicBool::new(false);

/// El manejador de SIGCHLD solo existe para que la señal interrumpa
/// `rt_sigsuspend`: con la acción por defecto (ignorar) el núcleo la descartaría
/// sin despertar a init.
extern "C" fn on_child_exit(_signal: u64) {}

extern "C" fn on_retry(_signal: u64) { REINTENTAR.store(true, Ordering::Release); }

/// [T-229] La distribución guardada y el nodo del núcleo que la aplica.
const SAVED_LAYOUT: &str = "/etc/portix/keyboard";
const LAYOUT_NODE: &str = "/proc/sys/portix/keyboard";

/// Aplica la distribución guardada, si la hay. Un nombre que el núcleo no conoce da EINVAL y
/// deja la que había.
fn apply_saved_layout() -> bool {
    use portix_rt::fs::{File, O_RDONLY, O_WRONLY};
    let mut buf = [0u8; 16];
    match File::open(SAVED_LAYOUT, O_RDONLY).and_then(|f| f.read(&mut buf)) {
        Ok(n) if n > 0 => File::open(LAYOUT_NODE, O_WRONLY).and_then(|f| f.write(&buf[..n])).is_ok(),
        _ => false,
    }
}

/// ¿Es `--keyboard` el primer argumento?
fn layout_only(argc: i32, argv: *const *const u8) -> bool {
    if argc < 2 || argv.is_null() { return false; }
    let arg = unsafe { *argv.add(1) };
    if arg.is_null() { return false; }
    let expected = b"--keyboard\0";
    (0..expected.len()).all(|i| unsafe { *arg.add(i) } == expected[i])
}

fn now_ms() -> u64 {
    let mut ts = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
    let _ = portix_rt::clock_gettime(1, &mut ts);
    (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
}

fn notice(text: &str) {
    let _ = sc::sys_write(1, text.as_ptr(), text.len());
}

fn notice_status(before: &str, status: i32, after: &str) {
    let mut digits = [0u8; 12];
    let mut n = digits.len();
    let mut v = status as u32;
    loop {
        n -= 1;
        digits[n] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 || n == 0 { break; }
    }
    notice(before);
    notice(core::str::from_utf8(&digits[n..]).unwrap_or("?"));
    notice(after);
}

/// Lanza el escritorio; devuelve su pid (o un valor ≤ 0 si `fork` falla).
fn launch_desktop(envp: *const *const u8) -> i64 {
    let pid = sc::sys_fork();
    if pid == 0 {
        // Su propia sesión: Ctrl+C en la consola no le llega. Y sin la máscara de init.
        let _ = sc::sys_setsid();
        let _ = sigprocmask(SIG_SETMASK, Some(0), None);
        // [T-139, RFC-0004] La concesión va ANTES del execve y al propio pid:
        // sin carrera (el escritorio nace ya concedido) y root no se la salta.
        grant_desktop_self();
        let argv: [*const u8; 3] = [ARG0.as_ptr(), ARG_SESSION.as_ptr(), core::ptr::null()];
        sc::sys_execve(DESKTOP_BIN.as_ptr(), argv.as_ptr() as *const u8, envp as *const u8);
        sc::sys_exit(127);
    }
    pid
}

/// [T-139, RFC-0004] init es el supervisor del escritorio: le concede el
/// framebuffer (MMIO) y el dispositivo de entrada. Lo hace el hijo de init sobre
/// sí mismo (autoconcesión explícita de root) justo antes del execve: la
/// concesión es del proceso y sobrevive al execve, y así no hay carrera entre el
/// padre que concede y el hijo que ya mapea. Con la opción (c) ni root usa el
/// hardware sin concesión: sin esto el escritorio perdería la pantalla.
fn grant_desktop_self() {
    #[repr(C)]
    struct FbInfo { phys: u64, width: u32, height: u32, bpp: u32, pitch: u32 }
    let mut info = FbInfo { phys: 0, width: 0, height: 0, bpp: 0, pitch: 0 };
    let yo = sc::sys_getpid() as u64;
    // SYS_FB_INFO (353); sin framebuffer no hay nada que conceder.
    // SAFETY: `info` es un struct plano repr(C) del tamaño que la llamada copia.
    let rc = unsafe { portix_rt::syscall!(353u64, &mut info as *mut FbInfo as u64) as i64 };
    if rc == 0 && info.width > 0 && info.phys != 0 {
        let fb_len = ((info.pitch as u64) * (info.height as u64) + 0xFFF) & !0xFFF;
        let len = if fb_len < 0x40_0000 { 0x40_0000 } else { fb_len };
        // SYS_GRANT_DEVICE (358), DEV_KIND_MMIO (1). SAFETY: argumentos validados
        // por la llamada; una concesión que no aplica vuelve sin tocar nada.
        let _ = unsafe { portix_rt::syscall!(358u64, yo, 1u64, info.phys, len) as i64 };
    }
    // DEV_KIND_INPUT (3): el teclado y el ratón globales (GET_MOUSE/POLL_KEY).
    // SAFETY: como arriba.
    let _ = unsafe { portix_rt::syscall!(358u64, yo, 3u64, 0u64, 0u64) as i64 };
}

/// Lo que init sabe del escritorio.
struct Watchdog {
    pid: i64,
    /// Momentos (ms) de los últimos fallos.
    failures: [u64; MAX_FAILURES],
    n_failures: usize,
}

impl Watchdog {
    /// El escritorio terminó con `estado` (de `waitpid`). ¿Se vuelve a abrir?
    fn child_exited(&mut self, status: i32) -> bool {
        self.pid = -1;
        if wifexited(status) && wexitstatus(status) == 0 {
            notice("init: el escritorio se cerro. Escribe 'desktop' para abrirlo otra vez.\n");
            return false;
        }
        let t = now_ms();
        if self.n_failures == MAX_FAILURES {
            self.failures.copy_within(1.., 0);
            self.n_failures -= 1;
        }
        self.failures[self.n_failures] = t;
        self.n_failures += 1;
        let recent = self.failures[..self.n_failures].iter().filter(|&&f| t.wrapping_sub(f) < FAILURE_WINDOW_MS).count();
        if recent >= MAX_FAILURES {
            notice_status("init: el escritorio fallo 3 veces en un minuto (estado ", status,
                         "). Escribe 'desktop' para intentarlo otra vez.\n");
            return false;
        }
        notice_status("init: el escritorio termino de forma inesperada (estado ", status, "); se abre otra vez.\n");
        true
    }
}

/// Recoge a todos los hijos que ya terminaron (no espera a los que siguen
/// vivos) y avisa si uno era el escritorio.
fn reap_finished_children(v: &mut Watchdog, envp: *const *const u8) {
    let mut status = 0i32;
    loop {
        let pid = waitpid(ANY_CHILD, &mut status, WNOHANG);
        if pid <= 0 { break; }
        if pid == v.pid && v.child_exited(status) {
            v.pid = launch_desktop(envp);
        }
    }
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, envp: *const *const u8) -> i32 {
    let layout_applied = apply_saved_layout();
    if layout_only(argc, argv) { return if layout_applied { 0 } else { 1 }; }
    if install_handler(SIGCHLD, on_child_exit).is_err() || install_handler(SIGUSR1, on_retry).is_err() {
        return 1;
    }
    // SIGCHLD y SIGUSR1 quedan bloqueadas fuera de `rt_sigsuspend`: si llegan
    // entre la recogida y la espera, quedan pendientes y la espera vuelve en el
    // acto en vez de dormir con un Zombie sin recoger.
    let signals = bit(SIGCHLD) | bit(SIGUSR1);
    let mut wait_mask = 0u64;
    if sigprocmask(SIG_BLOCK, Some(signals), Some(&mut wait_mask)).is_err() {
        return 1;
    }
    wait_mask &= !signals;
    let mut v = Watchdog { pid: launch_desktop(envp), failures: [0; MAX_FAILURES], n_failures: 0 };
    loop {
        reap_finished_children(&mut v, envp);
        if REINTENTAR.swap(false, Ordering::AcqRel) {
            v.n_failures = 0;
            if v.pid <= 0 { v.pid = launch_desktop(envp); }
        }
        sys_rt_sigsuspend(&wait_mask as *const u64 as usize, SIGSET_SIZE);
    }
}
