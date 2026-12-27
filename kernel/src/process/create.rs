//! Creación de procesos desde un ELF.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

// Sin deuda de `// SAFETY:` desde T-059: clippy vigila que siga así (RFC-0024, regla 7).
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

pub fn process_by_pid(pid: u64) -> Option<&'static mut Process> {
    PROCESS_TABLE.lock().process_by_pid_ref(pid)
}

/// [T-008 cierre] ¿Sigue vivo el proceso? Sin esperar por la tabla (para el
/// tick, que corre en IRQ): None si la tabla está ocupada — el tick puede
/// interrumpir a quien la tiene (un fork en marcha) y un `lock()` ahí se
/// auto-bloquea para siempre en esta CPU. Some(false) si no existe o es
/// zombie/muerto.
pub fn process_alive_try(pid: u64) -> Option<bool> {
    let g = PROCESS_TABLE.try_lock()?;
    Some(match g.process_by_pid_ref(pid) {
        Some(p) => p.state != ProcessState::Zombie && p.state != ProcessState::Dead,
        None => false,
    })
}

/// [T-008 cierre] ¿Está libre la tabla de procesos ahora mismo? Para el
/// supervisor del tick: antes de relanzar (elf_load toma la tabla) se sondea;
/// ocupada significa que el contexto interrumpido la tiene y toca esperar al
/// siguiente tick.
pub fn process_table_try_acquire() -> bool {
    PROCESS_TABLE.try_lock().is_some()
}

/// [T-191] Blocked → Ready sin esperar por la tabla de procesos (para la IRQ y
/// el tick): None si la tabla está ocupada; Some(true) si lo despertó.
pub fn wake_blocked_without_wait(pid: u64) -> Option<bool> {
    let g = PROCESS_TABLE.try_lock()?;
    let Some(p) = g.process_by_pid_ref(pid) else { return Some(false) };
    if p.state != ProcessState::Blocked { return Some(false); }
    p.state = ProcessState::Ready;
    p.sleep_until = 0;
    Some(true)
}

pub fn process_create(entry: u64, name: &str) -> Option<u64> {
    let cr3 = paging::new_address_space()?;
    process_create_into(cr3, entry, name)
}

pub fn process_create_into(cr3: u64, entry: u64, name: &str) -> Option<u64> {
    process_create_into_args(cr3, entry, name, name)
}

pub fn process_create_into_args(cr3: u64, entry: u64, name: &str, cmdline: &str) -> Option<u64> {
    process_create_into_args_auxv(cr3, entry, name, cmdline, None)
}

