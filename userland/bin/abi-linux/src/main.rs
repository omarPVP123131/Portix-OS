// userland/bin/abi-linux — Verificador de la compatibilidad binaria Linux
// Portix OS v6.0 'Chronos' (Bloque VII / ciclo de mantenimiento v6.x)
//
// Ejercita la puerta SYSCALL (MSR IA32_LSTAR) del kernel con el ABI Linux
// x86_64 y comprueba que el traductor del microkernel las atiende: es la
// demostración, desde Ring 3, de la compatibilidad binaria declarada en la
// congelación de la ABI (/proc/abi).
//
// 100% Rust no_std, sin libc, sin dependencias externas.

#![no_std]
#![no_main]

use portix_rt::println;

mod border;
mod random;

/// Invoca una llamada al sistema por la puerta `syscall` (ABI Linux x86_64).
///
/// Convención del ABI Linux: número en RAX, argumentos en RDI, RSI, RDX,
/// R10, R8 y R9; el kernel devuelve el resultado en RAX. `syscall` destruye
/// RCX (RIP de retorno) y R11 (RFLAGS), que el kernel reconstruye.
#[inline]
unsafe fn linux_syscall6(n: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64) -> i64 {
    let ret: i64;
    core::arch::asm!(
        "syscall",
        inlateout("rax") n as i64 => ret,
        in("rdi") a1,
        in("rsi") a2,
        in("rdx") a3,
        in("r10") a4,
        in("r8") a5,
        in("r9") a6,
        lateout("rcx") _,
        lateout("r11") _,
        options(nostack)
    );
    ret
}

#[inline]
unsafe fn linux_syscall(n: u64, a1: u64, a2: u64, a3: u64) -> i64 {
    linux_syscall6(n, a1, a2, a3, 0, 0, 0)
}

const MSG: &[u8] = b"[ABI-LINUX] write(1) entregado por la puerta SYSCALL del kernel Portix\n";

/// Llamada nativa de Portix por `int 0x80` (rax = número; rdi, rsi, rdx, r10).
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

/// [T-056, RFC-0004] `abi-linux privilegiadas`: un programa que habla la ABI de Linux
/// baja a uid 1001 con el setresuid de Linux (117, puerta SYSCALL) y prueba las seis
/// llamadas nativas de hardware por `int 0x80`. Hoy la ABI se elige por instrucción,
/// así que cualquier binario de Linux puede llegar a ellas: sin root tienen que dar
/// EPERM, y BLOCK_READ, retirada, ENOSYS. El proceso termina después; el shell que
/// lo lanzó sigue siendo root.
fn privileged() -> i32 {
    // setresuid y no setuid: la 105 de Linux aún no está traducida (da ENOSYS).
    let su = unsafe { linux_syscall(117, 1001, 1001, 1001) };
    let euid = unsafe { linux_syscall(107, 0, 0, 0) };
    let pid = unsafe { linux_syscall(39, 0, 0, 0) };
    let mut sector = [0u8; 512];
    let blk = unsafe { native(17, 0, 0, 1, sector.as_mut_ptr() as u64) };
    let irq = unsafe { native(16, 7, pid as u64, 0, 0) };
    let port = unsafe { native(18, 0x80, 1, 0, 0) };
    let inb = unsafe { native(19, 0x80, 0, 0, 0) };
    let outb = unsafe { native(20, 0x80, 0, 0, 0) };
    let mmio = unsafe { native(21, 0xFD00_0000, 4096, 0, 0) };
    let signature = sector[510] == 0x55 && sector[511] == 0xAA;
    println!("[ABI-LINUX] setresuid(1001)={} euid={}: block_read={} (firma MBR leida={}) reg_irq={} ioport={} ioread={} iowrite={} mmap_device={}",
        su, euid, blk, signature, irq, port, inb, outb, mmio);
    if su == 0 && euid == 1001 && blk == -38 && irq == -1 && port == -1 && inb == -1 && outb == -1 && mmio == -1 {
        println!("[LINUX-ABI-HW-PASS] binario de Linux sin privilegios: EPERM en las cinco llamadas de hardware y BLOCK_READ retirada");
        0
    } else {
        println!("[LINUX-ABI-HW-FAIL] un binario de Linux sin privilegios llega al hardware");
        1
    }
}

