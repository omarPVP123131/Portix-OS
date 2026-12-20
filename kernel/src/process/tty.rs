//! Anillo de entrada de la terminal serie y señales de teclado.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  [CICLO v6.x] Parada y reanudación de procesos trazados (depuración real)
//
//  Modelo POSIX: un proceso bajo `ptrace` que encuentra un punto de parada
//  (breakpoint, watchpoint, paso a paso o `execve`) queda en estado `Stopped`
//  conservando su contexto en el kernel stack. El trazador lo percibe con
//  `waitpid`, que devuelve `WIFSTOPPED` = (señal << 8) | 0x7f, y decide
//  después si reanuda (`PTRACE_CONT`), da un paso (`PTRACE_SINGLESTEP`) o se
//  desengancha (`PTRACE_DETACH`).
// ─────────────────────────────────────────────────────────────────────────────


// ─────────────────────────────────────────────────────────────────────────────
//  [CONTROL DE TRABAJOS] Terminal de control (consola): grupo de primer plano
//  y disciplina de línea mínima (^C → SIGINT, ^Z → SIGTSTP al grupo).
// ─────────────────────────────────────────────────────────────────────────────
static FG_PGID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub fn fg_pgid() -> u64 { FG_PGID.load(core::sync::atomic::Ordering::Relaxed) }
pub fn set_fg_pgid(pg: u64) { FG_PGID.store(pg, core::sync::atomic::Ordering::Relaxed); }

const TTY_RX_SIZE: usize = 512;
static mut TTY_RX: [u8; TTY_RX_SIZE] = [0; TTY_RX_SIZE];
static TTY_HEAD: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
static TTY_TAIL: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// Señal de terminal pendiente de entregar (si la tabla estaba ocupada al llegar la tecla).
static TTY_SIG_PENDING: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

// [2.2.0] Cerrojo del anillo de la terminal entre CPUs. El anillo tiene dos
// productores (el temporizador del BSP y `tty_read_byte`, que vacía la UART
// desde la CPU del lector) y puede tener varios consumidores, y su `cli` sólo
// protegía la CPU local. Con el lector en un AP los dos productores escribían
// el mismo `TTY_RX[h]` y el mismo `TTY_HEAD`: se perdían bytes y otros se
// releían de vueltas anteriores (`portix-bench teclas`: 7 de 9 ráfagas mal en
// TCG). El temporizador sólo lo INTENTA (si está tomado, otro ya vacía la
// UART); `tty_read_byte` espera, con IF=0, lo que dura un drenado.
static TTY_LOCK: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

fn tty_take(wait: bool) -> bool {
    use core::sync::atomic::Ordering;
    loop {
        if TTY_LOCK.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_ok() {
            return true;
        }
        if !wait { return false; }
        core::hint::spin_loop();
    }
}

fn tty_release() {
    TTY_LOCK.store(false, core::sync::atomic::Ordering::Release);
}

/// Vacía la UART hacia el anillo. Sólo con `TTY_LOCK` tomado.
fn tty_drain_uart() -> bool {
    use core::sync::atomic::Ordering;
    let mut has_new = false;
    while crate::drivers::serial::rx_ready() {
        // Comprobar el cupo ANTES de extraer: si el anillo está lleno, el byte
        // debe permanecer en la UART. Leerlo y abandonar después perdía datos;
        // en una ráfaga larga podía desaparecer justo el CR/LF final.
        let h = TTY_HEAD.load(Ordering::Relaxed);
        let next = (h + 1) % TTY_RX_SIZE;
        if next == TTY_TAIL.load(Ordering::Relaxed) { break; }
        let Some(b) = crate::drivers::serial::read_byte() else { break };
        if b == 0x1D { smp_dump(); continue; } // [E3d] ^] = volcado de diagnóstico SMP por serie
        if tty_handle_byte(b) { continue; }
        unsafe { TTY_RX[h] = b; }
        TTY_HEAD.store(next, Ordering::Release);
        has_new = true;
    }
    has_new
}

