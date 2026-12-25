//! Entrada de las llamadas de Linux: traza, cerrojo grande, llamadas sin cerrojo y salida.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── Linux ABI x86_64 Compatibility Layer (Syscall Translation) ──────────

/// [Señales] Núcleo del traductor de ABI Linux x86_64.
fn linux_syscall_dispatch_core(
    num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64,
    current_rsp: u64,
) -> SyscallResult {
    // [T-004] Traza de syscalls Linux (nr y args) para procesos cuyo nombre
    // empieza por el prefijo indicado: diagnóstico de arranques que rompen
    // (así se encontraron TCGETS de 60 B, RDX≠0 y time(2)). Desactivada por
    // defecto: activar cambiando STRACE_PREFIJO a Some("/usr/bin/...").
    const STRACE_PREFIX: Option<&str> = None;
    let mut trace = false;
    if let Some(prefix) = STRACE_PREFIX {
        if let Some(p) = process::current_process() {
            if p.name_str().starts_with(prefix) {
                trace = true;
                serial::write_str("[STRACE] nr="); serial::write_usize(num as usize);
                serial::write_str(" a1="); serial::write_hex(a1 as usize);
                serial::write_str(" a2="); serial::write_hex(a2 as usize);
                serial::write_str(" a3="); serial::write_hex(a3 as usize);
                serial::write_str("\n");
            }
        }
    }
    // [2.2.0] Sonda de coste 0x5F0D: prólogo y epílogo completos, cuerpo vacío.
    if num == 0x5F0D { return SyscallResult(0, 0); }
    // [2.2.0] Sonda 0x5F0F: coste de un CPUID en el núcleo (a1 = 1: con el XCR0 de antes).
    if num == 0x5F0F { return SyscallResult(crate::arch::fpu::probe_cpuid(a1 == 1), 0); }
    let result = linux_syscall_match(num, a1, a2, a3, a4, a5, current_rsp);
    if trace {
        // [b190] También el valor devuelto (así se ve QUÉ syscall falla, no solo cuál se llamó).
        serial::write_str("[STRACE]   -> "); serial::write_hex(result.0 as usize); serial::write_str("\n");
    }
    result
}

/// [Señales] Envoltorio del traductor Linux: entrega señales pendientes al
/// regresar a Ring 3 (equivalente al `prepare_exit_to_usermode` de Linux).
#[no_mangle]
pub extern "C" fn linux_syscall_dispatch(
    num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64,
    current_rsp: u64,
) -> SyscallResult {
    // [2.2.0] Sonda de coste 0x5F0C (portix-bench syscall): llega a Rust y
    // vuelve sin prólogo ni epílogo.
    if num == 0x5F0C { return SyscallResult(0, 0); }
    // [T-058, RFC-0012 §3] Frontera: un proceso nativo por la puerta de Linux.
    if !abi_gate::check(abi_gate::ABI_LINUX, num) { return SyscallResult(-38i64 as u64, 0); }
    if let Some(r) = try_bkl_free_syscall(num, a1, a2, a3, a4, a5, current_rsp) { return r; }
    // [2.2.0] Reparto del tramo "vida": sólo con /proc/sys/portix/life_profile.
    let life = exec_profile::life_active();
    let t_life0 = if life { exec_profile::tsc() } else { 0 };
    // [Trazador] Trazador de llamadas al sistema (ABI Linux x86_64).
    record_syscall(num, 1);
    // [T-026] Ventana con IF=0 (ABI Linux). Se cierra al salir de la función.
    // [2.2.0] Sin mirar RFLAGS (`pushfq` es microcódigo): sólo se llega aquí
    // desde `syscall_entry`, y SYSCALL siempre entra con IF=0 (FMASK).
    let _if0_window = crate::time::pit::If0Window::open_args(num, 1, a1, a2, a3);
    let t_bkl0 = if life { exec_profile::tsc() } else { 0 };
    let _cgn = crate::arch::bkl::Guard::acquire(); // [T-025 E3d]
    let t_bkl = if life { exec_profile::tsc().wrapping_sub(t_bkl0) } else { 0 };
    crate::system::devsuite::note_linux_call();
    // [MILESTONE2-DEFECT10] Últimos syscalls del proceso (diagnóstico temporal).
    // [2.2.0] Sin el cerrojo de la tabla: son campos del propio proceso.
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
    // que nadie más mueve ni libera mientras corre (ver `current_raw`).
    // Solo se tocan campos de diagnóstico del propio proceso.
    unsafe {
        let p = crate::process::current_raw();
        if !p.is_null() {
            (*p).last_nr3 = (*p).last_nr2;
            (*p).last_nr2 = (*p).last_nr;
            (*p).last_nr = num as u32;
        }
    }
    let tsc_start = crate::system::devsuite::trace_enter();
    if matches!(num, 60 | 231) { exec_profile::enter_exit(crate::arch::percpu::pid_actual()); }
    let rebobinado = mark_rewind_entry(current_rsp); // [T-211]
    let res = linux_syscall_dispatch_core(num, a1, a2, a3, a4, a5, current_rsp);
    mark_rewind_exit(rebobinado, current_rsp, res.1);
    finish_linux_syscall(num, a1, a2, a3, res, current_rsp, (life, t_life0, t_bkl), tsc_start)
}

