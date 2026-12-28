//! Hardware desde Ring 3: IRQ, puertos de E/S, `mmap` de dispositivos y lectura de dispositivos.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_REG_IRQ ────────────────────────────────────────────────────────────

// [T-139, RFC-0004] Opción (c): concesión explícita por proceso y dispositivo.
// Las llamadas nativas de hardware (REG_IRQ, IOPORT, IOREAD, IOWRITE y
// MMAP_DEVICE) exigen el recurso concedido a ESTE proceso — puertos, MMIO, la
// IRQ concreta o el dispositivo de entrada —; ni root sin concesión. La opción
// (a) de T-057 («solo euid 0») era transitoria. Root administra: concede y
// revoca con GRANT_DEVICE/REVOKE_DEVICE (nunca a sí mismo). Falla cerrado: sin
// proceso actual, no. Cada llamada lo comprueba (no solo IOPORT): un proceso
// que registró un puerto y luego bajó con setuid conserva la concesión del
// dispositivo, no del euid.
pub(in crate::syscall) fn has_device_grant(kind: u8, base: u64, len: u64) -> bool {
    match process::current_process() {
        Some(p) => grant_covers(&p, kind, base, len),
        None => false,
    }
}

/// ¿Cubre una concesión de `kind` el recurso `[base, base+len)`? Para una IRQ
/// o la entrada (`len == 0`) basta con que `base` caiga dentro. Con aritmética
/// sin desbordar: un `phys` enorme no inventa cobertura.
pub(crate) fn grant_covers(p: &process::Process, kind: u8, base: u64, len: u64) -> bool {
    for i in 0..p.dev_grant_n {
        let g = &p.dev_grants[i];
        if g.kind == kind && g.base <= base
            && base.checked_sub(g.base).map(|d| d + len <= g.len).unwrap_or(false) {
            return true;
        }
    }
    false
}

pub(in crate::syscall) fn sys_reg_irq(irq: u64, pid: u64) -> i64 {
    // [T-139] Sólo el proceso con la concesión de ESA IRQ, y la ruta es a sí
    // mismo (o la quita con pid 0, T-175): antes root podía desviar el teclado
    // y el ratón, IRQ 1/12, a un proceso cualquiera.
    if !has_device_grant(process::types::DEV_KIND_IRQ, irq, 0) { return -1; } // -EPERM
    if pid != process::current_pid() && pid != 0 { return -1; } // -EPERM: la concesión enruta a quien la tiene
    crate::ipc::register_irq(irq as usize, pid)
}

// ── SYS_NET_DRIVER_UP ────────────────────────────────────────────────────

/// [T-008 cierre, RFC-0021] El driver de red en Ring 3 avisa que ya mapeó el
/// MMIO concedido y puede atender los doorbells (TDT/RDT) del e1000. Solo se
/// acepta si llama el proceso que el supervisor registró como driver
/// (`proxy::driver_up` lo comprueba) **y** ese proceso tiene la concesión
/// MMIO del NIC: un proceso cualquiera no puede hacerse pasar por el driver
/// ni activar la delegación. `#[inline(never)]` como el resto del proxy
/// (vg T-244/T-251, presupuesto de pila de las rutas de syscall).
#[inline(never)]
pub(in crate::syscall) fn sys_net_driver_up() -> i64 {
    let pid = process::current_pid();
    if pid == 0 { return -1; } // -EPERM: sin proceso actual no hay driver
    let hw = crate::drivers::net::e1000::hardware_info();
    if hw.mmio_phys == 0
        || !has_device_grant(process::types::DEV_KIND_MMIO, hw.mmio_phys as u64, 1)
    {
        return -1; // -EPERM: sin la concesión del NIC no hay acuse que valga
    }
    if crate::drivers::net::proxy::driver_up(pid) { 0 } else { -1 }
}

// ── SYS_NET_DRIVER_REPLACE ───────────────────────────────────────────────

