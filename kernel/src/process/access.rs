//! Acceso a la tabla: ranura y pid nuevos, proceso actual, instantáneas y registros.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

pub(super) fn alloc_slot_and_pid() -> Option<(usize, u64)> {
    // [T-075] Intento directo; si no hay ranura en gracia, esperar la gracia
    // EN LÍNEA (synchronize_rcu del RFC-0008): el camino de fork es contexto
    // de proceso (nunca IRQ), así que puede publicar sus reservas, avisar a
    // las CPU rezagadas (IPI 0xF4) y ceder la CPU hasta que la escalera de
    // generaciones las cubra. Sin esto, con KVM los forks llegan entre dos
    // ticks y la tabla de ~60 ranuras se agota (EAGAIN en masa: la CI midió
    // failures_fork=119/200 en el banco forkexec_true y sondas de IPC/ptrace
    // con forks fallidos).
    let mut tries = 0usize;
    loop {
        if let Some(r) = try_alloc_slot_and_pid() { return Some(r); }
        if tries >= GRACE_TRIES { return None; }
        tries += 1;
        crate::sync::generations::rest_point();
        let gen = crate::sync::generations::current_generation();
        crate::sync::generations::notify_lagging(gen);
        crate::process::scheduler::yield_cpu();
    }
}

/// Intentos de espera de gracia en `alloc_slot_and_pid`: cada vuelta publica,
/// avisa y cede; con las IPI publicando en el acto, en la práctica sobra una.
const GRACE_TRIES: usize = 32;

fn try_alloc_slot_and_pid() -> Option<(usize, u64)> {
    let mut guard = PROCESS_TABLE.lock();
    let slot = guard.find_slot()?;
    let pid = guard.alloc_pid()?;
    // [T-017]/[T-020] las ranuras se reutilizan: estos contadores/banderas no
    // los pone nadie al crear el proceso.
    // SAFETY: `slot` es una ranura válida de la tabla y `as_mut_ptr()` apunta a
    // un Process inicializado; escribir los campos de la ranura nueva (y el
    // reset de `dev_grant_n` de T-139) no crea referencias compartidas.
    unsafe {
        let pp = guard.processes[slot].as_mut_ptr();
        (*pp).exit_alone = false;
        (*pp).exec_retiring = false;
        (*pp).exec_parked = false;
        (*pp).retire_claiming = false;
        (*pp).exec_transaction = 0;
        (*pp).exception_signals = 0;
        // [T-139] Las concesiones no se heredan ni sobreviven a la ranura:
        // cada proceso nuevo arranca sin ninguna (la concesión va al pid).
        (*pp).dev_grant_n = 0;
        // [T-075] Ranura nueva: sin retiro pendiente.
        (*pp).retire_gen = 0;
        (*pp).dirfd_base_len = 0; // [T-075] base de dirfd por proceso, vacía
    }
    Some((slot, pid))
}

pub fn current_process() -> Option<&'static mut Process> {
    // [2.2.0] El proceso de ESTA CPU, sin el cerrojo de la tabla: la misma
    // búsqueda por la pista por CPU que hace `current_process_ref` (y
    // `current_raw`, que ya la hacía sin cerrojo: las ranuras son estáticas y
    // el proceso actual de un núcleo no lo mueve nadie más). El cerrojo sólo
    // protegía la búsqueda —la referencia devuelta vive más que él— y costaba
    // un `lock cmpxchg` en cada una de las ~170 llamadas (varias por `stat`).
    let pid = crate::arch::percpu::pid_actual();
    if pid != 0 {
        let p = unsafe { scheduler::find_by_current_pid(pid) };
        if !p.is_null() { return Some(unsafe { &mut *p }); }
    }
    PROCESS_TABLE.lock().current_process_ref()
}

pub fn current_pid() -> u64 {
    let pid = crate::arch::percpu::pid_actual();
    if pid != 0 && !unsafe { scheduler::find_by_current_pid(pid) }.is_null() { return pid; }
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.pid).unwrap_or(0)
}

pub fn get_process_snapshot(pid: u64) -> Option<ProcessSnapshot> {
    // [2.2.0] RSS real: páginas presentes del espacio del proceso (antes se
    // publicaba vmsize/4). El recorrido va fuera de la tabla de procesos.
    let mut snap = snapshot_without_rss(pid)?;
    let cr3 = with_process(pid, |p| p.cr3).unwrap_or(0);
    snap.rss_pages = resident_pages(cr3);
    Some(snap)
}

