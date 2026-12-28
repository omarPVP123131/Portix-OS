// kernel/src/syscall/sleep.rs
//
// [2.2.0] `nanosleep` / `clock_nanosleep` con la semántica de Linux ante señales.
//
// Antes, un sueño cortado por una señal devolvía 0 con `rem` a cero, y cualquier
// señal (también una bloqueada o ignorada que despertara al proceso) lo acortaba
// en silencio. Ahora:
//
// * Si la primera señal que actuaría tiene manejador o termina el proceso, la
//   llamada devuelve -EINTR, escribe en `rem` lo que faltaba (sólo en sueños
//   relativos) y el manejador corre ANTES de que el programa vea el -EINTR.
// * Si es una señal de parada (SIGSTOP/SIGTSTP...) o el despertar fue espurio,
//   la llamada se reinicia: se retrocede el RIP a la instrucción de syscall y
//   se guarda un bloque de reinicio con el plazo absoluto, de modo que al
//   repetirse duerme sólo lo que quedaba (el -ERESTART_RESTARTBLOCK de Linux).
//
// El sueño puede ceder la CPU: entonces el proceso vuelve a Ring 3 directamente
// desde su frame guardado, sin pasar por la syscall. Por eso hay un gancho en
// la vuelta a usuario (`resume_in_user`, llamado desde LIBERAR_SALIENTE en
// `isr.asm`, ya sobre la pila y el CR3 del proceso entrante) que resuelve el
// sueño y entrega la señal igual que la salida normal de una syscall.
// [T-210] El mismo gancho entrega un SIGKILL pendiente a cualquier proceso que
// vuelva a usuario por un cambio de contexto, duerma o no.
// [T-211] Y todas las demás señales, como la salida de una syscall: manejador
// (con el resultado de la syscall que terminó intacto en RAX), terminar,
// ignorar y parar. Si la señal lo detiene, el gancho devuelve el marco de otro
// proceso y el stub cambia a él: el detenido no vuelve a Ring 3. Una syscall
// que cedió la CPU con el RIP rebobinado (`sys_rebobinada`) se deja tal cual:
// al repetirse ve la señal y decide EINTR o reinicio.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
// Documentado en T-224.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::mem::paging;
use crate::process::{self, signals};
use crate::process::signals::{FRAME_CS, FRAME_RAX, FRAME_RIP};

const EINTR: i64 = -4;
const TICKS_PER_SEC: u64 = 100;
const NS_PER_TICK: u64 = 10_000_000;

/// Qué haría la primera señal pendiente que actúe (mismo orden que
/// `deliver_pending`: de menor a mayor, saltando las ignoradas).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut { Nothing, Handler, Terminate, Stop }

fn cut_of(p: &process::Process) -> Cut {
    let kill_stop = (1u64 << signals::SIGKILL) | (1u64 << signals::SIGSTOP);
    let mut set = (p.sig_pending & !p.sig_blocked) | (p.sig_pending & kill_stop);
    while set != 0 {
        let sig = set.trailing_zeros();
        set &= !(1u64 << sig);
        if sig == 0 || sig as usize >= signals::NSIG { continue; }
        if sig == signals::SIGKILL { return Cut::Terminate; }
        if sig == signals::SIGSTOP { return Cut::Stop; }
        let disp = p.sig_actions[sig as usize];
        if disp == signals::SIG_IGN { continue; }
        if disp == signals::SIG_DFL {
            match signals::default_action(sig) {
                signals::DefaultAction::Ignore | signals::DefaultAction::Continue => continue,
                signals::DefaultAction::Stop => return Cut::Stop,
                signals::DefaultAction::Terminate | signals::DefaultAction::CoreDump => return Cut::Terminate,
            }
        }
        return Cut::Handler;
    }
    Cut::Nothing
}

/// Proceso en curso sin tomar la tabla: el gancho corre en cada cambio de
/// contexto y sólo toca campos del propio proceso.
fn actual() -> Option<&'static mut process::Process> {
    // SAFETY: `current_raw` da null o la ranura (tabla estática) del proceso en curso de
    // esta CPU, que nadie más mueve ni libera mientras corre; aquí solo se tocan campos
    // del propio proceso (ver `current_raw`).
    unsafe { let c = process::current_raw(); if c.is_null() { None } else { Some(&mut *c) } }
}

fn clear(p: &mut process::Process) {
    p.sleep_epoch_base = 0;
    p.sleep_end = 0;
    p.sleep_rem = 0;
    p.sleep_req = 0;
    p.sleep_nr = 0;
    p.sleep_restart = false;
}

fn write_remaining(rem: usize, ticks_left: u64) {
    if rem == 0 { return; }
    let sec = (ticks_left / TICKS_PER_SEC) as i64;
    let nsec = ((ticks_left % TICKS_PER_SEC) * NS_PER_TICK) as i64;
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&sec.to_ne_bytes());
    b[8..].copy_from_slice(&nsec.to_ne_bytes());
    let _ = paging::copy_to_user(rem, &b);
}