pub fn process_create_into_args_auxv(
    cr3: u64,
    entry: u64,
    name: &str,
    cmdline: &str,
    aux_info: Option<AuxvInfo>,
) -> Option<u64> {
    if entry as usize >= USER_STACK_TOP { return None; }
    let abi = aux_info.as_ref().map_or(crate::syscall::abi_gate::ABI_LINUX, |a| a.abi);
    let (slot, pid) = alloc_slot_and_pid()?;

    // [T-251] Pila de núcleo con página de guarda (process/kernel_stack.rs).
    let kernel_stack = kernel_stack::allocate()?;
    let ks_base = kernel_stack.base;
    let ks_top = kernel_stack.top;

    // [Fase B.4] pila de usuario: marcos físicos contiguos del asignador de marcos
    let us_base = paging::allocate_user_frames_contiguous(USER_STACK_SIZE / PAGE_SIZE)?;

    let us_vaddr = USER_STACK_TOP - USER_STACK_SIZE;
    for i in 0..(USER_STACK_SIZE / PAGE_SIZE) {
        paging::map_page_user(cr3, us_vaddr + i * PAGE_SIZE, us_base + i * PAGE_SIZE).ok()?;
    }

    // Set up initial user stack with argc, argv, envp, and auxv conforming to AMD64 ABI
    let us_top_phys = us_base + USER_STACK_SIZE;
    // SAFETY: `us_base` son USER_STACK_SIZE bytes de marcos recién reservados y propios, a los que
    // el núcleo llega por su dirección física (mapa de identidad); todo lo que se escribe (cadenas,
    // AT_RANDOM, punteros y auxv: la línea de órdenes y el entorno fijo, unos cientos de bytes)
    // cae entre `us_base` y `us_top_phys`. El hueco `slot` lo reservó `alloc_slot_and_pid` para
    // este proceso y nadie más lo toca hasta que pasa a Ready: por eso la referencia que
    // devuelve el bloque sobrevive al cerrojo.
    let (user_rsp_va, proc) = unsafe {
        let mut sp = us_top_phys;

        let tokens: alloc::vec::Vec<&str> = cmdline.split_whitespace().collect();
        let final_tokens = if tokens.is_empty() {
            alloc::vec![name]
        } else {
            tokens
        };

        let mut arg_vaddrs: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
        for tok in &final_tokens {
            let bytes = tok.as_bytes();
            sp -= bytes.len() + 1;
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), sp as *mut u8, bytes.len());
            *((sp + bytes.len()) as *mut u8) = 0;
            let va = (us_vaddr + (sp - us_base)) as u64;
            arg_vaddrs.push(va);
        }

        // [CICLO 47-b] Entorno de arranque REAL para los procesos creados por el
        // nucleo (consola de rescate / init): equivale a lo que `login` exporta
        // en un Unix. Los hijos lo heredan y modifican via execve(envp).
        // [D-BUS] La direccion del bus de sesion viaja en el entorno REAL del
        // arranque y no en una variable global del nucleo: asi `run` la hereda
        // igual que PATH, y quien la necesite (GTK, libdbus) la lee de envp sin
        // que el kernel tenga que saber nada del protocolo. `portix-bus` escucha
        // en esta misma ruta por defecto, de modo que arranca el bus y la
        // variable ya apunta a el.
        const BOOT_ENVIRONMENT: [&str; 7] = [
            "PATH=/bin:/usr/bin", "HOME=/root", "USER=root",
            "SHELL=/bin/sh", "TERM=xterm-256color", "OS=Portix",
            "DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/dbus-0",
        ];
        let mut env_vaddrs: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
        for kv in BOOT_ENVIRONMENT.iter() {
            let bytes = kv.as_bytes();
            sp -= bytes.len() + 1;
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), sp as *mut u8, bytes.len());
            *((sp + bytes.len()) as *mut u8) = 0;
            env_vaddrs.push((us_vaddr + (sp - us_base)) as u64);
        }

        // Push 16 pseudo-random bytes for AT_RANDOM
        sp -= 16;
        let random_va = (us_vaddr + (sp - us_base)) as u64;
        // [T-059] Del CSPRNG: antes salían del pid.
        let rand_slice = core::slice::from_raw_parts_mut(sp as *mut u8, 16);
        rand_slice.copy_from_slice(&crate::util::random::at_random());

        // [T-004] Base alineada a 16 (ABI AMD64: RSP % 16 == 0 en _start); la
        // paridad de palabras de abajo sólo lo garantiza partiendo de 16.
        sp &= !15;

        let ai = aux_info.unwrap_or(AuxvInfo {
            phdr: 0x0040_0040,
            phent: 56,
            phnum: 1,
            base: 0,
            entry,
            execfn: arg_vaddrs.first().copied().unwrap_or(0),
            abi: crate::syscall::abi_gate::ABI_LINUX,
        });

        // Auxiliary Vector (type, value) pairs
        let auxv_pairs: [(u64, u64); 16] = [
            (AT_NULL, 0),
            (AT_SYSINFO_EHDR, crate::time::vdso::auxv_value()),
            (AT_EXECFN, arg_vaddrs.first().copied().unwrap_or(ai.execfn)),
            (AT_RANDOM, random_va),
            (AT_SECURE, 0),
            (AT_CLKTCK, 100),
            (AT_EGID, 1000),
            (AT_GID, 1000),
            (AT_EUID, 1000),
            (AT_UID, 1000),
            (AT_ENTRY, ai.entry),
            (AT_FLAGS, 0),
            (AT_BASE, ai.base),
            (AT_PAGESZ, 4096),
            (AT_PHNUM, ai.phnum),
            (AT_PHENT, ai.phent),
        ];
        let auxv_hdr = (AT_PHDR, ai.phdr);

        // Ensure 16-byte alignment at _start
        // Total words pushed:
        // argc (1) + argv (final_tokens.len()) + argv_null (1) + envp_null (1) + auxv (34) = 37 + N
        let total_words = 1 + final_tokens.len() + 1 + env_vaddrs.len() + 1 + (auxv_pairs.len() + 1) * 2;
        if total_words % 2 != 0 {
            sp -= 8;
            *(sp as *mut u64) = 0;
        }

        // Push auxv in reverse
        for &(tag, val) in auxv_pairs.iter() {
            sp -= 8;
            *(sp as *mut u64) = val;
            sp -= 8;
            *(sp as *mut u64) = tag;
        }
        sp -= 8;
        *(sp as *mut u64) = auxv_hdr.1;
        sp -= 8;
        *(sp as *mut u64) = auxv_hdr.0;

        // Push envp (NULL + punteros en orden inverso)
        sp -= 8;
        *(sp as *mut u64) = 0;
        for va in env_vaddrs.iter().rev() {
            sp -= 8;
            *(sp as *mut u64) = *va;
        }

        // Push argv NULL terminator
        sp -= 8;
        *(sp as *mut u64) = 0;

        // Push argv pointers in reverse order
        for va in arg_vaddrs.iter().rev() {
            sp -= 8;
            *(sp as *mut u64) = *va;
        }

        // Push argc
        sp -= 8;
        *(sp as *mut u64) = final_tokens.len() as u64;

        let rsp = us_vaddr + (sp - us_base);
        let mut guard = PROCESS_TABLE.lock();
        let p = &mut *guard.processes[slot].as_mut_ptr();
        (rsp, &mut *(p as *mut Process))
    };
    let name_len = name.len().min(31);
    proc.name[..name_len].copy_from_slice(&name.as_bytes()[..name_len]);
    proc.name_len = name_len;
    proc.set_exe_path(name);
    proc.fpu_ready = false; // ranura reutilizada: estado FPU inicial
    proc.pid = pid;
    proc.state = ProcessState::Ready;
    proc.cr3 = cr3;
    proc.shared_cr3 = 0;
    proc.kernel_stack_base = ks_base;
    proc.kernel_stack_top = ks_top;
    proc.kernel_rsp = 0;
    proc.user_stack_phys = us_base;
    proc.user_rsp = user_rsp_va as u64;
    proc.user_rip = entry;
    proc.exit_code = 0;
    proc.term_signal = 0;
    proc.ticks_used = 0;
    proc.sleep_until = 0;
    proc.ring3_ret_rsp = 0;
    proc.ring3_ret_addr = 0;
    const NONE: Option<FdEntry> = None;
    proc.fds = [NONE; MAX_FDS];
    proc.fds[0] = Some(FdEntry::new(FdType::Stdin));
    proc.fds[1] = Some(FdEntry::new(FdType::Stdout));
    proc.fds[2] = Some(FdEntry::new(FdType::Stderr));
    proc.program_break = PROGRAM_BREAK_BASE;
    proc.program_break_end = PROGRAM_BREAK_BASE;
    proc.mmap_base = MMAP_BASE;
    proc.image_end = 0;
    crate::system::devsuite::reset_process(pid);
    proc.registered_ports = [0u16; 16];
    proc.registered_port_count = 0;
    proc.ppid = 0;
    proc.pgid = pid;
    proc.sid = pid;
    proc.ctty = 0;
    proc.umask = 0o022;
    proc.sig_actions = [0usize; 65];
    proc.sig_flags = [0u32; 65];
    proc.sig_masks = [0u64; 65];
    proc.sig_restorers = [0usize; 65];
    proc.sig_src = [types::SigSource::default(); 65];
    proc.sig_rt_queue = [(0u8, types::SigSource::default()); types::SIG_RT_QUEUE_MAX];
    proc.sig_rt_n = 0;
    proc.sig_blocked = 0;
    proc.sig_suspend_active = false;
    proc.interruptible_wait = crate::process::WAIT_NONE;
    proc.sig_suspend_prev = 0;
    proc.sig_pending = 0;
    proc.last_nr = 0;
    proc.last_nr2 = 0;
    proc.last_nr3 = 0;
    proc.abi = abi; // [T-058]
    proc.abi_warned = false;
    proc.abi_crossings = 0;
    proc.niceness = 0;
    proc.rlimit_nofile = MAX_FDS as u64;
    proc.rlimit_nofile_max = MAX_FDS as u64;
    proc.rlim_set = 0;
    proc.utime = 0;
    proc.stime = 0;
    proc.cutime = 0;
    proc.cstime = 0;
    proc.threads_utime = 0;
    proc.threads_stime = 0;
    proc.maxrss_pag = 0;
    proc.cmaxrss_pag = 0;
    proc.rss_at_death = 0;
    proc.freed_on_exit = 0;
    proc.ev = Default::default();
    proc.threads_ev = Default::default();
    proc.cev = Default::default();
    proc.groups = [0u32; 16];
    proc.ngroups = 0;
    proc.suid = 0;
    proc.sgid = 0;
    proc.fsuid_override = 0;
    proc.fsgid_override = 0;
    proc.alarm_ticks = 0;
    timers::clear_all(proc);
    proc.robust_list_head = 0;
    proc.robust_list_len = 0;
    proc.personality = 0;
    proc.ioprio = 0;
    proc.mempol_mode = 0;
    proc.mempol_nodes = 0;
    proc.sleep_end = 0;
    proc.sleep_rem = 0;
    proc.sleep_req = 0;
    proc.sleep_nr = 0;
    proc.sleep_restart = false;
    proc.sys_rebobinada = false;
    proc.eintr_restart_rip = 0;
    proc.itimer_real_interval = 0;
    proc.itimer_virt = [0; 2];
    proc.itimer_prof = [0; 2];
    proc.tgid = pid;            // [T-005]
    proc.is_thread = false;
    proc.clear_child_tid = 0;
    proc.leader_exited = false;
    proc.en_cpu = crate::process::types::NO_CPU;
    proc.affinity_mask = 0; // [T-025 E3c] 0 = cualquier CPU (antes 1: sólo el BSP, y ningún AP tomaba procesos)
    proc.last_cpu = 0;
    proc.cwd = [0u8; 256];
    proc.cwd[0] = b'/';
    proc.cwd_len = 1;
    proc.root = [0u8; 64];
    proc.root_len = 0;
    proc.uid = 0;
    proc.gid = 0;
    proc.euid = 0;
    proc.egid = 0;
    proc.fs_base = 0;
    proc.gs_base = 0;
    proc.ptrace_traced = false;
    proc.ptrace_tracer = 0;
    proc.ptracer_authorized = 0;
    proc.child_subreaper = false;
    proc.ptrace_singlestep = false;
    proc.stop_signal = 0;
    proc.stop_reported = false;
    proc.stop_addr = 0;
    proc.stop_dr6 = 0;
    proc.watch_count = 0;
    proc.bp_cond_count = 0;
    proc.bp_cond_rearm = 0xFF;
    proc.bp_cond_ignore = [0u32; 4];
    proc.watch_addr = [0u64; 4];
    proc.watch_len = [0u8; 4];
    proc.watch_rw = [0u8; 4];
    proc.regs = UserRegs::default();
    proc.regs.rip = entry as u64;
    proc.regs.cs = 0x23;
    proc.regs.ss = 0x1b;
    proc.regs.eflags = 0x202;
    proc.regs.rsp = USER_STACK_TOP as u64;

    setup_kernel_stack(proc);

    serial::write_str("PROC: create PID=");
    serial::write_usize(pid as usize);
    serial::write_str(" name='");
    serial::write_str(proc.name_str());
    serial::write_str("' entry=");
    serial::write_hex(entry as usize);
    serial::write_str(" cr3=");
    serial::write_hex(cr3 as usize);
    serial::write_str("\n");

    Some(pid)
}
