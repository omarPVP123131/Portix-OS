// userland/bin/abi-linux/src/random.rs — `abi-linux random`: el CSPRNG del núcleo visto desde un binario de Linux.
//
// [T-059, RFC-0007] Imprime su AT_RANDOM (lo puso `process_create`, el camino de `run`) y
// lanza con fork+execve un hijo, `abi-linux random-child`, que imprime el suyo (lo pone
// `execve`). Lee 64 bytes cinco veces, por getrandom (318, con y sin GRND_RANDOM),
// /dev/urandom dos veces y /dev/random: no se repite ninguna lectura, ninguna es todo
// ceros y la proporción de unos es la de bytes al azar. También dice si la CPU tiene
// RDRAND y RDSEED (CPUID se puede leer en Ring 3): `scripts/random_check.py` lo cruza con
// la línea `[T-059] CSPRNG sembrado con …` que el núcleo deja en la serie.

use crate::linux_syscall;
use portix_rt::println;

const AT_RANDOM: u64 = 25;
const GRND_RANDOM: u64 = 2;
const READ_LEN: usize = 64;

/// Los 16 bytes a los que apunta AT_RANDOM. El vector auxiliar va tras el NULL de envp.
fn at_random(envp: *const *const u8) -> Option<[u8; 16]> {
    if envp.is_null() {
        return None;
    }
    // SAFETY: el núcleo deja envp terminado en NULL y, detrás, los pares (tipo, valor) del
    // vector auxiliar hasta AT_NULL; AT_RANDOM apunta a 16 bytes de la pila del proceso.
    unsafe {
        let mut p = envp;
        while !(*p).is_null() {
            p = p.add(1);
        }
        let mut aux = p.add(1) as *const u64;
        while *aux != 0 {
            if *aux == AT_RANDOM {
                let mut out = [0u8; 16];
                core::ptr::copy_nonoverlapping(*aux.add(1) as *const u8, out.as_mut_ptr(), 16);
                return Some(out);
            }
            aux = aux.add(2);
        }
    }
    None
}

fn hex(bytes: &[u8], out: &mut [u8]) -> usize {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for (i, b) in bytes.iter().enumerate() {
        out[i * 2] = DIGITS[(b >> 4) as usize];
        out[i * 2 + 1] = DIGITS[(b & 15) as usize];
    }
    bytes.len() * 2
}

fn print_at_random(envp: *const *const u8, via: &str) -> bool {
    let pid = unsafe { linux_syscall(39, 0, 0, 0) };
    match at_random(envp) {
        Some(r) => {
            let mut buf = [0u8; 32];
            let n = hex(&r, &mut buf);
            println!("[T059] AT_RANDOM={} pid={} via={}", core::str::from_utf8(&buf[..n]).unwrap_or("?"), pid, via);
            true
        }
        None => {
            println!("[T059] AT_RANDOM ausente pid={} via={}", pid, via);
            false
        }
    }
}

fn read_device(path: &[u8], buf: &mut [u8]) -> i64 {
    let fd = unsafe { linux_syscall(2, path.as_ptr() as u64, 0, 0) };
    if fd < 0 {
        return fd;
    }
    let n = unsafe { linux_syscall(0, fd as u64, buf.as_mut_ptr() as u64, buf.len() as u64) };
    unsafe { linux_syscall(3, fd as u64, 0, 0) };
    n
}

/// `abi-linux random-child`: el hijo que lanzó `check` con execve.
pub fn child(envp: *const *const u8) -> i32 {
    if print_at_random(envp, "execve") { 0 } else { 1 }
}

/// `abi-linux random`.
pub fn check(envp: *const *const u8) -> i32 {
    let own = print_at_random(envp, "create");
    let leaf1 = core::arch::x86_64::__cpuid(1);
    let max = core::arch::x86_64::__cpuid(0).eax;
    let rdrand = leaf1.ecx & (1 << 30) != 0;
    let rdseed = max >= 7 && core::arch::x86_64::__cpuid_count(7, 0).ebx & (1 << 18) != 0;
    println!("[T059] cpu rdrand={} rdseed={}", rdrand as u8, rdseed as u8);

    let mut reads = [[0u8; READ_LEN]; 5];
    let mut sizes = [0i64; 5];
    sizes[0] = unsafe { linux_syscall(318, reads[0].as_mut_ptr() as u64, READ_LEN as u64, 0) };
    sizes[1] = unsafe { linux_syscall(318, reads[1].as_mut_ptr() as u64, READ_LEN as u64, GRND_RANDOM) };
    sizes[2] = read_device(b"/dev/urandom\0", &mut reads[2]);
    sizes[3] = read_device(b"/dev/urandom\0", &mut reads[3]);
    sizes[4] = read_device(b"/dev/random\0", &mut reads[4]);
    let all_sizes = sizes.iter().all(|&n| n == READ_LEN as i64);
    let mut distinct = true;
    for i in 0..reads.len() {
        for j in i + 1..reads.len() {
            distinct &= reads[i] != reads[j];
        }
    }
    let no_zero = reads.iter().all(|r| r.iter().any(|&b| b != 0));
    let ones: u32 = reads.iter().flat_map(|r| r.iter()).map(|b| b.count_ones()).sum();
    // 2560 bits: la media es 1280 y la desviación, 25; se acepta ±5 desviaciones.
    let balanced = (1155..=1405).contains(&ones);
    println!("[T059] lecturas getrandom={},{} urandom={},{} random={} distintas={} sin_ceros={} unos={}/2560",
        sizes[0], sizes[1], sizes[2], sizes[3], sizes[4], distinct as u8, no_zero as u8, ones);

    // El hijo: fork y execve de este mismo programa (el camino de exec.rs).
    let path = b"/bin/abi-linux\0";
    let arg1 = b"random-child\0";
    let argv = [path.as_ptr(), arg1.as_ptr(), core::ptr::null()];
    let pid = unsafe { linux_syscall(57, 0, 0, 0) };
    if pid == 0 {
        // argv y la ruta son cadenas terminadas en 0; envp, el del padre. Si execve falla, sale con 127.
        unsafe { linux_syscall(59, path.as_ptr() as u64, argv.as_ptr() as u64, envp as u64) };
        unsafe { linux_syscall(60, 127, 0, 0) };
    }
    let mut status = 0i32;
    let waited = unsafe { crate::linux_syscall6(61, pid as u64, &mut status as *mut i32 as u64, 0, 0, 0, 0) };
    let child_ok = pid > 0 && waited == pid && status == 0;
    println!("[T059] hijo pid={} wait4={} estado={:#x}", pid, waited, status);

    if own && all_sizes && distinct && no_zero && balanced && child_ok {
        println!("[T059-AZAR-PASS] getrandom, /dev/urandom y /dev/random no repiten; AT_RANDOM en run y en execve");
        0
    } else {
        println!("[T059-AZAR-FAIL] lecturas repetidas, cortas o sesgadas, o falta AT_RANDOM");
        1
    }
}
