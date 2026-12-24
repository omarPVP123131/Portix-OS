//! Planificación: teclado desde la otra CPU, desalojo y el lector de stdin frente al WM.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  [2.2.0] Entrada por la serie desde la OTRA CPU. El WM lee el teclado con
//  `poll_key`, que vacía la UART hacia el anillo de la terminal; a la vez el
//  temporizador del BSP la vacía hacia el mismo anillo. Aquí el lector se fija
//  a la CPU 1 y la suite envía una ráfaga conocida: cada byte tiene que llegar
//  una vez y en su orden. (QEMU sólo entrega un byte cuando la FIFO tiene
//  sitio, así que el transporte no pierde nada: lo perdido es del núcleo.)
// ─────────────────────────────────────────────────────────────────────────────
const KEY_PATTERN: &[u8] = b"abcdefghijklmnoprstuvwxyz0123456789";

fn mono_ms() -> u64 {
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    let _ = portix_rt::syscall::sys_clock_gettime(1, &mut ts);
    (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
}

// ─────────────────────────────────────────────────────────────────────────────
//  [2.2.0] ¿Se desaloja un proceso que vive en syscalls? Dos hijos en la misma
//  CPU (la 1): B mide cuánto tarda en despertar de 100 sueños de 10 ms y A
//  compite durante 3 s con cálculo puro, con un bucle de `clock_gettime`, o no
//  existe. Con desalojo por tiempo, el peor despertar de B no pasa de una
//  rodaja (100 ms) más un tick; sin él, B espera a que A termine.
// ─────────────────────────────────────────────────────────────────────────────
#[inline(never)]
fn cpu_actual() -> u32 {
    let mut cpu: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut cpu, core::ptr::null_mut(), core::ptr::null_mut());
    cpu
}

fn competitor(mode: &str, ini: u64, ms: u64) -> i32 {
    let cpu0 = cpu_actual();
    let end = ini + ms;
    let mut rounds = 0u64;
    let mut h = 0x9e3779b97f4a7c15u64;
    // Huecos entre dos lecturas del reloj: tiempo que A pasó fuera de la CPU.
    let (mut prev, mut max_gap, mut outside, mut gaps) = (ini, 0u64, 0u64, 0u64);
    // "read": read de 256 KB de /dev/zero, casi todo el tiempo dentro del núcleo.
    let fd = if mode == "read" { portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 0) as i32 } else { -1 };
    let mut buf: Vec<u8> = if mode == "read" { alloc::vec![1u8; 256 * 1024] } else { Vec::new() };
    loop {
        if mode == "read" {
            let _ = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), buf.len());
            rounds += 1;
        } else if mode == "compute" {
            // Mira el reloj cada 2^14 vueltas: casi todo el tiempo en anillo 3.
            for _ in 0..(1u64 << 14) { h = core::hint::black_box(h.rotate_left(5) ^ rounds); rounds += 1; }
        } else {
            rounds += 1; // casi todo el tiempo dentro del núcleo
        }
        let t = mono_ms();
        let d = t.wrapping_sub(prev);
        prev = t;
        if d >= 30 { gaps += 1; outside += d; if d > max_gap { max_gap = d; } }
        if t >= end { break; }
    }
    core::hint::black_box(h);
    println!("[PREEMPT] competidor modo={} cpu={}->{} vueltas={} fuera={} ms en {} huecos(>=30 ms), peor hueco={} ms",
             mode, cpu0, cpu_actual(), rounds, outside, gaps, max_gap);
    0
}

