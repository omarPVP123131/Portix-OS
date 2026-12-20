//! Hardware desde Ring 3: IRQ, puertos de E/S, `mmap` de dispositivos y lectura de dispositivos.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_REG_IRQ ────────────────────────────────────────────────────────────

// [T-057, RFC-0004] Las llamadas nativas que tocan el hardware (REG_IRQ, IOPORT, IOREAD,
// IOWRITE y MMAP_DEVICE) son solo para root: antes no miraban quién llamaba y, como la ABI
// se elige por instrucción, cualquier binario de Linux podía usarlas por `int 0x80` (leer
// el disco en crudo, reprogramar el PCI, desviar el teclado con REG_IRQ). Es la opción (a)
// de RFC-0004, transitoria: el diseño final (T-139) es una concesión explícita por proceso
// y dispositivo que ni root tiene sin ella. Falla cerrado: sin proceso actual, no.
// Cada llamada lo comprueba (no solo IOPORT): un proceso que registró un puerto como root
// y luego bajó con setuid no puede seguir usándolo.
pub(in crate::syscall) fn can_touch_hardware() -> bool {
    process::current_process().map(|p| p.euid == 0).unwrap_or(false)
}

pub(in crate::syscall) fn sys_reg_irq(irq: u64, pid: u64) -> i64 {
    if !can_touch_hardware() { return -1; } // -EPERM
    crate::ipc::register_irq(irq as usize, pid)
}

// ── SYS_IOPORT ───────────────────────────────────────────────────────────

/// Ports that DRIVERS are allowed to register (whitelist).
/// Sensitive kernel ports (PIC 0x20/0xA0, PIT 0x40, CMOS 0x70) are DENIED.
const DENY_PORTS: &[u16] = &[0x20, 0x21, 0xA0, 0xA1, 0x40, 0x43, 0x70, 0x71];