/// Saca el siguiente byte del anillo. Sólo con `TTY_LOCK` tomado.
fn tty_pop() -> Option<u8> {
    use core::sync::atomic::Ordering;
    let t = TTY_TAIL.load(Ordering::Relaxed);
    if t == TTY_HEAD.load(Ordering::Acquire) { return None; }
    let b = unsafe { TTY_RX[t] };
    TTY_TAIL.store((t + 1) % TTY_RX_SIZE, Ordering::Release);
    Some(b)
}
/// Contadores: [^C entregados, ^Z entregados].
static TTY_SIG_STATS: [core::sync::atomic::AtomicU32; 2] = [core::sync::atomic::AtomicU32::new(0), core::sync::atomic::AtomicU32::new(0)];
pub fn tty_signal_stats() -> (u32, u32) { (TTY_SIG_STATS[0].load(core::sync::atomic::Ordering::Relaxed), TTY_SIG_STATS[1].load(core::sync::atomic::Ordering::Relaxed)) }

fn tty_try_signal(sig: u32) -> bool {
    use core::sync::atomic::Ordering;
    let pg = fg_pgid();
    if pg == 0 { return true; }
    let Some(guard) = PROCESS_TABLE.try_lock() else { return false };
    // ^Z sólo tiene sentido si hay un shell Ring 3 que pueda reanudar el trabajo:
    // un proceso lanzado directamente por la consola del núcleo (ppid 0) quedaría
    // detenido para siempre, así que la petición se ignora con aviso.
    if sig == signals::SIGTSTP {
        let without_shell = guard.processes.iter().all(|p| unsafe {
            let q = p.as_ptr() as *const Process;
            (*q).pgid != pg || (*q).pid == 0 || (*q).state == ProcessState::Dead || (*q).state == ProcessState::Zombie || (*q).ppid == 0
        });
        if without_shell {
            drop(guard);
            crate::drivers::serial::write_str("\n[TTY] ^Z ignorado: el proceso de primer plano no tiene shell de control de trabajos\n");
            return true;
        }
    }
    let mut n = 0usize;
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *mut Process;
            if (*proc).pgid == pg && (*proc).state != ProcessState::Dead && (*proc).state != ProcessState::Zombie && (*proc).pid != 0 {
                if sig == signals::SIGTSTP { (*proc).sig_pending &= !(1u64 << signals::SIGCONT); }
                (*proc).sig_pending |= 1u64 << sig;
                // Un `sleep` en curso se interrumpe para que la señal actúe de inmediato.
                // Si el dormido es el proceso que ocupa la CPU (espera en `hlt` dentro
                // del syscall) NO se toca su estado: su propio bucle ve `sig_pending`.
                if (*proc).state == ProcessState::Blocked && (*proc).sleep_until > 0 && (*proc).pid != crate::arch::percpu::pid_actual() {
                    (*proc).sleep_until = 0;
                    (*proc).state = ProcessState::Ready;
                }
                n += 1;
            }
        }
    }
    drop(guard);
    TTY_SIG_STATS[if sig == signals::SIGINT { 0 } else { 1 }].fetch_add(1, Ordering::Relaxed);
    crate::drivers::serial::write_str(if sig == signals::SIGINT { "\n[TTY] ^C -> SIGINT al grupo de primer plano " } else { "\n[TTY] ^Z -> SIGTSTP al grupo de primer plano " });
    crate::drivers::serial::write_usize(pg as usize);
    crate::drivers::serial::write_str(" ("); crate::drivers::serial::write_usize(n); crate::drivers::serial::write_str(" procesos)\n");
    true
}

fn tty_handle_byte(b: u8) -> bool {
    use core::sync::atomic::Ordering;
    if (b == 0x03 || b == 0x1A) && fg_pgid() != 0 {
        let sig = if b == 0x03 { signals::SIGINT } else { signals::SIGTSTP };
        if !tty_try_signal(sig) { TTY_SIG_PENDING.store(sig, Ordering::Relaxed); }
        return true;
    }
    false
}

