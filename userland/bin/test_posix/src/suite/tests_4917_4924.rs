//! TEST 4917 a 4924, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 4917. Cerrojos de ficheros reales entre procesos (fcntl POSIX por rango y proceso, flock por
    // descripcion abierta). [2.2.0, limpieza 2c] Antes la clave era el NUMERO de fd, sin rangos,
    // F_SETLKW no esperaba, nada se soltaba al cerrar ni al salir y flock devolvia 0 sin bloquear.
    {
        use portix_rt::fs::{Flock, F_SETLK, F_SETLKW, F_RDLCK, F_WRLCK, F_UNLCK};
        use portix_rt::syscall as sc;
        fn ms() -> i64 { let mut t = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 }; portix_rt::syscall::sys_clock_gettime(1, &mut t); t.tv_sec * 1000 + t.tv_nsec / 1_000_000 }
        fn fl(t: i16, ini: i64, len: i64) -> Flock { Flock { l_type: t, l_whence: 0, l_start: ini, l_len: len, l_pid: 0 } }
        fn setlk(fd: i32, cmd: i32, t: i16, ini: i64, len: i64) -> i64 { let mut f = fl(t, ini, len); portix_rt::syscall::sys_fcntl(fd, cmd, &mut f as *mut Flock as usize) }
        fn getlk(fd: i32, t: i16, ini: i64, len: i64) -> Flock { let mut f = fl(t, ini, len); if portix_rt::syscall::sys_fcntl(fd, 5, &mut f as *mut Flock as usize) != 0 { f.l_type = -1; } f }
        fn nap(m: i64) { let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: m * 1_000_000 }; let _ = portix_rt::syscall::sys_nanosleep(&ts, core::ptr::null_mut()); }
        fn wait(h: i64) -> i32 { let mut st = -1; if h > 0 { portix_rt::waitpid(h as i32, &mut st, 0); } if portix_rt::wifexited(st) { portix_rt::wexitstatus(st) } else { 200 + (st & 0x7f) } }
        let path = b"/tmp/cerrojo_4917\0";
        let fd = sc::sys_open(path.as_ptr(), portix_rt::fs::O_RDWR | portix_rt::fs::O_CREAT) as i32;
        let data = [b'x'; 100];
        if fd >= 0 { sc::sys_write(fd, data.as_ptr(), 100); }
        let yo = sc::sys_getpid() as i32;
        let mut pipe_fds = [-1i32; 2];
        let _ = sc::sys_pipe(pipe_fds.as_mut_ptr());
        let mut b = [0u8; 1];
        // Fase 1: el padre retiene [0,50) en escritura y un flock exclusivo.
        let p_set = setlk(fd, F_SETLK, F_WRLCK, 0, 50);
        let p_flock = sc::sys_flock(fd, 2);
        let h1 = portix_rt::fork();
        if h1 == 0 {
            let mut bad_list = 0i32;
            let g = getlk(fd, F_WRLCK, 0, 10);
            if !(g.l_type == F_WRLCK && g.l_pid == yo && g.l_start == 0 && g.l_len == 50) { bad_list |= 1; }
            if setlk(fd, F_SETLK, F_RDLCK, 10, 10) != -11 { bad_list |= 2; }
            if setlk(fd, F_SETLK, F_WRLCK, 60, 10) != 0 { bad_list |= 4; }
            let fd2 = sc::sys_open(path.as_ptr(), portix_rt::fs::O_RDWR) as i32;
            if sc::sys_flock(fd2, 1 | 4) != -11 { bad_list |= 8; }
            let _ = sc::sys_close(fd); // copia heredada: el flock del padre sigue (misma descripcion)
            if sc::sys_flock(fd2, 1 | 4) != -11 { bad_list |= 16; }
            let t0 = ms();
            sc::sys_write(pipe_fds[1], b"w".as_ptr(), 1);
            let r = setlk(fd2, F_SETLKW, F_WRLCK, 0, 10);
            if !(r == 0 && ms() - t0 >= 80) { bad_list |= 32; }
            if sc::sys_flock(fd2, 2 | 4) != 0 { bad_list |= 64; }
            let _ = setlk(fd2, F_SETLK, F_WRLCK, 60, 10);
            portix_rt::exit(bad_list); // sin cerrar nada: la salida debe soltarlo todo
        }
        let _ = sc::sys_read(pipe_fds[0], b.as_mut_ptr(), 1);
        nap(150);
        let p_flun = sc::sys_flock(fd, 8);
        let p_un = setlk(fd, F_SETLK, F_UNLCK, 0, 50);
        let e1 = wait(h1);
        // Fase 2: la salida del hijo solto sus cerrojos POSIX y su flock.
        let after_exit = getlk(fd, F_WRLCK, 0, 0).l_type == F_UNLCK && sc::sys_flock(fd, 2 | 4) == 0;
        let _ = sc::sys_flock(fd, 8);
        // Fase 3: RD [0,100) y luego WR [40,60) dejan RD [0,40), WR [40,60) y RD [60,100).
        let _ = setlk(fd, F_SETLK, F_RDLCK, 0, 100);
        let _ = setlk(fd, F_SETLK, F_WRLCK, 40, 20);
        let h2 = portix_rt::fork();
        if h2 == 0 {
            let mut bad_list = 0;
            if getlk(fd, F_RDLCK, 0, 10).l_type != F_UNLCK { bad_list |= 1; }
            let a = getlk(fd, F_WRLCK, 0, 10); if !(a.l_type == F_RDLCK && a.l_start == 0 && a.l_len == 40) { bad_list |= 2; }
            let m = getlk(fd, F_WRLCK, 45, 1); if !(m.l_type == F_WRLCK && m.l_start == 40 && m.l_len == 20) { bad_list |= 4; }
            let z = getlk(fd, F_WRLCK, 70, 1); if !(z.l_type == F_RDLCK && z.l_start == 60 && z.l_len == 40) { bad_list |= 8; }
            portix_rt::exit(bad_list);
        }
        let e2 = wait(h2);
        // Fase 4: cerrar OTRO fd del mismo fichero suelta todos los cerrojos POSIX del proceso.
        let fd3 = sc::sys_open(path.as_ptr(), portix_rt::fs::O_RDWR) as i32;
        let _ = sc::sys_close(fd3);
        let h3 = portix_rt::fork();
        if h3 == 0 { portix_rt::exit(if getlk(fd, F_WRLCK, 0, 0).l_type == F_UNLCK { 0 } else { 1 }); }
        let e3 = wait(h3);
        // Fase 5: el padre retiene [0,10) y espera [20,30) del hijo; el hijo pide [0,10): -EDEADLK.
        let _ = setlk(fd, F_SETLK, F_WRLCK, 0, 10);
        let h4 = portix_rt::fork();
        if h4 == 0 {
            if setlk(fd, F_SETLK, F_WRLCK, 20, 10) != 0 { portix_rt::exit(1); }
            sc::sys_write(pipe_fds[1], b"r".as_ptr(), 1);
            nap(150); // el padre ya duerme esperando [20,30)
            sc::sys_alarm(3); // red de seguridad: sin deteccion, SIGALRM mata al hijo y el padre sigue
            let r = setlk(fd, F_SETLKW, F_WRLCK, 0, 10);
            portix_rt::exit(if r == -35 { 0 } else { 2 });
        }
        let _ = sc::sys_read(pipe_fds[0], b.as_mut_ptr(), 1);
        let p_w = setlk(fd, F_SETLKW, F_WRLCK, 20, 10); // vuelve cuando el hijo sale
        let e4 = wait(h4);
        let _ = setlk(fd, F_SETLK, F_UNLCK, 0, 0);
        for f in [fd, pipe_fds[0], pipe_fds[1]] { let _ = sc::sys_close(f); }
        let _ = sc::sys_unlink(path.as_ptr());
        if fd >= 0 && p_set == 0 && p_flock == 0 && p_un == 0 && p_flun == 0 && e1 == 0 && after_exit && e2 == 0 && e3 == 0 && p_w == 0 && e4 == 0 {
            println!("[TEST 4917] cerrojos de ficheros reales entre procesos: F_GETLK da pid y rango del dueno, -EAGAIN por rango, flock por descripcion abierta, F_SETLKW espera, salir y cerrar otro fd los sueltan, rangos partidos y -EDEADLK");
        } else {
            println!("[TEST 4917] cerrojos de ficheros fallidos: fd={} set={} flock={} un={} flun={} hijo1={} tras_salida={} hijo2={} hijo3={} padre_w={} hijo4={}", fd, p_set, p_flock, p_un, p_flun, e1, after_exit, e2, e3, p_w, e4);
        }
    }

    // 4918. personality, ioprio_*, sync_file_range y mlock* reales (limpieza 2c)
    {
        use portix_rt::syscall as s4918;
        // personality: se guarda por proceso, devuelve la anterior y se hereda en fork
        let q0 = s4918::sys_personality(0xffff_ffff);
        let p1 = s4918::sys_personality(0x0040000); // ADDR_NO_RANDOMIZE
        let q1 = s4918::sys_personality(0xffff_ffff);
        // ioprio: se guarda por proceso, por pid y por grupo; RT/BE con nivel 0-7
        let mipid = s4918::sys_getpid() as i32;
        let io_set = s4918::sys_ioprio_set(1, 0, 3 << 13); // IDLE
        let io_get = s4918::sys_ioprio_get(1, mipid);
        let io_group = s4918::sys_ioprio_set(2, 0, (2 << 13) | 7);
        let io_get2 = s4918::sys_ioprio_get(1, 0);
        let io_level = s4918::sys_ioprio_set(1, 0, (2 << 13) | 8);
        let io_nobody = s4918::sys_ioprio_set(1, 999_999, (2 << 13) | 1);
        let pid = portix_rt::process::fork();
        if pid == 0 {
            let ok = s4918::sys_personality(0xffff_ffff) == 0x0040000
                && s4918::sys_ioprio_get(1, 0) == (2 << 13) | 7;
            portix_rt::process::exit(if ok { 0 } else { 1 });
        }
        let mut st = 0i32;
        let w = if pid > 0 { portix_rt::process::waitpid(pid as i32, &mut st, 0) } else { -1 };
        let child_ok = w == pid && portix_rt::process::wifexited(st) && portix_rt::process::wexitstatus(st) == 0;
        let p_rest = s4918::sys_personality(0);
        let io_rest = s4918::sys_ioprio_set(1, 0, 16388);
        // sync_file_range: fichero real 0; tuberia -ESPIPE; fd cerrado -EBADF; flags -EINVAL
        let fd = s4918::sys_open(b"/tmp/t4918.txt\0".as_ptr(), 0o102 | 0o1000);
        let wr = if fd >= 0 { s4918::sys_write(fd as i32, b"cerrojo".as_ptr(), 7) } else { -1 };
        let sf_ok = if fd >= 0 { s4918::sys_sync_file_range(fd as i32, 0, 7, 2) } else { -1 };
        let sf_flags = if fd >= 0 { s4918::sys_sync_file_range(fd as i32, 0, 7, 8) } else { -1 };
        if fd >= 0 { s4918::sys_close(fd as i32); }
        let _ = s4918::sys_unlink(b"/tmp/t4918.txt\0".as_ptr());
        let mut tub = [0i32; 2];
        let pr = s4918::sys_pipe(tub.as_mut_ptr());
        let sf_pipe = if pr == 0 { s4918::sys_sync_file_range(tub[0], 0, 0, 2) } else { -1 };
        if pr == 0 { s4918::sys_close(tub[0]); s4918::sys_close(tub[1]); }
        let sf_badf = s4918::sys_sync_file_range(250, 0, 0, 2);
        // mlock: rango mapeado 0; con un hueco en medio -ENOMEM; len 0 es 0
        let pag = s4918::sys_mmap(0, 3 * 4096, 3, 0x22);
        let base = if pag > 0 { pag as usize } else { 0 };
        let ml_ok = if base != 0 { s4918::sys_mlock(base, 3 * 4096) } else { -1 };
        let um = if base != 0 { s4918::sys_munmap(base + 4096, 4096) } else { -1 };
        let ml_hole = if base != 0 { s4918::sys_mlock(base, 3 * 4096) } else { -1 };
        let mu_hole = if base != 0 { s4918::sys_munlock(base + 100, 2 * 4096) } else { -1 };
        let ml2_onfault = if base != 0 { s4918::sys_mlock2(base + 2 * 4096, 4096, 1) } else { -1 };
        let ml_zero = s4918::sys_mlock(0x10, 0);
        let mla_onfault_only = s4918::sys_mlockall(4);
        let mla_ok = s4918::sys_mlockall(1 | 4);
        let mua = s4918::sys_munlockall();
        if base != 0 { let _ = s4918::sys_munmap(base, 4096); let _ = s4918::sys_munmap(base + 2 * 4096, 4096); }
        let ok = q0 == 0 && p1 == 0 && q1 == 0x0040000 && p_rest == 0x0040000
            && io_set == 0 && io_get == 3 << 13 && io_group == 0 && io_get2 == (2 << 13) | 7
            && io_level == -22 && io_nobody == -3 && child_ok && io_rest == 0
            && wr == 7 && sf_ok == 0 && sf_flags == -22 && sf_pipe == -29 && sf_badf == -9
            && ml_ok == 0 && um == 0 && ml_hole == -12 && mu_hole == -12 && ml2_onfault == 0
            && ml_zero == 0 && mla_onfault_only == -22 && mla_ok == 0 && mua == 0;
        if ok {
            println!("[TEST 4918] personality, ioprio_*, sync_file_range y mlock* reales: estado por proceso, herencia en fork y huecos -ENOMEM");
        } else {
            println!("[TEST 4918] stubs reales failed: pers={},{},{},{} io={},{},{},{},{},{},{} hijo={} sf={},{},{},{},{} ml={},{},{},{},{},{},{},{},{}",
                q0, p1, q1, p_rest, io_set, io_get, io_group, io_get2, io_level, io_nobody, io_rest, child_ok,
                wr, sf_ok, sf_flags, sf_pipe, sf_badf, ml_ok, um, ml_hole, mu_hole, ml2_onfault, ml_zero, mla_onfault_only, mla_ok, mua);
        }
    }

    // 4919. nanosleep ante senales (limpieza 2c): -EINTR + rem con manejador; reinicio sin acortar con senal ignorada, bloqueada o SIGSTOP/SIGCONT
    {
        use portix_rt::syscall as s4919;
        fn ms4919() -> i64 {
            let mut t = s4919::Timespec::default();
            let _ = s4919::sys_clock_gettime(1, &mut t);
            t.tv_sec * 1000 + t.tv_nsec / 1_000_000
        }
        fn sleep4919(ms: i64) {
            let req = s4919::Timespec { tv_sec: ms / 1000, tv_nsec: (ms % 1000) * 1_000_000 };
            let _ = s4919::sys_nanosleep(&req, core::ptr::null_mut());
        }
        fn wait4919(fd: i32) -> bool {
            let mut b = [0u8; 1];
            s4919::sys_read(fd, b.as_mut_ptr(), 1) == 1
        }
        fn notify4919(fd: i32) {
            let _ = s4919::sys_write(fd, b"x".as_ptr(), 1);
        }
        fn wait_child4919(pid: i64) -> i32 {
            let mut st = 0i32;
            let w = portix_rt::process::waitpid(pid as i32, &mut st, 0);
            if w == pid && portix_rt::process::wifexited(st) { portix_rt::process::wexitstatus(st) } else { -1 }
        }
        // A) manejador: -EINTR, rem con lo que faltaba y el manejador ya ha corrido
        let mut pa = [0i32; 2];
        let _ = s4919::sys_pipe(pa.as_mut_ptr());
        let a = portix_rt::process::fork();
        if a == 0 {
            SIG_HITS.store(0, Ordering::SeqCst);
            let act = s4919::SigAction { sa_handler: usr1_handler as *const () as usize, sa_flags: 0, sa_mask: 0 };
            let _ = portix_rt::sigaction(s4919::SIGUSR1, Some(&act), None);
            let req = s4919::Timespec { tv_sec: 1, tv_nsec: 0 };
            let mut rem = s4919::Timespec { tv_sec: -1, tv_nsec: -1 };
            notify4919(pa[1]);
            let r = s4919::sys_nanosleep(&req, &mut rem);
            let hits = SIG_HITS.load(Ordering::SeqCst);
            let mut code = 0;
            if r != -4 { code |= 1; }
            if hits != 1 { code |= 2; }
            if !(rem.tv_sec == 0 && rem.tv_nsec > 300_000_000 && rem.tv_nsec < 1_000_000_000) { code |= 4; }
            portix_rt::process::exit(code);
        }
        let a_ok = a > 0 && wait4919(pa[0]);
        sleep4919(40);
        if a > 0 { let _ = portix_rt::process::kill(a as i32, s4919::SIGUSR1); }
        let a_code = if a > 0 { wait_child4919(a) } else { -1 };
        s4919::sys_close(pa[0]); s4919::sys_close(pa[1]);
        // B) senal ignorada y luego bloqueada: el sueno no se acorta ni toca rem
        let mut pb = [0i32; 2];
        let _ = s4919::sys_pipe(pb.as_mut_ptr());
        let b = portix_rt::process::fork();
        if b == 0 {
            SIG_HITS.store(0, Ordering::SeqCst);
            let ign = s4919::SigAction { sa_handler: s4919::SIG_IGN, sa_flags: 0, sa_mask: 0 };
            let _ = portix_rt::sigaction(s4919::SIGUSR2, Some(&ign), None);
            let act = s4919::SigAction { sa_handler: usr1_handler as *const () as usize, sa_flags: 0, sa_mask: 0 };
            let _ = portix_rt::sigaction(s4919::SIGUSR1, Some(&act), None);
            let _ = portix_rt::sigprocmask(s4919::SIG_BLOCK, Some(1u64 << s4919::SIGUSR1), None);
            let mut code = 0;
            for phase in 0..2 {
                let req = s4919::Timespec { tv_sec: 0, tv_nsec: 300_000_000 };
                let mut rem = s4919::Timespec { tv_sec: 77, tv_nsec: 77 };
                notify4919(pb[1]);
                let t0 = ms4919();
                let r = s4919::sys_nanosleep(&req, &mut rem);
                let dt = ms4919() - t0;
                if r != 0 { code |= 1 << (phase * 3); }
                if dt < 290 { code |= 2 << (phase * 3); }
                if rem.tv_sec != 77 || rem.tv_nsec != 77 { code |= 4 << (phase * 3); }
            }
            // la bloqueada sigue pendiente: al desbloquear corre el manejador
            let before = SIG_HITS.load(Ordering::SeqCst);
            let _ = portix_rt::sigprocmask(s4919::SIG_UNBLOCK, Some(1u64 << s4919::SIGUSR1), None);
            if before != 0 || SIG_HITS.load(Ordering::SeqCst) != 1 { code |= 64; }
            portix_rt::process::exit(code);
        }
        let mut b_ok = b > 0;
        for sig in [s4919::SIGUSR2, s4919::SIGUSR1] {
            b_ok = b_ok && wait4919(pb[0]);
            sleep4919(40);
            if b > 0 { let _ = portix_rt::process::kill(b as i32, sig); }
            sleep4919(40);
            if b > 0 { let _ = portix_rt::process::kill(b as i32, sig); }
        }
        let b_code = if b > 0 { wait_child4919(b) } else { -1 };
        s4919::sys_close(pb[0]); s4919::sys_close(pb[1]);
        // C) SIGSTOP + SIGCONT: el sueno se reinicia hasta el mismo plazo y devuelve 0
        let mut pc = [0i32; 2];
        let _ = s4919::sys_pipe(pc.as_mut_ptr());
        let c = portix_rt::process::fork();
        if c == 0 {
            let req = s4919::Timespec { tv_sec: 0, tv_nsec: 400_000_000 };
            notify4919(pc[1]);
            let t0 = ms4919();
            let r = s4919::sys_nanosleep(&req, core::ptr::null_mut());
            let dt = ms4919() - t0;
            let mut code = 0;
            if r != 0 { code |= 1; }
            if dt < 390 { code |= 2; }
            portix_rt::process::exit(code);
        }
        let c_ok = c > 0 && wait4919(pc[0]);
        sleep4919(40);
        if c > 0 { let _ = portix_rt::process::kill(c as i32, s4919::SIGSTOP); }
        sleep4919(100);
        if c > 0 { let _ = portix_rt::process::kill(c as i32, s4919::SIGCONT); }
        let c_code = if c > 0 { wait_child4919(c) } else { -1 };
        s4919::sys_close(pc[0]); s4919::sys_close(pc[1]);
        if a_ok && a_code == 0 && b_ok && b_code == 0 && c_ok && c_code == 0 {
            println!("[TEST 4919] nanosleep ante senales: -EINTR y rem con manejador (que corre antes); sin acortar con senal ignorada, bloqueada o SIGSTOP/SIGCONT");
        } else {
            println!("[TEST 4919] nanosleep senales failed: a={},{} b={},{} c={},{}", a_ok, a_code, b_ok, b_code, c_ok, c_code);
        }
    }

    // 4920. setitimer/getitimer reales (limpieza 2c): intervalo de ITIMER_REAL, ITIMER_VIRTUAL y ITIMER_PROF por tiempo de CPU, alarm sin intervalo y fork sin herencia
    {
        use portix_rt::syscall as s4920;
        static ALRM4920: AtomicU64 = AtomicU64::new(0);
        static VT4920: AtomicU64 = AtomicU64::new(0);
        static PROF4920: AtomicU64 = AtomicU64::new(0);
        extern "C" fn h4920(sig: u64) {
            match sig { 14 => { ALRM4920.fetch_add(1, Ordering::SeqCst); } 26 => { VT4920.fetch_add(1, Ordering::SeqCst); } 27 => { PROF4920.fetch_add(1, Ordering::SeqCst); } _ => {} }
        }
        fn ms4920() -> i64 {
            let mut t = s4920::Timespec::default();
            let _ = s4920::sys_clock_gettime(1, &mut t);
            t.tv_sec * 1000 + t.tv_nsec / 1_000_000
        }
        fn it4920(v_ms: i64, i_ms: i64) -> s4920::ITimerVal {
            let mut it = s4920::ITimerVal::default();
            it.it_value.tv_sec = v_ms / 1000; it.it_value.tv_usec = (v_ms % 1000) * 1000;
            it.it_interval.tv_sec = i_ms / 1000; it.it_interval.tv_usec = (i_ms % 1000) * 1000;
            it
        }
        fn usec4920(t: &s4920::TimeVal) -> i64 { t.tv_sec * 1_000_000 + t.tv_usec }
        for sig in [14, 26, 27] {
            let act = s4920::SigAction { sa_handler: h4920 as *const () as usize, sa_flags: 0, sa_mask: 0 };
            let _ = portix_rt::sigaction(sig, Some(&act), None);
        }
        // ITIMER_REAL periodico de 30 ms durante ~300 ms
        let r_set = s4920::sys_setitimer(0, &it4920(30, 30), core::ptr::null_mut());
        let mut g = s4920::ITimerVal::default();
        let r_get = s4920::sys_getitimer(0, &mut g);
        let g_ok = usec4920(&g.it_interval) == 30_000 && usec4920(&g.it_value) > 0 && usec4920(&g.it_value) <= 30_000;
        let t0 = ms4920();
        while ms4920() - t0 < 300 {
            let req = s4920::Timespec { tv_sec: 0, tv_nsec: 20_000_000 };
            let _ = s4920::sys_nanosleep(&req, core::ptr::null_mut());
        }
        // new_value NULL = desarmar (Linux); old_value trae el intervalo
        let mut old = s4920::ITimerVal::default();
        let r_null = s4920::sys_setitimer(0, core::ptr::null(), &mut old);
        let alrm = ALRM4920.load(Ordering::SeqCst);
        let r_get2 = s4920::sys_getitimer(0, &mut g);
        let disarmed = r_get2 == 0 && usec4920(&g.it_value) == 0 && usec4920(&g.it_interval) == 0;
        let old_ok = usec4920(&old.it_interval) == 30_000;
        // alarm() deja ITIMER_REAL sin intervalo
        let _ = s4920::sys_setitimer(0, &it4920(5000, 1000), core::ptr::null_mut());
        let _ = s4920::sys_alarm(7);
        let _ = s4920::sys_getitimer(0, &mut g);
        let alarm_ok = usec4920(&g.it_interval) == 0 && g.it_value.tv_sec >= 6 && g.it_value.tv_sec <= 7;
        let _ = s4920::sys_alarm(0);
        // ITIMER_VIRTUAL no avanza durmiendo
        let r_v = s4920::sys_setitimer(1, &it4920(50, 0), core::ptr::null_mut());
        let req = s4920::Timespec { tv_sec: 0, tv_nsec: 200_000_000 };
        let _ = s4920::sys_nanosleep(&req, core::ptr::null_mut());
        let _ = s4920::sys_getitimer(1, &mut g);
        let still = usec4920(&g.it_value) >= 30_000 && VT4920.load(Ordering::SeqCst) == 0;
        // ... y dispara SIGVTALRM con CPU de usuario; ITIMER_PROF dispara SIGPROF
        let r_p = s4920::sys_setitimer(2, &it4920(50, 0), core::ptr::null_mut());
        let t1 = ms4920();
        let mut x: u64 = 1;
        while (VT4920.load(Ordering::SeqCst) == 0 || PROF4920.load(Ordering::SeqCst) == 0) && ms4920() - t1 < 5000 {
            for _ in 0..10_000 { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); }
        }
        let vt = VT4920.load(Ordering::SeqCst);
        let prof = PROF4920.load(Ordering::SeqCst);
        // un disparo: sin intervalo queda desarmado
        let _ = s4920::sys_getitimer(1, &mut g);
        let v_end = usec4920(&g.it_value) == 0;
        // fork no hereda; tiempos invalidos -EINVAL
        let _ = s4920::sys_setitimer(1, &it4920(10_000, 0), core::ptr::null_mut());
        let pid = portix_rt::process::fork();
        if pid == 0 {
            let mut h = s4920::ITimerVal::default();
            let _ = s4920::sys_getitimer(1, &mut h);
            portix_rt::process::exit(if usec4920(&h.it_value) == 0 { 0 } else { 1 });
        }
        let mut st = 0i32;
        let w = if pid > 0 { portix_rt::process::waitpid(pid as i32, &mut st, 0) } else { -1 };
        let child_ok = w == pid && portix_rt::process::wifexited(st) && portix_rt::process::wexitstatus(st) == 0;
        let mut bad_conn = it4920(10, 0);
        bad_conn.it_interval.tv_usec = 1_000_000;
        let r_inval = s4920::sys_setitimer(0, &bad_conn, core::ptr::null_mut());
        let _ = s4920::sys_setitimer(1, core::ptr::null(), core::ptr::null_mut());
        let _ = s4920::sys_setitimer(2, core::ptr::null(), core::ptr::null_mut());
        for sig in [14, 26, 27] {
            let dfl = s4920::SigAction { sa_handler: s4920::SIG_DFL, sa_flags: 0, sa_mask: 0 };
            let _ = portix_rt::sigaction(sig, Some(&dfl), None);
        }
        let ok = r_set == 0 && r_get == 0 && g_ok && alrm >= 4 && r_null == 0 && old_ok && disarmed
            && alarm_ok && r_v == 0 && still && r_p == 0 && vt == 1 && prof >= 1 && v_end && child_ok && r_inval == -22 && x != 0;
        if ok {
            println!("[TEST 4920] setitimer/getitimer reales: intervalo de ITIMER_REAL ({} disparos), SIGVTALRM y SIGPROF por tiempo de CPU, alarm sin intervalo y fork sin herencia", alrm);
        } else {
            println!("[TEST 4920] setitimer failed: set={} get={} g_ok={} alrm={} null={} viejo={} desarm={} alarm={} v={} quieto={} p={} vt={} prof={} vfin={} hijo={} inval={}",
                r_set, r_get, g_ok, alrm, r_null, old_ok, disarmed, alarm_ok, r_v, still, r_p, vt, prof, v_end, child_ok, r_inval);
        }
    }

    // 4921. [2.2.0] Politica NUMA real por proceso con la semantica de Linux en un solo nodo
    //       (set/get_mempolicy, set_mempolicy_home_node, migrate_pages, move_pages)
    {
        use portix_rt::syscall as s;
        let n0 = 1u64;
        let n01 = 3u64;
        let n1 = 2u64;
        let mut mode = -1i32;
        let mut mask = 0xffu64;
        // Guardar y leer: MPOL_BIND {0}
        let bind = s::sys_set_mempolicy(2, &n0, 64);
        let g_bind = s::sys_get_mempolicy(&mut mode, &mut mask, 64, 0, 0);
        let bind_ok = bind == 0 && g_bind == 0 && mode == 2 && mask == 1;
        // MPOL_INTERLEAVE|MPOL_F_STATIC_NODES con {0,1}: se informa la mascara del usuario
        let inter = s::sys_set_mempolicy(3 | 0x8000, &n01, 64);
        let g_inter = s::sys_get_mempolicy(&mut mode, &mut mask, 64, 0, 0);
        let inter_ok = inter == 0 && g_inter == 0 && mode == (3 | 0x8000) && mask == 3;
        let mut sig = -1i32;
        let next_node = s::sys_get_mempolicy(&mut sig, core::ptr::null_mut(), 0, 0, 1); // MPOL_F_NODE
        let sig_ok = next_node == 0 && sig == 0;
        // MPOL_PREFERRED sin nodos pasa a MPOL_LOCAL con la mascara vacia
        let pref = s::sys_set_mempolicy(1, core::ptr::null(), 0);
        let g_pref = s::sys_get_mempolicy(&mut mode, &mut mask, 64, 0, 0);
        let local_ok = pref == 0 && g_pref == 0 && mode == 4 && mask == 0;
        // Rechazos (la politica no cambia): solo nodos sin memoria, DEFAULT con nodos,
        // BIND sin nodos, STATIC|RELATIVE juntos, NUMA_BALANCING fuera de BIND
        let r_n1 = s::sys_set_mempolicy(2, &n1, 64);
        let r_def = s::sys_set_mempolicy(0, &n0, 64);
        let r_empty = s::sys_set_mempolicy(2, core::ptr::null(), 0);
        let r_both = s::sys_set_mempolicy(2 | 0x8000 | 0x4000, &n0, 64);
        let r_bal = s::sys_set_mempolicy(3 | 0x2000, &n0, 64);
        let r_maxnode = s::sys_set_mempolicy(2, &n0, 0);
        let g_still = s::sys_get_mempolicy(&mut mode, &mut mask, 64, 0, 0);
        let rejections_ok = r_n1 == -22 && r_def == -22 && r_empty == -22 && r_both == -22
            && r_bal == -22 && r_maxnode == -22 && g_still == 0 && mode == 4;
        // Consultas: nodos permitidos, combinaciones invalidas, MPOL_F_NODE sin reparto,
        // direccion sin MPOL_F_ADDR y politica de una direccion
        let mut perm = 0u64;
        let g_perm = s::sys_get_mempolicy(&mut mode, &mut perm, 64, 0, 4);
        let g_bad_perm = s::sys_get_mempolicy(&mut mode, &mut perm, 64, 0, 4 | 1);
        let g_local_node = s::sys_get_mempolicy(&mut mode, core::ptr::null_mut(), 0, 0, 1);
        let local_var = 7u64;
        let dir = &local_var as *const u64 as usize;
        let g_no_addr = s::sys_get_mempolicy(&mut mode, core::ptr::null_mut(), 0, dir, 0);
        let mut dir_mode = -1i32;
        let g_dir = s::sys_get_mempolicy(&mut dir_mode, core::ptr::null_mut(), 0, dir, 2);
        let mut dir_node = -1i32;
        let g_addr_node = s::sys_get_mempolicy(&mut dir_node, core::ptr::null_mut(), 0, dir, 2 | 1);
        let g_bad_addr = s::sys_get_mempolicy(&mut mode, core::ptr::null_mut(), 0, 8, 2);
        let queries_ok = g_perm == 0 && perm == 1 && g_bad_perm == -22 && g_local_node == -22
            && g_no_addr == -22 && g_dir == 0 && dir_mode == 0 && g_addr_node == 0 && dir_node == 0
            && g_bad_addr == -14;
        // fork hereda la politica (MPOL_BIND {0})
        let _ = s::sys_set_mempolicy(2, &n0, 64);
        let child = portix_rt::process::fork();
        if child == 0 {
            let mut m = -1i32;
            let mut k = 0u64;
            let r = s::sys_get_mempolicy(&mut m, &mut k, 64, 0, 0);
            portix_rt::process::exit(if r == 0 && k == 1 { m } else { 99 });
        }
        let mut st = 0i32;
        let expected = if child > 0 { portix_rt::process::waitpid(child as i32, &mut st, 0) } else { -1 };
        let fork_ok = child > 0 && expected == child && portix_rt::process::wifexited(st)
            && portix_rt::process::wexitstatus(st) == 2;
        // home_node: solo el nodo 0
        let h_n1 = s::sys_set_mempolicy_home_node(0x20000000, 4096, 1, 0);
        let h_n0 = s::sys_set_mempolicy_home_node(0x20000000, 4096, 0, 0);
        let home_ok = h_n1 == -22 && h_n0 == 0;
        // migrate_pages: pid 0 es el propio proceso; nodos ajenos sin root, -EPERM
        let m_self = s::sys_migrate_pages(0, 64, &n0 as *const u64 as *const u8, &n0 as *const u64 as *const u8);
        let m_n1 = s::sys_migrate_pages(0, 64, &n0 as *const u64 as *const u8, &n1 as *const u64 as *const u8);
        let migrate_ok = m_self == 0 && m_n1 == -1;
        // move_pages: estado por pagina (nodo 0 con marco, -ENOENT sin tocar, -EFAULT ajena)
        let area = s::sys_mmap(0, 8192, 3, 0x22);
        let mut move_ok = false;
        let mut est = [77i32; 3];
        let mut est2 = [77i32; 1];
        let (mut r_mp, mut r_dest, mut r_bad_dest, mut r_all) = (1i64, 1i64, 1i64, 1i64);
        if area > 0 {
            let a = area as usize;
            unsafe { core::ptr::write_volatile(a as *mut u8, 1); }
            let pages = [a, a + 4096, 8usize];
            r_mp = s::sys_move_pages(0, 3, pages.as_ptr(), core::ptr::null(), est.as_mut_ptr(), 0);
            let dest0 = [0i32];
            r_dest = s::sys_move_pages(0, 1, pages.as_ptr(), dest0.as_ptr(), est2.as_mut_ptr(), 2);
            let dest1 = [1i32];
            r_bad_dest = s::sys_move_pages(0, 1, pages.as_ptr(), dest1.as_ptr(), est2.as_mut_ptr(), 2);
            r_all = s::sys_move_pages(0, 1, pages.as_ptr(), core::ptr::null(), est2.as_mut_ptr(), 4);
            move_ok = r_mp == 0 && est[0] == 0 && est[1] == -2 && est[2] == -14
                && r_dest == 0 && r_bad_dest == -19 && r_all == -1;
            let _ = s::sys_munmap(a, 8192);
        }
        let reset = s::sys_set_mempolicy(0, core::ptr::null(), 0);
        let g_reset = s::sys_get_mempolicy(&mut mode, &mut mask, 64, 0, 0);
        let reset_ok = reset == 0 && g_reset == 0 && mode == 0 && mask == 0;
        if bind_ok && inter_ok && sig_ok && local_ok && rejections_ok && queries_ok && fork_ok
            && home_ok && migrate_ok && move_ok && reset_ok {
            println!("[TEST 4921] politica NUMA real por proceso: bind, interleave estatico, local, herencia en fork, home_node, migrate_pages y estado de move_pages");
        } else {
            println!("[TEST 4921] politica NUMA fallo: bind={} inter={} sig={} local={} rechazos={} [{} {} {} {} {} {}] consultas={} [{} {} {} {} {} {} {} {}] fork={} home={} migrate={} [{} {}] move={} [{} {:?} {} {} {}] reset={}",
                bind_ok, inter_ok, sig_ok, local_ok, rejections_ok, r_n1, r_def, r_empty, r_both, r_bal, r_maxnode,
                queries_ok, g_perm, perm, g_bad_perm, g_local_node, g_no_addr, g_dir, g_addr_node, g_bad_addr,
                fork_ok, home_ok, migrate_ok, m_self, m_n1, move_ok, r_mp, est, r_dest, r_bad_dest, r_all, reset_ok);
        }
    }
    // 4922. [2.2.0] Lista robusta de futex al morir, como exit_robust_list de Linux:
    //       FUTEX_OWNER_DIED en los futex del muerto (exit y SIGKILL), operacion pendiente,
    //       entrada PI, ajenos intactos, lista circular acotada y cabeza basura inocua
    {
        use portix_rt::syscall as s;
        const WAITERS: u32 = 0x8000_0000;
        const DIED: u32 = 0x4000_0000;
        let page = s::sys_mmap(0, 4096, 3, 0x21); // MAP_SHARED | MAP_ANONYMOUS
        let yo = s::sys_getpid() as u32;
        let mut r = [0u32; 12];
        let mut ok_children = [false; 4];
        let mut info = [0i64; 6];
        if page > 0 {
            let b = page as usize;
            let w64 = |off: usize, v: u64| unsafe { core::ptr::write_volatile((b + off) as *mut u64, v) };
            let r32 = |off: usize| unsafe { core::ptr::read_volatile((b + off) as *const u32) };
            let w32 = |off: usize, v: u32| unsafe { core::ptr::write_volatile((b + off) as *mut u32, v) };
            // Antes de fork el padre registra una cabeza: el hijo no la hereda.
            let _ = s::sys_set_robust_list(b + 3000, 24);
            // Hijo 1: muere con exit. Cabeza en +0, desplazamiento 16, entradas en
            // +64 (propio, con esperadores), +128 (ajeno), +192 (palabra a 0),
            // +256 (PI, propio) y pendiente en +320 (propio).
            let h1 = portix_rt::process::fork();
            if h1 == 0 {
                let mut cab = 77usize;
                let mut lon = 0usize;
                let g = s::sys_get_robust_list(0, &mut cab, &mut lon);
                w32(4000, if g == 0 && cab == 0 && lon == 24 { 1 } else { 2 });
                let t = s::sys_getpid() as u32;
                w64(0, (b + 64) as u64); w64(8, 16); w64(16, (b + 320) as u64);
                w64(64, (b + 128) as u64); w32(64 + 16, t | WAITERS);
                w64(128, (b + 192) as u64); w32(128 + 16, yo);
                w64(192, (b + 256 + 1) as u64); w32(192 + 16, 0);
                w64(256, b as u64); w32(256 + 16, t);
                w32(320 + 16, t);
                let rr = s::sys_set_robust_list(b, 24);
                portix_rt::process::exit(if rr == 0 { 7 } else { 9 });
            }
            let mut st = 0i32;
            let e1 = if h1 > 0 { portix_rt::process::waitpid(h1 as i32, &mut st, 0) } else { -1 };
            ok_children[0] = e1 == h1 && portix_rt::process::wifexited(st) && portix_rt::process::wexitstatus(st) == 7;
            r[0] = r32(64 + 16); r[1] = r32(128 + 16); r[2] = r32(192 + 16); r[3] = r32(256 + 16);
            r[4] = r32(320 + 16); r[5] = r32(4000);
            // Hijo 2: muere por SIGKILL con un mutex cogido (+1024, palabra en +1040).
            w32(4004, 0);
            let h2 = portix_rt::process::fork();
            if h2 == 0 {
                let t = s::sys_getpid() as u32;
                w64(1024, (b + 1024 + 64) as u64); w64(1032, 16); w64(1040, 0);
                w64(1088, (b + 1024) as u64); w32(1088 + 16, t);
                let _ = s::sys_set_robust_list(b + 1024, 24);
                w32(4004, 1);
                let ts = s::Timespec { tv_sec: 10, tv_nsec: 0 };
                loop { let _ = s::sys_nanosleep(&ts, core::ptr::null_mut()); }
            }
            if h2 > 0 {
                let short_wait = s::Timespec { tv_sec: 0, tv_nsec: 10_000_000 };
                let mut n = 0;
                while r32(4004) != 1 && n < 500 { let _ = s::sys_nanosleep(&short_wait, core::ptr::null_mut()); n += 1; }
                info[0] = s::sys_kill(h2 as i32, 9);
                let mut st2 = 0i32;
                let e2 = portix_rt::process::waitpid(h2 as i32, &mut st2, 0);
                ok_children[1] = e2 == h2 && portix_rt::process::wifsignaled(st2) && portix_rt::process::wtermsig(st2) == 9;
            }
            r[6] = r32(1088 + 16);
            // Hijo 3: lista circular (la entrada apunta a si misma): el recorrido se
            // corta en 2048 entradas y el hijo termina normal; su futex queda marcado.
            let h3 = portix_rt::process::fork();
            if h3 == 0 {
                let t = s::sys_getpid() as u32;
                w64(2048, (b + 2048 + 64) as u64); w64(2056, 16); w64(2064, 0);
                w64(2112, (b + 2112) as u64); w32(2112 + 16, t);
                let _ = s::sys_set_robust_list(b + 2048, 24);
                portix_rt::process::exit(5);
            }
            let mut st3 = 0i32;
            let e3 = if h3 > 0 { portix_rt::process::waitpid(h3 as i32, &mut st3, 0) } else { -1 };
            ok_children[2] = e3 == h3 && portix_rt::process::wifexited(st3) && portix_rt::process::wexitstatus(st3) == 5;
            r[7] = r32(2112 + 16);
            // Hijo 4: cabeza basura (sin mapear): se acepta y morir no hace nada.
            let h4 = portix_rt::process::fork();
            if h4 == 0 {
                let rr = s::sys_set_robust_list(0x10, 24);
                portix_rt::process::exit(if rr == 0 { 6 } else { 8 });
            }
            let mut st4 = 0i32;
            let e4 = if h4 > 0 { portix_rt::process::waitpid(h4 as i32, &mut st4, 0) } else { -1 };
            ok_children[3] = e4 == h4 && portix_rt::process::wifexited(st4) && portix_rt::process::wexitstatus(st4) == 6;
            let _ = s::sys_set_robust_list(0, 24);
            let _ = s::sys_munmap(b, 4096);
        }
        // get_robust_list: pid negativo o inexistente, -ESRCH; len siempre 24.
        let mut cab = 1usize;
        let mut lon = 0usize;
        info[1] = s::sys_get_robust_list(-1, &mut cab, &mut lon) as i64;
        info[2] = s::sys_get_robust_list(99999, &mut cab, &mut lon) as i64;
        info[3] = s::sys_get_robust_list(0, &mut cab, &mut lon) as i64;
        let queries_ok = info[1] == -3 && info[2] == -3 && info[3] == 0 && cab == 0 && lon == 24;
        let marks_ok = r[0] == (WAITERS | DIED) && r[1] == yo && r[2] == 0 && r[3] == DIED
            && r[4] == DIED && r[5] == 1 && r[6] == DIED && r[7] == DIED;
        if page > 0 && marks_ok && ok_children == [true; 4] && info[0] == 0 && queries_ok {
            println!("[TEST 4922] lista robusta de futex al morir: FUTEX_OWNER_DIED por exit y por SIGKILL, pendiente, PI, ajenos intactos, lista circular acotada y cabeza basura inocua");
        } else {
            println!("[TEST 4922] lista robusta fallo: pagina={} marcas=[{:#x} {:#x} {:#x} {:#x} {:#x} fork={} kill={:#x} circ={:#x}] yo={:#x} hijos={:?} kill={} consultas={:?} cab={} lon={}",
                page, r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], yo, ok_children, info[0], &info[1..4], cab, lon);
        }
    }

    // 4923. fadvise64 y readahead con la semantica de Linux: -EBADF antes que el consejo,
    //       -ESPIPE en tuberias, -EINVAL con len negativo, readahead -EINVAL fuera de
    //       ficheros regulares y -EBADF sin lectura; WILLNEED/readahead precargan sin
    //       alterar el contenido ni la posicion del fichero
    {
        use portix_rt::syscall as s;
        let path = b"/tmp/fadv_4923\0";
        let mut data = [0u8; 9000];
        for (i, x) in data.iter_mut().enumerate() { *x = (i % 251) as u8; }
        let mut r = [0i64; 16];
        let fd = s::sys_open(path.as_ptr(), 0x242) as i32; // O_RDWR|O_CREAT|O_TRUNC
        if fd >= 0 {
            r[0] = s::sys_write(fd, data.as_ptr(), data.len());
            r[1] = s::sys_fadvise64(fd, 0, 0, portix_rt::POSIX_FADV_WILLNEED);
            r[2] = s::sys_readahead(fd, 4096, 1 << 30);
            r[3] = s::sys_readahead(fd, 1 << 40, 10); // mas alla del final: 0
            r[4] = s::sys_fadvise64(fd, 0, -1, 0);
            let pos = s::sys_lseek(fd, 0, 1); // SEEK_CUR: sigue al final de lo escrito
            let mut got = [0u8; 9000];
            let n = s::sys_pread64(fd, got.as_mut_ptr(), got.len(), 0);
            r[5] = if pos == 9000 && n == 9000 && got[..] == data[..] { 1 } else { -pos * 100000 - n };
            s::sys_close(fd);
        }
        let wfd = s::sys_open(path.as_ptr(), 1) as i32; // O_WRONLY
        r[6] = if wfd >= 0 { s::sys_readahead(wfd, 0, 100) } else { wfd as i64 };
        r[7] = if wfd >= 0 { s::sys_fadvise64(wfd, 0, 100, portix_rt::POSIX_FADV_DONTNEED) } else { wfd as i64 };
        if wfd >= 0 { s::sys_close(wfd); }
        let mut p = [-1i32; 2];
        if s::sys_pipe(p.as_mut_ptr()) == 0 {
            r[8] = s::sys_fadvise64(p[0], 0, 0, 999); // -ESPIPE manda sobre el consejo
            r[9] = s::sys_readahead(p[0], 0, 100);
            r[10] = s::sys_readahead(p[1], 0, 100);
            s::sys_close(p[0]); s::sys_close(p[1]);
        }
        r[11] = s::sys_fadvise64(-1, -5, -5, 999); // -EBADF manda sobre todo
        let efd = s::sys_eventfd2(0, 0);
        r[12] = if efd >= 0 { s::sys_fadvise64(efd, 0, 0, portix_rt::POSIX_FADV_RANDOM) } else { efd as i64 };
        r[13] = if efd >= 0 { s::sys_fadvise64(efd, 0, 0, 6) } else { efd as i64 };
        if efd >= 0 { s::sys_close(efd); }
        let dfd = s::sys_open(b"/tmp\0".as_ptr(), 0x10000) as i32; // O_DIRECTORY
        r[14] = if dfd >= 0 { s::sys_readahead(dfd, 0, 100) } else { dfd as i64 };
        r[15] = if dfd >= 0 { s::sys_fadvise64(dfd, 0, 0, portix_rt::POSIX_FADV_SEQUENTIAL) } else { dfd as i64 };
        if dfd >= 0 { s::sys_close(dfd); }
        s::sys_unlink(path.as_ptr());
        let expected = [9000i64, 0, 0, 0, -22, 1, -9, 0, -29, -22, -9, -9, 0, -22, -22, 0];
        if fd >= 0 && r == expected {
            println!("[TEST 4923] fadvise64 y readahead como Linux: EBADF primero, ESPIPE en tuberias, EINVAL fuera de ficheros regulares, sin lectura EBADF y precarga sin efectos visibles");
        } else {
            println!("[TEST 4923] fadvise64/readahead: fd={} r={:?} esperado={:?}", fd, r, expected);
        }
    }
    // 4924. Futex compartidos entre procesos (clave fisica, como get_futex_key de Linux):
    //       sin FUTEX_PRIVATE_FLAG, el padre despierta al hijo que espera en MAP_SHARED
    //       anonimo, en un memfd mapeado en OTRA direccion y con futex_waitv; con la
    //       marca privada, procesos distintos no se ven (el hijo agota su plazo)
    {
        use portix_rt::syscall as s;
        const WAIT: i32 = 0;
        const WAKE: i32 = 1;
        const PRIV: i32 = 128;
        fn sleep_ms(ms: i64) {
            let ts = s::Timespec { tv_sec: 0, tv_nsec: ms * 1_000_000 };
            s::sys_nanosleep(&ts, core::ptr::null_mut());
        }
        fn read32(d: usize) -> u32 { unsafe { core::ptr::read_volatile(d as *const u32) } }
        fn put32(d: usize, v: u32) { unsafe { core::ptr::write_volatile(d as *mut u32, v) } }
        fn put64(d: usize, v: i64) { unsafe { core::ptr::write_volatile(d as *mut i64, v) } }
        fn read64(d: usize) -> i64 { unsafe { core::ptr::read_volatile(d as *const i64) } }
        // Espera a que el hijo avise de que va a dormir; despues reintenta el WAKE
        // hasta que despierte a alguien (o se rinde y mata al hijo).
        fn wake_child(child: i64, ready: usize, word: usize) -> i64 {
            let mut k = 0;
            while read32(ready) == 0 && k < 2000 { sleep_ms(1); k += 1; }
            for _ in 0..300 {
                let n = s::sys_futex(word as *mut u32, WAKE, 1, core::ptr::null(), core::ptr::null_mut(), 0);
                if n != 0 { return n; }
                sleep_ms(10);
            }
            if child > 0 { s::sys_kill(child as i32, 9); }
            0
        }
        fn reap(child: i64) -> i32 {
            let mut st = 0i32;
            if child <= 0 || portix_rt::process::waitpid(child as i32, &mut st, 0) != child { return -1; }
            if portix_rt::process::wifexited(st) { portix_rt::process::wexitstatus(st) } else { 1000 + (st & 0x7f) }
        }
        let a = s::sys_mmap(0, 4096, 3, 0x21); // MAP_SHARED|MAP_ANONYMOUS
        let mut r = [0i64; 12];
        let mut mfd = -1i64;
        if a > 0 {
            let a = a as usize;
            // A) FUTEX_WAIT / FUTEX_WAKE compartidos sobre MAP_SHARED anonimo.
            let child = portix_rt::process::fork();
            if child == 0 {
                put32(a + 128, 1);
                let ret = s::sys_futex(a as *mut u32, WAIT, 0, core::ptr::null(), core::ptr::null_mut(), 0);
                put64(a + 64, ret);
                portix_rt::process::exit(3);
            }
            r[0] = wake_child(child, a + 128, a);
            r[1] = reap(child) as i64;
            r[2] = read64(a + 64);
            // B) La misma pagina de un memfd mapeada en dos direcciones: el hijo espera
            //    en la primera y el padre despierta por la segunda.
            mfd = s::sys_memfd_create(b"fx4924\0".as_ptr(), 0);
            let (m1, m2) = if mfd >= 0 && s::sys_ftruncate(mfd as i32, 4096) == 0 {
                (s::sys_mmap_off(0, 4096, 3, 0x01, mfd as i32, 0), s::sys_mmap_off(0, 4096, 3, 0x01, mfd as i32, 0))
            } else { (-1, -1) };
            if m1 > 0 && m2 > 0 && m1 != m2 {
                let child = portix_rt::process::fork();
                if child == 0 {
                    put32(a + 140, 1);
                    let ret = s::sys_futex(m1 as *mut u32, WAIT, 0, core::ptr::null(), core::ptr::null_mut(), 0);
                    put64(a + 88, ret);
                    portix_rt::process::exit(3);
                }
                r[3] = wake_child(child, a + 140, m2 as usize);
                r[4] = reap(child) as i64 * 100 + read64(a + 88);
                s::sys_munmap(m1 as usize, 4096);
                s::sys_munmap(m2 as usize, 4096);
            } else {
                r[3] = -1000 - m1;
                r[4] = -1000 - m2;
            }
            if mfd >= 0 { s::sys_close(mfd as i32); }
            // C) Con FUTEX_PRIVATE_FLAG los procesos no comparten futex: ni el WAKE
            //    privado ni el compartido del padre despiertan al hijo, que agota su plazo.
            let child = portix_rt::process::fork();
            if child == 0 {
                let deadline = s::Timespec { tv_sec: 0, tv_nsec: 600_000_000 };
                put32(a + 132, 1);
                let ret = s::sys_futex((a + 4) as *mut u32, WAIT | PRIV, 0, &deadline, core::ptr::null_mut(), 0);
                put64(a + 72, ret);
                portix_rt::process::exit(3);
            }
            let mut k = 0;
            while read32(a + 132) == 0 && k < 2000 { sleep_ms(1); k += 1; }
            sleep_ms(150);
            r[5] = s::sys_futex((a + 4) as *mut u32, WAKE | PRIV, 1, core::ptr::null(), core::ptr::null_mut(), 0);
            r[6] = s::sys_futex((a + 4) as *mut u32, WAKE, 1, core::ptr::null(), core::ptr::null_mut(), 0);
            r[7] = reap(child) as i64;
            r[8] = read64(a + 72);
            // D) futex_waitv sin FUTEX2_PRIVATE: tambien clave fisica.
            let child = portix_rt::process::fork();
            if child == 0 {
                let w = s::FutexWaitv { val: 0, uaddr: a + 8, flags: 2, __reserved: 0 }; // FUTEX2_SIZE_U32
                put32(a + 136, 1);
                let ret = s::sys_futex_waitv(&w, 1, 0, core::ptr::null(), 0);
                put64(a + 80, ret as i64);
                portix_rt::process::exit(3);
            }
            r[9] = wake_child(child, a + 136, a + 8);
            r[10] = reap(child) as i64;
            r[11] = read64(a + 80);
            s::sys_munmap(a, 4096);
        }
        let expected = [1i64, 3, 0, 1, 300, 0, 0, 3, -110, 1, 3, 0];
        if a > 0 && r == expected {
            println!("[TEST 4924] futex compartidos entre procesos: clave fisica sin FUTEX_PRIVATE_FLAG (MAP_SHARED, memfd en dos direcciones y futex_waitv) y aislamiento con la marca privada");
        } else {
            println!("[TEST 4924] futex compartidos: a={} memfd={} r={:?} esperado={:?}", a, mfd, r, expected);
        }
    }
}
