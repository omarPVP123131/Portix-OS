//! fork: copia del proceso y de su espacio de direcciones.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

pub fn process_fork(parent_rsp: u64) -> Option<u64> {
    process_fork_with_stack(parent_rsp, 0, 0, 0, None)
}

/// Los TID de `clone` se inicializan en el espacio correspondiente ANTES de
/// publicar el hijo como Ready. `tls` es Some incluso si CLONE_SETTLS pide 0.
pub fn process_fork_with_stack(parent_rsp: u64, child_stack: usize,
                               set_child_tid: usize, clear_child_tid: usize,
                               tls: Option<u64>) -> Option<u64> {
    // [2.2.0] /proc/exec_profile: ciclos de los forks completados.
    let t0 = crate::syscall::exec_profile::tsc();
    let r = process_fork_with_stack_inner(parent_rsp, child_stack, set_child_tid, clear_child_tid, tls);
    if let Some(child) = r {
        crate::syscall::exec_profile::bucket(None, child, Some(&crate::syscall::exec_profile::FORK_MARK));
        crate::syscall::exec_profile::add(&crate::syscall::exec_profile::FORKS, 1);
        crate::syscall::exec_profile::add(&crate::syscall::exec_profile::FORK_CYCLES, crate::syscall::exec_profile::tsc().wrapping_sub(t0));
    }
    r
}

