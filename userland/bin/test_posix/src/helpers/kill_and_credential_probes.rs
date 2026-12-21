//! Sondas de kill (T-162), de lo que es de root (T-163), de setuid (T-164), de mprotect (T-165) y de los límites de recursos (T-221).
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-162, RFC-0025] Escenario de las TEST 4953 y 4954 (kill con la regla de Linux)
// ═══════════════════════════════════════════════════════════════════════════════
// Tres víctimas: R (root, misma sesión que la sonda), R2 (root, sesión nueva) y
// O (uid 1001, hija de la sonda). Todas bloquean SIGURG, que por defecto se
// ignora: si antes del arreglo la sonda alcanza a procesos que no debía, el
// resto del sistema no lo nota. Cada víctima avisa de que está lista, espera la
// orden y cuenta si le quedó SIGURG pendiente.

const T162_SIGURG: i32 = 23;

pub(crate) struct T162Outcome {
    /// Bits de fallo que devuelve la sonda; u32::MAX si no llegó a informar.
    pub(crate) failures: u32,
    /// SIGURG pendiente en R, R2 y O: 1 sí, 0 no, -1 sin informe (murió).
    pub(crate) pend: [i32; 3],
}

fn t162_victim(id: u8, new_session: bool, ready_w: i32, order_r: i32, res_w: i32, close: &[i32]) -> ! {
    use portix_rt::syscall as sc;
    for &fd in close { let _ = sc::sys_close(fd); }
    if new_session { let _ = sc::sys_setsid(); }
    let _ = sc::sys_write(ready_w, [id].as_ptr(), 1);
    let mut b = [0u8; 1];
    let _ = sc::sys_read(order_r, b.as_mut_ptr(), 1);
    let mut pend = 0u64;
    let _ = sc::sys_sigpending(&mut pend);
    let v = ((pend >> T162_SIGURG) & 1) as u8;
    let _ = sc::sys_write(res_w, [id, v].as_ptr(), 2);
    sc::sys_exit(0);
}

/// Lanza R y R2 (root), luego la sonda, que pasa a uid 1001, crea O y ejecuta
/// `sonda(r, r2, o)`. Devuelve los fallos de la sonda y qué víctimas acabaron
/// con SIGURG pendiente.
pub(crate) fn t162_scenario(probe: fn(i32, i32, i32) -> u32) -> T162Outcome {
    use portix_rt::syscall as sc;
    let mut out = T162Outcome { failures: u32::MAX, pend: [-1; 3] };
    let mut ready = [0i32; 2];
    let mut order = [0i32; 2];
    let mut res = [0i32; 2];
    if sc::sys_pipe(ready.as_mut_ptr()) != 0 { return out; }
    if sc::sys_pipe(order.as_mut_ptr()) != 0 { return out; }
    if sc::sys_pipe(res.as_mut_ptr()) != 0 { return out; }
    // SIGURG bloqueada en las víctimas y en la sonda (la máscara se hereda).
    let bloq = 1u64 << T162_SIGURG;
    let mut old_value = 0u64;
    let _ = sc::sys_sigprocmask(0, &bloq, &mut old_value);
    let close_v = [ready[0], order[1], res[0]];
    let r = sc::sys_fork();
    if r == 0 { t162_victim(0, false, ready[1], order[0], res[1], &close_v); }
    let r2 = sc::sys_fork();
    if r2 == 0 { t162_victim(1, true, ready[1], order[0], res[1], &close_v); }
    let mut b = [0u8; 1];
    for _ in 0..2 { if sc::sys_read(ready[0], b.as_mut_ptr(), 1) <= 0 { break; } }
    let mut pr = [0i32; 2];
    let _ = sc::sys_pipe(pr.as_mut_ptr());
    let p = sc::sys_fork();
    if p == 0 {
        let _ = sc::sys_close(pr[0]);
        let _ = portix_rt::setresuid(1001, 1001, 1001);
        let o = sc::sys_fork();
        if o == 0 { t162_victim(2, false, ready[1], order[0], res[1], &[ready[0], order[1], res[0], pr[1]]); }
        let _ = sc::sys_read(ready[0], b.as_mut_ptr(), 1);
        let f = probe(r as i32, r2 as i32, o as i32);
        let _ = sc::sys_write(pr[1], f.to_le_bytes().as_ptr(), 4);
        let mut st = 0i32;
        if o > 0 { let _ = sc::sys_waitpid(o as i32, &mut st, 0); }
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(pr[1]);
    let _ = sc::sys_sigprocmask(2, &old_value, core::ptr::null_mut());
    let mut fb = [0u8; 4];
    let mut got = 0usize;
    while got < 4 {
        let k = sc::sys_read(pr[0], fb[got..].as_mut_ptr(), 4 - got);
        if k <= 0 { break; }
        got += k as usize;
    }
    if got == 4 { out.failures = u32::from_le_bytes(fb); }
    let _ = sc::sys_close(pr[0]);
    // Orden a las víctimas que sigan vivas y recogida de sus informes.
    let _ = sc::sys_write(order[1], b"ggg".as_ptr(), 3);
    let _ = sc::sys_close(res[1]);
    let _ = sc::sys_close(ready[1]);
    let _ = sc::sys_close(order[0]);
    let mut rb = [0u8; 2];
    for _ in 0..3 {
        let mut g = 0usize;
        while g < 2 {
            let k = sc::sys_read(res[0], rb[g..].as_mut_ptr(), 2 - g);
            if k <= 0 { break; }
            g += k as usize;
        }
        if g < 2 { break; }
        if (rb[0] as usize) < 3 { out.pend[rb[0] as usize] = rb[1] as i32; }
    }
    for &h in [p, r, r2].iter() {
        if h > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(h as i32, &mut st, 0); }
    }
    for fd in [ready[0], order[1], res[0]] { let _ = sc::sys_close(fd); }
    out
}