/// La llama el temporizador: vacía la UART en el anillo de la terminal y
/// despacha ^C/^Z aunque ningún proceso esté leyendo stdin (p. ej. `sleep`).
pub fn tty_pump_from_irq() {
    use core::sync::atomic::Ordering;
    let pend = TTY_SIG_PENDING.swap(0, Ordering::Relaxed);
    if pend != 0 && !tty_try_signal(pend) { TTY_SIG_PENDING.store(pend, Ordering::Relaxed); }
    // [TERM-R3] Teclado PS/2 del terminal del escritorio (^C sin lector de stdin).
    crate::syscall::bombear_teclado_desde_irq();
    let mut has_new = false;
    if tty_take(false) {
        has_new = tty_drain_uart();
        tty_release();
    }
    // Hay bytes nuevos: despertar al proceso bloqueado en stdin (la UART no
    // tiene IRQ en esta consola; antes sólo IRQ1 del teclado despertaba y un
    // shell interactivo por la serie se quedaba dormido para siempre).
    if has_new || TTY_TAIL.load(Ordering::Relaxed) != TTY_HEAD.load(Ordering::Relaxed) {
        let pid = crate::arch::isr_handlers::stdin_blocked_pid();
        if pid != 0 {
            if let Some(guard) = PROCESS_TABLE.try_lock() {
                for p in &guard.processes {
                    unsafe {
                        let proc = p.as_ptr() as *mut Process;
                        if (*proc).pid == pid && (*proc).state == ProcessState::Blocked {
                            (*proc).state = ProcessState::Ready; (*proc).sleep_until = 0;
                            crate::arch::isr_handlers::clear_stdin_blocked();
                        }
                    }
                }
            }
        }
    }
}

/// [T-025 E3d] Volcado de diagnóstico SMP por el puerto serie (lo dispara ^]
/// desde la IRQ0 del BSP; la suite lo envía cuando una prueba agota su plazo):
/// PID por CPU, última syscall por CPU, dueño del cerrojo grande y estado de
/// cada proceso vivo. Sólo lee; no toma cerrojos.
pub fn smp_dump() {
    use crate::drivers::serial as uart;
    uart::write_str("[VOLCADO-SMP] cpus=");
    uart::write_usize(crate::arch::smp::nucleos_en_linea());
    uart::write_str(" cerrojo_grande dueno=");
    uart::write_usize(crate::arch::bkl::dueno() as usize);
    uart::write_str("\n");
    for i in 0..crate::arch::smp::nucleos_en_linea().min(crate::arch::percpu::MAX_CPUS) {
        let b = crate::arch::percpu::por_indice(i);
        uart::write_str("  cpu "); uart::write_usize(i);
        uart::write_str(" pid="); uart::write_usize(b.pid_actual.load(core::sync::atomic::Ordering::Relaxed) as usize);
        let (nr, phase) = crate::syscall::ultima_syscall(i);
        uart::write_str(" ultima_syscall="); uart::write_usize(nr as usize);
        uart::write_str(if phase == 1 { " (dentro)" } else { " (salio)" });
        uart::write_str("\n");
    }
    let table = unsafe { &*PROCESS_TABLE.as_mut_ptr() };
    for p in &table.processes {
        let q = unsafe { &*(p.as_ptr() as *const Process) };
        if q.pid == 0 || q.state == ProcessState::Dead { continue; }
        uart::write_str("  pid "); uart::write_usize(q.pid as usize);
        uart::write_str(" ppid "); uart::write_usize(q.ppid as usize);
        uart::write_str(" '"); uart::write_str(q.name_str()); uart::write_str("' ");
        uart::write_str(match q.state {
            ProcessState::Running => "Running", ProcessState::Ready => "Ready",
            ProcessState::Blocked => "Blocked", ProcessState::Zombie => "Zombie",
            ProcessState::Stopped => "Stopped", _ => "?" });
        uart::write_str(" cpu "); uart::write_usize(q.last_cpu as usize);
        uart::write_str(" sleep_until "); uart::write_usize(q.sleep_until as usize);
        uart::write_str("\n");
    }
}

/// Siguiente byte de la terminal serie (anillo del temporizador y, si está vacío, la UART).
pub fn tty_read_byte() -> Option<u8> {
    // [2.2.0] Todo bajo `TTY_LOCK` (ver arriba) y con IF=0, para que el
    // temporizador de ESTA CPU no intente tomarlo a mitad. [CICLO 51] La UART
    // sólo se vacía hacia el anillo y se consume siempre del anillo, en orden.
    let rflags: u64;
    unsafe {
        core::arch::asm!("pushfq; pop {}; cli", out(reg) rflags, options(nomem, nostack));
    }
    tty_take(true);
    let mut b = tty_pop();
    if b.is_none() {
        tty_drain_uart();
        b = tty_pop();
    }
    tty_release();
    if rflags & 0x200 != 0 {
        unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
    }
    b
}