fn process_fork_with_stack_inner(parent_rsp: u64, child_stack: usize,
                                   set_child_tid: usize, clear_child_tid: usize,
                                   tls: Option<u64>) -> Option<u64> {
    let parent_ptr = unsafe { current_raw() };
    if parent_ptr.is_null() { return None; }
    let parent = unsafe { &*parent_ptr };
    // [T-005] Si quien bifurca es un hilo, el estado del espacio de direcciones
    // (brk, mmap, imagen, pila de usuario) vive en su líder.
    let mem: &Process = unsafe { &*leader_raw(parent_ptr) };

    let (slot, child_pid) = alloc_slot_and_pid()?;

    // [T-251] Pila de núcleo con página de guarda (process/kernel_stack.rs).
    let kernel_stack = kernel_stack::allocate()?;
    let ks_base = kernel_stack.base;
    let ks_top = kernel_stack.top;

    // [Fase B.4] pila de usuario: marcos físicos contiguos del asignador de marcos
    let us_base = paging::allocate_user_frames_contiguous(USER_STACK_SIZE / PAGE_SIZE)?;

    unsafe {
        core::ptr::copy_nonoverlapping(
            mem.user_stack_phys as *const u8,
            us_base as *mut u8,
            USER_STACK_SIZE,
        );
    }

    let child_cr3 = paging::new_address_space()?;

    let us_vaddr = USER_STACK_TOP - USER_STACK_SIZE;
    for i in 0..(USER_STACK_SIZE / PAGE_SIZE) {
        if paging::map_page_user(child_cr3, us_vaddr + i * PAGE_SIZE, us_base + i * PAGE_SIZE).is_err() {
            return None;
        }
    }

    // Map user ELF text and data pages con Copy-On-Write real
    // [CICLO 49 / T1] La imagen no siempre vive en 0x20000000: un binario
    // estático de distro (no-PIE) se carga en 0x400000 y un PIE en
    // PIE_LOAD_BASE. Antes el hijo del fork salía SIN esas páginas y moría
    // con #PF al ejecutar su primera instrucción (CR2 == RIP).
    let (img_ini, img_end) = image_window(mem.image_end);
    let mut v = img_ini;
    while v < img_end {
        if let Some((paddr, flags)) = paging::translate(parent.cr3, v) {
            if (flags & paging::USER != 0) && (flags & paging::HUGE_PAGE == 0) {
                if flags & paging::WRITABLE != 0 {
                    let _ = paging::mark_page_cow(parent.cr3, v);
                    let cow_flags = (flags & !paging::WRITABLE) | paging::COW_FLAG;
                    let _ = paging::map_page(child_cr3, v, paddr, cow_flags);
                } else {
                    // [T-165] El código (sólo lectura) también va con marca COW,
                    // de sólo lectura, en los dos: ver `mark_cow_read_only`.
                    let e = paging::mark_cow_read_only(parent.cr3, v).unwrap_or(
                        if flags & paging::COW_FLAG != 0 { flags } else { flags | paging::COW_FLAG | paging::COW_READ_ONLY });
                    let _ = paging::map_page(child_cr3, v, paddr, e & paging::PTE_FLAGS_MASK);
                }
                // [FRENTE C] El hijo pasa a ser un dueño más del marco: su
                // cuenta de referencias sube y sólo se liberará cuando el
                // último de los dos lo suelte.
                let _ = crate::mem::frames::retain_if_tracked(paddr);
                COW_PAGES_SAVED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
        }
        v += PAGE_SIZE;
        if (v >> 12) & 0xFF == 0 { paging::breathe(); } // [T-026] cada 256 páginas
    }

    // [CICLO 50 / T1b] Intérprete dinámico (ld-musl / ld-linux) mapeado en
    // INTERP_LOAD_BASE: el hijo lo hereda con Copy-On-Write como la imagen.
    // Sin esto el hijo del fork moría con #PF (CR2 == RIP) dentro del cargador
    // al primer `execve` de un guion de ash dinámico.
    {
        let ini = crate::elf::INTERP_LOAD_BASE as usize;
        let mut v = ini;
        while v < ini + crate::elf::INTERP_WINDOW {
            if let Some((paddr, flags)) = paging::translate(parent.cr3, v) {
                if (flags & paging::USER != 0) && (flags & paging::HUGE_PAGE == 0) {
                    if flags & paging::WRITABLE != 0 {
                        let _ = paging::mark_page_cow(parent.cr3, v);
                        let cow_flags = (flags & !paging::WRITABLE) | paging::COW_FLAG;
                        let _ = paging::map_page(child_cr3, v, paddr, cow_flags);
                    } else {
                        // [T-165] Como en la imagen.
                        let e = paging::mark_cow_read_only(parent.cr3, v).unwrap_or(
                            if flags & paging::COW_FLAG != 0 { flags } else { flags | paging::COW_FLAG | paging::COW_READ_ONLY });
                        let _ = paging::map_page(child_cr3, v, paddr, e & paging::PTE_FLAGS_MASK);
                    }
                    let _ = crate::mem::frames::retain_if_tracked(paddr);
                    COW_PAGES_SAVED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                }
            }
            v += PAGE_SIZE;
        }
    }

    // [Fase B.4] Mapeos de usuario fuera de las ventanas conocidas (MAP_FIXED en
    // la ventana baja, antiguo montículo incluido): copia profunda como brk/mmap.
    {
        let (lo, hi) = low_window_free(mem.image_end);
        let mut pending: alloc::vec::Vec<(usize, usize, u64)> = alloc::vec::Vec::new();
        paging::for_each_user_page(parent.cr3, lo, hi, &mut |v, p, f| pending.push((v, p, f)));
        for (k, (v, paddr, flags)) in pending.into_iter().enumerate() {
            if k & 63 == 63 { paging::breathe(); } // [T-026]
            if let Some(child_p) = paging::allocate_user_frame() {
                unsafe {
                    core::ptr::copy_nonoverlapping(paging::phys_to_virt(paddr) as *const u8, child_p as *mut u8, PAGE_SIZE);
                }
                let _ = paging::map_page(child_cr3, v, child_p, flags & paging::PTE_FLAGS_MASK & !paging::COW_FLAG);
            }
        }
    }

    // [T-004] Pila extendida (páginas crecidas por fallo): copia profunda.
    {
        let (lo, hi) = extended_stack();
        let mut pending: alloc::vec::Vec<(usize, usize, u64)> = alloc::vec::Vec::new();
        paging::for_each_user_page(parent.cr3, lo, hi, &mut |v, p, f| pending.push((v, p, f)));
        for (k, (v, paddr, flags)) in pending.into_iter().enumerate() {
            if k & 63 == 63 { paging::breathe(); } // [T-026]
            if let Some(child_p) = paging::allocate_user_frame() {
                unsafe { core::ptr::copy_nonoverlapping(paging::phys_to_virt(paddr) as *const u8, child_p as *mut u8, PAGE_SIZE); }
                let _ = paging::map_page(child_cr3, v, child_p, flags & paging::PTE_FLAGS_MASK & !paging::COW_FLAG);
            }
        }
    }

    // [2.2.0] brk y mmap anónimo: copia diferida (`paging::fork_share_range`).
    // Antes se copiaba cada página presente (fork de un proceso con 64 MiB
    // tocados: 16 384 copias de 4 KiB aunque el hijo hiciera `execve` al
    // momento). Las reservas perezosas y los tramos de fichero se heredan como
    // antes; las memfd y `MAP_SHARED` siguen compartiendo el MISMO marco.
    let end_break = mem.program_break_end.max(mem.program_break);
    if end_break > PROGRAM_BREAK_BASE {
        let (c, k) = paging::fork_share_range(parent.cr3, child_cr3, PROGRAM_BREAK_BASE, end_break);
        COW_PAGES_SAVED.fetch_add(c as u64, core::sync::atomic::Ordering::Relaxed);
        FORK_PAGES_COPIED.fetch_add(k as u64, core::sync::atomic::Ordering::Relaxed);
    }
    if mem.mmap_base > MMAP_BASE {
        // [b191 / T-014] Las reservas perezosas (sin marco) se heredan como reservas.
        paging::copy_lazy(parent.cr3, child_cr3, MMAP_BASE, mem.mmap_base);
        crate::mem::vmas::duplicate(parent.cr3, child_cr3); // [T-014b] tramos de fichero perezosos
        let (c, k) = paging::fork_share_range(parent.cr3, child_cr3, MMAP_BASE, mem.mmap_base);
        COW_PAGES_SAVED.fetch_add(c as u64, core::sync::atomic::Ordering::Relaxed);
        FORK_PAGES_COPIED.fetch_add(k as u64, core::sync::atomic::Ordering::Relaxed);
    }

    // [T-035] Páginas PROTEGIDAS con marco (p. ej. `mprotect(PROT_NONE)` sobre
    // datos ya escritos): el hijo hereda una COPIA profunda con la misma
    // protección. Sin este recorrido el hijo vería un hueco (perdería datos y
    // permisos) y al liberar el padre se devolvería el marco.
    {
        let mut copied = paging::copy_protected(parent.cr3, child_cr3, img_ini, img_end);
        let ini = crate::elf::INTERP_LOAD_BASE as usize;
        copied += paging::copy_protected(parent.cr3, child_cr3, ini, ini + crate::elf::INTERP_WINDOW);
        let (lo, hi) = low_window_free(mem.image_end);
        copied += paging::copy_protected(parent.cr3, child_cr3, lo, hi);
        let (plo, phi) = extended_stack();
        copied += paging::copy_protected(parent.cr3, child_cr3, plo, phi);
        copied += paging::copy_protected(parent.cr3, child_cr3, PROGRAM_BREAK_BASE, mem.program_break_end.max(mem.program_break));
        copied += paging::copy_protected(parent.cr3, child_cr3, MMAP_BASE, mem.mmap_base);
        if copied > 0 { paging::breathe(); }
    }

    // CLONE_CHILD_SETTID actúa en el hijo, no en la TCB del padre. No se
    // fuerza una página protegida como hace ptrace; si no es escribible,
    // Linux ignora el error de esta escritura al devolver clone al hijo.
    if set_child_tid != 0 {
        let _ = paging::write_remote_user(child_cr3, set_child_tid, &(child_pid as i32).to_le_bytes());
    }

    let child_kernel_rsp = unsafe {
        let frame_size = if parent.kernel_stack_top > (parent_rsp as usize)
            && parent.kernel_stack_top - (parent_rsp as usize) <= KERNEL_STACK_SIZE
            && parent.kernel_stack_top - (parent_rsp as usize) >= 416
        {
            parent.kernel_stack_top - (parent_rsp as usize)
        } else {
            // Invocado via instrucción SYSCALL de AMD64 sobre el stack estático __stack_top
            // El frame sintético de IRETQ + PUSH_REGS ocupa exactamente 416 bytes
            416
        };
        let child_rsp_ptr = (ks_top - frame_size) as *mut u8;
        core::ptr::copy_nonoverlapping(parent_rsp as *const u8, child_rsp_ptr, frame_size);
        let rax_ptr = (child_rsp_ptr as usize + 256) as *mut u64;
        *rax_ptr = 0;
        if child_stack != 0 {
            let rsp_ptr = (child_rsp_ptr as usize + 400) as *mut u64;
            *rsp_ptr = child_stack as u64;
        }
        child_rsp_ptr as u64
    };

    let mut guard = PROCESS_TABLE.lock();
    let child = unsafe { &mut *guard.processes[slot].as_mut_ptr() };

    child.pid = child_pid;
    unsafe { crate::arch::fpu::inherit(child); }
    crate::syscall::duplicate_shared_mmaps(parent.pid, child_pid);
    child.ppid = parent.pid;
    child.state = ProcessState::Ready;
    child.name = parent.name;
    child.name_len = parent.name_len;
    child.exe_path = parent.exe_path;
    child.exe_len = parent.exe_len;
    child.cr3 = child_cr3;
    child.shared_cr3 = 0;
    child.kernel_stack_base = ks_base;
    child.kernel_stack_top = ks_top;
    child.kernel_rsp = child_kernel_rsp;
    child.user_stack_phys = us_base;
    child.user_rsp = if child_stack != 0 { child_stack as u64 } else { parent.user_rsp };
    child.user_rip = parent.user_rip;
    child.exit_code = 0;
    child.term_signal = 0;
    child.ticks_used = 0;
    child.sleep_until = 0;
    child.ring3_ret_rsp = 0;
    child.ring3_ret_addr = 0;
    child.fds = *fd_table(parent);                 // [T-005] la tabla real (la del líder si es hilo)
    child.program_break = mem.program_break;
    child.program_break_end = mem.program_break_end;
    child.mmap_base = mem.mmap_base;
    child.image_end = mem.image_end;
    crate::system::devsuite::reset_process(child.pid);
    child.cwd = parent.cwd;
    child.cwd_len = parent.cwd_len;
    child.dirfd_base_len = 0; // [T-075] transitoria de una syscall: no se hereda
    child.root = parent.root;
    child.root_len = parent.root_len;
    child.uid = parent.uid;
    child.gid = parent.gid;
    child.euid = parent.euid;
    child.egid = parent.egid;
    child.pgid = parent.pgid;
    child.sid = parent.sid;
    child.ctty = parent.ctty;
    child.umask = parent.umask;
    child.abi = parent.abi; // [T-058] la personalidad se hereda; el aviso, no
    child.abi_warned = false;
    child.abi_crossings = 0;
    child.sig_actions = parent.sig_actions;
    child.sig_flags = parent.sig_flags;
    child.sig_masks = parent.sig_masks;
    child.sig_restorers = parent.sig_restorers;
    child.sig_src = parent.sig_src;
    child.sig_rt_n = 0; // las senales pendientes no se heredan (POSIX fork)
    child.sig_blocked = parent.sig_blocked;
    child.sig_suspend_active = false;
    child.interruptible_wait = crate::process::WAIT_NONE;
    child.sig_suspend_prev = 0;
    child.sig_pending = 0;
    child.niceness = parent.niceness;
    child.rlimit_nofile = parent.rlimit_nofile;
    child.rlimit_nofile_max = parent.rlimit_nofile_max;
    child.rlim = parent.rlim; // [T-172] se heredan, como en Linux
    child.rlim_set = parent.rlim_set;
    child.utime = 0;
    child.stime = 0;
    child.cutime = 0;
    child.cstime = 0;
    child.threads_utime = 0;
    child.threads_stime = 0;
    child.maxrss_pag = 0;
    child.cmaxrss_pag = 0;
    child.rss_at_death = 0;
    child.freed_on_exit = 0;
    child.ev = Default::default();
    child.threads_ev = Default::default();
    child.cev = Default::default();
    child.groups = parent.groups;
    child.ngroups = parent.ngroups;
    child.suid = parent.suid;
    child.sgid = parent.sgid;
    child.fsuid_override = parent.fsuid_override;
    child.fsgid_override = parent.fsgid_override;
    child.alarm_ticks = 0; // POSIX alarm timer is cleared across fork
    timers::clear_all(child); // [2.2.0] fork no hereda timer_create
    child.robust_list_head = 0;
    child.robust_list_len = 0;
    child.personality = parent.personality;
    child.ioprio = parent.ioprio;
    child.mempol_mode = parent.mempol_mode;
    child.mempol_nodes = parent.mempol_nodes;
    child.sleep_end = 0;
    child.sleep_rem = 0;
    child.sleep_req = 0;
    child.sleep_nr = 0;
    child.sleep_restart = false;
    child.sys_rebobinada = false;
    child.eintr_restart_rip = 0;
    child.itimer_real_interval = 0;
    child.itimer_virt = [0; 2];
    child.itimer_prof = [0; 2];
    child.tgid = child_pid;     // [T-005] fork desde un hilo crea un proceso de un solo hilo
    child.is_thread = false;
    child.clear_child_tid = clear_child_tid as u64;
    child.leader_exited = false;
    child.en_cpu = crate::process::types::NO_CPU;
    child.affinity_mask = parent.affinity_mask;
    child.last_cpu = parent.last_cpu;
    child.fs_base = tls.unwrap_or(parent.fs_base);
    child.gs_base = parent.gs_base;
    child.ptrace_traced = false;
    child.ptrace_tracer = 0;
    child.ptracer_authorized = 0;
    child.child_subreaper = false;
    child.ptrace_singlestep = false;
    child.ptrace_engaged = false;
    child.stop_signal = 0;
    child.stop_reported = false;
    child.stop_addr = 0;
    child.stop_dr6 = 0;
    child.watch_count = 0;
    child.bp_cond_count = 0;
    child.bp_cond_rearm = 0xFF;
    child.bp_cond_ignore = [0u32; 4];
    child.watch_addr = [0u64; 4];
    child.watch_len = [0u8; 4];
    child.watch_rw = [0u8; 4];
    child.regs = parent.regs;
    child.regs.rax = 0;

    for fd_opt in &child.fds {
        if let Some(fd) = fd_opt {
            match fd.fd_type {
                FdType::FsFile(info) => crate::syscall::file_locks::retain_ofd(info.ofd),
                FdType::PipeRead(id) => {
                    let mut ptab = PIPE_TABLE.lock();
                    if let Some(p) = ptab.pipes.get_mut(id as usize) { p.readers += 1; }
                }
                FdType::PipeWrite(id) => {
                    let mut ptab = PIPE_TABLE.lock();
                    if let Some(p) = ptab.pipes.get_mut(id as usize) { p.writers += 1; }
                }
                FdType::Socket(sock_id) => {
                    crate::net::socket::socket_retain(sock_id);
                }
                FdType::SocketPairEnd { read_pipe, write_pipe } => {
                    let mut ptab = PIPE_TABLE.lock();
                    if let Some(p) = ptab.pipes.get_mut(read_pipe as usize) { p.readers += 1; }
                    if let Some(p) = ptab.pipes.get_mut(write_pipe as usize) { p.writers += 1; }
                }
                FdType::Device(info) if info.dev_type == DeviceType::Drm => {
                    crate::drivers::gpu::drm_device::retain_file(info.pos);
                }
                FdType::EventFd(id) => {
                    eventfd_retain(id);
                }
                FdType::Epoll(id) => {
                    epoll_retain(id);
                }
                FdType::TimerFd(id) => {
                    timerfd_retain(id);
                }
                FdType::SignalFd(id) => {
                    signalfd_retain(id);
                }
                FdType::PtyMaster(id) | FdType::PtySlave(id) => {
                    pty_retain(id);
                }
                FdType::Mq(id) => {
                    mq_retain(id);
                }
                FdType::Fanotify(id) => {
                    fanotify_retain(id);
                }
                FdType::Inotify(id) => {
                    inotify_retain(id);
                }
                _ => {}
            }
        }
    }

    {
        let _line = serial::process_line_block(); // [2.2.0] una sola linea; process_traces
        serial::write_str("[FORK] parent PID=");
        serial::write_usize(parent.pid as usize);
        serial::write_str(" created child PID=");
        serial::write_usize(child_pid as usize);
        serial::write_str("\n");
    }

    Some(child_pid)
}
