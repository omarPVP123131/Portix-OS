//! Trampolín y arranque de las CPU secundarias.
//!
//! Separado de `arch/smp.rs` sin cambios en el código (T-262).

use super::*;

// ── Arranque de los AP ──────────────────────────────────────────────────────
fn escribir_tramp(off: usize, v: u64) {
    unsafe { core::ptr::write_volatile(paging::phys_to_virt(TRAMPOLIN_BASE + off) as *mut u64, v); }
}
pub(super) fn leer_tramp(off: usize) -> u64 {
    unsafe { core::ptr::read_volatile(paging::phys_to_virt(TRAMPOLIN_BASE + off) as *const u64) }
}

fn preparar_trampolin() -> bool {
    if TRAMPOLIN_BIN.len() != 4096 { return false; }
    let cr3 = paging::KERNEL_CR3.load(Ordering::SeqCst);
    if cr3 == 0 || cr3 >= 0x1_0000_0000 { return false; }
    // La página debe estar mapeada y ser ejecutable para el AP (tras activar
    // paginación sigue ejecutando en 0x8000 unas instrucciones).
    match paging::translate(cr3, TRAMPOLIN_BASE) {
        Some((_, flags)) if flags & paging::PRESENT != 0 && flags & paging::NO_EXECUTE == 0 => {}
        _ => return false,
    }
    let dst = paging::phys_to_virt(TRAMPOLIN_BASE) as *mut u8;
    unsafe { core::ptr::copy_nonoverlapping(TRAMPOLIN_BIN.as_ptr(), dst, 4096); }
    let cr4: u64; let efer_lo: u32; let efer_hi: u32;
    unsafe {
        core::arch::asm!("mov {}, cr4", out(reg) cr4, options(nomem, nostack));
        core::arch::asm!("rdmsr", in("ecx") 0xC000_0080u32, out("eax") efer_lo, out("edx") efer_hi, options(nomem, nostack));
    }
    escribir_tramp(D_CR3, cr3);
    escribir_tramp(D_CR4, cr4 & !(1u64 << 17));          // sin PCIDE en el AP
    escribir_tramp(D_EFER, ((efer_hi as u64) << 32 | efer_lo as u64) & 0x0000_0D01); // SCE|LME|NXE
    escribir_tramp(D_ENTRADA, ap_entrada_rust as *const () as usize as u64);
    true
}

fn pila_para_ap() -> Option<u64> {
    let layout = match core::alloc::Layout::from_size_align(PILA_AP_BYTES, 4096) {
        Ok(l) => l, Err(_) => return None,
    };
    let p = unsafe { alloc::alloc::alloc_zeroed(layout) };
    if p.is_null() { return None; }
    Some(p as u64 + PILA_AP_BYTES as u64)
}

/// INIT-SIPI-SIPI al AP `idx`. Devuelve `true` si entró en Rust y se declaró en línea.
fn arrancar_ap(idx: usize) -> bool {
    let apic = NUCLEOS[idx].apic_id.load(Ordering::SeqCst);
    let pila = match pila_para_ap() { Some(p) => p, None => return false };
    let _g = ICR_LOCK.lock();
    escribir_tramp(D_PILA, pila);
    escribir_tramp(D_INDICE, idx as u64);
    escribir_tramp(D_SELLO, 0);
    lapic_escribir(LAPIC_ESR, 0);
    // INIT (nivel, afirmado) → 10 ms → INIT de-assert.
    if !icr_enviar(apic, ICR_INIT | ICR_LEVEL_ASSERT | ICR_TRIGGER_LEVEL) { return false; }
    esperar_us(10_000);
    let _ = icr_enviar(apic, ICR_INIT | ICR_TRIGGER_LEVEL);
    esperar_us(200);
    // Dos SIPI con el vector de la página del trampolín (0x8000 >> 12 = 0x08).
    for _ in 0..2 {
        if !icr_enviar(apic, ICR_STARTUP | (TRAMPOLIN_BASE as u32 >> 12)) { return false; }
        esperar_us(200);
        for _ in 0..1000 {       // hasta 100 ms por SIPI
            if NUCLEOS[idx].en_linea.load(Ordering::SeqCst) { return true; }
            esperar_us(100);
        }
    }
    NUCLEOS[idx].en_linea.load(Ordering::SeqCst)
}

