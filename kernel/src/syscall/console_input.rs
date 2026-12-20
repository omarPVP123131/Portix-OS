//! Entrada de la consola: el stdin del núcleo, el dueño del teclado y su bombeo.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_READ stdin ───────────────────────────────────────────────────────
//
// REGLA CRÍTICA: NUNCA leer del puerto PS/2 (0x60/0x64) directamente aquí.
// IRQ1 es el único propietario de 0x60. Si sys_read_stdin roba bytes del
// hardware compite con irq1_handler, desincroniza el estado del KBD del
// kernel y genera break-codes huérfanos → teclas fantasma → #UD → #DF.
//
// El único canal legítimo es el ring buffer SCANCODE_BUF llenado por IRQ1.
// Para esperar input sin quemar CPU usamos el mecanismo de blocking:
//   1. Marcar el proceso como Blocked (set_stdin_blocked).
//   2. Forzar reschedule vía schedule_tick → el scheduler saltará a otro
//      proceso; IRQ1 llamará wake_stdin_blocked cuando llegue un scancode.
//   3. Cuando este proceso retome, el loop reintenta pop_scancode.
//
// El KBD estático local es necesario porque syscall.rs no tiene acceso al
// KeyboardState del loop principal. SOLO procesa scancodes del ring buffer
// de IRQ1 — nunca del hardware directamente.

// Estado compartido entre read(stdin) y las consultas poll/select: la UART
// suele haber sido drenada ya por la IRQ al anillo TTY, por eso rx_ready() por
// sí solo no describe la disponibilidad real de caracteres.
struct StdinState {
    buf: [u8; 256],
    head: usize,
    tail: usize,
    // [TERM-R3] Disciplina canónica para el teclado PS/2 cuando hay una sesión
    // del terminal del escritorio (ui::terminal_r3): línea en edición y EOF.
    line: [u8; 256],
    line_len: usize,
    eof: bool,
    // Eco producido desde la IRQ del temporizador: se pinta en la próxima lectura.
    eco_pend: [u8; 64],
    eco_pend_n: usize,
}
static STDIN: Spinlock<StdinState> = Spinlock::new(StdinState {
    buf: [0; 256], head: 0, tail: 0,
    line: [0; 256], line_len: 0, eof: false, eco_pend: [0; 64], eco_pend_n: 0,
});

impl StdinState {
    fn meter(&mut self, b: u8) -> bool {
        let next = (self.head + 1) % self.buf.len();
        if next == self.tail { return false; }
        self.buf[self.head] = b;
        self.head = next;
        true
    }
}

const ECO_MAX: usize = 64;

// [T-247, RFC-0014] Un solo dueño del anillo Ring 3 del teclado y una sola
// traducción de scancodes. Antes lo vaciaban dos lectores, `sys_poll_key`
// (`portix-wm`) y el stdin de la consola, cada uno con su `KeyboardState`:
// cada scancode se lo llevaba el primero que llegara, se perdían letras y una
// pulsación de Mayúsculas cuya suelta recibía el otro se quedaba pegada.

/// Pid del proceso que lee el teclado con `poll_key` (0: nadie). Mientras haya
/// dueño, el stdin de la consola no saca scancodes del anillo.
static KEYBOARD_OWNER: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// La única traducción de scancodes del anillo Ring 3. Se saca y se traduce
/// bajo este cerrojo: dos lectores no pueden partirse un scancode ni leer el
/// mismo dos veces (el anillo es de un solo consumidor).
static RING3_KEYBOARD: Spinlock<KeyboardState> = Spinlock::new(KeyboardState::new());

/// Saca el siguiente scancode del anillo y lo traduce: `None` con el anillo
/// vacío, `Some(None)` si el scancode no completa una tecla (prefijo o suelta).
/// [T-229] Antes, la letra que quedó detrás de un acento que no se compuso.
pub(super) fn next_ring3_key() -> Option<Option<Key>> {
    let mut keyboard = RING3_KEYBOARD.lock();
    if let Some(key) = keyboard.take_pending() { return Some(Some(key)); }
    let scancode = pop_ring3_scancode()?;
    Some(keyboard.feed_byte(scancode))
}

/// Descarta lo pendiente en el anillo y olvida modificadores a medias.
fn discard_ring3_keys() {
    let mut keyboard = RING3_KEYBOARD.lock();
    while pop_ring3_scancode().is_some() {}
    *keyboard = KeyboardState::new();
}

