//! Estado de la FPU por proceso: x87, MXCSR, XMM y las mitades altas de YMM (AVX).
//!
//! Antes sólo se guardaban XMM0-15 en el marco de cada interrupción (`isr.asm`):
//! el x87, el MXCSR y las mitades altas de YMM de un proceso pasaban al
//! siguiente, y AVX ni siquiera estaba habilitado (CR4.OSXSAVE=0, XCR0 sin
//! programar). Con KVM (`-cpu host`) los binarios glibc estáticos compilados
//! para x86-64-v3 morían por SIGILL en su primer `vmovd`.
//!
//! Esquema (sin pereza ni CR0.TS: el propio núcleo usa SSE):
//! * `iniciar_cpu` en cada CPU: CR4.OSXSAVE y XCR0 = x87|SSE|AVX (lo que haya).
//! * `guardar` cuando un proceso abandona la CPU (`diferir_liberacion`, el
//!   punto por el que pasan todas las salidas) y `cargar` cuando entra (junto a
//!   los registros de depuración). XMM bajos siguen viniendo del marco de la
//!   interrupción, que el epílogo restaura después; el núcleo sólo usa SSE
//!   heredado, que no toca las mitades altas ni el x87 ni el MXCSR.
//! * fork/clone heredan el estado vivo del padre; spawn y exec parten del
//!   estado inicial (FCW 0x037F, MXCSR 0x1F80), como Linux.
//!
//! Pendiente: el contexto de señal sólo lleva el formato FXSAVE (sin YMM).

use core::sync::atomic::{AtomicU64, AtomicU8, Ordering};

pub const TAM_AREA: usize = 1024;

/// Área XSAVE en formato estándar (o FXSAVE si la CPU no tiene XSAVE).
#[repr(C, align(64))]
#[derive(Copy, Clone)]
pub struct AreaFpu {
    pub bytes: [u8; TAM_AREA],
}

const XCR0_X87: u64 = 1 << 0;
const XCR0_SSE: u64 = 1 << 1;
const XCR0_AVX: u64 = 1 << 2;

/// 0 = FXSAVE/FXRSTOR, 1 = XSAVE/XRSTOR.
static MODO: AtomicU8 = AtomicU8::new(0);
static MASCARA: AtomicU64 = AtomicU64::new(0);

/// Estado inicial: FCW 0x037F, MXCSR 0x1F80, cabecera XSAVE a cero (XRSTOR
/// inicializa x87/SSE/AVX; el MXCSR siempre se lee de la memoria).
static INICIAL: AreaFpu = {
    let mut b = [0u8; TAM_AREA];
    b[0] = 0x7F;
    b[1] = 0x03;
    b[24] = 0x80;
    b[25] = 0x1F;
    AreaFpu { bytes: b }
};

pub const fn area_inicial() -> AreaFpu { INICIAL }

fn cpuid(hoja: u32, sub: u32) -> (u32, u32, u32, u32) {
    let r = unsafe { core::arch::x86_64::__cpuid_count(hoja, sub) };
    (r.eax, r.ebx, r.ecx, r.edx)
}

unsafe fn xsetbv(mascara: u64) {
    core::arch::asm!("xsetbv", in("ecx") 0u32, in("eax") mascara as u32,
        in("edx") (mascara >> 32) as u32, options(nomem, nostack));
}

/// Habilita XSAVE y AVX en la CPU actual (BSP y cada AP). Requiere OSFXSR.
pub fn iniciar_cpu() {
    let (_, _, ecx1, _) = cpuid(1, 0);
    if ecx1 & (1 << 26) == 0 {
        MODO.store(0, Ordering::SeqCst);
        crate::drivers::serial::write_str("[FPU] sin XSAVE: FXSAVE (x87/SSE)\n");
        return;
    }
    unsafe {
        let mut cr4: u64;
        core::arch::asm!("mov {}, cr4", out(reg) cr4, options(nomem, nostack));
        cr4 |= 1 << 18; // OSXSAVE
        core::arch::asm!("mov cr4, {}", in(reg) cr4, options(nomem, nostack));
    }
    let (soportado, _, _, _) = cpuid(0xD, 0);
    let mut mascara = XCR0_X87 | XCR0_SSE;
    if ecx1 & (1 << 28) != 0 && soportado as u64 & XCR0_AVX != 0 {
        mascara |= XCR0_AVX;
    }
    unsafe { xsetbv(mascara); }
    // EBX = tamaño del área para el XCR0 actual.
    let (_, tam, _, _) = cpuid(0xD, 0);
    if tam as usize > TAM_AREA {
        mascara = XCR0_X87 | XCR0_SSE;
        unsafe { xsetbv(mascara); }
    }
    MASCARA.store(mascara, Ordering::SeqCst);
    MODO.store(1, Ordering::SeqCst);
    let s = crate::drivers::serial::write_str;
    s("[FPU] XSAVE xcr0=");
    crate::drivers::serial::write_hex(mascara as usize);
    s(if mascara & XCR0_AVX != 0 { " AVX activo\n" } else { " sin AVX\n" });
}

/// `true` si AVX está habilitado (para `/proc/cpuinfo` y el diagnóstico).
pub fn avx_activo() -> bool { MASCARA.load(Ordering::Relaxed) & XCR0_AVX != 0 }

/// Vuelca el estado vivo de la CPU en `area`.
#[inline]
pub unsafe fn guardar(area: *mut AreaFpu) {
    if MODO.load(Ordering::Relaxed) == 1 {
        let m = MASCARA.load(Ordering::Relaxed);
        core::arch::asm!("xsave64 [{}]", in(reg) area, in("eax") m as u32,
            in("edx") (m >> 32) as u32, options(nostack, preserves_flags));
    } else {
        core::arch::asm!("fxsave64 [{}]", in(reg) area, options(nostack, preserves_flags));
    }
}

/// Carga `area` en la CPU.
#[inline]
pub unsafe fn restaurar(area: *const AreaFpu) {
    if MODO.load(Ordering::Relaxed) == 1 {
        let m = MASCARA.load(Ordering::Relaxed);
        core::arch::asm!("xrstor64 [{}]", in(reg) area, in("eax") m as u32,
            in("edx") (m >> 32) as u32, options(nostack, preserves_flags));
    } else {
        core::arch::asm!("fxrstor64 [{}]", in(reg) area, options(nostack, preserves_flags));
    }
}

/// El proceso `p` abandona esta CPU: guarda su estado. Sólo si el registro de
/// pid de la CPU sigue nombrándolo (identidad estricta: `current_raw` puede
/// devolver otro proceso y se le pisaría el área).
pub unsafe fn salir(p: *mut crate::process::Process) {
    if p.is_null() || (*p).pid == 0 || crate::arch::percpu::pid_actual() != (*p).pid {
        return;
    }
    guardar(&mut (*p).fpu);
    (*p).fpu_lista = true;
}

/// El proceso `p` entra en esta CPU: carga su estado (o el inicial).
pub unsafe fn entrar(p: *const crate::process::Process) {
    if p.is_null() { return; }
    if (*p).fpu_lista { restaurar(&(*p).fpu); } else { restaurar(&INICIAL); }
}

/// fork/clone: el hijo hereda el estado vivo (esta CPU ejecuta al padre).
pub unsafe fn heredar(hijo: *mut crate::process::Process) {
    guardar(&mut (*hijo).fpu);
    (*hijo).fpu_lista = true;
}

/// exec: el proceso actual (en esta CPU) vuelve al estado inicial.
pub unsafe fn reiniciar_actual(p: *mut crate::process::Process) {
    (*p).fpu_lista = false;
    restaurar(&INICIAL);
}
