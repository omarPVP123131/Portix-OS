// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
// Documentado en T-224.
#![deny(clippy::undocumented_unsafe_blocks)]

// Disposable-image hook: inject a retirement timeout, never in production.
#[cfg(portix_tlb_fault_test)]
static T033_RETIRE_TIMEOUT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

extern crate alloc;
use crate::drivers::serial;
use crate::drivers::storage::vfs;
use crate::mem::paging::{self, PAGE_SIZE};
use crate::process::{self, FdEntry, FdType};
use crate::drivers::input::keyboard::{KeyboardState, Key};
use crate::arch::Spinlock;
use crate::arch::isr_handlers::{pop_ring3_scancode, set_stdin_blocked, clear_stdin_blocked};

fn alloc_page() -> Option<usize> {
    // [Fase B.4] brk/mmap: asignador de marcos físicos (alias alto), no montículo.
    paging::asignar_marco_usuario()
}

fn verify_user_buffer(buf: usize, len: usize) -> bool {
    // [CICLO 50 / T1c] `read(fd, NULL, 0)` / `write(fd, NULL, 0)` son válidos en
    // Linux (devuelven 0 sin tocar el puntero): tcc/musl los emiten. Sólo se
    // valida el puntero cuando hay bytes que transferir.
    if len == 0 { return true; }
    if buf < 0x1000 { return false; }
    if buf >= crate::process::USER_STACK_TOP { return false; }
    match buf.checked_add(len) {
        Some(e) => e <= crate::process::USER_STACK_TOP,
        None => false,
    }
}

fn verify_user_string(ptr: usize, max_len: usize) -> bool {
    if ptr < 0x1000 { return false; }
    if ptr >= crate::process::USER_STACK_TOP { return false; }
    if max_len == 0 { return false; }
    // [CICLO 49 / T1] Sólo se exige que el PRIMER byte sea de usuario: la
    // longitud real la decide el NUL (copy_cstr_from_user valida cada página).
    true
}


pub mod numbers;
pub mod types;
pub mod futex;
pub mod cerrojos;
pub mod sueno;
pub mod numa;
pub mod robusta;
pub mod syslog;
pub mod pkeys;
pub mod raiz;
pub mod vm_remoto;
pub mod acceso_proceso;
pub mod montaje;
pub mod xattr;
use xattr::{
    sys_fgetxattr, sys_flistxattr, sys_fremovexattr, sys_fsetxattr, sys_getxattr, sys_lgetxattr,
    sys_listxattr, sys_llistxattr, sys_lremovexattr, sys_lsetxattr, sys_removexattr, sys_setxattr,
};

pub use numbers::*;
pub use types::*;

// Partido por familias en T-076: la capa de Linux en `linux/`, lo propio de la ABI nativa
// en `portix/` y la parte común en un fichero por familia. Se reexportan enteros: las rutas
// `crate::syscall::…` no cambian.
mod linux;
mod portix;
mod attrs;
mod console_input;
mod dir;
mod drm;
mod epoll;
mod exec;
mod exit;
mod fd;
mod file_io;
mod futex_calls;
mod identity;
mod ioctl;
mod limits;
mod links;
mod memory;
mod mmap;
mod mqueue;
mod notify;
mod open;
mod path;
mod permissions;
mod poll;
mod ptrace;
mod read;
mod sched;
mod signal;
mod socket;
mod socket_io;
mod splice;
mod stat;
mod statfs;
mod task;
mod time;
mod write;
pub mod perfil_exec;

pub use linux::*;
pub use portix::*;
use attrs::*;
pub use console_input::*;
use dir::*;
use drm::*;
use epoll::*;
use exec::*;
use exit::*;
pub use fd::*;
use file_io::*;
use futex_calls::*;
use identity::*;
use ioctl::*;
use limits::*;
use links::*;
use memory::*;
pub use mmap::*;
use mqueue::*;
use notify::*;
pub(crate) use open::*;
use path::*;
use permissions::*;
use poll::*;
pub use ptrace::*;
use read::*;
pub use sched::*;
use signal::*;
use socket::*;
use socket_io::*;
use splice::*;
pub(crate) use stat::*;
use statfs::*;
pub use task::*;
use time::*;
use write::*;


