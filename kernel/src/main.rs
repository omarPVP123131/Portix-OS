// kernel/src/main.rs — PORTIX Kernel v2.2.0-alpha.19
//
// FIXES:
//   - ctrl leído desde kbd.ctrl() en lugar de hardcoded false
//   - ide_handle_click() integrado para clicks en menubar del IDE
//   - explorer: preview se carga tras mover selección
//   - variables ide/explorer: binding único sin doble-shadow
//   - unused_unsafe: init_page_pool ya es safe (el unsafe está dentro)

#![no_std]
#![no_main]
// [T-096] Cero avisos (RFC-0024, regla 8): un aviso nuevo rompe el build. Va antes de los
// `allow`, que siguen mandando sobre lo que nombran.
#![deny(warnings)]
#![allow(dead_code)]
#![allow(static_mut_refs)]
#![allow(unused_features)]
#![feature(alloc_error_handler)]
#![feature(allocator_ext)]

extern crate alloc;

pub mod arch;
pub mod bootinfo;
pub mod console;
pub mod drivers;
pub mod graphics;
pub mod elf;
pub mod ipc;
pub mod mem;
pub mod fs;
pub mod process;
pub mod syscall;
pub mod time;
pub mod ui;
pub mod util;
pub mod net;
pub mod lkm;
pub mod version;
pub mod system;

use console::terminal::LineColor;
use core::arch::global_asm;
use drivers::input::keyboard::Key;
use alloc::boxed::Box;
use crate::drivers::serial;
use drivers::storage::traits::BlockDevice;
use drivers::storage::ata::DriveType;
use drivers::storage::{ata, atapi, fat32, registry};
use graphics::driver::framebuffer::{Color, Console, Layout};
use mem::allocator::BuddyAllocator;

#[no_mangle]
extern "Rust" fn __rust_alloc_error_handler(size: usize, align: usize) -> ! {
    panic!("OOM: size={} align={}", size, align);
}

extern "C" {
    static __bss_start: u8;
    static __bss_end: u8;
    pub static __stack_top: u8;
}

/// [CICLO 49] Tabla de páginas estática, alineada a 4 KiB, para el mapa de la
/// mitad superior que construye `_start` antes de saltar a la dirección alta.
#[repr(C, align(4096))]
pub struct TablaPaginasBoot(pub [u64; 512]);

/// PDPT de PML4[511] (0xFFFFFF8000000000..): su entrada 510 apunta a `HH_PD`.
#[no_mangle]
pub static mut HH_PDPT: TablaPaginasBoot = TablaPaginasBoot([0; 512]);
/// PD que cubre 0xFFFFFFFF80000000..+1 GiB -> físico 0..1 GiB (512 páginas de 2 MiB).
#[no_mangle]
pub static mut HH_PD: TablaPaginasBoot = TablaPaginasBoot([0; 512]);

// ── Punto de entrada en ensamblador ──────────────────────────────────────────
// El cargador (stage2 BIOS o portix-efi-loader) salta a FÍSICO 0x200000 con
// identidad plana activa. Este código está ENLAZADO en 0xFFFFFFFF80200000, pero
// sólo usa direccionamiento relativo a RIP hasta el salto a la mitad superior,
// así que funciona ejecutándose en la dirección física. Secuencia:
//   1. limpiar .bss (relativo a RIP: direcciones físicas, ya mapeadas)
//   2. HH_PD[i] = i*2MiB | PRESENT|WRITABLE|HUGE  (i = 0..512)
//   3. HH_PDPT[510] = phys(HH_PD) | 3 ; PML4[511] = phys(HH_PDPT) | 3
//      (si PML4[511] ya estuviera ocupada se detiene con "HH!" por serie:
//      nunca se pisa una tabla ajena)
//   4. recarga CR3, salta a `4:` + KERNEL_VMA_OFFSET, fija la pila alta y
//      llama a rust_main.  A partir de aquí RIP/RSP/símbolos son altos.
global_asm!(
    ".section .text._start, \"ax\"",
    ".global _start",
    ".code64",
    "_start:",
    "    cli",
    "    cld",
    "    mov r12, rdi",
    "    xor rbp, rbp",
    // 1. .bss a cero (incluye HH_PDPT/HH_PD)
    "    lea rdi, [rip + {BSS_START}]",
    "    lea rcx, [rip + {BSS_END}]",
    "    sub rcx, rdi",
    "    jz 1f",
    "    test rcx, rcx",
    "    js  1f",
    "    xor eax, eax",
    "    rep stosb",
    "1:",
    // 2. PD de la mitad superior: 1 GiB físico en páginas de 2 MiB
    "    lea rdi, [rip + {HH_PD}]",
    "    mov rax, 0x83",
    "    mov ecx, 512",
    "3:  mov [rdi], rax",
    "    add rax, 0x200000",
    "    add rdi, 8",
    "    dec ecx",
    "    jnz 3b",
    // 3. PDPT[510] -> PD ; PML4[511] -> PDPT (sólo si está libre)
    "    lea rdi, [rip + {HH_PDPT}]",
    "    lea rax, [rip + {HH_PD}]",
    "    or  rax, 3",
    "    mov [rdi + 510*8], rax",
    "    mov rax, cr3",
    "    mov rdx, 0xFFFFFFFFFFFFF000",
    "    and rax, rdx",
    "    mov rdx, [rax + 511*8]",
    "    test rdx, 1",
    "    jnz 9f",
    "    lea rdx, [rip + {HH_PDPT}]",
    "    or  rdx, 3",
    "    mov [rax + 511*8], rdx",
    "    mov rax, cr3",
    "    mov cr3, rax",
    // 4. salto a la mitad superior
    "    lea rax, [rip + 4f]",
    "    mov rdx, {VMA_OFFSET}",
    "    add rax, rdx",
    "    jmp rax",
    "4:",
    "    lea rsp, [rip + {STACK_TOP}]",
    "    xor rbp, rbp",
    "    mov rdi, r12",
    "    call {RUST_MAIN}",
    "2:  hlt",
    "    jmp 2b",
    // PML4[511] ocupada: 'HH!' por COM1 y parada. No se continúa a ciegas.
    "9:  mov dx, 0x3F8",
    "    mov al, 'H'",
    "    out dx, al",
    "    out dx, al",
    "    mov al, '!'",
    "    out dx, al",
    "    mov al, 10",
    "    out dx, al",
    "8:  hlt",
    "    jmp 8b",
    STACK_TOP = sym __stack_top,
    BSS_START = sym __bss_start,
    BSS_END   = sym __bss_end,
    RUST_MAIN = sym rust_main,
    HH_PDPT   = sym HH_PDPT,
    HH_PD     = sym HH_PD,
    VMA_OFFSET = const mem::paging::KERNEL_VMA_OFFSET,
);

