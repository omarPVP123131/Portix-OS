//! Búsqueda de RSDP y MADT en ACPI.
//!
//! Separado de `arch/smp.rs` sin cambios en el código (T-262).

use super::*;

// ── ACPI: RSDP → XSDT/RSDT → MADT ───────────────────────────────────────────
// El firmware deja las tablas ACPI al final de la RAM baja: con SeaBIOS y 4 GiB
// la RSDT cae en 0xBFFE0000 y en VirtualBox en 0xDFFF0000. El mapa físico
// directo del núcleo sólo cubre el primer GiB y la identidad del stage2 BIOS
// sólo 96 MiB + LFB, así que leerlas sin mapear daba #PF al arrancar en BIOS
// con más de 1 GiB de RAM (en UEFI el cargador mapea toda la memoria). Las
// páginas que hagan falta se mapean en identidad, de sólo lectura y NX, en el
// PML4 maestro, y `liberar_mapeos_acpi` las quita al terminar la fase ACPI
// para no dejar mapeos del núcleo en la mitad baja que comparten los procesos.
const MAX_PAGINAS_ACPI: usize = 64;
static PAGINAS_ACPI: Spinlock<([usize; MAX_PAGINAS_ACPI], usize)> = Spinlock::new(([0; MAX_PAGINAS_ACPI], 0));

/// `true` si `[p, p+len)` es legible por `phys_to_virt` (mapeándolo si hace falta).
fn asegurar_fisico(p: usize, len: usize) -> bool {
    if len == 0 { return true; }
    let fin = match p.checked_add(len) { Some(f) => f, None => return false };
    if fin <= paging::MAPA_FISICO_DIRECTO_LEN { return true; }
    if fin > 0x1_0000_0000 { return false; }
    let cr3 = paging::read_cr3();
    let mut pag = p & !(paging::PAGE_SIZE - 1);
    while pag < fin {
        if pag >= paging::MAPA_FISICO_DIRECTO_LEN && paging::translate(cr3, pag).is_none() {
            let mut reg = PAGINAS_ACPI.lock();
            if reg.1 >= MAX_PAGINAS_ACPI { return false; }
            if paging::map_page(cr3, pag, pag, paging::PRESENT | paging::nx_bit()).is_err() {
                return false;
            }
            paging::flush_tlb_page(pag);
            let n = reg.1;
            reg.0[n] = pag;
            reg.1 = n + 1;
        }
        pag += paging::PAGE_SIZE;
    }
    true
}

/// Quita los mapeos temporales que `asegurar_fisico` creó para leer ACPI.
pub(super) fn liberar_mapeos_acpi() {
    let cr3 = paging::read_cr3();
    let mut reg = PAGINAS_ACPI.lock();
    let n = reg.1;
    for i in 0..n {
        let _ = paging::unmap_page(cr3, reg.0[i]);
    }
    reg.1 = 0;
    if n != 0 {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SMP] tablas ACPI leidas fuera del mapa directo: ");
            serial::write_usize(n);
            serial::write_str(" paginas mapeadas y liberadas\n");
        }
    }
}

#[inline]
fn legible(p: usize, n: usize) -> bool { asegurar_fisico(p, n) }
#[inline]
fn leer_u8(p: usize) -> u8 {
    if !legible(p, 1) { return 0; }
    unsafe { core::ptr::read_volatile(paging::phys_to_virt(p) as *const u8) }
}
#[inline]
fn leer_u16(p: usize) -> u16 {
    if !legible(p, 2) { return 0; }
    unsafe { core::ptr::read_unaligned(paging::phys_to_virt(p) as *const u16) }
}
#[inline]
fn leer_u32(p: usize) -> u32 {
    if !legible(p, 4) { return 0; }
    unsafe { core::ptr::read_unaligned(paging::phys_to_virt(p) as *const u32) }
}
#[inline]
fn leer_u64(p: usize) -> u64 {
    if !legible(p, 8) { return 0; }
    unsafe { core::ptr::read_unaligned(paging::phys_to_virt(p) as *const u64) }
}

fn suma_cero(p: usize, len: usize) -> bool {
    if len == 0 || len > 1 << 20 { return false; }
    if !asegurar_fisico(p, len) { return false; }
    let mut s: u8 = 0;
    for i in 0..len { s = s.wrapping_add(leer_u8(p + i)); }
    s == 0
}

fn rsdp_valida(p: usize) -> bool {
    if p == 0 || p > 0xFFFF_F000 { return false; }
    for (i, b) in b"RSD PTR ".iter().enumerate() {
        if leer_u8(p + i) != *b { return false; }
    }
    if !suma_cero(p, 20) { return false; }
    let rev = leer_u8(p + 15);
    if rev >= 2 {
        let len = leer_u32(p + 20) as usize;
        if len < 36 || len > 4096 || !suma_cero(p, len) { return false; }
    }
    true
}

