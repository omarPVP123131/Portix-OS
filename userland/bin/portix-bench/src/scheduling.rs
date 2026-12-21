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
const PATRON_TECLAS: &[u8] = b"abcdefghijklmnoprstuvwxyz0123456789";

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

fn competidor(modo: &str, ini: u64, ms: u64) -> i32 {
    let cpu0 = cpu_actual();
    let fin = ini + ms;
    let mut vueltas = 0u64;
    let mut h = 0x9e3779b97f4a7c15u64;
    // Huecos entre dos lecturas del reloj: tiempo que A pasó fuera de la CPU.
    let (mut prev, mut hueco_max, mut fuera, mut huecos) = (ini, 0u64, 0u64, 0u64);
    // "lectura": read de 256 KB de /dev/zero, casi todo el tiempo dentro del núcleo.
    let fd = if modo == "lectura" { portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 0) as i32 } else { -1 };
    let mut buf: Vec<u8> = if modo == "lectura" { alloc::vec![1u8; 256 * 1024] } else { Vec::new() };
    loop {
        if modo == "lectura" {
            let _ = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), buf.len());
            vueltas += 1;
        } else if modo == "calculo" {
            // Mira el reloj cada 2^14 vueltas: casi todo el tiempo en anillo 3.
            for _ in 0..(1u64 << 14) { h = core::hint::black_box(h.rotate_left(5) ^ vueltas); vueltas += 1; }
        } else {
            vueltas += 1; // casi todo el tiempo dentro del núcleo
        }
        let t = mono_ms();
        let d = t.wrapping_sub(prev);
        prev = t;
        if d >= 30 { huecos += 1; fuera += d; if d > hueco_max { hueco_max = d; } }
        if t >= fin { break; }
    }
    core::hint::black_box(h);
    println!("[DESALOJO] competidor modo={} cpu={}->{} vueltas={} fuera={} ms en {} huecos(>=30 ms), peor hueco={} ms",
             modo, cpu0, cpu_actual(), vueltas, fuera, huecos, hueco_max);
    0
}

fn medidor_despertares(n: usize, ms: u64, t_ini: u64) -> i32 {
    let req = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: (ms * 1_000_000) as i64 };
    let mut peor = 0u64;
    let mut total = 0u64;
    let mut tardios = 0usize;
    let mut lista = alloc::string::String::new();
    let ini = t_ini;
    // Primer turno: lo que tardó en correr desde el instante común.
    let primero = mono_ms().wrapping_sub(t_ini);
    for _ in 0..n {
        let t0 = mono_ms();
        let _ = portix_rt::syscall::sys_nanosleep(&req, core::ptr::null_mut());
        let dt = mono_ms().wrapping_sub(t0);
        total += dt;
        if dt > peor { peor = dt; }
        if dt > ms + 120 {
            tardios += 1;
            if tardios <= 8 { lista.push_str(&alloc::format!(" {}ms@{}", dt, t0.wrapping_sub(ini))); }
        }
    }
    let mut cpu: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut cpu, core::ptr::null_mut(), core::ptr::null_mut());
    println!("[DESALOJO] medidor cpu={} suenos={} de {} ms: media={} ms peor={} ms tardios(>{} ms)={}{} primer_turno={} ms",
             cpu, n, ms, total / n as u64, peor, ms + 120, tardios, lista, primero);
    0
}

/// Medidor activo: calcula 3 s y cuenta cuánto tiempo pasa fuera de la CPU
/// (huecos de >= 30 ms entre lecturas del reloj, que avanza de 10 en 10 ms).
fn medidor_activo(ini: u64, ms: u64) -> i32 {
    let cpu0 = cpu_actual();
    let fin = ini + ms;
    let (mut prev, mut peor, mut fuera, mut huecos, mut largos) = (ini, 0u64, 0u64, 0u64, 0u64);
    let mut h = 1u64;
    loop {
        for i in 0..(1u64 << 12) { h = core::hint::black_box(h.rotate_left(7) ^ i); }
        let t = mono_ms();
        let d = t.wrapping_sub(prev);
        prev = t;
        if d >= 30 { huecos += 1; fuera += d; if d > peor { peor = d; } }
        if d > 230 { largos += 1; }
        if t >= fin { break; }
    }
    core::hint::black_box(h);
    println!("[DESALOJO] medidor activo cpu={}->{} {} ms: fuera={} ms en {} huecos(>=30 ms), peor hueco={} ms, largos(>230 ms)={}",
             cpu0, cpu_actual(), ms, fuera, huecos, peor, largos);
    0
}

