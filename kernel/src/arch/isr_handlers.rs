// arch/isr_handlers.rs — PORTIX OS v3.2
//
// [FIX-REG-EXHAUSTION]  inline_capture_frame() ya no usa outputs separados por
//                       registro. En su lugar escribe directamente a crash_frame
//                       usando un único puntero de entrada (in(reg) ptr).
//                       Esto evita "inline assembly requires more registers than
//                       available" — el compilador solo necesita asignar 1 reg.
//
// [FIX-RBP-OFFSET]      CrashFrame: rbp en +144, valid en +152.
//                       IMPORTANTE: actualizar isr.asm línea:
//                         mov byte [crash_frame + 144], 1
//                       a:
//                         mov byte [crash_frame + 152], 1
//
// [FIX-GP-DF] v3.2      CAUSA RAÍZ del #DF en BIOS/raw:
//                       isr_gp_handler e isr_page_fault llamaban Console::new()
//                       incondicionalmente. Console::new() resuelve el framebuffer
//                       desde la info de la BIOS → dirección 0x01000000 (16 MB)
//                       que NO está en el mapa de páginas de QEMU sin VBE/VESA.
//                       Ese acceso dispara otro #GP/#PF. Un #GP dentro de #GP
//                       = #DF (Double Fault).
//
//                       Solución: TODOS los ISR comprueban crash_frame.valid
//                       ANTES de llamar Console::new(). Si valid == 0 el frame
//                       no fue capturado (stack potencialmente corrupto o
//                       framebuffer inaccesible) → caemos al fallback de texto
//                       VGA en 0xB8000, igual que isr_double_fault. Esto rompe
//                       la cadena #GP → #GP → #DF.
//
//                       Adicionalmente, inline_capture_frame ya NO usa pushfq/
//                       pop rax para capturar RFLAGS (push/pop adicional en un
//                       stack que podría estar a punto de agotarse). En su lugar
//                       usa lahf + seto para reconstruir los bits relevantes de
//                       RFLAGS sin tocar el stack.
//
// Mejoras visuales vs v2:
//   • Grid GPR 3 columnas — usa toda la pantalla
//   • Mensaje del panic en write_at_tall (grande, legible)
//   • Hints dinámicos según mensaje de panic
//   • RIP real en esquina superior derecha

#![allow(dead_code)]

use core::panic::PanicInfo;
use crate::graphics::driver::framebuffer::{Color, Console};
use crate::arch::halt::halt_loop;
use crate::util::fmt::{fmt_u32, fmt_hex};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

// Submódulos separados de este fichero (T-262); se reexportan enteros.
mod panic_screen;
mod exceptions;
mod page_fault;
mod faults;
mod mem_intrinsics;
mod input;
use panic_screen::*;
use exceptions::*;
pub use mem_intrinsics::*;
pub use input::*;

// Saved CS from the most recent exception. Updated by ISR macros in isr.asm.
// [E3b] `exception_cs` vive en `PerCpu` (+48); lo escriben las macros ISR_* por `gs:`.

// ═══════════════════════════════════════════════════════════════════════════════
//  CRASH FRAME
// ═══════════════════════════════════════════════════════════════════════════════

#[repr(C)]
pub struct CrashFrame {
    pub rip:    u64,  // +0
    pub rsp:    u64,  // +8
    pub rflags: u64,  // +16
    pub cr3:    u64,  // +24
    pub rax:    u64,  // +32
    pub rbx:    u64,  // +40
    pub rcx:    u64,  // +48
    pub rdx:    u64,  // +56
    pub rsi:    u64,  // +64
    pub rdi:    u64,  // +72
    pub r8:     u64,  // +80
    pub r9:     u64,  // +88
    pub r10:    u64,  // +96
    pub r11:    u64,  // +104
    pub r12:    u64,  // +112
    pub r13:    u64,  // +120
    pub r14:    u64,  // +128
    pub r15:    u64,  // +136
    pub rbp:    u64,  // +144
    pub valid:  u8,   // +152
}

#[no_mangle]
pub static mut crash_frame: CrashFrame = CrashFrame {
    rip: 0, rsp: 0, rflags: 0, cr3: 0,
    rax: 0, rbx: 0, rcx: 0, rdx: 0,
    rsi: 0, rdi: 0,
    r8: 0, r9: 0, r10: 0, r11: 0,
    r12: 0, r13: 0, r14: 0, r15: 0,
    rbp: 0, valid: 0,
};

/// [E3d] Frame de la excepción de ESTA CPU (por `gs:`; ver `percpu::OFF_CRASH_FRAME`).
fn frame() -> &'static CrashFrame {
    unsafe { &*(crate::arch::percpu::actual().crash_frame.as_ptr() as *const CrashFrame) }
}
fn frame_mut_ptr() -> *mut CrashFrame {
    crate::arch::percpu::actual().crash_frame.as_ptr() as *mut CrashFrame
}