fn snapshot_without_rss(pid: u64) -> Option<ProcessSnapshot> {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                let vmsize = (proc.program_break.saturating_sub(PROGRAM_BREAK_BASE) + 
                              proc.mmap_base.saturating_sub(MMAP_BASE) + 
                              USER_STACK_SIZE) / 1024;
                return Some(ProcessSnapshot {
                    pid: proc.pid,
                    ppid: proc.ppid,
                    state: proc.state,
                    name: proc.name,
                    name_len: proc.name_len,
                    uid: proc.uid,
                    gid: proc.gid,
                    ticks_used: proc.ticks_used,
                    exit_code: proc.exit_code,
                    // [T-207] Un Zombie ya no tiene espacio: 0, como Linux.
                    vmsize_kb: if proc.state == ProcessState::Zombie && proc.cr3 == 0 { 0 } else { (vmsize.max(64)) as u64 },
                    maxrss_pag: proc.maxrss_pag,
                    rss_at_death: proc.rss_at_death,
                    freed_on_exit: proc.freed_on_exit,
                    without_mm: proc.cr3 == 0,
                    cpu_ticks: proc.utime + proc.stime,
                    utime: proc.utime,
                    stime: proc.stime,
                    rss_pages: 0,
                    ev: proc.ev,
                });
            }
        }
    }
    None
}

pub fn get_all_active_pids() -> alloc::vec::Vec<u64> {
    let mut pids = alloc::vec::Vec::new();
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.state != ProcessState::Dead {
                pids.push(proc.pid);
            }
        }
    }
    pids
}

/// [CIERRE B-3] Registra el fin de la imagen ELF del proceso `pid`.
/// [CICLO 49] Ventana virtual que ocupa la imagen ELF de un proceso a partir
/// de su `image_end`: programas nativos de Portix (0x20000000..), binarios
/// no-PIE de distribución (0x400000..) o PIE (`elf::PIE_LOAD_BASE`..).
pub fn image_window(image_end: usize) -> (usize, usize) {
    let pie = crate::elf::PIE_LOAD_BASE as usize;
    if image_end > 0 && image_end < 0x2000_0000 {
        (0x20_0000, image_end)
    } else if image_end >= pie {
        (pie, image_end)
    } else {
        (0x2000_0000, 0x2100_0000usize.max(image_end))
    }
}

/// [Fase B.4] Parte de la ventana baja (0x200000–0x20000000) que NO ocupa la
/// imagen: ahí viven los `MAP_FIXED` del proceso (p. ej. 0x2000000). La imagen
/// se excluye porque sus marcos los gobierna el conteo de referencias.
pub fn low_window_free(image_end: usize) -> (usize, usize) {
    let (ii, fi) = image_window(image_end);
    let lo = if ii == 0x20_0000 { (fi + PAGE_SIZE - 1) & !(PAGE_SIZE - 1) } else { 0x20_0000 };
    (lo, paging::LOW_WINDOW_END)
}

pub fn set_process_image_end(pid: u64, end: usize) {
    let mut ptab = PROCESS_TABLE.lock();
    for p in &mut ptab.processes {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid { proc.image_end = end; break; }
        }
    }
}

pub fn set_process_tls(pid: u64, tls: u64) {
    let mut ptab = PROCESS_TABLE.lock();
    for p in &mut ptab.processes {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid {
                proc.fs_base = tls;
                break;
            }
        }
    }
}

pub fn get_process_regs(pid: u64) -> Option<UserRegs> {
    // [CICLO v6.x] Los registros que interesan a un depurador son los del
    // FRAME vivo (el que el `iretq` va a restaurar), no la copia estática del
    // PCB: un proceso detenido en un breakpoint tiene su RIP/RSP/EFLAGS reales
    // en el tope de su kernel stack. Se leen de ahí.
    let mut regs = None;
    let frame = {
        let ptab = PROCESS_TABLE.lock();
        let mut f = None;
        for p in &ptab.processes {
            unsafe {
                let proc = &*p.as_ptr();
                if proc.pid == pid && proc.state != ProcessState::Dead {
                    let mut r = proc.regs;
                    r.rip = proc.user_rip;
                    r.rsp = proc.user_rsp;
                    r.fs_base = proc.fs_base;
                    regs = Some(r);
                    let krsp = proc.kernel_rsp;
                    if krsp >= 0x1000 {
                        f = Some(krsp);
                    }
                    break;
                }
            }
        }
        f
    };
    if let (Some(r), Some(base)) = (regs.as_mut(), frame) {
        unsafe {
            use crate::process::signals::*;
            let rd = |off: usize| core::ptr::read_unaligned((base + off as u64) as *const u64);
            let rip = rd(FRAME_RIP);
            let rsp = rd(FRAME_RSP);
            let cs = rd(FRAME_CS);
            // Sólo se adopta el frame si es de Ring 3 (el proceso está detenido
            // o en el CPU ejecutando código de usuario).
            if (cs & 3) == 3 && rip >= 0x1000 {
                r.rip = rip;
                r.rsp = rsp;
                r.cs = cs;
                r.ss = rd(FRAME_SS);
                r.eflags = rd(FRAME_RFLAGS);
                r.rax = rd(FRAME_RAX);
                r.rcx = rd(FRAME_RCX);
                r.rdx = rd(FRAME_RDX);
                r.rsi = rd(FRAME_RSI);
                r.rdi = rd(FRAME_RDI);
                r.r8 = rd(FRAME_R8);
                r.r9 = rd(FRAME_R9);
                r.r10 = rd(FRAME_R10);
                r.r11 = rd(FRAME_R11);
                r.rbx = rd(FRAME_RBX);
                r.rbp = rd(FRAME_RBP);
                r.r12 = rd(FRAME_R12);
                r.r13 = rd(FRAME_R13);
                r.r14 = rd(FRAME_R14);
                r.r15 = rd(FRAME_R15);
            }
        }
    }
    regs
}