#[global_allocator]
static ALLOCATOR: BuddyAllocator = BuddyAllocator::new();

// ── Constantes ────────────────────────────────────────────────────────────────

const RENDER_HZ: u64 = 30;
const RENDER_INTERVAL: u64 = 100 / RENDER_HZ;

unsafe fn init_cpu_features() {
    let mut cr0: u64;
    core::arch::asm!("mov {}, cr0", out(reg) cr0, options(nostack, nomem));
    cr0 &= !(1 << 2); // EM=0
    cr0 |= 1 << 1;    // MP=1
    // [2.2.0] Caché activa también en el BSP aunque el firmware la dejara
    // desactivada (CD=bit 30, NW=bit 29), como en los AP.
    cr0 &= !((1 << 30) | (1 << 29));
    // [2.2.0] WP (bit 16): el núcleo respeta las páginas de sólo lectura de
    // usuario. Con WP a 0 (lo que deja la BIOS; OVMF lo deja a 1) una escritura
    // del núcleo en una página COW entraba en el marco compartido con el otro
    // proceso. El fallo resultante lo resuelve el manejador de #PF (COW).
    cr0 |= 1 << 16;
    core::arch::asm!("mov cr0, {}", in(reg) cr0, options(nostack, nomem));
    arch::smp::CORES_CR0[0].store(cr0, core::sync::atomic::Ordering::SeqCst);

    let mut cr4: u64;
    core::arch::asm!("mov {}, cr4", out(reg) cr4, options(nostack, nomem));
    cr4 |= (1 << 9) | (1 << 10); // OSFXSR + OSXMMEXCPT
    core::arch::asm!("mov cr4, {}", in(reg) cr4, options(nostack, nomem));
    // XSAVE + AVX (CR4.OSXSAVE, XCR0): sin esto un binario x86-64-v3 muere por SIGILL.
    arch::fpu::init_cpu();

    // [2.2.0] ERMS (CPUID 7.0:EBX[9]): `rep movsb` rápido para `memcpy` grande.
    let ebx7: u32;
    core::arch::asm!("push rbx; cpuid; mov {b:e}, ebx; pop rbx",
        inout("eax") 7u32 => _, b = out(reg) ebx7, inout("ecx") 0u32 => _, out("edx") _,
        options(nostack));
    arch::isr_handlers::set_erms(ebx7 & (1 << 9) != 0);

    // [CICLO 50 / T1b.2] NX por página: EFER.NXE sólo si CPUID 0x80000001.EDX[20]
    // lo anuncia. Sin NXE el bit 63 de una PTE es reservado y provocaría #PF.
    let (_a, _b, _c, edx): (u32, u32, u32, u32);
    core::arch::asm!("push rbx; cpuid; mov {b:e}, ebx; pop rbx",
        inout("eax") 0x8000_0001u32 => _a, b = out(reg) _b, out("ecx") _c, out("edx") edx,
        options(nostack));
    if edx & (1 << 20) != 0 {
        let (lo, hi): (u32, u32);
        core::arch::asm!("rdmsr", in("ecx") 0xC000_0080u32, out("eax") lo, out("edx") hi, options(nostack, nomem));
        let lo = lo | (1 << 11);
        core::arch::asm!("wrmsr", in("ecx") 0xC000_0080u32, in("eax") lo, in("edx") hi, options(nostack, nomem));
        mem::paging::enable_nx();
    }
}