/// ¿La instrucción anterior al RIP del frame es una syscall de 2 bytes
/// (`syscall` 0F 05 o `int 0x80` CD 80)? Sólo entonces se puede reiniciar.
fn can_restart(frame: u64) -> bool {
    // SAFETY: `frame` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa
    // el despachador de syscalls o `isr.asm`): KERNEL_FRAME_SIZE bytes vivos mientras dura la
    // llamada, y `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    let rip = unsafe { core::ptr::read_unaligned((frame as usize + FRAME_RIP) as *const u64) } as usize;
    if rip < 2 { return false; }
    let mut b = [0u8; 2];
    if paging::copy_from_user(&mut b, rip - 2, 2).is_err() { return false; }
    b == [0x0F, 0x05] || b == [0xCD, 0x80]
}

/// Duerme hasta el tick absoluto `fin`. `req` identifica la llamada para el
/// bloque de reinicio; `rem` (0 = no escribir) recibe lo que falte si una
/// señal la interrumpe. Devuelve lo mismo que una syscall que puede ceder la CPU.
/// `wall_base` (la base de época `EPOCH_NS`, solo en `clock_nanosleep` con
/// TIMER_ABSTIME sobre CLOCK_REALTIME) marca el sueño de pared para el
/// barrido [T-156]; 0 en el resto de sueños (monotónicos).
pub(super) fn sleep_until(requested_end: u64, req: usize, rem: usize, current_rsp: u64) -> (i64, u64) {
    sleep_until_wall(requested_end, req, rem, current_rsp, 0)
}

pub(super) fn sleep_until_wall(requested_end: u64, req: usize, rem: usize, current_rsp: u64, wall_base: i64) -> (i64, u64) {
    let p = match actual() { Some(p) => p, None => return (0, 0) };
    // Una llamada reiniciada (misma `req`) conserva su plazo original.
    let end = if p.sleep_restart && p.sleep_req == req && p.sleep_end != 0 { p.sleep_end } else { requested_end };
    clear(p);
    let now = crate::time::pit::ticks();
    if now >= end { return (0, 0); }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa
    // el despachador de syscalls o `isr.asm`): KERNEL_FRAME_SIZE bytes vivos mientras dura la
    // llamada, y `FRAME_RAX` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    let nr = unsafe { core::ptr::read_unaligned((current_rsp as usize + FRAME_RAX) as *const u64) };
    p.sleep_epoch_base = wall_base;
    p.sleep_end = end;
    p.sleep_rem = rem;
    p.sleep_req = req;
    p.sleep_nr = if can_restart(current_rsp) { nr } else { u64::MAX };
    // Señal que ya estaba pendiente: no se llega a dormir.
    if cut_of(p) != Cut::Nothing {
        return (resolve(current_rsp), 0);
    }
    let new_value = super::sys_sleep_switch(end - now, current_rsp);
    if new_value != 0 {
        // Cedió la CPU: lo resuelve `resume_in_user` al volver.
        return (0, new_value);
    }
    (resolve(current_rsp), 0)
}

/// Resuelve un sueño que acaba de terminar (o de cortarse) para el proceso en
/// curso. Devuelve el valor de RAX con que debe volver a usuario; si reinicia,
/// ya ha retrocedido el RIP del frame.
fn resolve(frame: u64) -> i64 {
    let p = match actual() { Some(p) => p, None => return 0 };
    let end = p.sleep_end;
    if end == 0 { return 0; }
    let now = crate::time::pit::ticks();
    if now >= end {
        clear(p);
        return 0;
    }
    match cut_of(p) {
        Cut::Handler | Cut::Terminate => {
            write_remaining(p.sleep_rem, end - now);
            clear(p);
            EINTR
        }
        Cut::Stop | Cut::Nothing => {
            if p.sleep_nr == u64::MAX {
                // No se puede repetir la instrucción: -EINTR con lo que falta.
                write_remaining(p.sleep_rem, end - now);
                clear(p);
                return EINTR;
            }
            let nr = p.sleep_nr;
            p.sleep_restart = true; // se conservan fin, req y rem
            // SAFETY: `frame` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa
            // el despachador de syscalls o `isr.asm`): KERNEL_FRAME_SIZE bytes vivos mientras dura la
            // llamada, y `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
            // El RIP apunta detrás de una syscall de 2 bytes (`can_restart`), así que `- 2` no
            // desborda.
            unsafe {
                let rip = (frame as usize + FRAME_RIP) as *mut u64;
                core::ptr::write_unaligned(rip, core::ptr::read_unaligned(rip) - 2);
            }
            REINICIOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            nr as i64
        }
    }
}

