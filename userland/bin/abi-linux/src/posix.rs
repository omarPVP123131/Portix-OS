// userland/bin/abi-linux/src/posix.rs — `abi-linux posix N`: las llamadas de Linux de test_posix.
//
// [T-283, RFC-0005] test_posix es nativo; sus pruebas de la ABI de Linux (TEST 2661-2665,
// 2677-2680 y el `stat` de la 4969) hacían las llamadas por `syscall` desde ese nativo y
// cruzaban la frontera. Ahora las hace este binario de Linux, que imprime cada resultado como
// una línea `clave=valor`; test_posix lo lanza con la salida en una tubería
// (`helpers/linux_probes.rs`), lo lee y decide con las condiciones de siempre.

use linux_rt::println;
use linux_rt::sys::{self, call, call0, call6};

const CLONE_PARENT_SETTID: u64 = 0x0010_0000;
const SIGCHLD: u64 = 17;
const FUTEX_WAIT_PRIVATE: u64 = 128;
const FUTEX_WAKE_PRIVATE: u64 = 1 | 128;
const PROT_READ: u64 = 1;
const MAP_PRIVATE: u64 = 2;

/// `struct clone_args` de Linux (clone3, 88 bytes).
#[repr(C)]
#[derive(Default)]
struct CloneArgs {
    flags: u64,
    pidfd: u64,
    child_tid: u64,
    parent_tid: u64,
    exit_signal: u64,
    stack: u64,
    stack_size: u64,
    tls: u64,
    set_tid: u64,
    set_tid_size: u64,
    cgroup: u64,
}

/// wait4 del hijo `pid`: (pid devuelto, código de salida o -1).
fn reap(pid: i64) -> (i64, i64) {
    let mut st = 0i32;
    let w = sys::wait4(pid, &mut st, 0, None);
    (w, sys::exit_status(st).map_or(-1, |c| c as i64))
}

/// TEST 2677: clone(CLONE_PARENT_SETTID | SIGCHLD) sin pila nueva; el hijo sale con 42.
fn clone_parent_settid() {
    let mut ptid: i32 = 0;
    let mut ctid: i32 = 0;
    // SAFETY: sin pila nueva el hijo sigue en una copia de esta pila (como fork) y sale sin
    // volver; `ptid` y `ctid` son memoria del proceso.
    let ret = unsafe {
        call6(sys::CLONE, CLONE_PARENT_SETTID | SIGCHLD, 0, &mut ptid as *mut i32 as u64,
              &mut ctid as *mut i32 as u64, 0, 0)
    };
    if ret == 0 {
        sys::exit_group(42);
    }
    let (w, code) = if ret > 0 { reap(ret) } else { (-1, -1) };
    println!("clone={}\nwait4={}\nexit={}\nptid={}", ret, w, code, ptid);
}

/// TEST 2678 y 2679: clone3 con un tamaño corto (-EINVAL) y con la estructura entera.
fn clone3(short: bool) {
    let args = CloneArgs::default();
    let size = if short { 8 } else { core::mem::size_of::<CloneArgs>() as u64 };
    // SAFETY: `args` es memoria del proceso de al menos `size` bytes; sin pila nueva el hijo
    // sigue en una copia de esta pila (como fork) y sale sin volver.
    let ret = unsafe { call(sys::CLONE3, &args as *const CloneArgs as u64, size, 0) };
    if ret == 0 {
        sys::exit_group(43);
    }
    if short {
        println!("clone3={}", ret);
        return;
    }
    let (w, code) = if ret > 0 { reap(ret) } else { (-1, -1) };
    println!("clone3={}\nwait4={}\nexit={}", ret, w, code);
}

/// TEST 2680: futex WAKE sin esperadores, WAIT con valor distinto y WAIT con plazo de 100 ms.
fn futex() {
    let value: u32 = 42;
    let futex = |op: u64, val: u64, ts: u64| -> i64 {
        // SAFETY: `value` vive toda la función; `ts` es 0 o un `struct timespec` del proceso.
        unsafe { call6(sys::FUTEX, &value as *const u32 as u64, op, val, ts, 0, 0) }
    };
    let woken = futex(FUTEX_WAKE_PRIVATE, 1, 0);
    let different = futex(FUTEX_WAIT_PRIVATE, 41, 0);
    let deadline = [0i64, 100_000_000];
    let t0 = sys::clock_gettime(1).unwrap_or((0, 0));
    let timed_out = futex(FUTEX_WAIT_PRIVATE, 42, deadline.as_ptr() as u64); // relativo: 100 ms
    let t1 = sys::clock_gettime(1).unwrap_or((0, 0));
    let ms = (t1.0 - t0.0) * 1000 + (t1.1 - t0.1) / 1_000_000;
    println!("wake={}\nwait_different={}\nwait_timeout={}\nms={}", woken, different, timed_out, ms);
}