/// `sys_poll_key` toma el teclado para `pid`: si no tiene dueño, si ya es suyo
/// o si el dueño anterior ya no existe. Con otro dueño vivo devuelve false.
pub(super) fn claim_keyboard(pid: u64) -> bool {
    use core::sync::atomic::Ordering;
    let owner = KEYBOARD_OWNER.load(Ordering::Acquire);
    if owner == pid { return true; }
    if owner != 0 && process::with_process(owner, |_| ()).is_some() { return false; }
    if KEYBOARD_OWNER.compare_exchange(owner, pid, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return KEYBOARD_OWNER.load(Ordering::Acquire) == pid;
    }
    // Lo que se tecleó antes no es para el nuevo dueño.
    discard_ring3_keys();
    true
}

/// Lo llama `process_exit`: si `pid` tenía el teclado lo suelta y vacía el
/// anillo, para que nada de lo tecleado en su sesión llegue después a la consola.
pub fn release_keyboard(pid: u64) {
    use core::sync::atomic::Ordering;
    if pid != 0 && KEYBOARD_OWNER.compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        discard_ring3_keys();
    }
}

/// [T-112 L2] Ctrl+Alt+F1: el teclado pasa a la sesión de escritorio, sin lo tecleado antes.
pub fn give_keyboard(pid: u64) {
    KEYBOARD_OWNER.store(pid, core::sync::atomic::Ordering::Release);
    discard_ring3_keys();
}

/// Pid del dueño del teclado (0: nadie, la consola puede leerlo).
pub fn keyboard_owner() -> u64 {
    KEYBOARD_OWNER.load(core::sync::atomic::Ordering::Acquire)
}