/// Diagnóstico acotado para distinguir una instrucción no soportada de un
/// salto a una dirección corrupta. Sólo se emite en un #GP real de Ring 3.
fn dump_ring3_gp(f: &CrashFrame) {
    use crate::drivers::serial::{write_hex, write_str};
    write_str("[R3-GP-REG] RAX="); write_hex(f.rax as usize);
    write_str(" RBX="); write_hex(f.rbx as usize);
    write_str(" RCX="); write_hex(f.rcx as usize);
    write_str(" RDX="); write_hex(f.rdx as usize);
    write_str(" RSI="); write_hex(f.rsi as usize);
    write_str(" RDI="); write_hex(f.rdi as usize);
    write_str(" RBP="); write_hex(f.rbp as usize);
    write_str(" R12="); write_hex(f.r12 as usize);
    write_str(" R13="); write_hex(f.r13 as usize);
    write_str(" R14="); write_hex(f.r14 as usize);
    write_str(" R15="); write_hex(f.r15 as usize);
    write_str("\n[R3-GP-CODE]");
    let mut code = [0u8; 16];
    if crate::mem::paging::copy_from_user(&mut code, f.rip as usize, 16).is_ok() {
        for b in code { write_str(" "); write_hex(b as usize); }
    } else { write_str(" no-legible"); }
    write_str("\n[R3-GP-STACK]");
    let mut stack = [0u8; 32];
    if crate::mem::paging::copy_from_user(&mut stack, f.rsp as usize, 32).is_ok() {
        for chunk in stack.chunks_exact(8) {
            write_str(" ");
            write_hex(u64::from_ne_bytes(chunk.try_into().unwrap_or_default()) as usize);
        }
    } else { write_str(" no-legible"); }
    write_str("\n");
}

/// [FIX-REG-EXHAUSTION] Captura registros usando un único puntero de entrada.
/// Todo el trabajo se hace dentro del asm con MOVs directos a memoria.
/// El compilador solo necesita asignar UN registro para `ptr`.
///
/// [FIX-GP-DF] RFLAGS se captura con lahf+seto en lugar de pushfq/pop para
/// no añadir presión adicional al stack en el momento del crash. Los bits
/// reconstruidos cubren SF/ZF/AF/PF/CF (lahf) y OF (seto al).
#[inline(never)]
unsafe fn inline_capture_frame() {
    let ptr = frame_mut_ptr() as u64;
    core::arch::asm!(
        // GPRs (excepto rax que usamos de scratch)
        "mov [{p} + 40],  rbx",
        "mov [{p} + 48],  rcx",
        "mov [{p} + 56],  rdx",
        "mov [{p} + 64],  rsi",
        "mov [{p} + 72],  rdi",
        "mov [{p} + 80],  r8",
        "mov [{p} + 88],  r9",
        "mov [{p} + 96],  r10",
        "mov [{p} + 104], r11",
        "mov [{p} + 112], r12",
        "mov [{p} + 120], r13",
        "mov [{p} + 128], r14",
        "mov [{p} + 136], r15",
        "mov [{p} + 144], rbp",
        // RAX (se guarda al final para no pisarlo mientras se usa como scratch)
        "mov [{p} + 32],  rax",
        // RSP actual
        "mov rax, rsp",
        "mov [{p} + 8], rax",
        // [FIX-GP-DF] RFLAGS sin pushfq/pop: reconstruir desde lahf + seto
        // lahf copia SF/ZF/0/AF/0/PF/1/CF a AH
        // seto AL pone 1 si OF estaba activo
        "lahf",
        "seto al",
        // Construir RFLAGS parcial: AH contiene bits 15:8, AL contiene OF (bit 11 del EFLAGS)
        // Shifteamos AH a la posición alta y metemos OF en bit 11
        "movzx rax, ax",          // cero-extend AX -> RAX
        "mov [{p} + 16], rax",    // guardar RFLAGS reconstruido (aproximado, sin IF/TF/DF)
        // CR3
        "mov rax, cr3",
        "mov [{p} + 24], rax",
        // RIP via LEA relativa
        "lea rax, [rip]",
        "mov [{p} + 0], rax",
        // valid = 1
        "mov byte ptr [{p} + 152], 1",
        p = in(reg) ptr,
        out("rax") _,
        options(nostack),
    );
}

// ═══════════════════════════════════════════════════════════════════════════════
//  FALLBACK VGA TEXT MODE  [FIX-GP-DF]
// ═══════════════════════════════════════════════════════════════════════════════

/// Escribe un mensaje de error directamente en VGA text buffer 0xB8000.
/// Se usa cuando crash_frame.valid == 0 (framebuffer no disponible / stack
/// potencialmente corrupto). No depende del heap ni del framebuffer gráfico.
/// Atributo: fondo rojo (0x4F = blanco sobre rojo para línea de título,
///           0x4E = amarillo sobre rojo para detalles).
unsafe fn vga_error(title: &[u8], detail: &[u8]) {
    let vga = 0xB8000usize as *mut u16;
    // Limpiar las primeras 4 líneas (80 cols × 4 filas = 320 words)
    for i in 0..320usize {
        core::ptr::write_volatile(vga.add(i), 0x4F20);
    }
    // Línea 0: título (blanco sobre rojo)
    for (i, &b) in title.iter().enumerate().take(80) {
        core::ptr::write_volatile(vga.add(i), 0x4F00 | b as u16);
    }
    // Línea 1: detalle (amarillo sobre rojo)
    for (i, &b) in detail.iter().enumerate().take(80) {
        core::ptr::write_volatile(vga.add(80 + i), 0x4E00 | b as u16);
    }
    // Línea 3: instrucción fija
    let hint = b"  Reinicia el sistema. crash_frame.valid = 0 (framebuffer no disponible).";
    for (i, &b) in hint.iter().enumerate().take(80) {
        core::ptr::write_volatile(vga.add(240 + i), 0x4E00 | b as u16);
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
//  PALETAS
// ═══════════════════════════════════════════════════════════════════════════════