/// TEST 4953, como uid 1001: todas las vías de envío contra R dan EPERM, y
/// también kill(1, 0), kill(1, SIGURG) y kill(1, SIGKILL); SIGCONT vale dentro de la sesión y no fuera; a O, sí.
/// SIGKILL a R va al final: antes del arreglo lo mataba.
pub(crate) fn t162_probe_direct(r: i32, r2: i32, o: i32) -> u32 {
    use portix_rt::syscall as sc;
    let urg = T162_SIGURG;
    let k_urg = sc::sys_kill(r, urg);
    let k_zero = sc::sys_kill(r, 0);
    let tg = sc::sys_tgkill(r, r, urg);
    let mut info = [0u8; 128];
    info[0..4].copy_from_slice(&urg.to_ne_bytes());
    info[8..12].copy_from_slice(&(-1i32).to_ne_bytes()); // SI_QUEUE
    let q = sc::sys_rt_sigqueueinfo(r, urg, info.as_ptr() as usize) as i64;
    let tq = sc::sys_rt_tgsigqueueinfo(r, r, urg, info.as_ptr() as usize) as i64;
    let pfd = sc::sys_pidfd_open(r, 0);
    let (pf_urg, pf_zero) = if pfd >= 0 {
        let a = sc::sys_pidfd_send_signal(pfd as i32, urg, core::ptr::null(), 0);
        let b = sc::sys_pidfd_send_signal(pfd as i32, 0, core::ptr::null(), 0);
        let _ = sc::sys_close(pfd as i32);
        (a, b)
    } else { (pfd, pfd) };
    let init_zero = sc::sys_kill(1, 0);
    let init_urg = sc::sys_kill(1, urg);
    let init_kill = sc::sys_kill(1, sc::SIGKILL);
    let cont_other = sc::sys_kill(r2, sc::SIGCONT);
    let cont_same = sc::sys_kill(r, sc::SIGCONT);
    let owned = sc::sys_kill(o, urg);
    let k_kill = sc::sys_kill(r, sc::SIGKILL);
    println!("[T4953-SONDA] uid=1001 kill(R,URG)={} kill(R,0)={} tgkill={} rt_sigqueueinfo={} rt_tgsigqueueinfo={} pidfd(URG)={} pidfd(0)={} kill(1,0)={} kill(1,URG)={} kill(1,KILL)={} kill(R2 otra sesion,CONT)={} kill(R misma sesion,CONT)={} kill(O propio,URG)={} kill(R,KILL)={}",
        k_urg, k_zero, tg, q, tq, pf_urg, pf_zero, init_zero, init_urg, init_kill, cont_other, cont_same, owned, k_kill);
    let mut f = 0u32;
    for (i, v) in [k_urg, k_zero, tg, q, tq, pf_urg, pf_zero, init_zero, init_urg, cont_other].iter().enumerate() {
        if *v != -1 { f |= 1 << i; }
    }
    if cont_same != 0 { f |= 1 << 10; }
    if owned != 0 { f |= 1 << 11; }
    if k_kill != -1 { f |= 1 << 12; }
    if init_kill != -1 { f |= 1 << 13; }
    f
}