/// [2.2.0] /proc/sys/portix/bkl_free: las syscalls de `is_bkl_free` y los
/// fallos de página anónimos de un proceso sin hilos
/// (`paging::materialize_anonymous_fast`) corren sin el cerrojo grande del
/// núcleo. Con dos CPU, dos procesos que llaman a `getppid` o llenan memoria
/// se turnaban el cerrojo en cada llamada o página.
pub static BKL_FREE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(true);

/// [2.2.0] Syscalls Linux que no necesitan el cerrojo grande: sólo leen
/// campos del propio proceso (que no se libera mientras corre) o relojes sin
/// estado compartido, y se protegen solas si tocan algo más (la tabla de
/// procesos tiene su propio cerrojo; un fallo de página al copiar al usuario
/// toma el cerrojo grande en su manejador). Quedan fuera los relojes que leen
/// el RTC (puertos del CMOS compartidos) y todo lo que bloquea o planifica.
#[inline]
fn is_bkl_free(num: u64, a1: u64) -> bool {
    match num {
        // getpid, getuid, getgid, geteuid, getegid, getppid, gettid, getcpu
        39 | 102 | 104 | 107 | 108 | 110 | 186 | 309 => true,
        // clock_gettime / clock_getres de los relojes monotónicos (TSC + tick)
        228 | 229 => matches!(a1 as i32, 1 | 4 | 7),
        _ => false,
    }
}

/// [2.2.0] `stat`, `lstat`, `newfstatat` y `statx` relativos al cwd (sin
/// dirfd: `DIRFD_BASE` es global) se intentan sin el cerrojo grande; lo que
/// tendría que esperar aborta el intento y la syscall se repite con él (ver
/// `bkl::attempt_active`). Con dos CPU, `stat` escalaba ×0,87: las dos se
/// turnaban el cerrojo en cada llamada.
/// [2.2.0] También `open`/`openat` de sólo lectura (sin crear ni truncar),
/// `read` (sólo de ficheros del VFS; lo demás aborta) y `close` (sólo de
/// ficheros del VFS sin cerrojos POSIX vivos): un `open` abortado no reserva
/// el fd, un `read` abortado no mueve la posición, un `close` abortado no
/// quita la entrada.
#[inline]
fn is_stat_attempt(num: u64, _a1: u64, a2: u64, a3: u64, a4: u64) -> bool {
    // [T-075] La base del `dirfd` es por proceso (`Process.dirfd_base`), así que
    // `openat`/`newfstatat`/`readlinkat` relativos a un dirfd real ya no atan
    // ningún cerrojo compartido: se admiten con AT_FDCWD o con dirfd válido.
    // O_NOCTTY, O_NONBLOCK, O_LARGEFILE, O_DIRECTORY, O_NOFOLLOW, O_NOATIME, O_CLOEXEC.
    const OPEN_READ: u32 = 0x100 | 0x800 | 0x8000 | 0x10000 | 0x20000 | 0x40000 | 0x80000;
    match num {
        0 | 3 => !serial::trace_enabled(),
        2 => (a2 as u32 & !OPEN_READ) == 0 && !serial::trace_enabled(),
        257 => (a3 as u32 & !OPEN_READ) == 0 && !serial::trace_enabled(),
        4 | 6 => true,
        // AT_SYMLINK_NOFOLLOW y AT_NO_AUTOMOUNT (0x800); AT_EMPTY_PATH no (fstat).
        262 => (a4 as i32 & !(AT_SYMLINK_NOFOLLOW | 0x800)) == 0,
        332 => (a3 as i32 & !(AT_SYMLINK_NOFOLLOW | 0x800)) == 0,
        _ => false,
    }
}

