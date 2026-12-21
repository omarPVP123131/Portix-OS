//! Sondas de T-167, T-171, T-173, socketpair (T-178), mmap de fichero (T-179) y utimensat, límites, fchown, madvise y mknod (T-172).
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn t167_sonda_estres() -> u32 {
    use portix_rt::syscall as sc;
    const PRUEBA_T221: u64 = 4965;
    let marca: u64 = 0x4965_7777;
    let dir = &marca as *const u64 as usize;
    let mut bloqueo = [-1i32; 2];
    if sc::sys_pipe(bloqueo.as_mut_ptr()) != 0 { return 1 << 3; }
    let victima = sc::sys_fork();
    if victima == 0 {
        let _ = sc::sys_close(bloqueo[1]);
        let mut b = [0u8; 1];
        loop { if sc::sys_read(bloqueo[0], b.as_mut_ptr(), 1) <= 0 { sc::sys_exit(0); } }
    }
    let _ = sc::sys_close(bloqueo[0]);
    if victima <= 0 { return 1 << 3; }
    t221_paso(PRUEBA_T221, 1, victima);
    let mut carga = [0i64; 12];
    for (i, c) in carga.iter_mut().enumerate() {
        let h = sc::sys_fork();
        if h == 0 {
            if i < 4 { loop { core::hint::spin_loop(); } }
            loop { sc::sys_sleep(1); }
        }
        *c = h;
        t221_escribir(4 + i, h as u64);
        t221_paso(0, 2, h);
    }
    let (mut esrch_peek, mut esrch_clear, mut otros) = (0u32, 0u32, 0u32);
    let mut primero = 0i64;
    for ronda in 0..20000 {
        t221_paso(0, 3, ronda);
        let mut v: u64 = 0;
        let r = sc::sys_ptrace(sc::PTRACE_PEEKDATA, victima, dir, &mut v as *mut u64 as usize);
        if r == -3 { esrch_peek += 1; }
        else if r != 0 || v != 0x4965_7777 { otros += 1; if primero == 0 { primero = if r != 0 { r } else { v as i64 }; } }
        let c = sc::sys_ptrace(sc::PTRACE_CLEARWATCHPOINTS, victima, 0, 0);
        if c == -3 { esrch_clear += 1; }
        else if c != 0 { otros += 1; if primero == 0 { primero = c; } }
    }
    for &c in carga.iter() {
        if c > 0 {
            t221_paso(0, 4, c);
            let _ = sc::sys_kill(c as i32, 9);
            let mut st = 0i32;
            let w = sc::sys_waitpid(c as i32, &mut st, 0);
            t221_paso(0, 5, w);
        }
    }
    let _ = sc::sys_close(bloqueo[1]);
    let mut st = 0i32;
    t221_paso(0, 6, victima);
    let w = sc::sys_waitpid(victima as i32, &mut st, 0);
    t221_paso(0, 7, w);
    println!("[T4965-SONDA] 20000 PEEKDATA y 20000 CLEARWATCHPOINTS con la otra CPU girando sobre la tabla: ESRCH en PEEK={} en CLEAR={} otros={} (primero={}) carga={:?}", esrch_peek, esrch_clear, otros, primero, carga);
    let mut f = 0u32;
    if esrch_peek != 0 { f |= 1; }
    if esrch_clear != 0 { f |= 2; }
    if otros != 0 { f |= 4; }
    if carga.iter().any(|&c| c <= 0) { f |= 8; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-171, RFC-0004] GET_MOUSE y POLL_KEY solo para root
// ═══════════════════════════════════════════════════════════════════════════════

/// TEST 4966: un proceso que empieza como root y baja a 1001/1001/1001 ya no
/// lee el ratón ni el teclado globales: GET_MOUSE da EPERM (-1) sin tocar el
/// búfer y POLL_KEY da EACCES (-13), distinguible del -1 de «sin tecla»
/// (decisión del 2026-12-08). Bits: 0 GET_MOUSE no dio EPERM, 1 el búfer
/// cambió, 2 POLL_KEY no dio EACCES, 3 sin montaje.
pub(crate) fn t171_sonda_entrada() -> u32 {
    use portix_rt::syscall as sc;
    if portix_rt::setresuid(1001, 1001, 1001).is_err() { return 1 << 3; }
    let mut ev = sc::MouseEvent { x: 0x4966, y: 0x4966, buttons: 0x5a, scroll_delta: 0x4966 };
    let r_raton = sc::sys_get_mouse(&mut ev);
    let r_tecla = sc::sys_poll_key();
    println!("[T4966-SONDA] uid 1001: GET_MOUSE={} (x={:#x} y={:#x} botones={:#x} rueda={:#x}) POLL_KEY={}", r_raton, ev.x, ev.y, ev.buttons, ev.scroll_delta, r_tecla);
    let mut f = 0u32;
    if r_raton != -1 { f |= 1; }
    if ev.x != 0x4966 || ev.y != 0x4966 || ev.buttons != 0x5a || ev.scroll_delta != 0x4966 { f |= 2; }
    if r_tecla != -13 { f |= 4; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-173, RFC-0025] SYS_SEND con la regla de kill
// ═══════════════════════════════════════════════════════════════════════════════

/// TEST 4967: SYS_SEND (IPC nativa, 14) con la regla de kill. Montaje: un
/// destino de root y otro de 1001/1001/1001 que esperan una orden y después
/// cuentan los mensajes de su buzón; un emisor de 1001/1001/1001 envía a los
/// dos, y root envía al de 1001. Esperado: 1001 -> root da EPERM y no se
/// encola; 1001 -> 1001 y root -> 1001 dan 0 y llegan (2 mensajes). Bits: 0
/// 1001 -> root no dio EPERM, 1 el buzón de root recibió algo, 2 1001 -> 1001
/// fallo, 3 root -> 1001 fallo, 4 el buzón de 1001 no tiene 2 mensajes, 5 sin
/// montaje.
pub(crate) fn t173_sonda_send() -> u32 {
    use portix_rt::syscall as sc;
    let mut listo = [-1i32; 2];
    let mut orden = [-1i32; 2];
    let mut res = [-1i32; 2];
    let mut env = [-1i32; 2];
    for p in [&mut listo, &mut orden, &mut res, &mut env] {
        if sc::sys_pipe(p.as_mut_ptr()) != 0 { return 1 << 5; }
    }
    // Destino: avisa de que está listo, espera la orden (reintenta si la
    // lectura vuelve sin datos: un envío IPC despierta al proceso bloqueado),
    // cuenta su buzón y escribe [etiqueta, mensajes].
    fn destino(listo_w: i32, orden_r: i32, res_w: i32, etiqueta: u8) -> ! {
        let _ = portix_rt::syscall::sys_write(listo_w, [etiqueta].as_ptr(), 1);
        let mut b = [0u8; 1];
        let mut vacias = 0u32;
        loop {
            if portix_rt::syscall::sys_read(orden_r, b.as_mut_ptr(), 1) == 1 { break; }
            vacias += 1;
            if vacias > 1_000_000 { portix_rt::syscall::sys_exit(1); }
        }
        let mut n = 0u8;
        while let Ok(Some(_)) = portix_rt::try_recv_message() { n = n.saturating_add(1); }
        let _ = portix_rt::syscall::sys_write(res_w, [etiqueta, n].as_ptr(), 2);
        portix_rt::syscall::sys_exit(0);
    }
    let d_root = sc::sys_fork();
    if d_root == 0 { destino(listo[1], orden[0], res[1], 0); }
    let d_1001 = sc::sys_fork();
    if d_1001 == 0 {
        if portix_rt::setresuid(1001, 1001, 1001).is_err() { sc::sys_exit(2); }
        destino(listo[1], orden[0], res[1], 1);
    }
    let mut f = 0u32;
    if d_root <= 0 || d_1001 <= 0 { f |= 1 << 5; }
    let mut b = [0u8; 2];
    let mut got = 0usize;
    while got < 2 && f == 0 {
        let k = sc::sys_read(listo[0], b[got..].as_mut_ptr(), 2 - got);
        if k <= 0 { f |= 1 << 5; break; }
        got += k as usize;
    }
    let datos = [0x49u8, 0x67, 0x17, 0x30];
    let (mut r1, mut r2) = (i64::MIN, i64::MIN);
    if f == 0 {
        let emisor = sc::sys_fork();
        if emisor == 0 {
            if portix_rt::setresuid(1001, 1001, 1001).is_err() { sc::sys_exit(2); }
            let a = sc::sys_send(d_root as u64, 0x4967, datos.as_ptr(), 4);
            let c = sc::sys_send(d_1001 as u64, 0x4967, datos.as_ptr(), 4);
            let mut out = [0u8; 16];
            out[..8].copy_from_slice(&a.to_le_bytes());
            out[8..].copy_from_slice(&c.to_le_bytes());
            let _ = sc::sys_write(env[1], out.as_ptr(), 16);
            sc::sys_exit(0);
        }
        let mut out = [0u8; 16];
        let mut g = 0usize;
        while g < 16 {
            let k = sc::sys_read(env[0], out[g..].as_mut_ptr(), 16 - g);
            if k <= 0 { break; }
            g += k as usize;
        }
        if emisor > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(emisor as i32, &mut st, 0); }
        if g == 16 {
            r1 = i64::from_le_bytes([out[0], out[1], out[2], out[3], out[4], out[5], out[6], out[7]]);
            r2 = i64::from_le_bytes([out[8], out[9], out[10], out[11], out[12], out[13], out[14], out[15]]);
        } else {
            f |= 1 << 5;
        }
    }
    let r3 = if d_1001 > 0 { sc::sys_send(d_1001 as u64, 0x4967, datos.as_ptr(), 4) } else { i64::MIN };
    let _ = sc::sys_write(orden[1], [1u8, 1u8].as_ptr(), 2);
    let (mut n_root, mut n_1001) = (u8::MAX, u8::MAX);
    let mut rb = [0u8; 4];
    let mut g = 0usize;
    while g < 4 {
        let k = sc::sys_read(res[0], rb[g..].as_mut_ptr(), 4 - g);
        if k <= 0 { break; }
        g += k as usize;
    }
    for i in 0..g / 2 {
        if rb[2 * i] == 0 { n_root = rb[2 * i + 1]; } else { n_1001 = rb[2 * i + 1]; }
    }
    for d in [d_root, d_1001] {
        if d > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(d as i32, &mut st, 0); }
    }
    println!("[T4967-SONDA] SYS_SEND 1001->root={} 1001->1001={} root->1001={}; buzon de root={} buzon de 1001={} (esperado -1, 0, 0; 0 y 2)", r1, r2, r3, n_root, n_1001);
    if r1 != -1 { f |= 1; }
    if n_root != 0 { f |= 2; }
    if r2 != 0 { f |= 4; }
    if r3 != 0 { f |= 8; }
    if n_1001 != 2 { f |= 16; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-178, RFC-0014] read de un extremo de socketpair sin tope de 128 bytes
// ═══════════════════════════════════════════════════════════════════════════════

/// Byte i del patron que escribe el hijo de la TEST 4968.
fn t178_patron(i: usize) -> u8 { (i.wrapping_mul(31).wrapping_add(7) & 0xff) as u8 }

/// Hijo de la TEST 4968: escribe `n` bytes del patron en `fd` y termina.
/// Sale con 4 si una escritura falla.
fn t178_escritor(fd: i32, n: usize) -> ! {
    use portix_rt::syscall as sc;
    let mut b = [0u8; 4096];
    let mut k = 0usize;
    while k < n {
        let c = (n - k).min(b.len());
        for j in 0..c { b[j] = t178_patron(k + j); }
        let mut hecho = 0usize;
        while hecho < c {
            let w = sc::sys_write(fd, b[hecho..c].as_ptr(), c - hecho);
            if w <= 0 { sc::sys_exit(4); }
            hecho += w as usize;
        }
        k += c;
    }
    sc::sys_exit(0);
}

/// TEST 4968: dos montajes con socketpair(AF_UNIX, SOCK_STREAM).
/// 1) El hijo escribe 4000 bytes (caben en el bufer) y muere; el padre espera
///    al hijo y lee con count 8192: Linux devuelve los 4000 de una vez y luego
///    EOF. Antes del arreglo la primera lectura daba 128.
/// 2) Como libuv: el hijo escribe 16512 bytes; el padre, lento (20 ms entre
///    vueltas), hace poll y read de 8192 y para en EOF o cuando una lectura
///    corta llega con POLLHUP (asi decide libuv que no queda nada). Deben
///    llegar los 16512.
/// Bits: 0 sin montaje, 1 la primera lectura no dio 4000, 2 datos distintos,
/// 3 la segunda lectura no dio EOF, 4 el hijo no pudo escribir, 5 como libuv
/// no llegaron los 16512.
pub(crate) fn t178_sonda_socketpair() -> u32 {
    use portix_rt::syscall as sc;
    let mut f = 0u32;
    let mut buf = [0u8; 8192];

    // 1) Lectura tras morir el escritor.
    let (s0, s1) = match portix_rt::socketpair(1, 1, 0) { Ok(p) => p, Err(_) => return 1 };
    let h = sc::sys_fork();
    if h == 0 { let _ = sc::sys_close(s0); t178_escritor(s1, 4000); }
    let _ = sc::sys_close(s1);
    if h <= 0 { return 1; }
    let mut st = 0i32;
    let _ = sc::sys_waitpid(h as i32, &mut st, 0);
    if st != 0 { f |= 16; }
    let n1 = sc::sys_read(s0, buf.as_mut_ptr(), buf.len());
    if n1 != 4000 { f |= 2; }
    if n1 > 0 {
        for i in 0..n1 as usize { if buf[i] != t178_patron(i) { f |= 4; break; } }
    }
    let n2 = sc::sys_read(s0, buf.as_mut_ptr(), buf.len());
    if n2 != 0 { f |= 8; }
    let _ = sc::sys_close(s0);

    // 2) Lectura como libuv mientras el hijo escribe.
    const TOTAL: usize = 16512;
    let (a0, a1) = match portix_rt::socketpair(1, 1, 0) { Ok(p) => p, Err(_) => return f | 1 };
    let h2 = sc::sys_fork();
    if h2 == 0 { let _ = sc::sys_close(a0); t178_escritor(a1, TOTAL); }
    let _ = sc::sys_close(a1);
    if h2 <= 0 { return f | 1; }
    let mut total = 0usize;
    let mut malos = 0usize;
    let mut vueltas = 0u32;
    loop {
        vueltas += 1;
        if vueltas > 200_000 { break; }
        // Un lector lento (como CMake, que trabaja entre lectura y lectura):
        // el hijo llena el bufer y muere con datos en cola.
        sc::sys_sleep(2);
        let mut pfd = portix_rt::syscall::PollFd { fd: a0, events: 1, revents: 0 };
        let r = sc::sys_poll(&mut pfd, 1, 5000);
        if r <= 0 { break; }
        let n = sc::sys_read(a0, buf.as_mut_ptr(), buf.len());
        if n == 0 { break; }
        if n < 0 { continue; }
        for i in 0..n as usize { if buf[i] != t178_patron(total + i) { malos += 1; } }
        total += n as usize;
        if (n as usize) < buf.len() && (pfd.revents & 0x10) != 0 { break; } // POLLHUP
    }
    let mut st2 = 0i32;
    let _ = sc::sys_waitpid(h2 as i32, &mut st2, 0);
    if st2 != 0 { f |= 16; }
    if total != TOTAL { f |= 32; }
    if malos != 0 { f |= 4; }
    let _ = sc::sys_close(a0);
    println!("[T4968-SONDA] socketpair: primera lectura={} segunda={} (esperado 4000 y 0); como libuv={} de {} bytes, {} distintos", n1, n2, total, TOTAL, malos);
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-179, RFC-0014] Relleno perezoso de un mmap de fichero desde un intento
// ═══════════════════════════════════════════════════════════════════════════════

const T179_RUTA: &[u8] = b"/t4969.dat\0";
const T179_PAGINAS: usize = 3;

/// Byte i del fichero de la TEST 4969 (la ruta va al principio de la pagina 1).
fn t179_byte(i: usize) -> u8 {
    let r = T179_RUTA.len();
    if i >= 4096 && i < 4096 + r { return T179_RUTA[i - 4096]; }
    (i.wrapping_mul(13).wrapping_add(101) % 251) as u8 | 1
}

/// Campo `nombre` de la linea `mmap_fichero_perezoso:` de /proc/smp.
fn t179_campo_smp(nombre: &str) -> Option<u64> {
    let t = portix_rt::fs::read_to_string("/proc/smp").ok()?;
    let l = t.lines().find(|l| l.starts_with("mmap_fichero_perezoso:"))?;
    let mut it = l.split_whitespace();
    while let Some(w) = it.next() { if w == nombre { return it.next()?.parse().ok(); } }
    None
}

/// stat(2) por la ABI de Linux (instruccion `syscall`): es la que se intenta
/// sin el cerrojo grande; `int 0x80` (ABI propia) va siempre con el.
fn t179_stat_linux(ruta: usize, st: &mut [u8; 144]) -> i64 {
    let r: i64;
    unsafe {
        core::arch::asm!("syscall", inlateout("rax") 4i64 => r, in("rdi") ruta, in("rsi") st.as_mut_ptr() as u64,
            lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    r
}

/// TEST 4969 (en un hijo recien creado: proceso sin hilos, root).
/// 1) Escribe /t4969.dat (ext2) de 3 paginas con la ruta al principio de la 1,
///    lo lleva al disco (sync) y vacia las caches (drop_caches = 3).
/// 2) Lo mapea privado de solo lectura sin tocarlo y hace stat(2) por la ABI
///    de Linux con la ruta DENTRO de la pagina 1: el nucleo la materializa al
///    copiar la ruta, en el intento sin cerrojo grande, y ext2 no tiene el
///    bloque. Antes: pagina a cero, ruta vacia, -ENOENT. Ahora: el intento se
///    aborta, el stat se repite con el cerrojo y lee del disco.
/// 3) Comprueba las 3 paginas contra el fichero.
/// Bits: 0 sin montaje, 1 el stat fallo, 2 la pagina 1 no trae el fichero,
/// 3 las paginas 0 o 2 no traen el fichero.
pub(crate) fn t179_sonda_relleno() -> u32 {
    use portix_rt::syscall as sc;
    const TAM: usize = T179_PAGINAS * 4096;
    let mut datos = alloc::vec![0u8; TAM];
    for i in 0..TAM { datos[i] = t179_byte(i); }
    let _ = sc::sys_unlink(T179_RUTA.as_ptr());
    if portix_rt::fs::write("/t4969.dat", &datos).is_err() { return 1; }
    let _ = sc::sys_sync();
    let aplazados0 = t179_campo_smp("rellenos_aplazados").unwrap_or(0);
    if portix_rt::fs::write("/proc/sys/vm/drop_caches", b"3").is_err() { let _ = sc::sys_unlink(T179_RUTA.as_ptr()); return 1; }
    let fd = sc::sys_open(T179_RUTA.as_ptr(), 0);
    if fd < 0 { let _ = sc::sys_unlink(T179_RUTA.as_ptr()); return 1; }
    let base = sc::sys_mmap_file(0, TAM, 1, 2, fd as i32); // PROT_READ, MAP_PRIVATE
    let _ = sc::sys_close(fd as i32);
    if base <= 0 || (base as u64) >= 0xFFFF_F000_0000_0000 { let _ = sc::sys_unlink(T179_RUTA.as_ptr()); return 1; }
    let base = base as usize;
    let mut f = 0u32;
    let mut st = [0u8; 144];
    let r = t179_stat_linux(base + 4096, &mut st);
    if r != 0 { f |= 2; }
    let mut malos1 = 0usize;
    let mut malos02 = 0usize;
    for i in 0..TAM {
        let b = unsafe { core::ptr::read_volatile((base + i) as *const u8) };
        if b != datos[i] { if i / 4096 == 1 { malos1 += 1; } else { malos02 += 1; } }
    }
    if malos1 != 0 { f |= 4; }
    if malos02 != 0 { f |= 8; }
    let aplazados1 = t179_campo_smp("rellenos_aplazados").unwrap_or(0);
    let _ = sc::sys_munmap(base, TAM);
    let _ = sc::sys_unlink(T179_RUTA.as_ptr());
    println!("[T4969-SONDA] stat de la ruta mapeada={} (esperado 0); bytes distintos: pagina 1={} paginas 0 y 2={}; rellenos aplazados en intentos: {}", r, malos1, malos02, aplazados1.saturating_sub(aplazados0));
    f
}

// ── [T-172] utimensat, utimes, setrlimit, prlimit64, fchown, process_madvise y mknod ──

const T172_UTIME_NOW: i64 = (1 << 30) - 1;
const T172_UTIME_OMIT: i64 = (1 << 30) - 2;

/// (uid, gid, atime, mtime, ctime) de `ruta` (con su NUL), o None.
fn t172_stat(ruta: &[u8]) -> Option<(u32, u32, i64, i64, i64)> {
    use portix_rt::syscall as sc;
    let mut st = [0u8; 256];
    if sc::sys_stat(ruta.as_ptr(), st.as_mut_ptr()) < 0 { return None; }
    let u32_en = |o: usize| u32::from_le_bytes([st[o], st[o + 1], st[o + 2], st[o + 3]]);
    let i64_en = |o: usize| { let mut b = [0u8; 8]; b.copy_from_slice(&st[o..o + 8]); i64::from_le_bytes(b) };
    Some((u32_en(28), u32_en(32), i64_en(72), i64_en(88), i64_en(104)))
}

pub(crate) fn t172_borrar(rutas: &[&[u8]]) {
    for r in rutas { let _ = portix_rt::syscall::sys_unlink(r.as_ptr()); }
}

/// Crea (o vacía) `ruta` con el modo dado; true si existe al final.
fn t172_crear(ruta: &[u8], modo: u32) -> bool {
    use portix_rt::syscall as sc;
    let fd = sc::sys_open(ruta.as_ptr(), 0x42);
    if fd < 0 { return false; }
    let _ = sc::sys_close(fd as i32);
    let _ = sc::sys_chmod(ruta.as_ptr(), modo);
    t172_stat(ruta).is_some()
}

fn t172_utimensat(dirfd: i32, ruta: *const u8, t: Option<[i64; 4]>) -> i64 {
    match t {
        Some(v) => portix_rt::syscall::sys_utimensat(dirfd, ruta, v.as_ptr() as *const portix_rt::syscall::TimeVal, 0),
        None => portix_rt::syscall::sys_utimensat(dirfd, ruta, core::ptr::null(), 0),
    }
}

/// TEST 4970, root: por cada sistema (ramfs, ext2), fechas explícitas,
/// UTIME_OMIT, futimens y NULL. Deja los ficheros 0644 (y los «2» 0666) de
/// root para la sonda de uid 1001.
pub(crate) fn t172_utimensat_root() -> u32 {
    use portix_rt::syscall as sc;
    let mut f = 0u32;
    let rutas: [(&[u8], &[u8]); 2] = [(b"/tmp/t172_ut\0", b"/tmp/t172_ut2\0"), (b"/t172_ut.dat\0", b"/t172_ut2.dat\0")];
    for (i, (ruta, ruta2)) in rutas.iter().enumerate() {
        if !t172_crear(ruta, 0o644) || !t172_crear(ruta2, 0o666) { f |= 1 << i; continue; }
        let r1 = t172_utimensat(-100, ruta.as_ptr(), Some([1_600_000_000, 0, 1_700_000_000, 0]));
        let s1 = t172_stat(ruta);
        if r1 != 0 { f |= 1 << i; }
        match s1 {
            Some((_, _, a, m, c)) => {
                if a != 1_600_000_000 || m != 1_700_000_000 { f |= 4 << i; }
                if c <= 1_700_000_000 { f |= 16 << i; }
            }
            None => f |= 4 << i,
        }
        // UTIME_OMIT en atime: solo cambia mtime.
        let r2 = t172_utimensat(-100, ruta.as_ptr(), Some([5, T172_UTIME_OMIT, 1_650_000_000, 0]));
        let ok2 = r2 == 0 && matches!(t172_stat(ruta), Some((_, _, 1_600_000_000, 1_650_000_000, _)));
        // futimens: utimensat(fd, NULL, ...).
        let fd = sc::sys_open(ruta.as_ptr(), 2);
        let r3 = if fd >= 0 { t172_utimensat(fd as i32, core::ptr::null(), Some([1_610_000_000, 0, 1_610_000_001, 0])) } else { -99 };
        if fd >= 0 { let _ = sc::sys_close(fd as i32); }
        let ok3 = r3 == 0 && matches!(t172_stat(ruta), Some((_, _, 1_610_000_000, 1_610_000_001, _)));
        // UTIME_NOW en mtime con atime explícita; después NULL: las dos a ahora.
        let r4 = t172_utimensat(-100, ruta.as_ptr(), Some([1_620_000_000, 0, 0, T172_UTIME_NOW]));
        let ok4 = r4 == 0 && matches!(t172_stat(ruta), Some((_, _, 1_620_000_000, m, _)) if m > 1_700_000_000);
        let _ = t172_utimensat(-100, ruta.as_ptr(), Some([1_600_000_000, 0, 1_700_000_000, 0]));
        let r5 = t172_utimensat(-100, ruta.as_ptr(), None);
        let ok5 = r5 == 0 && matches!(t172_stat(ruta), Some((_, _, a, m, _)) if a > 1_700_000_000 && m > 1_700_000_000);
        // Para la sonda: fechas conocidas otra vez.
        let _ = t172_utimensat(-100, ruta.as_ptr(), Some([1_600_000_000, 0, 1_700_000_000, 0]));
        let _ = t172_utimensat(-100, ruta2.as_ptr(), Some([1_600_000_000, 0, 1_700_000_000, 0]));
        println!("[T4970-SONDA] root {}: explicito={} stat={:?} omit={} futimens={} now={} null={}",
            core::str::from_utf8(&ruta[..ruta.len() - 1]).unwrap_or("?"), r1, s1, r2, r3, r4, r5);
        if !(ok2 && ok3 && ok4 && ok5) { f |= 64; }
    }
    f
}

/// TEST 4970, como uid 1001 sobre los ficheros de root.
pub(crate) fn t172_sonda_utimensat(_r: i32) -> u32 {
    let mut f = 0u32;
    let rutas: [(&[u8], &[u8]); 2] = [(b"/tmp/t172_ut\0", b"/tmp/t172_ut2\0"), (b"/t172_ut.dat\0", b"/t172_ut2.dat\0")];
    for (ruta, ruta2) in rutas.iter() {
        let e = t172_utimensat(-100, ruta.as_ptr(), Some([1, 0, 2, 0]));
        let tras_e = t172_stat(ruta);
        let n = t172_utimensat(-100, ruta.as_ptr(), None);
        let e2 = t172_utimensat(-100, ruta2.as_ptr(), Some([1, 0, 2, 0]));
        let n2 = t172_utimensat(-100, ruta2.as_ptr(), None);
        let tras_n2 = t172_stat(ruta2);
        println!("[T4970-SONDA] uid=1001 {}: explicito={} (EPERM) stat={:?} ahora={} (EACCES); 0666: explicito={} (EPERM) ahora={} (0) stat={:?}",
            core::str::from_utf8(&ruta[..ruta.len() - 1]).unwrap_or("?"), e, tras_e, n, e2, n2, tras_n2);
        if e != -1 || e2 != -1 { f |= 1; }
        if !matches!(tras_e, Some((_, _, 1_600_000_000, 1_700_000_000, _))) { f |= 2; }
        if n != -13 { f |= 4; }
        if n2 != 0 { f |= 8; }
        if !matches!(tras_n2, Some((_, _, _, m, _)) if m > 1_700_000_000) { f |= 16; }
    }
    f
}

fn t172_utimes(ruta: &[u8], t: Option<[i64; 4]>) -> i32 {
    match t {
        Some(v) => portix_rt::syscall::sys_utimes(ruta.as_ptr(), v.as_ptr() as *const portix_rt::syscall::Timespec),
        None => portix_rt::syscall::sys_utimes(ruta.as_ptr(), core::ptr::null()),
    }
}

/// TEST 4971, root.
pub(crate) fn t172_utimes_root() -> u32 {
    let mut f = 0u32;
    let rutas: [&[u8]; 2] = [b"/tmp/t172_um\0", b"/t172_um.dat\0"];
    for (i, ruta) in rutas.iter().enumerate() {
        if !t172_crear(ruta, 0o644) { f |= 1 << i; continue; }
        let r1 = t172_utimes(ruta, Some([1_500_000_000, 0, 1_500_000_001, 999_999]));
        let s1 = t172_stat(ruta);
        if r1 != 0 { f |= 1 << i; }
        if !matches!(s1, Some((_, _, 1_500_000_000, 1_500_000_001, _))) { f |= 4 << i; }
        let r2 = t172_utimes(ruta, None);
        let s2 = t172_stat(ruta);
        if r2 != 0 || !matches!(s2, Some((_, _, a, m, _)) if a > 1_700_000_000 && m > 1_700_000_000) { f |= 16 << i; }
        let r3 = t172_utimes(ruta, Some([1, 1_000_000, 2, 0]));
        if r3 != -22 { f |= 64; }
        let _ = t172_utimes(ruta, Some([1_500_000_000, 0, 1_500_000_001, 0]));
        println!("[T4971-SONDA] root {}: utimes={} stat={:?} null={} stat={:?} usec_malo={} (EINVAL)",
            core::str::from_utf8(&ruta[..ruta.len() - 1]).unwrap_or("?"), r1, s1, r2, s2, r3);
    }
    f
}

/// TEST 4971, como uid 1001.
pub(crate) fn t172_sonda_utimes(_r: i32) -> u32 {
    let mut f = 0u32;
    let rutas: [&[u8]; 2] = [b"/tmp/t172_um\0", b"/t172_um.dat\0"];
    for ruta in rutas.iter() {
        let e = t172_utimes(ruta, Some([1, 0, 2, 0]));
        let s = t172_stat(ruta);
        println!("[T4971-SONDA] uid=1001 {}: utimes explicito={} (EPERM) stat={:?}",
            core::str::from_utf8(&ruta[..ruta.len() - 1]).unwrap_or("?"), e, s);
        if e != -1 { f |= 1; }
        if !matches!(s, Some((_, _, 1_500_000_000, 1_500_000_001, _))) { f |= 2; }
    }
    f
}

fn t172_getrlimit(recurso: i32) -> (i32, u64, u64) {
    let mut l = portix_rt::syscall::Rlimit::default();
    let r = portix_rt::syscall::sys_getrlimit(recurso, &mut l);
    (r, l.rlim_cur, l.rlim_max)
}

fn t172_setrlimit(recurso: i32, cur: u64, max: u64) -> i32 {
    let l = portix_rt::syscall::Rlimit { rlim_cur: cur, rlim_max: max };
    portix_rt::syscall::sys_setrlimit(recurso, &l)
}

/// TEST 4972, en un hijo de root (no toca los límites de test_posix).
pub(crate) fn t172_sonda_setrlimit() -> u32 {
    use portix_rt::syscall as sc;
    let mut f = 0u32;
    let s1 = t172_setrlimit(1, 1 << 20, 1 << 21); // RLIMIT_FSIZE
    let g1 = t172_getrlimit(1);
    if s1 != 0 { f |= 1; }
    if g1 != (0, 1 << 20, 1 << 21) { f |= 2; }
    let h = sc::sys_fork();
    if h == 0 {
        let g = t172_getrlimit(1);
        sc::sys_exit(if g == (0, 1 << 20, 1 << 21) { 0 } else { 1 });
    }
    let mut st = 0i32;
    if h <= 0 || sc::sys_waitpid(h as i32, &mut st, 0) < 0 || st != 0 { f |= 4; }
    let s3 = t172_setrlimit(3, 4 << 20, 8 << 20); // RLIMIT_STACK
    let g3 = t172_getrlimit(3);
    if s3 != 0 || g3 != (0, 4 << 20, 8 << 20) { f |= 8; }
    let s4 = t172_setrlimit(1, 1 << 21, 1 << 20);
    if s4 != -22 { f |= 16; }
    let soy = portix_rt::setresuid(1001, 1001, 1001).is_ok() && portix_rt::geteuid() == 1001;
    let (s5, s6, g7) = if soy {
        (t172_setrlimit(1, 1 << 19, 1 << 20), t172_setrlimit(1, 1 << 19, 1 << 21), t172_getrlimit(1))
    } else { (-99, -99, (-99, 0, 0)) };
    if !soy { f |= 256; }
    if s5 != 0 { f |= 32; }
    if s6 != -1 { f |= 64; }
    if g7 != (0, 1 << 19, 1 << 20) { f |= 128; }
    println!("[T4972-SONDA] setrlimit(FSIZE)={} getrlimit={:?} hijo_estado={} setrlimit(STACK)={} getrlimit={:?} blando>duro={} (EINVAL); uid 1001: bajar={} subir={} (EPERM) getrlimit={:?}",
        s1, g1, st, s3, g3, s4, s5, s6, g7);
    f
}

/// TEST 4973, como uid 1001 (R es un proceso de root).
pub(crate) fn t172_sonda_prlimit(r: i32) -> u32 {
    use portix_rt::syscall as sc;
    let mut f = 0u32;
    let mut v = sc::RLimit64::default();
    let leer_r = sc::sys_prlimit64(r, 4, core::ptr::null(), &mut v);
    if leer_r != -1 { f |= 1; }
    let bajar = sc::RLimit64 { rlim_cur: 0, rlim_max: 4096 };
    let b = sc::sys_prlimit64(0, 4, &bajar, core::ptr::null_mut());
    if b != 0 { f |= 2; }
    let mut propio = sc::RLimit64::default();
    let _ = sc::sys_prlimit64(0, 4, core::ptr::null(), &mut propio);
    if propio.rlim_cur != 0 || propio.rlim_max != 4096 { f |= 4; }
    let subir = sc::RLimit64 { rlim_cur: 0, rlim_max: 8192 };
    let s = sc::sys_prlimit64(0, 4, &subir, core::ptr::null_mut());
    if s != -1 { f |= 8; }
    println!("[T4973-SONDA] uid=1001 leer R={} (EPERM) bajar propio={} propio={}/{} subir={} (EPERM)",
        leer_r, b, propio.rlim_cur, propio.rlim_max, s);
    f
}

/// Como `t163_como_1001`, con gid 1002 (real, efectivo y guardado) y el grupo
/// suplementario 1003.
pub(crate) fn t172_como_1001_grupos(sonda: fn(i32) -> u32) -> u32 {
    use portix_rt::syscall as sc;
    let mut pr = [0i32; 2];
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { return u32::MAX; }
    let p = sc::sys_fork();
    if p == 0 {
        let _ = sc::sys_close(pr[0]);
        let _ = portix_rt::setgroups(&[1003]);
        let _ = portix_rt::setresgid(1002, 1002, 1002);
        let _ = portix_rt::setresuid(1001, 1001, 1001);
        let f = if portix_rt::geteuid() == 1001 && sc::sys_getegid() == 1002 { sonda(0) } else { u32::MAX - 1 };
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

/// TEST 4974, root: fchown de un fichero de ext2 (antes solo ramfs). Lo deja
/// de 1001:1002 para la sonda.
pub(crate) fn t172_fchown_root() -> u32 {
    use portix_rt::syscall as sc;
    let mut f = 0u32;
    let ruta = b"/t172_fc.dat\0";
    if !t172_crear(ruta, 0o644) { return 3; }
    let fd = sc::sys_open(ruta.as_ptr(), 0);
    let r = if fd >= 0 { sc::sys_fchown(fd as i32, 1001, 1002) } else { -99 };
    if fd >= 0 { let _ = sc::sys_close(fd as i32); }
    let s = t172_stat(ruta);
    if r != 0 { f |= 1; }
    if !matches!(s, Some((1001, 1002, _, _, _))) { f |= 2; }
    println!("[T4974-SONDA] root fchown(ext2, 1001, 1002)={} stat={:?}", r, s);
    f
}

/// TEST 4974, como uid 1001, gid 1002, grupo suplementario 1003.
pub(crate) fn t172_sonda_fchown(_r: i32) -> u32 {
    use portix_rt::syscall as sc;
    let mut f = 0u32;
    let ruta = b"/tmp/t172_fc\0";
    let _ = sc::sys_unlink(ruta.as_ptr());
    let fd = sc::sys_open(ruta.as_ptr(), 0x42);
    if fd < 0 { return 64; }
    let fd = fd as i32;
    let a = sc::sys_fchown(fd, u32::MAX, 1003);
    let sa = t172_stat(ruta);
    let b = sc::sys_fchown(fd, u32::MAX, 1004);
    let c = sc::sys_fchown(fd, 0, u32::MAX);
    let _ = sc::sys_close(fd);
    let raiz = sc::sys_open(b"/etc/hostname\0".as_ptr(), 0);
    let d = if raiz >= 0 { sc::sys_fchown(raiz as i32, u32::MAX, 1002) } else { -99 };
    if raiz >= 0 { let _ = sc::sys_close(raiz as i32); }
    let e2 = sc::sys_open(b"/t172_fc.dat\0".as_ptr(), 0);
    let e = if e2 >= 0 { sc::sys_fchown(e2 as i32, u32::MAX, 1003) } else { -99 };
    if e2 >= 0 { let _ = sc::sys_close(e2 as i32); }
    let se = t172_stat(b"/t172_fc.dat\0");
    println!("[T4974-SONDA] uid=1001 gid=1002 (+1003): fchown(propio, -1, 1003)={} stat={:?} grupo 1004={} (EPERM) dueno 0={} (EPERM) /etc/hostname={} (EPERM) ext2 propio a 1003={} stat={:?}",
        a, sa, b, c, d, e, se);
    if a != 0 { f |= 1; }
    if !matches!(sa, Some((1001, 1003, _, _, _))) { f |= 2; }
    if b != -1 { f |= 4; }
    if c != -1 { f |= 8; }
    if d != -1 { f |= 16; }
    if e != 0 || !matches!(se, Some((1001, 1003, _, _, _))) { f |= 32; }
    f
}

/// TEST 4975, como uid 1001 (R es un proceso de root).
pub(crate) fn t172_sonda_madvise(r: i32) -> u32 {
    use portix_rt::syscall as sc;
    let mut f = 0u32;
    let mut pagina = alloc::vec![0u8; 4096];
    let iov = [portix_rt::IoVec { iov_base: pagina.as_mut_ptr(), iov_len: 4096 }];
    let pr = sc::sys_pidfd_open(r, 0);
    let yo = sc::sys_pidfd_open(sc::sys_getpid() as i32, 0);
    if pr < 0 || yo < 0 { f |= 4; }
    let a = if pr >= 0 { sc::sys_process_madvise(pr as i32, iov.as_ptr(), 1, portix_rt::MADV_WILLNEED, 0) } else { -99 };
    let b = if yo >= 0 { sc::sys_process_madvise(yo as i32, iov.as_ptr(), 1, portix_rt::MADV_WILLNEED, 0) } else { -99 };
    if pr >= 0 { let _ = sc::sys_close(pr as i32); }
    if yo >= 0 { let _ = sc::sys_close(yo as i32); }
    println!("[T4975-SONDA] uid=1001 process_madvise(R)={} (EPERM) sobre si mismo={} (EINVAL)", a, b);
    if a != -1 { f |= 1; }
    if b != -22 { f |= 2; }
    f
}

/// TEST 4976, root: mknod y mknodat de bloques en ramfs y ext2.
pub(crate) fn t172_mknod_bloques() -> u32 {
    use portix_rt::syscall as sc;
    let mut f = 0u32;
    t172_borrar(&[b"/tmp/t172_blk\0", b"/tmp/t172_blk2\0", b"/t172_blk.dat\0"]);
    let a = sc::sys_mknod(b"/tmp/t172_blk\0".as_ptr(), 0o060600, 0x800);
    let qa = t172_stat(b"/tmp/t172_blk\0").is_some();
    let b = sc::sys_mknodat(-100, b"/tmp/t172_blk2\0".as_ptr(), 0o060600, 0x800);
    let qb = t172_stat(b"/tmp/t172_blk2\0").is_some();
    let c = sc::sys_mknod(b"/t172_blk.dat\0".as_ptr(), 0o060600, 0x800);
    let qc = t172_stat(b"/t172_blk.dat\0").is_some();
    println!("[T4976-SONDA] root mknod(/tmp, S_IFBLK)={} nodo={} mknodat(/tmp)={} nodo={} mknod(ext2)={} nodo={} (EPERM y sin nodo)", a, qa, b, qb, c, qc);
    if a != -1 { f |= 1; }
    if qa { f |= 2; }
    if b != -1 { f |= 4; }
    if qb { f |= 8; }
    if c != -1 { f |= 16; }
    if qc { f |= 32; }
    f
}

/// TEST 4976, como uid 1001.
pub(crate) fn t172_sonda_mknod(_r: i32) -> u32 {
    use portix_rt::syscall as sc;
    let a = sc::sys_mknod(b"/tmp/t172_blk\0".as_ptr(), 0o060600, 0x800);
    let q = t172_stat(b"/tmp/t172_blk\0").is_some();
    println!("[T4976-SONDA] uid=1001 mknod(S_IFBLK)={} nodo={} (EPERM y sin nodo)", a, q);
    let mut f = 0u32;
    if a != -1 { f |= 1; }
    if q { f |= 2; }
    f
}