/// TEST 4954, como uid 1001: kill(-1, …) da 0 y solo alcanza a O (ni a R ni a
/// R2, ni a la propia sonda, como Linux); al grupo de R2 da EPERM.
pub(crate) fn t162_probe_all(_r: i32, r2: i32, _o: i32) -> u32 {
    use portix_rt::syscall as sc;
    let urg = T162_SIGURG;
    let everyone = sc::sys_kill(-1, urg);
    let mut pend = 0u64;
    let _ = sc::sys_sigpending(&mut pend);
    let to_itself = ((pend >> urg) & 1) as i64;
    let group = sc::sys_kill(-r2, urg);
    println!("[T4954-SONDA] uid=1001 kill(-1,URG)={} pendiente_en_la_sonda={} kill(-pgid de R2,URG)={}", everyone, to_itself, group);
    let mut f = 0u32;
    if everyone != 0 { f |= 1; }
    if to_itself != 0 { f |= 2; }
    if group != -1 { f |= 4; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-163, RFC-0025] Escenario de las TEST 4957-4960 (inventario de capabilities(7))
// ═══════════════════════════════════════════════════════════════════════════════
// R es un proceso de root que espera una orden por una tubería; la sonda es un
// hijo que baja a uid 1001 (gid 0 heredado), ejecuta `sonda(r)` y devuelve sus
// bits de fallo por otra tubería. R sigue vivo hasta `t163_release`, para que
// root mire después si la sonda le cambió algo.

/// Lanza R (root). Devuelve su pid y el extremo de escritura de su orden.
pub(crate) fn t163_spawn_r() -> (i64, i32) {
    use portix_rt::syscall as sc;
    let mut order = [0i32; 2];
    if sc::sys_pipe(order.as_mut_ptr()) != 0 { return (-1, -1); }
    let r = sc::sys_fork();
    if r == 0 {
        let _ = sc::sys_close(order[1]);
        let mut b = [0u8; 1];
        let _ = sc::sys_read(order[0], b.as_mut_ptr(), 1);
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(order[0]);
    (r, order[1])
}

pub(crate) fn t163_release(r: i64, order_w: i32) {
    use portix_rt::syscall as sc;
    if order_w >= 0 {
        let _ = sc::sys_write(order_w, b"g".as_ptr(), 1);
        let _ = sc::sys_close(order_w);
    }
    if r > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(r as i32, &mut st, 0); }
}

/// Ejecuta `sonda(r)` en un hijo con uid 1001 (real, efectivo y guardado).
/// Devuelve sus bits de fallo; u32::MAX si no llegó a informar.
pub(crate) fn t163_as_1001(probe: fn(i32) -> u32, r: i32) -> u32 {
    use portix_rt::syscall as sc;
    let mut pr = [0i32; 2];
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { return u32::MAX; }
    let p = sc::sys_fork();
    if p == 0 {
        let _ = sc::sys_close(pr[0]);
        let _ = portix_rt::setresuid(1001, 1001, 1001);
        let f = if portix_rt::geteuid() == 1001 { probe(r) } else { u32::MAX - 1 };
        let _ = sc::sys_write(pr[1], f.to_le_bytes().as_ptr(), 4);
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(pr[1]);
    let mut fb = [0u8; 4];
    let mut got = 0usize;
    while got < 4 {
        let k = sc::sys_read(pr[0], fb[got..].as_mut_ptr(), 4 - got);
        if k <= 0 { break; }
        got += k as usize;
    }
    let _ = sc::sys_close(pr[0]);
    if p > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(p as i32, &mut st, 0); }
    if got == 4 { u32::from_le_bytes(fb) } else { u32::MAX }
}

/// TEST 4957, como uid 1001: setpriority, sched_setaffinity e ioprio_set sobre
/// un proceso de root dan EPERM (Linux: CAP_SYS_NICE o el mismo usuario), igual
/// que sched_setparam y sched_setscheduler; sobre un hijo propio, 0.
pub(crate) fn t163_probe_schedule(r: i32) -> u32 {
    use portix_rt::syscall as sc;
    let mut order = [0i32; 2];
    if sc::sys_pipe(order.as_mut_ptr()) != 0 { return 1 << 8; }
    let o = sc::sys_fork();
    if o == 0 {
        let _ = sc::sys_close(order[1]);
        let mut b = [0u8; 1];
        let _ = sc::sys_read(order[0], b.as_mut_ptr(), 1);
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(order[0]);
    let cpu0: u64 = 1;
    let be7 = (2 << 13) | 7;
    let param = sc::SchedParam { sched_priority: 0 };
    let sp_r = sc::sys_setpriority(0, r as u64, 19);
    let af_r = sc::sys_sched_setaffinity(r as i64, 8, &cpu0);
    let io_r = sc::sys_ioprio_set(1, r, be7);
    let pa_r = sc::sys_sched_setparam(r as u64, &param);
    let ps_r = sc::sys_sched_setscheduler(r as u64, 0, &param);
    let (sp_o, af_o, io_o) = if o > 0 {
        (sc::sys_setpriority(0, o as u64, 19), sc::sys_sched_setaffinity(o as i64, 8, &cpu0), sc::sys_ioprio_set(1, o as i32, be7))
    } else { (-99, -99, -99) };
    println!("[T4957-SONDA] uid=1001 setpriority(R)={} sched_setaffinity(R)={} ioprio_set(R)={} sched_setparam(R)={} sched_setscheduler(R)={} setpriority(O)={} sched_setaffinity(O)={} ioprio_set(O)={}",
        sp_r, af_r, io_r, pa_r, ps_r, sp_o, af_o, io_o);
    let _ = sc::sys_write(order[1], b"g".as_ptr(), 1);
    let _ = sc::sys_close(order[1]);
    if o > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(o as i32, &mut st, 0); }
    let mut f = 0u32;
    if sp_r != -1 { f |= 1; }
    if af_r != -1 { f |= 2; }
    if io_r != -1 { f |= 4; }
    if pa_r != -1 { f |= 8; }
    if ps_r != -1 { f |= 16; }
    if sp_o != 0 { f |= 32; }
    if af_o != 0 { f |= 64; }
    if io_o != 0 { f |= 128; }
    if o <= 0 { f |= 256; }
    f
}

/// TEST 4958, como uid 1001 con gid 0: setgid(1002) da EPERM (en Linux el
/// privilegio lo da CAP_SETGID, es decir el euid 0, no el gid) y el gid no
/// cambia; setgid al gid real vale. mknod de un dispositivo da EPERM y no deja
/// nodo; un FIFO sí se crea. setfsuid(0) no cambia el fsuid.
pub(crate) fn t163_probe_credentials(_r: i32) -> u32 {
    use portix_rt::syscall as sc;
    let g1 = portix_rt::setgid(1002);
    let (gid1, egid1) = (sc::sys_getgid(), sc::sys_getegid());
    let g2 = portix_rt::setgid(0);
    let (gid2, egid2) = (sc::sys_getgid(), sc::sys_getegid());
    let cdev = b"/tmp/t163_cdev\0";
    let _ = sc::sys_unlink(cdev.as_ptr());
    let m1 = sc::sys_mknod(cdev.as_ptr(), 0o020600, 0x103);
    let mut st = [0u8; 256];
    let remaining = sc::sys_stat(cdev.as_ptr(), st.as_mut_ptr());
    let fifo = b"/tmp/t163_fifo\0";
    let _ = sc::sys_unlink(fifo.as_ptr());
    let m2 = sc::sys_mknod(fifo.as_ptr(), 0o010600, 0);
    let _ = sc::sys_unlink(fifo.as_ptr());
    let fs1 = sc::sys_setfsuid(0);
    let fs2 = sc::sys_setfsuid(u32::MAX);
    println!("[T4958-SONDA] uid=1001 gid=0 setgid(1002)={} gid/egid={}/{} setgid(0)={} gid/egid={}/{} mknod(chr)={} stat_despues={} mknod(fifo)={} setfsuid(0)={} fsuid_despues={}",
        g1, gid1, egid1, g2, gid2, egid2, m1, remaining, m2, fs1, fs2);
    let mut f = 0u32;
    if g1 != -1 { f |= 1; }
    if gid1 != 0 || egid1 != 0 { f |= 2; }
    if g2 != 0 || gid2 != 0 || egid2 != 0 { f |= 4; }
    if m1 != -1 { f |= 8; }
    if remaining >= 0 { f |= 16; }
    if m2 != 0 { f |= 32; }
    if fs1 != 1001 || fs2 != 1001 { f |= 64; }
    f
}

/// TEST 4959, como uid 1001: los nodos de control de /proc (syscalls, traza,
/// profiler, dbg) no se abren para escribir (EACCES, como tracefs en Linux), y
/// un nodo abierto para leer no admite write (EBADF): antes se podía abrir
/// bkl_free de solo lectura y escribir en él, saltando la puerta de root.
pub(crate) fn t163_probe_proc(_r: i32) -> u32 {
    use portix_rt::syscall as sc;
    let mut f = 0u32;
    let nodes: [&[u8]; 4] = [b"/proc/syscalls\0", b"/proc/sys/portix/serial_trace\0", b"/proc/profiler\0", b"/proc/dbg\0"];
    let mut res = [0i64; 4];
    for (i, n) in nodes.iter().enumerate() {
        res[i] = sc::sys_open(n.as_ptr(), 1); // O_WRONLY
        if res[i] >= 0 { let _ = sc::sys_close(res[i] as i32); }
        if res[i] != -13 { f |= 1 << i; }
    }
    let bkl_w = sc::sys_open(b"/proc/sys/portix/bkl_free\0".as_ptr(), 1);
    if bkl_w >= 0 { let _ = sc::sys_close(bkl_w as i32); }
    if bkl_w != -13 { f |= 16; }
    let (w, n) = t163_rewrite_bkl_free();
    if n <= 0 { f |= 32; }
    if w != -9 { f |= 64; }
    println!("[T4959-SONDA] uid=1001 open(O_WRONLY) syscalls={} traza={} profiler={} dbg={} bkl_free={} write(bkl_free abierto O_RDONLY)={} (leidos {})",
        res[0], res[1], res[2], res[3], bkl_w, w, n);
    f
}

/// Abre bkl_free de solo lectura, lee su valor y lo vuelve a escribir tal cual
/// (si el write pasara, el estado no cambia). Devuelve (write, bytes leídos).
pub(crate) fn t163_rewrite_bkl_free() -> (i64, i64) {
    use portix_rt::syscall as sc;
    let fd = sc::sys_open(b"/proc/sys/portix/bkl_free\0".as_ptr(), 0);
    if fd < 0 { return (fd, fd); }
    let mut b = [0u8; 8];
    let n = sc::sys_read(fd as i32, b.as_mut_ptr(), b.len());
    let w = if n > 0 { sc::sys_write(fd as i32, b.as_ptr(), n as usize) } else { -999 };
    let _ = sc::sys_close(fd as i32);
    (w, n)
}

/// sockaddr_in (o los 16 primeros bytes de sockaddr_in6) con el puerto dado.
pub(crate) fn t163_sockaddr(family: u8, port: u16) -> [u8; 28] {
    let mut sa = [0u8; 28];
    sa[0] = family;
    sa[2..4].copy_from_slice(&port.to_be_bytes());
    sa
}

/// bind(socket nuevo, puerto); cierra el socket. -999 si socket falló.
pub(crate) fn t163_bind(domain: i32, kind: i32, port: u16) -> i64 {
    use portix_rt::syscall as sc;
    let s = sc::sys_socket(domain, kind, 0);
    if s < 0 { return -999; }
    let sa = t163_sockaddr(domain as u8, port);
    let len = if domain == 10 { 28 } else { 16 };
    let r = sc::sys_bind(s as i32, sa.as_ptr(), len);
    let _ = sc::sys_close(s as i32);
    r
}

/// TEST 4960, como uid 1001: bind a un puerto menor que 1024 da EACCES
/// (Linux: CAP_NET_BIND_SERVICE), con TCP, UDP e IPv6; un puerto alto, sí.
pub(crate) fn t163_probe_bind(_r: i32) -> u32 {
    let tcp80 = t163_bind(2, 1, 80);
    let tcp1023 = t163_bind(2, 1, 1023);
    let udp1 = t163_bind(2, 2, 1);
    let v6 = t163_bind(10, 1, 443);
    let height = t163_bind(2, 1, 8091);
    println!("[T4960-SONDA] uid=1001 bind tcp:80={} tcp:1023={} udp:1={} tcp6:443={} tcp:8091={}", tcp80, tcp1023, udp1, v6, height);
    let mut f = 0u32;
    if tcp80 != -13 { f |= 1; }
    if tcp1023 != -13 { f |= 2; }
    if udp1 != -13 { f |= 4; }
    if v6 != -13 { f |= 8; }
    if height != 0 { f |= 16; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-164, RFC-0025] Escenario de las TEST 4961 y 4962 (setuid, seteuid, setegid)
// ═══════════════════════════════════════════════════════════════════════════════
// Cada sonda corre en un hijo de root (test_posix aún es root aquí), se baja ella
// misma las credenciales y devuelve sus bits de fallo por una tubería.

/// Ejecuta `sonda()` en un hijo y devuelve sus bits de fallo; u32::MAX si no
/// llegó a informar.
pub(crate) fn t164_in_child(probe: fn() -> u32) -> u32 {
    use portix_rt::syscall as sc;
    let mut pr = [0i32; 2];
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { return u32::MAX; }
    let p = sc::sys_fork();
    if p == 0 {
        let _ = sc::sys_close(pr[0]);
        let f = if portix_rt::geteuid() == 0 { probe() } else { u32::MAX - 1 };
        let _ = sc::sys_write(pr[1], f.to_le_bytes().as_ptr(), 4);
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(pr[1]);
    let mut fb = [0u8; 4];
    let mut got = 0usize;
    while got < 4 {
        let k = sc::sys_read(pr[0], fb[got..].as_mut_ptr(), 4 - got);
        if k <= 0 { break; }
        got += k as usize;
    }
    let _ = sc::sys_close(pr[0]);
    if p > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(p as i32, &mut st, 0); }
    if got == 4 { u32::from_le_bytes(fb) } else { u32::MAX }
}

fn t164_resuid() -> (u32, u32, u32) { portix_rt::getresuid().unwrap_or((u32::MAX, u32::MAX, u32::MAX)) }
fn t164_resgid() -> (u32, u32, u32) { portix_rt::getresgid().unwrap_or((u32::MAX, u32::MAX, u32::MAX)) }

/// TEST 4961, parte 1: root llama setuid(1001) y quedan 1001 el real, el efectivo
/// y el guardado (Linux, __sys_setuid con CAP_SETUID); setuid(0) da EPERM.
pub(crate) fn t164_probe_setuid_root() -> u32 {
    let a = portix_rt::setuid(1001);
    let ids_a = t164_resuid();
    let b = portix_rt::setuid(0);
    let ids_b = t164_resuid();
    println!("[T4961-SONDA] root: setuid(1001)={} resuid={:?}; setuid(0)={} resuid={:?}", a, ids_a, b, ids_b);
    let mut f = 0u32;
    if a != 0 { f |= 1; }
    if ids_a != (1001, 1001, 1001) { f |= 2; }
    if b != -1 { f |= 4; }
    if ids_b != (1001, 1001, 1001) { f |= 8; }
    f
}

/// TEST 4961, parte 2: con real 1001, efectivo 1001 y guardado 0, setuid(2001) da
/// EPERM y setuid(0) vale porque 0 es el guardado; sin privilegio solo cambia el
/// efectivo: quedan 1001, 0, 0.
pub(crate) fn t164_probe_setuid_saved() -> u32 {
    let pre = portix_rt::setresuid(1001, 1001, 0).is_ok() && t164_resuid() == (1001, 1001, 0);
    let a = portix_rt::setuid(2001);
    let ids_a = t164_resuid();
    let b = portix_rt::setuid(0);
    let ids_b = t164_resuid();
    println!("[T4961-SONDA] 1001/1001/0: setuid(2001)={} resuid={:?}; setuid(0)={} resuid={:?}", a, ids_a, b, ids_b);
    let mut f = 0u32;
    if !pre { f |= 1 << 8; }
    if a != -1 { f |= 1 << 4; }
    if ids_a != (1001, 1001, 0) { f |= 1 << 5; }
    if b != 0 { f |= 1 << 6; }
    if ids_b != (1001, 0, 0) { f |= 1 << 7; }
    f
}

/// TEST 4962: con uid 1001/1001/0 y gid 1002/1002/0, seteuid y setegid aceptan el
/// real, el efectivo y el guardado (Linux: setresuid(-1, e, -1)) y nada más; el
/// fsuid y el fsgid vuelven a seguir al efectivo tras cada cambio.
pub(crate) fn t164_probe_seteuid() -> u32 {
    use portix_rt::syscall as sc;
    let pre_g = portix_rt::setresgid(1002, 1002, 0).is_ok();
    let pre_u = portix_rt::setresuid(1001, 1001, 0).is_ok();
    let pre = pre_g && pre_u && t164_resuid() == (1001, 1001, 0) && t164_resgid() == (1002, 1002, 0);
    // Ajenos: EPERM y nada cambia.
    let e_bad = portix_rt::seteuid(2001);
    let g_bad = portix_rt::setegid(2002);
    let bad_ids = (t164_resuid(), t164_resgid());
    // El fsgid y el fsuid siguen al efectivo tras setegid/seteuid.
    let _ = sc::sys_setfsgid(0);
    let fsg_probe = sc::sys_setfsgid(u32::MAX);
    let g_same = portix_rt::setegid(1002);
    let fsg = sc::sys_setfsgid(u32::MAX);
    let _ = sc::sys_setfsuid(0);
    let fsu_probe = sc::sys_setfsuid(u32::MAX);
    let e_same = portix_rt::seteuid(1001);
    let fsu = sc::sys_setfsuid(u32::MAX);
    // El guardado (0) vale: primero el gid, aún sin privilegio; después el uid.
    let g_saved = portix_rt::setegid(0);
    let gids = t164_resgid();
    let e_saved = portix_rt::seteuid(0);
    let uids = t164_resuid();
    println!("[T4962-SONDA] seteuid(2001)={:?} setegid(2002)={:?} ids={:?}; fsgid {}->setegid(1002)={:?}->{}; fsuid {}->seteuid(1001)={:?}->{}; setegid(0)={:?} resgid={:?}; seteuid(0)={:?} resuid={:?}",
        e_bad, g_bad, bad_ids, fsg_probe, g_same, fsg, fsu_probe, e_same, fsu, g_saved, gids, e_saved, uids);
    let mut f = 0u32;
    if !pre { f |= 1 << 10; }
    if e_bad != Err(-1) { f |= 1; }
    if g_bad != Err(-1) { f |= 2; }
    if bad_ids != ((1001, 1001, 0), (1002, 1002, 0)) { f |= 4; }
    if fsg_probe != 0 || g_same.is_err() || fsg != 1002 { f |= 8; }
    if fsu_probe != 0 || e_same.is_err() || fsu != 1001 { f |= 16; }
    if g_saved.is_err() { f |= 32; }
    if gids != (1002, 0, 0) { f |= 64; }
    if e_saved.is_err() { f |= 128; }
    if uids != (1001, 0, 0) { f |= 256; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-165, RFC-0025] Escenario de las TEST 4963 y 4964 (código heredado por fork)
// ═══════════════════════════════════════════════════════════════════════════════
// Cada sonda corre en un hijo propio (para no tocar el código de test_posix) y
// devuelve sus bits de fallo por una tubería. Los blancos son funciones que
// nadie llama: solo se lee y se escribe el primer byte de su código.

#[inline(never)]
extern "C" fn t165_target_child() -> u64 { core::hint::black_box(0x5151) }
#[inline(never)]
extern "C" fn t165_target_parent() -> u64 { core::hint::black_box(0x5252) }
#[inline(never)]
extern "C" fn t165_target_ro() -> u64 { core::hint::black_box(0x5353) }

/// Ejecuta `sonda()` en un hijo y devuelve sus bits de fallo; u32::MAX si no
/// llegó a informar.
pub(crate) fn t165_in_child(probe: fn() -> u32) -> u32 {
    use portix_rt::syscall as sc;
    let mut pr = [0i32; 2];
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { return u32::MAX; }
    let p = sc::sys_fork();
    if p == 0 {
        let _ = sc::sys_close(pr[0]);
        let f = probe();
        let _ = sc::sys_write(pr[1], f.to_le_bytes().as_ptr(), 4);
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(pr[1]);
    let mut fb = [0u8; 4];
    let mut got = 0usize;
    while got < 4 {
        let k = sc::sys_read(pr[0], fb[got..].as_mut_ptr(), 4 - got);
        if k <= 0 { break; }
        got += k as usize;
    }
    let _ = sc::sys_close(pr[0]);
    if p > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(p as i32, &mut st, 0); }
    if got == 4 { u32::from_le_bytes(fb) } else { u32::MAX }
}

fn t165_byte(dir: usize) -> u8 { unsafe { core::ptr::read_volatile(dir as *const u8) } }

/// TEST 4963, parte 1: el hijo pone PROT_WRITE en una página de código heredada
/// y la escribe; él ve su escritura y el padre conserva su byte.
pub(crate) fn t165_probe_child_writes() -> u32 {
    use portix_rt::syscall as sc;
    let code = t165_target_child as usize;
    let page = code & !0xFFF;
    let before = t165_byte(code);
    let h = sc::sys_fork();
    if h == 0 {
        if sc::sys_mprotect(page as *mut u8, 4096, 7) != 0 { sc::sys_exit(1); }
        unsafe { core::ptr::write_volatile(code as *mut u8, 0xCC); }
        sc::sys_exit(if t165_byte(code) == 0xCC { 0 } else { 2 });
    }
    let mut st = -1i32;
    if h > 0 { let _ = sc::sys_waitpid(h as i32, &mut st, 0); }
    let after = t165_byte(code);
    println!("[T4963-SONDA] el hijo escribe: status={:#x} byte del padre antes={:#x} despues={:#x}", st, before, after);
    let mut f = 0u32;
    if !(portix_rt::wifexited(st) && portix_rt::wexitstatus(st) == 0) { f |= 1; }
    if after != before { f |= 2; }
    if before == 0xCC { f |= 4; }
    f
}

/// TEST 4963, parte 2: el padre pone PROT_WRITE en una página de código que su
/// hijo ya heredó y la escribe; el hijo conserva su byte.
pub(crate) fn t165_probe_parent_writes() -> u32 {
    use portix_rt::syscall as sc;
    let code = t165_target_parent as usize;
    let page = code & !0xFFF;
    let before = t165_byte(code);
    let mut ida = [0i32; 2];
    let mut back = [0i32; 2];
    if sc::sys_pipe(ida.as_mut_ptr()) != 0 || sc::sys_pipe(back.as_mut_ptr()) != 0 { return 1 << 6; }
    let h = sc::sys_fork();
    if h == 0 {
        let _ = sc::sys_close(ida[1]);
        let _ = sc::sys_close(back[0]);
        let mut b = [0u8; 1];
        let _ = sc::sys_read(ida[0], b.as_mut_ptr(), 1);
        let v = [t165_byte(code)];
        let _ = sc::sys_write(back[1], v.as_ptr(), 1);
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(ida[0]);
    let _ = sc::sys_close(back[1]);
    let r = sc::sys_mprotect(page as *mut u8, 4096, 7);
    if r == 0 { unsafe { core::ptr::write_volatile(code as *mut u8, 0xCC); } }
    let owned = t165_byte(code);
    let one = [1u8];
    let _ = sc::sys_write(ida[1], one.as_ptr(), 1);
    let mut vb = [0u8; 1];
    let k = sc::sys_read(back[0], vb.as_mut_ptr(), 1);
    let _ = sc::sys_close(ida[1]);
    let _ = sc::sys_close(back[0]);
    if h > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(h as i32, &mut st, 0); }
    println!("[T4963-SONDA] el padre escribe: mprotect={} byte propio={:#x}; byte del hijo antes={:#x} despues={:#x}", r, owned, before, vb[0]);
    let mut f = 0u32;
    if r != 0 { f |= 1 << 3; }
    if owned != 0xCC { f |= 1 << 4; }
    if k == 1 && vb[0] != before { f |= 1 << 5; }
    if k != 1 { f |= 1 << 6; }
    f
}

/// TEST 4964: sin mprotect, escribir en el código heredado mata al hijo con
/// SIGSEGV y el padre no cambia (la marca COW de sólo lectura no concede nada).
pub(crate) fn t165_probe_without_mprotect() -> u32 {
    use portix_rt::syscall as sc;
    let code = t165_target_ro as usize;
    let before = t165_byte(code);
    let h = sc::sys_fork();
    if h == 0 {
        unsafe { core::ptr::write_volatile(code as *mut u8, 0xCC); }
        sc::sys_exit(0);
    }
    let mut st = -1i32;
    if h > 0 { let _ = sc::sys_waitpid(h as i32, &mut st, 0); }
    let after = t165_byte(code);
    println!("[T4964-SONDA] escritura sin mprotect: status={:#x} byte del padre antes={:#x} despues={:#x}", st, before, after);
    let mut f = 0u32;
    if !(portix_rt::wifsignaled(st) && portix_rt::wtermsig(st) == 11) { f |= 1; }
    if after != before { f |= 2; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-167, RFC-0014] Escenario de la TEST 4965 (ptrace con la tabla ocupada)
// ═══════════════════════════════════════════════════════════════════════════════

/// TEST 4965: con la otra CPU girando sobre la tabla de procesos (cuatro
/// procesos de cómputo puro que el temporizador expulsa en cada tick, lo que
/// hace a `pick_next_ready` tomar la tabla, y ocho dormilones que alargan el
/// barrido de `wake_blocked`), root lee 20000 veces con PTRACE_PEEKDATA a una
/// víctima viva y limpia sus puntos de vigilancia con PTRACE_CLEARWATCHPOINTS;
/// ninguna llamada da ESRCH. Con el cerrojo grande, la carga no puede ser de
/// syscalls (se serializarían con la de ptrace): sólo el planificador de la
/// otra CPU, desde la IRQ del temporizador, compite por la tabla. Bits: 0 algún ESRCH en PEEK, 1 algún ESRCH en
/// CLEARWATCHPOINTS, 2 otro error o valor equivocado, 3 sin montaje.
// ── T-221: las sondas de 4965 y 4979 no cuelgan la suite sin decir dónde ────────
// Se vio colgarse la 4979 (y la 4965 una vez, en T-190) sin rastro: el padre esperaba la
// tubería para siempre y la suite paraba en el límite de 420 s. Cada sonda deja su etapa en
// una página compartida; el padre la espera con límite y, si se agota, mata a la sonda y a
// sus hijos de carga e imprime la etapa: el cuelgue, si vuelve, sale como FAIL con su sitio.

/// Segundos que el padre espera a la sonda (dura unos 5 s; 60 rondas seguidas en TCG, sin
/// cuelgue, tardaron como mucho 19 ticks en matar y esperar a un hijo de carga).
pub(crate) const T221_LIMIT_S: u32 = 120;

/// Página compartida: [0] prueba, [1] etapa, [2] valor, [3] tick, [4..16] hijos de carga.
static T221_PAGE: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

const T221_STAGES: [&str; 8] = ["sin empezar", "victima creada", "creando hijos de carga",
    "bucle de ptrace (valor = ronda)", "kill a un hijo de carga (valor = pid)", "hijo de carga esperado (valor = waitpid)",
    "esperando a la victima (valor = pid)", "victima esperada (valor = waitpid)"];

pub(crate) fn t221_write(i: usize, v: u64) {
    let p = T221_PAGE.load(core::sync::atomic::Ordering::Relaxed) as *mut u64;
    // SAFETY: la página es de 4096 bytes y i < 16.
    if !p.is_null() && i < 16 { unsafe { core::ptr::write_volatile(p.add(i), v); } }
}

/// Etapa `etapa` con su valor; `prueba` != 0 la fija (el resto de pasos la conservan).
pub(crate) fn t221_step(test_id: u64, stage: u64, v: i64) {
    if test_id != 0 { t221_write(0, test_id); }
    t221_write(1, stage);
    t221_write(2, v as u64);
    t221_write(3, portix_rt::syscall::sys_uptime());
}

/// Como `t165_in_child`, pero con límite: si la sonda no informa en `limite_s`, la mata
/// con sus hijos de carga, imprime la etapa y devuelve el bit 4.
pub(crate) fn t221_in_child_with_limit(probe: fn() -> u32, limit_s: u32, test_id: u32) -> u32 {
    use portix_rt::syscall as sc;
    let pag = sc::sys_mmap(0, 4096, 3, 0x21); // MAP_SHARED | MAP_ANONYMOUS
    if pag <= 0 { return 1 << 3; }
    let mut pr = [0i32; 2];
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { let _ = sc::sys_munmap(pag as usize, 4096); return 1 << 3; }
    T221_PAGE.store(pag as usize, core::sync::atomic::Ordering::Relaxed);
    let p = sc::sys_fork();
    if p == 0 {
        let _ = sc::sys_close(pr[0]);
        let f = probe();
        let _ = sc::sys_write(pr[1], f.to_le_bytes().as_ptr(), 4);
        sc::sys_exit(0);
    }
    T221_PAGE.store(0, core::sync::atomic::Ordering::Relaxed);
    let _ = sc::sys_close(pr[1]);
    let mut ready = false;
    for _ in 0..limit_s {
        let mut pfd = sc::PollFd { fd: pr[0], events: sc::POLLIN, revents: 0 };
        if sc::sys_poll(&mut pfd, 1, 1000) > 0 { ready = true; break; }
    }
    let mut f = u32::MAX;
    if ready {
        let mut fb = [0u8; 4];
        let mut got = 0usize;
        while got < 4 {
            let k = sc::sys_read(pr[0], fb[got..].as_mut_ptr(), 4 - got);
            if k <= 0 { break; }
            got += k as usize;
        }
        if got == 4 { f = u32::from_le_bytes(fb); }
        if p > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(p as i32, &mut st, 0); }
    } else {
        // SAFETY: la página sigue mapeada y es de 4096 bytes.
        let v = |i: usize| unsafe { core::ptr::read_volatile((pag as *const u64).add(i)) };
        let stage = v(1) as usize;
        let mut load = [0i64; 12];
        for (i, c) in load.iter_mut().enumerate() { *c = v(4 + i) as i64; }
        println!("[T{}-VIGIA] la sonda (pid {}) no informo en {} s: etapa {} ({}), valor {}, tick {} (ahora {}); hijos de carga {:?}",
            test_id, p, limit_s, stage, T221_STAGES.get(stage).copied().unwrap_or("?"), v(2) as i64, v(3), sc::sys_uptime(), load);
        if p > 0 { let _ = sc::sys_kill(p as i32, 9); }
        for &c in load.iter() { if c > 0 { let _ = sc::sys_kill(c as i32, 9); } }
        if p > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(p as i32, &mut st, 0); }
        f = 1 << 4;
    }
    let _ = sc::sys_close(pr[0]);
    let _ = sc::sys_munmap(pag as usize, 4096);
    f
}
