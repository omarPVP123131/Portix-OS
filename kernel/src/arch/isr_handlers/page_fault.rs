//! Manejador de fallos de página (#PF).
//!
//! Separado de `arch/isr_handlers.rs` sin cambios en el código (T-262).

use super::*;

// [H2] Trazas de resolución de #PF limitadas: una compilación ninja/make en
// Ring 3 genera miles de fallos COW y de crecimiento de pila (stack-clash), y
// cada uno imprimía DOS líneas al serial (2460 [PILA] + 1638 [COW] en una sola
// compilación de Qt6): el transporte serie se saturaba (2-5 kB/s) y todo iba a
// paso de tortuga. El escáner de la suite no exige que APAREZCAN todos los
// fallos: sólo que todo «#PF CR2=» impreso tenga su resolución — suprimir las
// dos líneas juntas tras las primeras 8 es neutro para él.
static PF_COW_TRAZAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static PF_PILA_TRAZAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static PF_SWAP_TRAZAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

fn pf_traza_permitida(contador: &core::sync::atomic::AtomicU64, etiqueta: &str) -> bool {
    use core::sync::atomic::Ordering;
    const LIMITE: u64 = 8;
    let n = contador.fetch_add(1, Ordering::Relaxed);
    if n == LIMITE {
        crate::drivers::serial::write_str(etiqueta);
        crate::drivers::serial::write_str(" #PF: trazas de resolucion suprimidas tras 8 ocurrencias\n");
    }
    n < LIMITE
}

/// [2.2.0] Página perezosa materializada: fallo mayor si se leyó de un fichero.
fn contar_fallo_de_fichero() {
    let mayor = crate::arch::percpu::actual().fallo_de_fichero.load(core::sync::atomic::Ordering::Relaxed);
    crate::process::count_fault(mayor);
}

#[no_mangle]
extern "C" fn isr_page_fault(ec: u64) -> u64 {
    // [2.2.0] /proc/perfil_exec: fallos de página y ciclos en el manejador
    // (los que terminan matando al proceso no vuelven y no se cuentan).
    let t0 = crate::syscall::exec_profile::tsc();
    let r = isr_page_fault_cuerpo(ec);
    crate::syscall::exec_profile::PAGE_FAULTS.add_n(1);
    crate::syscall::exec_profile::PAGE_FAULT_CYCLES.add_n(crate::syscall::exec_profile::tsc().wrapping_sub(t0));
    r
}

