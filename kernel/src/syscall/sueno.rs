// kernel/src/syscall/sueno.rs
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
// la vuelta a usuario (`reanudar_en_usuario`, llamado desde LIBERAR_SALIENTE en
// `isr.asm`, ya sobre la pila y el CR3 del proceso entrante) que resuelve el
// sueño y entrega la señal igual que la salida normal de una syscall.
// [T-210] El mismo gancho entrega un SIGKILL pendiente a cualquier proceso que
// vuelva a usuario por un cambio de contexto, duerma o no.

use crate::mem::paging;
use crate::process::{self, signals};
use crate::process::signals::{FRAME_CS, FRAME_RAX, FRAME_RIP};

const EINTR: i64 = -4;
const TICKS_POR_SEG: u64 = 100;
const NS_POR_TICK: u64 = 10_000_000;

/// Qué haría la primera señal pendiente que actúe (mismo orden que
/// `deliver_pending`: de menor a mayor, saltando las ignoradas).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Corte { Nada, Manejador, Terminar, Parar }

fn corte_de(p: &process::Process) -> Corte {
    let kill_stop = (1u64 << signals::SIGKILL) | (1u64 << signals::SIGSTOP);
    let mut set = (p.sig_pending & !p.sig_blocked) | (p.sig_pending & kill_stop);
    while set != 0 {
        let sig = set.trailing_zeros();
        set &= !(1u64 << sig);
        if sig == 0 || sig as usize >= signals::NSIG { continue; }
        if sig == signals::SIGKILL { return Corte::Terminar; }
        if sig == signals::SIGSTOP { return Corte::Parar; }
        let disp = p.sig_actions[sig as usize];
        if disp == signals::SIG_IGN { continue; }
        if disp == signals::SIG_DFL {
            match signals::default_action(sig) {
                signals::DefaultAction::Ignore | signals::DefaultAction::Continue => continue,
                signals::DefaultAction::Stop => return Corte::Parar,
                signals::DefaultAction::Terminate | signals::DefaultAction::CoreDump => return Corte::Terminar,
            }
        }
        return Corte::Manejador;
    }
    Corte::Nada
}

/// Proceso en curso sin tomar la tabla: el gancho corre en cada cambio de
/// contexto y sólo toca campos del propio proceso.
fn actual() -> Option<&'static mut process::Process> {
    unsafe { let c = process::current_raw(); if c.is_null() { None } else { Some(&mut *c) } }
}

fn limpiar(p: &mut process::Process) {
    p.sueno_fin = 0;
    p.sueno_rem = 0;
    p.sueno_req = 0;
    p.sueno_nr = 0;
    p.sueno_reinicio = false;
}

fn escribir_rem(rem: usize, faltan_ticks: u64) {
    if rem == 0 { return; }
    let sec = (faltan_ticks / TICKS_POR_SEG) as i64;
    let nsec = ((faltan_ticks % TICKS_POR_SEG) * NS_POR_TICK) as i64;
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&sec.to_ne_bytes());
    b[8..].copy_from_slice(&nsec.to_ne_bytes());
    let _ = paging::copy_to_user(rem, &b);
}

/// ¿La instrucción anterior al RIP del frame es una syscall de 2 bytes
/// (`syscall` 0F 05 o `int 0x80` CD 80)? Sólo entonces se puede reiniciar.
fn se_puede_reiniciar(frame: u64) -> bool {
    let rip = unsafe { core::ptr::read_unaligned((frame as usize + FRAME_RIP) as *const u64) } as usize;
    if rip < 2 { return false; }
    let mut b = [0u8; 2];
    if paging::copy_from_user(&mut b, rip - 2, 2).is_err() { return false; }
    b == [0x0F, 0x05] || b == [0xCD, 0x80]
}

