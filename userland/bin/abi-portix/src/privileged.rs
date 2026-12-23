// userland/bin/abi-portix/src/privileged.rs — `abi-portix privileged` (T-056, RFC-0004).
//
// Un proceso nativo baja a uid 1001 con setresuid y prueba las llamadas nativas de
// hardware: sin concesión tienen que dar EPERM (también GRANT_DEVICE/REVOKE_DEVICE,
// root-only desde T-139), y BLOCK_READ, retirada, ENOSYS. El proceso termina después;
// el shell que lo lanzó sigue siendo root.
//
// [T-283] Antes lo hacía `abi-linux privileged`, un nativo que bajaba de uid por el
// setresuid de Linux (puerta `syscall`) porque la ABI se elegía por instrucción. Con la
// personalidad por proceso (T-058) un binario de Linux ya no llega a `int 0x80` en `strict`
// (lo prueba `abi-portix border`); lo que queda de T-056 es lo nativo, y va por su puerta.

use portix_rt::println;
use portix_rt::syscall::{sys_geteuid, sys_getpid, sys_setresuid};

/// Llamada nativa de Portix por `int 0x80` (rax = número; rdi, rsi, rdx, r10): las de hardware
/// no tienen envoltorio en `portix-rt`.
#[inline]
unsafe fn native(n: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> i64 {
    let ret: i64;
    core::arch::asm!(
        "int $0x80",
        inlateout("rax") n as i64 => ret,
        in("rdi") a1, in("rsi") a2, in("rdx") a3, in("r10") a4,
        lateout("rcx") _, lateout("r11") _,
        options(nostack)
    );
    ret
}

pub fn check() -> i32 {
    let su = sys_setresuid(1001, 1001, 1001);
    let euid = sys_geteuid();
    let pid = sys_getpid();
    let mut sector = [0u8; 512];
    // SAFETY: las llamadas de hardware sin privilegios vuelven sin tocar nada; si BLOCK_READ
    // escribiera, `sector` tiene los 512 bytes de un sector.
    let (blk, irq, port, inb, outb, mmio) = unsafe {
        (native(17, 0, 0, 1, sector.as_mut_ptr() as u64), native(16, 7, pid as u64, 0, 0),
         native(18, 0x80, 1, 0, 0), native(19, 0x80, 0, 0, 0), native(20, 0x80, 0, 0, 0),
         native(21, 0xFD00_0000, 4096, 0, 0))
    };
    // [T-139, RFC-0004] La concesión (GRANT_DEVICE) y su revocación también son
    // root-only: un proceso a uid 1001 no puede concederse a sí mismo el
    // hardware, ni concedérselo a otro.
    let (g, r) = unsafe { (native(358, pid as u64, 0, 0x80, 1), native(359, pid as u64, 0, 0x80, 1)) };
    let signature = sector[510] == 0x55 && sector[511] == 0xAA;
    println!("[ABI-PORTIX] setresuid(1001)={} euid={}: block_read={} (firma MBR leida={}) reg_irq={} ioport={} ioread={} iowrite={} mmap_device={} grant={} revoke={}",
        su, euid, blk, signature, irq, port, inb, outb, mmio, g, r);
    if su == 0 && euid == 1001 && blk == -38 && irq == -1 && port == -1 && inb == -1 && outb == -1 && mmio == -1 && g == -1 && r == -1 {
        println!("[PORTIX-ABI-HW-PASS] nativo sin privilegios: EPERM en las cinco llamadas de hardware, en GRANT_DEVICE/REVOKE_DEVICE y BLOCK_READ retirada");
        0
    } else {
        println!("[PORTIX-ABI-HW-FAIL] un nativo sin privilegios llega al hardware");
        1
    }
}
