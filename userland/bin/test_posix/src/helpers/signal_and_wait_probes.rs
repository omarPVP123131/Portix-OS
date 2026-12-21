//! Sondas de señales, futex y espera (T-190, T-207, T-210, T-211), de init como pid 1 (T-166) y los datos de mount (T-090).
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

/// 4993: SYS_RECV en bucle, sin plazo.
pub(crate) fn t190_body_recv(notice: i32) {
    use portix_rt::syscall as sc;
    let _ = sc::sys_write(notice, b"l".as_ptr(), 1);
    let mut b = [0u8; 64];
    loop { let _ = sc::sys_recv(b.as_mut_ptr(), 64, 0); }
}

/// 4994: un solo SYS_RECV con manejador de SIGUSR1. Sale con 10 si vuelve sin
/// mensaje (0) y el manejador ya corrio; 11 con mensaje; 12 sin manejador; 13 otro.
pub(crate) fn t190_body_recv_handler(notice: i32) {
    use portix_rt::syscall as sc;
    t190_usr1_handler();
    let _ = sc::sys_write(notice, b"l".as_ptr(), 1);
    let mut b = [0u8; 64];
    let r = sc::sys_recv(b.as_mut_ptr(), 64, 0);
    let h = SIG_LAST.load(Ordering::SeqCst);
    sc::sys_exit(if r == 0 && h == 10 { 10 } else if r > 0 { 11 } else if h != 10 { 12 } else { 13 });
}

/// Suelta a un hijo bloqueado en SYS_RECV con un mensaje (SYS_SEND lo
/// despierta) y lo recoge. Devuelve su estado.
pub(crate) fn t190_release_recv(c: i64) -> Option<i32> {
    use portix_rt::syscall as sc;
    let d = [0x90u8, 0x41, 0, 0];
    let _ = sc::sys_send(c as u64, 0x4993, d.as_ptr(), 4);
    let mut st = 0i32;
    for _ in 0..100 {
        if sc::sys_waitpid(c as i32, &mut st, 1) == c { return Some(st); }
        let _ = sc::sys_send(c as u64, 0x4993, d.as_ptr(), 4);
        sc::sys_sleep(2);
    }
    None
}

/// Nieto que duerme 2 s: el hijo lo espera con waitpid. El hijo hace antes
/// `setpgid(0, 0)`, asi que el nieto queda en el grupo del hijo y el padre lo
/// mata con `kill(-hijo, 9)` al acabar (`t190_kill_group`) para no esperar
/// esos 2 s: un nieto vivo comparte paginas COW con test_posix y la TEST 4904
/// mide que el padre es el ultimo dueno. Al morir, al nieto huerfano lo recoge
/// el pid 1 (TEST 4999); antes de T-190 se quedaba Zombie para siempre con sus
/// paginas.
fn t190_grandchild() -> i64 {
    use portix_rt::syscall as sc;
    let _ = sc::sys_setpgid(0, 0);
    let g = sc::sys_fork();
    if g == 0 { sc::sys_sleep(200); sc::sys_exit(0); }
    g
}

/// Mata el grupo del hijo de la TEST 4995/4996 (el nieto que quede) y le da
/// unos ticks para salir.
pub(crate) fn t190_kill_group(c: i64) {
    if c > 0 { let _ = portix_rt::syscall::sys_kill(-(c as i32), 9); portix_rt::syscall::sys_sleep(5); }
}

/// 4995: waitpid sin WNOHANG de un nieto que tarda 2 s.
pub(crate) fn t190_body_waitpid(notice: i32) {
    use portix_rt::syscall as sc;
    let g = t190_grandchild();
    if g <= 0 { sc::sys_exit(6); }
    let _ = sc::sys_write(notice, b"l".as_ptr(), 1);
    let mut st = 0i32;
    let r = sc::sys_waitpid(g as i32, &mut st, 0);
    sc::sys_exit(if r == g { 0 } else { 7 });
}

/// 4996: lo mismo con manejador de SIGUSR1. Sale con 10 si waitpid dio EINTR
/// con el manejador ya ejecutado; 11 si recogio al nieto; 12 otro.
pub(crate) fn t190_body_waitpid_handler(notice: i32) {
    use portix_rt::syscall as sc;
    t190_usr1_handler();
    let g = t190_grandchild();
    if g <= 0 { sc::sys_exit(6); }
    let _ = sc::sys_write(notice, b"l".as_ptr(), 1);
    let mut st = 0i32;
    let r = sc::sys_waitpid(g as i32, &mut st, 0);
    let h = SIG_LAST.load(Ordering::SeqCst);
    let _ = sc::sys_kill(g as i32, 9);
    let _ = sc::sys_waitpid(g as i32, &mut st, 0);
    sc::sys_exit(if r == -4 && h == 10 { 10 } else if r == g { 11 } else { 12 });
}

/// 4997: read de /dev/tty en bucle sin teclas.
pub(crate) fn t190_body_console(notice: i32) {
    use portix_rt::syscall as sc;
    let fd = sc::sys_open(b"/dev/tty\0".as_ptr(), 0);
    if fd < 0 { sc::sys_exit(4); }
    let _ = sc::sys_write(notice, b"l".as_ptr(), 1);
    let mut b = [0u8; 16];
    loop {
        let r = sc::sys_read(fd as i32, b.as_mut_ptr(), b.len());
        if r < 0 { sc::sys_exit(5); }
    }
}

/// Suelta al lector de /dev/tty con Intro por el i8042 (como la TEST 4985).
pub(crate) fn t190_release_console(c: i64) -> Option<i32> {
    use portix_rt::syscall as sc;
    let mut st = 0i32;
    let register = t186_register(0x60, 1) == 0 && t186_register(0x64, 1) == 0;
    for _ in 0..32 {
        if register { t186_drain_8042(); let _ = t191_inject(0x1C); }
        sc::sys_sleep(5);
        if sc::sys_waitpid(c as i32, &mut st, 1) == c {
            if register { t186_drain_8042(); let _ = (t186_register(0x60, 0), t186_register(0x64, 0)); }
            return Some(st);
        }
    }
    if register { let _ = (t186_register(0x60, 0), t186_register(0x64, 0)); }
    None
}

