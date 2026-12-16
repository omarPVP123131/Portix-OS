#![no_std]
#![no_main]

//! portix-fuzz: sin argumentos, la batería clásica de 10 048 llamadas que la
//! suite exige (`[PORTIX-FUZZ-PASS]`, headless_runner.py). Con argumentos, el
//! estrés de T-225 (stress.rs): hilos con llamadas al azar mientras otro hilo
//! desmapea su memoria, por rondas con semilla.

mod plan;
mod stress;

use portix_rt::println;
use portix_rt::syscall::{
    sys_close, sys_fallocate, sys_getpid, sys_mincore, sys_mmap, sys_mremap, sys_munmap, sys_open, sys_read, sys_recvfrom,
    sys_sendto, sys_socket, sys_socketpair, sys_stat, sys_unlink, sys_uptime, sys_write,
};

const USAGE: &str = "uso: portix-fuzz [--seed N] [--secs S] [--threads K] [--round-secs R] [--rounds N]";

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    if argc <= 1 {
        return run_classic_suite();
    }
    match parse_stress_options(argc as usize, argv) {
        Some(options) => stress::run(&options),
        None => {
            println!("{}", USAGE);
            2
        }
    }
}

/// Opciones del estrés; `None` si alguna es desconocida o está fuera de rango.
fn parse_stress_options(argc: usize, argv: *const *const u8) -> Option<stress::StressOptions> {
    let mut options = stress::StressOptions {
        seed: default_seed(),
        secs: 60,
        workers: 4,
        round_secs: 3,
        rounds: 0,
    };
    let mut index = 1;
    while index < argc {
        if index + 1 >= argc {
            return None; // opción sin valor
        }
        let name = argument(argv, index)?;
        let value = parse_number(argument(argv, index + 1)?)?;
        match name {
            b"--seed" => options.seed = value,
            b"--secs" => options.secs = value,
            b"--threads" if (1..=stress::MAX_WORKERS).contains(&value) => options.workers = value,
            b"--round-secs" if (1..=60).contains(&value) => options.round_secs = value,
            b"--rounds" => options.rounds = value,
            _ => return None,
        }
        index += 2;
    }
    Some(options)
}

/// Semilla cuando no se da `--seed`: el reloj y el pid (se imprime al empezar).
fn default_seed() -> u64 {
    let mut state = sys_uptime() ^ ((sys_getpid() as u64) << 32);
    plan::splitmix64(&mut state)
}

/// `argv[index]` como bytes sin el NUL final.
fn argument(argv: *const *const u8, index: usize) -> Option<&'static [u8]> {
    // SAFETY: el cargador deja argc punteros válidos a cadenas terminadas en
    // NUL que viven todo el proceso; quien llama no pasa de argc.
    unsafe {
        let text = *argv.add(index);
        if text.is_null() {
            return None;
        }
        let mut len = 0;
        while *text.add(len) != 0 {
            len += 1;
        }
        Some(core::slice::from_raw_parts(text, len))
    }
}