fn wakeup_meter(n: usize, ms: u64, t_ini: u64) -> i32 {
    let req = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: (ms * 1_000_000) as i64 };
    let mut worst = 0u64;
    let mut total = 0u64;
    let mut late = 0usize;
    let mut list = alloc::string::String::new();
    let ini = t_ini;
    // Primer turno: lo que tardó en correr desde el instante común.
    let first = mono_ms().wrapping_sub(t_ini);
    for _ in 0..n {
        let t0 = mono_ms();
        let _ = portix_rt::syscall::sys_nanosleep(&req, core::ptr::null_mut());
        let dt = mono_ms().wrapping_sub(t0);
        total += dt;
        if dt > worst { worst = dt; }
        if dt > ms + 120 {
            late += 1;
            if late <= 8 { list.push_str(&alloc::format!(" {}ms@{}", dt, t0.wrapping_sub(ini))); }
        }
    }
    let mut cpu: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut cpu, core::ptr::null_mut(), core::ptr::null_mut());
    println!("[PREEMPT] medidor cpu={} suenos={} de {} ms: media={} ms peor={} ms tardios(>{} ms)={}{} first_turn={} ms",
             cpu, n, ms, total / n as u64, worst, ms + 120, late, list, first);
    0
}

/// Medidor activo: calcula 3 s y cuenta cuánto tiempo pasa fuera de la CPU
/// (huecos de >= 30 ms entre lecturas del reloj, que avanza de 10 en 10 ms).
fn busy_meter(ini: u64, ms: u64) -> i32 {
    let cpu0 = cpu_actual();
    let end = ini + ms;
    let (mut prev, mut worst, mut outside, mut gaps, mut long_gaps) = (ini, 0u64, 0u64, 0u64, 0u64);
    let mut h = 1u64;
    loop {
        for i in 0..(1u64 << 12) { h = core::hint::black_box(h.rotate_left(7) ^ i); }
        let t = mono_ms();
        let d = t.wrapping_sub(prev);
        prev = t;
        if d >= 30 { gaps += 1; outside += d; if d > worst { worst = d; } }
        if d > 230 { long_gaps += 1; }
        if t >= end { break; }
    }
    core::hint::black_box(h);
    println!("[PREEMPT] medidor activo cpu={}->{} {} ms: fuera={} ms en {} huecos(>=30 ms), peor hueco={} ms, largos(>230 ms)={}",
             cpu0, cpu_actual(), ms, outside, gaps, worst, long_gaps);
    0
}

pub(super) fn measure_preemption(mode: &str, meter: &str) -> i32 {
    let mascara: u64 = 0b10;
    // Instante común: los dos hijos miden desde aquí. Si uno no llega a correr
    // hasta que el otro acaba, su primera lectura del reloj ya marca la espera.
    let t_ini = mono_ms();
    let mut children = [0i64; 2];
    let mut k = 0;
    if mode != "none" {
        let a = sys_fork();
        if a == 0 { sys_exit(competitor(mode, t_ini, 3000)); }
        let _ = portix_rt::syscall::sys_sched_setaffinity(a, 8, &mascara);
        children[k] = a; k += 1;
    }
    let b = sys_fork();
    if b == 0 { sys_exit(if meter == "busy" { busy_meter(t_ini, 3000) } else { wakeup_meter(100, 10, t_ini) }); }
    let _ = portix_rt::syscall::sys_sched_setaffinity(b, 8, &mascara);
    children[k] = b; k += 1;
    for i in 0..k {
        let mut status: i32 = 0;
        let _ = sys_waitpid(children[i] as i32, &mut status as *mut i32, 0);
    }
    println!("[PREEMPT-END] modo={} medidor={}", mode, meter);
    0
}