// ─────────────────────────────────────────────────────────────────────────────
//  [Señales] Entrega de señales en el retorno de syscall
// ─────────────────────────────────────────────────────────────────────────────
/// Syscalls que no regresan al contexto de usuario invocado (el frame de
/// Ring 3 desaparece), por lo que no admiten entrega de señales en el retorno.
fn syscall_has_no_user_return(num: u64) -> bool {
    num == SYS_EXIT || num == SYS_EXECVE || num == SYS_EXECVEAT
}

/// [T-025 E3d] Última syscall por CPU (número | fase<<32; fase 1 = dentro, 2 = salió),
/// para el volcado de diagnóstico `^]` (`process::smp_dump`).
/// [2.2.0] Una línea de caché por CPU: se escribe dos veces por syscall y,
/// en un array plano, la de la CPU 0 y la de la 1 compartían línea.
#[repr(align(64))]
struct UltimaSyscall(core::sync::atomic::AtomicU64);
static ULTIMA_SYSCALL: [UltimaSyscall; crate::arch::percpu::MAX_CPUS] =
    [const { UltimaSyscall(core::sync::atomic::AtomicU64::new(0)) }; crate::arch::percpu::MAX_CPUS];
#[inline]
fn anotar_syscall(num: u64, fase: u64) {
    let i = crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1);
    ULTIMA_SYSCALL[i].0.store((num & 0xFFFF_FFFF) | (fase << 32), core::sync::atomic::Ordering::Relaxed);
}
pub fn ultima_syscall(cpu: usize) -> (u32, u32) {
    let v = ULTIMA_SYSCALL[cpu.min(crate::arch::percpu::MAX_CPUS - 1)].0.load(core::sync::atomic::Ordering::Relaxed);
    (v as u32, (v >> 32) as u32)
}

/// [CONTROL DE TRABAJOS] El proceso en curso quedó detenido al salir de una
/// syscall: no puede volver a Ring 3. Cede la CPU (devuelve el `kernel_rsp` del
/// siguiente, sin retomar el cerrojo grande) o, si no hay nadie listo, espera en
/// `hlt` hasta que SIGCONT/SIGKILL lo saque de `Stopped` y devuelve 0.
/// [T-224] Antes el mismo bucle estaba copiado en la ABI nativa y en la Linux.
fn park_stopped_current() -> u64 {
    let d_cgn = crate::arch::bkl::soltar_todo(); // [E3d] no retener el cerrojo detenido
    loop {
        let next = crate::process::switch_away();
        if next != 0 { return next; }
        // SAFETY: ring 0 con IF=0 y sin cerrojos (`soltar_todo`): se espera una
        // interrupción y se vuelve con IF=0, como estaba.
        unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); }
        if !crate::process::current_is_stopped() { break; }
    }
    crate::arch::bkl::retomar(d_cgn);
    // [2.2.0] Reanudado sin cambio de contexto: DR del trazador.
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de
    // esta CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`).
    unsafe {
        let cur = crate::process::current_raw();
        if !cur.is_null() {
            (*cur).state = crate::process::ProcessState::Running;
            crate::arch::debug_regs::apply_for(&*cur);
        }
    }
    0
}

/// El proceso en curso sigue en esta CPU tras una espera (o tras decidir no
/// esperar): vuelve a `Running` y deja de estar en una espera interrumpible.
/// [T-224] Antes eran siete copias de la misma escritura con su `unsafe`.
fn resume_current_running() {
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de
    // esta CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`).
    unsafe {
        let cur = crate::process::current_raw();
        if !cur.is_null() {
            (*cur).state = crate::process::ProcessState::Running;
            (*cur).interruptible_wait = crate::process::WAIT_NONE;
        }
    }
}

