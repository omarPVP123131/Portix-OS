// userland/bin/linux-bench/src/main.rs — Mediciones TSC de la ABI de Linux desde un proceso de Linux.
//
// [T-283, RFC-0005] Estos modos estaban en portix-bench, que es nativo, y llamaban por
// `syscall`: cada llamada cruzaba la frontera entre las dos ABI y, en el modo `watch`, pasaba
// además por el contador global de cruces (una línea de caché compartida entre las CPU, que
// falseaba el escalado). Aquí el proceso es de Linux (linux-rt, sin la nota «Portix»), así que
// mide la puerta `syscall` tal como la usa un binario de Linux. Las salidas son las de antes.
//
//   linux-bench syscall [N]                         desglose del coste de una llamada vacía
//   linux-bench meta [N] [dir] [stat|open|create]   operaciones de metadatos
//   linux-bench scale [N] [munmap|fork]             escalado con dos CPU / fork con memoria
//
// La llamada nativa (`int 0x80` getpid) la sigue midiendo `portix-bench` ([BENCH 1/3]).
#![no_std]
#![no_main]

mod fork_cow;
mod metadata;
mod scaling;
mod smp;
mod syscall_cost;

use linux_rt::{arg, arg_number, println};

/// Contador de ciclos de la CPU.
#[inline(always)]
pub(crate) fn read_tsc() -> u64 {
    // SAFETY: rdtsc sólo lee el contador de la CPU (Ring 3 lo puede leer en Portix).
    unsafe { core::arch::x86_64::_rdtsc() }
}

const USAGE: &str = "uso: linux-bench syscall [N] | meta [N] [dir] [stat|open|create] | scale [N] [munmap|fork]";

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let number = |i: usize, default: u64| arg_number(argc, argv, i).unwrap_or(default);
    match arg(argc, argv, 1) {
        b"syscall" => syscall_cost::syscall_breakdown(number(2, 200_000).clamp(1000, 10_000_000)),
        b"meta" => {
            let dir = if argc >= 4 { arg(argc, argv, 3) } else { b"/root" };
            metadata::metadata_ops(number(2, 20_000).clamp(5, 10_000_000), dir, arg(argc, argv, 4))
        }
        b"scale" => {
            let n = number(2, 200_000).clamp(1000, 10_000_000);
            match arg(argc, argv, 3) {
                b"munmap" => fork_cow::munmap_after_fork(n),
                b"fork" => fork_cow::fork_cow(n),
                _ => scaling::scalability(n),
            }
        }
        _ => {
            println!("{}", USAGE);
            2
        }
    }
}
