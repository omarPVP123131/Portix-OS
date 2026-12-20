//! Trampolín y arranque de las CPU secundarias.
//!
//! Separado de `arch/smp.rs` sin cambios en el código (T-262).

use super::*;

// ── Arranque de los AP ──────────────────────────────────────────────────────
fn write_tramp(off: usize, v: u64) {
    unsafe { core::ptr::write_volatile(paging::phys_to_virt(TRAMPOLINE_BASE + off) as *mut u64, v); }
}
pub(super) fn read_tramp(off: usize) -> u64 {
    unsafe { core::ptr::read_volatile(paging::phys_to_virt(TRAMPOLINE_BASE + off) as *const u64) }
}

fn prepare_trampoline() -> bool {
    if TRAMPOLINE_BIN.len() != 4096 { return false; }
    let cr3 = paging::KERNEL_CR3.load(Ordering::SeqCst);
    if cr3 == 0 || cr3 >= 0x1_0000_0000 { return false; }
    // La página debe estar mapeada y ser ejecutable para el AP (tras activar
    // paginación sigue ejecutando en 0x8000 unas instrucciones).
    match paging::translate(cr3, TRAMPOLINE_BASE) {
        Some((_, flags)) if flags & paging::PRESENT != 0 && flags & paging::NO_EXECUTE == 0 => {}
        _ => return false,
    }
    let dst = paging::phys_to_virt(TRAMPOLINE_BASE) as *mut u8;
    unsafe { core::ptr::copy_nonoverlapping(TRAMPOLINE_BIN.as_ptr(), dst, 4096); }
    let cr4: u64; let efer_lo: u32; let efer_hi: u32;
    unsafe {
        core::arch::asm!("mov {}, cr4", out(reg) cr4, options(nomem, nostack));
        core::arch::asm!("rdmsr", in("ecx") 0xC000_0080u32, out("eax") efer_lo, out("edx") efer_hi, options(nomem, nostack));
    }
    write_tramp(D_CR3, cr3);
    write_tramp(D_CR4, cr4 & !(1u64 << 17));          // sin PCIDE en el AP
    write_tramp(D_EFER, ((efer_hi as u64) << 32 | efer_lo as u64) & 0x0000_0D01); // SCE|LME|NXE
    write_tramp(D_ENTRY, ap_entry_rust as *const () as usize as u64);
    true
}

fn stack_for_ap() -> Option<u64> {
    let layout = match core::alloc::Layout::from_size_align(AP_STACK_BYTES, 4096) {
        Ok(l) => l, Err(_) => return None,
    };
    let p = unsafe { alloc::alloc::alloc_zeroed(layout) };
    if p.is_null() { return None; }
    Some(p as u64 + AP_STACK_BYTES as u64)
}

/// INIT-SIPI-SIPI al AP `idx`. Devuelve `true` si entró en Rust y se declaró en línea.
fn boot_ap(idx: usize) -> bool {
    let apic = CORES[idx].apic_id.load(Ordering::SeqCst);
    let stack = match stack_for_ap() { Some(p) => p, None => return false };
    let _g = ICR_LOCK.lock();
    write_tramp(D_STACK, stack);
    write_tramp(D_INDEX, idx as u64);
    write_tramp(D_STAMP, 0);
    lapic_write(LAPIC_ESR, 0);
    // INIT (nivel, afirmado) → 10 ms → INIT de-assert.
    if !icr_send(apic, ICR_INIT | ICR_LEVEL_ASSERT | ICR_TRIGGER_LEVEL) { return false; }
    wait_us(10_000);
    let _ = icr_send(apic, ICR_INIT | ICR_TRIGGER_LEVEL);
    wait_us(200);
    // Dos SIPI con el vector de la página del trampolín (0x8000 >> 12 = 0x08).
    for _ in 0..2 {
        if !icr_send(apic, ICR_STARTUP | (TRAMPOLINE_BASE as u32 >> 12)) { return false; }
        wait_us(200);
        for _ in 0..1000 {       // hasta 100 ms por SIPI
            if CORES[idx].online.load(Ordering::SeqCst) { return true; }
            wait_us(100);
        }
    }
    CORES[idx].online.load(Ordering::SeqCst)
}