fn t190_word() -> *mut u32 { T190_PAG.load(Ordering::SeqCst) as *mut u32 }

/// 4998 (a): FUTEX_WAIT compartido sin plazo, en bucle.
fn t190_body_futex_wait(notice: i32) {
    use portix_rt::syscall as sc;
    let _ = sc::sys_write(notice, b"l".as_ptr(), 1);
    loop { let _ = sc::sys_futex(t190_word(), 0, 0, core::ptr::null(), core::ptr::null_mut(), 0); }
}

/// 4998 (b): futex_waitv de una palabra compartida sin plazo, en bucle.
fn t190_body_futex_waitv(notice: i32) {
    use portix_rt::syscall as sc;
    let w = sc::FutexWaitv { val: 0, uaddr: t190_word() as usize, flags: 2, __reserved: 0 }; // FUTEX2_SIZE_U32
    let _ = sc::sys_write(notice, b"l".as_ptr(), 1);
    loop { let _ = sc::sys_futex_waitv(&w, 1, 0, core::ptr::null(), 1); }
}

/// 4998 (c): FUTEX_LOCK_PI de un mutex cuyo dueño es el padre.
fn t190_body_futex_pi(notice: i32) {
    use portix_rt::syscall as sc;
    let _ = sc::sys_write(notice, b"l".as_ptr(), 1);
    loop {
        if sc::sys_futex(t190_word(), 6, 0, core::ptr::null(), core::ptr::null_mut(), 0) == 0 {
            let _ = sc::sys_futex(t190_word(), 7, 0, core::ptr::null(), core::ptr::null_mut(), 0);
        }
    }
}

/// TEST 4998: las tres esperas de futex sin plazo, cada una en su hijo, con
/// SIGKILL. Antes las sacaba el vigilante de 4 s y volvían a dormir (la
/// llamada repetida se reinscribia con SIGKILL pendiente).
pub(crate) fn t190_futex_test() -> Result<String, String> {
    use portix_rt::syscall as sc;
    let pag = sc::sys_mmap(0, 4096, 3, 0x21); // MAP_SHARED | MAP_ANONYMOUS
    if pag <= 0 { return Err(alloc::format!("mmap={}", pag)); }
    T190_PAG.store(pag as usize, Ordering::SeqCst);
    let yo = portix_rt::getpid() as u32;
    let cases: [(&str, fn(i32), u32); 3] = [
        ("FUTEX_WAIT", t190_body_futex_wait, 0),
        ("futex_waitv", t190_body_futex_waitv, 0),
        ("FUTEX_LOCK_PI", t190_body_futex_pi, yo),
    ];
    let mut report = String::new();
    let mut failures = String::new();
    for &(name, body, value) in cases.iter() {
        unsafe { core::ptr::write_volatile(t190_word(), value); }
        match t190_spawn(body, 9) {
            Ok((c, st, dt)) => match st {
                Some(st) if st & 0x7f == 9 => report.push_str(&alloc::format!("{} {} ticks; ", name, dt)),
                _ => {
                    // Soltarlo: FUTEX_WAKE (WAIT, waitv) o UNLOCK_PI (traspasa el mutex).
                    let mut s2 = 0i32;
                    let mut reaped = false;
                    for _ in 0..100 {
                        if value == 0 { let _ = sc::sys_futex(t190_word(), 1, 1, core::ptr::null(), core::ptr::null_mut(), 0); }
                        else if unsafe { core::ptr::read_volatile(t190_word()) } & 0x3FFF_FFFF == yo {
                            let _ = sc::sys_futex(t190_word(), 7, 0, core::ptr::null(), core::ptr::null_mut(), 0);
                        }
                        if sc::sys_waitpid(c as i32, &mut s2, 1) == c { reaped = true; break; }
                        sc::sys_sleep(2);
                    }
                    failures.push_str(&alloc::format!("{}: SIGKILL no lo saco en 1 s (estado={:?}; soltado={} {:#x}); ", name, st, reaped, s2));
                }
            },
            Err(e) => failures.push_str(&alloc::format!("{}: montaje: {}; ", name, e)),
        }
    }
    let _ = sc::sys_munmap(pag as usize, 4096);
    if failures.is_empty() { Ok(report.trim_end_matches("; ").into()) } else { Err(failures) }
}

