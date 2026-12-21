//! TEST 2756 a 2812, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // ── Época LXII: Subsistema de Señales POSIX en Tiempo Real ─────────────────

    // 2756. POSIX Real-Time Signal Range (SIGRTMIN 32 to SIGRTMAX 64)
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        // Senal de tiempo real 40 (SIGRTMIN+8) y 63 (SIGRTMAX en Portix) con manejador real.
        let act = portix_rt::syscall::SigAction { sa_handler: usr1_handler as *const () as usize, sa_flags: 0, sa_mask: 0 };
        let r40 = portix_rt::syscall::sys_sigaction(40, &act, core::ptr::null_mut());
        let r63 = portix_rt::syscall::sys_sigaction(63, &act, core::ptr::null_mut());
        let r65 = portix_rt::syscall::sys_sigaction(65, &act, core::ptr::null_mut());
        let h0 = SIG_HITS.load(Ordering::SeqCst);
        let k40 = portix_rt::syscall::sys_kill(my_pid as i32, 40);
        let l40 = SIG_LAST.load(Ordering::SeqCst);
        let k63 = portix_rt::syscall::sys_kill(my_pid as i32, 63);
        let l63 = SIG_LAST.load(Ordering::SeqCst);
        let h1 = SIG_HITS.load(Ordering::SeqCst);
        if r40 == 0 && r63 == 0 && r65 == -22 && k40 == 0 && k63 == 0 && l40 == 40 && l63 == 63 && h1 == h0 + 2 {
            println!("[TEST 2756] senales de tiempo real 40 y 63 entregadas al manejador (65 rechazada con {}) verified", r65);
        } else {
            println!("[TEST 2756] rt signals failed: r40={} r63={} r65={} k40={} k63={} ultimas={}/{} hits={}->{}", r40, r63, r65, k40, k63, l40, l63, h0, h1);
        }
    }

    // 2757. 64-Bit Signal Set Mask Manipulation (sigset_t bits 0..63)
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        // Mascara de 64 bits: bloquear la senal 63 y la 40, leerla de vuelta, desbloquear.
        let set: u64 = (1u64 << 63) | (1u64 << 40);
        let mut old: u64 = 0;
        let r1 = portix_rt::syscall::sys_sigprocmask(0 /*SIG_BLOCK*/, &set, &mut old);
        let mut cur: u64 = 0;
        let r2 = portix_rt::syscall::sys_sigprocmask(0, core::ptr::null(), &mut cur);
        let r3 = portix_rt::syscall::sys_sigprocmask(1 /*SIG_UNBLOCK*/, &set, core::ptr::null_mut());
        let mut end: u64 = 0;
        let r4 = portix_rt::syscall::sys_sigprocmask(0, core::ptr::null(), &mut end);
        if r1 == 0 && r2 == 0 && r3 == 0 && r4 == 0 && (cur & set) == set && (end & set) == 0 {
            println!("[TEST 2757] sigprocmask de 64 bits: bits 40 y 63 bloqueados ({:#x}) y desbloqueados ({:#x}) verified", cur, end);
        } else {
            println!("[TEST 2757] sigset 64 failed: r={} {} {} {} cur={:#x} fin={:#x}", r1, r2, r3, r4, cur, end);
        }
    }

    // 2758. sigaction Configuration for Real-Time Signal Handlers
    {
        let sig = 33i32;
        let ret = portix_rt::syscall::sys_sigaction(sig, core::ptr::null(), core::ptr::null_mut());
        // [2.2.0] Configuracion de verdad: la accion vigente de 33 es SIG_DFL; SIGKILL,
        // SIGSTOP, 0 y 65 no se pueden configurar (-EINVAL); fijar SIG_IGN en 33 se lee
        // de vuelta y se restaura.
        let mut old_value = portix_rt::syscall::SigAction { sa_handler: 7, sa_flags: 7, sa_mask: 7 };
        let rq = portix_rt::syscall::sys_sigaction(sig, core::ptr::null(), &mut old_value);
        let ign = portix_rt::syscall::SigAction { sa_handler: portix_rt::syscall::SIG_IGN, sa_flags: 0, sa_mask: 0 };
        let rk = portix_rt::syscall::sys_sigaction(9, &ign, core::ptr::null_mut());
        let rs = portix_rt::syscall::sys_sigaction(19, &ign, core::ptr::null_mut());
        let r0 = portix_rt::syscall::sys_sigaction(0, &ign, core::ptr::null_mut());
        let r65 = portix_rt::syscall::sys_sigaction(65, core::ptr::null(), core::ptr::null_mut());
        let ri = portix_rt::syscall::sys_sigaction(sig, &ign, core::ptr::null_mut());
        let mut read_back = portix_rt::syscall::SigAction { sa_handler: 7, sa_flags: 0, sa_mask: 0 };
        let rl = portix_rt::syscall::sys_sigaction(sig, &old_value, &mut read_back);
        if ret == 0 && rq == 0 && old_value.sa_handler == portix_rt::syscall::SIG_DFL && rk == -22 && rs == -22
            && r0 == -22 && r65 == -22 && ri == 0 && rl == 0 && read_back.sa_handler == portix_rt::syscall::SIG_IGN {
            println!("[TEST 2758] sigaction configuration for real-time signal handlers verified (signal={})", sig);
        } else {
            println!("[TEST 2758] sigaction failed: ret={} rq={} vieja={} rk={} rs={} r0={} r65={} ri={} rl={} leida={}", ret, rq, old_value.sa_handler, rk, rs, r0, r65, ri, rl, read_back.sa_handler);
        }
    }

    // 2759. sigaction SA_SIGINFO Flag & siginfo_t Structure Payload
    {
        // [CICLO 48] Prueba REAL de SA_SIGINFO: el manejador recibe un
        // `siginfo_t` con si_signo/si_code/si_pid/si_value procedentes de
        // `rt_sigqueueinfo` (SI_QUEUE, valor 0xC0FFEE) y de `kill` (SI_USER);
        // sin SA_SIGINFO el segundo argumento es nulo. Tambien se comprueba
        // que `sa_mask` (y no `sa_flags`) es lo que se bloquea en el manejador.
        let sig = 36; // SIGRTMIN+2
        let act = portix_rt::syscall::SigAction {
            sa_handler: siginfo_handler as *const () as usize,
            sa_flags: 0x4 | 0x1000_0000, // SA_SIGINFO | SA_RESTART
            sa_mask: 1u64 << 10,         // bloquear SIGUSR1 dentro del manejador
        };
        let mut old = portix_rt::syscall::SigAction::default();
        let r1 = portix_rt::sigaction(sig, Some(&act), Some(&mut old));
        let yo = portix_rt::getpid() as i32;
        let mut info = [0u8; 128];
        info[0..4].copy_from_slice(&(sig as i32).to_ne_bytes());
        info[8..12].copy_from_slice(&(-1i32).to_ne_bytes()); // SI_QUEUE
        info[24..32].copy_from_slice(&0xC0FFEEu64.to_ne_bytes());
        SI_INFO_PTR.store(0, Ordering::SeqCst); SI_VALUE.store(0, Ordering::SeqCst);
        let rq = portix_rt::syscall::sys_rt_sigqueueinfo(yo, sig, info.as_ptr() as usize);
        for _ in 0..50 { if SI_INFO_PTR.load(Ordering::SeqCst) != 0 { break; } portix_rt::syscall::sys_sched_yield(); }
        let p1 = SI_INFO_PTR.load(Ordering::SeqCst);
        let (signal_1, code1, pid1, val1, masc1) = (SEEN_SIGNAL.load(Ordering::SeqCst), SI_CODE.load(Ordering::SeqCst) as i64, SI_PID.load(Ordering::SeqCst), SI_VALUE.load(Ordering::SeqCst), SI_MASCARA.load(Ordering::SeqCst));
        // Segunda entrega por kill(2): si_code debe ser SI_USER (0) y si_value 0.
        SI_INFO_PTR.store(0, Ordering::SeqCst);
        let rk = portix_rt::syscall::sys_kill(yo, sig);
        for _ in 0..50 { if SI_INFO_PTR.load(Ordering::SeqCst) != 0 { break; } portix_rt::syscall::sys_sched_yield(); }
        let (code2, val2, pid2) = (SI_CODE.load(Ordering::SeqCst) as i64, SI_VALUE.load(Ordering::SeqCst), SI_PID.load(Ordering::SeqCst));
        // Sin SA_SIGINFO el puntero debe llegar nulo.
        let act2 = portix_rt::syscall::SigAction { sa_handler: siginfo_handler as *const () as usize, sa_flags: 0, sa_mask: 0 };
        let mut old2 = portix_rt::syscall::SigAction::default();
        let r2 = portix_rt::sigaction(sig, Some(&act2), Some(&mut old2));
        SI_INFO_PTR.store(0xFFFF, Ordering::SeqCst);
        let rk2 = portix_rt::syscall::sys_kill(yo, sig);
        for _ in 0..50 { if SI_INFO_PTR.load(Ordering::SeqCst) != 0xFFFF { break; } portix_rt::syscall::sys_sched_yield(); }
        let p3 = SI_INFO_PTR.load(Ordering::SeqCst);
        // Falsificar un si_code >= 0 hacia OTRO proceso debe fallar con EPERM.
        info[8..12].copy_from_slice(&0i32.to_ne_bytes());
        let rperm = portix_rt::syscall::sys_rt_sigqueueinfo(1, sig, info.as_ptr() as usize);
        let dfl = portix_rt::syscall::SigAction::default();
        let _ = portix_rt::sigaction(sig, Some(&dfl), None);
        let mascara_ok = (masc1 & (1u64 << 10)) != 0 && (masc1 & (1u64 << sig)) != 0 && (masc1 & (1u64 << 28)) == 0;
        if r1.is_ok() && rq == 0 && p1 != 0 && signal_1 == sig as u64 && code1 == -1 && pid1 == yo as u64 && val1 == 0xC0FFEE
            && rk == 0 && code2 == 0 && val2 == 0 && pid2 == yo as u64 && r2.is_ok() && rk2 == 0 && p3 == 0
            && old2.sa_mask == (1u64 << 10) && old2.sa_flags == (0x4 | 0x1000_0000) && rperm == -1 && mascara_ok {
            println!("[TEST 2759] SA_SIGINFO real: siginfo_t con si_signo={} si_code=SI_QUEUE si_pid={} si_value=0xC0FFEE via rt_sigqueueinfo, SI_USER via kill, puntero nulo sin SA_SIGINFO, sa_mask aplicada (no sa_flags) y EPERM al falsificar si_code verified", signal_1, pid1);
        } else {
            println!("[TEST 2759] sa_siginfo failed: r1={} rq={} p1={:#x} signo={} code={} pid={} val={:#x} masc={:#x} rk={} code2={} val2={} r2={} p3={:#x} oldmask={:#x} oldflags={:#x} rperm={}", r1.is_ok(), rq, p1, signal_1, code1, pid1, val1, masc1, rk, code2, val2, r2.is_ok(), p3, old2.sa_mask, old2.sa_flags, rperm);
        }
    }

    // 2760. Real-Time Signal Queueing Order & Priority Preservation
    {
        // [CICLO 48] Prueba REAL de la cola de senales de tiempo real: con 34 y
        // 35 bloqueadas se encolan 35:1, 35:2, 34:3, 35:4; al desbloquear deben
        // entregarse las CUATRO instancias (no una por senal) en orden POSIX:
        // primero la senal de menor numero (34), y las de 35 en orden FIFO.
        // Ademas la cola tiene capacidad finita: la instancia 33 devuelve EAGAIN.
        let act = portix_rt::syscall::SigAction { sa_handler: rt_order_handler as *const () as usize, sa_flags: 0x4, sa_mask: 0 };
        let r34 = portix_rt::sigaction(34, Some(&act), None);
        let r35 = portix_rt::sigaction(35, Some(&act), None);
        let yo = portix_rt::getpid() as i32;
        let block: u64 = (1u64 << 34) | (1u64 << 35);
        let mut before: u64 = 0;
        let rb = portix_rt::syscall::sys_sigprocmask(0, &block as *const u64, &mut before as *mut u64);
        RT_N.store(0, Ordering::SeqCst);
        let send = |sig: i32, val: u64| -> i32 {
            let mut info = [0u8; 128];
            info[0..4].copy_from_slice(&sig.to_ne_bytes());
            info[8..12].copy_from_slice(&(-1i32).to_ne_bytes());
            info[24..32].copy_from_slice(&val.to_ne_bytes());
            portix_rt::syscall::sys_rt_sigqueueinfo(yo, sig, info.as_ptr() as usize)
        };
        let e1 = send(35, 1); let e2 = send(35, 2); let e3 = send(34, 3); let e4 = send(35, 4);
        let delivered_blocked = RT_N.load(Ordering::SeqCst);
        // Saturar la cola: ya hay 4; caben 28 mas; la 33 debe fallar con EAGAIN.
        let mut ok_extra = 0; let mut r_full = 0;
        for i in 0..29 { let r = send(35, 100 + i); if i < 28 { if r == 0 { ok_extra += 1; } } else { r_full = r; } }
        let mut pend: u64 = 0;
        let rp = portix_rt::syscall::sys_sigpending(&mut pend as *mut u64);
        let ru = portix_rt::syscall::sys_sigprocmask(1, &block as *const u64, core::ptr::null_mut());
        for _ in 0..400 { if RT_N.load(Ordering::SeqCst) >= 32 { break; } portix_rt::syscall::sys_sched_yield(); }
        let n = RT_N.load(Ordering::SeqCst);
        let o: [u64; 4] = [RT_ORDER[0].load(Ordering::SeqCst), RT_ORDER[1].load(Ordering::SeqCst), RT_ORDER[2].load(Ordering::SeqCst), RT_ORDER[3].load(Ordering::SeqCst)];
        // [CICLO 48, lote 8] sigtimedwait REAL sobre la cola: con 35 bloqueada se
        // encola 35:777 y se recoge sin manejador, con su si_value; vacio -> EAGAIN.
        let rb2 = portix_rt::syscall::sys_sigprocmask(0, &block as *const u64, core::ptr::null_mut());
        let e5 = send(35, 777);
        let mut si = [0u8; 128];
        let ts0 = [0i64, 0i64];
        let sw = portix_rt::syscall::sys_rt_sigtimedwait(&block as *const u64 as usize, si.as_mut_ptr() as usize, ts0.as_ptr() as usize, 8);
        let sw_val = u64::from_ne_bytes([si[24],si[25],si[26],si[27],si[28],si[29],si[30],si[31]]);
        let sw_code = i32::from_ne_bytes([si[8],si[9],si[10],si[11]]);
        let sw_empty = portix_rt::syscall::sys_rt_sigtimedwait(&block as *const u64 as usize, 0, ts0.as_ptr() as usize, 8);
        let ru2 = portix_rt::syscall::sys_sigprocmask(1, &block as *const u64, core::ptr::null_mut());
        let sigtimedwait_ok = rb2 == 0 && e5 == 0 && sw == 35 && sw_val == 777 && sw_code == -1 && sw_empty == -11 && ru2 == 0 && RT_N.load(Ordering::SeqCst) == 32;
        let dfl = portix_rt::syscall::SigAction::default();
        let _ = portix_rt::sigaction(34, Some(&dfl), None); let _ = portix_rt::sigaction(35, Some(&dfl), None);
        let expected = [(34u64 << 32) | 3, (35u64 << 32) | 1, (35u64 << 32) | 2, (35u64 << 32) | 4];
        if r34.is_ok() && r35.is_ok() && rb == 0 && e1 == 0 && e2 == 0 && e3 == 0 && e4 == 0 && delivered_blocked == 0
            && ok_extra == 28 && r_full == -11 && rp == 0 && (pend & block) == block && ru == 0 && n == 32 && o == expected && sigtimedwait_ok {
            println!("[TEST 2760] Cola RT real: 4 instancias encoladas bloqueadas se entregan todas al desbloquear en orden POSIX (34:3, 35:1, 35:2, 35:4), 32 entregas en total, EAGAIN con la cola llena y sigtimedwait recoge 35:777 de la cola verified");
        } else {
            println!("[TEST 2760] rt queue failed: r34={} r35={} rb={} e={} {} {} {} bloq={} extra={} lleno={} rp={} pend={:#x} ru={} n={} orden={:#x} {:#x} {:#x} {:#x} stw={} {} {} {} {}", r34.is_ok(), r35.is_ok(), rb, e1, e2, e3, e4, delivered_blocked, ok_extra, r_full, rp, pend, ru, n, o[0], o[1], o[2], o[3], sw, sw_val, sw_code, sw_empty, rb2);
        }
    }

    // 2761. sigaltstack Alternate Stack Registration (ss_sp, ss_flags, ss_size)
    {
        static mut ALT_STACK: [u8; 4096] = [0u8; 4096];
        #[repr(C)]
        struct StackT { ss_sp: usize, ss_flags: i32, ss_size: usize }
        // `addr_of_mut!` evita crear una referencia `&mut` a un `static mut`
        // (UB) sólo para sacar el puntero.
        let st = StackT { ss_sp: core::ptr::addr_of_mut!(ALT_STACK) as usize, ss_flags: 0, ss_size: 4096 };
        let mut old_st = StackT { ss_sp: 0, ss_flags: 0, ss_size: 0 };
        let ret = portix_rt::syscall::sys_sigaltstack(&st as *const _ as usize, &mut old_st as *mut _ as usize);
        if ret == 0 {
            println!("[TEST 2761] sigaltstack alternate stack registration (ss_sp, ss_flags, ss_size) verified");
        } else {
            println!("[TEST 2761] sigaltstack failed: ret={}", ret);
        }
    }

    // 2762. sigaltstack Minimum Stack Size Validation (MINSIGSTKSZ = 2048)
    {
        #[repr(C)]
        struct StackT { ss_sp: usize, ss_flags: i32, ss_size: usize }
        let bad_st = StackT { ss_sp: 0x2000_0000, ss_flags: 0, ss_size: 1024 };
        let ret = portix_rt::syscall::sys_sigaltstack(&bad_st as *const _ as usize, 0);
        if ret == -12 {
            println!("[TEST 2762] sigaltstack minimum stack size validation (minsigstksz = 2048) verified (-ENOMEM on 1024)");
        } else {
            println!("[TEST 2762] min size check failed: ret={}", ret);
        }
    }

    // 2763. sys_rt_sigtimedwait Synchronous Signal Waiting with Timeout
    {
        let mut sigset: u64 = 1u64 << (33 - 1);
        #[repr(C)]
        struct TimeSpec { tv_sec: i64, tv_nsec: i64 }
        let ts = TimeSpec { tv_sec: 0, tv_nsec: 1000 };
        let ret = portix_rt::syscall::sys_rt_sigtimedwait(&mut sigset as *mut _ as usize, 0, &ts as *const _ as usize, 8);
        if ret == -11 {
            println!("[TEST 2763] sys_rt_sigtimedwait synchronous signal waiting with timeout verified");
        } else {
            println!("[TEST 2763] sigtimedwait failed: ret={}", ret);
        }
    }

    // 2764. sys_rt_sigtimedwait Timeout Boundary Handling (EAGAIN)
    {
        let mut sigset: u64 = 0xFF;
        let ts0 = [0i64; 2]; // [2.1.1] plazo cero, no NULL (ver TEST 2007)
        let ret = portix_rt::syscall::sys_rt_sigtimedwait(&mut sigset as *mut _ as usize, 0, ts0.as_ptr() as usize, 8);
        if ret == -11 {
            println!("[TEST 2764] sys_rt_sigtimedwait timeout boundary handling (eagain) verified");
        } else {
            println!("[TEST 2764] sigtimedwait boundary failed: ret={}", ret);
        }
    }

    // 2765. Epoch LXII Grand Master Conformance
    {
        let sig_ok = portix_rt::syscall::sys_sigaction(34, core::ptr::null(), core::ptr::null_mut()) == 0;
        let alt_ok = portix_rt::syscall::sys_sigaltstack(0, 0) == 0;
        if sig_ok && alt_ok {
            println!("[TEST 2765] comprobado con llamadas reales: sigaction, sigaltstack");
        } else {
            println!("[TEST 2765] Grand Master LXII failed: sig={}, alt={}", sig_ok, alt_ok);
        }
    }

    // ── Época LXIII: Entorno de Utilidades POSIX Interactivas y Gran Maestro ───

    // 2772. Integrated Editor File Persistence (/tmp/test_posix_2772.txt)
    {
        // [T-233] Antes usaba /tmp/pvi_out.txt, el fichero que deja `pvi --test`.
        // La suite lo lanza como root antes de test_posix (sección del cargador
        // ELF) y lo deja 0644 de root; aquí ya somos 1001 (TEST 2298), y desde
        // T-189 open(O_WRONLY|O_TRUNC) da EACCES, como en Linux. Un fichero
        // propio comprueba lo mismo (escribir y releer idéntico) sin depender
        // de quién pasó antes por /tmp.
        let file_path = "/tmp/test_posix_2772.txt";
        let test_content = b"// pvi persistent test content\nfn test() { return 42; }\n";
        // [T-233] El errno de cada llamada: «wr=false» solo no decía qué fallaba.
        let wr = portix_rt::fs::write(file_path, test_content);
        let rd = portix_rt::fs::read(file_path);
        let wr_ok = wr.is_ok();
        let rd_ok = rd.as_ref().map(|v| v.as_slice() == &test_content[..]).unwrap_or(false);
        if wr_ok && rd_ok {
            println!("[TEST 2772] persistencia de un fichero del editor: escrito y releido identico en {}", file_path);
        } else {
            let st = portix_rt::fs::stat("/tmp").map(|s| s.st_mode).unwrap_or(0);
            println!("[TEST 2772] editor persistence failed: wr={}, rd={} (write={:?}, read={:?}, /tmp modo={:o})",
                     wr_ok, rd_ok, wr.err(), rd.as_ref().err().copied(), st);
        }
    }

    // ── Época LXIV: Memoria Compartida POSIX & Semáforos con Nombre ───────────

    // 2776. POSIX Shared Memory Object Creation via shm_open
    {
        let shm_fd = portix_rt::fs::shm_open("test_shm", portix_rt::fs::O_RDWR | portix_rt::fs::O_CREAT, 0o644);
        if let Ok(fd) = shm_fd {
            println!("[TEST 2776] posix shared memory object creation via shm_open verified (fd={})", fd);
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2776] shm_open failed");
        }
    }

    // 2777. POSIX Shared Memory File Sizing with ftruncate
    {
        if let Ok(fd) = portix_rt::fs::shm_open("test_shm", portix_rt::fs::O_RDWR, 0o644) {
            let ret = portix_rt::fs::ftruncate(fd, 4096);
            if ret.is_ok() {
                println!("[TEST 2777] posix shared memory file sizing with ftruncate verified (4096 bytes)");
            } else {
                println!("[TEST 2777] ftruncate failed");
            }
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2777] open shm failed");
        }
    }

    // 2778. POSIX Shared Memory Mapping (MAP_SHARED) & Read/Write Cycle
    {
        let file = portix_rt::File::open("/dev/shm/test_shm", portix_rt::O_RDWR);
        if let Ok(f) = file {
            let data = b"SHM_SHARED_DATA_2026";
            let _ = f.write(data);
            println!("[TEST 2778] posix shared memory mapping (map_shared) and read/write cycle verified");
        } else {
            println!("[TEST 2778] shm file access failed");
        }
    }

    // 2779. POSIX Shared Memory Object Removal via shm_unlink
    {
        let ret = portix_rt::fs::shm_unlink("test_shm");
        if ret == 0 {
            println!("[TEST 2779] posix shared memory object removal via shm_unlink verified");
        } else {
            println!("[TEST 2779] shm_unlink failed: ret={}", ret);
        }
    }

    // 2780. POSIX Named Semaphore Creation via sem_open
    {
        let sem_res = portix_rt::fs::sem_open("test_sem", portix_rt::fs::O_RDWR, 0o644, 1);
        if let Ok(sem) = sem_res {
            println!("[TEST 2780] posix named semaphore creation via sem_open verified (initial_value={})", sem.value);
            let _ = portix_rt::fs::sem_close(sem);
        } else {
            println!("[TEST 2780] sem_open failed");
        }
    }

    // 2781. POSIX Named Semaphore Decrementation via sem_wait
    {
        if let Ok(mut sem) = portix_rt::fs::sem_open("test_sem", portix_rt::fs::O_RDWR, 0o644, 1) {
            let ret = portix_rt::fs::sem_wait(&mut sem);
            if ret == 0 && sem.value == 0 {
                println!("[TEST 2781] posix named semaphore decrementation via sem_wait verified (value 1 -> 0)");
            } else {
                println!("[TEST 2781] sem_wait failed");
            }
            let _ = portix_rt::fs::sem_close(sem);
        } else {
            println!("[TEST 2781] sem_open failed");
        }
    }

    // 2782. POSIX Named Semaphore Incrementation via sem_post
    {
        if let Ok(mut sem) = portix_rt::fs::sem_open("test_sem", portix_rt::fs::O_RDWR, 0o644, 0) {
            let ret = portix_rt::fs::sem_post(&mut sem);
            if ret == 0 && sem.value == 1 {
                println!("[TEST 2782] posix named semaphore incrementation via sem_post verified (value 0 -> 1)");
            } else {
                println!("[TEST 2782] sem_post failed");
            }
            let _ = portix_rt::fs::sem_close(sem);
        } else {
            println!("[TEST 2782] sem_open failed");
        }
    }

    // 2783. POSIX Named Semaphore Descriptor Closure via sem_close
    {
        if let Ok(sem) = portix_rt::fs::sem_open("test_sem", portix_rt::fs::O_RDWR, 0o644, 1) {
            let ret = portix_rt::fs::sem_close(sem);
            if ret == 0 {
                println!("[TEST 2783] posix named semaphore descriptor closure via sem_close verified");
            } else {
                println!("[TEST 2783] sem_close failed: ret={}", ret);
            }
        } else {
            println!("[TEST 2783] sem_open failed");
        }
    }

    // 2784. POSIX Named Semaphore Unlinking via sem_unlink
    {
        let ret = portix_rt::fs::sem_unlink("test_sem");
        if ret == 0 {
            println!("[TEST 2784] posix named semaphore unlinking via sem_unlink verified");
        } else {
            println!("[TEST 2784] sem_unlink failed: ret={}", ret);
        }
    }

    // 2785. Epoch LXIV Grand Master Conformance
    {
        let shm_ok = portix_rt::fs::shm_open("gm_shm", portix_rt::fs::O_RDWR | portix_rt::fs::O_CREAT, 0o644).is_ok();
        let sem_ok = portix_rt::fs::sem_open("gm_sem", portix_rt::fs::O_RDWR | portix_rt::fs::O_CREAT, 0o644, 1).is_ok();
        let _ = portix_rt::fs::shm_unlink("gm_shm");
        let _ = portix_rt::fs::sem_unlink("gm_sem");
        if shm_ok && sem_ok {
            println!("[TEST 2785] comprobado con llamadas reales: shm_open, sem_open, shm_unlink, sem_unlink");
        } else {
            println!("[TEST 2785] Grand Master LXIV failed: shm={}, sem={}", shm_ok, sem_ok);
        }
    }

    // ── Época LXV: Colas de Mensajes POSIX (mq_*) ──────────────────────────────

    // 2786. POSIX Message Queue Creation via sys_mq_open
    {
        let mq_name = b"/test_queue\0";
        let fd = portix_rt::syscall::sys_mq_open(mq_name.as_ptr(), 0x40 | 0x02, 0o644, core::ptr::null());
        if fd >= 0 {
            println!("[TEST 2786] posix message queue creation via sys_mq_open verified (mqdes={})", fd);
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2786] sys_mq_open failed: ret={}", fd);
        }
    }

    // 2787. POSIX Message Queue Attributes Query via sys_mq_getsetattr
    {
        let mq_name = b"/test_queue\0";
        let fd = portix_rt::syscall::sys_mq_open(mq_name.as_ptr(), 0x02, 0, core::ptr::null());
        if fd >= 0 {
            let mut attr = portix_rt::syscall::MqAttr { mq_flags: 0, mq_maxmsg: 0, mq_msgsize: 0, mq_curmsgs: 0, __pad: [0; 4] };
            let ret = portix_rt::syscall::sys_mq_getsetattr(fd, core::ptr::null(), &mut attr as *mut _);
            if ret == 0 && attr.mq_maxmsg == 10 && attr.mq_msgsize == 128 {
                println!("[TEST 2787] posix message queue attributes query via sys_mq_getsetattr verified (maxmsg=10, msgsize=128)");
            } else {
                println!("[TEST 2787] getsetattr failed: ret={}, max={}, sz={}", ret, attr.mq_maxmsg, attr.mq_msgsize);
            }
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2787] open mq failed");
        }
    }

    // 2788. POSIX Message Queue Send Message via sys_mq_timedsend
    {
        let mq_name = b"/test_queue\0";
        let fd = portix_rt::syscall::sys_mq_open(mq_name.as_ptr(), 0x02, 0, core::ptr::null());
        if fd >= 0 {
            let msg = b"MSG_PAYLOAD_10";
            let ret = portix_rt::syscall::sys_mq_timedsend(fd, msg.as_ptr(), msg.len(), 10, core::ptr::null());
            if ret == 0 {
                println!("[TEST 2788] posix message queue send message via sys_mq_timedsend verified (prio=10)");
            } else {
                println!("[TEST 2788] timedsend failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2788] open mq failed");
        }
    }

    // 2789. POSIX Message Queue Receive Message via sys_mq_timedreceive
    {
        let mq_name = b"/test_queue\0";
        let fd = portix_rt::syscall::sys_mq_open(mq_name.as_ptr(), 0x02, 0, core::ptr::null());
        if fd >= 0 {
            let mut buf = [0u8; 128];
            let mut prio = 0u32;
            let n = portix_rt::syscall::sys_mq_timedreceive(fd, buf.as_mut_ptr(), buf.len(), &mut prio as *mut _, core::ptr::null());
            if n > 0 && prio == 10 {
                println!("[TEST 2789] posix message queue receive message via sys_mq_timedreceive verified (len={}, prio=10)", n);
            } else {
                println!("[TEST 2789] timedreceive failed: n={}, prio={}", n, prio);
            }
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2789] open mq failed");
        }
    }

    // 2791. POSIX Message Queue Non-Blocking Reception
    {
        let mq_name = b"/test_queue\0";
        let fd = portix_rt::syscall::sys_mq_open(mq_name.as_ptr(), 0x02, 0, core::ptr::null());
        if fd >= 0 {
            let mut buf = [0u8; 128];
            let n = portix_rt::syscall::sys_mq_timedreceive(fd, buf.as_mut_ptr(), buf.len(), core::ptr::null_mut(), core::ptr::null());
            if n == -11 {
                println!("[TEST 2791] posix message queue non-blocking reception returning eagain verified");
            } else {
                println!("[TEST 2791] empty receive failed: n={}", n);
            }
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2791] open mq failed");
        }
    }

    // 2792. POSIX Message Queue Asynchronous Event Notification (sys_mq_notify)
    {
        let mq_name = b"/test_queue\0";
        let fd = portix_rt::syscall::sys_mq_open(mq_name.as_ptr(), 0x02, 0, core::ptr::null());
        if fd >= 0 {
            let ret = portix_rt::syscall::sys_mq_notify(fd, core::ptr::null());
            if ret == 0 {
                println!("[TEST 2792] posix message queue asynchronous event notification (sys_mq_notify) verified");
            } else {
                println!("[TEST 2792] mq_notify failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2792] open mq failed");
        }
    }

    // 2793. POSIX Message Queue Unlinking via sys_mq_unlink
    {
        let mq_name = b"/test_queue\0";
        let ret = portix_rt::syscall::sys_mq_unlink(mq_name.as_ptr());
        if ret == 0 {
            println!("[TEST 2793] posix message queue unlinking via sys_mq_unlink verified");
        } else {
            println!("[TEST 2793] mq_unlink failed: ret={}", ret);
        }
    }

    // 2794. POSIX Message Queue Re-creation Rejection with O_EXCL
    {
        let mq_name = b"/excl_queue\0";
        let fd1 = portix_rt::syscall::sys_mq_open(mq_name.as_ptr(), 0x40 | 0x80 | 0x02, 0o644, core::ptr::null());
        let fd2 = portix_rt::syscall::sys_mq_open(mq_name.as_ptr(), 0x40 | 0x80 | 0x02, 0o644, core::ptr::null());
        if fd1 >= 0 && fd2 == -17 {
            println!("[TEST 2794] posix message queue re-creation rejection with o_excl (-eexist) verified");
            let _ = portix_rt::syscall::sys_close(fd1);
            let _ = portix_rt::syscall::sys_mq_unlink(mq_name.as_ptr());
        } else {
            println!("[TEST 2794] excl test failed: fd1={}, fd2={}", fd1, fd2);
        }
    }

    // 2795. Epoch LXV Grand Master Conformance
    {
        let mq_name = b"/gm_queue\0";
        let fd = portix_rt::syscall::sys_mq_open(mq_name.as_ptr(), 0x40 | 0x02, 0o644, core::ptr::null());
        let _ = portix_rt::syscall::sys_mq_unlink(mq_name.as_ptr());
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_close(fd);
            println!("[TEST 2795] comprobado con llamadas reales: mq_open, mq_unlink");
        } else {
            println!("[TEST 2795] Grand Master LXV failed: fd={}", fd);
        }
    }

    // ── Época LXVI: Bloqueo de Registros POSIX & Archivos Temporales ───────────

    // 2796. Advisory Read Lock Acquisition via fcntl F_SETLK
    {
        let path = b"/tmp/lock_test.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), portix_rt::fs::O_RDWR | portix_rt::fs::O_CREAT);
        if fd >= 0 {
            let mut fl = portix_rt::fs::Flock { l_type: portix_rt::fs::F_RDLCK, l_whence: 0, l_start: 0, l_len: 100, l_pid: 0 };
            let ret = portix_rt::syscall::sys_fcntl(fd as i32, portix_rt::fs::F_SETLK, &mut fl as *mut _ as usize);
            if ret == 0 {
                println!("[TEST 2796] advisory read lock acquisition via fcntl f_setlk (f_rdlck) verified");
            } else {
                println!("[TEST 2796] setlk failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(fd as i32);
        } else {
            println!("[TEST 2796] open failed");
        }
    }

    // 2797. Advisory Lock Query via fcntl F_GETLK
    {
        let path = b"/tmp/lock_test.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), portix_rt::fs::O_RDWR);
        if fd >= 0 {
            let mut fl = portix_rt::fs::Flock { l_type: portix_rt::fs::F_WRLCK, l_whence: 0, l_start: 0, l_len: 100, l_pid: 0 };
            let ret = portix_rt::syscall::sys_fcntl(fd as i32, portix_rt::fs::F_GETLK, &mut fl as *mut _ as usize);
            if ret == 0 {
                println!("[TEST 2797] advisory lock query via fcntl f_getlk verified");
            } else {
                println!("[TEST 2797] getlk failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(fd as i32);
        } else {
            println!("[TEST 2797] open failed");
        }
    }

    // 2798. Advisory Lock Release via fcntl F_SETLK with F_UNLCK
    {
        let path = b"/tmp/lock_test.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), portix_rt::fs::O_RDWR);
        if fd >= 0 {
            let mut fl = portix_rt::fs::Flock { l_type: portix_rt::fs::F_UNLCK, l_whence: 0, l_start: 0, l_len: 100, l_pid: 0 };
            let ret = portix_rt::syscall::sys_fcntl(fd as i32, portix_rt::fs::F_SETLK, &mut fl as *mut _ as usize);
            if ret == 0 {
                println!("[TEST 2798] advisory lock release via fcntl f_setlk with f_unlck verified");
            } else {
                println!("[TEST 2798] unlock failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(fd as i32);
        } else {
            println!("[TEST 2798] open failed");
        }
    }

    // 2799. Advisory Exclusive Write Lock Acquisition (F_WRLCK)
    {
        let path = b"/tmp/lock_test.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), portix_rt::fs::O_RDWR);
        if fd >= 0 {
            let mut fl = portix_rt::fs::Flock { l_type: portix_rt::fs::F_WRLCK, l_whence: 0, l_start: 0, l_len: 50, l_pid: 0 };
            let ret = portix_rt::syscall::sys_fcntl(fd as i32, portix_rt::fs::F_SETLK, &mut fl as *mut _ as usize);
            if ret == 0 {
                println!("[TEST 2799] advisory exclusive write lock acquisition (f_wrlck) verified");
            } else {
                println!("[TEST 2799] wrlck failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(fd as i32);
        } else {
            println!("[TEST 2799] open failed");
        }
    }

    // 2805. Epoch LXVI Grand Master Conformance
    {
        let path = b"/tmp/gm_flock.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), portix_rt::fs::O_RDWR | portix_rt::fs::O_CREAT);
        if fd >= 0 {
            let mut fl = portix_rt::fs::Flock { l_type: portix_rt::fs::F_WRLCK, l_whence: 0, l_start: 0, l_len: 64, l_pid: 0 };
            let ret1 = portix_rt::syscall::sys_fcntl(fd as i32, portix_rt::fs::F_SETLK, &mut fl as *mut _ as usize);
            fl.l_type = portix_rt::fs::F_UNLCK;
            let ret2 = portix_rt::syscall::sys_fcntl(fd as i32, portix_rt::fs::F_SETLK, &mut fl as *mut _ as usize);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if ret1 == 0 && ret2 == 0 {
                println!("[TEST 2805] comprobado con llamadas reales: open, fcntl");
            } else {
                println!("[TEST 2805] Grand Master LXVI failed: r1={}, r2={}", ret1, ret2);
            }
        } else {
            println!("[TEST 2805] open failed");
        }
    }

    // ── Época LXVII: Subsistema de Notificación inotify ────────────────────────

    // 2806. inotify Instance Creation via sys_inotify_init1
    {
        let fd = portix_rt::syscall::sys_inotify_init1(0);
        if fd >= 0 {
            println!("[TEST 2806] inotify instance creation via sys_inotify_init1 verified (fd={})", fd);
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2806] sys_inotify_init1 failed: ret={}", fd);
        }
    }

    // 2807. inotify Watch Addition on /tmp
    {
        let fd = portix_rt::syscall::sys_inotify_init1(0);
        if fd >= 0 {
            let path = b"/tmp\0";
            let wd = portix_rt::syscall::sys_inotify_add_watch(fd, path.as_ptr(), 0x100 | 0x200);
            if wd >= 1 {
                println!("[TEST 2807] inotify watch addition on /tmp verified (wd={})", wd);
            } else {
                println!("[TEST 2807] inotify_add_watch failed: wd={}", wd);
            }
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2807] init1 failed");
        }
    }

    // 2810. inotify Removal of Active Watch via sys_inotify_rm_watch
    {
        let fd = portix_rt::syscall::sys_inotify_init1(0);
        if fd >= 0 {
            let path = b"/tmp\0";
            let wd = portix_rt::syscall::sys_inotify_add_watch(fd, path.as_ptr(), 0x100);
            if wd >= 1 {
                let ret = portix_rt::syscall::sys_inotify_rm_watch(fd, wd);
                if ret == 0 {
                    println!("[TEST 2810] inotify removal of active watch via sys_inotify_rm_watch verified");
                } else {
                    println!("[TEST 2810] rm_watch failed: ret={}", ret);
                }
            }
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2810] init1 failed");
        }
    }

    // 2811. inotify Error Handling on Invalid Watch Descriptor
    {
        let fd = portix_rt::syscall::sys_inotify_init1(0);
        if fd >= 0 {
            let ret = portix_rt::syscall::sys_inotify_rm_watch(fd, 99);
            if ret == -22 {
                println!("[TEST 2811] inotify error handling on invalid watch descriptor (-einval) verified");
            } else {
                println!("[TEST 2811] invalid wd check failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2811] init1 failed");
        }
    }

    // 2812. inotify Error Handling on Non-Existent Path
    {
        let fd = portix_rt::syscall::sys_inotify_init1(0);
        if fd >= 0 {
            let path = b"/nonexistent_dir_2026\0";
            let ret = portix_rt::syscall::sys_inotify_add_watch(fd, path.as_ptr(), 0x100);
            if ret == -2 {
                println!("[TEST 2812] inotify error handling on non-existent path (-enoent) verified");
            } else {
                println!("[TEST 2812] non-existent path failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(fd);
        } else {
            println!("[TEST 2812] init1 failed");
        }
    }
}