fn declare_single_core(reason: &'static str) {
    *SINGLE_CORE_REASON.lock() = reason;
    { let _line = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
        serial::write_str("[SMP] 1 nucleo: ");
        serial::write_str(reason);
        serial::write_str("\n");
    }
}

/// Inicializa el SMP real. Se llama en el BSP con la IDT y el montículo listos.
pub fn init() {
    // El BSP ocupa siempre la ranura 0 (APIC ID real leído más abajo).
    CORES[0].es_bsp.store(true, Ordering::SeqCst);
    CORES[0].online.store(true, Ordering::SeqCst);
    N_ONLINE.store(1, Ordering::SeqCst);
    crate::process::cpu_stats::cpu_online(0);

    // ¿Hay LAPIC? (CPUID.1:EDX bit 9)
    let cpuid1 = core::arch::x86_64::__cpuid(1);
    if cpuid1.edx & (1 << 9) == 0 {
        CORES[0].apic_id.store((cpuid1.ebx >> 24) & 0xFF, Ordering::SeqCst);
        declare_single_core("la CPU no declara LAPIC (CPUID.1:EDX.9=0)");
        return;
    }

    // RSDP → MADT.
    let (rsdp, source) = match find_rsdp() {
        Some(r) => r,
        None => {
            free_acpi_mappings();
            CORES[0].apic_id.store((cpuid1.ebx >> 24) & 0xFF, Ordering::SeqCst);
            declare_single_core("sin RSDP (ni del cargador, ni en EBDA/0xE0000)");
            return;
        }
    };
    let madt = match find_madt(rsdp) {
        Some(m) => m,
        None => {
            free_acpi_mappings();
            CORES[0].apic_id.store((cpuid1.ebx >> 24) & 0xFF, Ordering::SeqCst);
            declare_single_core("RSDP valida pero sin MADT en XSDT/RSDT");
            return;
        }
    };
    MADT_PHYS.store(madt, Ordering::SeqCst);

    // Los registros de la MADT pueden listar el BSP en cualquier posición: se
    // parsea a una lista temporal y luego se coloca el BSP en la ranura 0.
    let n = parsear_madt(madt);
    free_acpi_mappings();
    N_MADT.store(n, Ordering::SeqCst);
    let base = LAPIC_BASE.load(Ordering::SeqCst);
    let _line = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
    serial::write_str("[SMP] RSDP (");
    serial::write_str(source);
    serial::write_str(") MADT en ");
    serial::write_hex(madt);
    serial::write_str(": ");
    serial::write_usize(n);
    serial::write_str(" LAPIC habilitadas, base LAPIC ");
    serial::write_hex(base as usize);
    serial::write_str(", ids");
    for i in 0..n {
        serial::write_str(" ");
        serial::write_usize(CORES[i].apic_id.load(Ordering::SeqCst) as usize);
    }
    serial::write_str("\n");
    drop(_line);

    if !ensure_lapic_mapping(base) {
        CORES[0].apic_id.store((cpuid1.ebx >> 24) & 0xFF, Ordering::SeqCst);
        declare_single_core("no se pudo mapear la LAPIC en el PML4 maestro");
        return;
    }

    // LAPIC del BSP: APIC ID real, habilitar si el firmware la dejó apagada.
    let bsp_apic = apic_id_actual();
    APIC_ID_BSP.store(bsp_apic, Ordering::SeqCst);
    let svr = lapic_read(LAPIC_SVR);
    if svr & 0x100 == 0 {
        // Al habilitarla, LINT0 debe quedar como ExtINT para que el PIC (PIT,
        // teclado, ATA…) siga llegando al BSP.
        lapic_write(LAPIC_SVR, 0x100 | crate::arch::idt::VECTOR_IPI_SPURIOUS as u32);
        lapic_write(LAPIC_LVT_LINT0, 0x700);
        lapic_write(LAPIC_LVT_LINT1, 0x400);
    } else {
        lapic_write(LAPIC_SVR, (svr & !0xFF) | crate::arch::idt::VECTOR_IPI_SPURIOUS as u32);
    }
    lapic_write(LAPIC_TPR, 0);
    { let _line = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
        serial::write_str("[SMP] BSP APIC ID ");
        serial::write_usize(bsp_apic as usize);
        serial::write_str(" version ");
        serial::write_hex(lapic_read(LAPIC_VERSION) as usize);
        serial::write_str(" SVR ");
        serial::write_hex(lapic_read(LAPIC_SVR) as usize);
        serial::write_str(" LINT0 ");
        serial::write_hex(lapic_read(LAPIC_LVT_LINT0) as usize);
        serial::write_str("\n");
    }

    // Colocar el BSP en la ranura 0 intercambiando con quien tenga su APIC ID.
    let pos_bsp = (0..n).find(|&i| CORES[i].apic_id.load(Ordering::SeqCst) == bsp_apic);
    match pos_bsp {
        Some(0) => {}
        Some(k) => {
            let a0 = CORES[0].apic_id.load(Ordering::SeqCst);
            CORES[0].apic_id.store(bsp_apic, Ordering::SeqCst);
            CORES[k].apic_id.store(a0, Ordering::SeqCst);
        }
        None => {
            // La MADT no lista al BSP: anómalo; se añade si cabe.
            let a0 = CORES[0].apic_id.load(Ordering::SeqCst);
            CORES[0].apic_id.store(bsp_apic, Ordering::SeqCst);
            if n < MAX_CORES && CORES[0].present_in_madt.load(Ordering::SeqCst) {
                CORES[n].apic_id.store(a0, Ordering::SeqCst);
                CORES[n].present_in_madt.store(true, Ordering::SeqCst);
                N_MADT.store(n + 1, Ordering::SeqCst);
            }
            CORES[0].present_in_madt.store(false, Ordering::SeqCst);
        }
    }
    CORES[0].apic_id_seen.store(bsp_apic, Ordering::SeqCst);

    unsafe { crate::arch::idt::install_ipi_vectors(); }
    INICIALIZADO.store(true, Ordering::SeqCst);

    let total = N_MADT.load(Ordering::SeqCst);
    if total <= 1 {
        declare_single_core("la MADT solo lista un procesador");
        return;
    }
    if !prepare_trampoline() {
        declare_single_core("trampolin 0x8000 no preparable (CR3 >4GiB, pagina NX o sin mapear)");
        return;
    }

    for idx in 1..total {
        let apic = CORES[idx].apic_id.load(Ordering::SeqCst);
        let ok = boot_ap(idx);
        // [2.2.0] La prueba de IPI va ANTES de tomar el turno de la serie: el AP
        // podría escribir mientras responde y no debe esperar a esta línea.
        let ipi_result = if ok { Some(test_ipi(idx)) } else { None };
        let _line = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie (hasta el final de la vuelta)
        serial::write_str("[SMP] AP ");
        serial::write_usize(idx);
        serial::write_str(" (APIC ID ");
        serial::write_usize(apic as usize);
        serial::write_str("): ");
        if ok {
            serial::write_str("en linea, ve su APIC ID ");
            serial::write_usize(CORES[idx].apic_id_seen.load(Ordering::SeqCst) as usize);
            let (a, d, ipi_ok) = ipi_result.unwrap_or((0, 0, false));
            serial::write_str(", IPI 0xF0 contador ");
            serial::write_u64(a);
            serial::write_str(" -> ");
            serial::write_u64(d);
            serial::write_str(if ipi_ok { " OK\n" } else { " SIN RESPUESTA\n" });
        } else {
            serial::write_str("NO RESPONDIO (sello trampolin ");
            serial::write_hex(read_tramp(D_STAMP) as usize);
            serial::write_str(")\n");
        }
    }
    let online = N_ONLINE.load(Ordering::SeqCst);
    serial::linea(format_args!("[SMP] {} de {} nucleos en linea (planificacion SMP encendida por defecto; `smp off` la apaga)\n",
        online, total));
    if online <= 1 {
        declare_single_core("ningun AP de la MADT respondio al INIT-SIPI-SIPI");
    }
}
