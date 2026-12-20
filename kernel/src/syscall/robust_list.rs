// kernel/src/syscall/robust_list.rs
//
// [2.2.0] Listas robustas de futex (`set_robust_list`), como `exit_robust_list`
// y `handle_futex_death` de Linux (kernel/futex/core.c).
//
// Antes `set_robust_list` sólo guardaba la cabeza: al morir un hilo nadie
// recorría su lista, así que un mutex robusto que tuviera cogido se quedaba
// con el tid del muerto para siempre y sus esperadores dormían sin fin (glibc
// registra una lista en cada hilo; `pthread_mutex_lock` de un mutex robusto
// debería devolver EOWNERDEAD).
//
// Ahora, al morir un hilo (por `exit`, `exit_group`, señal o `execve`), se
// recorre su lista en su propio espacio de direcciones: cada futex cuya palabra
// lleve su tid pasa a FUTEX_OWNER_DIED conservando FUTEX_WAITERS y, si había
// esperadores (y no es PI), se despierta a uno. La operación pendiente
// (`list_op_pending`) se trata igual y además, si su palabra está a 0 (el hilo
// murió antes de cogerlo), despierta a uno. Límite de 2048 entradas
// (ROBUST_LIST_LIMIT) y fin del recorrido al primer fallo de lectura, como
// Linux: una cabeza que apunte a basura no hace nada.
//
// Límite: los futex de Portix van por (CR3, dirección); el despertar llega a
// los hilos del mismo proceso. Entre procesos con memoria compartida la
// palabra sí queda marcada con FUTEX_OWNER_DIED, pero un esperador de otro
// proceso no se despierta (no hay futex compartidos).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
// Documentado en T-224.
#![deny(clippy::undocumented_unsafe_blocks)]
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use crate::mem::paging;
use crate::process;
use super::futex;

pub const FUTEX_WAITERS: u32 = 0x8000_0000;
pub const FUTEX_OWNER_DIED: u32 = 0x4000_0000;
pub const FUTEX_TID_MASK: u32 = 0x3FFF_FFFF;
/// sizeof(struct robust_list_head) en x86-64.
pub const HEAD_SIZE: usize = 24;
const LIMIT: usize = 2048;

/// Futex marcados con FUTEX_OWNER_DIED desde el arranque (diagnóstico).
pub static MARKED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

fn read_u64(dir: usize) -> Option<u64> {
    let mut b = [0u8; 8];
    paging::copy_from_user(&mut b, dir, 8).ok()?;
    Some(u64::from_ne_bytes(b))
}

/// `fetch_robust_entry`: puntero con el bit 0 como marca de futex PI.
fn read_entry(dir: usize) -> Option<(usize, bool)> {
    read_u64(dir).map(|v| ((v & !1) as usize, v & 1 != 0))
}

/// `handle_futex_death`. Devuelve false si hay que dejar de recorrer.
fn die_at(cr3: u64, uaddr: usize, tid: u32, pi: bool, pending: bool) -> bool {
    if uaddr % 4 != 0 { return false; }
    // Escribible (resuelve COW y reservas perezosas) antes de tocarla atómicamente.
    if !paging::is_user_range_writable(uaddr, 4) { return false; }
    // SAFETY: `uaddr` está alineada a 4 y `[uaddr, uaddr + 4)` es de usuario, presente y
    // escribible en el CR3 cargado (comprobado arriba); el cerrojo grande impide que otro
    // hilo la desmapee mientras se usa. `AtomicU32` tiene la representación de `u32`, y el
    // usuario la toca a la vez solo con atómicos (es un futex).
    let a = unsafe { &*(uaddr as *const AtomicU32) };
    loop {
        let v = a.load(SeqCst);
        if pending && !pi && v == 0 {
            { let (kc, ku) = futex::key(cr3, uaddr, false); futex::wake(kc, ku, 1, !0); }
            return true;
        }
        if v & FUTEX_TID_MASK != tid { return true; }
        let new_value = (v & FUTEX_WAITERS) | FUTEX_OWNER_DIED;
        if a.compare_exchange(v, new_value, SeqCst, SeqCst).is_err() { continue; }
        MARKED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        // Los PI también: el esperador de FUTEX_LOCK_PI reintenta y, con el tid
        // a 0, se queda el mutex conservando FUTEX_OWNER_DIED.
        if v & FUTEX_WAITERS != 0 {
            { let (kc, ku) = futex::key(cr3, uaddr, false); futex::wake(kc, ku, 1, !0); }
        }
        return true;
    }
}

/// `exit_robust_list` de la lista `cabeza` del hilo `tid`. Debe llamarse con el
/// espacio de direcciones del hilo cargado (el suyo o el de otro hilo del grupo).
pub fn walk(cr3: u64, head: usize, tid: u64) {
    if head == 0 { return; }
    let tid = (tid as u32) & FUTEX_TID_MASK;
    let (mut entry, mut pi) = match read_entry(head) { Some(e) => e, None => return };
    let desplaz = match read_u64(head + 8) { Some(v) => v as i64, None => return };
    let (pending, pi_pend) = match read_entry(head + 16) { Some(e) => e, None => return };
    let mut remaining_count = LIMIT;
    while entry != head {
        let next_one = read_entry(entry);
        if entry != pending {
            let uaddr = (entry as i64).wrapping_add(desplaz) as usize;
            if !die_at(cr3, uaddr, tid, pi, false) { return; }
        }
        let (s, spi) = match next_one { Some(s) => s, None => return };
        entry = s;
        pi = spi;
        remaining_count -= 1;
        if remaining_count == 0 { break; }
    }
    if pending != 0 {
        let uaddr = (pending as i64).wrapping_add(desplaz) as usize;
        die_at(cr3, uaddr, tid, pi_pend, true);
    }
}

/// Recorre y olvida la lista del proceso/hilo en curso (salida o `execve`).
/// Idempotente: la cabeza queda a 0.
pub fn on_death(p: &mut process::Process) {
    let head = p.robust_list_head;
    if head == 0 { return; }
    p.robust_list_head = 0;
    if p.cr3 == 0 || p.cr3 != paging::read_cr3() { return; }
    walk(p.cr3, head, p.pid);
}

/// Lo mismo para otro hilo `tid` del grupo del llamador (`exit_group`): el
/// espacio de direcciones es compartido, así que se recorre desde aquí.
pub fn on_thread_death(tid: u64) {
    let cr3_actual = paging::read_cr3();
    let data = process::with_process_mut(tid, |t| {
        let c = t.robust_list_head;
        t.robust_list_head = 0;
        (c, t.cr3)
    });
    if let Some((head, cr3)) = data {
        if head != 0 && cr3 == cr3_actual { walk(cr3, head, tid); }
    }
}
