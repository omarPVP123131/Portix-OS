//! TEST 4929 a 4933, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 4929. [2.2.0] Claves de proteccion como Linux x86-64 en una CPU sin PKU (antes -ENOSYS,
    // y antes de la limpieza 2c fingian exito): pkey_alloc -EINVAL/-ENOSPC, pkey_free siempre
    // -EINVAL (ni la 0 esta asignada sin OSPKE), pkey_mprotect con las comprobaciones de
    // do_mprotect_pkey en su orden y, con pkey -1, la proteccion se aplica de verdad.
    {
        use portix_rt::syscall as s;
        let mut r = [-99i64; 20];
        r[0] = s::sys_pkey_alloc(0, 0) as i64;                   // -ENOSPC
        r[1] = s::sys_pkey_alloc(0, 3) as i64;                   // -ENOSPC (derechos validos)
        r[2] = s::sys_pkey_alloc(1, 0) as i64;                   // -EINVAL: flags
        r[3] = s::sys_pkey_alloc(0, 4) as i64;                   // -EINVAL: derechos
        r[4] = s::sys_pkey_free(0) as i64;                       // -EINVAL
        r[5] = s::sys_pkey_free(1) as i64;                       // -EINVAL
        r[6] = s::sys_pkey_free(-1) as i64;                      // -EINVAL
        let pag = s::sys_mmap(0, 8192, 3, 0x22);
        if pag > 0 {
            let p = pag as usize;
            r[7] = s::sys_pkey_mprotect(p, 8192, 1, -1) as i64;          // 0: las dos RO
            r[8] = s::sys_pkey_mprotect(p, 4096, 3, -1) as i64;          // 0: la primera RW
            r[9] = s::sys_pkey_mprotect(p, 4096, 3, 0) as i64;           // -EINVAL: clave 0
            r[10] = s::sys_pkey_mprotect(p + 1, 4096, 3, -1) as i64;     // -EINVAL: alineacion
            r[11] = s::sys_pkey_mprotect(p, 0, 3, 7) as i64;             // 0: len 0 antes que la clave
            r[12] = s::sys_pkey_mprotect(p, 4096, 0x0300_0003, -1) as i64; // -EINVAL: GROWSDOWN|GROWSUP
            r[13] = s::sys_pkey_mprotect(p, 4096, 0x13, -1) as i64;      // -EINVAL: prot
            r[14] = s::sys_pkey_mprotect(p, 4096, 0x0B, -1) as i64;      // 0: RW|PROT_SEM
            // La segunda pagina sigue RO: escribirla mata con SIGSEGV.
            let h = fork();
            if h == 0 {
                unsafe { core::ptr::write_volatile((p + 4096) as *mut u8, 1); }
                exit(0);
            }
            let mut st = -1i32;
            if h > 0 { waitpid(h as i32, &mut st, 0); }
            r[15] = if portix_rt::wifsignaled(st) { portix_rt::wtermsig(st) as i64 } else { 100 + portix_rt::wexitstatus(st) as i64 };
            // La primera es RW: un hijo escribe y relee.
            let h2 = fork();
            if h2 == 0 {
                unsafe { core::ptr::write_volatile(p as *mut u8, 7); }
                let v = unsafe { core::ptr::read_volatile(p as *const u8) };
                exit(v as i32);
            }
            let mut st2 = -1i32;
            if h2 > 0 { waitpid(h2 as i32, &mut st2, 0); }
            r[16] = if portix_rt::wifexited(st2) { portix_rt::wexitstatus(st2) as i64 } else { 200 + portix_rt::wtermsig(st2) as i64 };
            r[17] = s::sys_munmap(p, 8192) as i64;
            r[18] = s::sys_pkey_mprotect(p, 4096, 3, -1) as i64;          // -ENOMEM: ya no esta mapeada
            r[19] = s::sys_pkey_mprotect(p, usize::MAX - 0x1000, 3, -1) as i64; // -ENOMEM: desborda
        }
        let esperado: [i64; 20] = [-28, -28, -22, -22, -22, -22, -22, 0, 0, -22, -22, 0, -22, -22, 0, 11, 7, 0, -12, -12];
        if r == esperado {
            println!("[TEST 4929] claves de proteccion como Linux sin PKU: pkey_alloc -ENOSPC (y -EINVAL con flags o derechos malos), pkey_free -EINVAL, pkey_mprotect con pkey -1 protege de verdad (SIGSEGV al escribir la pagina RO) y con clave -EINVAL, en el orden de do_mprotect_pkey");
        } else {
            println!("[TEST 4929] pkey fallido: r={:?}", r);
        }
    }

    // 4930. [2.2.0] chroot real (antes -ENOSYS; antes de la limpieza 2c fingia exito): raiz por
    // proceso. Como root, en un hijo (chroot no tiene vuelta atras): rutas absolutas y relativas,
    // «..» que se para en la raiz, getcwd sin el prefijo (y «(unreachable)» si el cwd quedo
    // fuera), enlaces de ext2 con destino absoluto y con «..» de mas resueltos dentro de la
    // raiz, chroot anidado y herencia en fork. Errores en el orden de Linux: la ruta
    // (-EFAULT, -ENOENT, -ENOTDIR) antes que CAP_SYS_CHROOT (-EPERM).
    {
        use portix_rt::syscall as sc;
        /// 1 si el fichero contiene «jaula», 0 si otra cosa, o el errno de open.
        fn leer_jaula(p: &[u8]) -> i64 {
            let fd = portix_rt::syscall::sys_open(p.as_ptr(), 0);
            if fd < 0 { return fd; }
            let mut b = [0u8; 16];
            let n = portix_rt::syscall::sys_read(fd as i32, b.as_mut_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if n == 5 && &b[..5] == b"jaula" { 1 } else { 0 }
        }
        /// 1 si getcwd devuelve exactamente `esperado` (o, con `prefijo`, empieza por el).
        fn cwd_es(esperado: &[u8], prefijo: bool) -> i64 {
            let mut b = [0u8; 128];
            let n = portix_rt::syscall::sys_getcwd(b.as_mut_ptr(), 128);
            if n <= 0 { return n; }
            let l = n as usize - 1;
            let ok = if prefijo { l >= esperado.len() && &b[..esperado.len()] == esperado } else { l == esperado.len() && &b[..l] == esperado };
            if ok { 1 } else { 0 }
        }
        fn limpiar_4930() {
            for p in [&b"/usr/local/t4930/etc/marca\0"[..], b"/usr/local/t4930/abs\0", b"/usr/local/t4930/sube\0"] { let _ = portix_rt::syscall::sys_unlink(p.as_ptr()); }
            for p in [&b"/usr/local/t4930/etc\0"[..], b"/usr/local/t4930/sub\0", b"/usr/local/t4930\0"] { let _ = portix_rt::syscall::sys_rmdir(p.as_ptr()); }
        }
        let raiz = b"/usr/local/t4930\0";
        limpiar_4930(); // la particion persiste entre arranques
        let mut prep = [-99i64; 6];
        prep[0] = sc::sys_mkdir(raiz.as_ptr(), 0o755);
        prep[1] = sc::sys_mkdir(b"/usr/local/t4930/etc\0".as_ptr(), 0o755);
        prep[2] = sc::sys_mkdir(b"/usr/local/t4930/sub\0".as_ptr(), 0o755);
        let fd = sc::sys_open(b"/usr/local/t4930/etc/marca\0".as_ptr(), 0o1101);
        prep[3] = if fd >= 0 { let w = sc::sys_write(fd as i32, b"jaula".as_ptr(), 5); let _ = sc::sys_close(fd as i32); w } else { fd };
        prep[4] = sc::sys_symlink(b"/etc/marca\0".as_ptr(), b"/usr/local/t4930/abs\0".as_ptr()) as i64;
        prep[5] = sc::sys_symlink(b"../../../../etc/marca\0".as_ptr(), b"/usr/local/t4930/sube\0".as_ptr()) as i64;
        // Errores (como root) y el padre sigue sin jaula.
        let e = [
            sc::sys_chroot(core::ptr::null()) as i64,                              // -EFAULT
            sc::sys_chroot(b"/no_existe_4930\0".as_ptr()) as i64,                  // -ENOENT
            sc::sys_chroot(b"/usr/local/t4930/etc/marca\0".as_ptr()) as i64,       // -ENOTDIR
        ];
        // Hijo enjaulado: manda sus resultados por una tuberia.
        const N: usize = 18;
        let mut r = [-99i64; N];
        let mut tubo = [-1i32; 2];
        let rp = sc::sys_pipe(tubo.as_mut_ptr());
        let pid = if rp == 0 { fork() } else { -1 };
        if pid == 0 {
            let _ = sc::sys_close(tubo[0]);
            let mut h = [-99i64; N];
            let _ = sc::sys_chdir(b"/\0".as_ptr());
            h[0] = sc::sys_chroot(raiz.as_ptr()) as i64;            // 0
            h[1] = cwd_es(b"(unreachable)", true);                  // 1: el cwd quedo fuera
            h[2] = sc::sys_chdir(b"/\0".as_ptr());                  // 0
            h[3] = cwd_es(b"/", false);                             // 1
            h[4] = leer_jaula(b"/etc/marca\0");                     // 1
            h[5] = leer_jaula(b"/../../../etc/marca\0");            // 1: «..» se para en la raiz
            h[6] = sc::sys_chdir(b"sub\0".as_ptr());                // 0
            h[7] = cwd_es(b"/sub", false);                          // 1
            h[8] = leer_jaula(b"../../../etc/marca\0");             // 1: relativa, tambien
            h[9] = leer_jaula(b"/abs\0");                           // 1: enlace absoluto, dentro
            h[10] = leer_jaula(b"/sube\0");                         // 1: enlace con «..» de mas
            let mut st = portix_rt::fs::Stat::default();
            h[11] = sc::sys_stat(b"/bin/sh\0".as_ptr(), &mut st as *mut _ as *mut u8); // -ENOENT: fuera
            let mut rl = [0u8; 32];
            let n = sc::sys_readlink(b"/abs\0".as_ptr(), rl.as_mut_ptr(), 32);
            h[12] = if n == 10 && &rl[..10] == b"/etc/marca" { 1 } else { n };     // 1: el texto tal cual
            h[13] = sc::sys_chroot(b".\0".as_ptr()) as i64;         // 0: anidado, en /sub
            h[14] = cwd_es(b"/", false);                            // 1
            h[15] = leer_jaula(b"/etc/marca\0");                    // -ENOENT: ya no se ve
            let nieto = fork();
            if nieto == 0 {
                let ok = leer_jaula(b"/../etc/marca\0") == -2 && cwd_es(b"/", false) == 1;
                exit(if ok { 0 } else { 1 });
            }
            let mut stn = -1i32;
            if nieto > 0 { waitpid(nieto as i32, &mut stn, 0); }
            h[16] = if nieto > 0 && portix_rt::wifexited(stn) { portix_rt::wexitstatus(stn) as i64 } else { -1000 }; // 0: hereda
            let r17 = sc::sys_chroot(b"/\0".as_ptr());              // «/» de la jaula: no sale
            h[17] = if r17 == 0 && leer_jaula(b"/etc/marca\0") == -2 { 1 } else { 0 };
            let _ = sc::sys_write(tubo[1], h.as_ptr() as *const u8, N * 8);
            exit(0);
        }
        if rp == 0 { let _ = sc::sys_close(tubo[1]); }
        let mut leidos = 0usize;
        if pid > 0 {
            let p = r.as_mut_ptr() as *mut u8;
            while leidos < N * 8 {
                let n = sc::sys_read(tubo[0], unsafe { p.add(leidos) }, N * 8 - leidos);
                if n <= 0 { break; }
                leidos += n as usize;
            }
            let mut st = -1i32;
            waitpid(pid as i32, &mut st, 0);
        }
        if rp == 0 { let _ = sc::sys_close(tubo[0]); }
        let padre = [leer_jaula(b"/usr/local/t4930/etc/marca\0"), cwd_es(b"(unreachable)", true)]; // [1, 0]
        // Sin privilegio: la ruta primero (-ENOENT), luego -EPERM.
        let pid2 = fork();
        if pid2 == 0 {
            let _ = sc::sys_setresuid(1001, 1001, 1001);
            let mut f = 0i32;
            if sc::sys_chroot(raiz.as_ptr()) != -1 { f |= 1; }
            if sc::sys_chroot(b"/no_existe_4930\0".as_ptr()) != -2 { f |= 2; }
            if leer_jaula(b"/usr/local/t4930/etc/marca\0") != 1 { f |= 4; }
            exit(f);
        }
        let mut st2 = -1i32;
        if pid2 > 0 { waitpid(pid2 as i32, &mut st2, 0); }
        let sinpriv = if pid2 > 0 && portix_rt::wifexited(st2) { portix_rt::wexitstatus(st2) } else { -1000 };
        limpiar_4930();
        let esperado: [i64; N] = [0, 1, 0, 1, 1, 1, 0, 1, 1, 1, 1, -2, 1, 0, 1, -2, 0, 1];
        if prep == [0, 0, 0, 5, 0, 0] && e == [-14, -2, -20] && r == esperado && padre == [1, 0] && sinpriv == 0 {
            println!("[TEST 4930] chroot real: raiz por proceso con '..' que se para en ella, getcwd sin el prefijo (y (unreachable) fuera), enlaces de ext2 absolutos y con '..' de mas dentro de la raiz, chroot anidado heredado en fork, -EFAULT/-ENOENT/-ENOTDIR antes que -EPERM");
        } else {
            println!("[TEST 4930] chroot fallido: prep={:?} e={:?} r={:?} leidos={} padre={:?} sinpriv={}", prep, e, r, leidos, padre, sinpriv);
        }
    }

    // 4931. [2.2.0] process_vm_readv/writev con copia real (antes validaban los argumentos y
    // devolvian 0 sin copiar nada). Entre padre e hijo: lectura de la memoria del hijo,
    // escritura que rompe COW en el espacio AJENO sin tocar el marco del padre y que el hijo,
    // que esta leyendo esa pagina sin parar (quiza en la otra CPU), ve llegar (guarda del
    // shootdown de paginas ajenas), iovec repartidos, copia parcial, pagina de solo lectura
    // (no hay FOLL_FORCE), reserva perezosa, y el orden de errores de Linux: flags, vector
    // local, vector remoto, pid (-ESRCH tambien para un zombi) y permiso (-EPERM).
    {
        use portix_rt::syscall as sc;
        fn ahora_ms() -> i64 {
            let mut t = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
            let _ = sc::sys_clock_gettime(1, &mut t);
            t.tv_sec * 1000 + t.tv_nsec / 1_000_000
        }
        let rd = |pid: i32, l: &[[usize; 2]], r: &[[usize; 2]]| sc::sys_process_vm_readv(pid, l.as_ptr() as usize, l.len(), r.as_ptr() as usize, r.len(), 0);
        let wr = |pid: i32, l: &[[usize; 2]], r: &[[usize; 2]]| sc::sys_process_vm_writev(pid, l.as_ptr() as usize, l.len(), r.as_ptr() as usize, r.len(), 0);
        let mut a = [0u8; 32];                                   // el hijo la reescribe con 0xC7
        let comp = sc::sys_mmap(0, 4096, 3, 0x22);               // COW tras fork; el hijo solo la lee
        let ro = sc::sys_mmap(0, 4096, 1, 0x22);                 // PROT_READ
        let per = sc::sys_mmap(0, 4096, 3, 0x22);                // reserva sin tocar
        if comp > 0 { unsafe { core::ptr::write_bytes(comp as *mut u8, 0x11, 4096); } }
        let mut listo = [-1i32; 2];
        let mut seguir = [-1i32; 2];
        let tubos = sc::sys_pipe(listo.as_mut_ptr()) == 0 && sc::sys_pipe(seguir.as_mut_ptr()) == 0;
        let pid = if tubos && comp > 0 && ro > 0 && per > 0 { fork() } else { -1 };
        if pid == 0 {
            let _ = sc::sys_close(listo[0]);
            let _ = sc::sys_close(seguir[1]);
            for b in a.iter_mut() { unsafe { core::ptr::write_volatile(b, 0xC7); } }
            let c = comp as *const u8;
            let _ = unsafe { core::ptr::read_volatile(c) };        // la traduccion queda en el TLB
            let _ = sc::sys_write(listo[1], b"y".as_ptr(), 1);
            let t0 = ahora_ms();
            let mut visto = false;
            // Cede en cada vuelta: en la misma CPU el padre necesita turno para escribir (un
            // bucle de syscalls no se desaloja solo; ver docs/historico/PENDIENTES.md); si el hijo esta
            // en la otra CPU sin nadie mas listo, ceder no cambia de CR3 ni vacia su TLB.
            while ahora_ms() - t0 < 10000 {
                if unsafe { core::ptr::read_volatile(c) } == 0x5E { visto = true; break; }
                let _ = sc::sys_sched_yield();
            }
            let mut f = 0i32;
            if !visto { f |= 1; }
            for i in 0..16 { if unsafe { core::ptr::read_volatile(c.add(i)) } != 0x5E { f |= 2; } }
            for i in 16..4096 { if unsafe { core::ptr::read_volatile(c.add(i)) } != 0x11 { f |= 4; } }
            let mut x = [0u8; 1];
            let _ = sc::sys_read(seguir[0], x.as_mut_ptr(), 1);
            exit(f);
        }
        const N: usize = 19;
        let mut r = [-99i64; N];
        let mut hijo = -1000i32;
        if pid > 0 {
            let _ = sc::sys_close(listo[1]);
            let _ = sc::sys_close(seguir[0]);
            let mut x = [0u8; 1];
            let _ = sc::sys_read(listo[0], x.as_mut_ptr(), 1);
            let ap = a.as_ptr() as usize;
            let mut dst = [0u8; 16];
            let dp = dst.as_mut_ptr() as usize;
            r[0] = rd(pid as i32, &[[dp, 16]], &[[ap, 16]]);                      // 16
            r[1] = (dst == [0xC7u8; 16]) as i64;                                  // 1: lo del hijo
            r[2] = (a == [0u8; 32]) as i64;                                       // 1: lo del padre no cambia
            let src = [0x5Eu8; 16];
            r[3] = wr(pid as i32, &[[src.as_ptr() as usize, 16]], &[[comp as usize, 16]]); // 16
            r[4] = (0..4096).all(|i| unsafe { core::ptr::read_volatile((comp as *const u8).add(i)) } == 0x11) as i64; // 1: COW roto en el hijo
            let mut d1 = [0u8; 4];
            let mut d2 = [0u8; 12];
            r[5] = rd(pid as i32, &[[d1.as_mut_ptr() as usize, 4], [d2.as_mut_ptr() as usize, 12]], &[[ap, 16]]); // 16
            r[6] = (d1 == [0xC7u8; 4] && d2 == [0xC7u8; 12]) as i64;              // 1
            r[7] = rd(pid as i32, &[[dp, 16]], &[[ap, 8], [0x1000, 8]]);          // 8: parcial
            r[8] = rd(pid as i32, &[[dp, 16]], &[[0x1000, 16]]);                  // -EFAULT
            r[9] = rd(pid as i32, &[[dp, 16]], &[[ro as usize, 16]]);             // 16
            r[10] = wr(pid as i32, &[[src.as_ptr() as usize, 16]], &[[ro as usize, 16]]); // -EFAULT: sin FOLL_FORCE
            dst = [0xAA; 16];
            r[11] = rd(pid as i32, &[[dp, 16]], &[[per as usize, 16]]);           // 16
            r[12] = (dst == [0u8; 16]) as i64;                                    // 1: ceros
            r[13] = rd(99999, &[], &[[ap, 16]]);                                  // 0: nada que copiar
            r[14] = rd(pid as i32, &[[dp, 16]], &[]);                             // 0
            r[15] = sc::sys_process_vm_readv(99999, 0, 1, [[ap, 16]].as_ptr() as usize, 1, 0); // -EFAULT antes que -ESRCH
            r[16] = sc::sys_process_vm_readv(pid as i32, dp, 1025, ap, 1, 0);     // -EINVAL: > UIO_MAXIOV
            r[17] = rd(pid as i32, &[[dp, usize::MAX]], &[[ap, 16]]);             // -EINVAL: longitud negativa
            r[18] = rd(pid as i32, &[[ro as usize, 16]], &[[ap, 16]]);            // -EFAULT: destino local de solo lectura
            let _ = sc::sys_write(seguir[1], b"y".as_ptr(), 1);
            let mut st = -1i32;
            waitpid(pid as i32, &mut st, 0);
            if portix_rt::wifexited(st) { hijo = portix_rt::wexitstatus(st); }
        }
        if tubos { for f in [listo[0], seguir[1]] { let _ = sc::sys_close(f); } }
        // Zombi: sin mm, -ESRCH aunque el pid siga en la tabla.
        let mut dz = [0u8; 4];
        let z = fork();
        if z == 0 { exit(0); }
        let mut zombi = -99i64;
        if z > 0 {
            let t0 = ahora_ms();
            loop {
                zombi = rd(z as i32, &[[dz.as_mut_ptr() as usize, 4]], &[[dz.as_ptr() as usize, 4]]);
                if zombi != 4 || ahora_ms() - t0 > 3000 { break; }
                let _ = sc::sys_sched_yield();
            }
            let mut st = -1i32;
            waitpid(z as i32, &mut st, 0);
        }
        // Permiso: con otro uid real, el padre (root) no es accesible; uno mismo si.
        let pp = fork();
        if pp == 0 {
            let _ = sc::sys_setresuid(1001, 1001, 1001);
            let mut b = [7u8; 4];
            let mut f = 0i32;
            let bp = b.as_mut_ptr() as usize;
            if sc::sys_process_vm_readv(sc::sys_getppid() as i32, [[bp, 4]].as_ptr() as usize, 1, [[bp, 4]].as_ptr() as usize, 1, 0) != -1 { f |= 1; }
            if sc::sys_process_vm_writev(sc::sys_getppid() as i32, [[bp, 4]].as_ptr() as usize, 1, [[bp, 4]].as_ptr() as usize, 1, 0) != -1 { f |= 2; }
            if sc::sys_process_vm_readv(sc::sys_getpid() as i32, [[bp, 4]].as_ptr() as usize, 1, [[bp, 4]].as_ptr() as usize, 1, 0) != 4 { f |= 4; }
            exit(f);
        }
        let mut permiso = -1000i32;
        if pp > 0 {
            let mut st = -1i32;
            waitpid(pp as i32, &mut st, 0);
            if portix_rt::wifexited(st) { permiso = portix_rt::wexitstatus(st); }
        }
        for m in [comp, ro, per] { if m > 0 { let _ = sc::sys_munmap(m as usize, 4096); } }
        let esperado: [i64; N] = [16, 1, 1, 16, 1, 16, 1, 8, -14, 16, -14, 16, 1, 0, 0, -14, -22, -22, -14];
        if r == esperado && hijo == 0 && zombi == -3 && permiso == 0 {
            println!("[TEST 4931] process_vm_readv/writev con copia real: memoria del hijo leida y escrita, COW roto en el espacio ajeno sin tocar el del padre y visto por el hijo, iovec repartidos, copia parcial, solo lectura sin FOLL_FORCE, reserva perezosa en ceros, y errores en el orden de Linux (vector local, remoto, pid, zombi -ESRCH, permiso -EPERM)");
        } else {
            println!("[TEST 4931] process_vm fallido: r={:?} hijo={} zombi={} permiso={}", r, hijo, zombi, permiso);
        }
    }
    // 4932. [2.2.0] Planificador: (A) un proceso que vive dentro del nucleo (read de /dev/zero
    // en bucle) no acapara la CPU: los ticks que caen en una syscall cuentan para su rodaja y
    // el retorno de la syscall cede la CPU (antes solo contaban los ticks en anillo 3 y el otro
    // proceso de la misma CPU esperaba ~2 s); (B) dormir no es tiempo de CPU (antes cada
    // nanosleep sumaba un tick de utime); (C) sched_yield cede de verdad (antes solo una de
    // cada ~10 llamadas). Los hijos se fijan a la CPU 1 desde el padre (si no existe, siguen
    // juntos en la 0).
    {
        use portix_rt::syscall as sc;
        use core::sync::atomic::AtomicU64 as A64;
        fn ahora_ms() -> i64 {
            let mut t = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
            let _ = sc::sys_clock_gettime(1, &mut t);
            t.tv_sec * 1000 + t.tv_nsec / 1_000_000
        }
        fn fijar(pid: i64) { let m: u64 = 0b10; let _ = sc::sys_sched_setaffinity(pid, 8, &m); }
        fn codigo(pid: i64) -> i32 { let mut st = 0i32; let _ = sc::sys_waitpid(pid as i32, &mut st, 0); (st >> 8) & 0xff }
        fn cpu() -> u64 { let mut c: u32 = 99; let _ = sc::sys_getcpu(&mut c, core::ptr::null_mut(), core::ptr::null_mut()); c as u64 }
        // Pagina compartida: [0] listos, [1] turno (C); [2..6] CPU de cada hijo de (A) al empezar y al
        // acabar; [6], [7] cesiones de cada hijo de (C).
        let pag = sc::sys_mmap(0, 4096, 3, 0x21); // MAP_SHARED | MAP_ANONYMOUS
        let celda = |i: usize| -> &'static A64 { unsafe { &*((pag as usize + 8 * i) as *const A64) } };
        if pag > 0 { for i in 2..6 { celda(i).store(99, Ordering::SeqCst); } }
        // (A) competidor en el nucleo + medidor activo en la misma CPU. Los dos miden desde el
        // MISMO instante (antes del primer fork): si el medidor no llega a correr hasta que el
        // competidor acaba, su primera lectura del reloj ya marca toda esa espera.
        let t_ini = ahora_ms();
        let comp = sc::sys_fork();
        if comp == 0 {
            if pag > 0 { celda(2).store(cpu(), Ordering::SeqCst); }
            let fd = sc::sys_open(b"/dev/zero\0".as_ptr(), 0) as i32;
            let mut buf: Vec<u8> = alloc::vec![1u8; 256 * 1024];
            let fin = t_ini + 2000;
            let mut malas = 0;
            while ahora_ms() < fin {
                if sc::sys_read(fd, buf.as_mut_ptr(), buf.len()) != buf.len() as i64 { malas += 1; }
            }
            if pag > 0 { celda(3).store(cpu(), Ordering::SeqCst); }
            sc::sys_exit(if fd >= 0 && malas == 0 && buf[4096] == 0 { 0 } else { 1 });
        }
        fijar(comp);
        let med = sc::sys_fork();
        if med == 0 {
            if pag > 0 { celda(4).store(cpu(), Ordering::SeqCst); }
            let (mut prev, mut peor, mut h) = (t_ini, 0i64, 1u64);
            while prev < t_ini + 2000 {
                for i in 0..4096u64 { h = core::hint::black_box(h.rotate_left(7) ^ i); }
                let t = ahora_ms();
                if t - prev > peor { peor = t - prev; }
                prev = t;
            }
            core::hint::black_box(h);
            if pag > 0 { celda(5).store(cpu(), Ordering::SeqCst); }
            sc::sys_exit(((peor / 10).min(250)) as i32);
        }
        fijar(med);
        let c_comp = codigo(comp);
        let peor_ms = codigo(med) * 10;
        let cpus = if pag > 0 { [celda(2).load(Ordering::SeqCst), celda(3).load(Ordering::SeqCst), celda(4).load(Ordering::SeqCst), celda(5).load(Ordering::SeqCst)] } else { [99; 4] };
        // (B) 40 suenos de 1 ms: utime+stime casi no se mueven.
        let mut t0 = sc::Tms::default();
        let mut t1 = sc::Tms::default();
        let _ = sc::sys_times(&mut t0);
        let ts = sc::Timespec { tv_sec: 0, tv_nsec: 1_000_000 };
        for _ in 0..40 { let _ = sc::sys_nanosleep(&ts, core::ptr::null_mut()); }
        let _ = sc::sys_times(&mut t1);
        let cpu_dormido = (t1.tms_utime + t1.tms_stime) - (t0.tms_utime + t0.tms_stime);
        // (C) ping-pong con sched_yield sobre la pagina compartida: 60 turnos cada uno. Con un
        // sched_yield que cede, cada espera de turno cuesta 1 o 2 llamadas; si solo cede cuando la
        // rodaja se agota, unas 10. Limite: 4 por turno de media (240).
        let mut cedidas = [9999u64; 2];
        if pag > 0 {
            let listos = celda(0);
            let turno = celda(1);
            let mut hijos = [0i64; 2];
            for yo in 0..2u64 {
                let h = sc::sys_fork();
                if h == 0 {
                    listos.fetch_add(1, Ordering::SeqCst);
                    let limite = ahora_ms() + 8000;
                    while listos.load(Ordering::SeqCst) < 2 { let _ = sc::sys_sched_yield(); if ahora_ms() > limite { sc::sys_exit(254); } }
                    let mut n = 0u64;
                    for _ in 0..60 {
                        while turno.load(Ordering::SeqCst) % 2 != yo {
                            let _ = sc::sys_sched_yield();
                            n += 1;
                            if ahora_ms() > limite { sc::sys_exit(254); }
                        }
                        turno.fetch_add(1, Ordering::SeqCst);
                    }
                    celda(6 + yo as usize).store(n, Ordering::SeqCst);
                    sc::sys_exit(0);
                }
                fijar(h);
                hijos[yo as usize] = h;
            }
            for i in 0..2 { if codigo(hijos[i]) == 0 { cedidas[i] = celda(6 + i).load(Ordering::SeqCst); } }
        }
        if c_comp == 0 && peor_ms <= 500 && cpu_dormido <= 10 && cedidas[0] <= 240 && cedidas[1] <= 240 {
            println!("[TEST 4932] Planificador: un bucle de syscalls no acapara la CPU (peor espera del otro proceso {} ms), dormir no cuenta como CPU ({} ticks en 40 suenos) y sched_yield cede de verdad ({} y {} cesiones en 60 turnos)", peor_ms, cpu_dormido, cedidas[0], cedidas[1]);
        } else {
            println!("[TEST 4932] planificador fallido: competidor={} peor_espera_ms={} cpus(comp ini,fin, med ini,fin)={:?} cpu_dormido={} cedidas={:?}", c_comp, peor_ms, cpus, cpu_dormido, cedidas);
        }
        if pag > 0 { let _ = sc::sys_munmap(pag as usize, 4096); }
    }
    // 4933. [2.2.0] Contabilidad real de CPU y memoria. (A) Un bucle de calculo de ~300 ms suma
    // esa CPU en getrusage(RUSAGE_SELF) (antes: tiempo desde el arranque, y la mitad como stime)
    // y CLOCK_PROCESS_CPUTIME_ID avanza con ella sin retroceder (antes devolvia la rodaja del
    // planificador, que vuelve a 0 cada 100 ms); (B) dormir 200 ms no suma CPU; (C) wait4 rellena
    // la rusage del hijo recogido (antes el buffer quedaba sin escribir) y RUSAGE_CHILDREN sube
    // lo mismo; (D) la CPU de un hilo (clone CLONE_THREAD) que ya termino sigue en RUSAGE_SELF y
    // no en el RUSAGE_THREAD del principal (antes se perdia al salir el hilo); (E) VmRSS de
    // /proc/self/status sigue a las paginas tocadas (antes vmsize/4) y ru_maxrss guarda el pico
    // tras munmap (antes 4096 fijo); who=5 es -EINVAL.
    {
        use portix_rt::syscall as sc;
        use core::sync::atomic::{AtomicI64, AtomicU32};
        #[repr(C, align(16))]
        struct PilaHilo([u8; 65536]);
        static mut PILA_4933: PilaHilo = PilaHilo([0; 65536]);
        static HILO_CPU_4933: AtomicI64 = AtomicI64::new(-1);
        static HILO_TID_4933: AtomicU32 = AtomicU32::new(0);
        fn ahora_ms() -> i64 {
            let mut t = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
            let _ = sc::sys_clock_gettime(1, &mut t);
            t.tv_sec * 1000 + t.tv_nsec / 1_000_000
        }
        fn reloj_ms(clk: i32) -> i64 {
            let mut t = sc::Timespec { tv_sec: -1, tv_nsec: 0 };
            let _ = sc::sys_clock_gettime(clk, &mut t);
            t.tv_sec * 1000 + t.tv_nsec / 1_000_000
        }
        fn ms_de(r: &sc::RUsage) -> i64 {
            (r.ru_utime.tv_sec + r.ru_stime.tv_sec) * 1000 + (r.ru_utime.tv_usec + r.ru_stime.tv_usec) / 1000
        }
        // (cpu en ms, maxrss en KiB) o (-1, -1) si getrusage falla.
        fn uso(who: i32) -> (i64, i64) {
            let mut r = sc::RUsage::default();
            if sc::sys_getrusage(who, &mut r) == 0 { (ms_de(&r), r.ru_maxrss) } else { (-1, -1) }
        }
        fn trozo(h: u64) -> u64 {
            let mut h = h;
            for i in 0..20000u64 { h = core::hint::black_box(h.rotate_left(7) ^ i); }
            h
        }
        fn vm_rss_kb() -> i64 {
            let fd = sc::sys_open(b"/proc/self/status\0".as_ptr(), 0) as i32;
            let mut buf = [0u8; 1024];
            let n = if fd >= 0 { sc::sys_read(fd, buf.as_mut_ptr(), buf.len()) } else { -1 };
            if fd >= 0 { let _ = sc::sys_close(fd); }
            if n <= 0 { return -1; }
            let txt = &buf[..n as usize];
            let clave = b"VmRSS:";
            let pos = match txt.windows(clave.len()).position(|w| w == clave) { Some(p) => p + clave.len(), None => return -1 };
            let mut v = 0i64;
            let mut visto = false;
            for &c in &txt[pos..] {
                if c.is_ascii_digit() { v = v * 10 + (c - b'0') as i64; visto = true; } else if visto { break; }
            }
            if visto { v } else { -1 }
        }
        extern "C" fn cuerpo_hilo() -> ! {
            // El hilo calcula hasta llevar 250 ms de CPU PROPIA (CLOCK_THREAD_CPUTIME_ID) y sale
            // con exit(2) de Linux (solo el hilo). Sin println: comparte TLS con el principal.
            let ini = reloj_ms(3);
            let limite = ahora_ms() + 3000;
            let mut h = 3u64;
            let mut hecho = 0i64;
            loop {
                h = trozo(h);
                hecho = reloj_ms(3) - ini;
                if hecho >= 250 || ahora_ms() > limite { break; }
            }
            core::hint::black_box(h);
            HILO_CPU_4933.store(hecho, Ordering::SeqCst);
            unsafe { core::arch::asm!("syscall", in("rax") 60u64, in("rdi") 0u64, options(noreturn)); }
        }
        // (A) calculo puro: utime+stime crecen como el reloj de pared y el reloj CPUTIME no retrocede.
        let w0 = ahora_ms();
        let (u0, _) = uso(0);
        let c0 = reloj_ms(2);
        let mut previo = c0;
        let mut retrocesos = 0;
        let mut h = 1u64;
        while ahora_ms() < w0 + 300 {
            h = trozo(h);
            let c = reloj_ms(2);
            if c < previo { retrocesos += 1; }
            previo = c;
        }
        core::hint::black_box(h);
        let (u1, _) = uso(0);
        let c1 = reloj_ms(2);
        let pared = ahora_ms() - w0;
        let cpu_a = u1 - u0;
        let reloj_a = c1 - c0;
        let ok_a = retrocesos == 0 && cpu_a >= pared / 2 && cpu_a <= pared + 30
            && reloj_a >= pared / 2 && (reloj_a - cpu_a).abs() <= 30;
        // (B) dormir no es CPU.
        let (u2, _) = uso(0);
        let ts = sc::Timespec { tv_sec: 0, tv_nsec: 200_000_000 };
        let _ = sc::sys_nanosleep(&ts, core::ptr::null_mut());
        let (u3, _) = uso(0);
        let cpu_b = u3 - u2;
        let ok_b = u2 >= 0 && cpu_b <= 20;
        // (C) hijo que calcula ~250 ms; wait4 (Linux 61) con rusage.
        let (r0, _) = uso(-1);
        let hijo = sc::sys_fork();
        if hijo == 0 {
            let fin = ahora_ms() + 250;
            let mut h = 2u64;
            while ahora_ms() < fin { h = trozo(h); }
            core::hint::black_box(h);
            sc::sys_exit(0);
        }
        let mut st = 0i32;
        let mut ru = sc::RUsage::default();
        let w: i64;
        unsafe {
            core::arch::asm!("syscall", inout("rax") 61i64 => w, in("rdi") hijo, in("rsi") &mut st as *mut i32 as u64,
                in("rdx") 0u64, in("r10") &mut ru as *mut sc::RUsage as u64, lateout("rcx") _, lateout("r11") _, options(nostack));
        }
        let (r1, _) = uso(-1);
        let cpu_hijo = ms_de(&ru);
        let sube_hijos = r1 - r0;
        let ok_c = w == hijo && cpu_hijo >= 150 && cpu_hijo <= 400 && (sube_hijos - cpu_hijo).abs() <= 20;
        // (D) hilo CLONE_THREAD: CLONE_VM|FS|FILES|SIGHAND|THREAD|SYSVSEM|CHILD_CLEARTID.
        let (s0, _) = uso(0);
        let (t0, _) = uso(1);
        HILO_TID_4933.store(1, Ordering::SeqCst);
        let flags: u64 = 0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000 | 0x200000;
        let cima = unsafe { core::ptr::addr_of_mut!(PILA_4933) as u64 + 65536 };
        let tid: i64;
        unsafe {
            core::arch::asm!(
                "syscall",
                "test rax, rax",
                "jnz 2f",
                "call {f}",
                "ud2",
                "2:",
                f = sym cuerpo_hilo,
                inout("rax") 56i64 => tid,
                in("rdi") flags, in("rsi") cima, in("rdx") 0u64,
                in("r10") HILO_TID_4933.as_ptr() as u64, in("r8") 0u64,
                lateout("rcx") _, lateout("r11") _,
            );
        }
        let mut esperas = 0;
        let diez = sc::Timespec { tv_sec: 0, tv_nsec: 10_000_000 };
        while tid > 0 && HILO_TID_4933.load(Ordering::SeqCst) != 0 && esperas < 600 {
            let _ = sc::sys_nanosleep(&diez, core::ptr::null_mut());
            esperas += 1;
        }
        // Margen para que el nucleo retire la ranura del hilo (su CPU pasa al lider).
        let cincuenta = sc::Timespec { tv_sec: 0, tv_nsec: 50_000_000 };
        let _ = sc::sys_nanosleep(&cincuenta, core::ptr::null_mut());
        let (s1, _) = uso(0);
        let (t1, _) = uso(1);
        let cpu_hilo = HILO_CPU_4933.load(Ordering::SeqCst);
        let del_principal = t1 - t0;
        let de_otros = (s1 - s0) - del_principal;
        let ok_d = tid > 0 && HILO_TID_4933.load(Ordering::SeqCst) == 0 && cpu_hilo >= 250
            && de_otros + 30 >= cpu_hilo && de_otros <= cpu_hilo + 60 && del_principal <= 60;
        // (E) memoria residente: 4 MiB tocados suben VmRSS y el pico sobrevive al munmap.
        let m0 = vm_rss_kb();
        let (_, x0) = uso(0);
        let largo = 4usize << 20;
        let p = sc::sys_mmap(0, largo, 3, 0x22); // MAP_PRIVATE | MAP_ANONYMOUS
        if p > 0 {
            for i in (0..largo).step_by(4096) { unsafe { core::ptr::write_volatile((p as usize + i) as *mut u8, 1); } }
        }
        let m1 = vm_rss_kb();
        let (_, x1) = uso(0);
        let des = if p > 0 { sc::sys_munmap(p as usize, largo) } else { -1 };
        let m2 = vm_rss_kb();
        let (_, x2) = uso(0);
        let ok_e = p > 0 && des == 0 && m0 > 0 && m1 - m0 >= 4000 && m1 - m2 >= 4000
            && x0 > 0 && x1 + 16 >= m1 && x2 >= x1 && x1 % 4 == 0;
        let mut basura = sc::RUsage::default();
        let invalido = sc::sys_getrusage(5, &mut basura);
        if ok_a && ok_b && ok_c && ok_d && ok_e && invalido == -22 {
            println!("[TEST 4933] Contabilidad real de CPU y memoria: {} ms de calculo suman {} ms de CPU (reloj CPUTIME {} ms, sin retrocesos), dormir 200 ms suma {} ms, wait4 da {} ms del hijo y RUSAGE_CHILDREN sube {} ms, el hilo terminado deja {} ms en RUSAGE_SELF ({} ms propios) y tocar 4 MiB sube VmRSS {} kB (maxrss {} kB tras munmap)", pared, cpu_a, reloj_a, cpu_b, cpu_hijo, sube_hijos, de_otros, cpu_hilo, m1 - m0, x2);
        } else {
            println!("[TEST 4933] contabilidad fallida: A(pared={} cpu={} reloj={} retrocesos={}) B(dormido={}) C(w={} hijo={} ms_hijo={} sube={}) D(tid={} ctid={} hilo={} otros={} principal={}) E(p={} munmap={} rss={},{},{} maxrss={},{},{}) who5={}",
                pared, cpu_a, reloj_a, retrocesos, cpu_b, w, hijo, cpu_hijo, sube_hijos, tid, HILO_TID_4933.load(Ordering::SeqCst), cpu_hilo, de_otros, del_principal, p, des, m0, m1, m2, x0, x1, x2, invalido);
        }
    }
}
