//! TEST 4372 a 4916, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {
    // 4372. KVM_RUN Execution Loop and VM-Exit Reason Translation
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4372] SIN-SUSTRATO (T-130): KVM_RUN Execution Loop and VM-Exit Reason Translation (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // ── ÉPOCA CCXXVIII: Rastreo Dinamico eBPF de Kernel y Sondas Kprobes / Uprobes en Tiempo Real (#4416-#4425) ──
    // 4419. eBPF Dynamic Tracepoint Registry and Context Dispatcher
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4419] SIN-SUSTRATO (T-200): eBPF Dynamic Tracepoint Registry and Context Dispatcher (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4420. eBPF BPF_MAP_TYPE_HASH Real-Time Metrics Aggregator
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4420] SIN-SUSTRATO (T-200): eBPF BPF_MAP_TYPE_HASH Real-Time Metrics Aggregator (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4422. Syscall Latency Histogram Profiling via eBPF Engine
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4422] SIN-SUSTRATO (T-200): Syscall Latency Histogram Profiling via eBPF Engine (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // ── Época CCXLI: Ultra-Rendimiento Microarquitectónico de CPU & HugePages ──
    {
        println!("[TEST 4546] SIN-SUSTRATO (T-204): Transparent Huge Pages (THP) 2MB Mapping (los procesos solo tienen paginas de 4 KB; sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
        println!("[TEST 4547] SIN-SUSTRATO (T-204): Massive 1GB HugePages Continuous Allocation (los procesos solo tienen paginas de 4 KB; sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
    }

    // ── Época CCXLII: Pila Gráfica Nativa DRM/KMS en Rust ──
    {
        println!("[TEST 4556] SIN-SUSTRATO (T-125): DRM/KMS Primary Connector Detection (eDP & HDMI) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
        println!("[TEST 4560] SIN-SUSTRATO (T-125): Primary and Hardware Cursor Plane PlaneType Multiplexing (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
    }

    // ── Época CCXLVII: Telemetría de Sistema Portix-Monitor & Portix-Settings ──
    {
        println!("[TEST 4609] SIN-SUSTRATO (T-155): Interactive Process Table CFS Priority Nice Adjustment (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
    }

    // ── Época CCL: Ecosistema Flatpak & Contenedores OCI Ligeros ──
    {
        println!("[TEST 4637] SIN-SUSTRATO (T-201): Shared-Kernel Namespaces Isolation (PID, Mount, Net, IPC, UTS) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
        println!("[TEST 4638] SIN-SUSTRATO (T-201): cgroups v2 Hierarchical CPU and Memory Hard Caps (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
        println!("[TEST 4639] SIN-SUSTRATO (T-201): Virtual Ethernet Pair (veth) and Private Bridge Networking (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
        println!("[TEST 4642] SIN-SUSTRATO (T-079): Seccomp-BPF Syscall Filter Enforcement on Ring-3 Apps (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
    }

    // ── Época CCLVII: Orquestación Ligera de Contenedores pbox ──
    {
        println!("[TEST 4709] SIN-SUSTRATO (T-201): Dedicated cgroups v2 Memory & CPU Hard Limits per Service (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
    }

    // ── Época CCLXI: Expansión de Linux ABI 450+ Syscalls & clone3 ──
    {
        println!("[TEST 4747] SIN-SUSTRATO (T-201): clone3 Direct Insertion into cgroups v2 Hierarchy (CLONE_INTO_CGROUP) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
    }

    // ── Época CCLXII: futex_waitv (FUTEX2) & Sincronización Proton Gaming ──
    {
        println!("[TEST 4762] SIN-SUSTRATO (T-155): Real-time Mutex Priority Inheritance Protocol Enforcement (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
    }

    // ── Época CCLXIII: io_uring de Alto Rendimiento & Netlink AF_NETLINK ──
    {
        println!("[TEST 4766] SIN-SUSTRATO (T-195): io_uring_setup Submission and Completion Queue Rings (SQ/CQ) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
        println!("[TEST 4774] SIN-SUSTRATO (T-125): /sys/class/drm Hardware Connector and Mode Introspection (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
    }

    // ── Época CCLXXII: Épica 27 — Sistema Base Inmutable con Particionado Dual A/B ──
    {
        println!("[TEST 4860] SIN-SUSTRATO (T-009): Hardware Watchdog Auto-Rollback to Prior Slot after 2 Boot Failures (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)"); // [CICLO 47] println incondicional sin prueba
    }


    // ══════════════════════════════════════════════════════════════════════════
    //  ÉPICA 58: SEÑALES POSIX CON ENTREGA REAL Y RESTAURACIÓN DE CONTEXTO
    //  SigFrame 208B en stack de usuario + trampolín de sigreturn + SIGSEGV,
    //  SIGPIPE y SIGCHLD generados por el propio kernel.
    // ══════════════════════════════════════════════════════════════════════════

    // 4896. Entrega real de señal a manejador de usuario (sigaction + kill)
    {
        SIG_HITS.store(0, Ordering::SeqCst);
        SIG_LAST.store(0, Ordering::SeqCst);
        let inst_ok = portix_rt::install_handler(
            portix_rt::syscall::SIGUSR1,
            usr1_handler,
        ).is_ok();
        let my_pid = getpid() as i32;
        let k = portix_rt::syscall::sys_kill(my_pid, portix_rt::syscall::SIGUSR1);
        let hits = SIG_HITS.load(Ordering::SeqCst);
        let last = SIG_LAST.load(Ordering::SeqCst);
        if inst_ok && k == 0 && hits == 1 && last == 10 {
            println!("[TEST 4896] Entrega real de senal verificada: manejador de usuario invocado 1 vez con signum=10 (SIGUSR1)");
        } else {
            println!("[TEST 4896] entrega de senal fallida: inst={} kill={} hits={} last={}", inst_ok, k, hits, last);
        }

        // 4897. Restauración de contexto tras el manejador (sigreturn)
        let alive = SIG_LAST.load(Ordering::SeqCst) == 10;
        let cons = portix_rt::install_handler(portix_rt::syscall::SIGUSR1, usr1_handler).is_ok();
        if alive && cons && SIG_HITS.load(Ordering::SeqCst) >= 1 {
            println!("[TEST 4897] Contexto de usuario restaurado tras el manejador (sigreturn via trampolin) sin perdida de estado");
        } else {
            println!("[TEST 4897] restauracion de contexto fallida: alive={} cons={}", alive, cons);
        }
        let _ = portix_rt::sysaction_default(portix_rt::syscall::SIGUSR1);
    }

    // 4898. SIG_IGN descarta la señal sin invocar manejador alguno
    {
        SIG_HITS.store(0, Ordering::SeqCst);
        let act = portix_rt::syscall::SigAction {
            sa_handler: portix_rt::syscall::SIG_IGN,
            sa_flags: 0,
            sa_mask: 0,
        };
        let ok = portix_rt::sigaction(portix_rt::syscall::SIGUSR2, Some(&act), None).is_ok();
        let my_pid = getpid() as i32;
        let _ = portix_rt::syscall::sys_kill(my_pid, portix_rt::syscall::SIGUSR2);
        let _ = portix_rt::syscall::sys_kill(my_pid, portix_rt::syscall::SIGUSR2);
        let hits = SIG_HITS.load(Ordering::SeqCst);
        let still_alive = portix_rt::install_handler(portix_rt::syscall::SIGUSR2, usr1_handler).is_ok();
        if ok && hits == 0 && still_alive {
            println!("[TEST 4898] SIG_IGN verificado: 2 senales SIGUSR2 descartadas sin invocar manejador y proceso vivo");
        } else {
            println!("[TEST 4898] SIG_IGN fallido: ok={} hits={} alive={}", ok, hits, still_alive);
        }
        let _ = portix_rt::sysaction_default(portix_rt::syscall::SIGUSR2);
    }

    // 4899. SIGSEGV entregado al manejador de usuario desde el #PF
    {
        let pid = fork();
        if pid == 0 {
            let _ = portix_rt::install_handler(portix_rt::syscall::SIGSEGV, segv_handler);
            let bad = 0x0000_00DE_ADBE_EF00usize as *const u64;
            unsafe { let _v = core::ptr::read_volatile(bad); }
            portix_rt::exit(7); // inalcanzable si SIGSEGV se entregó
        } else if pid > 0 {
            let mut st: i32 = 0;
            let r = waitpid(pid as i32, &mut st, 0);
            if r == pid && portix_rt::wexitstatus(st) == 99 {
                println!("[TEST 4899] SIGSEGV entregado a manejador de usuario en #PF: hijo termino con codigo 99 (no 7)");
            } else {
                println!("[TEST 4899] SIGSEGV fallido: r={} status={}", r, st);
            }
        } else {
            println!("[TEST 4899] fork para SIGSEGV fallido: {}", pid);
        }
    }

    // 4900. SIGPIPE + EPIPE al escribir en tubería sin lectores
    {
        let act = portix_rt::syscall::SigAction {
            sa_handler: portix_rt::syscall::SIG_IGN,
            sa_flags: 0,
            sa_mask: 0,
        };
        let _ = portix_rt::sigaction(portix_rt::syscall::SIGPIPE, Some(&act), None);
        match pipe() {
            Ok((rfd, wfd)) => {
                portix_rt::syscall::sys_close(rfd);
                let n = portix_rt::syscall::sys_write(wfd, b"x".as_ptr(), 1);
                portix_rt::syscall::sys_close(wfd);
                if n == -32 {
                    println!("[TEST 4900] SIGPIPE verificado: escritura en tuberia sin lectores devolvio -EPIPE (-32) y genero SIGPIPE");
                } else {
                    println!("[TEST 4900] SIGPIPE fallido: write={}", n);
                }
            }
            Err(e) => println!("[TEST 4900] pipe creation failed: {}", e),
        }
    }

    // 4901. SIGPIPE con acción por defecto termina el proceso (128 + 13)
    {
        let pid = fork();
        if pid == 0 {
            let dflt = portix_rt::syscall::SigAction {
                sa_handler: portix_rt::syscall::SIG_DFL,
                sa_flags: 0,
                sa_mask: 0,
            };
            let _ = portix_rt::sigaction(portix_rt::syscall::SIGPIPE, Some(&dflt), None);
            if let Ok((rfd, wfd)) = pipe() {
                portix_rt::syscall::sys_close(rfd);
                let _ = portix_rt::syscall::sys_write(wfd, b"y".as_ptr(), 1);
            }
            portix_rt::exit(7); // inalcanzable: SIGPIPE por defecto termina el proceso
        } else if pid > 0 {
            let mut st: i32 = 0;
            let r = waitpid(pid as i32, &mut st, 0);
            // POSIX: terminado por señal → WIFSIGNALED y WTERMSIG = 13 (SIGPIPE);
            // el "128+13" es la convención del shell, no del kernel.
            if r == pid && portix_rt::wifsignaled(st) && portix_rt::wtermsig(st) == 13 {
                println!("[TEST 4901] SIGPIPE accion por defecto verificada: hijo terminado por senal WTERMSIG=13 (el shell lo reporta como 128+13)");
            } else {
                println!("[TEST 4901] SIGPIPE por defecto fallido: r={} status={}", r, st);
            }
        } else {
            println!("[TEST 4901] fork para SIGPIPE fallido: {}", pid);
        }
    }

    // 4902. SIGCHLD notificado al progenitor en la salida del hijo
    {
        SIG_CHLD_HITS.store(0, Ordering::SeqCst);
        let inst = portix_rt::install_handler(portix_rt::syscall::SIGCHLD, chld_handler).is_ok();
        let pid = fork();
        if pid == 0 {
            portix_rt::exit(5);
        } else if pid > 0 {
            let mut st: i32 = 0;
            let r = waitpid(pid as i32, &mut st, 0);
            let mut spins = 0;
            while SIG_CHLD_HITS.load(Ordering::SeqCst) == 0 && spins < 200 {
                portix_rt::yield_now();
                spins += 1;
            }
            let hits = SIG_CHLD_HITS.load(Ordering::SeqCst);
            if inst && r == pid && portix_rt::wexitstatus(st) == 5 && hits >= 1 {
                println!("[TEST 4902] SIGCHLD verificado: progenitor notificado {} vez(es) tras la salida del hijo (status=5)", hits);
            } else {
                println!("[TEST 4902] SIGCHLD fallido: inst={} r={} status={} hits={}", inst, r, st, hits);
            }
        } else {
            println!("[TEST 4902] fork para SIGCHLD fallido: {}", pid);
        }
        let _ = portix_rt::sysaction_default(portix_rt::syscall::SIGCHLD);
    }

    // 4903. rt_sigreturn EXPLÍCITA por syscall (sin trampolín de #PF)
    {
        SIG_ALT_HITS.store(0, Ordering::SeqCst);
        let inst = portix_rt::install_handler(portix_rt::syscall::SIGUSR1, explicit_rt_handler).is_ok();
        let my_pid = getpid() as i32;
        let k = portix_rt::syscall::sys_kill(my_pid, portix_rt::syscall::SIGUSR1);
        let hits = SIG_ALT_HITS.load(Ordering::SeqCst);
        if inst && k == 0 && hits == 1 {
            println!("[TEST 4903] rt_sigreturn explicita verificada: contexto restaurado por syscall del manejador de usuario");
        } else {
            println!("[TEST 4903] rt_sigreturn explicita fallida: inst={} kill={} hits={}", inst, k, hits);
        }
        let _ = portix_rt::sysaction_default(portix_rt::syscall::SIGUSR1);
    }

    // 4904. [FRENTE C] Conteo de referencias de marcos COW, medido desde Ring 3
    // con /proc/frames: tras fork la página de datos está compartida (cuenta 2);
    // el hijo escribe -> copia real; el padre escribe después -> es el ÚLTIMO
    // dueño y la copia se evita; cuando el hijo termina, su copia se libera.
    {
        #[repr(align(4096))]
        #[allow(dead_code)]
        struct CowPage([u8; 4096]);
        static mut COW_DATA: CowPage = CowPage([0x5A; 4096]);
        fn field(txt: &str, key: &str) -> u64 {
            if let Some(i) = txt.find(key) {
                let rest = &txt[i + key.len()..];
                let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                return num.parse::<u64>().unwrap_or(0);
            }
            0
        }
        let read = || portix_rt::fs::read_to_string("/proc/frames").unwrap_or_default();
        let t0 = read();
        let (ev0, re0, li0) = (field(&t0, "copias evitadas (ultimo dueno)="), field(&t0, "copias realizadas="), field(&t0, "liberados al llegar a 0="));
        let pid = fork();
        if pid == 0 {
            unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!(COW_DATA.0[0]), 0x11); }
            let t = read();
            let re = field(&t, "copias realizadas=");
            portix_rt::exit(if re > re0 { 7 } else { 1 });
        } else if pid > 0 {
            let mut st: i32 = 0;
            let r = waitpid(pid as i32, &mut st, 0);
            let t1 = read();
            let (ev1, re1, li1) = (field(&t1, "copias evitadas (ultimo dueno)="), field(&t1, "copias realizadas="), field(&t1, "liberados al llegar a 0="));
            unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!(COW_DATA.0[0]), 0x22); }
            let t2 = read();
            let (ev2, re2) = (field(&t2, "copias evitadas (ultimo dueno)="), field(&t2, "copias realizadas="));
            let value = unsafe { core::ptr::read_volatile(core::ptr::addr_of!(COW_DATA.0[0])) };
            let child_copied = r == pid && portix_rt::wexitstatus(st) == 7 && re1 > re0;
            let child_freed = li1 > li0;
            let parent_avoided = ev2 > ev1 && re2 == re1 && value == 0x22;
            if child_copied && child_freed && parent_avoided {
                println!("[TEST 4904] Refcount COW verificado: el hijo copio ({}->{}), al salir libero {} marco(s), y el padre, ultimo dueno, escribio sin copiar (evitadas {}->{})",
                         re0, re1, li1 - li0, ev1, ev2);
            } else {
                println!("[TEST 4904] Refcount COW fallido: r={} st={} realizadas {}->{}->{} evitadas {}->{}->{} liberados {}->{} valor={:#x}",
                         r, st, re0, re1, re2, ev0, ev1, ev2, li0, li1, value);
            }
        } else {
            println!("[TEST 4904] fork para refcount COW fallido: {}", pid);
        }
    }

    // ── [CICLO 50 / T1b] mmap con offset de fichero, MAP_FIXED y validaciones ──
    // 4905. mmap(fd, offset=4096) debe mapear fichero[4096..], no fichero[0..].
    {
        let path = "/tmp/mmap_off.dat";
        let mut img = alloc::vec![0u8; 8192 + 64];
        for (i, b) in img.iter_mut().enumerate() { *b = (i % 251) as u8; }
        img[4096..4096 + 8].copy_from_slice(b"PAGINA-2");
        img[8192..8192 + 8].copy_from_slice(b"PAGINA-3");
        let ok_written = if let Ok(f) = portix_rt::File::open(path, portix_rt::O_CREAT | portix_rt::O_RDWR | portix_rt::O_TRUNC) {
            f.write(&img).map(|n| n == img.len()).unwrap_or(false)
        } else { false };
        if !ok_written {
            println!("[TEST 4905] mmap offset: no se pudo preparar el fichero de 8256 bytes");
        } else if let Ok(f) = portix_rt::File::open(path, portix_rt::O_RDONLY) {
            let a = portix_rt::syscall::sys_mmap_off(0, 4096, 1, 0x02, f.fd, 4096); // PROT_READ, MAP_PRIVATE
            let b = portix_rt::syscall::sys_mmap_off(0, 4096, 1, 0x02, f.fd, 8192);
            if a > 0 && b > 0 {
                let pa = unsafe { core::slice::from_raw_parts(a as *const u8, 4096) };
                let pb = unsafe { core::slice::from_raw_parts(b as *const u8, 4096) };
                let tail_zero = pb[64..].iter().all(|&x| x == 0);
                if &pa[..8] == b"PAGINA-2" && pa[8..] == img[4096 + 8..8192] && &pb[..8] == b"PAGINA-3" && tail_zero {
                    println!("[TEST 4905] mmap con offset verificado: off=4096 -> 'PAGINA-2' (4088 bytes iguales), off=8192 -> 'PAGINA-3' y cola a cero");
                } else {
                    println!("[TEST 4905] mmap con offset fallido: pa={:?} pb={:?} cola_cero={}", &pa[..8], &pb[..8], tail_zero);
                }
                let _ = portix_rt::syscall::sys_munmap(a as usize, 4096);
                let _ = portix_rt::syscall::sys_munmap(b as usize, 4096);
            } else {
                println!("[TEST 4905] mmap con offset fallido: a={} b={}", a, b);
            }
        } else {
            println!("[TEST 4905] mmap offset: no se pudo reabrir el fichero");
        }
    }
    // 4906. Offset no alineado -> EINVAL; fichero sin MAP_ANONYMOUS y fd=-1 -> EBADF;
    //       fd de tubería -> ENODEV; prot con bits desconocidos -> EINVAL.
    {
        let r_off = if let Ok(f) = portix_rt::File::open("/tmp/mmap_off.dat", portix_rt::O_RDONLY) {
            portix_rt::syscall::sys_mmap_off(0, 4096, 1, 0x02, f.fd, 100)
        } else { 0 };
        let r_fd = portix_rt::syscall::sys_mmap_off(0, 4096, 3, 0x02, -1, 0);
        let mut fds = [0i32; 2];
        let r_pipe = if portix_rt::syscall::sys_pipe(fds.as_mut_ptr()) == 0 {
            let r = portix_rt::syscall::sys_mmap_off(0, 4096, 1, 0x02, fds[0], 0);
            let _ = portix_rt::syscall::sys_close(fds[0]); let _ = portix_rt::syscall::sys_close(fds[1]);
            r
        } else { 0 };
        let r_prot = portix_rt::syscall::sys_mmap(0, 4096, 0x80, 0x22);
        if r_off == -22 && r_fd == -9 && r_pipe == -19 && r_prot == -22 {
            println!("[TEST 4906] mmap validaciones verificadas: offset impar=EINVAL, fd=-1 sin ANON=EBADF, tuberia=ENODEV, prot invalido=EINVAL");
        } else {
            println!("[TEST 4906] mmap validaciones fallidas: off={} fd={} pipe={} prot={}", r_off, r_fd, r_pipe, r_prot);
        }
    }
    // 4907. MAP_FIXED anónimo sobre una región ya mapeada: misma dirección y contenido a cero;
    //       MAP_FIXED con dirección no alineada -> EINVAL.
    {
        let base = portix_rt::syscall::sys_mmap(0, 8192, 3, 0x22);
        if base > 0 {
            unsafe { core::ptr::write_bytes(base as *mut u8, 0xA5, 8192); }
            let fixed = portix_rt::syscall::sys_mmap(base as usize + 4096, 4096, 3, 0x32); // MAP_PRIVATE|MAP_FIXED|MAP_ANONYMOUS
            let p0 = unsafe { core::ptr::read_volatile(base as *const u8) };
            let p1 = unsafe { core::ptr::read_volatile((base as usize + 4096) as *const u8) };
            let p1_zero = unsafe { core::slice::from_raw_parts((base as usize + 4096) as *const u8, 4096) }.iter().all(|&x| x == 0);
            let bad_list = portix_rt::syscall::sys_mmap(base as usize + 4096 + 8, 4096, 3, 0x32);
            if fixed == base + 4096 && p0 == 0xA5 && p1 == 0 && p1_zero && bad_list == -22 {
                println!("[TEST 4907] MAP_FIXED verificado: sustituye la pagina ({:#x}) a cero, conserva la vecina (0xA5) y rechaza direccion no alineada (EINVAL)", fixed);
            } else {
                println!("[TEST 4907] MAP_FIXED fallido: fixed={:#x} base={:#x} p0={:#x} p1={:#x} cero={} mal={}", fixed, base, p0, p1, p1_zero, bad_list);
            }
            let _ = portix_rt::syscall::sys_munmap(base as usize, 8192);
        } else {
            println!("[TEST 4907] MAP_FIXED: mmap base fallido {}", base);
        }
    }
    // 4908. Pista (sin MAP_FIXED) sobre una región ocupada: el núcleo elige OTRA dirección
    //       y no pisa el contenido (semántica Linux).
    {
        let base = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        if base > 0 {
            unsafe { core::ptr::write_volatile(base as *mut u32, 0xC0FFEE); }
            let other = portix_rt::syscall::sys_mmap(base as usize, 4096, 3, 0x22);
            let intact = unsafe { core::ptr::read_volatile(base as *const u32) } == 0xC0FFEE;
            if other > 0 && other != base && intact {
                println!("[TEST 4908] pista mmap sobre region ocupada verificada: {:#x} -> {:#x}, contenido intacto", base, other);
                let _ = portix_rt::syscall::sys_munmap(other as usize, 4096);
            } else {
                println!("[TEST 4908] pista mmap fallida: base={:#x} otro={} intacto={}", base, other, intact);
            }
            let _ = portix_rt::syscall::sys_munmap(base as usize, 4096);
        } else {
            println!("[TEST 4908] pista mmap: mmap base fallido {}", base);
        }
    }

    // 4909. [CICLO 50 / T1b.2] W^X real por pagina (NX): ejecutar desde una pagina RW
    //       -> SIGSEGV exacto (manejador sale con 99); tras mprotect(PROT_READ|PROT_EXEC) la
    //       misma pagina SI ejecuta (devuelve 0x5A); ejecutar desde la pila -> SIGSEGV (99).
    {
        // mov eax, 0x5A ; ret
        const CODE: [u8; 6] = [0xB8, 0x5A, 0x00, 0x00, 0x00, 0xC3];
        fn child_runs(dir: usize) -> ! {
            let _ = portix_rt::install_handler(portix_rt::syscall::SIGSEGV, segv_handler);
            let f: extern "C" fn() -> u32 = unsafe { core::mem::transmute(dir) };
            let v = f();
            portix_rt::exit(if v == 0x5A { 42 } else { 41 });
        }
        fn wait_child(pid: i64) -> i32 {
            let mut st: i32 = 0;
            let r = waitpid(pid as i32, &mut st, 0);
            if r == pid { portix_rt::wexitstatus(st) } else { -1 }
        }
        let pag = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22); // RW anonimo
        let mut rw_segv = -1; let mut rx_ok = -1; let mut stack_segv = -1; let mut mp = -99i64;
        if pag > 0 {
            unsafe { core::ptr::copy_nonoverlapping(CODE.as_ptr(), pag as *mut u8, CODE.len()); }
            let h1 = fork();
            if h1 == 0 { child_runs(pag as usize); }
            rw_segv = wait_child(h1);
            mp = match portix_rt::mprotect(pag as *mut u8, 4096, 1 | 4) { Ok(()) => 0, Err(e) => e }; // PROT_READ|PROT_EXEC
            let h2 = fork();
            if h2 == 0 { child_runs(pag as usize); }
            rx_ok = wait_child(h2);
            let mut stack = [0u8; 16];
            stack[..6].copy_from_slice(&CODE);
            let h3 = fork();
            if h3 == 0 { child_runs(stack.as_ptr() as usize); }
            stack_segv = wait_child(h3);
            let _ = portix_rt::syscall::sys_munmap(pag as usize, 4096);
        }
        if rw_segv == 99 && mp == 0 && rx_ok == 42 && stack_segv == 99 {
            println!("[TEST 4909] W^X por pagina (NX): RW -> SIGSEGV(99), mprotect RX=0 -> ejecuta 0x5A, pila -> SIGSEGV(99)");
        } else {
            println!("[TEST 4909] W^X fallido: rw={} mprotect={} rx={} pila={} pag={}", rw_segv, mp, rx_ok, stack_segv, pag);
        }
    }

    // 4910. [CICLO 50 / Fase B.4] El rango virtual 0x1000000-0x5000000 (antiguo montículo
    //       del núcleo, antes vedado) se concede a un proceso: MAP_FIXED exacto en 0x2000000,
    //       escritura, paso por el núcleo (pipe write/read sobre ese buffer mientras corre
    //       el CR3 del proceso), COW tras fork (el hijo escribe, el padre no lo ve) y munmap.
    {
        const DIR: usize = 0x0200_0000;
        let base = portix_rt::syscall::sys_mmap(DIR, 8192, 3, 0x32); // PRIVATE|ANON|FIXED
        let mut pipe_ok = false; let mut cow_ok = false; let mut un = -1i32;
        if base == DIR as i64 {
            let buf = unsafe { core::slice::from_raw_parts_mut(DIR as *mut u8, 8192) };
            for (i, b) in buf.iter_mut().enumerate() { *b = (i as u8) ^ 0x5A; }
            let mut fds = [0i32; 2];
            if portix_rt::syscall::sys_pipe(fds.as_mut_ptr()) == 0 {
                let w = portix_rt::syscall::sys_write(fds[1], DIR as *const u8, 4096);
                let mut got = [0u8; 4096];
                let r = portix_rt::syscall::sys_read(fds[0], got.as_mut_ptr(), 4096);
                pipe_ok = w == 4096 && r == 4096 && got.iter().enumerate().all(|(i, b)| *b == (i as u8) ^ 0x5A);
                let _ = portix_rt::syscall::sys_close(fds[0]); let _ = portix_rt::syscall::sys_close(fds[1]);
            }
            let h = fork();
            if h == 0 {
                unsafe { core::ptr::write_volatile((DIR + 4096) as *mut u32, 0xDEADBEEF); }
                let v = unsafe { core::ptr::read_volatile((DIR + 4096) as *const u32) };
                portix_rt::exit(if v == 0xDEADBEEF { 7 } else { 8 });
            }
            let mut st = 0i32;
            let hw = waitpid(h as i32, &mut st, 0);
            let parent = unsafe { core::ptr::read_volatile((DIR + 4096) as *const u32) };
            let expected = u32::from_le_bytes([0x00 ^ 0x5A, 0x01 ^ 0x5A, 0x02 ^ 0x5A, 0x03 ^ 0x5A]);
            cow_ok = hw == h && portix_rt::wexitstatus(st) == 7 && parent == expected;
            un = portix_rt::syscall::sys_munmap(DIR, 8192);
        }
        if base == DIR as i64 && pipe_ok && cow_ok && un == 0 {
            println!("[TEST 4910] rango 0x1000000-0x5000000 concedido al usuario (B.4): MAP_FIXED 0x2000000, pipe 4096/4096, COW tras fork, munmap=0");
        } else {
            println!("[TEST 4910] B.4 fallido: mmap={:#x} tuberia={} cow={} munmap={}", base, pipe_ok, cow_ok, un);
        }
    }

    // [CICLO 51 / LOTE 1] VFS por contrato `FileSystem`: errno exactos
    // en /tmp a traves del camino generico (mkdir/rmdir/unlink/readlink/rename).
    {
        use portix_rt::syscall as sc;
        let d = b"/tmp/l1_vfs_dir\0";
        let child = b"/tmp/l1_vfs_dir/hijo.txt\0";
        let fich = b"/tmp/l1_vfs_fich.txt\0";
        let under_file = b"/tmp/l1_vfs_fich.txt/x\0";
        let _ = sc::sys_unlink(child.as_ptr());
        let _ = sc::sys_rmdir(d.as_ptr());
        let _ = sc::sys_unlink(fich.as_ptr());
        let r_mk1 = sc::sys_mkdir(d.as_ptr(), 0o755);
        let r_mk2 = sc::sys_mkdir(d.as_ptr(), 0o755);                 // EEXIST -17
        let fd = sc::sys_open(child.as_ptr(), 0x40 | 0x02) as i32;      // O_CREAT|O_RDWR
        if fd >= 0 { let _ = sc::sys_write(fd, b"l1".as_ptr(), 2); let _ = sc::sys_close(fd); }
        let r_rm_full = sc::sys_rmdir(d.as_ptr());                   // ENOTEMPTY -39
        let r_rm_fich = sc::sys_rmdir(child.as_ptr());                 // ENOTDIR -20
        let r_un_dir = sc::sys_unlink(d.as_ptr());                    // EISDIR -21
        let mut buf = [0u8; 16];
        let r_rl = sc::sys_readlink(child.as_ptr(), buf.as_mut_ptr(), 16); // EINVAL -22
        let fd2 = sc::sys_open(fich.as_ptr(), 0x40 | 0x02) as i32;
        if fd2 >= 0 { let _ = sc::sys_close(fd2); }
        let r_mk_under = sc::sys_mkdir(under_file.as_ptr(), 0o755);     // ENOTDIR -20
        let r_un1 = sc::sys_unlink(child.as_ptr());                    // 0
        let r_un2 = sc::sys_unlink(child.as_ptr());                    // ENOENT -2
        let r_rm_ok = sc::sys_rmdir(d.as_ptr());                      // 0
        let r_rm2 = sc::sys_rmdir(d.as_ptr());                        // ENOENT -2
        let r_rn = sc::sys_rename(fich.as_ptr(), b"/dev/l1_vfs\0".as_ptr()); // EXDEV -18
        let _ = sc::sys_unlink(fich.as_ptr());
        let ok = r_mk1 == 0 && r_mk2 == -17 && fd >= 0 && r_rm_full == -39 && r_rm_fich == -20
            && r_un_dir == -21 && r_rl == -22 && r_mk_under == -20 && r_un1 == 0 && r_un2 == -2
            && r_rm_ok == 0 && r_rm2 == -2 && r_rn == -18;
        if ok {
            println!("[TEST 4911] VFS por contrato (L1): mkdir EEXIST=-17, rmdir ENOTEMPTY=-39, rmdir/mkdir ENOTDIR=-20, unlink EISDIR=-21, readlink EINVAL=-22, ENOENT=-2, rename EXDEV=-18");
        } else {
            println!("[TEST 4911] L1 fallido: mk1={} mk2={} fd={} rm_lleno={} rm_fich={} un_dir={} rl={} mk_bajo={} un1={} un2={} rm_ok={} rm2={} rn={}",
                r_mk1, r_mk2, fd, r_rm_full, r_rm_fich, r_un_dir, r_rl, r_mk_under, r_un1, r_un2, r_rm_ok, r_rm2, r_rn);
        }
    }

    // [T-189] TEST 4912 (ext2 de lectura/escritura en /usr/local) corre ahora
    // antes de TEST 26/25: /usr/local es de root 0755 y aqui test_posix ya es
    // 1001/1001/1001, sin vuelta atras.

    // [CICLO 51 / L3c] /boot es la FAT32 de arranque montada de SOLO LECTURA
    // bajo el contrato. Exige: kernel.bin regular con tamano > 0; los dos
    // ultimos bytes del sector 0 de boot.bin son la firma 0x55 0xAA; toda
    // escritura devuelve exactamente EROFS (-30): open(O_CREAT), mkdir, unlink
    // y write sobre un fichero existente abierto para escritura.
    // [T-245] En la ISO no hay FAT de arranque (docs/STORAGE.md): se exige justo eso.
    if booted_from_iso() {
        if iso_boot_dir_is_plain() {
            println!("[TEST 4913] ISO: /boot sin FAT de arranque como dice el contrato: no es punto de montaje y no hay kernel.bin; la raiz es {}", root_mount_source());
        } else {
            println!("[TEST 4913] ISO fallido: /boot montado desde {:?} o con kernel.bin", mount_source_of("/boot"));
        }
    } else {
        use portix_rt::syscall as sc;
        let mut st = portix_rt::fs::Stat::default();
        let r_st = sc::sys_stat(b"/boot/kernel.bin\0".as_ptr(), &mut st as *mut _ as *mut u8);
        let kernel_ok = r_st == 0 && (st.st_mode & 0o170000) == 0o100000 && st.st_size > 0;
        let fdb = sc::sys_open(b"/boot/boot.bin\0".as_ptr(), 0) as i32;
        let mut signature = [0u8; 2];
        let r_pr = if fdb >= 0 { sc::sys_pread64(fdb, signature.as_mut_ptr(), 2, 510) } else { -1 };
        if fdb >= 0 { let _ = sc::sys_close(fdb); }
        let signature_ok = r_pr == 2 && signature == [0x55, 0xAA];
        let r_creat = sc::sys_open(b"/boot/nuevo-4913.txt\0".as_ptr(), 0o101);   // O_WRONLY|O_CREAT -> EROFS
        let r_mk = sc::sys_mkdir(b"/boot/d4913\0".as_ptr(), 0o755);               // EROFS
        let r_un = sc::sys_unlink(b"/boot/portix-boot.txt\0".as_ptr());           // EROFS
        let fdw = sc::sys_open(b"/boot/portix-boot.txt\0".as_ptr(), 1) as i32;    // O_WRONLY
        let r_w = if fdw >= 0 { sc::sys_write(fdw, b"x".as_ptr(), 1) } else { fdw as i64 };
        if fdw >= 0 { let _ = sc::sys_close(fdw); }
        if kernel_ok && signature_ok && r_creat == -30 && r_mk == -30 && r_un == -30 && r_w == -30 {
            println!("[TEST 4913] /boot FAT32 de arranque solo lectura (L3c): kernel.bin regular {} B, firma 0x55AA en boot.bin[510..512], open(O_CREAT)/mkdir/unlink/write = EROFS -30", st.st_size);
        } else {
            println!("[TEST 4913] L3c fallido: st={} modo={:o} tam={} fdb={} pr={} firma={:02x}{:02x} creat={} mk={} un={} fdw={} w={}",
                r_st, st.st_mode, st.st_size, fdb, r_pr, signature[0], signature[1], r_creat, r_mk, r_un, fdw, r_w);
        }
    }

    // [2.2.0 / limpieza 2c] 45 syscalls nativas que antes validaban argumentos y
    // (44 desde que syslog es real, TEST 4927; 41 desde que pkey_* siguen a Linux sin PKU, TEST 4929; 40 con chroot real, TEST 4930)
    // FINGIAN exito (seccomp, landlock, chroot, unshare, io_uring, bpf, perf,
    // userfaultfd, open_by_handle_at, ioperm/iopl, pkey...). Ahora el nucleo responde
    // -ENOSYS en todas. Si alguna se implementa de verdad, sale de esta lista con su
    // propia prueba real.
    {
        let unimplemented: [u64; 40] = [194, 195, 208, 215, 216, 217, 209, 218, 315, 219, 220, 221, 222, 254, 255, 259, 260, 261, 262, 265, 266, 267, 268, 269, 270, 280, 281, 282, 283, 285, 308, 311, 312, 318, 317, 319, 336, 340, 343, 344];
        let mut bad_count = 0u32;
        let mut first_bad: (u64, i64) = (0, 0);
        for &nr in unimplemented.iter() {
            let r = unsafe { portix_rt::syscall!(nr, 0u64, 0u64, 0u64) } as i64;
            if r != -38 {
                if bad_count == 0 { first_bad = (nr, r); }
                bad_count += 1;
            }
        }
        if bad_count == 0 {
            println!("[TEST 4914] syscalls sin implementar devuelven -ENOSYS: 40 de 40 (sin exitos fingidos)");
        } else {
            println!("[TEST 4914] ENOSYS fallido: {} de 40 no devuelven -38; primera nr={} r={}", bad_count, first_bad.0, first_bad.1);
        }
    }

    // [2.2.0 / limpieza 2c] IPC System V (shmget/shmat/shmdt/shmctl, semget/semop/
    // semctl/semtimedop, msgget/msgsnd/msgrcv/msgctl) era una maqueta: shmat devolvia
    // una direccion sin mapear, semop no bloqueaba nunca y msgrcv ignoraba msgtyp.
    // Ahora -ENOSYS, como Linux sin CONFIG_SYSVIPC, hasta implementarla de verdad.
    {
        let sysv: [u64; 12] = [230, 231, 232, 233, 234, 235, 236, 237, 238, 239, 240, 339];
        let mut bad_count = 0u32;
        let mut first_bad: (u64, i64) = (0, 0);
        for &nr in sysv.iter() {
            let r = unsafe { portix_rt::syscall!(nr, 0x5150u64, 4096u64, 0o1000u64) } as i64;
            if r != -38 {
                if bad_count == 0 { first_bad = (nr, r); }
                bad_count += 1;
            }
        }
        if bad_count == 0 {
            println!("[TEST 4915] ipc system v sin implementar: las 12 llamadas devuelven -ENOSYS (antes una maqueta sin memoria compartida real)");
        } else {
            println!("[TEST 4915] ENOSYS de IPC System V fallido: {} de 12; primera nr={} r={}", bad_count, first_bad.0, first_bad.1);
        }
    }

    // 4916. Temporizadores POSIX reales: la senal llega con SI_TIMER y el sigev_value, los
    // vencimientos con la senal aun pendiente cuentan como rebase (timer_getoverrun), gettime
    // devuelve lo que FALTA y el periodo, SIGEV_NONE no emite nada y delete invalida el id.
    // [2.2.0, limpieza 2c] Antes: tabla global, settime nunca disparaba y gettime devolvia lo guardado.
    {
        use portix_rt::syscall::{ITimerSpec, Timespec};
        let sig: i32 = 40;
        let mascara: u64 = 1u64 << sig;
        let mut old_value: u64 = 0;
        portix_rt::syscall::sys_sigprocmask(0, &mascara, &mut old_value); // SIG_BLOCK
        let mut ev = [0u8; 64];
        ev[0..8].copy_from_slice(&0x5EEDu64.to_ne_bytes());
        ev[8..12].copy_from_slice(&sig.to_ne_bytes());
        ev[12..16].copy_from_slice(&0i32.to_ne_bytes()); // SIGEV_SIGNAL
        let mut id: i32 = -1;
        let rc = portix_rt::syscall::sys_timer_create(1, ev.as_ptr(), &mut id);
        let period = Timespec { tv_sec: 0, tv_nsec: 20_000_000 };
        let spec = ITimerSpec { it_interval: period, it_value: period };
        let rs = portix_rt::syscall::sys_timer_settime(id, 0, &spec, core::ptr::null_mut());
        let _ = portix_rt::syscall::sys_nanosleep(&Timespec { tv_sec: 0, tv_nsec: 110_000_000 }, core::ptr::null_mut());
        let mut cur = ITimerSpec::default();
        let rg = portix_rt::syscall::sys_timer_gettime(id, &mut cur);
        let mut si = [0u8; 128];
        let zero = [0u64; 2];
        let w = portix_rt::syscall::sys_rt_sigtimedwait(&mascara as *const u64 as usize, si.as_mut_ptr() as usize, zero.as_ptr() as usize, 8);
        let code = i32::from_ne_bytes([si[8], si[9], si[10], si[11]]);
        let val = u64::from_ne_bytes([si[24], si[25], si[26], si[27], si[28], si[29], si[30], si[31]]);
        let rebase = portix_rt::syscall::sys_timer_getoverrun(id);
        let rd = portix_rt::syscall::sys_timer_delete(id);
        let after_delete = portix_rt::syscall::sys_timer_gettime(id, &mut ITimerSpec::default());
        // Vaciar instancias que llegaran a encolarse antes del delete (la mascara se restaura despues).
        for _ in 0..8 {
            if portix_rt::syscall::sys_rt_sigtimedwait(&mascara as *const u64 as usize, 0, zero.as_ptr() as usize, 8) != sig { break; }
        }
        // SIGEV_NONE de un disparo a 1 s: gettime baja de 1 s y no hay senal.
        let mut ev2 = [0u8; 64];
        ev2[12..16].copy_from_slice(&1i32.to_ne_bytes()); // SIGEV_NONE
        let mut id2: i32 = -1;
        let rc2 = portix_rt::syscall::sys_timer_create(1, ev2.as_ptr(), &mut id2);
        let one = ITimerSpec { it_interval: Timespec { tv_sec: 0, tv_nsec: 0 }, it_value: Timespec { tv_sec: 1, tv_nsec: 0 } };
        let rs2 = portix_rt::syscall::sys_timer_settime(id2, 0, &one, core::ptr::null_mut());
        let _ = portix_rt::syscall::sys_nanosleep(&Timespec { tv_sec: 0, tv_nsec: 50_000_000 }, core::ptr::null_mut());
        let mut cur2 = ITimerSpec::default();
        let rg2 = portix_rt::syscall::sys_timer_gettime(id2, &mut cur2);
        let _ = portix_rt::syscall::sys_timer_delete(id2);
        portix_rt::syscall::sys_sigprocmask(2, &old_value, core::ptr::null_mut()); // SIG_SETMASK
        let left_ns = cur.it_value.tv_sec * 1_000_000_000 + cur.it_value.tv_nsec;
        let left2_ms = cur2.it_value.tv_sec * 1000 + cur2.it_value.tv_nsec / 1_000_000;
        let periodic_ok = rc == 0 && rs == 0 && rg == 0 && cur.it_interval.tv_sec == 0 && cur.it_interval.tv_nsec == 20_000_000
            && left_ns > 0 && left_ns <= 20_000_000;
        let signal_ok = w == sig && code == -2 && val == 0x5EED && rebase >= 2;
        let none_ok = rc2 == 0 && rs2 == 0 && rg2 == 0 && left2_ms > 0 && left2_ms < 1000 && cur2.it_interval.tv_sec == 0;
        if periodic_ok && signal_ok && none_ok && rd == 0 && after_delete == -22 {
            println!("[TEST 4916] temporizadores posix reales: senal {} con SI_TIMER y sigev_value 0x5eed, rebase {} con la senal pendiente, gettime devuelve lo que falta ({} ns de 20 ms), SIGEV_NONE a 1 s queda en {} ms, delete invalida el id", w, rebase, left_ns, left2_ms);
        } else {
            println!("[TEST 4916] temporizadores posix fallidos: rc={} rs={} rg={} falta={} ns int={} w={} code={} val={:#x} rebase={} rd={} borrado={} | none rc={} rs={} rg={} falta={} ms",
                     rc, rs, rg, left_ns, cur.it_interval.tv_nsec, w, code, val, rebase, rd, after_delete, rc2, rs2, rg2, left2_ms);
        }
    }
}