/// El proceso en curso da por agotada su rodaja (cede la CPU en el próximo
/// punto de planificación). [T-224] Antes, tres copias con su `unsafe`.
fn exhaust_current_slice() {
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de
    // esta CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`).
    unsafe {
        let cur = crate::process::current_raw();
        if !cur.is_null() { (*cur).ticks_used = crate::process::TIME_SLICE; }
    }
}

/// Abandona la syscall por la salida del proceso en curso (`process_exit_trampoline`:
/// recoge el código de `exit_code`, lo deja Zombie y cambia de proceso). No vuelve.
/// [T-224] Antes, tres copias de `unsafe { ring3_exit_trampoline() }`.
fn exit_via_trampoline() -> ! {
    // SAFETY: `ring3_exit_trampoline` (arch/isr.asm) alinea la pila y llama a
    // `process_exit_trampoline`, que no vuelve; no lee nada de quien llama. Los
    // llamadores ya dejaron `exit_code` y cerraron lo que les toca.
    unsafe { ring3_exit_trampoline(); }
    unreachable!()
}

/// Barrido del despertador (`wake_blocked`) desde una espera activa con `hlt`.
/// [T-224] Antes, cuatro copias con su `unsafe`.
fn wake_sleepers() {
    // SAFETY: `wake_blocked` no pide nada a quien llama: toma la tabla con `try_lock`
    // (si está ocupada se salta el barrido) y solo cambia ranuras bajo esa guarda.
    unsafe { process::wake_blocked(); }
}

/// [T-211] Proceso y RIP del marco al entrar en la syscall.
#[inline(always)]
fn marca_rebobinado_entrada(current_rsp: u64) -> (*mut crate::process::Process, u64) {
    if current_rsp < 0x1000 { return (core::ptr::null_mut(), 0); }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa el
    // despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
    // `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    // `current_rsp >= 0x1000` se comprueba arriba.
    let rip = unsafe { core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_RIP) as *const u64) };
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se devuelve tal cual y
    // `marca_rebobinado_salida` lo comprueba.
    let cur = unsafe { crate::process::current_raw() };
    clear_eintr_restart(cur);
    (cur, rip)
}

/// [T-254] La syscall rebobinada se está repitiendo (o el proceso hace otra):
/// la marca de `esperar_senal` ya no describe su marco.
#[inline(always)]
fn clear_eintr_restart(cur: *mut crate::process::Process) {
    if cur.is_null() { return; }
    // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
    // CPU (ver `current_raw`); sólo este proceso, mientras corre, escribe este campo.
    unsafe { (*cur).eintr_restart_rip = 0; }
}

/// [T-211] Si la syscall cede la CPU (`new_rsp != 0`), anota en el proceso que
/// la llamó si dejó el RIP rebobinado a la instrucción de syscall: al volver se
/// repetirá y será ella la que vea la señal y decida `EINTR` o reinicio, así
/// que `reanudar_en_usuario` no debe entregar nada en ese marco (salvo
/// SIGKILL). Se escribe antes de que el stub cambie de pila: el proceso aún no
/// puede correr en otra CPU (`defer_release`).
#[inline(always)]
fn marca_rebobinado_salida((cur, rip0): (*mut crate::process::Process, u64), current_rsp: u64, new_rsp: u64) {
    if new_rsp == 0 || cur.is_null() || current_rsp < 0x1000 { return; }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa el
    // despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
    // `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    // `current_rsp >= 0x1000` se comprueba arriba.
    let rip = unsafe { core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_RIP) as *const u64) };
    // SAFETY: `cur` viene de `marca_rebobinado_entrada` de esta misma syscall, no es null
    // (comprobado arriba) y es la ranura del proceso en curso de esta CPU (ver `current_raw`).
    unsafe { (*cur).sys_rebobinada = rip == rip0.wrapping_sub(2); }
}