/// [T-145, RFC-0023 nivel 1] Sustitución en caliente del driver de red en
/// Ring 3 por el binario de `path`: el proxy lo prepara en sombra con el
/// estado versionado y releva al vivo solo cuando el candidato avisa; si el
/// candidato falla, el viejo nunca se paró. Solo root (o la consola, sin
/// proceso): cambiar al que atiende el hardware no es para cualquiera.
/// `#[inline(never)]` como el resto del proxy (vg T-244/T-251).
#[inline(never)]
pub(in crate::syscall) fn sys_net_driver_replace(path_ptr: usize) -> i64 {
    let privileged = process::current_pid() == 0
        || process::current_process().map(|p| p.euid == 0).unwrap_or(false);
    if !privileged { return -1; } // -EPERM
    let mut buf = [0u8; 256];
    let Some(path) = crate::syscall::path::read_user_path(path_ptr, &mut buf) else {
        return -22; // -EINVAL
    };
    let path = alloc::string::String::from(path);
    crate::drivers::net::proxy::replace_driver(&path) as i64
}

// ── SYS_IOPORT ───────────────────────────────────────────────────────────

/// Ports that DRIVERS are allowed to register (whitelist).
/// Sensitive kernel ports (PIC 0x20/0xA0, PIT 0x40, CMOS 0x70) are DENIED.
const DENY_PORTS: &[u16] = &[0x20, 0x21, 0xA0, 0xA1, 0x40, 0x43, 0x70, 0x71];