// ── [CICLO 49] Autocomprobación de la mitad superior ─────────────────────────
/// Comprueba, nada más entrar en Rust, que el núcleo ejecuta de verdad en la
/// mitad superior y que su mapa es coherente con la física. Si algo falla se
/// imprime `[HH-FALLO]` y se detiene la máquina: nunca se sigue arrancando con
/// un mapa de memoria dudoso.
fn verificar_mitad_superior() {
    use mem::paging::{self, KERNEL_PHYS_BASE, KERNEL_VMA_OFFSET};
    let rip: usize;
    unsafe { core::arch::asm!("lea {}, [rip + 0]", out(reg) rip, options(nomem, nostack)); }
    let rsp: usize;
    unsafe { core::arch::asm!("mov {}, rsp", out(reg) rsp, options(nomem, nostack)); }
    let main_va = rust_main as *const () as usize;
    let main_pa = paging::virt_to_phys(main_va);
    let cr3 = paging::read_cr3();
    let traducido = paging::translate(cr3, main_va).map(|(p, _)| p);
    let tabla_va = core::ptr::addr_of!(HH_PD) as usize;
    let tabla_ok = paging::translate(cr3, tabla_va).map(|(p, _)| p) == Some(paging::virt_to_phys(tabla_va));
    let ok = rip >= KERNEL_VMA_OFFSET
        && rsp >= KERNEL_VMA_OFFSET
        && main_pa >= KERNEL_PHYS_BASE && main_pa < KERNEL_PHYS_BASE + 0x40_0000
        && traducido == Some(main_pa)
        && tabla_ok;
    { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
        drivers::serial::write_str(if ok { "[HH] nucleo en mitad superior: rip=" } else { "[HH-FALLO] mapa de la mitad superior incoherente: rip=" });
        drivers::serial::write_hex(rip);
        drivers::serial::write_str(" rsp=");
        drivers::serial::write_hex(rsp);
        drivers::serial::write_str(" rust_main=");
        drivers::serial::write_hex(main_va);
        drivers::serial::write_str(" fisico=");
        drivers::serial::write_hex(main_pa);
        drivers::serial::write_str(" traducido=");
        drivers::serial::write_hex(traducido.unwrap_or(0));
        drivers::serial::write_str(" cr3=");
        drivers::serial::write_hex(cr3 as usize);
        drivers::serial::write_str("\n");
    }
    if !ok {
        loop { unsafe { core::arch::asm!("cli; hlt", options(nomem, nostack)); } }
    }
}

// ── Punto de entrada ──────────────────────────────────────────────────────────