/// Bombea scancodes del anillo Ring 3 al búfer de stdin. Sin sesión del
/// terminal del escritorio el comportamiento es el histórico (sólo caracteres,
/// Enter, Retroceso y Tab). Con sesión: teclas especiales como secuencias
/// xterm, ^C/^Z/^\ como señales (ISIG) y modo canónico con eco (ICANON/ECHO),
/// según el termios real de la consola. El eco se devuelve al llamante para
/// pintarlo FUERA del cerrojo de STDIN.
fn pump_keyboard(guard: &mut StdinState, eco: &mut [u8; ECO_MAX], neco: &mut usize) {
    let session = crate::ui::terminal_r3::activa();
    let (iflag, lflag, cc) = if session {
        let t = *CONSOLE_TERMIOS.lock();
        (u32::from_le_bytes([t[0], t[1], t[2], t[3]]),
         u32::from_le_bytes([t[12], t[13], t[14], t[15]]), [t[17], t[18], t[19], t[20], t[21]])
    } else { (0, 0, [0; 5]) };
    let (vintr, vquit, verase, vkill, veof) = (cc[0], cc[1], cc[2], cc[3], cc[4]);
    const ISIG: u32 = 0x1; const ICANON: u32 = 0x2; const ECHO: u32 = 0x8;
    let eco_byte = |b: u8, eco: &mut [u8; ECO_MAX], neco: &mut usize| {
        if *neco < ECO_MAX { eco[*neco] = b; *neco += 1; }
    };
    // [T-247] Con un dueño del teclado (`portix-wm`) la consola no saca nada.
    if keyboard_owner() != 0 { return; }
    loop {
        let next = (guard.head + 1) % guard.buf.len();
        if next == guard.tail { break; }
        let key = match next_ring3_key() { Some(Some(key)) => key, Some(None) => continue, None => break };
        if !session {
            let ch = match key {
                Key::Char(c) => c, Key::Enter => b'\n', Key::Backspace => 0x08,
                Key::Tab => b'\t', _ => 0,
            };
            // [T-229] Fuera de ASCII (á, ñ, ¿…), los dos bytes UTF-8.
            let (bytes, n) = crate::drivers::input::keymap::utf8(ch);
            if ch != 0 { for &b in &bytes[..n] { if !guard.meter(b) { break; } } }
            continue;
        }
        let app = crate::ui::terminal_r3::cursor_aplicacion();
        let seq: &[u8] = match key {
            Key::Up => if app { b"\x1bOA" } else { b"\x1b[A" },
            Key::Down => if app { b"\x1bOB" } else { b"\x1b[B" },
            Key::Right => if app { b"\x1bOC" } else { b"\x1b[C" },
            Key::Left => if app { b"\x1bOD" } else { b"\x1b[D" },
            Key::Home => if app { b"\x1bOH" } else { b"\x1b[H" },
            Key::End => if app { b"\x1bOF" } else { b"\x1b[F" },
            Key::Insert => b"\x1b[2~", Key::Delete => b"\x1b[3~",
            Key::PageUp => b"\x1b[5~", Key::PageDown => b"\x1b[6~",
            Key::F1 => b"\x1bOP", Key::F2 => b"\x1bOQ", Key::F3 => b"\x1bOR", Key::F4 => b"\x1bOS",
            Key::Escape => b"\x1b",
            _ => b"",
        };
        if !seq.is_empty() {
            // Las secuencias pasan tal cual (en modo canónico, como en Linux).
            for &b in seq { if !guard.meter(b) { break; } }
            continue;
        }
        // [T-229] Fuera de ASCII (á, ñ, ¿…): sus dos bytes UTF-8, que no son señales ni
        // caracteres de edición.
        if let Key::Char(c @ 0x80..=0xFF) = key {
            let (bytes, n) = crate::drivers::input::keymap::utf8(c);
            if lflag & ICANON == 0 || guard.line_len + n < guard.line.len() {
                for &b in &bytes[..n] {
                    if lflag & ICANON == 0 { if !guard.meter(b) { break; } }
                    else { let l = guard.line_len; guard.line[l] = b; guard.line_len += 1; }
                    if lflag & ECHO != 0 { eco_byte(b, eco, neco); }
                }
            }
            continue;
        }
        let ch = match key {
            Key::Char(c) => c, Key::Enter => b'\r', Key::Backspace => 0x7F, Key::Tab => b'\t',
            _ => continue,
        };
        // ICRNL (activo por defecto en la consola): Enter -> NL. Los programas
        // en modo crudo (nano, ncurses) lo desactivan y reciben CR, como en Linux.
        const ICRNL: u32 = 0x100;
        let ch = if ch == b'\r' && iflag & ICRNL != 0 { b'\n' } else { ch };
        if lflag & ISIG != 0 && ch != 0 && (ch == vintr || ch == vquit || ch == 0x1A) {
            let sig = if ch == vintr { crate::process::signals::SIGINT }
                else if ch == vquit { 3 } else { crate::process::signals::SIGTSTP };
            let pg = crate::process::fg_pgid();
            if pg != 0 { let _ = crate::process::signals::kill_matching(-(pg as i64), sig as i32, pg); }
            if lflag & ECHO != 0 {
                eco_byte(b'^', eco, neco); eco_byte(ch + 0x40, eco, neco); eco_byte(b'\n', eco, neco);
            }
            guard.line_len = 0;
            continue;
        }
        if lflag & ICANON == 0 {
            if !guard.meter(ch) { break; }
            if lflag & ECHO != 0 { eco_byte(ch, eco, neco); }
            continue;
        }
        // Modo canónico: la línea se entrega entera al pulsar Enter.
        // [T-229] Como IUTF8 de Linux: un carácter UTF-8 se borra entero y ocupa una celda.
        if ch == verase || ch == 0x08 {
            if guard.line_len > 0 {
                guard.line_len -= 1;
                while guard.line_len > 0 && guard.line[guard.line_len] & 0xC0 == 0x80 { guard.line_len -= 1; }
                if lflag & ECHO != 0 { eco_byte(8, eco, neco); eco_byte(b' ', eco, neco); eco_byte(8, eco, neco); }
            }
        } else if ch == vkill {
            while guard.line_len > 0 {
                guard.line_len -= 1;
                if guard.line[guard.line_len] & 0xC0 == 0x80 { continue; }
                if lflag & ECHO != 0 { eco_byte(8, eco, neco); eco_byte(b' ', eco, neco); eco_byte(8, eco, neco); }
            }
        } else if ch == veof && veof != 0 {
            if guard.line_len == 0 { guard.eof = true; }
            let n = guard.line_len;
            for i in 0..n { let b = guard.line[i]; guard.meter(b); }
            guard.line_len = 0;
        } else if ch == b'\n' {
            let n = guard.line_len;
            for i in 0..n { let b = guard.line[i]; guard.meter(b); }
            guard.meter(b'\n');
            guard.line_len = 0;
            if lflag & ECHO != 0 { eco_byte(b'\n', eco, neco); }
        } else if guard.line_len < guard.line.len() - 1 {
            let n = guard.line_len;
            guard.line[n] = ch;
            guard.line_len += 1;
            if lflag & ECHO != 0 {
                if ch < 0x20 && ch != b'\t' { eco_byte(b'^', eco, neco); eco_byte(ch + 0x40, eco, neco); }
                else { eco_byte(ch, eco, neco); }
            }
        }
    }
}

