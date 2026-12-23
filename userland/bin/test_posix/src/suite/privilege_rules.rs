//! Planificación, montajes, discos NVMe, AF_UNIX, atributos extendidos, Wayland, pty, /dev/recovery y kill con la regla de Linux (TEST 4945 a 4955, 4987, 4988 y 5007 a 5031).
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // [T-103] TEST 4945: planificacion honesta. Portix solo tiene SCHED_OTHER:
    // FIFO/RR/BATCH/IDLE/DEADLINE dan EPERM (antes se aceptaban sin efecto) y
    // una prioridad estatica distinta de 0, EINVAL. sched_setattr aplica el nice
    // de verdad (getpriority lo ve) y sched_getattr lo devuelve (antes, ceros).
    {
        use portix_rt::syscall as sc;
        let p0 = sc::SchedParam { sched_priority: 0 };
        let p10 = sc::SchedParam { sched_priority: 10 };
        let fifo = sc::sys_sched_setscheduler(0, 1, &p10);
        let rr = sc::sys_sched_setscheduler(0, 2, &p10);
        let batch = sc::sys_sched_setscheduler(0, 3, &p0);
        let other_prio = sc::sys_sched_setscheduler(0, 0, &p10);
        let other = sc::sys_sched_setscheduler(0, 0, &p0);
        let before = sc::sys_getpriority(0, 0);
        let mut sa = sc::SchedAttr { size: core::mem::size_of::<sc::SchedAttr>() as u32, sched_policy: 0, sched_flags: 0, sched_nice: 7, sched_priority: 0, sched_runtime: 0, sched_deadline: 0, sched_period: 0 };
        let set7 = sc::sys_sched_setattr(0, &sa, 0);
        let seen = sc::sys_getpriority(0, 0);
        let mut ga = sc::SchedAttr::default();
        let get = sc::sys_sched_getattr(0, &mut ga, core::mem::size_of::<sc::SchedAttr>() as u32, 0);
        sa.sched_policy = 6;
        let dl = sc::sys_sched_setattr(0, &sa, 0);
        let _ = sc::sys_setpriority(0, 0, before);
        let mut iv = sc::Timespec::default();
        let rrq = sc::sys_sched_rr_get_interval(0, &mut iv);
        if fifo == -1 && rr == -1 && batch == -1 && other_prio == -22 && other == 0 && set7 == 0 && seen == 7
            && get == 0 && ga.sched_nice == 7 && ga.sched_policy == 0 && dl == -1 && rrq == 0 && iv.tv_sec == 0 && iv.tv_nsec == 100_000_000 {
            println!("[TEST 4945] planificacion honesta: FIFO/RR/BATCH/DEADLINE dan EPERM; sched_setattr aplica el nice y sched_getattr lo devuelve; cuanto de 100 ms");
        } else {
            println!("[TEST 4945] FAIL: fifo={} rr={} batch={} other_prio={} otro={} set7={} visto={} get={} nice={} pol={} deadline={} rr_q={} {}.{:09}",
                fifo, rr, batch, other_prio, other, set7, seen, get, ga.sched_nice, ga.sched_policy, dl, rrq, iv.tv_sec, iv.tv_nsec);
        }
    }

    // [T-103] TEST 4946: statmount y listmount leen la tabla de montajes real
    // (antes, un montaje inventado y los ids fijos [1, 2]). listmount(0) da
    // tantos montajes como lineas tiene /proc/mounts (desde T-158 /proc y /dev
    // son montajes de la tabla, con su id); hay un solo montaje que es su
    // propio padre (la raiz) y su tipo es el de "/" en /proc/mounts; los hijos
    // de la raiz son los que no cuelgan de otro montaje (/dev/shm cuelga de
    // /dev); la paginacion por param continua donde se dejo; un id que no
    // existe da ENOENT.
    {
        use portix_rt::syscall as sc;
        let mut ids = [0u64; 32];
        let req = sc::MntIdReq { size: core::mem::size_of::<sc::MntIdReq>() as u32, spare: 0, mnt_id: 0, param: 0 };
        let n = sc::sys_listmount(&req, ids.as_mut_ptr(), ids.len(), 0);
        let mounts = portix_rt::fs::read_to_string("/proc/mounts").unwrap_or_default();
        let from_disk = mounts.lines().count();
        let points: Vec<&str> = mounts.lines().filter_map(|l| l.split(' ').nth(1)).collect();
        let anidados = points.iter().filter(|h| points.iter().any(|p| *p != "/" && p != *h
            && h.len() > p.len() && h.starts_with(*p) && h.as_bytes()[p.len()] == b'/')).count() as isize;
        let root_kind = mounts.lines().find(|l| l.split(' ').nth(1) == Some("/")).and_then(|l| l.split(' ').nth(2)).unwrap_or("");
        let root_magic: u64 = match root_kind { "ext2" => 0xEF53, "vfat" => 0x4d44, "ramfs" => 0x01021994, _ => 0 };
        let mut roots = 0; let mut root_id = 0u64; let mut kind = 0u64; let mut bad = 0;
        for &id in ids.iter().take(if n > 0 { n as usize } else { 0 }) {
            let r = sc::MntIdReq { size: core::mem::size_of::<sc::MntIdReq>() as u32, spare: 0, mnt_id: id, param: 0 };
            let mut sm = sc::Statmount::default();
            let rc = sc::sys_statmount(&r, &mut sm, core::mem::size_of::<sc::Statmount>(), 0);
            if rc != 0 || sm.mnt_id != id || sm.mask & 0x7 != 0x7 { bad += 1; continue; }
            if sm.mnt_parent_id == id { roots += 1; root_id = id; kind = sm.fs_type; }
        }
        let rq = sc::MntIdReq { size: core::mem::size_of::<sc::MntIdReq>() as u32, spare: 0, mnt_id: root_id, param: 0 };
        let mut children = [0u64; 32];
        let nh = sc::sys_listmount(&rq, children.as_mut_ptr(), children.len(), 0);
        let rp = sc::MntIdReq { size: core::mem::size_of::<sc::MntIdReq>() as u32, spare: 0, mnt_id: 0, param: ids[0] };
        let mut rest = [0u64; 32];
        let np = sc::sys_listmount(&rp, rest.as_mut_ptr(), rest.len(), 0);
        let rx = sc::MntIdReq { size: core::mem::size_of::<sc::MntIdReq>() as u32, spare: 0, mnt_id: 0xFFFF_FFF0, param: 0 };
        let mut sx = sc::Statmount::default();
        let nx = sc::sys_statmount(&rx, &mut sx, core::mem::size_of::<sc::Statmount>(), 0);
        if n >= 2 && n as usize == from_disk && bad == 0 && roots == 1 && root_magic != 0 && kind == root_magic
            && nh as isize == n as isize - 1 - anidados && np == n - 1 && rest[0] == ids[1] && nx == -2 {
            println!("[TEST 4946] statmount y listmount reales: {} montajes como en /proc/mounts, una raiz de tipo {} y sus {} hijos; paginacion y ENOENT", n, root_kind, nh);
        } else {
            println!("[TEST 4946] FAIL: n={} de_disk={} anidados={} malos={} raices={} tipo={:#x} root_en_proc={} hijos={} paginados={} id_false={}", n, from_disk, anidados, bad, roots, kind, root_kind, nh, np, nx);
        }
    }

    // [T-158] TEST 4987: mountinfo y statmount/listmount son la misma tabla.
    // Cada linea de /proc/self/mountinfo (ID PADRE MAJ:MIN RAIZ PUNTO ... -
    // TIPO ...) tiene en statmount(ID) el mismo id, el mismo padre y la magia
    // de su tipo; el conjunto de ids de mountinfo es el de listmount(0); cada
    // montaje que no es la raiz sale en listmount(PADRE); /proc (proc) y /dev
    // (devtmpfs) estan con id propio y /dev/shm cuelga de /dev; /proc/mounts
    // tiene los mismos puntos en el mismo orden. Antes mountinfo se inventaba
    // los ids (20, 21...) y daba 0 a /proc y /dev.
    {
        use portix_rt::syscall as sc;
        let info = portix_rt::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        let mounts = portix_rt::fs::read_to_string("/proc/mounts").unwrap_or_default();
        let mut ids = [0u64; 32];
        let req = sc::MntIdReq { size: core::mem::size_of::<sc::MntIdReq>() as u32, spare: 0, mnt_id: 0, param: 0 };
        let n = sc::sys_listmount(&req, ids.as_mut_ptr(), ids.len(), 0);
        let list: &[u64] = if n > 0 { &ids[..n as usize] } else { &[] };
        // fallos: bit 0 linea mal formada, 1 statmount falla o id distinto,
        // 2 padre distinto, 3 tipo distinto, 4 id que listmount(0) no da,
        // 5 id repetido, 6 no sale en listmount(padre), 7 conjuntos distintos,
        // 8 falta /proc proc, 9 falta /dev devtmpfs, 10 /dev/shm no cuelga de
        // /dev, 11 /proc/mounts con otros puntos u otro orden.
        let mut failures = 0u32;
        let mut seen_count: Vec<u64> = Vec::new();
        let mut points: Vec<(String, u64, u64)> = Vec::new();
        for l in info.lines() {
            let c: Vec<&str> = l.split(' ').collect();
            let dash = c.iter().position(|x| *x == "-");
            let (Some(g), true) = (dash, c.len() >= 7) else { failures |= 1; continue; };
            let (Ok(id), Ok(parent)) = (c[0].parse::<u64>(), c[1].parse::<u64>()) else { failures |= 1; continue; };
            let kind = c.get(g + 1).copied().unwrap_or("");
            let magic: u64 = match kind { "ext2" => 0xEF53, "vfat" => 0x4d44, "ramfs" | "devtmpfs" => 0x01021994, "proc" => 0x9fa0, _ => 0 };
            let r = sc::MntIdReq { size: core::mem::size_of::<sc::MntIdReq>() as u32, spare: 0, mnt_id: id, param: 0 };
            let mut sm = sc::Statmount::default();
            let rc = sc::sys_statmount(&r, &mut sm, core::mem::size_of::<sc::Statmount>(), 0);
            if rc != 0 || sm.mnt_id != id { failures |= 1 << 1; }
            else {
                if sm.mnt_parent_id != parent { failures |= 1 << 2; }
                if magic == 0 || sm.fs_type != magic { failures |= 1 << 3; }
            }
            if !list.contains(&id) { failures |= 1 << 4; }
            if seen_count.contains(&id) { failures |= 1 << 5; }
            seen_count.push(id);
            if parent != id {
                let rq = sc::MntIdReq { size: core::mem::size_of::<sc::MntIdReq>() as u32, spare: 0, mnt_id: parent, param: 0 };
                let mut children = [0u64; 32];
                let nh = sc::sys_listmount(&rq, children.as_mut_ptr(), children.len(), 0);
                if nh <= 0 || !children[..nh as usize].contains(&id) { failures |= 1 << 6; }
            }
            points.push((alloc::format!("{} {}", c[4], kind), id, parent));
        }
        if seen_count.len() != list.len() || list.iter().any(|i| !seen_count.contains(i)) { failures |= 1 << 7; }
        let find = |pt: &str| points.iter().find(|(p, _, _)| p.split(' ').next() == Some(pt)).cloned();
        let proc_ = find("/proc"); let dev = find("/dev"); let shm = find("/dev/shm");
        if !matches!(&proc_, Some((p, _, _)) if p == "/proc proc") { failures |= 1 << 8; }
        if !matches!(&dev, Some((p, _, _)) if p == "/dev devtmpfs") { failures |= 1 << 9; }
        if let (Some((_, _, pshm)), Some((_, idev, _))) = (&shm, &dev) { if pshm != idev { failures |= 1 << 10; } }
        else if shm.is_some() { failures |= 1 << 10; }
        let from_mounts: Vec<&str> = mounts.lines().filter_map(|l| l.split(' ').nth(1)).collect();
        let from_info: Vec<&str> = points.iter().filter_map(|(p, _, _)| p.split(' ').next()).collect();
        if from_mounts != from_info { failures |= 1 << 11; }
        if failures == 0 && points.len() >= 4 && n as usize == points.len() {
            println!("[TEST 4987] mountinfo y statmount/listmount cuentan los mismos {} montajes con los mismos ids y padres, /proc y /dev incluidos", points.len());
            for l in info.lines() { println!("[TEST 4987]   mountinfo: {}", l); }
        } else {
            println!("[TEST 4987] FAIL: fallos={:#x} lineas={} listmount={} (bits: 0 linea mal formada, 1 statmount, 2 padre, 3 tipo, 4 id ausente de listmount, 5 repetido, 6 listmount(padre), 7 conjuntos, 8 /proc, 9 /dev, 10 /dev/shm, 11 /proc/mounts)", failures, points.len(), n);
            for l in info.lines() { println!("[TEST 4987]   mountinfo: {}", l); }
            println!("[TEST 4987]   listmount: {:?}", list);
        }
    }

    // [T-181] TEST 4988: portix-wl anuncia zxdg_decoration_manager_v1 y
    // decora en el servidor. Un cliente Wayland escrito a mano (sin libwayland)
    // contra `portix-wl --serve --once`: el global esta en el registro; tras
    // get_toplevel_decoration + set_mode(server_side) y el primer commit, el
    // configure de la decoracion (modo 2) llega antes del xdg_surface.configure
    // que lo confirma; tras ack_configure, set_mode(client_side) y unset_mode
    // reciben otra vez server_side con un serial nuevo (el WM dibuja la barra
    // de toda ventana; las que se decoran solas sin negociar son T-182). Antes
    // el global no existia y Qt6 dibujaba su barra dentro de la del WM.
    {
        match t181_probe_decoration() {
            Ok(r) => println!("[TEST 4988] portix-wl decora en el servidor: zxdg_decoration_manager_v1 anunciado, configure(server_side) antes de xdg_surface.configure y otra vez tras set_mode(client_side) y unset_mode ({})", r),
            Err(e) => println!("[TEST 4988] FAIL: {}", e),
        }
    }

    // [T-103] TEST 4947: un solo nombre de dominio. uname y getdomainname
    // leen la misma fuente (antes uname decia localdomain y getdomainname
    // portix.local); si no cabe con su NUL, EINVAL.
    {
        use portix_rt::syscall as sc;
        let mut u = sc::UtsName::default();
        let ru = sc::sys_uname(&mut u);
        let mut d = [0u8; 65];
        let rd = sc::sys_getdomainname(d.as_mut_ptr(), d.len());
        let lu = u.domainname.iter().position(|&b| b == 0).unwrap_or(0);
        let ld = d.iter().position(|&b| b == 0).unwrap_or(0);
        let mut short_read = [0u8; 65];
        let rc = sc::sys_getdomainname(short_read.as_mut_ptr(), lu);
        if ru == 0 && rd == 0 && lu > 0 && lu == ld && u.domainname[..lu] == d[..ld] && rc == -22 {
            println!("[TEST 4947] un solo nombre de dominio: uname y getdomainname coinciden; sin sitio para el NUL, EINVAL");
        } else {
            println!("[TEST 4947] FAIL: uname={} getdomainname={} lu={} ld={} corto={}", ru, rd, lu, ld, rc);
        }
    }

    // [T-159, RFC-0025] TEST 4948 y 4949: ptrace, pidfd_getfd y kcmp con
    // credenciales. Antes cualquier proceso podia ATTACH/PEEK/POKE/GETREGS/
    // SETREGS/CONT/KILL sobre cualquier pid, copiar descriptores ajenos con
    // pidfd_getfd y comparar objetos ajenos con kcmp. Ahora (modo 1 de Yama, fijo):
    // root, o un descendiente propio con las mismas credenciales, o quien lo
    // autorizo con PR_SET_PTRACER. kcmp sigue la regla de lectura (mismo uid o
    // root, sin exigir descendencia). Montaje: tres victimas que no descienden
    // de la sonda (una de root, una de uid 1001 y otra de uid 1001 que autoriza
    // a la sonda con PR_SET_PTRACER) y la sonda de uid 1001 con su propio hijo.
    {
        use portix_rt::syscall as sc;
        let mark: u64 = 0x4948_1111;
        let dir = &mark as *const u64 as usize;
        let mut block_pipe = [-1i32; 2];
        let mut ready = [-1i32; 2];
        let mut order = [-1i32; 2];
        let _ = sc::sys_pipe(block_pipe.as_mut_ptr());
        let _ = sc::sys_pipe(ready.as_mut_ptr());
        let _ = sc::sys_pipe(order.as_mut_ptr());
        // Una victima se queda leyendo una tuberia que nadie escribe; sale con el
        // fin de fichero (si el padre cierra sin matarla, no queda girando).
        fn wait(fd: i32) -> ! {
            let mut b = [0u8; 1];
            loop { if portix_rt::syscall::sys_read(fd, b.as_mut_ptr(), 1) == 0 { portix_rt::syscall::sys_exit(0); } }
        }
        let probe = sc::sys_fork();
        if probe == 0 {
            // Los tres uid (real, efectivo y guardado): `setuid` nativo deja el
            // guardado en 0 y la regla de ptrace lo compara.
            let _ = portix_rt::setresuid(1001, 1001, 1001);
            let mut pids = [0u8; 24];
            let mut got = 0usize;
            while got < 24 {
                let n = sc::sys_read(order[0], pids[got..].as_mut_ptr(), 24 - got);
                if n <= 0 { sc::sys_exit(255); }
                got += n as usize;
            }
            let pid_of = |i: usize| u64::from_le_bytes([pids[i*8], pids[i*8+1], pids[i*8+2], pids[i*8+3], pids[i*8+4], pids[i*8+5], pids[i*8+6], pids[i*8+7]]) as i64;
            let (v_root, v_1001, v_ptracer) = (pid_of(0), pid_of(1), pid_of(2));
            let foreign = |t: i64| -> [i64; 7] {
                let mut regs = sc::UserRegs::default();
                let mut v: u64 = 0;
                [sc::sys_ptrace(sc::PTRACE_ATTACH, t, 0, 0),
                 sc::sys_ptrace(sc::PTRACE_PEEKDATA, t, dir, &mut v as *mut u64 as usize),
                 sc::sys_ptrace(sc::PTRACE_POKEDATA, t, dir, 0xDEAD),
                 sc::sys_ptrace(sc::PTRACE_GETREGS, t, 0, &mut regs as *mut _ as usize),
                 sc::sys_ptrace(sc::PTRACE_SETREGS, t, 0, &regs as *const _ as usize),
                 sc::sys_ptrace(sc::PTRACE_CONT, t, 0, 0),
                 sc::sys_ptrace(sc::PTRACE_KILL, t, 0, 0)]
            };
            // pidfd_getfd y kcmp ANTES de los KILL (si la llamada estaba abierta, el KILL mataba a la victima).
            let getfd = |t: i64| -> i64 {
                let pfd = sc::sys_pidfd_open(t as i32, 0);
                if pfd < 0 { return pfd; }
                let r = sc::sys_pidfd_getfd(pfd as i32, block_pipe[0], 0) as i64;
                if r >= 0 { let _ = sc::sys_close(r as i32); }
                let _ = sc::sys_close(pfd as i32);
                r
            };
            let yo = portix_rt::getpid() as i64;
            let gf_root = getfd(v_root);
            let gf_1001 = getfd(v_1001);
            let kc_root = sc::sys_kcmp(yo, v_root, sc::KCMP_VM, 0, 0);
            let kc_1001 = sc::sys_kcmp(yo, v_1001, sc::KCMP_VM, 0, 0);
            // La victima que autorizo a la sonda: lectura y registros, sin matarla.
            let mut v: u64 = 0;
            let mut regs = sc::UserRegs::default();
            let pt_peek = sc::sys_ptrace(sc::PTRACE_PEEKDATA, v_ptracer, dir, &mut v as *mut u64 as usize);
            let pt_regs = sc::sys_ptrace(sc::PTRACE_GETREGS, v_ptracer, 0, &mut regs as *mut _ as usize);
            let pt_ok = pt_peek == 0 && v == 0x4948_1111 && pt_regs == 0;
            let r_root = foreign(v_root);
            let r_1001 = foreign(v_1001);
            // El hijo propio de la sonda: todo funciona.
            let child = sc::sys_fork();
            if child == 0 { let _ = sc::sys_kill(portix_rt::getpid() as i32, 19); wait(block_pipe[0]); }
            let h = child as i64;
            // Como un depurador: los registros se tocan con el hijo detenido (SIGSTOP).
            let mut st_stopped = 0i32;
            let _ = sc::sys_waitpid(child as i32, &mut st_stopped, 2); // WUNTRACED
            let mut vh: u64 = 0;
            let mut rh = sc::UserRegs::default();
            let at = sc::sys_ptrace(sc::PTRACE_ATTACH, h, 0, 0);
            let pk = sc::sys_ptrace(sc::PTRACE_PEEKDATA, h, dir, &mut vh as *mut u64 as usize);
            let read_before = vh;
            let po = sc::sys_ptrace(sc::PTRACE_POKEDATA, h, dir, 0x4948_2222);
            let pk2 = sc::sys_ptrace(sc::PTRACE_PEEKDATA, h, dir, &mut vh as *mut u64 as usize);
            let gr = sc::sys_ptrace(sc::PTRACE_GETREGS, h, 0, &mut rh as *mut _ as usize);
            let sr = sc::sys_ptrace(sc::PTRACE_SETREGS, h, 0, &rh as *const _ as usize);
            let co = sc::sys_ptrace(sc::PTRACE_CONT, h, 0, 0);
            let gf_child = getfd(h);
            let kc_child = sc::sys_kcmp(yo, h, sc::KCMP_VM, 0, 0);
            let ki = sc::sys_ptrace(sc::PTRACE_KILL, h, 0, 0);
            let mut st = 0i32;
            let _ = sc::sys_waitpid(child as i32, &mut st, 0);
            let own_ok = at == 0 && pk == 0 && read_before == 0x4948_1111 && po == 0 && pk2 == 0 && vh == 0x4948_2222
                && gr == 0 && sr == 0 && co == 0 && ki == 0;
            println!("[T4948-PROBE] uid=1001 victima root={:?} victima 1001={:?} autorizada: peek={} regs={} hijo: attach={} peek={} poke={} peek2={} getregs={} setregs={} cont={} kill={} pidfd_getfd: root={} 1001={} hijo={} kcmp: root={} 1001={} hijo={}",
                r_root, r_1001, pt_peek, pt_regs, at, pk, po, pk2, gr, sr, co, ki, gf_root, gf_1001, gf_child, kc_root, kc_1001, kc_child);
            let mut failures = 0i32;
            if r_root.iter().any(|&r| r != -1) { failures |= 1; }
            if r_1001.iter().any(|&r| r != -1) { failures |= 2; }
            if !own_ok { failures |= 4; }
            if !pt_ok { failures |= 8; }
            if gf_root != -1 || gf_1001 != -1 { failures |= 16; }
            if gf_child < 0 { failures |= 32; }
            if kc_root != -1 { failures |= 64; }
            if kc_1001 != 1 || kc_child != 1 { failures |= 128; }
            sc::sys_exit(failures);
        }
        let v_root = sc::sys_fork();
        if v_root == 0 { wait(block_pipe[0]); }
        let v_1001 = sc::sys_fork();
        if v_1001 == 0 { let _ = portix_rt::setresuid(1001, 1001, 1001); let _ = sc::sys_write(ready[1], [0u8].as_ptr(), 1); wait(block_pipe[0]); }
        let v_ptracer = sc::sys_fork();
        if v_ptracer == 0 {
            let _ = portix_rt::setresuid(1001, 1001, 1001);
            // Un pid que no existe da EINVAL; el de la sonda, 0.
            let nonexistent = sc::sys_prctl(sc::PR_SET_PTRACER, 999_999, 0, 0, 0);
            let authorizes = sc::sys_prctl(sc::PR_SET_PTRACER, probe as u64, 0, 0, 0);
            let b = [((nonexistent != -22) as u8) | (((authorizes != 0) as u8) << 1)];
            let _ = sc::sys_write(ready[1], b.as_ptr(), 1);
            wait(block_pipe[0]);
        }
        // Las dos victimas de uid 1001 avisan cuando ya bajaron de uid.
        let mut notices = [0xFFu8; 2];
        let _ = sc::sys_read(ready[0], notices[..1].as_mut_ptr(), 1);
        let _ = sc::sys_read(ready[0], notices[1..].as_mut_ptr(), 1);
        let prctl_failures = notices[0] | notices[1];
        // Root sigue pudiendo leer a una victima ajena.
        let mut v: u64 = 0;
        let root_peek = sc::sys_ptrace(sc::PTRACE_PEEKDATA, v_1001, dir, &mut v as *mut u64 as usize);
        let root_ok = root_peek == 0 && v == 0x4948_1111;
        let mut pids = [0u8; 24];
        pids[0..8].copy_from_slice(&(v_root as u64).to_le_bytes());
        pids[8..16].copy_from_slice(&(v_1001 as u64).to_le_bytes());
        pids[16..24].copy_from_slice(&(v_ptracer as u64).to_le_bytes());
        let _ = sc::sys_write(order[1], pids.as_ptr(), 24);
        let mut st = -1i32;
        if probe > 0 { let _ = sc::sys_waitpid(probe as i32, &mut st, 0); }
        let failures = if probe > 0 && st >= 0 && st & 0x7f == 0 { (st >> 8) & 0xff } else { -1 };
        for &p in [v_root, v_1001, v_ptracer].iter() {
            if p > 0 { let _ = sc::sys_kill(p as i32, 9); let mut s = 0i32; let _ = sc::sys_waitpid(p as i32, &mut s, 0); }
        }
        for fd in block_pipe.iter().chain(ready.iter()).chain(order.iter()) { let _ = sc::sys_close(*fd); }
        if failures >= 0 && failures & 0x0f == 0 && prctl_failures == 0 && root_ok {
            println!("[TEST 4948] ptrace con credenciales: uid 1001 recibe EPERM en ATTACH, PEEK, POKE, GETREGS, SETREGS, CONT y KILL sobre un proceso de root y sobre uno propio que no desciende de el; su hijo y quien lo autoriza con PR_SET_PTRACER siguen depurables; root tambien");
        } else {
            println!("[TEST 4948] FAIL: failures_probe={} (1 victima root, 2 victima 1001, 4 hijo propio, 8 autorizada) prctl_failures={} (1 pid inexistente aceptado, 2 PR_SET_PTRACER rechazado) root_peek={} valor={:#x}", failures, prctl_failures, root_peek, v);
        }
        if failures >= 0 && failures & 0xf0 == 0 {
            println!("[TEST 4949] pidfd_getfd y kcmp con credenciales: pidfd_getfd sobre un proceso de root o ajeno da EPERM y sobre el hijo propio funciona; kcmp da EPERM con root y 1 con el mismo uid");
        } else {
            println!("[TEST 4949] FAIL: failures_probe={} (16 pidfd_getfd ajeno, 32 pidfd_getfd del hijo, 64 kcmp con root, 128 kcmp del mismo uid)", failures);
        }
    }

    // [T-160, RFC-0025] TEST 4950: POKE escribe en una copia privada del
    // objetivo. Antes `ptrace(POKE)` escribia en el marco fisico: tras un fork,
    // la pagina de datos compartida con COW y la de codigo (de solo lectura y
    // compartida) cambiaban tambien en el padre. Ahora el hijo recibe su copia
    // (el codigo sigue sin permiso de escritura, como FOLL_FORCE en Linux) y el
    // padre no ve nada.
    {
        use portix_rt::syscall as sc;
        #[inline(never)]
        extern "C" fn t4950_code() -> u64 { core::hint::black_box(0x4950) }
        let code = t4950_code as usize;
        let data = alloc::vec![0x90u8; 8192];
        let dir = data.as_ptr() as usize + 4096;
        let data_word = unsafe { core::ptr::read_volatile(dir as *const u64) };
        let code_word = unsafe { core::ptr::read_volatile(code as *const u64) };
        let new_data = (data_word & !0xFF) | 0xCC;
        let new_code = (code_word & !0xFF) | 0xCC;
        let mut pipe_fds = [-1i32; 2];
        let _ = sc::sys_pipe(pipe_fds.as_mut_ptr());
        let h = sc::sys_fork();
        if h == 0 {
            let _ = sc::sys_close(pipe_fds[1]);
            let mut b = [0u8; 1];
            let _ = sc::sys_read(pipe_fds[0], b.as_mut_ptr(), 1);
            // El hijo ve lo que se le escribio.
            let d = unsafe { core::ptr::read_volatile(dir as *const u64) };
            let c = unsafe { core::ptr::read_volatile(code as *const u64) };
            let mut f = 0i32;
            if d != new_data { f |= 1; }
            if c != new_code { f |= 2; }
            sc::sys_exit(f);
        }
        let _ = sc::sys_close(pipe_fds[0]);
        let po_d = sc::sys_ptrace(sc::PTRACE_POKEDATA, h, dir, new_data as usize);
        let po_c = sc::sys_ptrace(sc::PTRACE_POKETEXT, h, code, new_code as usize);
        let (mut vd, mut vc) = (0u64, 0u64);
        let pk_d = sc::sys_ptrace(sc::PTRACE_PEEKDATA, h, dir, &mut vd as *mut u64 as usize);
        let pk_c = sc::sys_ptrace(sc::PTRACE_PEEKTEXT, h, code, &mut vc as *mut u64 as usize);
        let parent_d = unsafe { core::ptr::read_volatile(dir as *const u64) };
        let parent_c = unsafe { core::ptr::read_volatile(code as *const u64) };
        let _ = sc::sys_close(pipe_fds[1]);
        let mut st = -1i32;
        if h > 0 { let _ = sc::sys_waitpid(h as i32, &mut st, 0); }
        let child = if h > 0 && st >= 0 && st & 0x7f == 0 { (st >> 8) & 0xff } else { -1 };
        let ok = po_d == 0 && po_c == 0 && pk_d == 0 && pk_c == 0 && vd == new_data && vc == new_code
            && parent_d == data_word && parent_c == code_word && child == 0;
        if ok {
            println!("[TEST 4950] POKE en una copia privada: tras un fork, el hijo ve el 0xCC en su pagina de datos COW y en su codigo de solo lectura; el padre conserva los dos bytes");
        } else {
            println!("[TEST 4950] FAIL: poke datos={} codigo={} peek datos={} ({:#x}) codigo={} ({:#x}) padre datos={:#x} (era {:#x}) codigo={:#x} (era {:#x}) hijo={} (1 datos, 2 codigo)",
                po_d, po_c, pk_d, vd, pk_c, vc, parent_d, data_word, parent_c, code_word, child);
        }
    }

    // [T-161, RFC-0025] Montar y desmontar es de root. Las 2977, 2980, 2982 y
    // 2984 estaban despues de la TEST 25, donde test_posix ya es uid 1001: solo
    // pasaban porque mount/umount2 no comprobaban quien llama. Se mueven aqui,
    // con root, junto a la 4951 (uid 1001) y la 4952 (tipos desconocidos).

    // 2977. Dynamic RamFS Mount to /mnt
    {
        let dev = b"none\0";
        let dir = b"/mnt\0";
        let fst = b"ramfs\0";
        let r = portix_rt::syscall::sys_mount(dev.as_ptr(), dir.as_ptr(), fst.as_ptr(), 0, 0);
        if r == 0 {
            println!("[TEST 2977] dynamic ramfs mount to /mnt verified");
        } else {
            println!("[TEST 2977] mount /mnt failed: r={}", r);
        }
    }

    // 2980. Unmount Syscall (sys_umount2, Syscall 166) Execution
    {
        let dir = b"/mnt\0";
        let r = portix_rt::syscall::sys_umount2(dir.as_ptr(), 0);
        if r == 0 {
            println!("[TEST 2980] unmount syscall (sys_umount2, syscall 166) execution verified");
        } else {
            println!("[TEST 2980] umount /mnt failed: r={}", r);
        }
    }

    // 2982. Root Mount Protection (-EBUSY on '/')
    {
        let root = b"/\0";
        let r = portix_rt::syscall::sys_umount2(root.as_ptr(), 0);
        if r == -16 { // -EBUSY
            println!("[TEST 2982] root mount protection (-ebusy on '/') verified");
        } else {
            println!("[TEST 2982] root umount failed: r={}", r);
        }
    }

    // 2984. Unsupported Filesystem Type Handling: Linux sin el modulo ntfs da
    // ENODEV. Antes se montaba un ramfs en su lugar (y la prueba aceptaba 0).
    {
        let dev = b"none\0";
        let dir = b"/media\0";
        let fst = b"ntfs\0";
        let r = portix_rt::syscall::sys_mount(dev.as_ptr(), dir.as_ptr(), fst.as_ptr(), 0, 0);
        if r == 0 { let _ = portix_rt::syscall::sys_umount2(dir.as_ptr(), 0); }
        if r == -19 { // -ENODEV
            println!("[TEST 2984] unsupported filesystem type (ntfs) rejected with -ENODEV (-19)");
        } else {
            println!("[TEST 2984] mount unsupported failed: r={} (se esperaba -19)", r);
        }
    }

    // [T-161, RFC-0025] TEST 4951: como uid 1001, mount y umount2 dan EPERM y
    // la tabla de montajes no cambia. Antes cualquier usuario montaba encima de
    // cualquier directorio y desmontaba lo de root.
    {
        use portix_rt::syscall as sc;
        let read = || portix_rt::fs::read_to_string("/proc/mounts").unwrap_or_default();
        let initial = read();
        let base = sc::sys_mount(b"none\0".as_ptr(), b"/mnt/t4951\0".as_ptr(), b"ramfs\0".as_ptr(), 0, 0);
        let with_base = read();
        let h = sc::sys_fork();
        if h == 0 {
            let _ = portix_rt::setresuid(1001, 1001, 1001);
            let m = sc::sys_mount(b"none\0".as_ptr(), b"/mnt/t4951b\0".as_ptr(), b"ramfs\0".as_ptr(), 0, 0);
            let u = sc::sys_umount2(b"/mnt/t4951\0".as_ptr(), 0);
            let u_root = sc::sys_umount2(b"/\0".as_ptr(), 0);
            let m_odd = sc::sys_mount(b"none\0".as_ptr(), b"/mnt/t4951b\0".as_ptr(), b"inventadofs\0".as_ptr(), 0, 0);
            println!("[T4951-PROBE] uid=1001 mount={} umount2={} umount2(/)={} mount(tipo inventado)={}", m, u, u_root, m_odd);
            let mut f = 0i32;
            if m != -1 { f |= 1; }
            if u != -1 { f |= 2; }
            if u_root != -1 { f |= 4; }
            if m_odd != -1 { f |= 8; }
            sc::sys_exit(f);
        }
        let mut st = -1i32;
        if h > 0 { let _ = sc::sys_waitpid(h as i32, &mut st, 0); }
        let failures = if h > 0 && st >= 0 && st & 0x7f == 0 { (st >> 8) & 0xff } else { -1 };
        let after_probe = read();
        // Limpieza: antes del arreglo la sonda montaba y desmontaba de verdad.
        for _ in 0..2 { let _ = sc::sys_umount2(b"/mnt/t4951b\0".as_ptr(), 0); }
        let end = sc::sys_umount2(b"/mnt/t4951\0".as_ptr(), 0);
        let final_ = read();
        let table_same = after_probe == with_base;
        if base == 0 && failures == 0 && table_same && end == 0 && final_ == initial && with_base != initial {
            println!("[TEST 4951] montar es de root: como uid 1001, mount y umount2 (tambien sobre /) dan EPERM y /proc/mounts no cambia");
        } else {
            println!("[TEST 4951] FAIL: base={} failures_probe={} (1 mount, 2 umount2, 4 umount2 de /, 8 mount con tipo inventado) table_equal={} fin={} final_equal={}",
                base, failures, table_same, end, final_ == initial);
        }
    }

    // [T-161, RFC-0025] TEST 4952: con root, un tipo de sistema de ficheros que
    // no existe da ENODEV (tambien el vacio) y sin tipo, EINVAL, como Linux; la
    // tabla no cambia. Antes cualquier nombre montaba un ramfs.
    {
        use portix_rt::syscall as sc;
        let read = || portix_rt::fs::read_to_string("/proc/mounts").unwrap_or_default();
        let dir = b"/mnt/t4952\0";
        let before = read();
        let invented = sc::sys_mount(b"none\0".as_ptr(), dir.as_ptr(), b"portixfs_invented\0".as_ptr(), 0, 0);
        let empty = sc::sys_mount(b"none\0".as_ptr(), dir.as_ptr(), b"\0".as_ptr(), 0, 0);
        let null = sc::sys_mount(b"none\0".as_ptr(), dir.as_ptr(), core::ptr::null(), 0, 0);
        let after = read();
        // Limpieza: antes del arreglo cada llamada montaba un ramfs.
        for _ in 0..3 { let _ = sc::sys_umount2(dir.as_ptr(), 0); }
        // Un tipo real sigue montando.
        let real = sc::sys_mount(b"none\0".as_ptr(), dir.as_ptr(), b"tmpfs\0".as_ptr(), 0, 0);
        let desm = sc::sys_umount2(dir.as_ptr(), 0);
        if invented == -19 && empty == -19 && null == -22 && after == before && real == 0 && desm == 0 {
            println!("[TEST 4952] tipo de sistema de ficheros desconocido: ENODEV (tambien el vacio), sin tipo EINVAL, la tabla no cambia; tmpfs sigue montando");
        } else {
            println!("[TEST 4952] FAIL: inventado={} vacio={} (se esperaba -19) nulo={} (se esperaba -22) table_equal={} tmpfs={} umount2={}",
                invented, empty, null, after == before, real, desm);
        }
    }

    // [T-090] TEST 5007 a 5011: mount(2) monta de verdad el dispositivo
    // pedido. Aqui, con las demas de montaje: montar es de root y mas adelante
    // el proceso deja de serlo (TEST 109).
    match t090_nodes() {
        Ok(r) => println!("[TEST 5007] los nodos de bloque salen del registro de discos y de la MBR: {}", r),
        Err(e) => println!("[TEST 5007] FAIL:{}", e),
    }
    match t090_mount_test() {
        Ok(r) => println!("[TEST 5008] mount monta la ext2 de la particion pedida y umount2 la vuelca y la suelta: {}", r),
        Err(e) => println!("[TEST 5008] FAIL:{}", e),
    }
    match t090_errors() {
        Ok(r) => println!("[TEST 5009] cada error de mount con su errno y su motivo, sin entrada vacia: {}", r),
        Err(e) => println!("[TEST 5009] FAIL:{}", e),
    }
    match t090_read_only() {
        Ok(r) => println!("[TEST 5010] MS_RDONLY no escribe nada y una ro_compat desconocida monta de solo lectura: {}", r),
        Err(e) => println!("[TEST 5010] FAIL:{}", e),
    }
    match t090_busy() {
        Ok(r) => println!("[TEST 5011] un volumen se monta una vez y umount2 ocupado da EBUSY nombrando el PID: {}", r),
        Err(e) => println!("[TEST 5011] FAIL:{}", e),
    }
    // [T-209] TEST 5012 y 5013: cada namespace NVMe es un disco (nodos,
    // diskstats, mount), tambien uno de 4 KiB con una ext2 de 1 KiB. Aqui,
    // con las de montaje: montar es de root.
    match t209_nodes() {
        Ok(r) => println!("[TEST 5012] los namespaces NVMe son discos con nodos nvme<c>n<n>, menores fijos y diskstats: {}", r),
        Err(e) => println!("[TEST 5012] FAIL:{}", e),
    }
    match t209_4k() {
        Ok(r) => println!("[TEST 5013] una ext2 de 1 KiB monta y escribe en un namespace NVMe de 4 KiB: {}", r),
        Err(e) => println!("[TEST 5013] FAIL:{}", e),
    }
    // [T-105, lote 5] TEST 3031: el namespace 3 del NVMe es un disco GPT
    // (MBR protectora, entradas 1 y 5): nodos, menores y limites exactos.
    match t105_gpt_partitions() {
        Ok(r) => println!("[TEST 3031] gpt con mbr protectora: nvme0n3p1 y nvme0n3p5 salen de las entradas 1 y 5: {}", r),
        Err(e) => println!("[TEST 3031] FAIL:{}", e),
    }
    // [T-223, RFC-0014] TEST 5014 y 5015: bind de AF_UNIX crea el nodo como
    // Linux (ruta relativa al cwd, EADDRINUSE con la ruta ocupada, EACCES sin
    // escritura en el directorio, modo con umask, error si el nodo no se crea),
    // como root y como uid 1001. [T-188] TEST 5016: bind de TCP y UDP da
    // EADDRINUSE con el puerto ocupado y SO_REUSEADDR se guarda de verdad.
    match t223_root() {
        Ok(r) => println!("[TEST 5014] bind de AF_UNIX como Linux: {}", r),
        Err(e) => println!("[TEST 5014] FAIL:{}", e),
    }
    {
        t223_setup_1001();
        let f = t187_as(1001, 1001, t223_probe_1001);
        t223_cleanup_1001();
        if f == 0 {
            println!("[TEST 5015] bind de AF_UNIX sin privilegios: EACCES en un directorio de root sin dejar nodo, el nodo de /tmp es suyo con 0777 & ~umask, EADDRINUSE (no EACCES) sobre un fichero de root en ese directorio, ruta relativa al cwd");
        } else {
            println!("[TEST 5015] FAIL: f={:#x} (bits: 0 EACCES o nodo en el directorio de root, 1 nodo de /tmp sin el dueno o el modo, 2 sin EADDRINUSE sobre el fichero de root, 3 ruta relativa, 4+ sin montaje)", f);
        }
    }
    match t188_ports() {
        Ok(r) => println!("[TEST 5016] bind de TCP y UDP con EADDRINUSE y SO_REUSEADDR como Linux: {}", r),
        Err(e) => println!("[TEST 5016] FAIL:{}", e),
    }
    // [T-180, RFC-0014] TEST 5017: chdir a una ruta que no existe da ENOENT y a
    // un fichero (o a través de uno) ENOTDIR; la ruta vacía da ENOENT en todas
    // las llamadas que buscan una ruta, como Linux.
    match t180_errno() {
        Ok(r) => println!("[TEST 5017] chdir y la ruta vacia con el errno de Linux: {}", r),
        Err(e) => println!("[TEST 5017] FAIL:{}", e),
    }
    // [T-170, RFC-0025] TEST 5019: atributos extendidos por inodo con la regla
    // de Linux. Antes la clave era un hash de la ruta (o el numero de fd) y no
    // se miraba ningun permiso: uid 1001 ponia trusted.* en ficheros de root.
    match t170_xattr_by_inode() {
        Ok(r) => println!("[TEST 5019] atributos extendidos por inodo con la regla de Linux: {}", r),
        Err(e) => println!("[TEST 5019] FAIL: {}", e),
    }
    // [T-206, RFC-0014] TEST 5020: la linea del VFS de /proc/certification
    // cuenta los montajes de mountinfo y nombra el tipo de su raiz. Antes
    // contaba un «/ fat32» fijo y no podia fallar.
    match t206_certification_matches_mountinfo() {
        Ok(r) => println!("[TEST 5020] la autocomprobacion del VFS coincide con mountinfo: {}", r),
        Err(e) => println!("[TEST 5020] FAIL: {}", e),
    }
    // [T-208, RFC-0014] TEST 5021: prctl(PR_SET_CHILD_SUBREAPER). Con la marca,
    // el nieto huerfano pasa al subreaper (getppid, waitpid, SIGCHLD); sin
    // ella, al pid 1.
    match t208_child_subreaper() {
        Ok(r) => println!("[TEST 5021] un subreaper adopta a sus descendientes huerfanos: {}", r),
        Err(e) => println!("[TEST 5021] FAIL: {}", e),
    }
    // [T-177, RFC-0014] TEST 5022: pkg del no da OK si no puede reescribir su
    // base de datos. Antes ignoraba el error e imprimia [APK-OK] con rc 0.
    match t177_pkg_reports_database_failure() {
        Ok(r) => println!("[TEST 5022] pkg del falla si no puede escribir su base de datos: {}", r),
        Err(e) => println!("[TEST 5022] FAIL: {}", e),
    }
    // [T-105, lote 6] TEST 5023: una ventana wl_shm de verdad. Cliente Wayland
    // escrito a mano contra `portix-wl --serve --once`: wl_shm anuncia ARGB8888
    // y XRGB8888; pool por SCM_RIGHTS sobre un memfd; dos wl_buffer con
    // desplazamiento y stride; attach + damage + frame + commit dos veces, con
    // wl_buffer.release antes del done de cada callback; el servidor sale con 0
    // tras componer el frame no uniforme. El runner exige ademas que su
    // [T006-FRAME] lleve el mismo hash de pixeles que calcula el cliente.
    match t5023_shm_window() {
        Ok((h, r)) => println!("[TEST 5023] portix-wl compone una ventana wl_shm de un cliente: registro, formatos, pool por SCM_RIGHTS, dos buffers, release y frame callback por frame, hash={} ({})", h, r),
        Err(e) => println!("[TEST 5023] FAIL: {}", e),
    }
    // [T-105, lote 6] TEST 5024: execve valida la cabecera ELF (validate_elf):
    // texto sin #!, 40 bytes, ELFCLASS32, e_machine ARM y ET_REL dan -ENOEXEC.
    match t105_execve_rejects_bad_elf() {
        Ok(r) => println!("[TEST 5024] execve rechaza cabeceras ELF malas con ENOEXEC: {}", r),
        Err(e) => println!("[TEST 5024] FAIL: {}", e),
    }
    // [T-257, RFC-0014] TEST 5025: stat sigue los enlaces simbolicos de ramfs
    // (/tmp): modo, tamano e inodo del destino, tambien en otro montaje, en
    // cadena y con «..»; roto ENOENT, en bucle ELOOP; lstat sigue viendo el
    // enlace y getxattr por el enlace lee el destino. Antes stat daba los del
    // propio enlace, como lstat.
    match t257_stat_follows_ramfs_links() {
        Ok(r) => println!("[TEST 5025] stat sigue los enlaces simbolicos de ramfs: {}", r),
        Err(e) => println!("[TEST 5025] FAIL: {}", e),
    }
    // [T-258, RFC-0014] TEST 5026: /api/uptime de httpd da los segundos de
    // /proc/uptime: cada respuesta cae entre las lecturas de /proc/uptime de
    // antes y de despues, y dos separadas por una espera medida difieren en
    // ella. Antes daba 4200 fijo.
    match t258_httpd_uptime() {
        Ok(r) => println!("[TEST 5026] /api/uptime de httpd da el tiempo encendido: {}", r),
        Err(e) => println!("[TEST 5026] FAIL: {}", e),
    }
    // [T-249, RFC-0018] TEST 5027: un cliente Wayland parado con SIGSTOP no
    // frena el bucle del WM: otro cliente sigue con viajes de menos de 500 ms
    // y el servidor corta al parado cuando se llena su cola de salida. Antes
    // cada evento del puntero al cliente parado esperaba 1 s con poll(POLLOUT).
    match t249_stopped_client() {
        Ok(r) => println!("[TEST 5027] un cliente Wayland parado no frena el bucle del WM: {}", r),
        Err(e) => println!("[TEST 5027] FAIL: {}", e),
    }
    // [T-111 L2, RFC-0015] TEST 5028: cada pty guarda su tamaño de ventana.
    // TIOCSWINSZ en el maestro lo lee TIOCGWINSZ en el esclavo, otro pty no se
    // entera y el grupo en primer plano recibe SIGWINCH. Antes TIOCSWINSZ no
    // hacía nada y TIOCGWINSZ daba 25x80 fijo: bash y nano no sabían el tamaño
    // de la ventana de la Terminal.
    match t111_size_via_pty() {
        Ok(r) => println!("[TEST 5028] cada pty guarda su tamano de ventana: {}", r),
        Err(e) => println!("[TEST 5028] FAIL: {}", e),
    }
    // [T-111 L2, RFC-0015] TEST 5029: con OPOST|ONLCR el salto de línea que
    // escribe el programa llega al terminal como CR+LF, también el eco del
    // modo canónico; sin OPOST pasa tal cual (nano). Antes se ignoraba c_oflag
    // y la salida de bash y de uname bajaba en escalera.
    match t111_onlcr() {
        Ok(r) => println!("[TEST 5029] OPOST y ONLCR en la salida del pty: {}", r),
        Err(e) => println!("[TEST 5029] FAIL: {}", e),
    }
    // [T-111 L3, RFC-0015] TEST 5030: /dev/recovery. root escribe una orden
    // (persistence, dmesg, help, una desconocida, install en un disco que no
    // existe) y lee su salida del mismo dispositivo; la salida es del sistema
    // (otra apertura la lee: `echo … > /dev/recovery; cat /dev/recovery`)
    // y leer no bloquea. Antes esas órdenes sólo existían en la consola del núcleo.
    match t111_recovery_commands() {
        Ok(r) => println!("[TEST 5030] /dev/recovery ejecuta la orden escrita y devuelve su salida: {}", r),
        Err(e) => println!("[TEST 5030] FAIL: {}", e),
    }
    // [T-111 L3, RFC-0015] TEST 5031: /dev/recovery es sólo de root:
    // crw------- en stat; otro usuario no lo abre (EACCES) y un descriptor
    // heredado tras bajar a uid 1001 no escribe ni lee (EPERM).
    match t111_recovery_root_only() {
        Ok(r) => println!("[TEST 5031] /dev/recovery solo para root: {}", r),
        Err(e) => println!("[TEST 5031] FAIL: {}", e),
    }

    // [T-139, RFC-0004] TEST 5032: vive en dev_grants.rs (el tope por fichero
    // es de 800 líneas): la concesión explícita por proceso, root administra.
    super::dev_grants::run();

    // [T-162, RFC-0025] TEST 4953: kill con la regla de Linux. Como uid 1001,
    // kill, tgkill, rt_sigqueueinfo, rt_tgsigqueueinfo y pidfd_send_signal a un
    // proceso de root dan EPERM (también la señal 0); kill(1, …) también;
    // SIGCONT vale dentro de la misma sesión y no fuera; a un proceso propio,
    // sí. Antes cualquier usuario señalaba (y mataba) a cualquier proceso.
    {
        let res = t162_scenario(t162_probe_direct);
        if res.failures == 0 && res.pend == [0, 0, 1] {
            println!("[TEST 4953] kill con la regla de Linux: como uid 1001, las cinco vias de envio a un proceso de root dan EPERM (tambien la senal 0 y kill(1, 9)); SIGCONT solo dentro de la sesion; a un proceso propio, si");
        } else {
            println!("[TEST 4953] FAIL: failures_probe={:#x} (bits: 0 kill URG, 1 kill 0, 2 tgkill, 3 rt_sigqueueinfo, 4 rt_tgsigqueueinfo, 5 pidfd URG, 6 pidfd 0, 7 kill(1,0), 8 kill(1,URG), 9 CONT otra sesion, 10 CONT misma sesion, 11 propio, 12 KILL, 13 kill(1,KILL)) pendiente R={} R2={} O={} (se esperaba 0 0 1)",
                res.failures, res.pend[0], res.pend[1], res.pend[2]);
        }
    }

    // [T-162, RFC-0025] TEST 4954: kill(-1, …) como uid 1001 da 0 y solo
    // alcanza a los procesos propios, no a la propia sonda (como Linux); a un
    // grupo de root, EPERM. Antes llegaba a todos salvo al pid 1.
    {
        let res = t162_scenario(t162_probe_all);
        if res.failures == 0 && res.pend == [0, 0, 1] {
            println!("[TEST 4954] kill(-1) como uid 1001 solo alcanza a los procesos propios (ni a los de root ni a si mismo) y al grupo de otro da EPERM");
        } else {
            println!("[TEST 4954] FAIL: failures_probe={:#x} (bits: 0 kill(-1) no dio 0, 1 se la envio a si misma, 2 grupo ajeno no dio EPERM) pendiente R={} R2={} O={} (se esperaba 0 0 1)",
                res.failures, res.pend[0], res.pend[1], res.pend[2]);
        }
    }

    // [T-162, RFC-0025] TEST 4955: el pid 1 descarta las señales para las que
    // no instaló manejador, también las de root y también SIGKILL y SIGSTOP
    // (como Linux, que ni las encola); kill da 0. Se observa en SigPnd de
    // /proc/1/status (formato de Linux, bit sig-1). Antes del arreglo las tres
    // señales quedaban en cola; /bin/init no llegaba a ejecutarse, pero desde
    // T-166 corre y lo habrían detenido o matado.
    {
        use portix_rt::syscall as sc;
        let pending1 = || -> Option<u64> {
            let s = portix_rt::fs::read_to_string("/proc/1/status").ok()?;
            let l = s.lines().find(|l| l.starts_with("SigPnd:"))?;
            u64::from_str_radix(l["SigPnd:".len()..].trim(), 16).ok()
        };
        let state1 = || -> u8 {
            let s = portix_rt::fs::read_to_string("/proc/1/stat").unwrap_or_default();
            s.rfind(") ").and_then(|i| s.as_bytes().get(i + 2).copied()).unwrap_or(b'?')
        };
        let before = pending1();
        let r_stop = sc::sys_kill(1, sc::SIGSTOP);
        let r_term = sc::sys_kill(1, 15);
        let r_kill = sc::sys_kill(1, sc::SIGKILL);
        let after = pending1();
        let alive = sc::sys_kill(1, 0);
        let state = state1();
        // SIGKILL (9), SIGTERM (15) y SIGSTOP (19), en bits sig-1.
        let mascara = (1u64 << 8) | (1u64 << 14) | (1u64 << 18);
        let queued = after.map(|d| d & mascara);
        if before.is_some() && queued == Some(0) && r_stop == 0 && r_term == 0 && r_kill == 0
            && alive == 0 && state != b'Z' && state != b'X' && state != b'?' {
            println!("[TEST 4955] el pid 1 no se detiene ni muere por una senal sin manejador, tampoco enviada por root: SIGSTOP, SIGTERM y SIGKILL dan 0 y se descartan sin quedar en cola");
        } else {
            println!("[TEST 4955] FAIL: SigPnd antes={:x?} despues={:x?} (en cola de las tres: {:x?}, se esperaba 0) kill(1,SIGSTOP)={} kill(1,SIGTERM)={} kill(1,SIGKILL)={} kill(1,0)={} estado={}",
                before, after, queued, r_stop, r_term, r_kill, alive, state as char);
        }
    }
}