pub(super) fn medir_desalojo(modo: &str, medidor: &str) -> i32 {
    let mascara: u64 = 0b10;
    // Instante común: los dos hijos miden desde aquí. Si uno no llega a correr
    // hasta que el otro acaba, su primera lectura del reloj ya marca la espera.
    let t_ini = mono_ms();
    let mut hijos = [0i64; 2];
    let mut k = 0;
    if modo != "nada" {
        let a = sys_fork();
        if a == 0 { sys_exit(competidor(modo, t_ini, 3000)); }
        let _ = portix_rt::syscall::sys_sched_setaffinity(a, 8, &mascara);
        hijos[k] = a; k += 1;
    }
    let b = sys_fork();
    if b == 0 { sys_exit(if medidor == "activo" { medidor_activo(t_ini, 3000) } else { medidor_despertares(100, 10, t_ini) }); }
    let _ = portix_rt::syscall::sys_sched_setaffinity(b, 8, &mascara);
    hijos[k] = b; k += 1;
    for i in 0..k {
        let mut status: i32 = 0;
        let _ = sys_waitpid(hijos[i] as i32, &mut status as *mut i32, 0);
    }
    println!("[DESALOJO-FIN] modo={} medidor={}", modo, medidor);
    0
}

/// El proceso que lanza `run` no sale nunca del BSP (su vuelta a la consola
/// vive en esa pila), así que el lector es un hijo: los AP sí toman hijos. La
/// afinidad la fija el PADRE antes de que el hijo corra: un `sched_setaffinity`
/// del propio hijo no lo movería (ver PENDIENTES: la afinidad no migra a un
/// proceso que ya está en marcha).
pub(super) fn rafaga_teclas(n: usize) -> i32 {
    let pid = sys_fork();
    if pid == 0 {
        sys_exit(lector_teclas(n));
    }
    if pid < 0 {
        println!("[TECLAS-FALLO] fork rc={}", pid);
        return 1;
    }
    let mascara: u64 = 0b10;
    let rc_af = portix_rt::syscall::sys_sched_setaffinity(pid, 8, &mascara);
    println!("[TECLAS] hijo {} con afinidad CPU 1: rc={}", pid, rc_af);
    let mut status: i32 = 0;
    let inicio = mono_ms();
    loop {
        let w = sys_waitpid(pid as i32, &mut status as *mut i32, 1 /* WNOHANG */);
        if w == pid { break; }
        if w < 0 { println!("[TECLAS-FALLO] waitpid rc={}", w); return 1; }
        if mono_ms().wrapping_sub(inicio) > 40_000 {
            println!("[TECLAS-FALLO] el hijo no termino en 40 s (ninguna CPU lo tomo?)");
            let _ = portix_rt::syscall::sys_kill(pid as i32, 9);
            let _ = sys_waitpid(pid as i32, &mut status as *mut i32, 0);
            return 1;
        }
        let _ = sys_sched_yield();
    }
    if (status >> 8) & 0xff != 0 { 1 } else { 0 }
}

fn lector_teclas(n: usize) -> i32 {
    let mut cpu: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut cpu, core::ptr::null_mut(), core::ptr::null_mut());
    println!("[TECLAS] listo n={} cpu={}", n, cpu);
    let mut recibidos: Vec<u8> = Vec::with_capacity(n);
    let mut ultimo = mono_ms();
    let mut sobrantes = 0usize;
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
            if recibidos.len() < n { recibidos.push(b as u8); } else { sobrantes += 1; }
            ultimo = mono_ms();
            continue;
        }
        let plazo = if recibidos.is_empty() { 15_000 } else { 3_000 };
        if recibidos.len() >= n && mono_ms().wrapping_sub(ultimo) >= 300 { break; }
        if mono_ms().wrapping_sub(ultimo) >= plazo { break; }
    }
    let primer_desvio = (0..recibidos.len())
        .find(|&i| recibidos[i] != PATRON_TECLAS[i % PATRON_TECLAS.len()]);
    let mut cpu_fin: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut cpu_fin, core::ptr::null_mut(), core::ptr::null_mut());
    match primer_desvio {
        None if recibidos.len() == n && sobrantes == 0 => {
            println!("[TECLAS-OK] {} bytes en orden, ninguno perdido ni repetido (cpu {})", n, cpu_fin);
            0
        }
        _ => {
            let i = primer_desvio.unwrap_or(recibidos.len());
            let ini = i.saturating_sub(8);
            let fin = (i + 8).min(recibidos.len());
            let visto = core::str::from_utf8(&recibidos[ini..fin]).unwrap_or("?");
            println!("[TECLAS-FALLO] recibidos={} esperados={} sobrantes={} primer_desvio={} cerca='{}' (cpu {})",
                     recibidos.len(), n, sobrantes, i, visto, cpu_fin);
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
        println!("[T247-FALLO] pipe");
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
        println!("[T247-FALLO] fork del lector rc={}", reader);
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
    println!("[T247-RESULTADO] wm_rc={} bytes_robados_por_stdin={} '{}'", wm_rc, stolen.len(),
             core::str::from_utf8(&stolen).unwrap_or("?"));
    if wm_rc == 0 && stolen.is_empty() { 0 } else { 1 }
}