#[no_mangle]
extern "C" fn rust_main(boot_info: *const bootinfo::PortixBootInfo) -> ! {
    drivers::serial::init();
    unsafe { bootinfo::init(boot_info); }
    unsafe { init_cpu_features(); }
    // [Fase B.4] marcos de usuario desde la RAM del firmware, fuera del montículo
    let _ = mem::frame_alloc::init();
    verificar_mitad_superior();

    // Verificar que SSE está habilitado correctamente
unsafe {
    let cr4: u64;
    core::arch::asm!("mov {}, cr4", out(reg) cr4, options(nostack, nomem));
    drivers::serial::write_str("[CPU] CR4=");
    drivers::serial::write_hex(cr4 as usize);
    drivers::serial::write_str("\n");
    // Debe tener bits 9 y 10 (OSFXSR=0x200, OSXMMEXCPT=0x400)
    if cr4 & 0x600 != 0x600 {
        drivers::serial::write_str("[CPU] WARN: SSE no habilitado correctamente\n");
    }
}

    // IDT primero — sin esto cualquier excepción = triple fault opaco
    unsafe { arch::idt::init_idt(); }  // instala GDT+TSS+IDT y hace STI
    // [T-025 E3a] GS por CPU del BSP: lo necesitan syscall_entry y las ISR.
    arch::percpu::install(0, (core::arch::x86_64::__cpuid(1).ebx >> 24) & 0xFF);

    unsafe { ALLOCATOR.init(); }
    mem::paging::init();
    // [2.2.0] vDSO en el espacio maestro, antes del primer proceso.
    time::vdso::install();
    process::init();
    crate::ipc::init();
    crate::lkm::init();
    time::pit::init();
    time::rtc::init();
    drivers::serial::log("PIT", "temporizador 100 Hz");

    // Un único descubridor ATA por arranque. HardwareInfo reutiliza estos
    // resultados y no ejecuta un segundo reset/IDENTIFY de cada dispositivo.
    let ata_bus_boot = ata::AtaBus::scan();
    let hw = arch::hardware::HardwareInfo::detect_all_with_disks(
        arch::hardware::Disks::from_ata_bus(&ata_bus_boot),
    );
    drivers::serial::log("HW", hw.cpu.brand_str());

    let pci = drivers::bus::pci::PciBus::scan();
    {
        let mut t = [0u8; 16];
        let s = util::fmt::fmt_u32(pci.count as u32, &mut t);
        drivers::serial::write_str("PCI: ");
        drivers::serial::write_str(s);
        drivers::serial::write_str(" dispositivos\n");
    }
    // [2.2.0] Consola por virtio-serial si la máquina lo tiene (QEMU/KVM con
    // `-device virtserialport,nr=1`). Antes de los AP: sólo esta CPU escribe durante el cambio.
    drivers::virtio_console::init(&pci);

    crate::drivers::audio::audio_init();
    crate::drivers::storage::ahci::ahci_init();
    crate::drivers::storage::nvme::nvme_init();
    crate::drivers::bus::xhci::xhci_init();
    // ENSAYO DE SILICIO: comprueba sobre el hardware real (identidad leída del
    // controlador, firmas escritas por el anfitrión y ensayos de ida y vuelta)
    // que los cuatro controladores operan de verdad.
    let silicio = crate::drivers::silicon::run_test();
    crate::drivers::silicon::record_result(silicio);
    crate::arch::smp::init();

    let mut kbd = drivers::input::keyboard::KeyboardState::new();
    let mut ms = drivers::input::mouse::MouseState::new();
    let mut c = Console::new();
    let lay = Layout::new(c.width(), c.height());
    // [T-112] La pantalla es la consola de texto desde aquí: el arranque, la consola del núcleo y
    // la salida de los programas se ven en ella (el escritorio es portix-wm, en Ring 3).
    ui::terminal_r3::iniciar_consola(&mut c);
    ms.init(lay.fw.max(1), lay.fh.max(1));
    {
        let mut gm = drivers::input::mouse::GLOBAL_MOUSE.lock();
        gm.max_x = ms.max_x;
        gm.max_y = ms.max_y;
        gm.x = ms.x;
        gm.y = ms.y;
        gm.present = ms.present;
    }

    // ── Drenar FIFO PS/2 ──────────────────────────────────────────────
    // Los bytes basura en el FIFO del 8042 (p.ej. BAT completion del
    // teclado durante el boot) bloquean la generacion de nuevas IRQs: el
    // 8042 solo genera IRQ1/IRQ12 en la transicion vacio→no-vacio.
    // Si el FIFO contiene bytes viejos, las IRQs nunca se disparan.
    unsafe {
        let mut drained = 0u32;
        for _ in 0..256 {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack));
            if st & 0x01 == 0 { break; }
            let _byte: u8;
            core::arch::asm!("in al, dx", out("al") _byte, in("dx") 0x60u16, options(nostack));
            drained += 1;
        }
        if drained > 0 {
            crate::drivers::serial::write_str("[PS2] drained ");
            crate::drivers::serial::write_usize(drained as usize);
            crate::drivers::serial::write_str(" stale bytes\n");
        }

        // Segunda fase: habilitar reloj del teclado (bit4=0) + traduccion (bit6=1)
        // La primera fase en mouse.rs deshabilito el reloj para evitar interferencia.
        loop {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack));
            if st & 0x02 == 0 { break; }
            core::arch::asm!("out 0x80, al", in("al") 0u8, options(nostack, nomem));
        }
        core::arch::asm!("out dx, al", in("dx") 0x64u16, in("al") 0x60u8, options(nostack));
        core::arch::asm!("out 0x80, al", in("al") 0u8, options(nostack, nomem));
        loop {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack));
            if st & 0x02 == 0 { break; }
            core::arch::asm!("out 0x80, al", in("al") 0u8, options(nostack, nomem));
        }
        // 0x43 = IRQ1+IRQ12+translation ON, keyboard+mouse clock enabled
        core::arch::asm!("out dx, al", in("dx") 0x60u16, in("al") 0x43u8, options(nostack));
        crate::drivers::serial::log("PS2", "config 0x43 (kbd clock + translation ON)");

        // Habilitar scanning del teclado (0xF4)
        // El ACK (0xFA) llega via IRQ1 → SCANCODE_BUF (se ignora)
        loop {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack));
            if st & 0x02 == 0 { break; }
            core::arch::asm!("out 0x80, al", in("al") 0u8, options(nostack, nomem));
        }
        core::arch::asm!("out dx, al", in("dx") 0x60u16, in("al") 0xF4u8, options(nostack, nomem));
        crate::drivers::serial::log("KBD", "enable cmd sent (0xF4)");
    }

    let mut term = console::terminal::Terminal::new();
    term.write_line("PORTIX v2.2.0-alpha.19  Kernel Bare-Metal (Experimental)", LineColor::Header);
    term.write_line("Escribe 'ayuda' para comandos.", LineColor::Info);
    term.write_empty();

    // [T-158] /proc y /dev, montajes del núcleo, con id antes que el resto.
    crate::drivers::storage::vfs::register_kernel_mounts();
    crate::drivers::storage::vfs::mount("/tmp", crate::drivers::storage::vfs::FsType::RamFs);
    crate::drivers::storage::vfs::mount("/dev/shm", crate::drivers::storage::vfs::FsType::RamFs);

    let mut mount_ok = false;


    {
        let bus = ata_bus_boot;
        ata::log_drives(&bus);

        // Cachear info del Primary0 para comandos sin re-escanear hardware
        if let Some(info) = bus.info(ata::DriveId::Primary0) {
            ata::store_primary_drive_info(*info);
        }

        // [T-009] Esquema A/B REAL. Va AQUI y no antes: necesita el cache de
        // Primary0 que se acaba de poblar, y debe ocurrir antes de montar la
        // raiz, para contar el intento incluso si el montaje falla.
        crate::drivers::storage::ab_slot::init_boot();

        // Registrar todos los drives en el DeviceRegistry
        for info in bus.iter() {
            let dev: Box<dyn BlockDevice> = if info.kind == DriveType::Atapi {
                Box::new(atapi::AtapiDrive::new(*info))
            } else {
                Box::new(ata::AtaDrive::from_info(*info))
            };
            registry::register_device(dev);
        }
        // Discos SATA (AHCI): VirtualBox y el hardware actual los ponen ahí.
        for disco in crate::drivers::storage::ahci::sata_disks() {
            if let Some(id) = registry::register_device(Box::new(disco)) {
                serial::write_str("[AHCI] disco SATA registrado como device=");
                serial::write_usize(id);
                serial::write_str("\n");
            }
        }
        // [T-209] Cada namespace NVMe es un disco más: /dev/nvme<c>n<n>, la
        // misma E/S que un SATA, y puede llevar la raíz.
        for disco in crate::drivers::storage::nvme::nvme_disks() {
            let (kind, sectores, bloque) = (disco.device_info().kind, disco.total_sectors(), disco.logical_block());
            if let Some(id) = registry::register_device(Box::new(disco)) {
                let _linea = crate::drivers::serial::block();
                serial::write_str("[NVME] namespace registrado como device=");
                serial::write_usize(id);
                if let DriveType::Nvme { controller: controlador, namespace: espacio } = kind {
                    serial::write_str(" nombre=nvme");
                    serial::write_u32(controlador as u32);
                    serial::write_str("n");
                    serial::write_u32(espacio);
                }
                serial::write_str(" sectores_512=");
                serial::write_u64(sectores);
                serial::write_str(" bloque_nativo=");
                serial::write_u32(bloque);
                serial::write_str("\n");
            }
        }

        // Montar FAT32 o formatear si no existe (usa device 0 = Primary0)
        let dev0_kind = registry::with_device(0, |d| d.map(|d| d.device_info().kind));

        // Si device 0 es ATAPI (CD-ROM), mostrar guía en vez de montar/formatear
        if let Some(DriveType::Atapi) = dev0_kind {
            serial::log_level(serial::Level::Info, "BOOT",
                "Boot desde CD-ROM detectado. Ejecuta 'install' para instalar PORTIX en disco duro.");
        }

        serial::write_str("[FS] dev0_kind=");
        serial::write_usize(match dev0_kind { Some(DriveType::Ata) => 1, Some(DriveType::Atapi) => 2, Some(DriveType::RamDisk) => 3, Some(DriveType::Nvme { .. }) => 4, None => 0 });
        serial::write_str("\n");
        // [T-209] También si el disco 0 es un NVMe (arranque sólo desde NVMe).
        if dev0_kind.map_or(false, |k| k.is_disk()) {
            serial::write_str("[FS] Attempting FAT32 mount...\n");
            registry::with_device(0, |d| {
                if let Some(drive) = d {
                    serial::write_str("[FS] Got drive, mounting...\n");
                    let mut mbr = [0u8; 512];
                    if drive.read_sectors(0, 1, &mut mbr).is_ok() {
                        serial::write_str("[FS] MBR read OK, sig=");
                        serial::write_hex(mbr[510] as usize);
                        serial::write_hex(mbr[511] as usize);
                        serial::write_str("\n");
                        let is_gpt = crate::drivers::storage::gpt::is_gpt_disk(&mbr);
                        if is_gpt {
                            serial::write_str("[FS] GPT protective MBR detectado\n");
                        } else {
                            serial::write_str("[FS] P1 type=");
                            serial::write_hex(mbr[0x1BE+4] as usize);
                            serial::write_str(" P2 type=");
                            serial::write_hex(mbr[0x1CE+4] as usize);
                            serial::write_str("\n");
                        }
                    }
                    if let Ok(_) = fat32::Fat32Volume::mount(drive) {
                        mount_ok = true;
                        serial::log("FS", "FAT32 montado correctamente");
                    } else {
                        serial::log("FS", "FAT32 no encontrado en particion");
                    }
                }
            });
            serial::write_str("[FS] mount_ok=");
            serial::write_usize(mount_ok as usize);
            serial::write_str("\n");
        }
        // Buscar ext2 en cualquier disco registrado (IDE, SATA o [T-209] NVMe).
        // En arranque desde CD, device 0 puede ser ATAPI y el disco instalado
        // quedar en Primary1.
        let mut root_ext2_mounted = false;
        // Arranque desde ISO: el cargador dejó la raíz ext2 en RAM (módulo
        // MODULE_ROOTFS). Tiene prioridad sobre cualquier disco: es el sistema
        // con el que se arrancó.
        if let Some(rd) = crate::drivers::storage::ramdisk::register_from_bootinfo() {
            let n = registry::with_device(rd, |d| d.map(|d| d.total_sectors()).unwrap_or(0));
            match crate::fs::ext2::Ext2::mount_on(rd, 0, n) {
                Ok(fs) => {
                    let caja: alloc::boxed::Box<dyn crate::fs::FileSystem> = alloc::boxed::Box::new(fs);
                    if crate::drivers::storage::vfs::mount_generic("/", crate::drivers::storage::vfs::FsType::Ext2, caja) {
                        crate::drivers::storage::vfs::set_source("/", "/dev/ram0");
                        crate::drivers::storage::vfs::set_root_device(rd, 0, n);
                        { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[EXT2] montado en / (raiz): ramdisk de la ISO device=");
                            serial::write_usize(rd);
                            serial::write_str("\n");
                        }
                        root_ext2_mounted = true;
                    }
                }
                Err(m) => {
                    { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                        serial::write_str("[EXT2] ramdisk de la ISO no montado: ");
                        serial::write_str(m);
                        serial::write_str("\n");
                    }
                }
            }
        }
        for ext2_device_id in 0..registry::device_count() {
            if root_ext2_mounted { break; }
            let kind = registry::with_device(ext2_device_id, |d| d.map(|d| d.device_info().kind));
            if !kind.map_or(false, |k| k.is_disk()) { continue; }
            let Some((lba, n)) = crate::fs::ext2::find_partition_on(ext2_device_id) else { continue; };
            match crate::fs::ext2::Ext2::mount_on(ext2_device_id, lba, n) {
                Ok(fs) => {
                    let (bs, bt, bl, it, il) = fs.summary();
                    let caja: alloc::boxed::Box<dyn crate::fs::FileSystem> = alloc::boxed::Box::new(fs);
                    if crate::drivers::storage::vfs::mount_generic("/", crate::drivers::storage::vfs::FsType::Ext2, caja) {
                        let disco = (b'a' + ext2_device_id.min(25) as u8) as char;
                        // [T-090] El nodo de la partición (`/dev/sda3`), el mismo de /dev.
                        let origen = crate::drivers::storage::blocks::name_of(ext2_device_id, lba)
                            .map(|n| alloc::format!("/dev/{}", n))
                            .unwrap_or_else(|| alloc::format!("/dev/sd{}", disco));
                        crate::drivers::storage::vfs::set_source("/", &origen);
                        crate::drivers::storage::vfs::set_root_device(ext2_device_id, lba, n);
                        { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[EXT2] montado en / (raiz): device=");
                            serial::write_usize(ext2_device_id);
                            serial::write_str(" lba=");
                            serial::write_usize(lba as usize);
                            serial::write_str(" bloque=");
                            serial::write_usize(bs as usize);
                            serial::write_str(" bloques=");
                            serial::write_usize(bt as usize);
                            serial::write_str(" libres=");
                            serial::write_usize(bl as usize);
                            serial::write_str(" inodos=");
                            serial::write_usize(it as usize);
                            serial::write_str(" libres=");
                            serial::write_usize(il as usize);
                            serial::write_str(" origen=");
                            serial::write_str(&origen);
                            serial::write_str("\n");
                        }
                        // La FAT de arranque es la del disco de la raíz: el 0 en el
                        // arranque de siempre; [T-209] otro si la raíz va en un NVMe
                        // (el 0 puede ser el lector de CD que QEMU pone por defecto).
                        let fat_ok = if ext2_device_id == 0 { mount_ok } else {
                            registry::with_device(ext2_device_id, |d| d.map_or(false, |d| fat32::Fat32Volume::mount(d).is_ok()))
                        };
                        if fat_ok {
                            let fat = alloc::boxed::Box::new(crate::fs::fat_adapter::FatReadOnly::new(ext2_device_id));
                            if crate::drivers::storage::vfs::mount_generic("/boot", crate::drivers::storage::vfs::FsType::Fat32, fat) {
                                serial::log("FS", "FAT de arranque montada en /boot (solo lectura)");
                            }
                        }
                        root_ext2_mounted = true;
                        break;
                    } else {
                        serial::log("EXT2", "sin hueco en la tabla de montajes");
                    }
                }
                Err(m) => {
                    { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                        serial::write_str("[EXT2] no montado en device=");
                        serial::write_usize(ext2_device_id);
                        serial::write_str(": ");
                        serial::write_str(m);
                        serial::write_str("\n");
                    }
                }
            }
        }
        if !root_ext2_mounted {
            serial::log("EXT2", "sin particion ext2 en los discos (IDE, SATA ni NVMe)");
        } else {
            crate::system::dmesg::aplicar_interruptor();
        }
        serial::write_str("[FS] After mount block, mount_ok=");
        serial::write_usize(mount_ok as usize);
        serial::write_str("\n");

        // [T-001] Antes, si la FAT no montaba, el nucleo FORMATEABA el disco 0
        // (`mkfs::auto_format`) y listaba /bin /home /etc por el serie. Un
        // nucleo no destruye datos para arrancar: eliminado. Sin FAT no hay
        // /boot; sin ext2 no hay raiz (modo degradado explicito mas abajo).
        crate::net::init();
    }

    // [T-112] Sin escritorio en el núcleo: la consola de texto ya está en pantalla.
    let mut last_render_tick = 0u64;
    // El editor del núcleo (`edit`, `hexedit`) tapa la consola mientras está abierto.
    let mut needs_draw = false;
    let mut editor_abierto = false;
    drivers::serial::log("FB", "consola de texto en pantalla");
    // «present done» es la marca de «pantalla lista» que esperan la suite y las sondas (antes, tras
    // el primer pintado del escritorio del núcleo); ahora la consola ya está pintada.
    ui::terminal_r3::pintar_pendiente();
    drivers::serial::log("FB", "present done");
    crate::system::bench::marcar_escritorio_listo(); // [T-011] instante medible de "pantalla lista"

    // ── Ring 3 — PID 1 ───────────────────────────────────────────────────
    // [T-166] `/bin/init` queda `Ready` y corre de verdad: el planificador lo
    // toma en el BSP (sin padre, como los de la consola) la primera vez que el
    // BSP ejecuta un proceso, y desde ahí espera en `rt_sigsuspend` y recoge a
    // los huérfanos que se le reasignan (`process::reap_orphans`). El
    // `/bin/sh` de respaldo como pid 1 sigue bloqueado: correría compitiendo
    // por la consola. El núcleo sigue arrancando directo a su bucle principal.
    let mut r3_loaded = false;
    // [CICLO 51 / L3] PID 1 se carga desde la RAIZ ext2 por el contrato;
    // la FAT queda solo como rescate si la raiz no se monto.
    if crate::drivers::storage::vfs::is_fs_path("/bin/init") {
        for name in ["/bin/init", "/bin/sh"] {
            if let Some(buf) = elf::read_binary_file(name) {
                serial::write_str("[FS] "); serial::write_str(name);
                serial::write_str(" cargado desde la raiz ext2 ("); serial::write_usize(buf.len()); serial::write_str(" bytes)\n");
                if let Some(pid1) = elf::elf_load_and_create_process(&buf, &name[5..]) {
                    if name == "/bin/init" && pid1 == process::INIT_PID {
                        process::mark_init_adopts_orphans();
                    } else if let Some(proc) = process::process_by_pid(pid1) {
                        proc.state = process::ProcessState::Blocked;
                    }
                    let stack_top = core::ptr::addr_of!(__stack_top) as u64;
                    process::set_tss_rsp0(stack_top);
                    // [2.2.0] Una sola línea: linea_base.py y el runner esperan este texto
                    // entero, y una traza de otra CPU colada en medio podía partirlo.
                    { let _linea = serial::block();
                      serial::write_str("[R3] "); serial::write_str(&name[5..]); serial::write_str(" process PID=1 registered\n"); }
                    r3_loaded = true;
                    break;
                }
            }
        }
    }
    if !r3_loaded {
        // [T-001] MODO DEGRADADO explicito: no hay raiz ext2 (o no contiene
        // /bin/init ni /bin/sh). Antes se intentaba la FAT y, si no, un
        // `hello.elf` embebido que fingia un PID 1. Ahora: sin PID 1, consola
        // del nucleo solamente, y un mensaje inequivoco por el serie y la
        // pantalla. La suite comprueba este camino arrancando sin P3.
        crate::drivers::storage::vfs::mark_degraded_mode();
        serial::write_str("[MODO DEGRADADO] raiz ext2 no montada o sin /bin/init: sin PID 1; consola del nucleo solamente\n");
        term.write_line("MODO DEGRADADO: raiz ext2 no montada o sin /bin/init.", console::terminal::LineColor::Error);
        term.write_line("No hay PID 1 ni programas de usuario; solo la consola del nucleo.", console::terminal::LineColor::Error);
    }
    // Registro del arranque en /var/log/dmesg (visible desde bash sin puerto serie).
    if r3_loaded { crate::system::dmesg::guardar_arranque(); }
    term.mostrar_prompt();

    // [2.1.1] Último tick con actividad (entrada, ratón, red o repintado): tras
    // 2 ticks sin nada, la consola duerme en `hlt` hasta la siguiente IRQ.
    let mut ultima_actividad: u64 = 0;
    loop {
        // [T-026, defecto 23] La consola vuelve aquí tras cada proceso por la
        // continuación `ring3_ret_addr`, que llega desde el camino de salida de
        // una syscall (IF=0 por FMASK): el bucle quedaba sordo al PIT y a la red
        // hasta el siguiente `run` (hueco medido de ~900 ms entre dos `run`).
        // La consola ociosa siempre debe tener las interrupciones abiertas.
        unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
        let now = time::pit::ticks();

        // [2.2.0] Volcado diferido de ext2: con la consola ociosa, lo pendiente
        // de un proceso que sigue en un AP (o en segundo plano) vence aquí.
        if crate::drivers::storage::vfs::flush_pending() {
            let _cgn = crate::arch::bkl::Guard::acquire();
            crate::drivers::storage::vfs::flush_if_due();
        }

        // ── Poll Network (e1000 / ARP / ICMP / IPv4) ─────────────────────
        let tramas = crate::net::poll();
        crate::net::dhcp::write_pending_resolv();

        // [T-112 L2] Ctrl+Alt+F2: en cuanto el escritorio está parado, la consola se repinta.
        ui::escritorio::vigilar();

        // ── Drenado IRQ1 teclado ─────────────────────────────────────────
        // IRQ1 handler buffers scancodes into SCANCODE_BUF.
        // IRQ12 (mouse) buffers mouse bytes into MOUSE_BUF.
        // Un programa en primer plano terminó desde la vuelta anterior: su vaciado ya se hizo y
        // aquí solo se reinicia el estado (antes se miraba al llegar la siguiente tecla y se
        // perdía la tanda entera: Ctrl+Alt+F1 después de cualquier `run` no hacía nada).
        if crate::arch::isr_handlers::claim_drain() {
            kbd = drivers::input::keyboard::KeyboardState::new();
        }
        let mut kbd_buf = [0u8; 32];
        let mut kbd_n = 0usize;
        let mut ms_buf = [0u8; 32];
        let mut ms_n = 0usize;
        // Drain IRQ1 scancode buffer
        while kbd_n < 32 {
            match crate::arch::isr_handlers::pop_scancode() {
                Some(sc) => { kbd_buf[kbd_n] = sc; kbd_n += 1; }
                None => break,
            }
        }
        // Drain IRQ12 mouse buffer
        while ms_n < 32 {
            match crate::arch::isr_handlers::pop_mouse_byte() {
                Some(byte) => { ms_buf[ms_n] = byte; ms_n += 1; }
                None => break,
            }
        }

        // ── Poll mouse directly (fallback if IRQ12 doesn't fire) ──────────
        // [2.2.0] Como mucho una vez por tick (`aux_poll_due`).
        let aux_due = drivers::input::mouse::aux_poll_due();
        while aux_due && ms_n < 32 {
            match unsafe { drivers::input::mouse::poll_aux() } {
                Some(byte) => {
                    ms_buf[ms_n] = byte; ms_n += 1;
                }
                None => break,
            }
        }

        // ── Drenado de entrada serie COM1 (Terminal interactiva / Headless) ──
        let mut bytes_serie = 0usize;
        while let Some(b) = process::tty_read_byte() {
            bytes_serie += 1;
            if term.editor.is_some() { needs_draw = true; }
            match b {
                b'\r' | b'\n' => {
                    drivers::serial::write_str("\r\n");
                    term.enter(&hw, &pci);
                }
                0x08 | 0x7F => {
                    term.backspace();
                    drivers::serial::write_str("\x08 \x08");
                }
                32..=126 => {
                    // [2.2.0] Con turno: un write_byte suelto se colaba en mitad
                    // de la línea que otra CPU estuviera escribiendo.
                    drivers::serial::write_bytes_user(&[b]);
                    term.type_char(b);
                }
                _ => {}
            }
        }

        // ── Cola de teclado ───────────────────────────────────────────────
        // [T-112] El teclado escribe en la consola, como la serie.
        for i in 0..kbd_n {
            // Un programa en primer plano terminó (lo lanzó una tecla de esta tanda o la serie):
            // lo que queda en la tanda se tecleó para él, y Mayúsculas/Ctrl pueden haber quedado
            // a medias.
            if crate::arch::isr_handlers::claim_drain() {
                kbd = drivers::input::keyboard::KeyboardState::new();
                break;
            }
            if let Some(key) = kbd.feed_byte(kbd_buf[i]) {
                // [T-112 L2] Ctrl+Alt+F1 escritorio, Ctrl+Alt+F2 consola, con cualquiera delante.
                if kbd.ctrl() && kbd.alt() && matches!(key, Key::F1 | Key::F2) {
                    if key == Key::F2 {
                        ui::escritorio::a_la_consola();
                    } else {
                        match ui::escritorio::al_escritorio() {
                            Ok(()) => {}
                            Err(ui::escritorio::NoHay::Sesion) => term.write_line(
                                "  No hay escritorio abierto. Escribe 'escritorio' para abrirlo.", LineColor::Warning),
                            Err(ui::escritorio::NoHay::Pantalla) => term.write_line(
                                "  Otro programa tiene la pantalla.", LineColor::Warning),
                        }
                    }
                    kbd = drivers::input::keyboard::KeyboardState::new();
                    break;
                }
                // Con el escritorio (u otro programa) en la pantalla, las teclas son suyas: le
                // llegan por su propio anillo (`sys_poll_key`) y aquí se descartan.
                if ui::terminal_r3::en_modo_grafico() { continue; }
                // Editor de texto del terminal (modo especial)
                if let Some(ed) = term.editor.as_mut() {
                    let ctrl = kbd.ctrl();
                    ed.handle_key(key, ctrl); if let Some(p) = kbd.take_pending() { ed.handle_key(p, ctrl); }
                    needs_draw = true;
                    if ed.exit {
                        term.editor = None;
                        term.write_line("  Editor cerrado.", LineColor::Info);
                    }
                    continue;
                }

                match key {
                    // [TERM-R3] Ctrl+Alt+T: GNU bash en primer plano sobre la consola.
                    Key::Char(ch) if kbd.ctrl() && kbd.alt() && (ch == 0x14 || ch == b't' || ch == b'T') => {
                        let cwd = alloc::string::String::from(term.cwd_str());
                        if !ui::terminal_r3::sesion("bash", &cwd) {
                            term.write_line("  bash: no esta en /bin, /usr/bin ni /usr/local/bin", LineColor::Error);
                        }
                        kbd = drivers::input::keyboard::KeyboardState::new();
                        unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
                        term.mostrar_prompt();
                    }
                    Key::Char(ch) => { term.type_char(ch); if let Some(Key::Char(p)) = kbd.take_pending() { term.type_char(p); } }
                    Key::Backspace => term.backspace(),
                    Key::Enter => term.enter(&hw, &pci),
                    _ => {}
                }
            }
        }

        // ── Cola de ratón ─────────────────────────────────────────────────
        let mouse_changed = if ms.present && ms_n > 0 {
            ms.begin_frame();
            let mut changed = false;
            for i in 0..ms_n {
                if ms.feed(ms_buf[i]) {
                    changed = true;
                }
            }
            if ms.error_count >= 25 {
                ms.intelligent_reset();
            }
            {
                let mut gm = drivers::input::mouse::GLOBAL_MOUSE.lock();
                gm.x = ms.x;
                gm.y = ms.y;
                gm.buttons = ms.buttons;
                gm.prev_buttons = ms.prev_buttons;
                gm.scroll_delta = ms.scroll_delta;
                gm.present = ms.present;
            }
            changed
        } else {
            false
        };

        let _ = mouse_changed; // [T-112] el ratón es de portix-wm (sys_get_mouse); la consola no lo usa

        // Sólo la entrada y la red mantienen la consola despierta.
        if kbd_n > 0 || ms_n > 0 || bytes_serie > 0 || tramas > 0 {
            ultima_actividad = now;
        }

        // ── Editor del núcleo a pantalla completa, o la consola ───────────
        if term.editor.is_some() != editor_abierto {
            editor_abierto = term.editor.is_some();
            needs_draw = editor_abierto;
            if !editor_abierto { ui::terminal_r3::invalidar(); }
        }
        if needs_draw && now.wrapping_sub(last_render_tick) >= RENDER_INTERVAL {
            if let Some(ed) = term.editor.as_ref() {
                c.clear(Color::PORTIX_BG);
                console::terminal::editor::draw_editor_tab(&mut c, &lay, ed);
                c.present();
            }
            needs_draw = false;
            last_render_tick = now;
        } else if !editor_abierto && now.wrapping_sub(last_render_tick) >= RENDER_INTERVAL {
            ui::terminal_r3::pintar_pendiente();
            last_render_tick = now;
        }

        // [2.1.1] Sin actividad desde hace 2 ticks: dormir hasta la siguiente
        // interrupción (el PIT a 100 Hz vacía la UART en el anillo, IRQ1/IRQ12
        // traen teclado y ratón). Antes la consola ociosa giraba con `pause`
        // leyendo la UART (0x3FD) y el PS/2 (0x64) ~300 000 veces por segundo:
        // con KVM o VirtualBox cada lectura es una salida de la máquina virtual
        // y el sistema iba más lento que emulado. `sti; hlt` es atómico (la
        // sombra de `sti` cubre `hlt`): una IRQ no se pierde entre ambos.
        if !needs_draw && now.wrapping_sub(ultima_actividad) >= 2 {
            unsafe { core::arch::asm!("sti; hlt", options(nomem, nostack)); }
        } else {
            unsafe { core::arch::asm!("pause", options(nostack, nomem)); }
        }
    }
}