/// [2.2.0] ¿Hay algo que hacer al volver a Ring 3 que pida el cerrojo
/// grande? (señal entregable, retiro por exec, proceso detenido, rodaja
/// agotada, fuera de su máscara de afinidad o volcado de ext2 vencido). Si
/// no, una syscall de `is_bkl_free` vuelve sin tomarlo. Lecturas sueltas:
/// lo que otra CPU marque un instante después se ve en la siguiente vuelta,
/// igual que si hubiera llegado justo después de esta comprobación.
#[inline]
fn return_work_pending() -> bool {
    if crate::drivers::storage::vfs::flush_due() { return true; }
    if crate::arch::percpu::actual().replanificar.load(core::sync::atomic::Ordering::Relaxed) { return true; }
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
    // que nadie más mueve ni libera mientras corre (ver `current_raw`). Solo se leen campos.
    unsafe {
        let cur = crate::process::current_raw();
        if cur.is_null() { return true; }
        if (*cur).state != crate::process::ProcessState::Running { return true; }
        let pending = core::ptr::read_volatile(core::ptr::addr_of!((*cur).sig_pending));
        let blocked = core::ptr::read_volatile(core::ptr::addr_of!((*cur).sig_blocked));
        if pending & !blocked & !1u64 != 0 { return true; }
        if crate::process::scheduler::outside_its_mask(cur) { return true; }
        let strict = crate::process::scheduler::current_strict();
        if strict.is_null() || core::ptr::read_volatile(core::ptr::addr_of!((*strict).exec_retiring)) { return true; }
    }
    false
}

/// [2.2.0] Camino sin el cerrojo grande (ver `is_bkl_free`). Sin trazador de
/// syscalls ni perfil de la vida (los dos los anota el camino normal).
#[inline]
fn try_bkl_free_syscall(num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, current_rsp: u64) -> Option<SyscallResult> {
    let attempt = !is_bkl_free(num, a1) && is_stat_attempt(num, a1, a2, a3, a4);
    if !(attempt || is_bkl_free(num, a1))
        || !BKL_FREE.load(core::sync::atomic::Ordering::Relaxed)
        || crate::system::devsuite::TRACE_ENABLED.load(core::sync::atomic::Ordering::Relaxed)
        || exec_profile::life_active()
    {
        return None;
    }
    let _if0_window = crate::time::pit::If0Window::open_args(num, 1, a1, a2, a3);
    let res = if attempt {
        // Proceso sin hilos: nadie más puede desmapear sus búferes mientras la
        // syscall los copia con IF=0 (un `munmap` de otro hilo esperaría el
        // acuse de TLB de esta CPU mientras ella escribe en el marco viejo).
        // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
        // que nadie más mueve ni libera mientras corre (ver `current_raw`). Solo se leen campos.
        let only = unsafe {
            let cur = crate::process::current_raw();
            !cur.is_null() && !(*cur).is_thread && (*cur).shared_cr3 != (*cur).cr3
        };
        if !only { return None; }
        crate::arch::bkl::start_attempt();
        let r = linux_syscall_match(num, a1, a2, a3, a4, a5, current_rsp);
        // Abortado: se descarta y se repite entera por el camino normal.
        if !crate::arch::bkl::finish_attempt() { return None; }
        Some(r)
    } else {
        None
    };
    record_syscall(num, 1);
    crate::system::devsuite::note_linux_call();
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
    // que nadie más mueve ni libera mientras corre (ver `current_raw`).
    // Solo se tocan campos de diagnóstico del propio proceso.
    unsafe {
        let p = crate::process::current_raw();
        if !p.is_null() {
            (*p).last_nr3 = (*p).last_nr2;
            (*p).last_nr2 = (*p).last_nr;
            (*p).last_nr = num as u32;
        }
    }
    let res = match res { Some(r) => r, None => linux_syscall_match(num, a1, a2, a3, 0, 0, current_rsp) };
    if !return_work_pending() {
        record_syscall(num, 2);
        return Some(res);
    }
    // Hay trabajo al volver: el mismo epílogo que el camino normal, con el cerrojo.
    let _cgn = crate::arch::bkl::Guard::acquire();
    Some(finish_linux_syscall(num, a1, a2, a3, res, current_rsp, (false, 0, 0), (0, 0)))
}