/// Sueños reiniciados (señal de parada o despertar espurio); diagnóstico.
pub static REINICIOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Gancho de la vuelta a usuario tras un cambio de contexto (LIBERAR_SALIENTE).
/// `frame` es el frame del proceso entrante; ya corren su pila, su CR3 y su PID.
/// Devuelve 0 para seguir con `frame`, o el `kernel_rsp` de otro proceso si la
/// señal entregada detuvo al entrante (el stub cambia a él y vuelve a llamar).
#[no_mangle]
pub extern "C" fn resume_in_user(frame: u64) -> u64 {
    let (rebobinada, pending, pending_signals) = match actual() {
        Some(p) => {
            // [T-211] Marca del despachador: se lee y se borra en cada vuelta.
            let r = core::mem::replace(&mut p.sys_rebobinada, false);
            // SAFETY: `p` es una referencia válida; lectura volátil de dos campos que otra CPU puede
            // cambiar (un `kill`), para no reutilizar un valor viejo.
            let (pend, bloq) = unsafe {
                (core::ptr::read_volatile(core::ptr::addr_of!(p.sig_pending)),
                 core::ptr::read_volatile(core::ptr::addr_of!(p.sig_blocked)))
            };
            let kill_stop = (1u64 << signals::SIGKILL) | (1u64 << signals::SIGSTOP);
            (r, p.sleep_end != 0 && !p.sleep_restart, ((pend & !bloq) | (pend & kill_stop)) & !1u64)
        }
        None => return 0,
    };
    if (!pending && pending_signals == 0) || frame < 0x1000 { return 0; }
    // SAFETY: `frame` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa
    // el despachador de syscalls o `isr.asm`): KERNEL_FRAME_SIZE bytes vivos mientras dura la
    // llamada, y `FRAME_CS` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    // `frame >= 0x1000` se comprueba arriba.
    let cs = unsafe { core::ptr::read_unaligned((frame as usize + FRAME_CS) as *const u64) };
    if cs & 3 != 3 { return 0; }
    let mut repeat = rebobinada;
    let mut delivered = false;
    if pending {
        let v = resolve(frame);
        // SAFETY: `frame` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa
        // el despachador de syscalls o `isr.asm`): KERNEL_FRAME_SIZE bytes vivos mientras dura la
        // llamada, y `FRAME_RAX` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
        unsafe { core::ptr::write_unaligned((frame as usize + FRAME_RAX) as *mut u64, v as u64); }
        // Como al salir de una syscall: el manejador corre antes de que el programa
        // vea el -EINTR, y una señal que termina no deja ejecutar nada más. Las de
        // parada (reinicio) se dejan al propio reintento, que sí puede ceder la CPU.
        if v == EINTR {
            let _ = signals::deliver_pending(frame, Some(v as u64));
            delivered = true;
        } else if actual().map_or(false, |p| p.sleep_restart) {
            repeat = true;
        }
    }
    if repeat {
        // [T-210] SIGKILL sí: no tiene manejador ni marco de usuario que respetar.
        let _ = signals::deliver_sigkill(frame);
    } else if !delivered {
        // [T-211] El despachador sólo entrega señales si la syscall vuelve por
        // el mismo marco (`new_rsp == 0`); un proceso que sale de CADA syscall
        // cediendo la CPU no pasaba nunca por ahí. Aquí RAX ya tiene el valor
        // de la syscall que terminó (o el del usuario si lo expropió un tick).
        let _ = signals::deliver_pending(frame, None);
    }
    if process::current_is_stopped() { return yield_stopped(frame); }
    0
}

/// [T-211] El proceso entrante quedó detenido por la señal: no vuelve a Ring 3.
/// Igual que el despachador: se cede la CPU (`switch_away` lo aparca en su
/// marco de entrada) o, si no hay nadie listo, se espera en `hlt` hasta que
/// SIGCONT o SIGKILL lo saquen de `Stopped`.
fn yield_stopped(frame: u64) -> u64 {
    let top = match actual() { Some(p) => p.kernel_stack_top as u64, None => return 0 };
    let entry_frame = top.wrapping_sub(signals::KERNEL_FRAME_SIZE as u64);
    // `switch_away` aparca en el marco de entrada; un marco de Ring 3 lo es siempre.
    if top < signals::KERNEL_FRAME_SIZE as u64 || frame != entry_frame { return 0; }
    let d_cgn = crate::arch::bkl::release_all(); // [E3d] no retener el cerrojo detenido
    loop {
        let next = process::switch_away();
        if next != 0 { return next; }
        // SAFETY: ring 0 con IF=0 y sin cerrojos (`release_all`): se espera una interrupción y se
        // vuelve con IF=0, como estaba.
        unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); }
        if !process::current_is_stopped() { break; }
    }
    crate::arch::bkl::reacquire(d_cgn);
    // SAFETY: como en `actual`: la ranura del proceso en curso de esta CPU; solo se tocan su
    // estado y sus registros de depuración.
    unsafe {
        let cur = process::current_raw();
        if !cur.is_null() {
            (*cur).state = process::ProcessState::Running;
            crate::arch::debug_regs::apply_for(&*cur);
        }
    }
    0
}
