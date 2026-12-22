//! Nombres de syscalls y los informes de /proc/syscalls, /proc/profiler y /proc/dbg.
//!
//! Separado de `system/devsuite.rs` sin cambios en el código (T-266).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  Nombres legibles de las llamadas al sistema más frecuentes
// ─────────────────────────────────────────────────────────────────────────────
/// Nombre canonico de una llamada al sistema del ABI nativo Portix,
/// derivado directamente de kernel/src/syscall/numbers.rs.
pub fn syscall_name_kernel(num: u64) -> &'static str {
    match num {
    0 => "exit", 1 => "write", 2 => "getpid", 3 => "yield", 4 => "sleep", 5 => "read",
    6 => "open", 7 => "close", 8 => "brk", 9 => "mmap", 10 => "getdirents", 11 => "execve",
    12 => "dup2", 13 => "uptime", 14 => "send", 15 => "recv", 16 => "reg_irq", 17 => "block_read",
    18 => "ioport", 19 => "ioread", 20 => "iowrite", 21 => "mmap_device", 22 => "fork", 23 => "waitpid",
    24 => "lseek", 25 => "stat", 26 => "fstat", 27 => "kill", 28 => "getcwd", 29 => "chdir",
    30 => "unlink", 31 => "pipe", 32 => "time", 33 => "mkdir", 34 => "socket", 35 => "bind",
    36 => "sendto", 37 => "recvfrom", 38 => "init_module", 39 => "delete_module", 40 => "query_module", 41 => "get_mouse",
    42 => "poll_key", 43 => "getuid", 44 => "setuid", 45 => "getgid", 46 => "setgid", 47 => "munmap",
    48 => "dup", 49 => "fcntl", 50 => "getppid", 51 => "uname", 52 => "ftruncate", 53 => "truncate",
    54 => "geteuid", 55 => "getegid", 56 => "rmdir", 57 => "access", 58 => "rename", 59 => "seteuid",
    60 => "setegid", 61 => "pipe2", 62 => "nanosleep", 63 => "getpgrp", 64 => "setpgid", 65 => "getpgid",
    66 => "setsid", 67 => "getsid", 68 => "umask", 69 => "poll", 70 => "clock_gettime", 71 => "clock_getres",
    72 => "statvfs", 73 => "sigaction", 74 => "sigprocmask", 75 => "sigpending", 76 => "getrlimit", 77 => "setrlimit",
    78 => "getpriority", 79 => "setpriority", 80 => "readlink", 81 => "symlink", 82 => "lstat", 83 => "times",
    84 => "getgroups", 85 => "setgroups", 86 => "fsync", 87 => "fdatasync", 88 => "chmod", 89 => "fchmod",
    90 => "chown", 91 => "fchown", 92 => "pause", 93 => "alarm", 94 => "sched_yield", 95 => "getresuid",
    96 => "setresuid", 97 => "getresgid", 98 => "setresgid", 99 => "link", 100 => "readv", 101 => "writev",
    102 => "pread64", 103 => "pwrite64", 104 => "mprotect", 105 => "socketpair", 106 => "gettid", 107 => "sched_getparam",
    108 => "sched_setparam", 109 => "sched_getscheduler", 110 => "sched_setscheduler", 111 => "prctl", 112 => "sync", 113 => "fstatvfs",
    114 => "eventfd2", 115 => "dup3", 116 => "tgkill", 117 => "sched_get_priority_max", 118 => "sched_get_priority_min", 119 => "futex",
    120 => "epoll_create1", 121 => "epoll_ctl", 122 => "epoll_wait", 123 => "sysinfo", 124 => "getrandom", 125 => "openat",
    126 => "mkdirat", 127 => "unlinkat", 128 => "readlinkat", 129 => "fstatat", 130 => "ioctl", 131 => "memfd_create",
    132 => "setsockopt", 133 => "getsockopt", 134 => "sethostname", 135 => "gethostname", 136 => "gettimeofday", 137 => "getitimer",
    138 => "setitimer", 139 => "mknod", 140 => "fchdir", 141 => "symlinkat", 142 => "linkat", 143 => "renameat",
    144 => "fchmodat", 145 => "fchownat", 146 => "faccessat", 147 => "utimensat", 148 => "getrusage", 149 => "prlimit64",
    150 => "clock_nanosleep", 151 => "timerfd_create", 152 => "timerfd_settime", 153 => "timerfd_gettime", 154 => "signalfd4", 155 => "posix_openpt",
    156 => "ptsname_r", 157 => "fadvise64", 158 => "fallocate", 159 => "membarrier", 160 => "copy_file_range", 161 => "splice",
    162 => "tee", 163 => "syncfs", 164 => "statx", 165 => "close_range", 166 => "pidfd_open", 167 => "pidfd_send_signal",
    168 => "getcpu", 169 => "mremap", 170 => "ppoll", 171 => "fstatfs", 172 => "readahead", 173 => "epoll_pwait",
    174 => "preadv", 175 => "pwritev", 176 => "faccessat2", 177 => "msync", 178 => "mincore", 179 => "madvise",
    180 => "mlock", 181 => "munlock", 182 => "mlockall", 183 => "munlockall", 184 => "renameat2", 185 => "memfd_secret",
    186 => "epoll_pwait2", 187 => "process_madvise", 188 => "sched_yield_posix", 189 => "settimeofday", 190 => "sync_file_range", 191 => "vmsplice",
    192 => "kcmp", 193 => "personality", 194 => "setns", 195 => "unshare", 196 => "pivot_root", 197 => "lookup_dcookie",
    198 => "getrandom2", 199 => "sched_setaffinity", 200 => "sched_getaffinity", 201 => "clock_settime", 202 => "getdents64", 203 => "pidfd_getfd",
    204 => "openat2", 205 => "process_mrelease", 206 => "set_mempolicy", 207 => "get_mempolicy", 208 => "io_pgetevents", 209 => "fsmount",
    210 => "move_mount", 211 => "capget", 212 => "capset", 213 => "sched_getattr", 214 => "sched_setattr", 215 => "fsopen",
    216 => "fspick", 217 => "fsconfig", 218 => "quotactl", 219 => "landlock_create_ruleset", 220 => "landlock_add_rule", 221 => "landlock_restrict_self",
    222 => "seccomp", 223 => "statmount", 224 => "listmount", 225 => "shutdown", 226 => "getsockname", 227 => "getpeername",
    228 => "sendmsg", 229 => "recvmsg", 230 => "shmget", 231 => "shmat", 232 => "shmdt", 233 => "shmctl",
    234 => "semget", 235 => "semop", 236 => "semctl", 237 => "msgget", 238 => "msgsnd", 239 => "msgrcv",
    240 => "msgctl", 241 => "timer_create", 242 => "timer_settime", 243 => "timer_gettime", 244 => "timer_getoverrun", 245 => "timer_delete",
    246 => "futex_waitv", 247 => "mlock2", 248 => "ioprio_get", 249 => "ioprio_set", 250 => "sched_rr_get_interval", 251 => "get_robust_list",
    252 => "set_robust_list", 253 => "restart_syscall", 254 => "kexec_load", 255 => "kexec_file_load", 256 => "pkey_mprotect", 257 => "pkey_alloc",
    258 => "pkey_free", 259 => "rseq", 260 => "io_uring_setup", 261 => "io_uring_enter", 262 => "io_uring_register", 263 => "preadv2",
    264 => "pwritev2", 265 => "setdomainname", 266 => "swapon", 267 => "swapoff", 268 => "ioperm", 269 => "iopl",
    270 => "userfaultfd", 271 => "mq_open", 272 => "mq_unlink", 273 => "mq_timedsend", 274 => "mq_timedreceive", 275 => "mq_notify",
    276 => "mq_getsetattr", 277 => "set_thread_area", 278 => "get_thread_area", 279 => "set_tid_address", 280 => "fanotify_init", 281 => "fanotify_mark",
    282 => "name_to_handle_at", 283 => "open_by_handle_at", 284 => "finit_module", 285 => "remap_file_pages", 286 => "sendfile", 287 => "connect",
    288 => "listen", 289 => "accept", 290 => "accept4", 291 => "inotify_init", 292 => "inotify_init1", 293 => "inotify_add_watch",
    294 => "inotify_rm_watch", 295 => "setxattr", 296 => "getxattr", 297 => "listxattr", 298 => "removexattr", 299 => "fsetxattr",
    300 => "fgetxattr", 301 => "lsetxattr", 302 => "lgetxattr", 303 => "llistxattr", 304 => "lremovexattr", 305 => "flistxattr",
    306 => "fremovexattr", 307 => "mknodat", 308 => "futimesat", 309 => "select", 310 => "pselect6", 311 => "adjtimex",
    312 => "clock_adjtime", 313 => "migrate_pages", 314 => "move_pages", 315 => "quotactl_fd", 316 => "execveat", 317 => "perf_event_open",
    318 => "bpf", 319 => "mount_setattr", 320 => "set_mempolicy_home_node", 321 => "cachestat", 322 => "sigaltstack", 323 => "rt_sigsuspend",
    324 => "rt_sigpending", 325 => "rt_sigqueueinfo", 326 => "rt_sigtimedwait", 327 => "arch_prctl", 328 => "flock", 329 => "lchown",
    330 => "utimes", 331 => "chroot", 332 => "getdomainname", 333 => "eventfd", 334 => "rt_tgsigqueueinfo", 335 => "recvmmsg",
    336 => "sendmmsg", 337 => "process_vm_readv", 338 => "process_vm_writev", 339 => "semtimedop", 340 => "acct", 341 => "ustat",
    342 => "syslog", 343 => "vhangup", 344 => "modify_ldt", 345 => "setfsuid", 346 => "setfsgid", 347 => "ptrace",
    348 => "mount", 349 => "umount2", 350 => "symlink_full", 351 => "readlink_full", 352 => "rt_sigreturn", 354 => "exit_group",
        _ => "syscall",
    }
}