pub(in crate::syscall) fn sys_ioport(port: u16, enable: u8) -> i64 {
    if !can_touch_hardware() { return -1; } // -EPERM (T-057)
    if DENY_PORTS.contains(&port) {
        serial::write_str("[IOPORT] DENIED port ");
        serial::write_hex(port as usize);
        serial::write_str("\n");
        return -1; // -EPERM
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    if enable != 0 {
        if proc.registered_port_count >= 16 {
            return -12;
        }
        for i in 0..proc.registered_port_count {
            if proc.registered_ports[i] == port {
                return 0; // already registered
            }
        }
        proc.registered_ports[proc.registered_port_count] = port;
        proc.registered_port_count += 1;
    } else {
        for i in 0..proc.registered_port_count {
            if proc.registered_ports[i] == port {
                proc.registered_ports[i] = proc.registered_ports[proc.registered_port_count - 1];
                proc.registered_port_count -= 1;
                break;
            }
        }
    }
    serial::write_str("[IOPORT] PID ");
    serial::write_usize(proc.pid as usize);
    serial::write_str(" port ");
    serial::write_hex(port as usize);
    serial::write_str(" enable=");
    serial::write_usize(enable as usize);
    serial::write_str("\n");
    0
}

fn port_is_registered(port: u16) -> bool {
    match process::current_process() {
        Some(proc) => {
            for i in 0..proc.registered_port_count {
                if proc.registered_ports[i] == port {
                    return true;
                }
            }
            false
        }
        None => false,
    }
}

// ── SYS_IOREAD ───────────────────────────────────────────────────────────

pub(in crate::syscall) fn sys_ioread(port: u16) -> i64 {
    if !can_touch_hardware() || !port_is_registered(port) {
        serial::write_str("[IOREAD] DENIED port ");
        serial::write_hex(port as usize);
        serial::write_str("\n");
        return -1; // -EPERM
    }
    let val: u8;
    // SAFETY: `in` de un puerto que el proceso tiene registrado y con permiso de hardware
    // (comprobado arriba); no toca memoria de Rust.
    unsafe {
        core::arch::asm!("in al, dx", out("al") val, in("dx") port, options(nostack, nomem));
    }
    serial::write_str("[IOREAD] port ");
    serial::write_hex(port as usize);
    serial::write_str(" -> ");
    serial::write_hex(val as usize);
    serial::write_str("\n");
    val as i64
}

// ── SYS_IOWRITE ──────────────────────────────────────────────────────────

pub(in crate::syscall) fn sys_iowrite(port: u16, value: u8) -> i64 {
    if !can_touch_hardware() || !port_is_registered(port) {
        serial::write_str("[IOWRITE] DENIED port ");
        serial::write_hex(port as usize);
        serial::write_str("\n");
        return -1; // -EPERM
    }
    // SAFETY: `out` a un puerto que el proceso tiene registrado y con permiso de hardware
    // (comprobado arriba); no toca memoria de Rust.
    unsafe {
        core::arch::asm!("out dx, al", in("dx") port, in("al") value, options(nostack, nomem));
    }
    serial::write_str("[IOWRITE] port ");
    serial::write_hex(port as usize);
    serial::write_str(" <- ");
    serial::write_hex(value as usize);
    serial::write_str("\n");
    0
}

// ── SYS_MMAP_DEVICE ─────────────────────────────────────────────────────

/// [T-278] El framebuffer que publica el núcleo (FB_MODE) siempre es memoria de dispositivo,
/// esté donde esté: con GOP bajo OVMF la BAR de la VGA queda en 0x8000_0000, fuera de las
/// ventanas fijas de abajo.
fn is_linear_framebuffer(phys: usize, size: usize) -> bool {
    let m = *crate::graphics::driver::framebuffer::FB_MODE.lock();
    let fb = m.phys as usize;
    let fb_len = (m.pitch * m.height + paging::PAGE_SIZE - 1) & !(paging::PAGE_SIZE - 1);
    m.width != 0 && fb != 0 && phys >= fb && phys + size <= fb + fb_len.max(0x40_0000)
}

pub(in crate::syscall) fn sys_mmap_device(phys: usize, size: usize) -> i64 {
    if !can_touch_hardware() { return -1; } // -EPERM (T-057)
    if phys == 0 || size == 0 || size > 0x100_0000 {
        serial::write_str("[MMAP_DEV] invalid params\n");
        return -22;
    }
    // Only allow device memory regions:
    //   - VGA: 0xA0000-0xBFFFF
    //   - Framebuffer/PCI MMIO: >= 0xE000_0000
    //   - Also allow framebuffer at 0xFD00_0000 (QEMU stdvga)
    let allow = (phys >= 0xA0000 && phys < 0xC0000)
             || (phys >= 0xE000_0000)
             || (phys >= 0xFC00_0000 && phys < 0xFE00_0000)
             || is_linear_framebuffer(phys, size);
    if !allow {
        serial::write_str("[MMAP_DEV] DENIED phys ");
        serial::write_hex(phys);
        serial::write_str(" (not device region)\n");
        return -22;
    }

    let cr3 = match process::current_process() {
        Some(p) => p.cr3,
        None => return -3,
    };

    let pages = (size + paging::PAGE_SIZE - 1) / paging::PAGE_SIZE;
    let vaddr = 0x4000_0000_0000usize; // fixed device mapping region

    for i in 0..pages {
        let vaddr_i = vaddr + i * paging::PAGE_SIZE;
        let paddr_i = (phys + i * paging::PAGE_SIZE) as u64;
        if paging::map_page(cr3, vaddr_i, paddr_i as usize,
            paging::PRESENT | paging::WRITABLE | paging::USER | paging::ACCESSED).is_err() {
            serial::write_str("[MMAP_DEV] map failed\n");
            return -12;
        }
    }

    // [T-112] Quien mapea el framebuffer lineal se queda con la pantalla: la consola de texto
    // deja de pintar hasta que ese proceso sale (`process_exit` -> `soltar_pantalla`).
    {
        let m = *crate::graphics::driver::framebuffer::FB_MODE.lock();
        let fb = m.phys as usize;
        if m.width != 0 && fb != 0 && phys <= fb && fb < phys + pages * paging::PAGE_SIZE {
            crate::ui::terminal_r3::ceder_pantalla(process::current_pid());
            // [T-112 L2] La sesión de escritorio de init, o un programa que se la quita.
            crate::ui::escritorio::al_mapear_pantalla(process::current_pid());
        }
    }

    serial::write_str("[MMAP_DEV] phys ");
    serial::write_hex(phys);
    serial::write_str(" -> vaddr ");
    serial::write_hex(vaddr);
    serial::write_str(" pages=");
    serial::write_usize(pages);
    serial::write_str("\n");

    vaddr as i64
}

// ── Device file read (for /dev/kbd, /dev/sda) ─────────────────────────

pub(in crate::syscall) fn sys_read_device(fd: i32, buf: usize, count: usize, info: &process::DeviceInfo) -> (i64, u64) {
    match info.dev_type {
        process::DeviceType::Null => (0, 0),
        process::DeviceType::Tty => sys_read_stdin(buf, count, 0, false),
        process::DeviceType::Recovery => {
            // [T-111 L3] Nunca bloquea: lo pendiente de la última orden, o 0. Sólo root, como la
            // escritura (un descriptor heredado tras bajar de privilegios no lee la salida).
            if !crate::system::recuperacion::es_root() { return (-1, 0); } // EPERM
            // Por trozos de 256 B: un búfer de 4 KiB en la pila pasaba del presupuesto de la ruta
            // de `read` (scripts/stack_frames.py).
            let mut tmp = [0u8; 256];
            let mut total = 0usize;
            while total < count {
                let n = crate::system::recuperacion::leer(&mut tmp[..(count - total).min(256)]);
                if n == 0 { break; }
                if paging::copy_to_user(buf + total, &tmp[..n]).is_err() {
                    return (if total > 0 { total as i64 } else { -14 }, 0);
                }
                total += n;
            }
            (total as i64, 0)
        }
        process::DeviceType::Zero => {
            // [2.2.0] Lo normal: el destino entero es válido y se pone a cero
            // validándolo una vez. Antes eran 32 validaciones (CR3 y recorrido
            // de la tabla) por cada 4 KiB: `read` de /dev/zero a ×3,5 de Linux.
            if paging::zero_user(buf, count).is_ok() {
                return (count as i64, 0);
            }
            // Destino parcialmente inválido: por trozos, devuelve lo copiado.
            let chunk = [0u8; 128];
            let mut total = 0;
            while total < count {
                let to_copy = (count - total).min(128);
                if paging::copy_to_user(buf + total, &chunk[..to_copy]).is_err() {
                    break;
                }
                total += to_copy;
            }
            (total as i64, 0)
        }
        process::DeviceType::Urandom => {
            let res = sys_getrandom(buf, count, 0);
            (res, 0)
        }
        process::DeviceType::Kbd => {
            // Read scancodes from the /dev/kbd ring buffer
            let mut copied = 0usize;
            let mut temp = [0u8; 64];
            while copied < count.min(64) {
                match kbd_buf_read() {
                    Some(b) => {
                        temp[copied] = b;
                        copied += 1;
                    }
                    None => break,
                }
            }
            if copied > 0 {
                if paging::copy_to_user(buf, &temp[..copied]).is_err() {
                    return (-14, 0);
                }
            }
            serial::write_str("[DEV] /dev/kbd read ");
            serial::write_usize(copied);
            serial::write_str(" scancodes\n");
            (copied as i64, 0)
        }
        process::DeviceType::Block(code) => {
            // [T-090] Lectura del nodo: sus sectores, desde su LBA, sin pasar
            // del final (EOF). Antes siempre el disco 0 desde el sector 0.
            let Some(node) = crate::drivers::storage::blocks::by_code(code) else { return (-6, 0) }; // -ENXIO
            crate::drivers::storage::vfs::flush_pending_now(); // [2.2.0] leer lo ya escrito por ext2
            let pos = info.pos as u64;
            if pos >= node.bytes() || count == 0 { return (0, 0); }
            let count = (count as u64).min(node.bytes() - pos).min(64 * 1024) as usize;
            let offset = (pos % 512) as usize;
            let count_sectors = (offset + count + 511) / 512;
            let mut kbuf = alloc::vec![0u8; count_sectors * 512];
            let lba = node.lba + pos / 512;
            let ok = crate::drivers::storage::registry::with_device(node.device, |d| {
                d.map_or(false, |d| d.read_sectors(lba, count_sectors, &mut kbuf).is_ok())
            });
            if !ok { return (-5, 0); }
            let to_copy = count;
            if paging::copy_to_user(buf, &kbuf[offset..offset + to_copy]).is_err() {
                return (-14, 0);
            }
            if let Some(proc) = process::current_process() {
                if let Some(fde) = process::fd_get_mut(proc, fd as usize) {
                    if let process::FdType::Device(ref mut di) = fde.fd_type {
                        di.pos = di.pos.wrapping_add(to_copy as u32);
                    }
                }
            }
            if serial::trace_enabled() {
                serial::write_str("[DEV] /dev/");
                serial::write_str(&node.name);
                serial::write_str(" read LBA=");
                serial::write_usize(lba as usize);
                serial::write_str(" bytes=");
                serial::write_usize(to_copy);
                serial::write_str("\n");
            }
            (to_copy as i64, 0)
        }
        process::DeviceType::Dsp => {
            (0, 0)
        }
        process::DeviceType::Drm => (-22, 0),
    }
}