pub(super) fn stdin_has_data() -> bool {
    let mut eco = [0u8; ECO_MAX];
    let mut neco: usize;
    let any = {
        let mut guard = STDIN.lock();
        loop {
            let h = guard.head;
            let next = (h + 1) % guard.buf.len();
            if next == guard.tail { break; }
            let b = match crate::process::tty_read_byte() { Some(b) => b, None => break };
            guard.buf[h] = if b == b'\r' { b'\n' } else { b };
            guard.head = next;
        }
        let pend = guard.eco_pend_n;
        eco[..pend].copy_from_slice(&guard.eco_pend[..pend]);
        neco = pend;
        guard.eco_pend_n = 0;
        pump_keyboard(&mut guard, &mut eco, &mut neco);
        guard.head != guard.tail || guard.eof
    };
    if neco > 0 { crate::ui::terminal_r3::escribir(&eco[..neco]); }
    any
}

/// [TERM-R3] Descarta todo lo pendiente en stdin de consola (anillo Ring 3,
/// búfer y línea canónica). Lo usa el terminal del escritorio al abrir y
/// cerrar una sesión para que no se cuelen teclas pulsadas en el escritorio.
pub fn flush_stdin() {
    let mut g = STDIN.lock();
    if keyboard_owner() == 0 { discard_ring3_keys(); }
    g.tail = g.head;
    g.line_len = 0;
    g.eof = false;
    g.eco_pend_n = 0;
}

/// [TERM-R3] Respuestas del terminal (p. ej. DSR «ESC[6n» -> posición del
/// cursor) como si se hubieran tecleado.
pub fn inject_stdin(bytes: &[u8]) {
    {
        let mut g = STDIN.lock();
        for &b in bytes { if !g.meter(b) { break; } }
    }
    crate::arch::isr_handlers::wake_stdin_blocked();
}

/// [TERM-R3] Lo consulta el terminal del escritorio: con OPOST|ONLCR (estado por
/// defecto) un LF de la salida también vuelve al margen izquierdo.
pub fn console_onlcr() -> bool {
    let t = CONSOLE_TERMIOS.lock();
    let oflag = u32::from_le_bytes([t[4], t[5], t[6], t[7]]);
    oflag & 0x1 != 0 && oflag & 0x4 != 0
}

/// [TERM-R3] Llamada desde el temporizador: con una sesión del terminal del
/// escritorio, ^C/^Z deben llegar aunque ningún proceso esté leyendo stdin
/// (p. ej. `sleep 100` lanzado desde bash). Nunca bloquea.
pub fn pump_keyboard_from_irq() {
    if !crate::ui::terminal_r3::activa() { return; }
    let mut eco = [0u8; ECO_MAX];
    let mut neco = 0usize;
    let any = match STDIN.try_lock() {
        Some(mut g) => {
            pump_keyboard(&mut g, &mut eco, &mut neco);
            // Eco inmediato si el terminal está libre (como el «^C» de Linux
            // con `sleep` en primer plano); si no, se pinta en la próxima lectura.
            if neco > 0 && g.eco_pend_n == 0 && crate::ui::terminal_r3::escribir_si_libre(&eco[..neco]) {
                neco = 0;
            }
            let ini = g.eco_pend_n;
            let n = neco.min(g.eco_pend.len() - ini);
            g.eco_pend[ini..ini + n].copy_from_slice(&eco[..n]);
            g.eco_pend_n += n;
            g.head != g.tail || g.eof
        }
        None => return,
    };
    // [T-191] Desde el tick: sin tomas con espera (las contaría el contador
    // `cerrojos_con_espera_en_aviso_irq` de /proc/ipc).
    if any {
        let _mark = crate::arch::spinlock::enter_irq_notification();
        crate::arch::isr_handlers::wake_stdin_blocked();
    }
}