pub(in crate::syscall) fn sys_ioport(port: u16, enable: u8) -> i64 {
    if !has_device_grant(process::types::DEV_KIND_PORTS, port as u64, 1) { return -1; } // -EPERM (T-139)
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
    if !has_device_grant(process::types::DEV_KIND_PORTS, port as u64, 1) || !port_is_registered(port) {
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
    if !has_device_grant(process::types::DEV_KIND_PORTS, port as u64, 1) || !port_is_registered(port) {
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

pub(in crate::syscall) fn sys_mmap_device(phys: usize, size: usize) -> i64 {
    // [T-008] La concesión DEV_KIND_MMIO que cubre [phys, phys+size) ES la
    // autorización: el kernel sólo concede ese rango a procesos que merecen
    // mapear el dispositivo (el supervisor lanza netdrv y le concede el MMIO
    // del e1000). Confiamos en ella para CUALQUIER dirección de BAR, porque
    // el e1000 de QEMU puede asignar su BAR por debajo de 0xE000_0000 (ej.
    // ~0x80000000), y el check de dirección fija lo negaba → netdrv no
    // podía arrancar (mmap -22), el supervisor relanzaba en cada tick y el
    // kernel se quedaba en un hot loop. Sin concesión, se rechaza (-EPERM).
    let granted = has_device_grant(process::types::DEV_KIND_MMIO, phys as u64, size as u64);
    if !granted { return -1; } // -EPERM
    if phys == 0 || size == 0 || size > 0x100_0000 {
        serial::write_str("[MMAP_DEV] invalid params\n");
        return -22;
    }
    // [T-008 cierre] Sin rama de direcciones fijas: el chequeo de arriba ya
    // exige la concesión cubriendo [phys, phys+size), y la lista blanca de
    // ventanas (VGA / >=0xE0000000 / framebuffer) quedó inalcanzable tras
    // aquel cambio — `allow` era siempre cierto o ya se había retornado.
    // La concesión ES la autorización, para cualquier BAR (ver arriba).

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
            crate::ui::terminal_r3::hand_over_screen(process::current_pid());
            // [T-112 L2] La sesión de escritorio de init, o un programa que se la quita.
            crate::ui::desktop::on_screen_mapped(process::current_pid());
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
            if !crate::system::recovery::es_root() { return (-1, 0); } // EPERM
            // Por trozos de 256 B: un búfer de 4 KiB en la pila pasaba del presupuesto de la ruta
            // de `read` (scripts/stack_frames.py).
            let mut tmp = [0u8; 256];
            let mut total = 0usize;
            while total < count {
                let n = crate::system::recovery::read(&mut tmp[..(count - total).min(256)]);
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

// ── SYS_GRANT_DEVICE / SYS_REVOKE_DEVICE ─────────────────────────────────

/// Rótulo del tipo de recurso para la serie.
fn dev_kind_name(kind: u8) -> &'static str {
    match kind {
        process::types::DEV_KIND_PORTS => "ports",
        process::types::DEV_KIND_MMIO => "mmio",
        process::types::DEV_KIND_IRQ => "irq",
        _ => "input",
    }
}

/// Comprobaciones comunes de las dos llamadas: el que concede es root
/// (administrador), no se concede a sí mismo, el pid existe y el recurso es
/// válido. Devuelve Err con el errno.
fn grant_check(pid: u64, kind: u8, base: u64, len: u64) -> Result<(), i64> {
    if process::current_process().map(|p| p.euid != 0).unwrap_or(true) { return Err(-1); } // -EPERM
    if pid == 0 { return Err(-22); } // -EINVAL: no hay proceso 0 que conceder
    if kind > process::types::DEV_KIND_INPUT { return Err(-22); } // -EINVAL
    match kind {
        process::types::DEV_KIND_PORTS if len == 0 || len > 0x1_0000 => return Err(-22),
        process::types::DEV_KIND_MMIO if len == 0 || len > 0x100_0000 => return Err(-22),
        process::types::DEV_KIND_IRQ if base >= crate::ipc::MAX_IRQ as u64 => return Err(-22),
        _ => {}
    }
    Ok(())
}

/// [T-139, RFC-0004] `GRANT_DEVICE(pid, kind, base, len)`: concede a UN proceso
/// concreto el recurso `kind` en `[base, base+len)` (una IRQ es `base = irq`,
/// `len = 0|1`; la entrada es `base = len = 0`). Sólo root —que administra el
/// hardware—; la autoconcesión también es un acto explícito y auditado (el hijo
/// de init se concede la pantalla antes del execve: sin carrera). Máximo 8
/// concesiones por proceso.
pub(in crate::syscall) fn sys_grant_device(pid: u64, kind: u8, base: u64, len: u64) -> i64 {
    if let Err(e) = grant_check(pid, kind, base, len) { return e; }
    let r = process::with_process_mut(pid, |p| {
        for i in 0..p.dev_grant_n {
            let g = &p.dev_grants[i];
            if g.kind == kind && g.base == base && g.len == len { return 0i64; } // ya concedido
        }
        if p.dev_grant_n >= process::types::DEV_GRANT_MAX { return -28i64; } // -ENOSPC
        p.dev_grants[p.dev_grant_n] = process::types::DevGrant { kind, base, len };
        p.dev_grant_n += 1;
        0
    });
    match r {
        Some(0) => {
            serial::write_str("[GRANT] pid ");
            serial::write_usize(pid as usize);
            serial::write_str(" ");
            serial::write_str(dev_kind_name(kind));
            serial::write_str(" 0x");
            serial::write_hex(base as usize);
            serial::write_str("+0x");
            serial::write_hex(len as usize);
            serial::write_str("\n");
            0
        }
        Some(e) => e,
        None => -3, // -ESRCH: el pid no existe
    }
}

/// [T-139, RFC-0004] `REVOKE_DEVICE(pid, kind, base, len)`: quita TODAS las
/// concesiones exactas que coincidan. Devuelve cuántas quitó (idempotente).
/// Sólo root y nunca sobre sí mismo, como conceder.
pub(in crate::syscall) fn sys_revoke_device(pid: u64, kind: u8, base: u64, len: u64) -> i64 {
    if let Err(e) = grant_check(pid, kind, base, len) { return e; }
    let r = process::with_process_mut(pid, |p| {
        let mut removed = 0u64;
        let mut i = 0usize;
        while i < p.dev_grant_n {
            let g = p.dev_grants[i];
            if g.kind == kind && g.base == base && g.len == len {
                let last = p.dev_grant_n as usize - 1;
                p.dev_grants[i] = p.dev_grants[last];
                p.dev_grant_n -= 1;
                removed += 1;
            } else {
                i += 1;
            }
        }
        removed as i64
    });
    match r {
        Some(n) => {
            if n > 0 {
                serial::write_str("[REVOKE] pid ");
                serial::write_usize(pid as usize);
                serial::write_str(" ");
                serial::write_str(dev_kind_name(kind));
                serial::write_str(" x");
                serial::write_usize(n as usize);
                serial::write_str("\n");
            }
            n
        }
        None => -3, // -ESRCH
    }
}