/// Epílogo de una syscall Linux: traza, señales, trabajos detenidos, volcado
/// diferido, afinidad y rodaja, con el cerrojo grande tomado.
fn finish_linux_syscall(
    num: u64, a1: u64, a2: u64, a3: u64, res: SyscallResult, current_rsp: u64,
    (life, t_life0, t_bkl): (bool, u64, u64), tsc_start: (u64, u64),
) -> SyscallResult {
    crate::system::devsuite::trace_exit(tsc_start, num, a1, res.0 as i64, false);
    // ABI Linux x86_64: 59 execve, 60 exit, 231 exit_group, 322 execveat
    let no_return = matches!(num, 59 | 60 | 231 | 322);
    if life && !no_return {
        exec_profile::syscall_in_life(crate::arch::percpu::pid_actual(), num,
                                     exec_profile::tsc().wrapping_sub(t_life0), t_bkl);
    }
    if res.1 == 0 && !no_return {
        let _ = crate::process::signals::deliver_pending(current_rsp, Some(res.0));
        // [CONTROL DE TRABAJOS] Mismo tratamiento de `Stopped` que en la ABI
        // nativa: un binario Linux detenido por SIGTSTP no vuelve a Ring 3.
        if crate::process::current_is_stopped() {
            let next = park_stopped_current();
            if next != 0 { return SyscallResult(res.0, next); }
        }
        // [2.2.0] Punto seguro: si un tick dentro de esta syscall agotó la
        // rodaja, se cede aquí la CPU (el resultado ya va en el frame saliente).
        // [2.2.0] Volcado diferido de ext2 vencido (barato si no hay nada).
        crate::drivers::storage::vfs::flush_if_due();
        // [2.2.0] Fuera de su máscara de afinidad: deja esta CPU ya.
        let sw = crate::process::scheduler::migrate_if_outside_mask(current_rsp, saved_cs_from_rsp(current_rsp), res.0 as u64);
        if sw != 0 { record_syscall(num, 2); return SyscallResult(res.0, sw); }
        let sw = crate::process::yield_if_slice_spent(current_rsp, saved_cs_from_rsp(current_rsp));
        if sw != 0 { record_syscall(num, 2); return SyscallResult(res.0, sw); }
    }
    record_syscall(num, 2);
    // [MILESTONE2-DEFECT8] Traza temporal: cualquier -EAGAIN que salga del núcleo
    // por la ABI Linux, con pid, número de syscall y argumentos.
    if res.0 as i64 == -11 {
        serial::write_str("[EAGAIN] nr=");
        serial::write_usize(num as usize);
        serial::write_str(" pid=");
        serial::write_usize(crate::process::current_pid() as usize);
        serial::write_str(" a1=");
        serial::write_hex(a1 as usize);
        serial::write_str(" a2=");
        serial::write_hex(a2 as usize);
        serial::write_str(" a3=");
        serial::write_hex(a3 as usize);
        serial::write_str("\n");
    }
    if res.0 as i64 == -14 {
        // [E3d] diagnóstico: EFAULT con PID, CPU y número de syscall Linux
        serial::write_str("[EFAULT] nr=");
        serial::write_usize(num as usize);
        serial::write_str(" pid=");
        serial::write_usize(crate::process::current_pid() as usize);
        serial::write_str(" cpu=");
        serial::write_usize(crate::arch::percpu::current_index());
        serial::write_str(" a1=");
        serial::write_hex(a1 as usize);
        serial::write_str(" a2=");
        serial::write_hex(a2 as usize);
        serial::write_str("\n");
    }
    res
}