/// Byte i del fichero de la TEST 4969: la ruta (con su 0) al principio de la página 1 y, en lo
/// demás, la fórmula de `t179_byte` de test_posix.
fn t4969_byte(path: &[u8], i: usize) -> u8 {
    if i >= 4096 && i < 4096 + path.len() + 1 {
        return if i - 4096 < path.len() { path[i - 4096] } else { 0 };
    }
    (i.wrapping_mul(13).wrapping_add(101) % 251) as u8 | 1
}

/// TEST 4969: mapea `path` privado de sólo lectura sin tocarlo y hace stat(2) de Linux con la
/// ruta DENTRO de la página 1 (la que el núcleo intenta sin el cerrojo grande); después compara
/// las páginas con el fichero.
fn stat_mapped(path: &[u8], len: usize) {
    let mut cpath = [0u8; 64];
    if path.is_empty() || path.len() >= cpath.len() || len < 3 * 4096 {
        println!("mmap=-22");
        return;
    }
    cpath[..path.len()].copy_from_slice(path);
    let fd = sys::open(&cpath[..path.len() + 1], 0);
    if fd < 0 {
        println!("mmap={}", fd);
        return;
    }
    // SAFETY: mmap de un fichero abierto, sin dirección fija: no toca memoria del proceso.
    let base = unsafe { call6(sys::MMAP, 0, len as u64, PROT_READ, MAP_PRIVATE, fd as u64, 0) };
    sys::close(fd as u64);
    if base <= 0 || (base as u64) >= 0xFFFF_F000_0000_0000 {
        println!("mmap={}", if base > 0 { -1 } else { base });
        return;
    }
    let mut st = [0u8; 144];
    // SAFETY: la ruta está en la página 1 del mapeo (el núcleo la lee al copiarla); `st` es un
    // `struct stat` de Linux.
    let r = unsafe { call(sys::STAT, base as u64 + 4096, st.as_mut_ptr() as u64, 0) };
    let (mut bad1, mut bad02) = (0usize, 0usize);
    for i in 0..len {
        // SAFETY: `base..base + len` es el mapeo de sólo lectura de arriba.
        let b = unsafe { core::ptr::read_volatile((base as usize + i) as *const u8) };
        if b != t4969_byte(path, i) {
            if i / 4096 == 1 { bad1 += 1; } else { bad02 += 1; }
        }
    }
    // SAFETY: deshace el mapeo de arriba, que nadie más usa.
    unsafe { call(sys::MUNMAP, base as u64, len as u64, 0) };
    println!("mmap={}\nstat={}\nbad_page1={}\nbad_pages02={}", base, r, bad1, bad02);
}

/// `abi-linux posix N [args…]`: sale con 0 si sabe hacer la prueba N (el veredicto es de
/// test_posix) y con 2 si no.
pub fn run(argc: i32, argv: *const *const u8) -> i32 {
    match linux_rt::arg(argc, argv, 2) {
        b"2661" => println!("getpid={}", call0(sys::GETPID)),
        b"2662" => println!("getuid={}", call0(sys::GETUID)),
        b"2663" => println!("getgid={}", call0(sys::GETGID)),
        b"2664" => println!("clock_gettime={}", sys::clock_gettime(0).err().unwrap_or(0)),
        b"2665" => {
            let mut buf = [0u8; 16];
            // SAFETY: `buf` es memoria del proceso de 16 bytes.
            let r = unsafe { call(sys::GETRANDOM, buf.as_mut_ptr() as u64, buf.len() as u64, 0) };
            println!("getrandom={}", r);
        }
        b"2677" => clone_parent_settid(),
        b"2678" => clone3(true),
        b"2679" => clone3(false),
        b"2680" => futex(),
        b"4969" => {
            let len = linux_rt::arg_number(argc, argv, 4).unwrap_or(0) as usize;
            stat_mapped(linux_rt::arg(argc, argv, 3), len);
        }
        other => {
            println!("abi-linux posix: prueba desconocida {:?}", core::str::from_utf8(other).unwrap_or("?"));
            return 2;
        }
    }
    0
}
