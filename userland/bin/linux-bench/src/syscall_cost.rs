//! [2.2.0] Desglose del coste de una syscall vacía, en ciclos TSC por llamada.
//!
//! Las sondas son números privados de la puerta `syscall` del núcleo (isr.asm y syscall/mod.rs):
//!   marco       0x5F0B  syscall, swapgs, pila del núcleo, 20 registros y 16 XMM, sysretq
//!   marco_iretq 0x5F0E  lo mismo, saliendo siempre con iretq
//!   rust        0x5F0C  + llamada a linux_syscall_dispatch (vuelve al entrar)
//!   envoltura   0x5F0D  + prólogo y epílogo (cerrojos, señales, planificador)
//!   getppid     110     + el cuerpo de getppid (ABI Linux)
//! El coste de la puerta nativa (`int 0x80` getpid) lo mide `portix-bench` ([BENCH 1/3]): desde
//! este proceso de Linux sería un cruce de la frontera (T-283).

use linux_rt::println;
use linux_rt::sys::{self, call, call0};

use crate::read_tsc;
use crate::smp::smp_number;

/// `gs_invalido` de /proc/smp: veces que el núcleo se encontró con un GS que no era el suyo.
fn gs_invalid_count() -> u64 {
    smp_number("gs_invalido:", " ")
}

pub(crate) fn syscall_breakdown(n: u64) -> i32 {
    let measure = |nr: u64| -> u64 {
        for _ in 0..1000 {
            core::hint::black_box(call0(nr));
        }
        let mut best = u64::MAX;
        for _ in 0..5 {
            let t0 = read_tsc();
            for _ in 0..n / 5 {
                core::hint::black_box(call0(nr));
            }
            best = best.min(read_tsc().saturating_sub(t0) / (n / 5));
        }
        best
    };
    // Una línea por sonda: si alguna se cuelga, el registro dice cuál.
    let measure_and_count = |name: &str, nr: u64| -> u64 {
        println!("[SYSCALL] sonda {} (nr {:#x})...", name, nr);
        let c = measure(nr);
        println!("[SYSCALL] sonda {}: {} ciclos, gs_invalido={}", name, c, gs_invalid_count());
        c
    };
    let frame = measure_and_count("marco", 0x5F0B);
    let iretq_frame = measure_and_count("marco_iretq", 0x5F0E);
    let rust = measure_and_count("rust", 0x5F0C);
    let wrapper = measure_and_count("envoltura", 0x5F0D);
    let getppid = measure_and_count("getppid", sys::GETPPID);
    if call0(0x5F0B) != 0 || call0(0x5F0D) != 0 {
        println!("[SYSCALL] FALLO: el nucleo no tiene las sondas de coste");
        return 1;
    }
    // [2.2.0] Una instrucción CPUID desde Ring 3 (hoja 0): con KVM es una salida de la VM.
    // glibc hace ~43 por proceso al arrancar (la vida de px-bench).
    let cpuid = {
        let mut best = u64::MAX;
        for _ in 0..5 {
            let t0 = read_tsc();
            for _ in 0..200 {
                core::hint::black_box(core::arch::x86_64::__cpuid(0));
            }
            best = best.min(read_tsc().saturating_sub(t0) / 200);
        }
        best
    };
    println!("[SYSCALL] cpuid desde Ring 3: {} ciclos (mejor de 5 x 200)", cpuid);
    // [2.2.0] El mismo CPUID en el núcleo con el XCR0 actual y con el de antes (x87|SSE|AVX):
    // con KVM, un XCR0 distinto del del anfitrión obliga a KVM a ejecutar XSETBV en cada salida
    // (otra salida más con VMX anidado).
    let osxsave = core::arch::x86_64::__cpuid(1).ecx & (1 << 27) != 0;
    let xcr0 = if !osxsave {
        0
    } else {
        let (lo, hi): (u32, u32);
        // SAFETY: con OSXSAVE (comprobado), xgetbv(0) se puede ejecutar en Ring 3 y sólo lee XCR0.
        unsafe {
            core::arch::asm!("xgetbv", in("ecx") 0u32, out("eax") lo, out("edx") hi, options(nomem, nostack));
        }
        (hi as u64) << 32 | lo as u64
    };
    let d = core::arch::x86_64::__cpuid_count(0xD, 0);
    let supported = (d.edx as u64) << 32 | d.eax as u64;
    // Alternadas y el mínimo de tres de cada (la primera llamada calienta).
    let (mut k_actual, mut k_inherited) = (i64::MAX, i64::MAX);
    for _ in 0..3 {
        // SAFETY: la sonda 0x5F0F sólo mide un CPUID en el núcleo; no lee ni escribe memoria.
        k_actual = k_actual.min(unsafe { call(0x5F0F, 0, 0, 0) });
        // SAFETY: la de arriba.
        k_inherited = k_inherited.min(unsafe { call(0x5F0F, 1, 0, 0) });
    }
    println!("[SYSCALL] cpuid en el nucleo: {} ciclos con xcr0={:#x} (soportado {:#x}, area {} B); {} con xcr0={:#x} (x87|SSE|AVX)",
             k_actual, xcr0, supported, d.ebx, k_inherited, xcr0 & 7);
    println!("[SYSCALL] ciclos/llamada (mejor de 5): marco={} rust={} envoltura={} getppid={}",
             frame, rust, wrapper, getppid);
    println!("[SYSCALL] salida: marco con sysretq={} con iretq={}", frame, iretq_frame);
    println!("[SYSCALL] reparto: entrada+marco+salida={} llamada_rust={} prologo+epilogo={} cuerpo={}",
             frame, rust.saturating_sub(frame), wrapper.saturating_sub(rust), getppid.saturating_sub(wrapper));
    0
}