pub fn set_process_regs(pid: u64, regs: &UserRegs) -> bool {
    // [CICLO v6.x] Simétrico a `get_process_regs`: los registros de un proceso
    // DEPURADO viven en el frame IRET que el `iretq` restaurará. Escribirlos
    // sólo en la copia del PCB era inútil para un trazador, y es precisamente
    // lo que permite la maniobra clásica del depurador: al retirar el byte
    // 0xCC de un breakpoint hay que REBOBINAR el RIP a la dirección del
    // breakpoint (si no, el objetivo reanudaría en medio de la instrucción,
    // perdiendo su prefijo REX.W: `48 83 ec 18` se convertiría en `83 ec 18`
    // = `sub esp,0x18`, que anula la mitad alta de RSP y hace caer al proceso).
    // El marco VIVO sólo se escribe para OTRO proceso: si el llamador se
    // modifica a sí mismo, escribir su frame de syscall en curso haría que el
    // `iretq` lo devolviera a un punto anterior de su propio código (un
    // `GETREGS`+`SETREGS` sobre sí mismo se convertiría en un bucle infinito).
    // Es la misma restricción que aplica Linux: un proceso no se depura a sí
    // mismo; para eso existe `PTRACE_TRACEME` y un trazador distinto.
    let es_actual = crate::arch::percpu::pid_actual() == pid;
    let frame = {
        let mut ptab = PROCESS_TABLE.lock();
        let mut f = None;
        let mut found = false;
        for p in ptab.processes.iter_mut() {
            unsafe {
                let proc = &mut *p.as_mut_ptr();
                if proc.pid == pid && proc.state != ProcessState::Dead {
                    proc.regs = *regs;
                    proc.user_rip = regs.rip;
                    proc.user_rsp = regs.rsp;
                    proc.fs_base = regs.fs_base;
                    let krsp = proc.kernel_rsp;
                    if !es_actual && krsp >= 0x1000 {
                        f = Some(krsp);
                    }
                    found = true;
                    break;
                }
            }
        }
        if !found { return false; }
        f
    };
    if let Some(base) = frame {
        unsafe {
            use crate::process::signals::*;
            let rd = |off: usize| core::ptr::read_unaligned((base + off as u64) as *const u64);
            let wr = |off: usize, v: u64| core::ptr::write_unaligned((base + off as u64) as *mut u64, v);
            let cs = rd(FRAME_CS);
            let rip = rd(FRAME_RIP);
            // Sólo se escribe si el frame es de Ring 3 (proceso detenido en una
            // excepción o en el CPU ejecutando código de usuario).
            if (cs & 3) == 3 && rip >= 0x1000 {
                wr(FRAME_RIP, regs.rip);
                wr(FRAME_RSP, regs.rsp);
                wr(FRAME_RFLAGS, regs.eflags);
                wr(FRAME_RAX, regs.rax);
                wr(FRAME_RCX, regs.rcx);
                wr(FRAME_RDX, regs.rdx);
                wr(FRAME_RSI, regs.rsi);
                wr(FRAME_RDI, regs.rdi);
                wr(FRAME_R8, regs.r8);
                wr(FRAME_R9, regs.r9);
                wr(FRAME_R10, regs.r10);
                wr(FRAME_R11, regs.r11);
                wr(FRAME_RBX, regs.rbx);
                wr(FRAME_RBP, regs.rbp);
                wr(FRAME_R12, regs.r12);
                wr(FRAME_R13, regs.r13);
                wr(FRAME_R14, regs.r14);
                wr(FRAME_R15, regs.r15);
            }
        }
    }
    true
}