// ─────────────────────────────────────────────────────────────────────────────
//  Reportes de telemetría
// ─────────────────────────────────────────────────────────────────────────────
pub fn get_tracer_report() -> String {
    let mut out = String::new();
    out.push_str("==============================================================\n");
    out.push_str("  TRAZADOR DE LLAMADAS AL SISTEMA (TSC / rdtsc)\n");
    out.push_str("==============================================================\n\n");

    let enabled = tracing_enabled();
    let mhz = tsc_mhz();
    let (produced, dropped, max_cycles, total_cycles, count) = match TRACER.try_lock() {
        Some(g) => {
            let count = if g.produced as usize > TRACE_RING_SIZE { TRACE_RING_SIZE } else { g.produced as usize };
            (g.produced, g.dropped, g.max_cycles, g.total_cycles, count)
        }
        None => (0, 0, 0, 0, 0),
    };
    let drops_blocked = TRACER_DROPS.load(Ordering::Relaxed);

    out.push_str("  >> ESTADO DEL TRAZADOR\n");
    out.push_str(&format!("    Estado                    : {}\n", if enabled { "ACTIVO" } else { "INACTIVO" }));
    out.push_str(&format!("    Anillo circular           : {} entradas ({} B)\n", TRACE_RING_SIZE, TRACE_RING_SIZE * core::mem::size_of::<SyscallTrace>()));
    out.push_str(&format!("    Trazas registradas        : {}\n", produced));
    out.push_str(&format!("    Trazas en el anillo       : {}\n", count));
    out.push_str(&format!("    Descartes por contencion  : {}\n", dropped + drops_blocked));
    out.push_str(&format!("    Frecuencia TSC medida     : {} MHz (calibrada contra PIT 100 Hz)\n", mhz));
    out.push_str(&format!("    Ciclos totales en kernel  : {}\n", total_cycles));
    out.push_str(&format!("    Coste maximo observado    : {} ciclos ({} ns)\n", max_cycles, cycles_to_ns(max_cycles)));
    if produced > 0 {
        out.push_str(&format!("    Coste medio por syscall   : {} ciclos ({} ns)\n", total_cycles / produced, cycles_to_ns(total_cycles / produced)));
    }

    let filter = TRACE_FILTER_PID.load(Ordering::Relaxed);
    let traces: Vec<SyscallTrace> = if filter != 0 {
        recent_traces(TRACE_RING_SIZE).into_iter().filter(|t| t.pid == filter).collect()
    } else {
        recent_traces(24)
    };
    if filter != 0 {
        out.push_str(&format!("\n  >> TRAZAS DEL PID {} QUE QUEDAN EN EL ANILLO ({}; cronologico)\n", filter, traces.len()));
        if produced as usize > TRACE_RING_SIZE {
            out.push_str(&format!("    (el anillo se ha llenado: las {} trazas mas antiguas se perdieron)\n", produced as usize - TRACE_RING_SIZE));
        }
    } else {
        out.push_str("\n  >> ULTIMAS TRAZAS (cronologico)\n");
    }
    if traces.is_empty() {
        out.push_str("    (sin trazas; active el trazador con 'trace on')\n");
    } else {
        out.push_str("    seq  pid  abi   syscall        arg0             ciclos      ns      ret\n");
        for t in traces.iter() {
            let abi = if t.kernel_abi { "Portix" } else { "Linux " };
            out.push_str(&format!(
                "    {:<4} {:<4} {} {:<14} 0x{:<12x} {:<10} {:<7} {}\n",
                t.seq % 10000, t.pid, abi,
                trace_name(t), t.arg0,
                t.tsc_cycles, cycles_to_ns(t.tsc_cycles),
                if t.ret == TRACE_RET_UNKNOWN { String::from("?") } else { format!("{}", t.ret) }
            ));
        }
    }

    out.push_str("\n  >> PUNTOS DE INSTRUMENTACION\n");
    out.push_str("    syscall_dispatch          : ABI nativa Portix (int 0x80)\n");
    out.push_str("    linux_syscall_dispatch    : traductor de ABI Linux x86_64\n");
    out.push_str("    schedule_tick             : muestreo del planificador (100 Hz)\n");
    out.push_str("    Medida                    : rdtsc antes/despues del despacho, sin bloqueos\n");

    out.push_str("\n[DEVSUITE-OPERATIONAL] Trazador de syscalls con TSC operativo.\n");
    out
}

