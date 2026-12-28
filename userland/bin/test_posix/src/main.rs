#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;
use alloc::string::String;
use portix_rt::{
    println, print, getpid, fork, waitpid, exit, sleep,
    getcwd, chdir, pipe, stat, dup2, File,
    O_RDONLY, O_WRONLY, O_CREAT, O_APPEND, O_TRUNC, WNOHANG,
};

mod helpers;
mod suite;

use helpers::*;

// ═══════════════════════════════════════════════════════════════════════════════
//  ÉPICA 58 — Manejadores de señales de usuario (entrega real + sigreturn)
// ═══════════════════════════════════════════════════════════════════════════════
use core::sync::atomic::{AtomicU64, Ordering};

static SIG_HITS: AtomicU64 = AtomicU64::new(0);
static SIG_LAST: AtomicU64 = AtomicU64::new(0);
static SIG_CHLD_HITS: AtomicU64 = AtomicU64::new(0);
static SIG_ALT_HITS: AtomicU64 = AtomicU64::new(0);

/// Manejador ordinario: registra la señal y retorna normalmente. El retorno
/// pasa por el trampolín de sigreturn del kernel, que restaura el contexto.
extern "C" fn usr1_handler(sig: u64) {
    SIG_HITS.fetch_add(1, Ordering::SeqCst);
    SIG_LAST.store(sig, Ordering::SeqCst);
}

/// Manejador de SIGSEGV: termina el proceso con código distintivo (99).
extern "C" fn segv_handler(sig: u64) {
    portix_rt::exit(if sig == 11 { 99 } else { 98 });
}

/// Manejador de SIGCHLD: contabiliza la notificación del progenitor.
extern "C" fn chld_handler(sig: u64) {
    if sig == 17 {
        SIG_CHLD_HITS.fetch_add(1, Ordering::SeqCst);
    }
}

/// Manejador que restaura el contexto mediante la syscall EXPLÍCITA
/// rt_sigreturn en lugar del trampolín.
static SI_INFO_PTR: AtomicU64 = AtomicU64::new(0);
static SEEN_SIGNAL: AtomicU64 = AtomicU64::new(0);
static SI_CODE: AtomicU64 = AtomicU64::new(0);
static SI_PID: AtomicU64 = AtomicU64::new(0);
static SI_VALUE: AtomicU64 = AtomicU64::new(0);
static SI_MASCARA: AtomicU64 = AtomicU64::new(0);

/// [CICLO 48] Manejador SA_SIGINFO: copia los campos de `siginfo_t` que
/// entrega el nucleo (si_signo @0, si_code @8, si_pid @16, si_value @24) y la
/// mascara de senales vigente dentro del manejador.
extern "C" fn siginfo_handler(sig: u64, info: *const u8, _ctx: u64) {
    SI_INFO_PTR.store(info as u64, Ordering::SeqCst);
    SIG_LAST.store(sig, Ordering::SeqCst);
    if !info.is_null() {
        unsafe {
            SEEN_SIGNAL.store(core::ptr::read_unaligned(info as *const i32) as u64, Ordering::SeqCst);
            SI_CODE.store(core::ptr::read_unaligned(info.add(8) as *const i32) as i64 as u64, Ordering::SeqCst);
            SI_PID.store(core::ptr::read_unaligned(info.add(16) as *const u32) as u64, Ordering::SeqCst);
            SI_VALUE.store(core::ptr::read_unaligned(info.add(24) as *const u64), Ordering::SeqCst);
        }
    }
    let mut m: u64 = 0;
    let _ = portix_rt::syscall::sys_sigprocmask(0, core::ptr::null(), &mut m as *mut u64);
    SI_MASCARA.store(m, Ordering::SeqCst);
}

static RT_ORDER: [AtomicU64; 8] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];
static RT_N: AtomicU64 = AtomicU64::new(0);

/// [CICLO 48] Manejador SA_SIGINFO que anota (senal << 32 | si_value) en
/// orden de llegada para verificar la cola FIFO de senales de tiempo real.
extern "C" fn rt_order_handler(sig: u64, info: *const u8, _ctx: u64) {
    let v = if info.is_null() { 0 } else { unsafe { core::ptr::read_unaligned(info.add(24) as *const u64) } };
    let i = RT_N.fetch_add(1, Ordering::SeqCst) as usize;
    if i < 8 { RT_ORDER[i].store((sig << 32) | (v & 0xFFFF_FFFF), Ordering::SeqCst); }
}

extern "C" fn explicit_rt_handler(_sig: u64) {
    SIG_ALT_HITS.fetch_add(1, Ordering::SeqCst);
    let frame = portix_rt::syscall::sigframe_ptr();
    let _ = portix_rt::syscall::sys_rt_sigreturn(frame);
    // Si el kernel rechazase el frame, el retorno normal usa el trampolín.
}