/// Devuelve (dirección física de la RSDP, origen).
pub(super) fn buscar_rsdp() -> Option<(usize, &'static str)> {
    // 1. Tabla entregada por el cargador (UEFI: ConfigurationTable).
    if let Some(info) = crate::bootinfo::get() {
        let tablas = crate::bootinfo::firmware_tables(info);
        let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
        serial::write_str("[SMP] tablas de firmware del cargador: ");
        serial::write_usize(tablas.len());
        for e in tablas {
            serial::write_str(" (tipo ");
            serial::write_usize(e.kind as usize);
            serial::write_str(" en ");
            serial::write_hex(e.address as usize);
            serial::write_str(")");
        }
        serial::write_str("\n");
        drop(_linea);
        for e in tablas {
            if e.kind == crate::bootinfo::FW_TABLE_ACPI_RSDP && rsdp_valida(e.address as usize) {
                return Some((e.address as usize, "cargador"));
            }
        }
    } else {
        serial::write_str("[SMP] sin bootinfo valido del cargador\n");
    }
    // 2. BIOS: EBDA (primer KiB) y 0xE0000-0xFFFFF, en límites de 16 bytes.
    let ebda = (leer_u16(0x40E) as usize) << 4;
    if ebda >= 0x8_0000 && ebda < 0xA_0000 {
        let mut p = ebda;
        while p < ebda + 1024 { if rsdp_valida(p) { return Some((p, "EBDA")); } p += 16; }
    }
    let mut p = 0xE_0000usize;
    while p < 0x10_0000 { if rsdp_valida(p) { return Some((p, "BIOS")); } p += 16; }
    None
}

fn firma_en(p: usize, firma: &[u8; 4]) -> bool {
    firma.iter().enumerate().all(|(i, b)| leer_u8(p + i) == *b)
}

/// Busca la MADT a partir de la RSDP. Devuelve su dirección física.
pub(super) fn buscar_madt(rsdp: usize) -> Option<usize> {
    let rev = leer_u8(rsdp + 15);
    let xsdt = if rev >= 2 { leer_u64(rsdp + 24) as usize } else { 0 };
    let rsdt = leer_u32(rsdp + 16) as usize;
    let (tabla, ancho, firma): (usize, usize, &[u8; 4]) =
        if xsdt != 0 && xsdt < 0x1_0000_0000 && firma_en(xsdt, b"XSDT") { (xsdt, 8, b"XSDT") }
        else if rsdt != 0 && firma_en(rsdt, b"RSDT") { (rsdt, 4, b"RSDT") }
        else { return None; };
    let len = leer_u32(tabla + 4) as usize;
    if len < 36 || len > 64 * 1024 || !suma_cero(tabla, len) { return None; }
    let _ = firma;
    let n = (len - 36) / ancho;
    for i in 0..n {
        let e = tabla + 36 + i * ancho;
        let dir = if ancho == 8 { leer_u64(e) as usize } else { leer_u32(e) as usize };
        if dir == 0 || dir >= 0x1_0000_0000 { continue; }
        if firma_en(dir, b"APIC") {
            let l = leer_u32(dir + 4) as usize;
            if l >= 44 && l <= 64 * 1024 && suma_cero(dir, l) { return Some(dir); }
        }
    }
    None
}

/// Recorre los registros de la MADT: rellena `NUCLEOS` y la base LAPIC.
/// Devuelve el número de procesadores habilitados u online-capable.
pub(super) fn parsear_madt(madt: usize) -> usize {
    let len = leer_u32(madt + 4) as usize;
    let mut lapic = leer_u32(madt + 36) as u64;
    let mut n = 0usize;
    let mut p = madt + 44;
    let fin = madt + len;
    while p + 2 <= fin {
        let tipo = leer_u8(p);
        let l = leer_u8(p + 1) as usize;
        if l < 2 || p + l > fin { break; }
        match tipo {
            0 if l >= 8 => {
                let apic = leer_u8(p + 3) as u32;
                let flags = leer_u32(p + 4);
                if flags & 0x3 != 0 && n < MAX_CORES {
                    NUCLEOS[n].apic_id.store(apic, Ordering::SeqCst);
                    NUCLEOS[n].presente_madt.store(true, Ordering::SeqCst);
                    n += 1;
                }
            }
            5 if l >= 12 => { lapic = leer_u64(p + 4); }
            9 if l >= 16 => {
                let apic = leer_u32(p + 4);
                let flags = leer_u32(p + 8);
                // x2APIC: sólo se acepta si cabe en 8 bits (modo xAPIC del ICR).
                if flags & 0x3 != 0 && apic < 255 && n < MAX_CORES
                    && !(0..n).any(|i| NUCLEOS[i].apic_id.load(Ordering::SeqCst) == apic) {
                    NUCLEOS[n].apic_id.store(apic, Ordering::SeqCst);
                    NUCLEOS[n].presente_madt.store(true, Ordering::SeqCst);
                    n += 1;
                }
            }
            _ => {}
        }
        p += l;
    }
    LAPIC_BASE.store(lapic & !0xFFF, Ordering::SeqCst);
    n
}
