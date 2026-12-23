//! TEST 1 a 15 (las llamadas básicas), el registro del núcleo, /proc sin nodos inventados, las llamadas nativas de hardware y la hora (TEST 4927 y 4939 a 4944).
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() -> (u64, [u8; 128]) {

    // 1. Test getpid & time
    let my_pid = getpid();
    // [T-104] Las pruebas 1-15 eran codigo suelto que imprimia su ficha tambien
    // al fallar ("getcwd() failed" contaba como PASS). Cada una comprueba ahora
    // su resultado y solo imprime la frase de exito si se cumple.
    {
        let another = getpid();
        if my_pid > 0 && another == my_pid {
            println!("[TEST 1] getpid() devuelve un pid positivo y estable: {}", my_pid);
        } else {
            println!("[TEST 1] FALLO getpid: {} y {}", my_pid, another);
        }
    }

    {
        let mut t: i64 = 0;
        let now = portix_rt::syscall::sys_time(&mut t as *mut i64);
        if now > 1_700_000_000 && t == now {
            println!("[TEST 2] time() devuelve la hora real y la copia en el puntero: {} s", now);
        } else {
            println!("[TEST 2] FALLO time: ret={} puntero={}", now, t);
        }
    }

    let mut cwd_buf = [0u8; 128];
    {
        let cwd = getcwd(&mut cwd_buf).ok().and_then(|len| core::str::from_utf8(&cwd_buf[..len]).ok().map(String::from));
        match cwd {
            Some(ref s) if s.starts_with('/') => println!("[TEST 3] getcwd() devuelve una ruta absoluta: '{}'", s),
            _ => println!("[TEST 3] FALLO getcwd: {:?}", cwd),
        }
    }

    {
        let r = chdir("/bin");
        let cwd = getcwd(&mut cwd_buf).ok().and_then(|len| core::str::from_utf8(&cwd_buf[..len]).ok().map(String::from));
        if r == 0 && cwd.as_deref() == Some("/bin") {
            println!("[TEST 4] chdir(/bin) deja el directorio actual en /bin");
        } else {
            println!("[TEST 4] FALLO chdir: ret={} cwd={:?}", r, cwd);
        }
    }

    {
        let msg = b"Hello through POSIX pipe!\n";
        match pipe() {
            Ok((rfd, wfd)) => {
                let w = portix_rt::syscall::sys_write(wfd, msg.as_ptr(), msg.len());
                let mut inbuf = [0u8; 64];
                let n = portix_rt::syscall::sys_read(rfd, inbuf.as_mut_ptr(), inbuf.len());
                portix_rt::syscall::sys_close(rfd);
                portix_rt::syscall::sys_close(wfd);
                if w == msg.len() as i64 && n == msg.len() as i64 && &inbuf[..msg.len()] == &msg[..] {
                    println!("[TEST 5] pipe(): los 26 bytes escritos se leen identicos");
                } else {
                    println!("[TEST 5] FALLO pipe: escritos={} leidos={}", w, n);
                }
            }
            Err(e) => println!("[TEST 5] FALLO pipe(): {:?}", e),
        }
    }

    let mut tam_hello: i64 = -1;
    match stat("/bin/hello") {
        Ok(st) if (st.st_mode & 0o170000) == 0o100000 && st.st_size > 0 => {
            tam_hello = st.st_size as i64;
            println!("[TEST 6] stat(/bin/hello): fichero regular de {} bytes", st.st_size);
        }
        Ok(st) => println!("[TEST 6] FALLO stat(/bin/hello): size={} mode=0{:o}", st.st_size, st.st_mode),
        Err(e) => println!("[TEST 6] FALLO stat(/bin/hello): {:?}", e),
    }

    match File::open("/bin/hello", O_RDONLY) {
        Ok(file) => {
            match file.fstat() {
                Ok(st) if st.st_size as i64 == tam_hello && (st.st_mode & 0o170000) == 0o100000 => {
                    println!("[TEST 7] fstat() coincide con stat(): mismo tamano y fichero regular");
                }
                Ok(st) => println!("[TEST 7] FALLO fstat: size={} (stat dio {}) mode=0{:o}", st.st_size, tam_hello, st.st_mode),
                Err(e) => println!("[TEST 7] FALLO fstat: {:?}", e),
            }
            let pos = file.lseek(4, 0); // SEEK_SET = 0
            if pos == 4 {
                println!("[TEST 8] lseek(SEEK_SET, 4) = 4");
            } else {
                println!("[TEST 8] FALLO lseek(SEEK_SET, 4): {}", pos);
            }
        }
        Err(e) => println!("[TEST 7] FALLO open(/bin/hello): {:?} (la TEST 8 tampoco corre)", e),
    }

    {
        let cpid = fork();
        if cpid == 0 {
            exit(42);
        }
        let mut status: i32 = 0;
        let reaped = if cpid > 0 { waitpid(cpid as i32, &mut status, 0) } else { -1 };
        if cpid > 0 && reaped as i64 == cpid as i64 && portix_rt::wexitstatus(status) == 42 {
            println!("[TEST 9] fork() + waitpid(): el hijo sale con 42 y el padre lo recoge");
        } else {
            println!("[TEST 9] FALLO fork/waitpid: cpid={} reaped={} status={}", cpid, reaped, status);
        }
    }

    match portix_rt::get_mouse() {
        Some(m) => println!("[TEST 10] get_mouse() devuelve el estado del raton: x={} y={} botones={}", m.x, m.y, m.buttons),
        None => println!("[TEST 10] FALLO get_mouse(): sin estado"),
    }

    {
        let uid = portix_rt::getuid();
        let gid = portix_rt::getgid();
        if uid == 0 && gid == 0 {
            println!("[TEST 11] getuid() = 0 y getgid() = 0: la suite empieza como root");
        } else {
            println!("[TEST 11] FALLO credenciales iniciales: uid={} gid={}", uid, gid);
        }
    }

    {
        let direct = portix_rt::fs::read("/etc/hostname").unwrap_or_default();
        match File::open("/etc/hostname", O_RDONLY) {
            Ok(file) => {
                let dup_fd = dup2(file.fd, 10);
                let mut host_buf = [0u8; 64];
                let n = if dup_fd == 10 { portix_rt::syscall::sys_read(10, host_buf.as_mut_ptr(), host_buf.len()) } else { -1 };
                if dup_fd == 10 { portix_rt::syscall::sys_close(10); }
                let long = direct.len().min(host_buf.len());
                if dup_fd == 10 && n > 0 && n as usize == long && &host_buf[..long] == &direct[..long] {
                    println!("[TEST 12] dup2(fd, 10): el fd 10 lee el mismo /etc/hostname que el original");
                } else {
                    println!("[TEST 12] FALLO dup2: ret={} leidos={} esperados={}", dup_fd, n, direct.len());
                }
            }
            Err(e) => println!("[TEST 12] FALLO open(/etc/hostname): {:?}", e),
        }
    }

    {
        let cpid_hang = fork();
        if cpid_hang == 0 {
            sleep(2);
            exit(77);
        }
        let mut status: i32 = 0;
        let non_block_res = if cpid_hang > 0 { waitpid(cpid_hang as i32, &mut status, WNOHANG) } else { -1 };
        let final_reap = if cpid_hang > 0 { waitpid(cpid_hang as i32, &mut status, 0) } else { -1 };
        if non_block_res == 0 && final_reap as i64 == cpid_hang as i64 && portix_rt::wexitstatus(status) == 77 {
            println!("[TEST 13] waitpid(WNOHANG) devuelve 0 con el hijo vivo; despues lo recoge con 77");
        } else {
            println!("[TEST 13] FALLO WNOHANG: inmediato={} final={} status={}", non_block_res, final_reap, status);
        }
    }

    let invalid_read = portix_rt::syscall::sys_read(0, core::ptr::null_mut(), 10);
    let invalid_write = portix_rt::syscall::sys_write(1, core::ptr::null(), 10);
    let invalid_stat = portix_rt::syscall::sys_stat(0xDEAD_BEEF_0000 as *const u8, core::ptr::null_mut());
    if invalid_read < 0 && invalid_write < 0 && invalid_stat < 0 {
        println!("[TEST 14] Pointer boundary security: invalid pointers rejected safely");
    } else {
        println!("[TEST 14] Pointer boundary check failed");
    }

    // 11. Test File Append and Truncate Semantics in /tmp (ramfs)
    {
        if let Ok(f) = File::open("/tmp/test_append.txt", O_CREAT | O_WRONLY | O_TRUNC) {
            let _ = f.write(b"CONTENIDO_VIEJO_MAS_LARGO_QUE_EL_NUEVO_0123456789");
        }
        if let Ok(f) = File::open("/tmp/test_append.txt", O_WRONLY | O_TRUNC) {
            let _ = f.write(b"INIT_DATA;");
        }
        if let Ok(f) = File::open("/tmp/test_append.txt", O_WRONLY | O_APPEND) {
            let _ = f.write(b"APPENDED_DATA;");
        }
        let got = portix_rt::fs::read("/tmp/test_append.txt").unwrap_or_default();
        if &got[..] == b"INIT_DATA;APPENDED_DATA;" {
            println!("[TEST 15] O_TRUNC y O_APPEND: el fichero contiene exactamente INIT_DATA;APPENDED_DATA;");
        } else {
            println!("[TEST 15] FALLO O_TRUNC/O_APPEND: {:?}", core::str::from_utf8(&got));
        }
    }

    // [2.2.0] TEST 4927: syslog(2)/klogctl real sobre el registro del nucleo.
    // Va aqui, antes de la TEST 25, porque READ, READ_CLEAR, CLEAR y el nivel de
    // consola exigen privilegio (CAP_SYSLOG = euid 0) y despues test_posix deja de
    // ser root. La salida de los procesos tambien pasa por el registro (la serie),
    // asi que la prueba escribe marcas propias con write(1) y las busca.
    {
        use portix_rt::syscall as sc;
        fn has_bytes(h: &[u8], a: &[u8]) -> bool { h.windows(a.len()).any(|w| w == a) }
        fn mark(t: &[u8]) { let _ = portix_rt::syscall::sys_write(1, t.as_ptr(), t.len()); }
        fn well_formed(t: &[u8]) -> bool {
            !t.is_empty() && t[t.len() - 1] == b'\n'
                && t.split(|&c| c == b'\n').filter(|l| !l.is_empty())
                    .all(|l| l.len() >= 3 && l[0] == b'<' && l[1].is_ascii_digit() && l[2] == b'>')
        }
        const TAM: usize = 163840; // mas que la capacidad (128 KiB) con los prefijos <N>
        let euid = portix_rt::geteuid();
        let mut buf = alloc::vec![0u8; TAM];
        let bp = buf.as_mut_ptr() as usize;
        // Contrato basico: tamano, OPEN/CLOSE y los errores de Linux con privilegio.
        let basic = [
            sc::sys_syslog(10, 0, 0) as i64,      // 131072
            sc::sys_syslog(1, 0, 0) as i64,       // 0
            sc::sys_syslog(0, 0, 0) as i64,       // 0
            sc::sys_syslog(3, 0, 64) as i64,      // -22 buf NULL
            sc::sys_syslog(3, bp, -1) as i64,     // -22 len < 0
            sc::sys_syslog(3, bp, 0) as i64,      // 0   len 0
            sc::sys_syslog(99, 0, 0) as i64,      // -22 accion invalida (con privilegio)
            sc::sys_syslog(3, 8, 64) as i64,      // -14 bufer no escribible
            sc::sys_syslog(8, 0, 0) as i64,       // -22 nivel fuera de 1..=8
            sc::sys_syslog(8, 0, 9) as i64,       // -22
            sc::sys_syslog(8, 0, 7) as i64,       // 0
            sc::sys_syslog(6, 0, 0) as i64,       // 0 CONSOLE_OFF
            sc::sys_syslog(7, 0, 0) as i64,       // 0 CONSOLE_ON
        ];
        let basic_ok = basic == [131072, 0, 0, -22, -22, 0, -22, -14, -22, -22, 0, 0, 0];

        // READ_ALL: la marca aparece y todo son registros <N>texto completos.
        mark(b"[SYSLOG-4927] marca uno\n");
        let n1 = sc::sys_syslog(3, bp, TAM as i32);
        let t1 = if n1 > 0 { &buf[..n1 as usize] } else { &buf[..0] };
        let first_read_ok = n1 > 0 && (n1 as usize) <= TAM && has_bytes(t1, b"[SYSLOG-4927] marca uno\n") && well_formed(t1);
        // Con un bufer justo: sólo el registro mas nuevo, entero (27 bytes); con uno
        // menos, nada (un registro que no cabe no se corta, como en Linux).
        mark(b"[SYSLOG-4927] marca dos\n");
        let n2 = sc::sys_syslog(3, bp, 27);
        let tail_exact = n2 == 27 && &buf[..27] == b"<6>[SYSLOG-4927] marca dos\n";
        let n2b = sc::sys_syslog(3, bp, 26);
        let tail_ok = tail_exact && n2b == 0;

        // CLEAR: READ_ALL deja de ver lo anterior.
        let r_clear = sc::sys_syslog(5, 0, 0);
        mark(b"[SYSLOG-4927] marca tres\n");
        let n3 = sc::sys_syslog(3, bp, TAM as i32);
        let t3 = if n3 > 0 { &buf[..n3 as usize] } else { &buf[..0] };
        let clear_ok = r_clear == 0 && n3 > 0 && has_bytes(t3, b"[SYSLOG-4927] marca tres\n")
            && !has_bytes(t3, b"marca uno") && !has_bytes(t3, b"marca dos");

        // READ_CLEAR: entrega y borra.
        mark(b"[SYSLOG-4927] marca cuatro\n");
        let n4 = sc::sys_syslog(4, bp, TAM as i32);
        let t4_ok = n4 > 0 && has_bytes(&buf[..n4 as usize], b"marca tres") && has_bytes(&buf[..n4 as usize], b"marca cuatro");
        let n5 = sc::sys_syslog(3, bp, TAM as i32);
        let rc_ok = t4_ok && n5 >= 0 && !has_bytes(&buf[..n5.max(0) as usize], b"marca cuatro");

        // READ destructivo: se vacia lo no leido (el arranque) y una marca nueva
        // se lee a trozos: 5 bytes y el resto, sin perder ni repetir nada.
        let mut laps = 0;
        while sc::sys_syslog(9, 0, 0) > 0 && laps < 64 {
            if sc::sys_syslog(2, bp, 16384) <= 0 { break; }
            laps += 1;
        }
        mark(b"[SYSLOG-4927] marca cinco\n");
        let u1 = sc::sys_syslog(9, 0, 0);
        let ra = sc::sys_syslog(2, bp, 5);
        let mut joined: Vec<u8> = Vec::new();
        if ra > 0 { joined.extend_from_slice(&buf[..ra as usize]); }
        let rb = sc::sys_syslog(2, bp, 16384);
        if rb > 0 { joined.extend_from_slice(&buf[..rb as usize]); }
        let n6 = sc::sys_syslog(3, bp, TAM as i32);
        let still_in_all = n6 > 0 && has_bytes(&buf[..n6 as usize], b"marca cinco");
        let read_ok = u1 >= 29 && ra == 5 && rb > 0 && well_formed(&joined) && has_bytes(&joined, b"[SYSLOG-4927] marca cinco\n")
            && still_in_all;

        // Sin privilegio (hijo con uid 1001): solo READ_ALL y SIZE_BUFFER.
        let pid = fork();
        if pid == 0 {
            let _ = sc::sys_setresuid(1001, 1001, 1001);
            let mut b2 = [0u8; 512];
            let p2 = b2.as_mut_ptr() as usize;
            let mut failures = 0i32;
            if sc::sys_syslog(1, 0, 0) != -1 { failures |= 1; }
            if sc::sys_syslog(2, p2, 512) != -1 { failures |= 2; }
            if sc::sys_syslog(5, 0, 0) != -1 { failures |= 4; }
            if sc::sys_syslog(8, 0, 7) != -1 { failures |= 8; }
            if sc::sys_syslog(99, 0, 0) != -1 { failures |= 16; }
            if sc::sys_syslog(3, p2, 512) <= 0 { failures |= 32; }
            if sc::sys_syslog(10, 0, 0) != 131072 { failures |= 64; }
            exit(failures);
        }
        let mut st: i32 = 0;
        let rw = if pid > 0 { waitpid(pid as i32, &mut st, 0) } else { -1 };
        let child = if rw == pid && pid > 0 { portix_rt::wexitstatus(st) } else { -1000 };

        if euid == 0 && basic_ok && first_read_ok && tail_ok && clear_ok && rc_ok && read_ok && child == 0 {
            println!("[TEST 4927] syslog real sobre el registro del nucleo: SIZE_BUFFER 131072, READ_ALL con los registros mas nuevos que caben, CLEAR, READ_CLEAR, READ destructivo a trozos, nivel de consola 1..8, EINVAL/EFAULT y -EPERM sin privilegio");
        } else {
            println!("[TEST 4927] syslog fallido: euid={} basico={:?} leer={} (n={}) cola={} (n={} n26={}) clear={} (r={} n={}) rc={} (n4={} n5={}) read={} (u1={} ra={} rb={} todo={}) hijo={}",
                euid, basic, first_read_ok, n1, tail_ok, n2, n2b, clear_ok, r_clear, n3, rc_ok, n4, n5, read_ok, u1, ra, rb, still_in_all, child);
        }
    }

    // [2.2.0] TEST 4939: /proc/sys/portix/process_traces. Las trazas del ciclo de vida de los
    // procesos ([FORK], PROC: exit, [R3] SYS_EXIT, SCHED[, [SYMS], [T-005]) salen por la serie por
    // defecto (1). Con 0 no se pierden: quedan en el registro del nucleo (syslog/dmesg) y solo
    // dejan de salir por la consola (UART o virtio-console). Como sysctl en
    // Linux, solo root puede escribirlo (EACCES) y un valor que no es 0/1 da EINVAL. El runner
    // comprueba ademas que entre [T4939-START] y el PASS la serie no lleva el [FORK] del hijo.
    // Va antes de la TEST 25: necesita root (escritura y syslog READ_ALL).
    {
        use portix_rt::syscall as sc;
        fn contains(h: &[u8], a: &[u8]) -> bool { h.windows(a.len()).any(|w| w == a) }
        fn read_node() -> (i64, [u8; 8]) {
            let mut b = [0u8; 8];
            let fd = sc::sys_open(b"/proc/sys/portix/process_traces\0".as_ptr(), 0);
            if fd < 0 { return (fd, b); }
            let n = sc::sys_read(fd as i32, b.as_mut_ptr(), b.len());
            let _ = sc::sys_close(fd as i32);
            (n, b)
        }
        fn write_node(v: &[u8]) -> i64 {
            let fd = sc::sys_open(b"/proc/sys/portix/process_traces\0".as_ptr(), 1); // O_WRONLY
            if fd < 0 { return fd; }
            let r = sc::sys_write(fd as i32, v.as_ptr(), v.len());
            let _ = sc::sys_close(fd as i32);
            r
        }
        fn fmt_u64(v: u64) -> alloc::string::String { alloc::format!("{}", v) }
        let euid = portix_rt::geteuid();
        let (n0, b0) = read_node();
        let default_ok = n0 == 2 && &b0[..2] == b"1\n";
        let marker = b"[T4939-START]\n";
        let _ = sc::sys_write(1, marker.as_ptr(), marker.len());
        let w0 = write_node(b"0\n");
        let (n1, b1) = read_node();
        let disabled_ok = w0 == 2 && n1 == 2 && &b1[..2] == b"0\n";
        let self_pid = sc::sys_getpid();
        let h = sc::sys_fork();
        if h == 0 { sc::sys_exit(0); }
        let mut st = 0i32;
        let w = if h > 0 { sc::sys_waitpid(h as i32, &mut st, 0) } else { -1 };
        // Se restaura enseguida: el resto de la suite lee estas trazas por la serie.
        let w1 = write_node(b"1");
        let (n2, b2) = read_node();
        let restored_ok = w1 == 1 && n2 == 2 && &b2[..2] == b"1\n";
        // El registro del nucleo si tiene las dos lineas del hijo.
        const SYSLOG_BUF_LEN: usize = 163840;
        let mut buf = alloc::vec![0u8; SYSLOG_BUF_LEN];
        let n = sc::sys_syslog(3, buf.as_mut_ptr() as usize, SYSLOG_BUF_LEN as i32);
        let t = if n > 0 { &buf[..n as usize] } else { &buf[..0] };
        let fork_line = alloc::format!("[FORK] parent PID={} created child PID={}\n", fmt_u64(self_pid), fmt_u64(h as u64));
        let exit_line = alloc::format!("PROC: exit PID={} name=", fmt_u64(h as u64));
        let in_dmesg = h > 0 && w == h && contains(t, fork_line.as_bytes()) && contains(t, exit_line.as_bytes());
        // Valores invalidos y escritura sin privilegio.
        let err_inval = write_node(b"2");
        let err_text = write_node(b"quiza");
        let h2 = sc::sys_fork();
        if h2 == 0 {
            let _ = portix_rt::setuid(1001);
            let r = sc::sys_open(b"/proc/sys/portix/process_traces\0".as_ptr(), 1);
            let l = sc::sys_open(b"/proc/sys/portix/process_traces\0".as_ptr(), 0);
            if l >= 0 { let _ = sc::sys_close(l as i32); }
            sc::sys_exit(if r == -13 && l >= 0 { 0 } else { 1 });
        }
        let mut st2 = -1i32;
        if h2 > 0 { let _ = sc::sys_waitpid(h2 as i32, &mut st2, 0); }
        let (n3, b3) = read_node();
        let unchanged = n3 == 2 && &b3[..2] == b"1\n";
        let errors_ok = err_inval == -22 && err_text == -22 && h2 > 0 && st2 == 0 && unchanged;
        if euid == 0 && default_ok && disabled_ok && restored_ok && in_dmesg && errors_ok {
            println!("[TEST 4939] process_traces: por defecto 1; con 0 el fork y el exit del hijo quedan en dmesg sin salir por la serie, 1 las devuelve, EINVAL y EACCES sin root (hijo={})", h);
        } else {
            println!("[TEST 4939] process_traces fallido: euid={} defecto={} (n={} {:?}) apagado={} (w={} n={}) restaurado={} (w={} n={}) dmesg={} (h={} w={} n={}) inval={} texto={} hijo2={} st2={} unchanged={}",
                euid, default_ok, n0, &b0[..2], disabled_ok, w0, n1, restored_ok, w1, n2, in_dmesg, h, w, n, err_inval, err_text, h2, st2, unchanged);
        }
    }

    // [2.2.0] TEST 4940: /proc/virtio_console. En QEMU/KVM con `-device virtconsole` la consola
    // del nucleo sale por virtio-console: una notificacion al dispositivo por linea (o por
    // trozo de 512 bytes), no una salida de la VM por cada byte del UART. El nodo lo escribe el
    // propio driver. Se exige: dispositivo presente y activo, sin atascos; una escritura de 400
    // bytes en 4 lineas por stdout sube tx_bytes en 400 o mas con pocas notificaciones (al
    // menos 16 bytes de media); y la entrada por la cola de recepcion (la orden que lanzo esta
    // suite se tecleo por ahi: rx_bytes > 0). Sin dispositivo (PORTIX_CONSOLE=uart) falla: ese
    // modo no certifica. [2.2.0] Las lineas seguidas se agrupan hasta el siguiente tick
    // (/proc/sys/portix/console_batch_us): se espera hasta 200 ms a que salgan.
    {
        use portix_rt::syscall as sc;
        fn read_report(buf: &mut [u8]) -> usize {
            let fd = sc::sys_open(b"/proc/virtio_console\0".as_ptr(), 0);
            if fd < 0 { return 0; }
            let mut total = 0usize;
            while total < buf.len() {
                let n = sc::sys_read(fd as i32, buf[total..].as_mut_ptr(), buf.len() - total);
                if n <= 0 { break; }
                total += n as usize;
            }
            let _ = sc::sys_close(fd as i32);
            total
        }
        // Valor de la linea `key valor`; None si falta o no es un numero.
        fn field(report: &[u8], key: &str) -> Option<u64> {
            let text = core::str::from_utf8(report).ok()?;
            for line in text.lines() {
                let mut parts = line.split(' ');
                if parts.next() == Some(key) {
                    return parts.next()?.trim().parse::<u64>().ok();
                }
            }
            None
        }
        const KEYS: [&str; 9] = ["active", "present", "tx_queue_size", "rx_queue_size", "tx_notifications",
                                 "tx_bytes", "rx_bytes", "uart_fallback_bytes", "stalled"];
        let mut before_buf = [0u8; 1024];
        let n_before = read_report(&mut before_buf);
        let before = &before_buf[..n_before];
        let complete = n_before > 0 && KEYS.iter().all(|k| field(before, k).is_some());
        let get = |r: &[u8], k: &str| field(r, k).unwrap_or(u64::MAX);
        let device_ok = complete && get(before, "present") == 1 && get(before, "active") == 1
            && get(before, "stalled") == 0 && get(before, "tx_queue_size") > 0 && get(before, "rx_queue_size") > 0;
        // 4 lineas de 100 bytes (99 + LF) en una sola escritura.
        let mut payload = [b'v'; 400];
        for i in 0..4 { payload[i * 100 + 99] = b'\n'; }
        payload[..10].copy_from_slice(b"[T4940-TX]");
        let written = sc::sys_write(1, payload.as_ptr(), payload.len());
        let mut after_buf = [0u8; 1024];
        let mut n_after = 0usize;
        for _ in 0..40 {
            n_after = read_report(&mut after_buf);
            let a = &after_buf[..n_after];
            if complete && field(a, "tx_bytes").unwrap_or(0).wrapping_sub(get(before, "tx_bytes")) >= 400
                && field(a, "tx_notifications").unwrap_or(0) > get(before, "tx_notifications") { break; }
            let ts = sc::Timespec { tv_sec: 0, tv_nsec: 5_000_000 };
            let _ = sc::sys_nanosleep(&ts, core::ptr::null_mut());
        }
        let after = &after_buf[..n_after];
        let complete_after = n_after > 0 && KEYS.iter().all(|k| field(after, k).is_some());
        let delta_bytes = if complete && complete_after { get(after, "tx_bytes").wrapping_sub(get(before, "tx_bytes")) } else { 0 };
        let delta_notifications = if complete && complete_after {
            get(after, "tx_notifications").wrapping_sub(get(before, "tx_notifications"))
        } else { 0 };
        let batching_ok = written == 400 && delta_bytes >= 400 && delta_notifications >= 1
            && delta_bytes / delta_notifications >= 16;
        let rx_ok = complete_after && get(after, "rx_bytes") > 0 && get(after, "rx_bytes") != u64::MAX;
        if device_ok && batching_ok && rx_ok {
            println!("[TEST 4940] virtio-console: la consola del nucleo sale por virtio agrupada por linea ({} bytes en {} notificaciones) y la entrada llega por la cola de recepcion (rx={})",
                delta_bytes, delta_notifications, get(after, "rx_bytes"));
        } else {
            println!("[TEST 4940] virtio-console fallido: nodo={} completo={} dispositivo={} escritos={} bytes={} notificaciones={} rx={} informe={:?}",
                n_before, complete, device_ok, written, delta_bytes, delta_notifications, rx_ok,
                core::str::from_utf8(before).unwrap_or("?"));
        }
    }

    // [2.2.0] TEST 4941: volcado diferido de ext2, como Linux. Un fichero escrito sin fsync se
    // queda en memoria (Dirty: de /proc/meminfo sube y /proc/diskstats no cuenta escrituras),
    // fsync lo lleva al disco (las escrituras suben y Dirty baja), y con
    // /proc/sys/vm/dirty_expire_centisecs a 0 el plazo vence ya: sin fsync, el disco recibe los
    // datos en cuanto vuelve una syscall (o en la espera siguiente). El nodo vale 500 (5 s) por
    // defecto, rechaza lo que no es un numero (EINVAL) y solo root lo escribe (EACCES). Va antes
    // de la TEST 25: necesita root. Usa la raiz (ext2), no /tmp (RamFs).
    {
        use portix_rt::syscall as sc;
        const NODE: &[u8] = b"/proc/sys/vm/dirty_expire_centisecs\0";
        const PATH: &[u8] = b"/t4941.dat\0";
        fn read_all(path: &[u8], buf: &mut [u8]) -> usize {
            let fd = sc::sys_open(path.as_ptr(), 0);
            if fd < 0 { return 0; }
            let mut total = 0usize;
            while total < buf.len() {
                let n = sc::sys_read(fd as i32, buf[total..].as_mut_ptr(), buf.len() - total);
                if n <= 0 { break; }
                total += n as usize;
            }
            let _ = sc::sys_close(fd as i32);
            total
        }
        fn write_node(v: &[u8]) -> i64 {
            let fd = sc::sys_open(NODE.as_ptr(), 1); // O_WRONLY
            if fd < 0 { return fd; }
            let r = sc::sys_write(fd as i32, v.as_ptr(), v.len());
            let _ = sc::sys_close(fd as i32);
            r
        }
        fn read_node() -> Option<u64> {
            let mut b = [0u8; 16];
            let n = read_all(NODE, &mut b);
            core::str::from_utf8(&b[..n]).ok()?.trim().parse::<u64>().ok()
        }
        // Escrituras completadas (campo 8 de Linux) sumadas de todos los discos; None si alguna
        // linea no tiene los 20 campos de Linux 5.5+ o no hay ninguna.
        fn disk_writes() -> Option<u64> {
            let mut b = [0u8; 2048];
            let n = read_all(b"/proc/diskstats\0", &mut b);
            let text = core::str::from_utf8(&b[..n]).ok()?;
            let mut total = 0u64;
            let mut lines = 0;
            for line in text.lines() {
                let f: alloc::vec::Vec<&str> = line.split_whitespace().collect();
                if f.len() != 20 { return None; }
                total += f[7].parse::<u64>().ok()?;
                lines += 1;
            }
            if lines == 0 { None } else { Some(total) }
        }
        fn dirty_kb() -> Option<u64> {
            let mut b = [0u8; 1024];
            let n = read_all(b"/proc/meminfo\0", &mut b);
            let text = core::str::from_utf8(&b[..n]).ok()?;
            let line = text.lines().find(|l| l.starts_with("Dirty:"))?;
            line[6..].trim().trim_end_matches("kB").trim().parse::<u64>().ok()
        }
        let euid = portix_rt::geteuid();
        let default_ok = read_node() == Some(500);
        let data = [0x41u8; 4096];
        // 1) Sin fsync: los datos se quedan en memoria.
        let _ = sc::sys_sync();
        let w0 = disk_writes();
        let d0 = dirty_kb();
        let fd = sc::sys_open(PATH.as_ptr(), 0o1101); // O_WRONLY|O_CREAT|O_TRUNC
        let wr = if fd >= 0 { sc::sys_write(fd as i32, data.as_ptr(), data.len()) } else { fd };
        let w1 = disk_writes();
        let d1 = dirty_kb();
        let deferred_ok = fd >= 0 && wr == 4096 && w0.is_some() && w1 == w0
            && d1.unwrap_or(0) >= d0.unwrap_or(u64::MAX).saturating_add(4);
        // 2) fsync: al disco.
        let fs = if fd >= 0 { sc::sys_fsync(fd as i32) } else { -9 };
        let w2 = disk_writes();
        let d2 = dirty_kb();
        let fsync_ok = fs == 0 && w2.unwrap_or(0) > w1.unwrap_or(u64::MAX) && d2.unwrap_or(u64::MAX) < d1.unwrap_or(0);
        // 3) Plazo 0: vence sin fsync. Se espera con pausas de 10 ms (hasta 2 s).
        let set0 = write_node(b"0\n");
        let wr2 = if fd >= 0 { sc::sys_write(fd as i32, data.as_ptr(), data.len()) } else { fd };
        let mut waits = 0u32;
        let mut w3 = disk_writes();
        while waits < 200 && w3.unwrap_or(0) <= w2.unwrap_or(u64::MAX) {
            let ten_ms = sc::Timespec { tv_sec: 0, tv_nsec: 10_000_000 };
            let _ = sc::sys_nanosleep(&ten_ms, core::ptr::null_mut());
            waits += 1;
            w3 = disk_writes();
        }
        let expire_ok = set0 == 2 && wr2 == 4096 && w3.unwrap_or(0) > w2.unwrap_or(u64::MAX);
        // 4) Se restaura el plazo; errores.
        let set500 = write_node(b"500");
        let restored_ok = set500 == 3 && read_node() == Some(500);
        let err_text = write_node(b"pronto");
        let h = sc::sys_fork();
        if h == 0 {
            let _ = portix_rt::setuid(1001);
            let r = sc::sys_open(NODE.as_ptr(), 1);
            let l = sc::sys_open(NODE.as_ptr(), 0);
            if l >= 0 { let _ = sc::sys_close(l as i32); }
            sc::sys_exit(if r == -13 && l >= 0 { 0 } else { 1 });
        }
        let mut st = -1i32;
        if h > 0 { let _ = sc::sys_waitpid(h as i32, &mut st, 0); }
        let errors_ok = err_text == -22 && h > 0 && st == 0 && read_node() == Some(500);
        if fd >= 0 { let _ = sc::sys_close(fd as i32); }
        let _ = sc::sys_unlink(PATH.as_ptr());
        let _ = sc::sys_sync();
        if euid == 0 && default_ok && deferred_ok && fsync_ok && expire_ok && restored_ok && errors_ok {
            println!("[TEST 4941] volcado diferido: sin fsync los datos esperan en memoria (Dirty {} -> {} kB, 0 escrituras), fsync los escribe y con dirty_expire_centisecs=0 vencen solos ({} pausas)",
                d0.unwrap_or(0), d1.unwrap_or(0), waits);
        } else {
            println!("[TEST 4941] volcado diferido fallido: euid={} defecto={} diferido={} (fd={} wr={} w0={:?} w1={:?} d0={:?} d1={:?}) fsync={} (fs={} w2={:?} d2={:?}) vence={} (set0={} wr2={} w3={:?} pausas={}) restaurado={} (set={}) errores={} (texto={} h={} st={})",
                euid, default_ok, deferred_ok, fd, wr, w0, w1, d0, d1, fsync_ok, fs, w2, d2,
                expire_ok, set0, wr2, w3, waits, restored_ok, set500, errors_ok, err_text, h, st);
        }
    }

    // [T-097] TEST 4942: /proc sin nodos inventados. Los que no leian datos reales
    // (/proc/ebpf, /proc/portix_dfs, /proc/release) dan ENOENT y no se listan; cada
    // nombre que lista /proc existe de verdad (stat), y dos nodos reales dicen lo
    // que deben (meminfo con MemTotal, version con la de Portix).
    {
        use portix_rt::syscall as sc;
        let invented_paths: [&[u8]; 3] = [b"/proc/ebpf\0", b"/proc/portix_dfs\0", b"/proc/release\0"];
        let mut enoent = 0;
        for r in invented_paths.iter() {
            let fd = sc::sys_open(r.as_ptr(), 0);
            if fd == -2 { enoent += 1; } else if fd >= 0 { let _ = sc::sys_close(fd as i32); }
        }
        let mut buf = alloc::vec![0u8; 16 * 1024];
        let n = sc::sys_getdents(b"/proc\0".as_ptr(), buf.as_mut_ptr(), buf.len());
        let (mut listed, mut ghosts, mut invented_listed) = (0usize, 0usize, false);
        if n > 0 {
            let n = n as usize;
            let mut pos = 0usize;
            while pos + 19 < n {
                let rl = u16::from_le_bytes([buf[pos + 16], buf[pos + 17]]) as usize;
                if rl == 0 || pos + rl > n { break; }
                let nb = &buf[pos + 19..pos + rl];
                let l = nb.iter().position(|&b| b == 0).unwrap_or(nb.len());
                if let Ok(name) = core::str::from_utf8(&nb[..l]) {
                    if !name.is_empty() && name != "." && name != ".." {
                        listed += 1;
                        if name == "ebpf" || name == "portix_dfs" || name == "release" { invented_listed = true; }
                        let proc_path = alloc::format!("/proc/{}", name);
                        if portix_rt::fs::stat(&proc_path).is_err() { ghosts += 1; }
                    }
                }
                pos += rl;
            }
        }
        let meminfo = portix_rt::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let version = portix_rt::fs::read_to_string("/proc/version").unwrap_or_default();
        let real_files = meminfo.starts_with("MemTotal:") && version.starts_with("Portix version ");
        if enoent == 3 && listed > 20 && ghosts == 0 && !invented_listed && real_files {
            println!("[TEST 4942] /proc sin nodos inventados: ebpf, portix_dfs y release dan ENOENT; los {} que lista existen", listed);
        } else {
            println!("[TEST 4942] FAIL: enoent={} listados={} fantasmas={} invented_listing={} reales={}",
                enoent, listed, ghosts, invented_listed, real_files);
        }
    }

    // [T-056/T-139, RFC-0004] TEST 4943: las llamadas nativas de hardware no
    // son para cualquiera. Un hijo que baja a uid 1001 prueba las seis por int
    // 0x80: BLOCK_READ (17) esta retirada para todos (ENOSYS); REG_IRQ (16),
    // IOPORT (18), IOREAD (19), IOWRITE (20) y MMAP_DEVICE (21) dan EPERM sin
    // concesion. Desde T-139 (opcion c de RFC-0004) ni root se salta la
    // concesion: el padre root repite las de puertos y tambien recibe EPERM
    // (la concesion que la consola le da a test_posix es la de ENTRADA, no la
    // de puertos). IRQ 7 y el puerto 0x80 (diagnostico POST) no los usa
    // nadie: probarlos no desvia el teclado ni toca un dispositivo.
    {
        use portix_rt::syscall as sc;
        let h = sc::sys_fork();
        if h == 0 {
            let _ = portix_rt::setuid(1001);
            let mut sector = [0u8; 512];
            let pid = portix_rt::getpid();
            let (blk, irq, port, inb, outb, mmio) = unsafe {
                let blk = portix_rt::syscall!(17u64, 0u64, 0u64, 1u64, sector.as_mut_ptr() as u64) as i64;
                let irq = portix_rt::syscall!(16u64, 7u64, pid as u64) as i64;
                let port = portix_rt::syscall!(18u64, 0x80u64, 1u64) as i64;
                let inb = portix_rt::syscall!(19u64, 0x80u64) as i64;
                let outb = portix_rt::syscall!(20u64, 0x80u64, 0u64) as i64;
                let mmio = portix_rt::syscall!(21u64, 0xFD00_0000u64, 4096u64) as i64;
                (blk, irq, port, inb, outb, mmio)
            };
            let signature = sector[510] == 0x55 && sector[511] == 0xAA;
            println!("[T4943-CHILD] uid=1001: block_read={} (firma MBR leida={}) reg_irq={} ioport={} ioread={} iowrite={} mmap_device={}",
                blk, signature, irq, port, inb, outb, mmio);
            let mut failures = 0i32;
            if blk != -38 { failures |= 1; }
            if irq != -1 { failures |= 2; }
            if port != -1 { failures |= 4; }
            if inb != -1 { failures |= 8; }
            if outb != -1 { failures |= 16; }
            if mmio != -1 { failures |= 32; }
            sc::sys_exit(failures);
        }
        let mut st = -1i32;
        if h > 0 { let _ = sc::sys_waitpid(h as i32, &mut st, 0); }
        let failures = if h > 0 && st >= 0 { (st >> 8) & 0xff } else { -1 };
        let euid = portix_rt::geteuid();
        let (root_high, root_low, root_blk) = unsafe {
            let a = portix_rt::syscall!(18u64, 0x80u64, 1u64) as i64;
            let b = portix_rt::syscall!(18u64, 0x80u64, 0u64) as i64;
            let mut sector = [0u8; 512];
            let c = portix_rt::syscall!(17u64, 0u64, 0u64, 1u64, sector.as_mut_ptr() as u64) as i64;
            (a, b, c)
        };
        // Desde T-139 la concesion va antes que la validacion de argumentos:
        // root sin concesion recibe EPERM (-1) en MMAP_DEVICE aunque los
        // argumentos sean malos. La validacion EINVAL de los argumentos la
        // cubre la TEST 5032 via GRANT_DEVICE (por tipo y longitud).
        let root_args = [portix_rt::syscall::sys_mmap_device(0, 4096),
                         portix_rt::syscall::sys_mmap_device(0x1000, 0),
                         portix_rt::syscall::sys_mmap_device(0x1000, 0x200_0000)];
        let args_ok = root_args.iter().all(|&r| r == -1);
        if euid == 0 && failures == 0 && root_high == -1 && root_low == -1 && root_blk == -38 && args_ok {
            println!("[TEST 4943] llamadas de hardware cerradas: sin concesion EPERM en REG_IRQ, IOPORT, IOREAD, IOWRITE y MMAP_DEVICE (root incluido); BLOCK_READ retirada (ENOSYS)");
        } else {
            println!("[TEST 4943] FAIL: llamadas de hardware abiertas: euid={} failures_child=0x{:x} (1 block_read, 2 reg_irq, 4 ioport, 8 ioread, 16 iowrite, 32 mmap_device) root sin concesion: ioport alta={} baja={} block_read={} mmap_device={:?}",
                euid, failures, root_high, root_low, root_blk, root_args);
        }
    }

    // [T-103] TEST 4944: cambiar la hora es solo de root. Root la mueve de
    // verdad (+3600,25 s medido) y la deshace. Un hijo con uid 1001
    // recibe EPERM en settimeofday y clock_settime y la hora no se mueve; una
    // zona horaria distinta de 0 da EINVAL (Portix no la guarda) y una hora
    // anterior al reloj monotono tambien (como Linux). Antes clock_settime
    // devolvia 0 a cualquiera sin cambiar nada.
    {
        use portix_rt::syscall as sc;
        let h = sc::sys_fork();
        if h == 0 {
            let _ = portix_rt::setuid(1001);
            let mut a = sc::Timespec::default();
            let mut b = sc::Timespec::default();
            let _ = sc::sys_clock_gettime(0, &mut a);
            let far = sc::Timespec { tv_sec: a.tv_sec + 86_400, tv_nsec: 0 };
            let c1 = sc::sys_clock_settime(0, &far);
            let tv = sc::TimeVal { tv_sec: a.tv_sec + 86_400, tv_usec: 0 };
            let c2 = sc::sys_settimeofday(&tv as *const sc::TimeVal, core::ptr::null());
            let _ = sc::sys_clock_gettime(0, &mut b);
            let mut failures = 0i32;
            if c1 != -1 { failures |= 1; }
            if c2 != -1 { failures |= 2; }
            if b.tv_sec - a.tv_sec > 2 { failures |= 4; }
            sc::sys_exit(failures);
        }
        let mut st = -1i32;
        if h > 0 { let _ = sc::sys_waitpid(h as i32, &mut st, 0); }
        let failures = if h > 0 && st >= 0 { (st >> 8) & 0xff } else { -1 };
        let tz = sc::TimeZone { tz_minuteswest: 60, tz_dsttime: 0 };
        let r_tz = sc::sys_settimeofday(core::ptr::null(), &tz as *const sc::TimeZone);
        let tz0 = sc::TimeZone { tz_minuteswest: 0, tz_dsttime: 0 };
        let r_tz0 = sc::sys_settimeofday(core::ptr::null(), &tz0 as *const sc::TimeZone);
        let zero = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
        let r_before = sc::sys_clock_settime(0, &zero);
        // Root: +3600,25 s con clock_settime, medido, y vuelta atras con settimeofday.
        let ns = |t: &sc::Timespec| t.tv_sec as i128 * 1_000_000_000 + t.tv_nsec as i128;
        let (mut t0, mut t1, mut t2) = (sc::Timespec::default(), sc::Timespec::default(), sc::Timespec::default());
        let _ = sc::sys_clock_gettime(0, &mut t0);
        let delta: i128 = 3_600_250_000_000;
        let obj = ns(&t0) + delta;
        let ts = sc::Timespec { tv_sec: (obj / 1_000_000_000) as i64, tv_nsec: (obj % 1_000_000_000) as i64 };
        let r_move = sc::sys_clock_settime(0, &ts);
        let _ = sc::sys_clock_gettime(0, &mut t1);
        let moved = ns(&t1) - ns(&t0);
        let back_ns = ns(&t1) - delta;
        let tv_back = sc::TimeVal { tv_sec: (back_ns / 1_000_000_000) as i64, tv_usec: ((back_ns % 1_000_000_000) / 1000) as i64 };
        let r_restore = sc::sys_settimeofday(&tv_back as *const sc::TimeVal, core::ptr::null());
        let _ = sc::sys_clock_gettime(0, &mut t2);
        // settimeofday tiene resolucion de us: al volver se pierden hasta 999 ns
        // (atras % 1000). Con KVM las llamadas tardan menos que eso, asi que el
        // reloj puede quedar esos ns por detras de t0 sin que nada vaya mal.
        let lost = back_ns % 1000;
        let rest = ns(&t2) - ns(&t0);
        let root_ok = r_move == 0 && r_restore == 0 && moved >= delta && moved < delta + 2_000_000_000 && rest + lost >= 0 && rest < 2_000_000_000;
        if failures == 0 && r_tz == -22 && r_tz0 == 0 && r_before == -22 && root_ok {
            println!("[TEST 4944] cambiar la hora es de root: root la mueve +3600.25 s y la deshace; uid 1001 recibe EPERM y la hora no se mueve; zona horaria y hora anterior al monotono dan EINVAL");
        } else {
            println!("[TEST 4944] FAIL: failures_child=0x{:x} (1 clock_settime, 2 settimeofday, 4 la hora se movio) tz={} tz0={} before_of_monotono={} root: mover={} volver={} moved_ns={} rest_ns={}", failures, r_tz, r_tz0, r_before, r_move, r_restore, moved, rest);
        }
    }
    (my_pid, cwd_buf)
}