/// Decimal o hexadecimal con `0x`.
fn parse_number(text: &[u8]) -> Option<u64> {
    let (digits, radix) = match text {
        [b'0', b'x' | b'X', rest @ ..] => (rest, 16),
        _ => (text, 10),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value: u64 = 0;
    for &byte in digits {
        let digit = (byte as char).to_digit(radix)? as u64;
        value = value.checked_mul(radix as u64)?.checked_add(digit)?;
    }
    Some(value)
}

/// Batería clásica (sin argumentos): salida idéntica a la de antes de T-225.
fn run_classic_suite() -> i32 {
    let pid = sys_getpid();
    println!("╔══════════════════════════════════════════════════════════════════════╗");
    println!("║       PORTIX-FUZZ: STRESS & RESILIENCE SYSCALL FUZZING ENGINE        ║");
    println!("║  PID: {} | Mode: Ring 3 Userland | Targeted Tests: 10,000 Iterations ║", pid);
    println!("╚══════════════════════════════════════════════════════════════════════╝");

    println!("[*] Starting Phase 1: Invalid Memory Address & Kernel Boundary Fuzzing...");
    let bad_ptrs: [usize; 8] = [
        0x0,
        0x1,
        0x100,
        0x7FFF_FFFF_0000,
        0xFFFF_8000_0000_0000, // Kernel text space
        0xFFFF_FFFF_8000_0000, // Kernel MMIO space
        0xDEAD_BEEF_0000,
        usize::MAX,
    ];

    let mut rejected_faults = 0u32;
    for &ptr in &bad_ptrs {
        // sys_read into kernel/unmapped memory must return -EFAULT or error <= 0
        let ret = sys_read(0, ptr as *mut u8, 64);
        if ret <= 0 {
            rejected_faults += 1;
        }

        // sys_write from invalid pointer must return error <= 0
        let ret_w = sys_write(1, ptr as *const u8, 64);
        if ret_w <= 0 {
            rejected_faults += 1;
        }

        // sys_stat with invalid pointer must fail safely
        let mut st = [0u8; 144];
        let ret_s = sys_stat(ptr as *const u8, st.as_mut_ptr());
        if ret_s != 0 {
            rejected_faults += 1;
        }
    }
    println!("  -> Bad Pointer Invocations: {} safely caught and rejected without fault", rejected_faults);

    println!("[*] Starting Phase 2: Descriptor Boundary & Out-of-Range Fuzzing...");
    let bad_fds: [i32; 8] = [-1, -100, -9999, 32, 64, 128, 1024, i32::MAX];
    let mut rejected_ebadf = 0u32;
    // [T-045] `scratch` se usaba como cuerpo de un `sys_write` a un FD
    // pseudoaleatorio. Cuando el LFSR elegia stdout (fd 1) volcaba 32 ceros a
    // la consola serie: 40 bytes NUL medidos en la captura integral. El buffer
    // del caso de escritura debe ser texto inocuo, no memoria a cero.
    let mut scratch = [b'f'; 32];
    for &fd in &bad_fds {
        let r = sys_read(fd, scratch.as_mut_ptr(), 16);
        if r < 0 { rejected_ebadf += 1; }
        let w = sys_write(fd, scratch.as_ptr(), 16);
        if w < 0 { rejected_ebadf += 1; }
        let c = sys_close(fd);
        if c < 0 { rejected_ebadf += 1; }
    }
    println!("  -> Out-of-Bounds FDs: {} calls returned EBADF without kernel panic", rejected_ebadf);

    println!("[*] Starting Phase 3: High-Frequency 10,000 Iteration Churn Loop...");
    let mut lfsr: u32 = 0xACE1;
    let mut iterations = 0u32;
    for _ in 0..10_000 {
        // Galois LFSR pseudo-random generator
        let bit = ((lfsr >> 0) ^ (lfsr >> 2) ^ (lfsr >> 3) ^ (lfsr >> 5)) & 1;
        lfsr = (lfsr >> 1) | (bit << 31);

        let test_case = lfsr % 5;
        match test_case {
            0 => {
                // Read from pseudo-random FD
                let fd = (lfsr & 0x7F) as i32;
                let _ = sys_read(fd, scratch.as_mut_ptr(), (lfsr as usize) % 32);
            }
            1 => {
                // Write to pseudo-random FD
                let fd = (lfsr & 0x7F) as i32;
                let _ = sys_write(fd, scratch.as_ptr(), (lfsr as usize) % 32);
            }
            2 => {
                // Open non-existent random path
                let dummy_path = b"/nonexistent/fuzz_test_node\0";
                let fd = sys_open(dummy_path.as_ptr(), 0);
                if fd >= 0 {
                    sys_close(fd as i32);
                }
            }
            3 => {
                // Stat non-existent path
                let dummy_path = b"/var/fuzz_temp\0";
                let mut st = [0u8; 144];
                let _ = sys_stat(dummy_path.as_ptr(), st.as_mut_ptr());
            }
            _ => {
                // Harmless valid sys_getpid
                let _ = sys_getpid();
            }
        }
        iterations += 1;
    }

    println!("  -> Completed {} fuzzing rounds.", iterations);

    println!("[*] Starting Phase 4: Huge Length Fuzzing (mincore)...");
    let huge_lengths_rejected = huge_mincore_is_rejected();
    println!("  -> mincore with 32 TiB and overflowing lengths: {}",
             if huge_lengths_rejected { "ENOMEM, first page reported resident" } else { "NOT rejected as expected" });

    // Fase 5 [T-241]: longitudes de 1 TiB en sockets y fallocate.
    println!("[*] Starting Phase 5: Huge Length Fuzzing (sockets, fallocate)...");
    let io_lengths_bounded = huge_io_lengths_are_bounded();
    println!("  -> sendto/write/recvfrom/fallocate with 1 TiB: {}",
             if io_lengths_bounded { "bounded errors, no kernel allocation" } else { "NOT bounded as expected" });
    // Fase 6 [T-224]: mremap que mueve un rango con un hueco.
    println!("[*] Starting Phase 6: mremap of a range with a hole...");
    let hole_faults = mremap_with_hole_faults();
    println!("  -> mremap(MREMAP_MAYMOVE) over an unmapped page: {}",
             if hole_faults { "EFAULT, source kept" } else { "NOT rejected as expected" });
    // [2.2.0] Antes el PASS se imprimía siempre. Ahora exige que el núcleo
    // haya rechazado las 24 llamadas con punteros inválidos y las 24 con
    // descriptores fuera de rango (llegar aquí ya prueba que no hubo pánico).
    // [T-240] Y que mincore con una longitud enorme devuelva ENOMEM.
    // [T-241] Y que sockets y fallocate acoten longitudes de 1 TiB.
    // [T-224] Y que mremap de un rango con hueco dé EFAULT.
    let (expected_ptr_rejections, expected_fd_rejections) = (bad_ptrs.len() as u32 * 3, bad_fds.len() as u32 * 3);
    if rejected_faults == expected_ptr_rejections && rejected_ebadf == expected_fd_rejections && iterations == 10_000
        && huge_lengths_rejected && io_lengths_bounded && hole_faults
    {
        println!("\n[PORTIX-FUZZ-PASS] {} llamadas: {}/{} punteros invalidos y {}/{} fd fuera de rango rechazados, sin panico",
                 iterations + expected_ptr_rejections + expected_fd_rejections, rejected_faults, expected_ptr_rejections, rejected_ebadf, expected_fd_rejections);
        0
    } else {
        println!("\n[PORTIX-FUZZ-FAIL] rechazados {}/{} punteros invalidos y {}/{} fd fuera de rango",
                 rejected_faults, expected_ptr_rejections, rejected_ebadf, expected_fd_rejections);
        1
    }
}

/// [T-240] mincore con una longitud de 32 TiB desde una página mapeada (la
/// siguiente no lo está) y con una longitud que desborda la dirección final.
/// Antes el núcleo reservaba `len / 4096` bytes de golpe (8 GiB) y entraba en
/// pánico: lo encontró el fuzzer de T-225. Como Linux, las dos devuelven ENOMEM
/// y la primera deja escrita la residencia de la página mapeada.
fn huge_mincore_is_rejected() -> bool {
    const ENOMEM: i64 = -12;
    const PAGE: usize = 4096;
    static mut RESIDENCY: [u8; PAGE] = [0; PAGE];
    let mapped = sys_mmap(0, 2 * PAGE, 3, 0x22); // PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS
    if mapped <= 0 {
        return false;
    }
    let page = mapped as usize;
    let _ = sys_munmap(page + PAGE, PAGE); // hueco garantizado detrás de la página
    // SAFETY: la página acaba de mapearse con escritura y es de este proceso;
    // tocarla la hace residente.
    unsafe { core::ptr::write_volatile(page as *mut u8, 1) };
    let residency = core::ptr::addr_of_mut!(RESIDENCY) as *mut u8;
    let huge = sys_mincore(page, 1 << 45, residency);
    let overflowing = sys_mincore(page, usize::MAX & !(PAGE - 1), residency);
    // SAFETY: RESIDENCY es estático y de un solo hilo; el núcleo ya escribió.
    let first_resident = unsafe { core::ptr::read_volatile(residency) } == 1;
    let _ = sys_munmap(page, PAGE);
    huge == ENOMEM && overflowing == ENOMEM && first_resident
}

/// [T-241] Longitudes de 1 TiB donde el núcleo reservaba lo pedido de una vez:
/// `sendto`, `write` y `recvfrom` sobre sockets y `fallocate`. El fuzzer de
/// T-225 tiró el núcleo con `sendto` de 2 GiB. Lo esperado, como en Linux:
/// EFAULT si el búfer acotado no está mapeado entero, EMSGSIZE para un
/// datagrama que no cabe, EAGAIN sin datos, ENOSPC al llenarse el ramfs y EFBIG
/// si `offset + len` no cabe en un i64.
fn huge_io_lengths_are_bounded() -> bool {
    const EAGAIN: i64 = -11;
    const EFAULT: i64 = -14;
    const EFBIG: i64 = -27;
    const ENOSPC: i64 = -28;
    const EMSGSIZE: i64 = -90;
    const PAGE: usize = 4096;
    const HUGE: usize = 1 << 40;
    const MSG_DONTWAIT: i32 = 0x40;
    const MSG_NOSIGNAL: i32 = 0x4000;
    const SCRATCH_PATH: &[u8] = b"/tmp/portix-fuzz-fallocate\0";

    let mapped = sys_mmap(0, 2 * PAGE, 3, 0x22); // PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS
    if mapped <= 0 {
        return false;
    }
    let page = mapped as usize;
    let _ = sys_munmap(page + PAGE, PAGE); // solo la primera página es accesible
    let buffer = page as *mut u8;

    let mut pair = [-1i32; 2];
    let pair_send = if sys_socketpair(1, 1, 0, pair.as_mut_ptr()) == 0 { // AF_UNIX, SOCK_STREAM
        sys_sendto(pair[0], buffer, HUGE, MSG_DONTWAIT | MSG_NOSIGNAL, core::ptr::null(), 0)
    } else {
        0
    };
    let udp = sys_socket(2, 2, 0) as i32; // AF_INET, SOCK_DGRAM
    let (udp_send, udp_write, udp_receive) = if udp >= 0 {
        (sys_sendto(udp, buffer, HUGE, 0, core::ptr::null(), 0),
         sys_write(udp, buffer, HUGE),
         sys_recvfrom(udp, buffer, HUGE, MSG_DONTWAIT, core::ptr::null_mut(), core::ptr::null_mut()))
    } else {
        (0, 0, 0)
    };

    let scratch = sys_open(SCRATCH_PATH.as_ptr(), 2 | 64) as i32; // O_RDWR | O_CREAT
    let (fill, overflow) = if scratch >= 0 {
        (sys_fallocate(scratch, 0, 0, HUGE as i64), sys_fallocate(scratch, 0, i64::MAX - 1, 2))
    } else {
        (0, 0)
    };

    for fd in [pair[0], pair[1], udp, scratch] {
        if fd >= 0 {
            sys_close(fd);
        }
    }
    let _ = sys_unlink(SCRATCH_PATH.as_ptr());
    let _ = sys_munmap(page, PAGE);
    pair_send == EFAULT && udp_send == EMSGSIZE && udp_write == EMSGSIZE && udp_receive == EAGAIN
        && fill == ENOSPC && overflow == EFBIG
}

/// [T-224] `mremap(MREMAP_MAYMOVE)` de dos páginas cuya segunda no está
/// mapeada, con la página siguiente ocupada para que no pueda crecer en su
/// sitio. Antes el núcleo copiaba el origen sin comprobarlo y el hueco era un
/// fallo de página en el núcleo. Como Linux, devuelve EFAULT y el origen sigue
/// mapeado con sus datos.
fn mremap_with_hole_faults() -> bool {
    const EFAULT: i64 = -14;
    const PAGE: usize = 4096;
    const MREMAP_MAYMOVE: i32 = 1;
    const MARK: u8 = 0x5A;
    let mapped = sys_mmap(0, 3 * PAGE, 3, 0x22); // PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS
    if mapped <= 0 {
        return false;
    }
    let first = mapped as usize;
    let _ = sys_munmap(first + PAGE, PAGE); // el hueco, dentro del rango que se mueve
    // SAFETY: la primera página acaba de mapearse con escritura y es de este proceso.
    unsafe { core::ptr::write_volatile(first as *mut u8, MARK) };
    let moved = sys_mremap(first, 2 * PAGE, 3 * PAGE, MREMAP_MAYMOVE, 0);
    // SAFETY: si el núcleo rechazó la llamada, la primera página sigue mapeada.
    let kept = moved == EFAULT && unsafe { core::ptr::read_volatile(first as *const u8) } == MARK;
    let _ = sys_munmap(first, PAGE);
    let _ = sys_munmap(first + 2 * PAGE, PAGE);
    if moved > 0 {
        let _ = sys_munmap(moved as usize, 3 * PAGE);
    }
    kept
}