/// [T-103] `abi-linux hora`: un binario de Linux sin privilegios no cambia la
/// hora. settimeofday (164) y clock_settime (227) se traducen desde T-103 y
/// dan EPERM sin root; la hora no se mueve.
fn clock() -> i32 {
    let su = unsafe { linux_syscall(117, 1001, 1001, 1001) };
    let euid = unsafe { linux_syscall(107, 0, 0, 0) };
    let mut a = [0i64; 2];
    let mut b = [0i64; 2];
    unsafe { linux_syscall(228, 0, a.as_mut_ptr() as u64, 0) };
    let ts = [a[0] + 86_400, 0i64];
    let cs = unsafe { linux_syscall(227, 0, ts.as_ptr() as u64, 0) };
    let tv = [a[0] + 86_400, 0i64];
    let st = unsafe { linux_syscall(164, tv.as_ptr() as u64, 0, 0) };
    unsafe { linux_syscall(228, 0, b.as_mut_ptr() as u64, 0) };
    println!("[ABI-LINUX] setresuid(1001)={} euid={}: clock_settime={} settimeofday={} hora antes={} despues={}",
        su, euid, cs, st, a[0], b[0]);
    if su == 0 && euid == 1001 && cs == -1 && st == -1 && b[0] - a[0] <= 2 {
        println!("[LINUX-ABI-HORA-PASS] binario de Linux sin privilegios: EPERM en settimeofday y clock_settime, la hora no se mueve");
        0
    } else {
        println!("[LINUX-ABI-HORA-FAIL] un binario de Linux sin privilegios cambia la hora o la llamada no responde como Linux");
        1
    }
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, envp: *const *const u8) -> i32 {
    if argc >= 2 {
        // SAFETY: el núcleo deja en argv `argc` punteros a cadenas terminadas en 0.
        let a1 = unsafe {
            let p = *argv.add(1);
            let mut n = 0usize;
            while !p.is_null() && *p.add(n) != 0 { n += 1; }
            if p.is_null() { &[][..] } else { core::slice::from_raw_parts(p, n) }
        };
        if a1 == b"privilegiadas" { return privileged(); }
        if a1 == b"hora" { return clock(); }
        if a1 == b"azar" { return random::check(envp); }
        if a1 == b"azar-hijo" { return random::child(envp); }
        if a1 == b"frontera" { return border::check(envp); }
    }
    println!("=== Verificador de ABI Linux (puerta SYSCALL / MSR LSTAR) ===");

    let mut ok = 0u32;
    let mut total = 0u32;

    // 1) getpid (39): traducción directa a sys_getpid del ABI nativo
    let pid = unsafe { linux_syscall(39, 0, 0, 0) };
    total += 1;
    if pid > 0 {
        ok += 1;
        println!("  [OK] getpid()    [39]  -> {}", pid);
    } else {
        println!("  [FALLO] getpid() [39]  -> {}", pid);
    }

    // 2) getppid (110)
    let ppid = unsafe { linux_syscall(110, 0, 0, 0) };
    total += 1;
    if ppid >= 0 {
        ok += 1;
        println!("  [OK] getppid()   [110] -> {}", ppid);
    } else {
        println!("  [FALLO] getppid() [110] -> {}", ppid);
    }

    // 3) getuid (102) / geteuid (107)
    let uid = unsafe { linux_syscall(102, 0, 0, 0) };
    let euid = unsafe { linux_syscall(107, 0, 0, 0) };
    total += 2;
    if uid >= 0 { ok += 1; println!("  [OK] getuid()    [102] -> {}", uid); }
    else { println!("  [FALLO] getuid() [102] -> {}", uid); }
    if euid >= 0 { ok += 1; println!("  [OK] geteuid()   [107] -> {}", euid); }
    else { println!("  [FALLO] geteuid() [107] -> {}", euid); }

    // 4) write (1) con el mensaje real, por la misma puerta
    let w = unsafe { linux_syscall(1, 1, MSG.as_ptr() as u64, MSG.len() as u64) };
    total += 1;
    if w == MSG.len() as i64 {
        ok += 1;
        println!("  [OK] write(1)    [1]   -> {} bytes entregados", w);
    } else {
        println!("  [FALLO] write(1) [1]   -> {}", w);
    }

    // 5) uname (63) con estructura de 390 bytes del ABI Linux
    let mut buf = [0u8; 512];
    let u = unsafe { linux_syscall(63, buf.as_mut_ptr() as u64, 0, 0) };
    total += 1;
    if u == 0 {
        ok += 1;
        let sysname = core::str::from_utf8(&buf[0..6]).unwrap_or("?");
        println!("  [OK] uname()     [63]  -> sysname='{}' (struct con relleno del ABI)", sysname.trim_end_matches('\0'));
    } else {
        println!("  [FALLO] uname()  [63]  -> {}", u);
    }

    // 7) [FRENTE C-5] Numero Linux sin traduccion (999 no existe en ningun
    //    kernel Linux x86_64): el traductor debe devolver -ENOSYS (38) y
    //    contabilizarlo, NUNCA ejecutar un syscall nativo de Portix con ese
    //    numero. El resultado queda medido en /proc/abi.
    let e = unsafe { linux_syscall(999, 0, 0, 0) };
    total += 1;
    if e == -38 {
        ok += 1;
        println!("  [OK] syscall 999 (inexistente) -> ENOSYS(-38): fallback medido, sin ejecutar nada nativo");
    } else {
        println!("  [FALLO] syscall 999 (inexistente) -> {} (se esperaba -38 ENOSYS)", e);
    }

    println!("  Resultado: {}/{} llamadas del ABI Linux atendidas por el kernel", ok, total);
    if ok == total {
        println!("[LINUX-ABI-PASS] Compatibilidad binaria Linux ejercida y verificada desde Ring 3");
        0
    } else {
        println!("[LINUX-ABI-FAIL] El traductor no atendio todas las llamadas");
        1
    }
}