// [CICLO 47-b] Utilidades para pruebas reales de utilidades de texto: ejecutan
// una orden en /bin/sh (fork+execve+waitpid) y leen el resultado desde /tmp.
fn run_sh(order: &str) -> i32 {
    let mut c: Vec<u8> = Vec::from(order.as_bytes()); c.push(0);
    let pid = fork();
    if pid == 0 {
        let argv: [*const u8; 4] = [b"/bin/sh\0".as_ptr(), b"-c\0".as_ptr(), c.as_ptr(), core::ptr::null()];
        portix_rt::syscall::sys_execve(b"/bin/sh\0".as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
        exit(127);
    }
    let mut st = 0; waitpid(pid as i32, &mut st, 0);
    portix_rt::wexitstatus(st)
}
fn read_text_file(path: &str) -> String {
    let d = portix_rt::fs::read(path).unwrap_or_default();
    String::from(core::str::from_utf8(&d).unwrap_or(""))
}

/// Origen del montaje de `/` según /proc/mounts (`/dev/sda3`, `/dev/ram0`...), o vacío.
fn root_mount_source() -> String {
    mount_source_of("/").unwrap_or_default()
}

/// Origen del montaje cuyo punto es `target` en /proc/mounts, o `None` si no es un punto de montaje.
fn mount_source_of(target: &str) -> Option<String> {
    read_text_file("/proc/mounts").lines()
        .find(|line| line.split(' ').nth(1) == Some(target))
        .and_then(|line| line.split(' ').next().map(String::from))
}

/// [T-245] ¿Se arrancó desde la ISO? Entonces la raíz es el ext2 del ramdisk (`/dev/ram0`)
/// y no hay FAT de arranque en /boot (docs/STORAGE.md): /boot es un directorio normal de la
/// raíz. Las pruebas de /boot comprueban ese contrato en la ISO y la FAT de solo lectura en
/// el disco. Un núcleo que montara la raíz en RAM al arrancar del disco no se esconde aquí:
/// el runner exige en ese modo la raíz del disco (L3).
fn booted_from_iso() -> bool {
    root_mount_source() == "/dev/ram0"
}

/// [T-245] El contrato de /boot en la ISO: no es un punto de montaje y no tiene núcleo.
fn iso_boot_dir_is_plain() -> bool {
    let mut st = portix_rt::fs::Stat::default();
    let kernel = portix_rt::syscall::sys_stat(b"/boot/kernel.bin\0".as_ptr(), &mut st as *mut _ as *mut u8);
    mount_source_of("/boot").is_none() && kernel == -2
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    println!("\n=== PORTIX POSIX & KERNEL STRESS SUITE (100% PURE RUST) ===");
    let (my_pid, cwd_buf) = suite::basics::run();
    suite::privilege_rules::run();
    suite::linux_permission_rules::run();
    suite::tests_4929_4933::run();
    suite::open_file_descriptors::run();
    suite::leaf_pte_lock::run();
    suite::net_driver_relaunch::run();
    suite::net_driver_replace::run();
    suite::credentials_fail_closed::run();
    suite::linux_setuid::run();
    suite::clock_jump_timers::run();
    suite::dns_rejection::run();
    suite::cpu_accounting_and_forks::run(my_pid, cwd_buf);
    suite::tests_0022_0058::run();
    suite::tests_0059_0103::run();
    suite::tests_0104_0153::run();
    suite::tests_0154_0209::run();
    suite::tests_0210_0259::run();
    suite::tests_0260_0311::run();
    suite::tests_0312_0370::run();
    suite::tests_0371_0422::run(my_pid);
    suite::tests_0423_0470::run(my_pid);
    suite::tests_0471_0524::run(my_pid);
    suite::tests_0525_0585::run(my_pid);
    suite::tests_0586_0641::run();
    suite::tests_0642_0698::run(my_pid);
    suite::tests_0699_0750::run(my_pid);
    suite::tests_0751_0814::run(my_pid);
    suite::tests_0815_0875::run(my_pid);
    suite::tests_0876_0940::run(my_pid);
    suite::tests_0941_1001::run(my_pid);
    suite::tests_1002_1050::run(my_pid);
    suite::tests_1051_1104::run(my_pid);
    suite::tests_1105_1154::run(my_pid);
    suite::tests_1155_1218::run(my_pid);
    suite::tests_1219_1262::run(my_pid);
    suite::tests_1263_1311::run(my_pid);
    suite::tests_1312_1357::run(my_pid);
    suite::tests_1358_1403::run();
    suite::tests_1404_1457::run();
    suite::tests_1458_1513::run();
    suite::tests_1514_1574::run();
    suite::tests_1575_1637::run();
    suite::tests_1638_1701::run();
    suite::tests_1702_1767::run();
    suite::tests_1768_1838::run();
    suite::tests_1839_1899::run();
    suite::tests_1900_1944::run();
    suite::tests_1945_2009::run();
    suite::tests_2010_2072::run();
    suite::tests_2073_2142::run();
    suite::tests_2143_2208::run();
    suite::tests_2209_2282::run();
    suite::tests_2283_2349::run();
    suite::tests_2351_2420::run();
    suite::tests_2421_2492::run();
    suite::tests_2493_2565::run();
    suite::tests_2566_2628::run();
    suite::tests_2629_2679::run();
    suite::tests_2680_2755::run();
    suite::tests_2756_2812::run(my_pid);
    suite::tests_2813_2940::run();
    suite::tests_2966_3150::run();
    suite::tests_3151_3987::run();
    suite::tests_3988_4371::run();
    suite::tests_4366_4371::run();
    suite::tests_4372_4916::run();
    suite::tests_4917_4924::run();
    suite::tests_4925_4926::run();
    println!("=== ALL POSIX TESTS COMPLETED SUCCESSFULLY ===\n");
    0
}