/// El proceso que lanza `run` no sale nunca del BSP (su vuelta a la consola
/// vive en esa pila), así que el lector es un hijo: los AP sí toman hijos. La
/// afinidad la fija el PADRE antes de que el hijo corra: un `sched_setaffinity`
/// del propio hijo no lo movería (ver PENDIENTES: la afinidad no migra a un
/// proceso que ya está en marcha).
pub(super) fn key_burst(n: usize) -> i32 {
    let pid = sys_fork();
    if pid == 0 {
        sys_exit(key_reader(n));
    }
    if pid < 0 {
        println!("[KEYS-FAILURE] fork rc={}", pid);
        return 1;
    }
    // [T-139] El fork no hereda concesiones: el padre (root, con la entrada que
    // le concedio la consola) concede la ENTRADA al hijo lector — acto auditado
    // en la serie con [GRANT] — antes de que llegue la rafaga por la serie.
    let rc_grant = portix_rt::syscall::sys_grant_device(pid as u64, 3, 0, 0);
    if rc_grant != 0 {
        println!("[KEYS-FAILURE] grant input al hijo {} rc={}", pid, rc_grant);
        let _ = portix_rt::syscall::sys_kill(pid as i32, 9);
        let mut st: i32 = 0;
        let _ = sys_waitpid(pid as i32, &mut st as *mut i32, 0);
        return 1;
    }
    let mascara: u64 = 0b10;
    let rc_af = portix_rt::syscall::sys_sched_setaffinity(pid, 8, &mascara);
    println!("[KEYS] hijo {} con afinidad CPU 1: rc={}", pid, rc_af);
    let mut status: i32 = 0;
    let start = mono_ms();
    loop {
        let w = sys_waitpid(pid as i32, &mut status as *mut i32, 1 /* WNOHANG */);
        if w == pid { break; }
        if w < 0 { println!("[KEYS-FAILURE] waitpid rc={}", w); return 1; }
        if mono_ms().wrapping_sub(start) > 40_000 {
            println!("[KEYS-FAILURE] el hijo no termino en 40 s (ninguna CPU lo tomo?)");
            let _ = portix_rt::syscall::sys_kill(pid as i32, 9);
            let _ = sys_waitpid(pid as i32, &mut status as *mut i32, 0);
            return 1;
        }
        let _ = sys_sched_yield();
    }
    if (status >> 8) & 0xff != 0 { 1 } else { 0 }
}

fn key_reader(n: usize) -> i32 {
    let mut cpu: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut cpu, core::ptr::null_mut(), core::ptr::null_mut());
    println!("[KEYS] ready n={} cpu={}", n, cpu);
    let mut received: Vec<u8> = Vec::with_capacity(n);
    let mut last = mono_ms();
    let mut extra = 0usize;
    // Sin ceder la CPU mientras llega la ráfaga (como un WM ocupado), pero con
    // un plazo: 15 s sin nada para el primer byte, 3 s entre bytes.
    loop {
        let b = portix_rt::syscall::sys_poll_key();
        if b == b'\n' as i64 || b == b'\r' as i64 {
            // El CRLF de la orden `run …`: la consola ejecuta con el CR y el LF
            // queda para el programa. El patrón no lleva saltos de línea.
            continue;
        }
        if b >= 0 {
            if received.len() < n { received.push(b as u8); } else { extra += 1; }
            last = mono_ms();
            continue;
        }
        let deadline = if received.is_empty() { 15_000 } else { 3_000 };
        if received.len() >= n && mono_ms().wrapping_sub(last) >= 300 { break; }
        if mono_ms().wrapping_sub(last) >= deadline { break; }
    }
    let first_mismatch = (0..received.len())
        .find(|&i| received[i] != KEY_PATTERN[i % KEY_PATTERN.len()]);
    let mut end_cpu: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut end_cpu, core::ptr::null_mut(), core::ptr::null_mut());
    match first_mismatch {
        None if received.len() == n && extra == 0 => {
            println!("[KEYS-OK] {} bytes en orden, ninguno perdido ni repetido (cpu {})", n, end_cpu);
            0
        }
        _ => {
            let i = first_mismatch.unwrap_or(received.len());
            let ini = i.saturating_sub(8);
            let end = (i + 8).min(received.len());
            let seen = core::str::from_utf8(&received[ini..end]).unwrap_or("?");
            println!("[KEYS-FAILURE] recibidos={} esperados={} sobrantes={} first_detour={} cerca='{}' (cpu {})",
                     received.len(), n, extra, i, seen, end_cpu);
            1
        }
    }
}