pub fn get_profiler_report() -> String {
    let mut out = String::new();
    out.push_str("==============================================================\n");
    out.push_str("  PROFILER DE CPU POR PROCESO (Muestreo de RIP a 100 Hz)\n");
    out.push_str("==============================================================\n\n");

    let total = total_samples();
    let profiles = profile_table();
    let enabled = PROFILER.try_lock().map(|g| g.enabled).unwrap_or(false);

    out.push_str("  >> ESTADO DEL PROFILER\n");
    out.push_str(&format!("    Estado                    : {}\n", if enabled { "ACTIVO" } else { "INACTIVO" }));
    out.push_str(&format!("    Muestras totales          : {}\n", total));
    out.push_str(&format!("    Perfiles en uso           : {} / {}\n", profiles.len(), MAX_PROFILES));
    out.push_str("    Origen de las muestras    : contador de programa del frame de IRQ0\n");
    out.push_str("    Granularidad              : 10 ms por muestra (PIT 100 Hz)\n");

    out.push_str("\n  >> PERFILES POR PROCESO (ordenado por muestras)\n");
    if profiles.is_empty() {
        out.push_str("    (sin muestras registradas)\n");
    } else {
        out.push_str("    pid   muestras  % total  usuario  kernel  ultimo RIP           pila\n");
        for p in profiles.iter() {
            let pct = if total > 0 { (p.samples * 100) / total } else { 0 };
            out.push_str(&format!(
                "    {:<5} {:<9} {:<7} {:<8} {:<7} 0x{:<17x} 0x{:x}\n",
                p.pid, p.samples, pct, p.user_samples, p.kernel_samples, p.last_rip, p.last_rsp
            ));
        }

        // [CICLO v6.x] Puntos calientes por FUNCION DEL ELF (no por pagina):
        // cada muestra tomada en Ring 3 se resuelve contra la tabla .symtab de
        // la imagen del proceso, de modo que el perfil nombra la funcion real.
        let mut hot: Vec<(u32, u32, u64, u32)> = Vec::new(); // (hits, imagen, direccion, pid)
        for p in profiles.iter() {
            for (i, h) in p.sym_hits.iter().enumerate() {
                if *h == 0 { continue; }
                let addr = crate::system::symbols::symbol_info(p.sym_map_id, i)
                    .map(|(_, a, _)| a).unwrap_or(0);
                // Fusión con entradas previas de la misma imagen/símbolo
                let mut merged = false;
                for e in hot.iter_mut() {
                    if e.1 == p.sym_map_id && e.3 == p.pid as u32 && e.0 != 0 && e.2 == addr {
                        e.0 = e.0.saturating_add(*h);
                        merged = true;
                        break;
                    }
                }
                if !merged {
                    hot.push((*h, p.sym_map_id, addr, p.pid as u32));
                }
            }
        }
        let total_user: u64 = profiles.iter().map(|p| p.user_samples).sum();
        let total_kernel: u64 = profiles.iter().map(|p| p.kernel_samples).sum();
        out.push_str("\n  >> PUNTOS CALIENTES POR FUNCION DEL ELF (muestras de Ring 3)\n");
        if hot.is_empty() {
            out.push_str("    (sin muestras de Ring 3 atribuidas: los procesos muestreados\n");
            out.push_str("     consumieron CPU dentro del kernel; ejecute una carga de usuario)\n");
        } else {
            hot.sort_by(|a, b| b.0.cmp(&a.0));
            let sum: u64 = hot.iter().map(|h| h.0 as u64).sum();
            out.push_str("    muestras  %    pid  direccion           funcion\n");
            for (hits, map_id, addr, pid) in hot.iter().take(10) {
                let pct = if sum > 0 { (hits * 100) / sum as u32 } else { 0 };
                let name = crate::system::symbols::symbol_info(*map_id, 0)
                    .map(|_| ()).map(|_| ());
                let _ = name;
                let sym_name = crate::system::symbols::name_at_address(*map_id, *addr)
                    .unwrap_or_else(|| String::from("<desconocido>"));
                out.push_str(&format!("    {:<8}  {:<3}  {:<4} 0x{:016x}  {}\n", hits, pct, pid, addr, sym_name));
            }
            out.push_str(&format!(
                "    ({} muestras de Ring 3 atribuidas; {} en Ring 0)\n", sum, total_kernel));
        }
        // Resumen por proceso del símbolo dominante
        out.push_str("\n  >> SIMBOLO DOMINANTE POR PROCESO\n");
        for p in profiles.iter().take(4) {
            let mut best: (u32, u64) = (0, 0);
            for (i, h) in p.sym_hits.iter().enumerate() {
                if *h > best.0 {
                    let addr = crate::system::symbols::symbol_info(p.sym_map_id, i)
                        .map(|(_, a, _)| a).unwrap_or(0);
                    best = (*h, addr);
                }
            }
            if best.0 == 0 {
                out.push_str(&format!("    PID {:<5} ({} muestras: {} usuario / {} kernel, sin funciones atribuidas)\n",
                    p.pid, p.samples, p.user_samples, p.kernel_samples));
            } else {
                let sym_name = crate::system::symbols::name_at_address(p.sym_map_id, best.1)
                    .unwrap_or_else(|| String::from("<desconocido>"));
                out.push_str(&format!("    PID {:<5} {} muestras de usuario -> {}\n", p.pid, best.0, sym_name));
            }
        }
        out.push_str(&format!("    (reparto global: {} muestras de usuario / {} de kernel)\n", total_user, total_kernel));
    }

    out.push_str("\n  >> GUIA DE INTERPRETACION\n");
    out.push_str("    usuario   : porcentaje de muestras tomadas en Ring 3 (trabajo del proceso)\n");
    out.push_str("    kernel    : porcentaje de muestras dentro del kernel (syscalls, planificador)\n");
    out.push_str("    ultimo RIP: ultima direccion de instruccion observada del proceso\n");
    out.push_str("    funciones : atribucion con la tabla .symtab del ELF (/proc/<pid>/symbols)\n");
    out.push_str("    Ring 3    : solo las muestras de usuario pueden nombrar funciones del ELF\n");

    out.push_str("\n[DEVSUITE-OPERATIONAL] Profiler de CPU por proceso operativo.\n");
    out
}