/// `reiniciable`: llamada directa del proceso (`read`), que puede rebobinarse
/// (`SYSCALL_RESTART`); `readv` y la lectura de dispositivo no.
pub(super) fn sys_read_stdin(buf: usize, count: usize, current_rsp: u64, reiniciable: bool) -> (i64, u64) {
    if count == 0 { return (0, 0); }
    // [CONTROL DE TRABAJOS] Un trabajo en segundo plano que lee la terminal
    // recibe SIGTTIN (y se detiene) en vez de robar las teclas del primer plano.
    if let Some(err) = crate::process::signals::tty_access_check(crate::process::signals::SIGTTIN) {
        return (err, 0);
    }

    // ── Fase 1: bombear scancodes → chars hasta tener al menos uno ──
    loop {
        if stdin_has_data() { break; }
        // [T-190, RFC-0025] Sin datos y con una señal entregable pendiente,
        // EINTR: la señal se entrega al salir (SIGKILL lo termina). Llega aquí
        // el lector al que una señal despertó (la llamada se repite) y el que
        // espera en `hlt` (cada vuelta del bucle); antes sólo una tecla lo
        // sacaba de la espera.
        if crate::process::signals::signal_interrupts() {
            if let Some(cur) = process::current_process() {
                crate::arch::isr_handlers::clear_stdin_blocked_si(cur.pid);
            }
            return (-4, 0);
        }

        // Sin caracteres: bloquear el proceso y forzar reschedule.
        // IRQ1 → irq1_handler_rust → wake_stdin_blocked nos despertará
        // cuando llegue el próximo scancode.
        if let Some(cur) = process::current_process() {
            set_stdin_blocked(cur.pid);
            cur.state = process::ProcessState::Blocked;
            cur.interruptible_wait = crate::process::WAIT_SIGNAL; // [T-190] una señal lo despierta
        }
        // [T-191] Un carácter llegado entre la comprobación de arriba y el
        // registro (la IRQ vio el pid a 0 y no despertó a nadie) dejaría al
        // lector dormido hasta la tecla siguiente: se mira otra vez ya
        // registrado y Blocked.
        if stdin_has_data() {
            clear_stdin_blocked();
            resume_current_running();
            break;
        }

        // [T-191, RFC-0025] Con otro proceso listo se cede la CPU y la
        // llamada se REPITE entera al despertar (`SYSCALL_RESTART`, como la
        // lectura de una tubería). Antes devolvía (0, new_rsp): el lector
        // recibía 0 —un EOF falso— al despertar, en vez de su línea. Si la
        // llamada no puede rebobinarse (`readv`, dispositivo), se espera
        // en `hlt` sin ceder la CPU (un 0 después sería el mismo EOF falso).
        if reiniciable && syscall_rebobinable(current_rsp) {
            let cs = saved_cs_from_rsp(current_rsp);
            let owner_cr3 = paging::read_cr3();
            let new_rsp = process::schedule_from_syscall(current_rsp, cs);
            if new_rsp != 0 {
                // El registro "bloqueado en stdin" se CONSERVA: es lo que
                // permite que IRQ1 o el bombeo serie del temporizador nos
                // despierten.
                let _ = rewind_syscall_entry(current_rsp, owner_cr3);
                return (SYSCALL_RESTART, new_rsp);
            }
        }

        // No hay otros procesos: esperar con HLT (bajo consumo).
        // STI primero para que IRQ1 pueda despertar al proceso.
        // CLI inmediatamente después del HLT para volver a deshabilitar.
        process::wait_hlt_preemptible(); // [E3d] suelta el CGN mientras espera teclado
        clear_stdin_blocked();
        // El despertar (IRQ1 o bombeo serie) pudo dejarnos en `Ready`
        // mientras seguimos en la CPU: restaurar `Running` sobre el
        // proceso ACTUAL (por PID), no sobre "el que esté Running" —
        // antes quedaba en `Ready` y todo syscall posterior fallaba con
        // "sin proceso actual".
        resume_current_running();
    }

    // ── Fase 2: copiar caracteres al buffer de usuario ───────────────
    let mut guard = STDIN.lock();
    if guard.tail == guard.head && guard.eof {
        guard.eof = false; // VEOF (^D) en línea vacía: read() devuelve 0
        return (0, 0);
    }
    let mut copied = 0usize;
    while guard.tail != guard.head && copied < count {
        let ch = guard.buf[guard.tail];
        guard.tail = (guard.tail + 1) % guard.buf.len();
        if paging::copy_to_user(buf + copied, &[ch]).is_err() { break; }
        copied += 1;
    }
    drop(guard);

    if serial::trace_enabled() {
        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] READ stdin chars=");
            serial::write_usize(copied);
            serial::write_str("\n");
        }
    }

    (copied as i64, 0)

}