/// [T-190, T-166, RFC-0025] TEST 4999: los huerfanos. (a) El hijo crea un
/// nieto que duerme 10 ticks y sale sin esperarlo; el nieto escribe su
/// `getppid` por la tuberia (debe ser 1: lo adopta /bin/init, como en Linux;
/// con T-190 era 0) y sale; despues `kill(nieto, 0)` debe dar ESRCH (init lo
/// recogio), no 0 (Zombie para siempre). (b) El nieto sale enseguida y el hijo
/// muere 10 ticks despues sin recogerlo: al morir el hijo, el Zombie huerfano
/// pasa al pid 1 y debe desaparecer. Antes de T-190, en los dos casos, el
/// nieto seguia Zombie con todo su espacio de direcciones.
pub(crate) fn t190_orphans() -> Result<String, String> {
    use portix_rt::syscall as sc;
    fn read_u64(fd: i32) -> Option<u64> {
        let mut b = [0u8; 8];
        let mut n = 0usize;
        while n < 8 {
            let r = portix_rt::syscall::sys_read(fd, b[n..].as_mut_ptr(), 8 - n);
            if r <= 0 { return None; }
            n += r as usize;
        }
        Some(u64::from_le_bytes(b))
    }
    // Espera hasta 1 s a que el pid deje de existir; devuelve los ticks o None.
    fn disappears(g: i64) -> Option<u64> {
        let t0 = portix_rt::syscall::sys_uptime();
        for _ in 0..50 {
            if portix_rt::syscall::sys_kill(g as i32, 0) == -3 { return Some(portix_rt::syscall::sys_uptime().wrapping_sub(t0)); }
            portix_rt::syscall::sys_sleep(2);
        }
        None
    }
    let mut out = alloc::string::String::new();
    for case in 0..2 {
        let mut p = [-1i32; 2];
        if sc::sys_pipe(p.as_mut_ptr()) != 0 { return Err("pipe".into()); }
        let c = sc::sys_fork();
        if c == 0 {
            let _ = sc::sys_close(p[0]);
            let g = sc::sys_fork();
            if g == 0 {
                if case == 0 {
                    sc::sys_sleep(10);
                    let pp = sc::sys_getppid() as u64;
                    let _ = sc::sys_write(p[1], pp.to_le_bytes().as_ptr(), 8);
                }
                sc::sys_exit(0);
            }
            let _ = sc::sys_write(p[1], (g as u64).to_le_bytes().as_ptr(), 8);
            if case == 1 { sc::sys_sleep(10); }
            sc::sys_exit(if g > 0 { 0 } else { 6 });
        }
        let _ = sc::sys_close(p[1]);
        if c <= 0 { let _ = sc::sys_close(p[0]); return Err(alloc::format!("fork={}", c)); }
        let mut st = 0i32;
        let _ = sc::sys_waitpid(c as i32, &mut st, 0);
        let g = read_u64(p[0]);
        let pp = if case == 0 { read_u64(p[0]) } else { Some(0) };
        let _ = sc::sys_close(p[0]);
        let g = match g { Some(g) if g > 0 && st == 0 => g as i64, _ => return Err(alloc::format!("caso {}: montaje (hijo {:#x}, nieto {:?})", case, st, g)) };
        let end = disappears(g);
        if case == 0 {
            let pp = pp.unwrap_or(u64::MAX);
            match end {
                Some(t) if pp == 1 => out.push_str(&alloc::format!("nieto vivo: getppid 1, recogido en {} ticks", t)),
                _ => { let _ = sc::sys_kill(g as i32, 9); return Err(alloc::format!("nieto vivo huerfano: getppid={} (debe ser 1, el pid 1 lo adopta; el hijo era {}), kill(nieto,0) tras 1 s: {}", pp as i64, c, if end.is_some() { "ESRCH" } else { "sigue existiendo (Zombie sin recoger)" })); }
            }
        } else {
            match end {
                Some(t) => out.push_str(&alloc::format!("; Zombie huerfano recogido en {} ticks", t)),
                None => return Err(alloc::format!("{}; Zombie huerfano: sigue existiendo 1 s despues de morir su padre {} (nadie lo recoge)", out, c)),
            }
        }
    }
    Ok(out)
}
/// [T-166] TEST 5018: /bin/init corre de verdad como pid 1. Hasta T-166 el
/// nucleo lo creaba bloqueado y nunca se ejecutaba. (1) En /proc/1/status,
/// SIGCHLD en `SigCgt` (bit 16 en el formato de Linux): solo lo pone init al
/// ejecutarse; antes, 0. (2) Cinco nietos huerfanos que duermen 5 ticks y
/// salen desaparecen en menos de 1 s: tras T-166 el nucleo ya no los recoge,
/// los recoge init con `waitpid`. (3) Despues, en medio segundo sin huerfanos
/// el pid 1 no gasta CPU (utime + stime de /proc/1/stat suben como mucho 2
/// ticks: espera en `rt_sigsuspend`; el init de antes giraba con `yield`) y no
/// ha muerto ni se ha parado. No se mira `State`: un proceso que espera en el
/// nucleo sin nadie mas listo en su CPU sigue alli con `hlt` y Portix lo da
/// como `R`, aunque esos ticks no le cuentan como CPU.
pub(crate) fn t166_init_reaps_orphans() -> Result<String, String> {
    use portix_rt::syscall as sc;
    const ORPHANS: usize = 5;
    const SIGCHLD_LINUX_BIT: u64 = 1 << 16;
    fn init_status_field(key: &str) -> Option<String> {
        let status = portix_rt::fs::read_to_string("/proc/1/status").ok()?;
        let line = status.lines().find(|l| l.starts_with(key))?;
        Some(line[key.len()..].trim().into())
    }
    let caught = init_status_field("SigCgt:").and_then(|v| u64::from_str_radix(&v, 16).ok());
    if caught.map_or(true, |c| c & SIGCHLD_LINUX_BIT == 0) {
        return Err(alloc::format!("/proc/1/status SigCgt={:x?}: el pid 1 no ha instalado su manejador de SIGCHLD (no se ha ejecutado)", caught));
    }
    let mut p = [-1i32; 2];
    if sc::sys_pipe(p.as_mut_ptr()) != 0 { return Err("pipe".into()); }
    let c = sc::sys_fork();
    if c == 0 {
        let _ = sc::sys_close(p[0]);
        for _ in 0..ORPHANS {
            let g = sc::sys_fork();
            if g == 0 { sc::sys_sleep(5); sc::sys_exit(0); }
            let _ = sc::sys_write(p[1], (g as u64).to_le_bytes().as_ptr(), 8);
        }
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(p[1]);
    if c <= 0 { let _ = sc::sys_close(p[0]); return Err(alloc::format!("fork={}", c)); }
    let mut st = 0i32;
    let _ = sc::sys_waitpid(c as i32, &mut st, 0);
    let mut orphans = alloc::vec::Vec::new();
    let mut b = [0u8; 8];
    while orphans.len() < ORPHANS && sc::sys_read(p[0], b.as_mut_ptr(), 8) == 8 {
        orphans.push(u64::from_le_bytes(b) as i64);
    }
    let _ = sc::sys_close(p[0]);
    if orphans.len() != ORPHANS || orphans.iter().any(|&g| g <= 0) {
        return Err(alloc::format!("montaje: nietos {:?}", orphans));
    }
    let t0 = sc::sys_uptime();
    let mut gone = false;
    for _ in 0..50 {
        if orphans.iter().all(|&g| sc::sys_kill(g as i32, 0) == -3) { gone = true; break; }
        sc::sys_sleep(2);
    }
    let ticks = sc::sys_uptime().wrapping_sub(t0);
    if !gone {
        let left: alloc::vec::Vec<i64> = orphans.iter().copied().filter(|&g| sc::sys_kill(g as i32, 0) != -3).collect();
        for &g in &left { let _ = sc::sys_kill(g as i32, 9); }
        return Err(alloc::format!("los huerfanos {:?} siguen existiendo 1 s despues de salir (nadie los recoge)", left));
    }
    // Campos 14 y 15 de /proc/1/stat (utime y stime), contados tras el nombre.
    fn init_cpu_ticks() -> Option<u64> {
        let stat = portix_rt::fs::read_to_string("/proc/1/stat").ok()?;
        let rest = &stat[stat.rfind(") ")? + 2..];
        let fields: alloc::vec::Vec<&str> = rest.split_whitespace().collect();
        Some(fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?)
    }
    let before = init_cpu_ticks();
    sc::sys_sleep(50);
    let after = init_cpu_ticks();
    let state = init_status_field("State:").unwrap_or_default();
    let spent = match (before, after) { (Some(b), Some(a)) => a.checked_sub(b), _ => None };
    if spent.map_or(true, |t| t > 2) || !(state.starts_with('S') || state.starts_with('R')) {
        return Err(alloc::format!("el pid 1 tras recoger: CPU en 50 ticks sin huerfanos={:?} (antes {:?}, despues {:?}; maximo 2) State={}", spent, before, after, state));
    }
    Ok(alloc::format!("SIGCHLD en SigCgt, {} huerfanos recogidos en {} ticks, {} ticks de CPU en medio segundo de espera, State={}", ORPHANS, ticks, spent.unwrap_or(0), state))
}

// [T-207] Un Zombie no retiene memoria: al salir se liberan sus paginas,
// tablas y pila; queda solo la ficha (pid, estado de espera, tiempos,
// rusage y la ficha de memoria de /proc/<pid>/status).
#[repr(C, align(16))]
struct T207Stack([u8; 16384]);
static mut T207_STACK: T207Stack = T207Stack([0; 16384]);
static T207_DATUM: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0x7207_7207);
/// Paginas libres segun /proc/meminfo (MemFree, el contador `marcos_libres`).
pub(crate) fn t207_free_frames() -> i64 {
    let t = read_text_file("/proc/meminfo");
    t207_field(&t, "MemFree:").map(|kb| kb / 4).unwrap_or(-1)
}
/// Primer numero tras `clave` en `txt`.
pub(crate) fn t207_field(txt: &str, key: &str) -> Option<i64> {
    let pos = txt.find(key)? + key.len();
    let mut v = 0i64;
    let mut seen = false;
    for c in txt[pos..].bytes() {
        if c.is_ascii_digit() { v = v * 10 + (c - b'0') as i64; seen = true; } else if seen { break; }
    }
    if seen { Some(v) } else { None }
}
/// Letra de estado de /proc/<pid>/stat (b'?' si no existe).
fn t207_state(pid: i64) -> u8 {
    let t = read_text_file(&alloc::format!("/proc/{}/stat", pid));
    match t.rfind(") ") { Some(p) => t.as_bytes().get(p + 2).copied().unwrap_or(b'?'), None => b'?' }
}
/// Espera hasta 2 s a que todos sean Zombie.
pub(crate) fn t207_wait_zombies(pids: &[i64]) -> bool {
    for _ in 0..100 {
        if pids.iter().all(|&p| t207_state(p) == b'Z') { return true; }
        portix_rt::syscall::sys_sleep(2);
    }
    false
}
/// Hijo: toca 2 MiB anonimos y sale con `code`. Con `thread`, antes deja un
/// hilo girando sin syscalls (en la otra CPU si la hay) y sale con exit_group
/// (con `via_rt`, el de portix-rt):
/// el hilo sigue sobre su CR3 cuando el lider pasa a Zombie.
pub(crate) fn t207_child(code: i32, thread: bool, via_rt: bool) -> ! {
    use portix_rt::syscall as sc;
    let m = sc::sys_mmap(0, 2 << 20, 3, 0x22);
    if m <= 0 { sc::sys_exit(90); }
    for i in 0..512usize { unsafe { core::ptr::write_volatile((m as usize + i * 4096) as *mut u8, 1); } }
    if thread {
        extern "C" fn spin() -> ! {
            loop { core::hint::spin_loop(); }
        }
        let flags: u64 = 0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000;
        let top = unsafe { core::ptr::addr_of_mut!(T207_STACK) as u64 + 16384 };
        let tid: i64;
        unsafe {
            core::arch::asm!(
                "syscall",
                "test rax, rax",
                "jnz 2f",
                "call {f}",
                "ud2",
                "2:",
                f = sym spin,
                inout("rax") 56i64 => tid,
                in("rdi") flags, in("rsi") top, in("rdx") 0u64,
                in("r10") 0u64, in("r8") 0u64,
                lateout("rcx") _, lateout("r11") _,
            );
        }
        if tid <= 0 { sc::sys_exit(91); }
        // Que el hilo llegue a ejecutarse (con dos CPU, en la otra).
        let t0 = sc::sys_uptime();
        while sc::sys_uptime().wrapping_sub(t0) < 5 { core::hint::spin_loop(); }
        if via_rt { sc::sys_exit_group(code); }
        // exit_group de Linux (231 por `syscall`; el 231 de int 0x80 es otra cosa).
        unsafe { core::arch::asm!("syscall", in("rax") 231u64, in("rdi") code as u64, options(noreturn)); }
    }
    sc::sys_exit(code)
}
/// Recoge `pid` con wait4 y devuelve (pid devuelto, estado, ru_maxrss en KiB).
pub(crate) fn t207_wait4(pid: i64) -> (i64, i32, i64) {
    use portix_rt::syscall as sc;
    let mut st = 0i32;
    let mut ru = sc::RUsage::default();
    let w: i64;
    unsafe {
        core::arch::asm!("syscall", inout("rax") 61i64 => w, in("rdi") pid, in("rsi") &mut st as *mut i32 as u64,
            in("rdx") 0u64, in("r10") &mut ru as *mut sc::RUsage as u64, lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    (w, st, ru.ru_maxrss)
}
/// TEST 5000: N hijos muertos sin recoger no retienen marcos; la ficha queda.
pub(crate) fn t207_zombies() -> Result<String, String> {
    use portix_rt::syscall as sc;
    const N: usize = 6;
    const PAGES: i64 = 512;
    let l0 = t207_free_frames();
    if l0 <= 0 { return Err("sin MemFree en /proc/meminfo".into()); }
    let mut children = [0i64; N];
    for i in 0..N {
        let c = sc::sys_fork();
        if c == 0 { t207_child(40 + i as i32, false, false); }
        if c <= 0 {
            for &h in children.iter().take(i) { let _ = t207_wait4(h); }
            return Err(alloc::format!("fork {} = {}", i, c));
        }
        children[i] = c;
    }
    let all_z = t207_wait_zombies(&children);
    let l1 = t207_free_frames();
    let retained = l0 - l1;
    let status_text = read_text_file(&alloc::format!("/proc/{}/status", children[0]));
    let hwm = t207_field(&status_text, "VmHWM:");
    let released = t207_field(&status_text, "Liberado:");
    let mut datum = 0u64;
    let peek = sc::sys_ptrace(2, children[0], T207_DATUM.as_ptr() as usize, &mut datum as *mut u64 as usize);
    let mut bad = alloc::string::String::new();
    let mut maxrss_min = i64::MAX;
    for (i, &h) in children.iter().enumerate() {
        let (w, st, rss) = t207_wait4(h);
        if w != h || st & 0x7f != 0 || (st >> 8) & 0xff != 40 + i as i32 {
            bad.push_str(&alloc::format!(" hijo {}: wait4={} estado={:#x};", h, w, st));
        }
        maxrss_min = maxrss_min.min(rss);
    }
    let l2 = t207_free_frames();
    let mut failures = alloc::string::String::new();
    if !all_z { failures.push_str(" no todos llegaron a Zombie en 2 s;"); }
    if retained * 4 >= N as i64 * PAGES {
        failures.push_str(&alloc::format!(" {} Zombie retienen {} paginas (tocaron {}; deben retener menos de un cuarto);", N, retained, N as i64 * PAGES));
    }
    match (hwm, released) {
        (Some(h), Some(l)) if h >= PAGES * 4 && l >= PAGES => {}
        _ => failures.push_str(&alloc::format!(" ficha del Zombie: VmHWM={:?} kB, Liberado={:?} marcos (deben ser >= {} kB y >= {});", hwm, released, PAGES * 4, PAGES)),
    }
    if peek != -3 { failures.push_str(&alloc::format!(" ptrace PEEKDATA de un Zombie = {} (debe ser ESRCH, -3);", peek)); }
    if !bad.is_empty() { failures.push_str(&bad); }
    if maxrss_min < PAGES * 4 { failures.push_str(&alloc::format!(" wait4 ru_maxrss = {} KiB (debe ser >= {});", maxrss_min, PAGES * 4)); }
    if l2 < l0 - 128 { failures.push_str(&alloc::format!(" tras recoger faltan {} paginas;", l0 - l2)); }
    if !failures.is_empty() { return Err(failures); }
    Ok(alloc::format!("{} Zombie retienen {} paginas de {} tocadas; ficha VmHWM {} kB, Liberado {} marcos; PEEKDATA ESRCH; wait4 ru_maxrss >= {} KiB",
        N, retained.max(0), N as i64 * PAGES, hwm.unwrap_or(0), released.unwrap_or(0), maxrss_min))
}
/// TEST 5002: `sys_exit_group` de portix-rt sale con su codigo y se lleva el
/// hilo (antes iba por int 0x80, donde el 231 es SHMAT, y moria con SIGSEGV).
pub(crate) fn t207_exit_group_rt() -> Result<String, String> {
    use portix_rt::syscall as sc;
    let c = sc::sys_fork();
    if c == 0 { t207_child(53, true, true); }
    if c <= 0 { return Err(alloc::format!("fork = {}", c)); }
    let (w, st, _) = t207_wait4(c);
    if w == c && st & 0x7f == 0 && (st >> 8) & 0xff == 53 {
        Ok(alloc::format!("WEXITSTATUS 53 y el hilo terminado con el grupo"))
    } else if w == c && st & 0x7f != 0 {
        Err(alloc::format!(" sys_exit_group(53) murio por la senal {} (estado {:#x}) en vez de salir con 53", st & 0x7f, st))
    } else {
        Err(alloc::format!(" wait4={} estado={:#x} (se esperaba salida 53)", w, st))
    }
}
/// TEST 5003 (T-210): SIGKILL a un proceso que nunca vuelve de una syscall por
/// el mismo marco. V duerme 1 tick en bucle y W cede la CPU en bucle, los dos
/// fijados a la CPU 0: cada `sleep` de V conmuta a W y V vuelve siempre por un
/// cambio de contexto, sin pasar por la entrega de senales del despachador.
/// Antes el SIGKILL quedaba pendiente y V seguia hasta salir sola (codigo 7).
pub(crate) fn t210_sigkill_conmutando() -> Result<String, String> {
    use portix_rt::syscall as sc;
    let cpu0: u64 = 1;
    let t0 = sc::sys_uptime();
    let w = sc::sys_fork();
    if w == 0 {
        let _ = sc::sys_sched_setaffinity(0, 8, &cpu0);
        loop { sc::sys_yield(); if sc::sys_uptime().wrapping_sub(t0) > 1500 { sc::sys_exit(8); } }
    }
    if w <= 0 { return Err(alloc::format!(" fork de W = {}", w)); }
    let v = sc::sys_fork();
    if v == 0 {
        let _ = sc::sys_sched_setaffinity(0, 8, &cpu0);
        let mut n = 0u32;
        loop { sc::sys_sleep(1); n += 1; if n >= 300 { sc::sys_exit(7); } }
    }
    if v <= 0 { let _ = sc::sys_kill(w as i32, 9); let _ = t207_wait4(w); return Err(alloc::format!(" fork de V = {}", v)); }
    sc::sys_sleep(20); // que V y W entren en su vaiven
    let k = sc::sys_kill(v as i32, 9);
    let t1 = sc::sys_uptime();
    let (wv, stv, _) = t207_wait4(v);
    let dt = sc::sys_uptime().wrapping_sub(t1);
    let _ = sc::sys_kill(w as i32, 9);
    let (ww, stw, _) = t207_wait4(w);
    let mut failures = alloc::string::String::new();
    if k != 0 { failures.push_str(&alloc::format!(" kill(V, 9) = {};", k)); }
    if wv != v { failures.push_str(&alloc::format!(" wait4(V) = {};", wv)); }
    else if stv & 0x7f != 9 {
        failures.push_str(&alloc::format!(" el SIGKILL no llego: V salio sola con estado {:#x} {} ticks despues del kill;", stv, dt));
    } else if dt > 50 {
        failures.push_str(&alloc::format!(" V murio por SIGKILL pero {} ticks despues del kill (limite 50);", dt));
    }
    if ww != w || stw & 0x7f != 9 { failures.push_str(&alloc::format!(" W: wait4={} estado={:#x};", ww, stw)); }
    if !failures.is_empty() { return Err(failures); }
    Ok(alloc::format!("V muere por SIGKILL {} ticks despues del kill (WTERMSIG 9) aunque cada sleep conmuta a W", dt))
}
/// [T-211] W: cede la CPU en bucle fijado a la CPU 0 (como en la TEST 5003).
fn t211_w(t0: u64) -> i64 {
    use portix_rt::syscall as sc;
    let cpu0: u64 = 1;
    let w = sc::sys_fork();
    if w == 0 {
        let _ = sc::sys_sched_setaffinity(0, 8, &cpu0);
        loop { sc::sys_yield(); if sc::sys_uptime().wrapping_sub(t0) > 1500 { sc::sys_exit(8); } }
    }
    w
}
/// [T-211] SYS_SLEEP nativo con el valor que deja en RAX (portix-rt lo descarta).
fn t211_sleep_rax(ticks: u64) -> i64 {
    let r: i64;
    unsafe {
        core::arch::asm!("int 0x80", inout("rax") portix_rt::syscall::SYS_SLEEP as i64 => r, in("rdi") ticks,
            lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    r
}
static T211_HITS: AtomicU64 = AtomicU64::new(0);
static T211_SIG: AtomicU64 = AtomicU64::new(0);
extern "C" fn t211_usr1(sig: u64) {
    T211_HITS.fetch_add(1, Ordering::SeqCst);
    T211_SIG.store(sig, Ordering::SeqCst);
}
/// TEST 5004 (T-211): un manejador de SIGUSR1 corre en un proceso que vuelve
/// siempre a usuario por un cambio de contexto (V duerme 1 tick en bucle, W
/// cede la CPU, los dos en la CPU 0), y el valor de la syscall que acababa
/// (0 del sleep) llega intacto tras el manejador. V sale con 40 si el
/// manejador vio la senal 10, con 51 si el sleep devolvio otra cosa, y con 7
/// si en 300 vueltas el manejador no corrio (lo que pasaba antes).
pub(crate) fn t211_handler() -> Result<String, String> {
    use portix_rt::syscall as sc;
    let cpu0: u64 = 1;
    let t0 = sc::sys_uptime();
    let w = t211_w(t0);
    if w <= 0 { return Err(alloc::format!(" fork de W = {}", w)); }
    let v = sc::sys_fork();
    if v == 0 {
        let _ = sc::sys_sched_setaffinity(0, 8, &cpu0);
        let act = sc::SigAction { sa_handler: t211_usr1 as *const () as usize, sa_flags: 0, sa_mask: 0 };
        let _ = portix_rt::sigaction(10, Some(&act), None);
        let mut n = 0u32;
        loop {
            let r = t211_sleep_rax(1);
            if r != 0 { sc::sys_exit(51); }
            if T211_HITS.load(Ordering::SeqCst) > 0 { sc::sys_exit(if T211_SIG.load(Ordering::SeqCst) == 10 { 40 } else { 41 }); }
            n += 1; if n >= 300 { sc::sys_exit(7); }
        }
    }
    if v <= 0 { let _ = sc::sys_kill(w as i32, 9); let _ = t207_wait4(w); return Err(alloc::format!(" fork de V = {}", v)); }
    sc::sys_sleep(20);
    let k = sc::sys_kill(v as i32, 10);
    let t1 = sc::sys_uptime();
    let (wv, stv, _) = t207_wait4(v);
    let dt = sc::sys_uptime().wrapping_sub(t1);
    let _ = sc::sys_kill(w as i32, 9);
    let (ww, stw, _) = t207_wait4(w);
    let mut failures = alloc::string::String::new();
    if k != 0 { failures.push_str(&alloc::format!(" kill(V, 10) = {};", k)); }
    let cod = (stv >> 8) & 0xff;
    if wv != v { failures.push_str(&alloc::format!(" wait4(V) = {};", wv)); }
    else if stv & 0x7f != 0 { failures.push_str(&alloc::format!(" V murio por la senal {} (estado {:#x});", stv & 0x7f, stv)); }
    else if cod == 7 { failures.push_str(&alloc::format!(" el manejador de SIGUSR1 no corrio: V salio sola (codigo 7) {} ticks despues del kill;", dt)); }
    else if cod == 51 { failures.push_str(" el sleep devolvio un valor distinto de 0 tras el manejador (RAX alterado);"); }
    else if cod != 40 { failures.push_str(&alloc::format!(" V salio con {} (41 = el manejador vio otra senal);", cod)); }
    else if dt > 50 { failures.push_str(&alloc::format!(" el manejador corrio {} ticks despues del kill (limite 50);", dt)); }
    if ww != w || stw & 0x7f != 9 { failures.push_str(&alloc::format!(" W: wait4={} estado={:#x};", ww, stw)); }
    if !failures.is_empty() { return Err(failures); }
    Ok(alloc::format!("el manejador de SIGUSR1 corre {} ticks despues del kill y el sleep sigue devolviendo 0", dt))
}
/// TEST 5005 (T-211): SIGTERM sin manejador termina a V (WTERMSIG 15) aunque
/// V vuelva siempre por un cambio de contexto. Antes salia sola con 7.
pub(crate) fn t211_sigterm() -> Result<String, String> {
    use portix_rt::syscall as sc;
    let cpu0: u64 = 1;
    let t0 = sc::sys_uptime();
    let w = t211_w(t0);
    if w <= 0 { return Err(alloc::format!(" fork de W = {}", w)); }
    let v = sc::sys_fork();
    if v == 0 {
        let _ = sc::sys_sched_setaffinity(0, 8, &cpu0);
        let mut n = 0u32;
        loop { sc::sys_sleep(1); n += 1; if n >= 300 { sc::sys_exit(7); } }
    }
    if v <= 0 { let _ = sc::sys_kill(w as i32, 9); let _ = t207_wait4(w); return Err(alloc::format!(" fork de V = {}", v)); }
    sc::sys_sleep(20);
    let k = sc::sys_kill(v as i32, 15);
    let t1 = sc::sys_uptime();
    let (wv, stv, _) = t207_wait4(v);
    let dt = sc::sys_uptime().wrapping_sub(t1);
    let _ = sc::sys_kill(w as i32, 9);
    let (ww, stw, _) = t207_wait4(w);
    let mut failures = alloc::string::String::new();
    if k != 0 { failures.push_str(&alloc::format!(" kill(V, 15) = {};", k)); }
    if wv != v { failures.push_str(&alloc::format!(" wait4(V) = {};", wv)); }
    else if stv & 0x7f != 15 { failures.push_str(&alloc::format!(" el SIGTERM no llego: V acabo con estado {:#x} {} ticks despues del kill;", stv, dt)); }
    else if dt > 50 { failures.push_str(&alloc::format!(" V murio por SIGTERM pero {} ticks despues del kill (limite 50);", dt)); }
    if ww != w || stw & 0x7f != 9 { failures.push_str(&alloc::format!(" W: wait4={} estado={:#x};", ww, stw)); }
    if !failures.is_empty() { return Err(failures); }
    Ok(alloc::format!("V muere por SIGTERM {} ticks despues del kill (WTERMSIG 15)", dt))
}
/// TEST 5006 (T-211): SIGSTOP detiene en el acto a un proceso que vuelve
/// siempre a usuario por un cambio de contexto. V sólo duerme 1 tick en bucle
/// (W, en la misma CPU, cede la CPU) y cuenta sus vueltas en una página
/// compartida: ninguna syscall suya vuelve por el mismo marco, que era el
/// único sitio donde se entregaban las señales (un `write` o `uptime` en el
/// bucle ya la entregaría y la prueba no distinguiría nada). waitpid(WUNTRACED) debe verlo
/// detenido; mientras lo está el contador no se mueve (no vuelve a Ring 3) y
/// con SIGCONT sigue. Antes la parada no llegaba y V salía sola con 7.
pub(crate) fn t211_stop() -> Result<String, String> {
    use portix_rt::syscall as sc;
    use core::sync::atomic::AtomicU64 as A64;
    let cpu0: u64 = 1;
    let pag = sc::sys_mmap(0, 4096, 3, 0x21); // MAP_SHARED | MAP_ANONYMOUS
    if pag <= 0 { return Err(alloc::format!(" mmap compartido = {}", pag)); }
    let laps: &'static A64 = unsafe { &*(pag as usize as *const A64) };
    laps.store(0, Ordering::SeqCst);
    let t0 = sc::sys_uptime();
    let w = t211_w(t0);
    if w <= 0 { let _ = sc::sys_munmap(pag as usize, 4096); return Err(alloc::format!(" fork de W = {}", w)); }
    let v = sc::sys_fork();
    if v == 0 {
        let _ = sc::sys_sched_setaffinity(0, 8, &cpu0);
        let mut n = 0u32;
        loop {
            sc::sys_sleep(1);
            laps.fetch_add(1, Ordering::SeqCst);
            n += 1; if n >= 300 { sc::sys_exit(7); }
        }
    }
    if v <= 0 { let _ = sc::sys_kill(w as i32, 9); let _ = t207_wait4(w); let _ = sc::sys_munmap(pag as usize, 4096); return Err(alloc::format!(" fork de V = {}", v)); }
    sc::sys_sleep(20);
    let k = sc::sys_kill(v as i32, 19);
    let t1 = sc::sys_uptime();
    let mut st = 0i32;
    let wp = sc::sys_waitpid(v as i32, &mut st, 2); // WUNTRACED
    let dt = sc::sys_uptime().wrapping_sub(t1);
    let mut failures = alloc::string::String::new();
    if k != 0 { failures.push_str(&alloc::format!(" kill(V, 19) = {};", k)); }
    let stopped = wp == v && st & 0xff == 0x7f && (st >> 8) & 0xff == 19;
    let (mut a, mut b, mut c) = (0u64, 0u64, 0u64);
    if !stopped {
        if wp == v && st & 0x7f == 0 && (st >> 8) & 0xff == 7 {
            failures.push_str(&alloc::format!(" el SIGSTOP no llego: V salio sola (codigo 7, {} vueltas) {} ticks despues del kill;", laps.load(Ordering::SeqCst), dt));
        } else {
            failures.push_str(&alloc::format!(" waitpid(WUNTRACED) = {} estado {:#x} (se esperaba detenido por 19);", wp, st));
        }
    } else {
        if dt > 50 { failures.push_str(&alloc::format!(" V se detuvo {} ticks despues del kill (limite 50);", dt)); }
        a = laps.load(Ordering::SeqCst);
        sc::sys_sleep(30);
        b = laps.load(Ordering::SeqCst);
        if b != a { failures.push_str(&alloc::format!(" detenido, V siguio en Ring 3: {} -> {} vueltas;", a, b)); }
        let kc = sc::sys_kill(v as i32, 18);
        sc::sys_sleep(30);
        c = laps.load(Ordering::SeqCst);
        if kc != 0 || c <= b { failures.push_str(&alloc::format!(" tras SIGCONT (kill = {}) V no avanzo: {} -> {} vueltas;", kc, b, c)); }
    }
    let _ = sc::sys_kill(v as i32, 9);
    let (wv, stv, _) = t207_wait4(v);
    let _ = sc::sys_kill(w as i32, 9);
    let (ww, stw, _) = t207_wait4(w);
    let _ = sc::sys_munmap(pag as usize, 4096);
    if stopped && (wv != v || stv & 0x7f != 9) { failures.push_str(&alloc::format!(" V: wait4={} estado={:#x};", wv, stv)); }
    if ww != w || stw & 0x7f != 9 { failures.push_str(&alloc::format!(" W: wait4={} estado={:#x};", ww, stw)); }
    if !failures.is_empty() { return Err(failures); }
    Ok(alloc::format!("V se detiene {} ticks despues del kill (WIFSTOPPED 19), no da ninguna vuelta en 30 ticks ({} = {}) y con SIGCONT sigue ({} vueltas)", dt, a, b, c))
}
/// [T-090] Utilidades de las TEST 5007-5011: el disco de prueba del runner
/// (puerto 1 del AHCI, MBR con p1 ext2 PORTIX_T090, p2 ext4, p3 ext2 con
/// huge_file) se busca por la etiqueta de su p1, sin fijar la letra.
pub(crate) const T090_POINT: &str = "/mnt/t090";
pub(crate) const T090_POINT_B: &str = "/mnt/t090b";
pub(crate) const T090_UUID: &str = "0f9a3c1e-5b7d-4e21-9c4a-7d2e1b6f8a90";
pub(crate) const T090_HELLO: &str = "hola desde la ext2 de T-090\n";
pub(crate) const T090_MARK: &str = "T-090 escribe en la ext2 de sdX1 y sobrevive al umount";

pub(crate) fn t090_cstr(s: &str) -> Vec<u8> { let mut v = Vec::from(s.as_bytes()); v.push(0); v }
/// [T-245] ¿Es `path` un nodo de bloque (S_IFBLK)?
pub(crate) fn t090_is_block_node(path: &str) -> bool {
    let mut st = portix_rt::fs::Stat::default();
    let c_path = t090_cstr(path);
    portix_rt::syscall::sys_stat(c_path.as_ptr(), &mut st as *mut _ as *mut u8) == 0 && (st.st_mode & 0o170000) == 0o060000
}

/// Lee hasta `n` bytes del principio de un nodo de /dev.
pub(crate) fn t090_read_node(path: &str, n: usize) -> Result<Vec<u8>, i64> {
    use portix_rt::syscall as sc;
    let fd = sc::sys_open(t090_cstr(path).as_ptr(), 0);
    if fd < 0 { return Err(fd); }
    let mut v = alloc::vec![0u8; n];
    let mut done = 0usize;
    while done < n {
        let r = sc::sys_read(fd as i32, unsafe { v.as_mut_ptr().add(done) }, n - done);
        if r <= 0 { break; }
        done += r as usize;
    }
    let _ = sc::sys_close(fd as i32);
    v.truncate(done);
    Ok(v)
}

/// ¿Está `aguja` en los bytes crudos del nodo? Se lee a trozos de 64 KiB
/// con un búfer fijo (un Vec de megas dejaría el brk arriba y la TEST 17,
/// que mide su crecimiento, fallaría). Devuelve también los bytes leídos.
pub(crate) fn t090_find_in_node(path: &str, needle: &[u8]) -> (bool, usize) {
    use portix_rt::syscall as sc;
    let fd = sc::sys_open(t090_cstr(path).as_ptr(), 0);
    if fd < 0 { return (false, 0); }
    let mut buf = [0u8; 4096 + 128];
    let mut saved = 0usize; // bytes del trozo anterior al principio de buf
    let mut total = 0usize;
    let mut located = false;
    loop {
        let r = sc::sys_read(fd as i32, unsafe { buf.as_mut_ptr().add(saved) }, 4096);
        if r <= 0 { break; }
        total += r as usize;
        let n = saved + r as usize;
        if buf[..n].windows(needle.len()).any(|w| w == needle) { located = true; break; }
        saved = (needle.len() - 1).min(n);
        buf.copy_within(n - saved..n, 0);
    }
    let _ = sc::sys_close(fd as i32);
    (located, total)
}