/// Duerme hasta el tick absoluto `fin`. `req` identifica la llamada para el
/// bloque de reinicio; `rem` (0 = no escribir) recibe lo que falte si una
/// señal la interrumpe. Devuelve lo mismo que una syscall que puede ceder la CPU.
pub(super) fn dormir_hasta(fin_pedido: u64, req: usize, rem: usize, current_rsp: u64) -> (i64, u64) {
    let p = match actual() { Some(p) => p, None => return (0, 0) };
    // Una llamada reiniciada (misma `req`) conserva su plazo original.
    let fin = if p.sueno_reinicio && p.sueno_req == req && p.sueno_fin != 0 { p.sueno_fin } else { fin_pedido };
    limpiar(p);
    let ahora = crate::time::pit::ticks();
    if ahora >= fin { return (0, 0); }
    let nr = unsafe { core::ptr::read_unaligned((current_rsp as usize + FRAME_RAX) as *const u64) };
    p.sueno_fin = fin;
    p.sueno_rem = rem;
    p.sueno_req = req;
    p.sueno_nr = if se_puede_reiniciar(current_rsp) { nr } else { u64::MAX };
    // Señal que ya estaba pendiente: no se llega a dormir.
    if corte_de(p) != Corte::Nada {
        return (resolver(current_rsp), 0);
    }
    let nuevo = super::sys_sleep_switch(fin - ahora, current_rsp);
    if nuevo != 0 {
        // Cedió la CPU: lo resuelve `reanudar_en_usuario` al volver.
        return (0, nuevo);
    }
    (resolver(current_rsp), 0)
}

/// Resuelve un sueño que acaba de terminar (o de cortarse) para el proceso en
/// curso. Devuelve el valor de RAX con que debe volver a usuario; si reinicia,
/// ya ha retrocedido el RIP del frame.
fn resolver(frame: u64) -> i64 {
    let p = match actual() { Some(p) => p, None => return 0 };
    let fin = p.sueno_fin;
    if fin == 0 { return 0; }
    let ahora = crate::time::pit::ticks();
    if ahora >= fin {
        limpiar(p);
        return 0;
    }
    match corte_de(p) {
        Corte::Manejador | Corte::Terminar => {
            escribir_rem(p.sueno_rem, fin - ahora);
            limpiar(p);
            EINTR
        }
        Corte::Parar | Corte::Nada => {
            if p.sueno_nr == u64::MAX {
                // No se puede repetir la instrucción: -EINTR con lo que falta.
                escribir_rem(p.sueno_rem, fin - ahora);
                limpiar(p);
                return EINTR;
            }
            let nr = p.sueno_nr;
            p.sueno_reinicio = true; // se conservan fin, req y rem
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
#[no_mangle]
pub extern "C" fn reanudar_en_usuario(frame: u64) {
    // [T-210] SIGKILL pendiente (lectura volátil, como `deliver_pending`).
    let (pendiente, sigkill) = match actual() {
        Some(p) => (p.sueno_fin != 0 && !p.sueno_reinicio,
                    unsafe { core::ptr::read_volatile(core::ptr::addr_of!(p.sig_pending)) }
                        & (1u64 << signals::SIGKILL) != 0),
        None => (false, false),
    };
    if (!pendiente && !sigkill) || frame < 0x1000 { return; }
    let cs = unsafe { core::ptr::read_unaligned((frame as usize + FRAME_CS) as *const u64) };
    if cs & 3 != 3 { return; }
    if pendiente {
        let v = resolver(frame);
        unsafe { core::ptr::write_unaligned((frame as usize + FRAME_RAX) as *mut u64, v as u64); }
        // Como al salir de una syscall: el manejador corre antes de que el programa
        // vea el -EINTR, y una señal que termina no deja ejecutar nada más. Las de
        // parada (reinicio) se dejan al propio reintento, que sí puede ceder la CPU.
        if v == EINTR {
            let _ = signals::deliver_pending(frame, Some(v as u64));
        }
    }
    // [T-210] El despachador sólo entrega señales si la syscall vuelve por el
    // mismo marco (`new_rsp == 0`). Un proceso que sale de CADA syscall
    // cediendo la CPU (un `sleep(1)` en bucle con otro proceso listo en cada
    // tick) y vuelve siempre por un cambio de contexto no pasaba nunca por
    // ahí: el SIGKILL quedaba pendiente para siempre y el padre, en `waitpid`
    // (TEST 4977 colgada en la CI de T-207). SIGKILL se entrega aquí: no tiene
    // manejador ni marco de usuario que respetar, el proceso termina sin
    // volver a Ring 3. Las demás señales siguen esperando a la siguiente
    // salida de syscall sin cambio de contexto o a un tick en Ring 3.
    if sigkill {
        let _ = signals::deliver_pending(frame, None);
    }
}