/// [T-247] Un lector de stdin bloqueado mientras `portix-wm` tiene el teclado.
/// Antes los dos sacaban scancodes del mismo anillo del 8042, cada uno con su
/// propio `KeyboardState`: el WM perdía letras, Mayúsculas se quedaba pegada y
/// lo robado acababa en la consola. Aquí un hijo se queda en `read(0)` y
/// reenvía por una tubería todo lo que reciba; el padre lanza el WM, espera a
/// que cierre (por inactividad, tras las teclas que el runner envía con
/// `sendkey`) y cuenta los bytes que se llevó el lector.
pub(super) fn wm_keyboard_with_stdin_reader() -> i32 {
    use portix_rt::syscall::{sys_pipe, sys_read, sys_write, sys_close, sys_kill, sys_nanosleep, Timespec};
    let mut stolen_pipe = [0i32; 2];
    if sys_pipe(stolen_pipe.as_mut_ptr()) != 0 {
        println!("[T247-FAILURE] pipe");
        return 1;
    }
    let reader = sys_fork();
    if reader == 0 {
        let _ = sys_close(stolen_pipe[0]);
        println!("[T247] lector de stdin bloqueado en read(0)");
        let mut buf = [0u8; 64];
        loop {
            let n = sys_read(0, buf.as_mut_ptr(), buf.len());
            if n <= 0 { break; }
            let _ = sys_write(stolen_pipe[1], buf.as_ptr(), n as usize);
        }
        sys_exit(0);
    }
    if reader < 0 {
        println!("[T247-FAILURE] fork del lector rc={}", reader);
        return 1;
    }
    let _ = sys_close(stolen_pipe[1]);
    // Medio segundo para que el lector llegue a dormir en read(0).
    let pause = Timespec { tv_sec: 0, tv_nsec: 500_000_000 };
    let _ = sys_nanosleep(&pause, core::ptr::null_mut());
    let path = b"/bin/portix-wm\0";
    let argv: [*const u8; 2] = [path.as_ptr(), core::ptr::null()];
    let wm = sys_fork();
    if wm == 0 {
        sys_execve(path.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
        sys_exit(127);
    }
    // [T-139] El WM hijo no hereda concesiones por fork: el padre (root) se las
    // concede aqui — pantalla (MMIO del framebuffer) y entrada — igual que hace
    // la consola al lanzar `run portix-wm`; sin ellas el WM aborta (EPERM).
    if wm > 0 {
        let mut fb = portix_rt::syscall::FbInfo { phys: 0, width: 0, height: 0, bpp: 0, pitch: 0 };
        if portix_rt::syscall::sys_fb_info(&mut fb) == 0 {
            let len = core::cmp::max(0x40_0000u64,
                ((fb.pitch as u64) * (fb.height as u64) + 0xFFF) & !0xFFF);
            let rc_mmio = portix_rt::syscall::sys_grant_device(wm as u64, 1, fb.phys, len);
            if rc_mmio != 0 { println!("[T247] grant mmio al wm rc={}", rc_mmio); }
        }
        let rc_input = portix_rt::syscall::sys_grant_device(wm as u64, 3, 0, 0);
        if rc_input != 0 { println!("[T247] grant input al wm rc={}", rc_input); }
    }
    let mut status: i32 = 0;
    let wm_rc = if wm > 0 {
        let _ = sys_waitpid(wm as i32, &mut status as *mut i32, 0);
        (status >> 8) & 0xff
    } else { -1 };
    let _ = sys_kill(reader as i32, 9);
    let _ = sys_waitpid(reader as i32, &mut status as *mut i32, 0);
    // El LF de la orden `run …` llega por la serie (la consola ejecuta con el
    // CR) y es del lector, no del teclado del WM: los saltos de línea no cuentan.
    let mut stolen = Vec::new();
    let mut buf = [0u8; 64];
    loop {
        let n = sys_read(stolen_pipe[0], buf.as_mut_ptr(), buf.len());
        if n <= 0 { break; }
        stolen.extend(buf[..n as usize].iter().copied().filter(|&b| b != b'\n' && b != b'\r'));
    }
    let _ = sys_close(stolen_pipe[0]);
    println!("[T247-RESULT] wm_rc={} bytes_stolen_by_stdin={} '{}'", wm_rc, stolen.len(),
             core::str::from_utf8(&stolen).unwrap_or("?"));
    if wm_rc == 0 && stolen.is_empty() { 0 } else { 1 }
}
