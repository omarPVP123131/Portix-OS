//! TEST 3988 a 4371, en el orden de la suite. Incluye la TEST 5018 (/bin/init como pid 1).
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 3988. Linux CLONE_NEWNET Flag & Isolated Network Loopback Interface Verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3988] SIN-SUSTRATO (T-201): Linux CLONE_NEWNET Flag & Isolated Network Loopback Interface Verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3989. Linux CLONE_NEWUTS Hostname & Domain Isolation Verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3989] SIN-SUSTRATO (T-201): Linux CLONE_NEWUTS Hostname & Domain Isolation Verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3990. Linux CLONE_NEWIPC System V & POSIX Message Queue Isolation Verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3990] SIN-SUSTRATO (T-201): Linux CLONE_NEWIPC System V & POSIX Message Queue Isolation Verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3991. Linux CLONE_NEWUSER UID & GID Mapping Credentials Verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3991] SIN-SUSTRATO (T-201): Linux CLONE_NEWUSER UID & GID Mapping Credentials Verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3992. Cgroups Memory Controller Hard Limit Allocation Enforcement Verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3992] SIN-SUSTRATO (T-201): Cgroups Memory Controller Hard Limit Allocation Enforcement Verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3993. Cgroups CPU Bandwidth Quota & Period Scheduling Throttle Verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3993] SIN-SUSTRATO (T-201): Cgroups CPU Bandwidth Quota & Period Scheduling Throttle Verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // ── ÉPOCA CLXXXVII: MEMORIA VIRTUAL AVANZADA (COW, DEMAND PAGING Y SWAP) ──

    // 4007. Read-Only PTE Protection Mutation on Fork
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        // Tras fork, la primera escritura del PADRE tambien debe copiar (ambos comparten solo lectura).
        let mut dato: Vec<u32> = alloc::vec![7u32; 2048];
        let pid = fork();
        if pid == 0 {
            sleep(1);
            exit(if dato[1000] == 7 { 0 } else { 1 }); // el hijo no debe ver la escritura del padre
        }
        dato[1000] = 99;
        let mut st = 0;
        waitpid(pid as i32, &mut st, 0);
        if pid > 0 && dato[1000] == 99 && portix_rt::wexitstatus(st) == 0 {
            println!("[TEST 4007] PTE de solo lectura tras fork: la escritura del padre no se filtra al hijo verified");
        } else {
            println!("[TEST 4007] ro-pte fork failed: padre={} st={}", dato[1000], st);
        }
    }

    // 4011. Demand Paging Lazy Allocation on First Access
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        // mmap anonimo de 8 MiB: solo se materializan las paginas tocadas.
        let len = 8 * 1024 * 1024;
        let p = portix_rt::syscall::sys_mmap(0, len, 3, 0x22);
        let mut ok = false;
        if p > 0 {
            let base = p as usize as *mut u8;
            unsafe {
                *base.add(len - 1) = 0x42;
                *base.add(0) = 0x24;
                ok = *base.add(len - 1) == 0x42 && *base.add(0) == 0x24 && *base.add(len / 2) == 0;
            }
            let _ = portix_rt::syscall::sys_munmap(p as usize, len);
        }
        if ok {
            println!("[TEST 4011] paginacion por demanda: 8 MiB mapeados, primera y ultima pagina escritas, el medio lee 0 verified");
        } else {
            println!("[TEST 4011] demand paging failed: p={}", p);
        }
    }

    // ── ÉPOCA CLXXXVIII: SUBSISTEMA PTY Y TERMINAL ANSI/VT100 ──────────────────

    // 4018-4019. [T-105] Disciplina de linea del PTY. 4018, canonico (ICANON|ECHO):
    // sin NL el esclavo no tiene nada que leer, VERASE borra el ultimo byte, la
    // linea llega entera con su NL y el eco vuelve al maestro. 4019, en crudo (sin
    // ICANON ni ECHO, VMIN=1): cada byte llega solo, sin esperar al NL y sin eco.
    // Al acabar se devuelve el termios que tenia el PTY.
    {
        let (canonical_failures, raw_failures) = pty_line_discipline_probe();
        if canonical_failures == 0 {
            println!("[TEST 4018] PTY canonico: sin NL no hay nada que leer, VERASE borra, la linea llega entera ('abc\\n') y el eco vuelve al maestro");
        } else {
            println!("[TEST 4018] FAIL: fallos_sonda={:#x} (bits: 0 abrir el PTY, 1 TCGETS o TCSETS, 2 legible sin NL, 3 la linea no es 'abc\\n', 4 sin eco en el maestro)", canonical_failures);
        }
        if raw_failures == 0 {
            println!("[TEST 4019] PTY en crudo: cada byte llega al esclavo sin esperar al NL y el maestro no recibe eco");
        } else {
            println!("[TEST 4019] FAIL: fallos_sonda={:#x} (bits: 0 abrir el PTY, 1 TCSETS, 2 el byte no llego solo, 3 hubo eco, 4 dos bytes sin NL no llegaron)", raw_failures);
        }
    }

    // 4020. Window Resize IOCTL (TIOCGWINSZ / TIOCSWINSZ)
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        #[repr(C)] #[derive(Default)] struct Winsize { row: u16, col: u16, xpixel: u16, ypixel: u16 }
        let mut ws = Winsize::default();
        let r = portix_rt::syscall::sys_ioctl(1, 0x5413 /*TIOCGWINSZ*/, &mut ws as *mut Winsize as usize);
        if r == 0 && ws.row >= 10 && ws.col >= 40 {
            println!("[TEST 4020] TIOCGWINSZ real: {} filas x {} columnas verified", ws.row, ws.col);
        } else {
            println!("[TEST 4020] winsize failed: r={} {}x{}", r, ws.row, ws.col);
        }
    }

    // ── ÉPOCA CLXXXIX: SISTEMA DE ARCHIVOS FUSE Y TMPFS DINÁMICO ──────────────
    // 4026. FUSE Kernel Device /dev/fuse Registration
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4026] SIN-SUSTRATO (T-198): FUSE Kernel Device /dev/fuse Registration (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4027. FUSE Protocol Initialization (FUSE_INIT v7.31)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4027] SIN-SUSTRATO (T-198): FUSE Protocol Initialization (FUSE_INIT v7.31) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4028. FUSE Message Packet Header Structure (In/Out)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4028] SIN-SUSTRATO (T-198): FUSE Message Packet Header Structure (In/Out) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4029. FUSE Lookup & Getattr Request Dispatching
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4029] SIN-SUSTRATO (T-198): FUSE Lookup & Getattr Request Dispatching (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4030. FUSE Read & Write Buffer Exchange
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4030] SIN-SUSTRATO (T-198): FUSE Read & Write Buffer Exchange (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4031. FUSE Readdir Directory Listing Stream
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4031] SIN-SUSTRATO (T-198): FUSE Readdir Directory Listing Stream (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4034. Tmpfs Inode Allocation & Immediate Unlink Deallocation
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        let ruta = "/tmp/inodo_efimero.bin";
        let w = portix_rt::fs::write(ruta, &[1u8; 3000]);
        let mut st = portix_rt::fs::Stat::default();
        let s1 = portix_rt::syscall::sys_fstatat(-100, b"/tmp/inodo_efimero.bin\0".as_ptr(), &mut st as *mut _, 0);
        let tam = st.st_size;
        let u = portix_rt::syscall::sys_unlink(b"/tmp/inodo_efimero.bin\0".as_ptr());
        let s2 = portix_rt::syscall::sys_fstatat(-100, b"/tmp/inodo_efimero.bin\0".as_ptr(), &mut st as *mut _, 0);
        if w.is_ok() && s1 == 0 && tam == 3000 && u == 0 && s2 != 0 {
            println!("[TEST 4034] tmpfs: inodo creado (3000 B), unlink inmediato y stat posterior falla verified");
        } else {
            println!("[TEST 4034] tmpfs unlink failed: s1={} tam={} u={} s2={}", s1, tam, u, s2);
        }
    }


    // ── ÉPOCA CXCI: DRIVER VIRTIO-GPU 3D, VIRGL Y DRM/KMS ─────────────────────


    // [T-185] El dispositivo DRM (/dev/dri/card0, drivers/gpu/drm_device.rs)
    // con pruebas que cuentan. Antes: 4052 PENDIENTE, 4053 y 4054 SIN-SUSTRATO
    // (T-125) aunque el ioctl de version y ADDFB2 XR24 existen; solo la sonda
    // grafica semanal ejercitaba el dispositivo. El nucleo saca card0 del LFB
    // VBE (1024x768x24 en QEMU): un CRTC, un conector, dumb buffers XRGB8888
    // y SETCRTC/PAGE_FLIP con copia al LFB.
    // 4052. open de /dev/dri/card0
    match t185_abrir_prueba() {
        Ok(r) => println!("[TEST 4052] /dev/dri/card0 se abre con O_CLOEXEC y O_NONBLOCK, cada open es una apertura propia y card1 da ENOENT ({})", r),
        Err(e) => println!("[TEST 4052] FAIL: {}", e),
    }
    // 4053. DRM_IOCTL_VERSION
    match t185_version() {
        Ok(r) => println!("[TEST 4053] DRM_IOCTL_VERSION en dos pasadas, como libdrm, sin pasarse de la capacidad ({})", r),
        Err(e) => println!("[TEST 4053] FAIL: {}", e),
    }
    // 4054. ADDFB2 XRGB8888
    match t185_addfb2() {
        Ok(r) => println!("[TEST 4054] ADDFB2 acepta XRGB8888 lineal de un plano y rechaza ARGB8888 y dos planos; GETFB devuelve lo registrado ({})", r),
        Err(e) => println!("[TEST 4054] FAIL: {}", e),
    }
    // 4989. GETRESOURCES, conector, encoder y CRTC
    match t185_recursos() {
        Ok(r) => println!("[TEST 4989] MODE_GETRESOURCES da un CRTC, un conector y un encoder; el conector esta conectado con el modo de la pantalla ({})", r),
        Err(e) => println!("[TEST 4989] FAIL: {}", e),
    }
    // 4990. dumb buffer
    match t185_dumb() {
        Ok(r) => println!("[TEST 4990] dumb buffer: CREATE, MAP_DUMB y mmap compartido a cero que conserva lo escrito, DESTROY con EBUSY mientras lo usa un framebuffer ({})", r),
        Err(e) => println!("[TEST 4990] FAIL: {}", e),
    }
    // 4991. SETCRTC
    match t185_setcrtc_prueba() {
        Ok(r) => println!("[TEST 4991] SETCRTC con un dumb buffer de la pantalla: GETCRTC lo da, los malos no lo cambian y RMFB lo apaga ({})", r),
        Err(e) => println!("[TEST 4991] FAIL: {}", e),
    }
    // 4992. cola de eventos por apertura
    match t185_eventos() {
        Ok(r) => println!("[TEST 4992] PAGE_FLIP con evento: el DRM_EVENT_FLIP_COMPLETE llega solo a su apertura, el dup la comparte y la secuencia avanza ({})", r),
        Err(e) => println!("[TEST 4992] FAIL: {}", e),
    }

    // ── [T-190, RFC-0025] Las esperas sin plazo y las señales (4993-4998) ──
    // Antes ninguna señal despertaba a un proceso bloqueado sin plazo en
    // SYS_RECV, waitpid o la lectura de la consola: `kill -9` lo dejaba Blocked
    // para siempre; en un futex sin plazo lo sacaba (y lo volvía a dormir) el
    // vigilante de 4 s. Cada hijo avisa justo antes de bloquearse; el padre le
    // manda la señal 5 ticks despues y le da 1 s. Si no termina, lo suelta por
    // la via de siempre (mensaje, Intro, FUTEX_WAKE) para no dejarlo colgado.
    match t190_lanzar(t190_cuerpo_recv, 9) {
        Ok((c, st, dt)) => match st {
            Some(st) if st & 0x7f == 9 => println!("[TEST 4993] SIGKILL a un proceso bloqueado en SYS_RECV lo termina al momento (WTERMSIG 9 en {} ticks)", dt),
            _ => { let r = t190_soltar_recv(c); println!("[TEST 4993] FAIL: SIGKILL no saco al bloqueado en SYS_RECV en 1 s (estado={:?}; soltado con un mensaje: {:?})", st, r); }
        },
        Err(e) => println!("[TEST 4993] FAIL: montaje: {}", e),
    }
    match t190_lanzar(t190_cuerpo_recv_manejador, 10) {
        Ok((c, st, dt)) => match st {
            Some(st) if st & 0x7f == 0 && (st >> 8) & 0xff == 10 => println!("[TEST 4994] una senal con manejador despierta a SYS_RECV: vuelve sin mensaje (0) con el manejador ya ejecutado ({} ticks)", dt),
            _ => { let r = if st.is_none() { t190_soltar_recv(c) } else { st }; println!("[TEST 4994] FAIL: SIGUSR1 con manejador no saco a SYS_RECV como debe (estado={:?}, al soltarlo {:?}; salida 10 = 0 y manejador, 11 = mensaje, 12 = sin manejador)", st, r); }
        },
        Err(e) => println!("[TEST 4994] FAIL: montaje: {}", e),
    }
    match t190_lanzar(t190_cuerpo_waitpid, 9) {
        Ok((c, st, dt)) => { match st {
            Some(st) if st & 0x7f == 9 => println!("[TEST 4995] SIGKILL a un proceso bloqueado en waitpid lo termina al momento (WTERMSIG 9 en {} ticks)", dt),
            _ => { let mut s2 = 0i32; let _ = portix_rt::syscall::sys_waitpid(c as i32, &mut s2, 0); println!("[TEST 4995] FAIL: SIGKILL no saco al bloqueado en waitpid en 1 s (estado={:?}; murio al morir su hijo: {:#x})", st, s2); }
        } t190_matar_grupo(c); }
        Err(e) => println!("[TEST 4995] FAIL: montaje: {}", e),
    }
    match t190_lanzar(t190_cuerpo_waitpid_manejador, 10) {
        Ok((c, st, dt)) => { match st {
            Some(st) if st & 0x7f == 0 && (st >> 8) & 0xff == 10 => println!("[TEST 4996] una senal con manejador interrumpe waitpid: EINTR con el manejador ya ejecutado ({} ticks)", dt),
            _ => { let mut s2 = 0i32; let _ = portix_rt::syscall::sys_waitpid(c as i32, &mut s2, 0); println!("[TEST 4996] FAIL: SIGUSR1 con manejador no interrumpio waitpid en 1 s (estado={:?}, al final {:#x}; salida 10 = EINTR y manejador, 11 = recogio al hijo)", st, s2); }
        } t190_matar_grupo(c); }
        Err(e) => println!("[TEST 4996] FAIL: montaje: {}", e),
    }
    match t190_lanzar(t190_cuerpo_consola, 9) {
        Ok((c, st, dt)) => match st {
            Some(st) if st & 0x7f == 9 => println!("[TEST 4997] SIGKILL a un proceso que lee la consola sin datos lo termina al momento (WTERMSIG 9 en {} ticks)", dt),
            _ => { let r = t190_soltar_consola(c); println!("[TEST 4997] FAIL: SIGKILL no saco al lector de /dev/tty en 1 s (estado={:?}; soltado con Intro: {:?}; salida 4 = sin /dev/tty, 5 = read con error)", st, r); }
        },
        Err(e) => println!("[TEST 4997] FAIL: montaje: {}", e),
    }
    match t190_futex_prueba() {
        Ok(r) => println!("[TEST 4998] SIGKILL a un futex sin plazo lo termina al momento en FUTEX_WAIT, futex_waitv y FUTEX_LOCK_PI ({})", r),
        Err(e) => println!("[TEST 4998] FAIL: {}", e),
    }
    match t190_huerfanos() {
        Ok(r) => println!("[TEST 4999] los huerfanos los recoge el pid 1: el nieto vivo pasa a ppid 1 y desaparece al salir, y el Zombie huerfano desaparece al morir su padre ({})", r),
        Err(e) => println!("[TEST 4999] FAIL: {}", e),
    }
    // [T-166] TEST 5018: /bin/init corre de verdad como pid 1.
    match t166_init_reaps_orphans() {
        Ok(r) => println!("[TEST 5018] el pid 1 corre y recoge a los huerfanos: {}", r),
        Err(e) => println!("[TEST 5018] FAIL: {}", e),
    }
    match t207_zombis() {
        Ok(r) => println!("[TEST 5000] los Zombie no retienen memoria: {}", r),
        Err(e) => println!("[TEST 5000] FAIL:{}", e),
    }
    match t207_hilo_en_cr3() {
        Ok(r) => println!("[TEST 5001] el espacio de un Zombie con un hilo en otra CPU se libera al soltarlo: {}", r),
        Err(e) => println!("[TEST 5001] FAIL:{}", e),
    }
    match t207_exit_group_rt() {
        Ok(r) => println!("[TEST 5002] sys_exit_group de portix-rt sale con su codigo: {}", r),
        Err(e) => println!("[TEST 5002] FAIL:{}", e),
    }
    match t210_sigkill_conmutando() {
        Ok(r) => println!("[TEST 5003] SIGKILL llega a un proceso que siempre cede la CPU en la syscall: {}", r),
        Err(e) => println!("[TEST 5003] FAIL:{}", e),
    }
    match t211_manejador() {
        Ok(r) => println!("[TEST 5004] un manejador corre aunque el proceso vuelva siempre por un cambio de contexto: {}", r),
        Err(e) => println!("[TEST 5004] FAIL:{}", e),
    }
    match t211_sigterm() {
        Ok(r) => println!("[TEST 5005] SIGTERM por defecto termina a un proceso que siempre cede la CPU en la syscall: {}", r),
        Err(e) => println!("[TEST 5005] FAIL:{}", e),
    }
    match t211_parada() {
        Ok(r) => println!("[TEST 5006] SIGSTOP detiene en el acto a un proceso que siempre cede la CPU y SIGCONT lo reanuda: {}", r),
        Err(e) => println!("[TEST 5006] FAIL:{}", e),
    }

    // ── ÉPOCA CXCII: DEPURADOR DINÁMICO, PTRACE Y BREAKPOINTS HARDWARE ───────
    // 4056-4058. [T-105] Vigilancia por hardware sobre el propio proceso, cada una
    // en un hijo (los registros de depuracion se van con el). wp-demo hace lo mismo
    // pero la suite no lo ejecuta. 4056: cuatro vigilancias van a las ranuras 0 a 3,
    // la quinta da -ENOSPC, GETWATCHPOINTS lee las direcciones de DR0-DR3 y CLEAR
    // las quita. 4057: con DR7 de escritura, cada escritura da un SIGTRAP y la
    // lectura ninguno; de lectura/escritura, la lectura tambien; tras CLEAR, nada.
    // 4058: PTRACE_GETTRAPINFO lee el DR6 de la trampa: que ranura disparo y su direccion.
    {
        let slot_failures = t165_en_hijo(watchpoint_slots_probe);
        if slot_failures == 0 {
            println!("[TEST 4056] DR0-DR3: cuatro vigilancias en las ranuras 0 a 3, la quinta -ENOSPC, GETWATCHPOINTS lee las cuatro direcciones de los registros y CLEARWATCHPOINTS las quita");
        } else {
            println!("[TEST 4056] FAIL: fallos_sonda={:#x} (bits: 0 una ranura no fue la esperada, 1 la quinta no dio -ENOSPC, 2 GETWATCHPOINTS no dio 4, 3 direccion distinta, 4 longitud o acceso distintos, 5 CLEAR, 6 quedaron vigilancias; todo 1 = sin respuesta)", slot_failures);
        }
        let arming_failures = t165_en_hijo(watchpoint_arming_probe);
        if arming_failures == 0 {
            println!("[TEST 4057] DR7: cada escritura vigilada da un SIGTRAP y la lectura ninguno; vigilando lectura/escritura la lectura tambien; tras CLEARWATCHPOINTS ninguna");
        } else {
            println!("[TEST 4057] FAIL: fallos_sonda={:#x} (bits: 0 manejador, 1 SETWATCHPOINT, 2 la lectura disparo, 3 la escritura no dio 1, 4 la segunda no dio 2, 5 disparo otra variable, 6 disparo tras CLEAR, 7 la lectura no disparo con lectura/escritura; todo 1 = sin respuesta)", arming_failures);
        }
        let status_failures = t165_en_hijo(watchpoint_status_probe);
        if status_failures == 0 {
            println!("[TEST 4058] DR6: tras cada SIGTRAP, PTRACE_GETTRAPINFO da la ranura que disparo (1, luego 0 y otra vez 1), su bit en DR6 y la direccion vigilada");
        } else {
            println!("[TEST 4058] FAIL: fallos_sonda={:#x} (bits: 0 manejador, 1 SETWATCHPOINT, 2 sin SIGTRAP, 3 GETTRAPINFO no dio 1, 4 ranura 1 mal, 5 bit de DR6 mal, 6 direccion mal, 7 ranura 0 mal, 8 DR6 sin limpiar entre trampas; todo 1 = sin respuesta)", status_failures);
        }
    }


    // ── Época CXCVI: MicroVM Native x86-64 Hypervisor & VMX (Tests 4096 to 4105) ──

    // 4096. CPUID VMX Extension Detection (CPUID.1:ECX[5])
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4096] SIN-SUSTRATO (T-130): CPUID VMX Extension Detection (CPUID.1:ECX[5]) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4097. CR4.VMXE Bit Enablement & VMXON 4KB Region
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4097] SIN-SUSTRATO (T-130): CR4.VMXE Bit Enablement & VMXON 4KB Region (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4098. VMCS Page Allocation & Revision ID Initialization
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4098] SIN-SUSTRATO (T-130): VMCS Page Allocation & Revision ID Initialization (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4099. VMCS Host-State Fields (HOST_RIP, HOST_RSP, HOST_CR3)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4099] SIN-SUSTRATO (T-130): VMCS Host-State Fields (HOST_RIP, HOST_RSP, HOST_CR3) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4100. VMCS Guest-State Fields (GUEST_RIP, GUEST_RSP, GUEST_CR3)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4100] SIN-SUSTRATO (T-130): VMCS Guest-State Fields (GUEST_RIP, GUEST_RSP, GUEST_CR3) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // ── Época CXCVIII: Reproducible Nix-style Package Store & DAG (Tests 4116 to 4125) ──

    // ── Época CXCIX: Wayland xdg-shell & XWayland Compatibility (Tests 4126 to 4135) ──


    // 4132. XWayland X11 Socket Listening /tmp/.X11-unix/X0 (DISPLAY=:0)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4132] SIN-SUSTRATO (T-006): XWayland X11 Socket Listening /tmp/.X11-unix/X0 (DISPLAY=:0) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4133. X11 Protocol Request Translation to Wayland Surface
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4133] SIN-SUSTRATO (T-006): X11 Protocol Request Translation to Wayland Surface (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4134. Multi-Seat Input Event Dispatch (Pointer, Keyboard Focus)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4134] SIN-SUSTRATO (T-006): Multi-Seat Input Event Dispatch (Pointer, Keyboard Focus) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // ── Época CC: Completely Fair Scheduler (CFS) & RCU (Tests 4136 to 4145) ──

    // 4141. RCU Read-Side Critical Section Lockless Concurrency
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4141] SIN-SUSTRATO (T-075): RCU Read-Side Critical Section Lockless Concurrency (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4143. Synchronous Grace Period Barrier (synchronize_rcu)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4143] SIN-SUSTRATO (T-075): Synchronous Grace Period Barrier (synchronize_rcu) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4144. Deferred Memory Reclamation Callbacks (call_rcu)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4144] SIN-SUSTRATO (T-075): Deferred Memory Reclamation Callbacks (call_rcu) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // ── Época CCI: Red IPv6, WireGuard VPN & eBPF/XDP (Tests 4146 to 4155) ──


    // 4153. eBPF/XDP Hook Registration on Intel e1000 Driver
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4153] SIN-SUSTRATO (T-200): eBPF/XDP Hook Registration on Intel e1000 Driver (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4154. eBPF/XDP Actions (XDP_PASS, XDP_DROP, XDP_REDIRECT)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4154] SIN-SUSTRATO (T-200): eBPF/XDP Actions (XDP_PASS, XDP_DROP, XDP_REDIRECT) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // ── Época CCII: Vulkan 1.3 ICD, Shaders SPIR-V & Efectos Wayland (Tests 4156 to 4165) ──



    // ── Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 4176 to 4185) ──


    // ── ÉPOCA CCIX: E/S Asíncrona io_uring y Descriptores Modernos (#4226-#4235) ──
    // 4226. io_uring Submission & Completion Queue Ring Buffers Memory Mapping
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4226] SIN-SUSTRATO (T-195): io_uring Submission & Completion Queue Ring Buffers Memory Mapping (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 4231. eventfd 64-bit Non-Blocking Counter Synchronization
    {
        // [CICLO 48] eventfd REAL no bloqueante: lectura devuelve el contador y
        // lo pone a cero; vacio -> EAGAIN; las escrituras suman; u64::MAX ->
        // EINVAL; desbordar -> EAGAIN; tamanos < 8 -> EINVAL; poll ve POLLIN
        // solo con contador > 0; una lectura BLOQUEANTE espera al hijo.
        let efd = portix_rt::syscall::sys_eventfd2(5, 0x800) as i32;
        let mut v = [0u8; 8];
        let r1 = portix_rt::syscall::sys_read(efd, v.as_mut_ptr(), 8); let v1 = u64::from_ne_bytes(v);
        let r2 = portix_rt::syscall::sys_read(efd, v.as_mut_ptr(), 8);
        let w3 = portix_rt::syscall::sys_write(efd, 3u64.to_ne_bytes().as_ptr(), 8);
        let w4 = portix_rt::syscall::sys_write(efd, 4u64.to_ne_bytes().as_ptr(), 8);
        let mut pfd = portix_rt::syscall::PollFd { fd: efd, events: 1, revents: 0 };
        let rp1 = portix_rt::syscall::sys_poll(&mut pfd as *mut _, 1, 0); let rev1 = pfd.revents;
        let r3 = portix_rt::syscall::sys_read(efd, v.as_mut_ptr(), 8); let v3 = u64::from_ne_bytes(v);
        pfd.revents = 0; let rp2 = portix_rt::syscall::sys_poll(&mut pfd as *mut _, 1, 0); let rev2 = pfd.revents;
        let wmax = portix_rt::syscall::sys_write(efd, u64::MAX.to_ne_bytes().as_ptr(), 8);
        let wcasi = portix_rt::syscall::sys_write(efd, (u64::MAX - 1).to_ne_bytes().as_ptr(), 8);
        let wover = portix_rt::syscall::sys_write(efd, 1u64.to_ne_bytes().as_ptr(), 8);
        let r4 = portix_rt::syscall::sys_read(efd, v.as_mut_ptr(), 8); let v4 = u64::from_ne_bytes(v);
        let wcorto = portix_rt::syscall::sys_write(efd, v.as_ptr(), 4);
        let rcorto = portix_rt::syscall::sys_read(efd, v.as_mut_ptr(), 4);
        portix_rt::syscall::sys_close(efd);
        let bfd = portix_rt::syscall::sys_eventfd2(0, 0) as i32;
        let pid = fork();
        if pid == 0 { portix_rt::syscall::sys_sched_yield(); let w = portix_rt::syscall::sys_write(bfd, 42u64.to_ne_bytes().as_ptr(), 8); exit(if w == 8 { 0 } else { 5 }); }
        let rb = portix_rt::syscall::sys_read(bfd, v.as_mut_ptr(), 8); let vb = u64::from_ne_bytes(v);
        let mut stt = 0; waitpid(pid as i32, &mut stt, 0);
        portix_rt::syscall::sys_close(bfd);
        if efd >= 0 && r1 == 8 && v1 == 5 && r2 == -11 && w3 == 8 && w4 == 8 && rp1 == 1 && (rev1 & 1) != 0 && r3 == 8 && v3 == 7
            && rp2 == 0 && rev2 == 0 && wmax == -22 && wcasi == 8 && wover == -11 && r4 == 8 && v4 == u64::MAX - 1
            && wcorto == -22 && rcorto == -22 && bfd >= 0 && rb == 8 && vb == 42 && portix_rt::wexitstatus(stt) == 0 {
            println!("[TEST 4231] eventfd real: contador 64 bits (5 leido y reseteado, EAGAIN vacio, 3+4=7, poll POLLIN solo con valor, u64::MAX EINVAL, desborde EAGAIN, tamanos cortos EINVAL) y lectura bloqueante que espera los 42 del hijo verified");
        } else {
            println!("[TEST 4231] eventfd failed: efd={} r1={} v1={} r2={} w3={} w4={} rp1={} rev1={} r3={} v3={} rp2={} rev2={} wmax={} wcasi={} wover={} r4={} v4={:#x} wcorto={} rcorto={} rb={} vb={} hijo={}", efd, r1, v1, r2, w3, w4, rp1, rev1, r3, v3, rp2, rev2, wmax, wcasi, wover, r4, v4, wcorto, rcorto, rb, vb, portix_rt::wexitstatus(stt));
        }
    }

    // 4232. eventfd Atomic Read and Reset Counter Operations
    {
        // [CICLO 48] eventfd REAL: modo normal lee-y-resetea (3 -> 3, luego
        // EAGAIN); EFD_SEMAPHORE decrementa de uno en uno (3 -> 1,1,1, EAGAIN);
        // el descriptor duplicado comparte el contador; bandera invalida -> EINVAL.
        let a = portix_rt::syscall::sys_eventfd2(3, 0x800);
        let mut v = [0u8; 8];
        let ra = portix_rt::syscall::sys_read(a, v.as_mut_ptr(), 8); let va = u64::from_ne_bytes(v);
        let ra2 = portix_rt::syscall::sys_read(a, v.as_mut_ptr(), 8);
        let s = portix_rt::syscall::sys_eventfd2(3, 0x800 | 1);
        let mut vals = [0u64; 3]; let mut rs = [0i64; 3];
        for i in 0..3 { rs[i] = portix_rt::syscall::sys_read(s, v.as_mut_ptr(), 8); vals[i] = u64::from_ne_bytes(v); }
        let rs4 = portix_rt::syscall::sys_read(s, v.as_mut_ptr(), 8);
        let d = portix_rt::syscall::sys_dup(s) as i32;
        let wd = portix_rt::syscall::sys_write(d, 2u64.to_ne_bytes().as_ptr(), 8);
        let rd1 = portix_rt::syscall::sys_read(s, v.as_mut_ptr(), 8); let vd1 = u64::from_ne_bytes(v);
        let rd2 = portix_rt::syscall::sys_read(d, v.as_mut_ptr(), 8); let vd2 = u64::from_ne_bytes(v);
        let rd3 = portix_rt::syscall::sys_read(s, v.as_mut_ptr(), 8);
        let inval = portix_rt::syscall::sys_eventfd2(0, 0x10);
        portix_rt::syscall::sys_close(a); portix_rt::syscall::sys_close(s); portix_rt::syscall::sys_close(d);
        if a >= 0 && ra == 8 && va == 3 && ra2 == -11 && s >= 0 && rs == [8, 8, 8] && vals == [1, 1, 1] && rs4 == -11
            && d >= 0 && wd == 8 && rd1 == 8 && vd1 == 1 && rd2 == 8 && vd2 == 1 && rd3 == -11 && inval == -22 {
            println!("[TEST 4232] eventfd real: lectura atomica con reseteo (3->3, EAGAIN), EFD_SEMAPHORE decrementa 1,1,1 y EAGAIN, dup comparte el contador, bandera invalida EINVAL verified");
        } else {
            println!("[TEST 4232] eventfd sem failed: a={} ra={} va={} ra2={} s={} rs={:?} vals={:?} rs4={} d={} wd={} rd1={} vd1={} rd2={} vd2={} rd3={} inval={}", a, ra, va, ra2, s, rs, vals, rs4, d, wd, rd1, vd1, rd2, vd2, rd3, inval);
        }
    }

    // 4233. io_uring Async Epoll Notification Bridge (IORING_OP_POLL_ADD)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4233] SIN-SUSTRATO (T-195): io_uring Async Epoll Notification Bridge (IORING_OP_POLL_ADD) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // ── ÉPOCA CCXIII: Espacios de Nombres del Kernel (Mount, Net veth, UTS, PID) y Syscalls unshare/setns/pivot_root (#4266-#4275) ──
    // 4266. CLONE_NEWNS Mount Namespace Isolation Bitmask Verification
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4266] SIN-SUSTRATO (T-201): CLONE_NEWNS Mount Namespace Isolation Bitmask Verification (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4267. CLONE_NEWUTS Hostname and Domainname Separation
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4267] SIN-SUSTRATO (T-201): CLONE_NEWUTS Hostname and Domainname Separation (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4268. CLONE_NEWPID Process ID Virtualization (Child PID 1)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4268] SIN-SUSTRATO (T-201): CLONE_NEWPID Process ID Virtualization (Child PID 1) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4270. sys_unshare Detaching Active Process Calling Namespace
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4270] SIN-SUSTRATO (T-201): sys_unshare Detaching Active Process Calling Namespace (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4271. sys_unshare Invalid Flags Rejection with -EINVAL
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4271] SIN-SUSTRATO (T-201): sys_unshare Invalid Flags Rejection with -EINVAL (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4272. sys_setns Attachment to Open Namespace File Descriptor
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4272] SIN-SUSTRATO (T-201): sys_setns Attachment to Open Namespace File Descriptor (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // ── ÉPOCA CCXIV: Motor de Contenedores Ultraligero portix-box (pbox) y Control de Recursos cgroups v2 (#4276-#4285) ──
    // 4278. cgroups v2 cpu.max Quota and Period Enforcement
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4278] SIN-SUSTRATO (T-201): cgroups v2 cpu.max Quota and Period Enforcement (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4279. cgroups v2 memory.max High Watermark Limit Accounting
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4279] SIN-SUSTRATO (T-201): cgroups v2 memory.max High Watermark Limit Accounting (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4280. cgroups v2 pids.max Fork Bomb Prevention Guard
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4280] SIN-SUSTRATO (T-201): cgroups v2 pids.max Fork Bomb Prevention Guard (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4283. cgroups v2 Memory Reclamation on Container Teardown
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4283] SIN-SUSTRATO (T-201): cgroups v2 Memory Reclamation on Container Teardown (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // ── ÉPOCA CCXV: Sandboxing Seccomp-BPF & Landlock LSM de Confinamiento de Rutas (#4286-#4295) ──
    // 4286. SECCOMP_RET_ALLOW Default Whitelist Passthrough
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4286] SIN-SUSTRATO (T-079): SECCOMP_RET_ALLOW Default Whitelist Passthrough (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4287. SECCOMP_RET_KILL Immediate Malicious Process Termination
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4287] SIN-SUSTRATO (T-079): SECCOMP_RET_KILL Immediate Malicious Process Termination (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4288. SECCOMP_RET_ERRNO Graceful EPERM Error Simulation
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4288] SIN-SUSTRATO (T-079): SECCOMP_RET_ERRNO Graceful EPERM Error Simulation (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4289. Seccomp-BPF Instruction Filter Compilation and Matching
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4289] SIN-SUSTRATO (T-079): Seccomp-BPF Instruction Filter Compilation and Matching (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // ── ÉPOCA CCXXII: Virtualizacion VMX (Intel VT-x) y SVM (AMD-V) con Estructuras VMCS/VMCB (#4356-#4365) ──
    // 4356. CPUID Hardware Virtualization Feature Flag Detection (VMX / SVM)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4356] SIN-SUSTRATO (T-130): CPUID Hardware Virtualization Feature Flag Detection (VMX / SVM) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4357. MSR IA32_FEATURE_CONTROL Lock and VMXON Enablement
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4357] SIN-SUSTRATO (T-130): MSR IA32_FEATURE_CONTROL Lock and VMXON Enablement (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4358. VMXON Region 4KB Page Alignment and Physical Pointer Setup
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4358] SIN-SUSTRATO (T-130): VMXON Region 4KB Page Alignment and Physical Pointer Setup (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4359. VMCS Structure Initialization and Revision ID Matching
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4359] SIN-SUSTRATO (T-130): VMCS Structure Initialization and Revision ID Matching (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4360. VMCS Guest State Setup (CS, SS, DS, ES, CR0, CR3, CR4, RIP, RSP)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4360] SIN-SUSTRATO (T-130): VMCS Guest State Setup (CS, SS, DS, ES, CR0, CR3, CR4, RIP, RSP) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4361. VMCS Host State Setup (Host Segment Selectors, CR3, RIP, RSP)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4361] SIN-SUSTRATO (T-130): VMCS Host State Setup (Host Segment Selectors, CR3, RIP, RSP) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4362. VMPTRLD Pointer Activation and VMCS Cache Loading
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4362] SIN-SUSTRATO (T-130): VMPTRLD Pointer Activation and VMCS Cache Loading (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // ── ÉPOCA CCXXIII: Dispositivo /dev/kvm, Ioctls de vCPU y Paginacion EPT/NPT Anidada (#4366-#4375) ──
    // 4366. /dev/kvm Character Device Node Registration and Major/Minor
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4366] SIN-SUSTRATO (T-130): /dev/kvm Character Device Node Registration and Major/Minor (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4367. KVM_GET_API_VERSION Conformance Handshake (Version 12)
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4367] SIN-SUSTRATO (T-130): KVM_GET_API_VERSION Conformance Handshake (Version 12) (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4368. KVM_CREATE_VM Virtual Machine Instance Creation Ioctl
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4368] SIN-SUSTRATO (T-130): KVM_CREATE_VM Virtual Machine Instance Creation Ioctl (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4369. KVM_SET_USER_MEMORY_REGION Guest Physical Memory Mapping
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4369] SIN-SUSTRATO (T-130): KVM_SET_USER_MEMORY_REGION Guest Physical Memory Mapping (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
    // 4371. KVM_CREATE_VCPU Virtual Core Allocation and ID Binding
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 4371] SIN-SUSTRATO (T-130): KVM_CREATE_VCPU Virtual Core Allocation and ID Binding (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
}