fn declarar_un_nucleo(motivo: &'static str) {
    *MOTIVO_UN_NUCLEO.lock() = motivo;
    { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
        serial::write_str("[SMP] 1 nucleo: ");
        serial::write_str(motivo);
        serial::write_str("\n");
    }
}

/// Inicializa el SMP real. Se llama en el BSP con la IDT y el montículo listos.
pub fn init() {
    // El BSP ocupa siempre la ranura 0 (APIC ID real leído más abajo).
    NUCLEOS[0].es_bsp.store(true, Ordering::SeqCst);
    NUCLEOS[0].en_linea.store(true, Ordering::SeqCst);
    N_EN_LINEA.store(1, Ordering::SeqCst);
    crate::process::cpu_stats::cpu_online(0);

    // ¿Hay LAPIC? (CPUID.1:EDX bit 9)
    let cpuid1 = core::arch::x86_64::__cpuid(1);
    if cpuid1.edx & (1 << 9) == 0 {
        NUCLEOS[0].apic_id.store((cpuid1.ebx >> 24) & 0xFF, Ordering::SeqCst);
        declarar_un_nucleo("la CPU no declara LAPIC (CPUID.1:EDX.9=0)");
        return;
    }

    // RSDP → MADT.
    let (rsdp, origen) = match buscar_rsdp() {
        Some(r) => r,
        None => {
            liberar_mapeos_acpi();
            NUCLEOS[0].apic_id.store((cpuid1.ebx >> 24) & 0xFF, Ordering::SeqCst);
            declarar_un_nucleo("sin RSDP (ni del cargador, ni en EBDA/0xE0000)");
            return;
        }
    };
    let madt = match buscar_madt(rsdp) {
        Some(m) => m,
        None => {
            liberar_mapeos_acpi();
            NUCLEOS[0].apic_id.store((cpuid1.ebx >> 24) & 0xFF, Ordering::SeqCst);
            declarar_un_nucleo("RSDP valida pero sin MADT en XSDT/RSDT");
            return;
        }
    };
    MADT_PHYS.store(madt, Ordering::SeqCst);

    // Los registros de la MADT pueden listar el BSP en cualquier posición: se
    // parsea a una lista temporal y luego se coloca el BSP en la ranura 0.
    let n = parsear_madt(madt);
    liberar_mapeos_acpi();
    N_MADT.store(n, Ordering::SeqCst);
    let base = LAPIC_BASE.load(Ordering::SeqCst);
    let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
    serial::write_str("[SMP] RSDP (");
    serial::write_str(origen);
    serial::write_str(") MADT en ");
    serial::write_hex(madt);
    serial::write_str(": ");
    serial::write_usize(n);
    serial::write_str(" LAPIC habilitadas, base LAPIC ");
    serial::write_hex(base as usize);
    serial::write_str(", ids");
    for i in 0..n {
        serial::write_str(" ");
        serial::write_usize(NUCLEOS[i].apic_id.load(Ordering::SeqCst) as usize);
    }
    serial::write_str("\n");
    drop(_linea);

    if !asegurar_mapeo_lapic(base) {
        NUCLEOS[0].apic_id.store((cpuid1.ebx >> 24) & 0xFF, Ordering::SeqCst);
        declarar_un_nucleo("no se pudo mapear la LAPIC en el PML4 maestro");
        return;
    }

    // LAPIC del BSP: APIC ID real, habilitar si el firmware la dejó apagada.
    let bsp_apic = apic_id_actual();
    APIC_ID_BSP.store(bsp_apic, Ordering::SeqCst);
    let svr = lapic_leer(LAPIC_SVR);
    if svr & 0x100 == 0 {
        // Al habilitarla, LINT0 debe quedar como ExtINT para que el PIC (PIT,
        // teclado, ATA…) siga llegando al BSP.
        lapic_escribir(LAPIC_SVR, 0x100 | crate::arch::idt::VECTOR_IPI_ESPURIO as u32);
        lapic_escribir(LAPIC_LVT_LINT0, 0x700);
        lapic_escribir(LAPIC_LVT_LINT1, 0x400);
    } else {
        lapic_escribir(LAPIC_SVR, (svr & !0xFF) | crate::arch::idt::VECTOR_IPI_ESPURIO as u32);
    }
    lapic_escribir(LAPIC_TPR, 0);
    { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
        serial::write_str("[SMP] BSP APIC ID ");
        serial::write_usize(bsp_apic as usize);
        serial::write_str(" version ");
        serial::write_hex(lapic_leer(LAPIC_VERSION) as usize);
        serial::write_str(" SVR ");
        serial::write_hex(lapic_leer(LAPIC_SVR) as usize);
        serial::write_str(" LINT0 ");
        serial::write_hex(lapic_leer(LAPIC_LVT_LINT0) as usize);
        serial::write_str("\n");
    }

    // Colocar el BSP en la ranura 0 intercambiando con quien tenga su APIC ID.
    let pos_bsp = (0..n).find(|&i| NUCLEOS[i].apic_id.load(Ordering::SeqCst) == bsp_apic);
    match pos_bsp {
        Some(0) => {}
        Some(k) => {
            let a0 = NUCLEOS[0].apic_id.load(Ordering::SeqCst);
            NUCLEOS[0].apic_id.store(bsp_apic, Ordering::SeqCst);
            NUCLEOS[k].apic_id.store(a0, Ordering::SeqCst);
        }
        None => {
            // La MADT no lista al BSP: anómalo; se añade si cabe.
            let a0 = NUCLEOS[0].apic_id.load(Ordering::SeqCst);
            NUCLEOS[0].apic_id.store(bsp_apic, Ordering::SeqCst);
            if n < MAX_CORES && NUCLEOS[0].presente_madt.load(Ordering::SeqCst) {
                NUCLEOS[n].apic_id.store(a0, Ordering::SeqCst);
                NUCLEOS[n].presente_madt.store(true, Ordering::SeqCst);
                N_MADT.store(n + 1, Ordering::SeqCst);
            }
            NUCLEOS[0].presente_madt.store(false, Ordering::SeqCst);
        }
    }
    NUCLEOS[0].apic_id_visto.store(bsp_apic, Ordering::SeqCst);

    unsafe { crate::arch::idt::instalar_vectores_ipi(); }
    INICIALIZADO.store(true, Ordering::SeqCst);

    let total = N_MADT.load(Ordering::SeqCst);
    if total <= 1 {
        declarar_un_nucleo("la MADT solo lista un procesador");
        return;
    }
    if !preparar_trampolin() {
        declarar_un_nucleo("trampolin 0x8000 no preparable (CR3 >4GiB, pagina NX o sin mapear)");
        return;
    }

    for idx in 1..total {
        let apic = NUCLEOS[idx].apic_id.load(Ordering::SeqCst);
        let ok = arrancar_ap(idx);
        // [2.2.0] La prueba de IPI va ANTES de tomar el turno de la serie: el AP
        // podría escribir mientras responde y no debe esperar a esta línea.
        let prueba_ipi = if ok { Some(probar_ipi(idx)) } else { None };
        let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie (hasta el final de la vuelta)
        serial::write_str("[SMP] AP ");
        serial::write_usize(idx);
        serial::write_str(" (APIC ID ");
        serial::write_usize(apic as usize);
        serial::write_str("): ");
        if ok {
            serial::write_str("en linea, ve su APIC ID ");
            serial::write_usize(NUCLEOS[idx].apic_id_visto.load(Ordering::SeqCst) as usize);
            let (a, d, ipi_ok) = prueba_ipi.unwrap_or((0, 0, false));
            serial::write_str(", IPI 0xF0 contador ");
            serial::write_u64(a);
            serial::write_str(" -> ");
            serial::write_u64(d);
            serial::write_str(if ipi_ok { " OK\n" } else { " SIN RESPUESTA\n" });
        } else {
            serial::write_str("NO RESPONDIO (sello trampolin ");
            serial::write_hex(leer_tramp(D_SELLO) as usize);
            serial::write_str(")\n");
        }
    }
    let en_linea = N_EN_LINEA.load(Ordering::SeqCst);
    serial::linea(format_args!("[SMP] {} de {} nucleos en linea (planificacion SMP encendida por defecto; `smp off` la apaga)\n",
        en_linea, total));
    if en_linea <= 1 {
        declarar_un_nucleo("ningun AP de la MADT respondio al INIT-SIPI-SIPI");
    }
}