#[inline(never)]
fn isr_page_fault_cuerpo(ec: u64) -> u64 {
    let cr2: u64;
    unsafe { core::arch::asm!("mov {r}, cr2", r = out(reg) cr2, options(nostack, preserves_flags)); }

    // [T-251] Fallo del núcleo en la guarda de una pila de núcleo: la pila se desbordó.
    // Antes que nada (el resto del manejador necesita pila); se para sin volver.
    if ec & 4 == 0 && crate::process::kernel_stack::is_guard_address(cr2) {
        let f = frame();
        crate::process::kernel_stack::report_overflow("#PF", cr2, f.rip, f.rsp);
        crate::arch::halt::halt_loop();
    }

    // [Señales] Trampolín de retorno de manejador de señales (rt_sigreturn).
    // Se resuelve antes de cualquier otra estrategia de paginación: la página
    // del trampolín nunca debe mapearse ni resolverse por demanda.
    if try_sigreturn_trampoline(cr2) {
        return 0;
    }
    // [2.2.0] Reserva anónima perezosa de un proceso sin hilos, desde Ring 3:
    // sin el cerrojo grande (con dos CPU, dos procesos que llenan memoria se
    // turnaban el cerrojo en cada página). Lo demás, por el camino de siempre.
    // [2.2.0] Igual para la escritura en una página COW (EC = presente,
    // escritura, usuario): la primera escritura de cada página tras un fork.
    let rapida_anonima = ec & 1 == 0 && ec & 4 != 0;
    let rapida_cow = ec & 7 == 7;
    if (rapida_anonima || rapida_cow) && crate::syscall::BKL_FREE.load(core::sync::atomic::Ordering::Relaxed) {
        // [2.2.0] La reserva anónima también con hilos: las escrituras de hoja
        // de mmap/munmap/fork toman el mismo cerrojo de PTE (`con_hoja_bloqueada`),
        // una página que pasa de ausente a presente no está en la TLB de nadie
        // (no hace falta shootdown) y execve/exit no liberan el espacio mientras
        // otra CPU lo tenga cargado. El COW sigue exigiendo un proceso sin hilos:
        // cambiar una página presente sí pide invalidar la TLB de los demás hilos.
        let (propio, solo) = unsafe {
            let cur = crate::process::current_raw();
            let propio = !cur.is_null() && (*cur).cr3 == crate::mem::paging::read_cr3();
            (propio, propio && !(*cur).is_thread && (*cur).shared_cr3 != (*cur).cr3)
        };
        let resuelto = (if rapida_cow { solo } else { propio }) && if rapida_cow {
            crate::mem::paging::romper_cow_rapida(crate::mem::paging::read_cr3(), cr2 as usize) == Some(true)
        } else {
            match crate::mem::paging::materializar_anonima_rapida(crate::mem::paging::read_cr3(), cr2 as usize, ec & 2 != 0) {
                Some(true) => true,
                // Ocupado un instante: se repite la instrucción (vuelve a
                // fallar con IF=1 entre medias). No cuenta como fallo nuevo.
                Some(false) => return 0,
                None => false,
            }
        };
        if resuelto {
            crate::process::count_fault(false);
            return 0;
        }
    }
    // [T-025 E3d] COW, páginas perezosas (también las respaldadas por fichero),
    // crecimiento de pila y señales tocan tablas y VFS: bajo el cerrojo grande.
    let _cgn = crate::arch::bkl::Guard::tomar();
    // [T-042] Instantánea de asignaciones denegadas: bajo el cerrojo grande
    // nadie más puede mover este contador mientras se resuelve el fallo.
    let asignaciones_inicio = crate::mem::paging::ASIGNACION_DENEGADA_TOTAL
        .load(core::sync::atomic::Ordering::Relaxed);

    // [b191 / T-014] Reserva perezosa (mmap anónimo sin marco): se materializa en
    // silencio, es el camino normal de la memoria, no una excepción que registrar.
    // [T-035] La misma ruta restaura una página protegida CON marco cuando la
    // protección permite el acceso: sin asignar memoria y conservando el
    // contenido; si no lo permite, devuelve false y acaba en señal.
    if ec & 1 == 0 && ec & 4 != 0 {
        if crate::mem::paging::materializar_perezosa(crate::mem::paging::read_cr3(), cr2 as usize, ec & 2 != 0) {
            contar_fallo_de_fichero(); // [2.2.0] ru_minflt / ru_majflt
            return 0;
        }
    }
    // [T-005b, defecto 28] El NÚCLEO toca memoria de usuario en nombre del proceso
    // (memcpy de una syscall sobre un búfer que el programa reservó con mmap y aún
    // no había tocado): la reserva perezosa también se materializa desde Ring 0.
    // rustc moría con `[EXCEPTION-K] page_fault` en `memcpy` (CR2 dentro de un
    // mmap anónimo recién pedido). Sólo direcciones de usuario y con proceso actual.
    if ec & 1 == 0 && ec & 4 == 0 && (cr2 as usize) < 0x0000_8000_0000_0000 && crate::process::current_process().is_some() {
        if crate::mem::paging::materializar_perezosa(crate::mem::paging::read_cr3(), cr2 as usize, ec & 2 != 0) {
            contar_fallo_de_fichero(); // [2.2.0] ru_minflt / ru_majflt
            return 0;
        }
    }
    // [T-025 E3d] Fallo espurio (otra CPU ya resolvió la página mientras esta
    // esperaba el cerrojo grande): purgar TLB y reintentar, no es un error.
    if ec & 4 != 0 && crate::mem::paging::fallo_espurio(crate::mem::paging::read_cr3(), cr2 as usize, ec & 2 != 0, ec & 16 != 0) {
        crate::process::count_fault(false);
        return 0;
    }

    let f = frame();
    // [T-020] La línea `[EXCEPTION] #PF …` sólo se escribe cuando el fallo NO es
    // memoria virtual normal (COW, pila, swap) ni una señal con manejador que ya
    // se contó: 7 691 líneas por sonda de la JVM eran ruido. El escáner de la
    // suite sigue exigiendo que todo `#PF CR2=` que aparezca tenga su resolución.
    let linea_pf = |etiqueta: &str| {
        crate::drivers::serial::write_str(etiqueta);
        crate::drivers::serial::write_str(" #PF CR2=");
        crate::drivers::serial::write_hex(cr2 as usize);
        crate::drivers::serial::write_str(" EC=");
        crate::drivers::serial::write_hex(ec as usize);
        crate::drivers::serial::write_str(" RIP=");
        crate::drivers::serial::write_hex(f.rip as usize);
        if let Some(p) = crate::process::current_process() {
            crate::drivers::serial::write_str(" PID=");
            crate::drivers::serial::write_usize(p.pid as usize);
            crate::drivers::serial::write_str(" '");
            crate::drivers::serial::write_str(p.name_str());
            crate::drivers::serial::write_str("'");
        }
    };

    // Manejo transparente de Memoria Virtual Avanzada (COW, Demand Paging y Swap-In)
    let current_cr3 = crate::mem::paging::read_cr3();
    // [2.2.0] También la escritura del NÚCLEO sobre una página COW de usuario
    // (una syscall que escribe en un búfer del programa, el marco de una señal,
    // `clear_child_tid` al salir…): con CR0.WP a 1 esa escritura falla como la
    // del propio programa y se rompe la copia igual. Con WP a 0 (como estaba
    // con BIOS) la escritura entraba en el marco COMPARTIDO y el otro proceso
    // la veía; desde que fork comparte con COW también brk y mmap, eso era
    // cualquier búfer del montículo.
    let escritura_nucleo_en_usuario = ec & 4 == 0 && (cr2 as usize) < 0x0000_8000_0000_0000
        && crate::process::current_process().is_some();
    if (ec & 2 != 0) && (ec & 1 != 0) && (ec & 4 != 0 || escritura_nucleo_en_usuario) { // escritura en página presente -> COW
        if crate::mem::paging::handle_cow_fault(current_cr3, cr2 as usize) {
            if pf_traza_permitida(&PF_COW_TRAZAS, "[COW]") {
                linea_pf("[COW]");
                crate::drivers::serial::write_str(" Page Fault resuelto exitosamente via Copy-On-Write\n");
            }
            crate::process::count_fault(false);
            return 0;
        }
    }
    // [T-040] Sólo crece la pila sobre un HUECO genuino. Una reserva perezosa
    // explícita (PROT_NONE incluida) dentro de la ventana de pila es una VMA del
    // proceso: no puede convertirse en pila escribible. Si la reserva permite el
    // acceso ya la habrán materializado los intentos anteriores; si no, este
    // fallo debe llegar a la señal, no a `crecer_pila`.
    // [T-035] Una página protegida con marco tampoco es un hueco: crecer la
    // pila encima de ella la haría escribible y perdería su contenido.
    let hueco_de_verdad = crate::mem::paging::pte_cruda(current_cr3, cr2 as usize)
        .map_or(true, |pte| pte == 0);
    if ec & 1 == 0 && ec & 4 != 0 && hueco_de_verdad { // [T-004] pila de usuario extensible (8 MiB)
        if crate::mem::paging::crecer_pila(current_cr3, cr2 as usize) {
            if pf_traza_permitida(&PF_PILA_TRAZAS, "[PILA]") {
                linea_pf("[PILA]");
                crate::drivers::serial::write_str(" pagina de pila extendida mapeada\n");
            }
            crate::process::count_fault(false);
            return 0;
        }
    }
    if ec & 1 == 0 { // Page not present -> Demand Paging o Swap-In
        if crate::mem::paging::swap_page_in(current_cr3, cr2 as usize).is_ok() {
            if pf_traza_permitida(&PF_SWAP_TRAZAS, "[SWAP]") {
                linea_pf("[SWAP]");
                crate::drivers::serial::write_str(" Page Fault resuelto exitosamente via Swap-In\n");
            }
            crate::process::count_fault(true);
            return 0;
        }
    }
    // [T-042] OOM: si las vías legítimas (perezosa, COW, pila, swap-in) fallaron
    // por AGOTAMIENTO de marcos durante este fallo, el acceso era válido y la
    // terminación debe ser SIGKILL —como el OOM-killer de Linux: «Killed signal
    // terminated program cc1plus»— y no un SIGSEGV que gcc reporta como bug
    // interno del compilador. Sólo con proceso de usuario actual: un fallo del
    // núcleo sin proceso sigue siendo fatal.
    if crate::mem::paging::ASIGNACION_DENEGADA_TOTAL
        .load(core::sync::atomic::Ordering::Relaxed) > asignaciones_inicio
    {
        if let Some(p) = crate::process::current_process() {
            linea_pf("[OOM]");
            crate::drivers::serial::write_str(" acceso valido sin marcos: SIGKILL (OOM) libres=");
            let (_, libres, _, _) = crate::mem::marcos::estadisticas();
            crate::drivers::serial::write_usize(libres);
            crate::drivers::serial::write_str("\n");
            crate::process::signals::prepare_signal_termination(
                crate::process::signals::SIGKILL, p.pid);
            crate::process::process_exit_trampoline();
        }
    }
    // Señal con manejador: la entrega se registra en `deliver_signal_from_exception`
    // (3 primeras por proceso + total al salir). Sin manejador: línea completa y muerte.
    let con_manejador = is_from_ring3() && crate::process::signals::has_handler(crate::process::signals::SIGSEGV);
    if !con_manejador {
        linea_pf("[EXCEPTION]");
        // [HITO2-DIAG] Imagen que contiene el RIP: los offsets en libgallium
        // exigían la base de carga real (fase6 #PF CR2=0x1B en SDL2/GTK4);
        // offset de fichero = vma.offset + (rip - vma.inicio).
        if let Some((ini, _fin, path, plen, off)) =
            crate::mem::vmas::buscar(current_cr3, f.rip as usize)
        {
            crate::drivers::serial::write_str(" mapa=[");
            crate::drivers::serial::write_str(
                core::str::from_utf8(&path[..plen]).unwrap_or("?"),
            );
            crate::drivers::serial::write_str("] base=0x");
            crate::drivers::serial::write_hex(ini);
            crate::drivers::serial::write_str(" off=0x");
            crate::drivers::serial::write_hex(off as usize);
            crate::drivers::serial::write_str(" +0x");
            crate::drivers::serial::write_hex(f.rip as usize - ini);
        }
        // [HITO2-DIAG] pila de usuario: los slots0..3 incluyen la dirección
        // de retorno al llamador (fase6: qué call-site de Mesa invocó
        // wl_proxy_create_wrapper con el puntero corrupto0x3).
        for k in 0..4usize {
            let mut buf = [0u8; 8];
            if crate::mem::paging::copy_from_user(&mut buf, f.rsp as usize + k * 8, 8).is_ok() {
                let val = u64::from_ne_bytes(buf);
                crate::drivers::serial::write_str(" pila");
                crate::drivers::serial::write_usize(k);
                crate::drivers::serial::write_str("=0x");
                crate::drivers::serial::write_hex(val as usize);
                if let Some((ini, _fin, path, plen, _off)) =
                    crate::mem::vmas::buscar(current_cr3, val as usize)
                {
                    crate::drivers::serial::write_str("[");
                    crate::drivers::serial::write_str(
                        core::str::from_utf8(&path[..plen]).unwrap_or("?"),
                    );
                    crate::drivers::serial::write_str("]+0x");
                    crate::drivers::serial::write_hex(val as usize - ini);
                }
            }
        }
        crate::drivers::serial::write_str("\n");
    }

    // [Señales] SIGSEGV: si el proceso instaló manejador, se le entrega el
    // fallo en lugar de terminar el proceso de inmediato.
    // [T-035c] El bit P de hardware no distingue una dirección no mapeada de
    // una reserva PROT_NONE: ambas usan una PTE no presente. Linux informa
    // ACCERR para la reserva (existe, pero el acceso está prohibido), y MAPERR
    // para un hueco. Sólo se reclasifica la reserva perezosa de protección cero;
    // no se atribuyen a permisos otros fallos, p. ej. falta de memoria.
    // [T-035] Una página PROTEGIDA con marco es una dirección que existe y cuyo
    // acceso está prohibido: ACCERR, igual que la reserva perezosa sin acceso.
    let reserva_sin_acceso = ec & 4 != 0 &&
        crate::mem::paging::pte_cruda(current_cr3, cr2 as usize).map_or(false, |pte| {
            crate::mem::paging::es_protegida(pte)
                || (crate::mem::paging::es_perezosa(pte) && crate::mem::paging::prot_perezosa(pte) == 0)
        });
    let fallo = crate::process::signals::FaultInfo {
        code: if ec & 1 != 0 || reserva_sin_acceso { crate::process::signals::SEGV_ACCERR } else { crate::process::signals::SEGV_MAPERR },
        addr: cr2, err: ec, trapno: 14,
    };
    if deliver_signal_from_exception(crate::process::signals::SIGSEGV, "page_fault", fallo) {
        return 0;
    }

    // Try ring-3 recovery first
    let recovered = try_recover_ring3("page_fault", ec, crate::process::signals::SIGSEGV);
    if recovered != 0 {
        return recovered;
    }

    if crate::mem::paging::is_expecting_user_fault() {
        crate::mem::paging::clear_expect_user_fault();
        crate::drivers::serial::write_str("#PF recovered (expected user fault)\n");
        return 0;
    }

    let f = frame();

    // [FIX-GP-DF] Si valid == 0 el framebuffer puede no estar mapeado.
    // Caer al VGA text buffer evita la cascada #PF → #GP → #GP → #DF.
    if f.valid == 0 {
        unsafe {
            vga_error(
                b"  PORTIX-OS  #PF PAGE FAULT  |  Sistema detenido             ",
                b"  CR2 no disponible (crash_frame.valid=0). Reinicia el sistema.",
            );
        }
        halt_loop()
    }

    let mut c = Console::new();
    let (w, h) = (c.width(), c.height());
    let split = w * 2 / 5;

    for y in 0..h {
        let t = (y as u32 * 50 / h.max(1) as u32) as u8;
        c.fill_rect(0,     y, split,     1, pal::PF_BG_L.blend(Color::new(0x00, 0x07, 0x28), t));
        c.fill_rect(split, y, w - split, 1, pal::PF_BG_R.blend(Color::new(0x02, 0x06, 0x1C), t));
    }
    dot_grid(&mut c, 0, 0, split, h, 22, pal::PF_GRID);
    for dx in 0..4usize {
        c.fill_rect(split + dx, 0, 1, h, pal::PF_GOLD.dim([255,140,60,20][dx]));
    }
    draw_top_bar(&mut c, pal::PF_GOLD, pal::PF_BLUE);
    draw_corner_rip(&mut c, f.rip, f.valid);

    let lp = 32usize;
    c.write_at_tall("#PF", lp+3, 46, pal::PF_OUTLINE);
    c.write_at_tall("#PF", lp+1, 44, pal::PF_GOLD_DIM);
    c.write_at_tall("#PF", lp,   43, pal::PF_GOLD);
    write_glow(&mut c, "PAGE  FAULT", lp, 69, pal::WHITE, pal::PF_OUTLINE);
    c.write_at("Acceso a memoria no mapeada o protegida.", lp, 86, pal::LIGHT);
    c.fill_rect(lp, 100, split - lp*2, 1, pal::PF_GOLD.dim(45));

    let bw = (split - lp*2).min(280);
    c.fill_rect(lp, 106, bw, 44, Color::new(0x14,0x10,0x00));
    c.fill_rect(lp, 106, bw, 2,  pal::PF_GOLD.dim(180));
    c.fill_rect(lp, 148, bw, 1,  pal::PF_GOLD.dim(55));
    c.write_at("DIRECCION FAULTING (CR2)", lp+8, 111, pal::MID);
    { let mut buf=[0u8;18]; write_glow(&mut c, fmt_hex(cr2,&mut buf), lp+8, 124, pal::PF_GOLD, pal::PF_GOLD_DIM.dim(55)); }

    let cause = if cr2 < 0x1000 { "Null pointer / acceso a pagina 0" }
                else if cr2 > 0xFFFF_8000_0000_0000 { "Acceso a espacio de kernel desde usuario" }
                else if cr2 == f.rip { "Instruccion no ejecutable (NX bit activo)" }
                else { "Pagina no presente o sin permisos de acceso" };
    c.write_at("CAUSA PROBABLE", lp, 158, pal::MID);
    c.write_at(cause, lp, 172, pal::PF_BLUE);
    c.write_at("VECTOR   0x0E  (#PF)", lp, 192, pal::MID);
    { let mut buf=[0u8;18]; c.write_at("RIP", lp, 208, pal::MID); c.write_at(fmt_hex(f.rip,&mut buf), lp+36, 208, pal::PF_BLUE); }

    let rx = split + 18;
    let rw = w.saturating_sub(rx + 14);
    section_title(&mut c, "ERROR CODE", rx, 28, pal::PF_GOLD.dim(200));
    { let mut buf=[0u8;18]; c.write_at(fmt_hex(ec,&mut buf), rx+110, 28, pal::PF_GOLD); }

    let bits: &[(&str, &str, u64)] = &[
        ("P",  "Presente en tabla",    1<<0), ("W",   "Operacion escritura",   1<<1),
        ("U",  "Modo usuario (CPL=3)", 1<<2), ("R",   "Reserved write",        1<<3),
        ("I",  "Inst. fetch (NX/XD)", 1<<4),  ("PK",  "Prot. key (MPK)",       1<<5),
        ("SS", "Shadow stack (CET)",  1<<6),  ("SGX", "SGX access control",   1<<15),
    ];
    for (i, (name, desc, mask)) in bits.iter().enumerate() {
        let by = 46 + i * 20;
        let set = (ec & mask) != 0;
        let ic = if set { pal::PF_GREEN } else { pal::PF_GRAY };
        c.fill_rect(rx, by+1, 12, 12, ic.dim(if set{200}else{50}));
        if set { c.fill_rect(rx+3, by+4, 6, 6, ic); }
        c.write_at(name, rx+16, by+2, ic);
        c.write_at(desc, rx+44, by+2, if set{pal::WHITE}else{pal::MID});
    }

    let sep_y = 46 + bits.len() * 20 + 8;
    c.fill_rect(rx, sep_y, rw, 1, pal::PF_GOLD.dim(35));
    section_title(&mut c, "CONTEXTO DE CPU", rx, sep_y+10, pal::PF_GOLD.dim(200));
    let regs: &[(&str,u64)] = &[
        ("CR2 ",cr2),("EC  ",ec),("RIP ",f.rip),("RSP ",f.rsp),
        ("RFLG",f.rflags),("CR3 ",f.cr3),("RAX ",f.rax),("RBX ",f.rbx),
        ("RCX ",f.rcx),("RDX ",f.rdx),
    ];
    reg_grid_ncol(&mut c, regs, rx, sep_y+24, 2, (rw.saturating_sub(12))/2, 16, pal::PF_GOLD.dim(110));

    draw_bottom_bar(&mut c, pal::PF_GOLD, pal::PF_BLUE, "#PF PAGE FAULT  |  SISTEMA DETENIDO");
    c.present(); halt_loop()
}

// ═══════════════════════════════════════════════════════════════════════════════
//  GENERAL PROTECTION FAULT  #GP
// ═══════════════════════════════════════════════════════════════════════════════