pub fn get_dbg_report() -> String {
    let mut out = String::new();
    out.push_str("==============================================================\n");
    out.push_str("  CANAL DE DEPURACION DEL KERNEL (/proc/dbg)\n");
    out.push_str("==============================================================\n\n");
    out.push_str("  >> REGISTRO DE DEPURACION\n");
    out.push_str(&format!("    Trazador de syscalls      : {}\n", if tracing_enabled() { "ACTIVO" } else { "INACTIVO" }));
    out.push_str(&format!("    Profiler de CPU           : {}\n",
        if PROFILER.try_lock().map(|g| g.enabled).unwrap_or(false) { "ACTIVO" } else { "INACTIVO" }));
    out.push_str(&format!("    Muestras acumuladas       : {}\n", total_samples()));
    out.push_str(&format!("    TSC                       : {} MHz\n", tsc_mhz()));
    out.push_str(&format!("    Procesos vivos            : {}\n", crate::process::active_process_count()));
    out.push_str("\n  >> COMANDOS DE LA SUITE\n");
    out.push_str("    trace on | trace off      : controla el trazador de syscalls\n");
    out.push_str("    trace                     : volcado de las ultimas trazas\n");
    out.push_str("    profiler on | profiler off: controla el muestreo de CPU\n");
    out.push_str("    profiler                  : tabla de perfiles por proceso\n");
    out.push_str("    /bin/dbg <pid> [accion]   : depurador de Ring 3 (shell, maps, mem, syscalls)\n");
    out.push_str("\n[DEVSUITE-OPERATIONAL] Canal de depuracion del kernel operativo.\n");
    out
}
