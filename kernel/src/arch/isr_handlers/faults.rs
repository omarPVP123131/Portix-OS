//! Resto de excepciones: #GP, doble fallo, división, BOUND, #UD y genérica.
//!
//! Separado de `arch/isr_handlers.rs` sin cambios en el código (T-262).

use super::*;

#[no_mangle]
extern "C" fn isr_gp_handler(ec: u64, hw_frame: u64) -> u64 {
    crate::drivers::serial::write_str("[EXCEPTION] #GP EC=");
    crate::drivers::serial::write_hex(ec as usize);
    let f = frame();
    // [2.1.1] Sin GS por CPU (arranque temprano) `frame()` no es válido: el
    // marco hardware que deja el stub dice igualmente dónde saltó.
    if f.valid == 0 && hw_frame >= 0x1000 {
        let l = |o: u64| unsafe { core::ptr::read_volatile((hw_frame + o) as *const u64) };
        crate::drivers::serial::write_str(" hw_rip=");
        crate::drivers::serial::write_hex(l(376) as usize);
        crate::drivers::serial::write_str(" hw_cs=");
        crate::drivers::serial::write_hex(l(384) as usize);
        crate::drivers::serial::write_str(" hw_rsp=");
        crate::drivers::serial::write_hex(l(400) as usize);
    }
    // [E3d] Datos mínimos por serie (la pantalla de pánico no llega al log de la suite).
    crate::drivers::serial::write_str(" RIP=");
    crate::drivers::serial::write_hex(f.rip as usize);
    crate::drivers::serial::write_str(" RSP=");
    crate::drivers::serial::write_hex(f.rsp as usize);
    crate::drivers::serial::write_str(" cpu=");
    crate::drivers::serial::write_usize(crate::arch::percpu::current_index());
    crate::drivers::serial::write_str(" pid=");
    crate::drivers::serial::write_usize(crate::arch::percpu::pid_actual() as usize);
    crate::drivers::serial::write_str(" valid=");
    crate::drivers::serial::write_usize(f.valid as usize);
    crate::drivers::serial::write_str("\n");
    if f.valid != 0 && is_from_ring3() { dump_ring3_gp(f); }

    let recovered = try_recover_ring3("general_protection", ec, crate::process::signals::SIGSEGV);
    if recovered != 0 {
        return recovered;
    }

    if f.valid == 0 {
        unsafe {
            vga_error(
                b"  PORTIX-OS  #GP GENERAL PROTECTION FAULT  |  Sistema detenido",
                b"  (crash_frame.valid=0 - ISR sin frame capturado). EC puede ser 0.",
            );
        }
        halt_loop()
    }

    let mut c = Console::new();
    let (w, h) = (c.width(), c.height());

    grad_v(&mut c, pal::GP_BG, pal::GP_BG2);
    watermark(&mut c, "PORTIX  #GP", Color::new(0x14, 0x00, 0x28));
    dot_grid(&mut c, 0, 0, w, h, 20, Color::new(0x18, 0x00, 0x30));
    draw_top_bar(&mut c, pal::GP_VIOLET, pal::GP_MAGENTA);
    draw_corner_rip(&mut c, f.rip, f.valid);

    let ix=42usize; let iy=38usize;
    for dy in 0..4usize {
        for dx in 0..dy*2+1 {
            c.fill_rect(ix+11-dy+dx, iy+dy*4, 1, 4, pal::GP_VIOLET);
        }
    }
    c.fill_rect(ix+8, iy+18, 7, 10, pal::GP_VIOLET);
    c.fill_rect(ix+10, iy+18, 3, 12, Color::new(0x18,0,0x30));

    let tx=78usize; let ty=36usize;
    write_glow_tall(&mut c, "#GP GENERAL PROTECTION FAULT", tx, ty, pal::GP_VIOLET, pal::GP_DIM);
    badge(&mut c, "EXCEPCION DE PROTECCION GENERAL", tx, ty+30, pal::WHITE, pal::GP_DIM);
    diamond_sep(&mut c, ty+52, pal::GP_VIOLET);

    let d_y=ty+60;
    section_title(&mut c, "CAUSAS COMUNES", tx, d_y, pal::GP_VIOLET.dim(200));
    c.write_at("►  Acceso a memoria con alineacion incorrecta (SSE: movaps, movdqa)", tx, d_y+16, pal::GP_PINK.dim(180));
    c.write_at("►  Segmento de codigo/datos con permisos insuficientes",            tx, d_y+28, pal::GP_PINK.dim(180));
    c.write_at("►  MSR invalido: escritura WRMSR a MSR reservado",                tx, d_y+40, pal::GP_PINK.dim(180));
    c.write_at("►  Instruccion privilegiada ejecutada en ring 3 (CPL>0)",          tx, d_y+52, pal::GP_PINK.dim(180));

    let err_y=d_y+68;
    section_title(&mut c, "ERROR CODE", tx, err_y, pal::GP_VIOLET.dim(200));
    { let mut buf=[0u8;18]; c.write_at(fmt_hex(ec, &mut buf), tx+110, err_y, pal::GP_YELLOW); }

    let reg_y=err_y+28;
    section_title(&mut c, "CONTEXTO DE CPU", tx, reg_y, pal::MID);
    let regs: &[(&str,u64)] = &[
        ("EC  ",ec),("RIP ",f.rip),("RSP ",f.rsp),("RFLG",f.rflags),
        ("RAX ",f.rax),("RBX ",f.rbx),("RCX ",f.rcx),("RDX ",f.rdx),
    ];
    reg_grid_ncol(&mut c, regs, tx, reg_y+16, 2, 200, 16, pal::GP_VIOLET.dim(130));

    draw_bottom_bar(&mut c, pal::GP_VIOLET, pal::GP_MAGENTA,
                   "#GP GENERAL PROTECTION FAULT  |  SISTEMA DETENIDO");
    c.present(); halt_loop()
}

// ═══════════════════════════════════════════════════════════════════════════════
//  DOUBLE FAULT  #DF
// ═══════════════════════════════════════════════════════════════════════════════

#[no_mangle]
extern "C" fn isr_double_fault(_ec: u64) {
    let f = frame();
    // [T-251] Por serie, antes de la pantalla: el runner solo ve la serie. Con la pila de
    // núcleo desbordada, el #PF de la guarda no pudo apilar su marco y acabó aquí (IST1):
    // CR2 es la dirección de la guarda.
    let cr2: u64;
    // SAFETY: leer CR2 en ring 0 no tiene efectos.
    unsafe { core::arch::asm!("mov {r}, cr2", r = out(reg) cr2, options(nostack, preserves_flags)); }
    let line = crate::drivers::serial::block();
    crate::drivers::serial::write_str("[EXCEPTION] #DF CR2=");
    crate::drivers::serial::write_hex(cr2 as usize);
    crate::drivers::serial::write_str(" RIP=");
    crate::drivers::serial::write_hex(f.rip as usize);
    crate::drivers::serial::write_str(" RSP=");
    crate::drivers::serial::write_hex(f.rsp as usize);
    crate::drivers::serial::write_str(" cpu=");
    crate::drivers::serial::write_usize(crate::arch::percpu::current_index());
    crate::drivers::serial::write_str(" pid=");
    crate::drivers::serial::write_usize(crate::arch::percpu::pid_actual() as usize);
    crate::drivers::serial::write_str(" valid=");
    crate::drivers::serial::write_usize(f.valid as usize);
    crate::drivers::serial::write_str("\n");
    drop(line);
    if crate::process::kernel_stack::is_guard_address(cr2) {
        crate::process::kernel_stack::report_overflow("#DF", cr2, f.rip, f.rsp);
    }
    if f.valid == 0 {
        unsafe {
            vga_error(
                b"  PORTIX-OS  #DF  DOUBLE FAULT  |  Sistema detenido             ",
                b"  (crash_frame.valid=0 - framebuffer no disponible). EC=0.",
            );
        }
        halt_loop()
    }
    unsafe {
        let v = 0xB8000usize as *mut u16;
        for i in 0..160usize { core::ptr::write_volatile(v.add(i), 0x4F20); }
        let msg  = b"  PORTIX-OS  #DF  DOUBLE FAULT  |  SISTEMA DETENIDO  ";
        let msg2 = b"  Excepcion doble -- Stack o IDT corrompidos. IST1 activo.";
        for (i,&b) in msg.iter().enumerate()  { core::ptr::write_volatile(v.add(i),   0x4F00|b as u16); }
        for (i,&b) in msg2.iter().enumerate() { if i<80{core::ptr::write_volatile(v.add(80+i), 0x4E00|b as u16);} }
    }

    let mut c = Console::new();
    let (w, h) = (c.width(), c.height());
    grad_v(&mut c, pal::DF_BG, Color::new(0,2,0));

    let crt_w=w.min(720); let crt_h=h.min(360);
    let crt_x=(w-crt_w)/2; let crt_y=(h-crt_h)/2;
    c.fill_rect(crt_x.saturating_sub(12),crt_y.saturating_sub(12),crt_w+24,crt_h+24,Color::new(0x10,0x10,0x10));
    c.fill_rounded(crt_x.saturating_sub(6),crt_y.saturating_sub(6),crt_w+12,crt_h+12,10,Color::new(0x1A,0x1A,0x1A));
    c.fill_rect(crt_x,crt_y,crt_w,crt_h,Color::new(0xAA,0,0));

    let cw=8usize; let ch=14usize;
    let wy=|r:usize| crt_y+r*ch+ch;
    fn crt_cx(crt_x:usize,crt_w:usize,cw:usize,s:&str)->usize{ crt_x+(crt_w.saturating_sub(s.len()*cw))/2 }

    c.fill_rect(crt_x,crt_y+ch,crt_w,ch+4,Color::new(0xFF,0xFF,0xFF));
    let t="  PORTIX  #DF  DOUBLE FAULT  |  SISTEMA DETENIDO  ";
    c.write_at(t,crt_cx(crt_x,crt_w,cw,t),crt_y+ch+2,Color::new(0xAA,0,0));
    c.fill_rect(crt_x+10,wy(2),crt_w-20,1,Color::new(0xFF,0x88,0x88));

    let lines: &[(&str,Color)] = &[
        ("Excepcion doble -- #DF ocurre cuando un handler falla.", Color::new(0xFF,0xEE,0xEE)),
        ("Causas comunes:", Color::new(0xFF,0xDD,0xDD)),
        ("  - Stack overflow (kernel stack agotado)",  Color::new(0xFF,0xCC,0xCC)),
        ("  - IDT corrompida o descriptor invalido",   Color::new(0xFF,0xCC,0xCC)),
        ("  - Doble excepcion en el primer handler",   Color::new(0xFF,0xCC,0xCC)),
        ("",Color::new(0,0,0)),
        ("Este handler usa IST1 (stack dedicado 16KB).",Color::new(0xFF,0xBB,0x88)),
        ("Reinicia el sistema. PORTIX-OS termina aqui.",Color::new(0xFF,0xBB,0x88)),
    ];
    for (i,(t,col)) in lines.iter().enumerate() {
        if t.is_empty(){continue;} c.write_at(t,crt_cx(crt_x,crt_w,cw,t),wy(3+i),*col);
    }
    c.fill_rect(crt_x+10,wy(3+lines.len())+ch-3,cw,2,pal::WHITE);
    let mut sy=crt_y; while sy<crt_y+crt_h{c.fill_rect(crt_x,sy,crt_w,1,Color::new(0x44,0,0));sy+=2;}
    for i in 0..16usize {
        let d=(16-i) as u8*14;
        c.fill_rect(crt_x+i,crt_y,1,crt_h,Color::new(0,0,0).dim(d));
        c.fill_rect(crt_x+crt_w-1-i,crt_y,1,crt_h,Color::new(0,0,0).dim(d));
        c.fill_rect(crt_x,crt_y+i,crt_w,1,Color::new(0,0,0).dim(d));
        c.fill_rect(crt_x,crt_y+crt_h-1-i,crt_w,1,Color::new(0,0,0).dim(d));
    }
    c.write_at("PORTIX CRT TERMINAL  80 x 25",crt_x+(crt_w-25*9)/2,crt_y+crt_h+12,Color::new(0x28,0x28,0x28));
    badge(&mut c,"IST1  16KB  DEDICATED STACK",w/2-134,crt_y+crt_h+28,pal::DF_GREEN.dim(180),Color::new(0,0x12,4));
    draw_bottom_bar(&mut c,pal::DF_GREEN,Color::new(0,0,0),"#DF DOUBLE FAULT  |  IST1  |  SISTEMA DETENIDO");
    c.present(); halt_loop()
}

// ═══════════════════════════════════════════════════════════════════════════════
//  DIVIDE BY ZERO  #DE
// ═══════════════════════════════════════════════════════════════════════════════

#[no_mangle]
extern "C" fn isr_divide_by_zero() -> u64 {
    // [Señales] SIGFPE: el proceso puede capturar la división por cero
    let fault = crate::process::signals::FaultInfo {
        code: crate::process::signals::FPE_INTDIV, addr: frame().rip, err: 0, trapno: 0,
    };
    if deliver_signal_from_exception(crate::process::signals::SIGFPE, "divide_by_zero", fault) {
        return 0;
    }
    let recovered = try_recover_ring3("divide_by_zero", 0, crate::process::signals::SIGFPE);
    if recovered != 0 {
        return recovered;
    }

    let f = frame();

    // [FIX-GP-DF] Misma guardia: sin valid no accedemos al framebuffer.
    if f.valid == 0 {
        unsafe { vga_error(b"  PORTIX-OS  #DE DIVIDE BY ZERO  |  Sistema detenido         ",
                           b"  (crash_frame.valid=0)                                       "); }
        halt_loop()
    }

    let mut c = Console::new();
    let (w, h) = (c.width(), c.height());

    grad_v(&mut c, Color::new(0x0E,0x05,0), Color::new(0x18,0x08,0));
    dot_grid(&mut c, 0, 0, w, h, 20, Color::new(0x26,0x0C,0));
    draw_top_bar(&mut c, pal::PANIC_ORANGE, pal::PANIC_RED);
    draw_corner_rip(&mut c, f.rip, f.valid);

    let ix=46usize; let iy=40usize;
    c.fill_rounded(ix+6,iy,12,12,6,pal::PANIC_ORANGE);
    c.fill_rect(ix,iy+16,24,6,pal::PANIC_ORANGE);
    c.fill_rounded(ix+6,iy+26,12,12,6,pal::PANIC_ORANGE);

    let tx=80usize; let ty=40usize;
    write_glow_tall(&mut c,"#DE  DIVIDE  BY  ZERO",tx,ty,pal::PANIC_ORANGE,Color::new(0x2E,0x0C,0));
    c.fill_rect(tx,ty+30,w-tx-44,1,pal::PANIC_ORANGE.dim(45));
    c.write_at("Division entre cero o desbordamiento en instruccion DIV/IDIV.",tx,ty+38,pal::LIGHT);

    let d_y=ty+58;
    section_title(&mut c,"DIAGNOSTICO",tx,d_y,pal::PANIC_ORANGE.dim(180));
    c.write_at("►  Divisor (RCX/RBX/otro) vale 0 en el momento del fallo",tx,d_y+16,pal::AMBER.dim(180));
    c.write_at("►  IDIV con resultado fuera de rango del registro destino",tx,d_y+28,pal::AMBER.dim(180));

    let reg_y=d_y+48;
    section_title(&mut c,"REGISTROS AL MOMENTO DEL FALLO",tx,reg_y,pal::MID);
    let regs: &[(&str,u64)] = &[
        ("RIP ",f.rip),("RAX ",f.rax),("RDX ",f.rdx),
        ("RCX ",f.rcx),("RBX ",f.rbx),("RSP ",f.rsp),
    ];
    reg_grid_ncol(&mut c,regs,tx,reg_y+16,3,(w.saturating_sub(tx+44))/3,16,pal::PANIC_ORANGE.dim(130));

    draw_bottom_bar(&mut c,pal::PANIC_ORANGE,pal::PANIC_RED,"#DE DIVIDE BY ZERO  |  SISTEMA DETENIDO");
    c.present(); halt_loop()
}

// ═══════════════════════════════════════════════════════════════════════════════
//  BOUND RANGE  #BR
// ═══════════════════════════════════════════════════════════════════════════════

#[no_mangle]
extern "C" fn isr_bound_range() -> u64 {
    let recovered = try_recover_ring3("bound_range", 0, crate::process::signals::SIGSEGV);
    if recovered != 0 {
        return recovered;
    }

    let f = frame();
    if f.valid == 0 {
        unsafe { vga_error(b"  PORTIX-OS  #BR BOUND RANGE  |  Sistema detenido            ",
                           b"  (crash_frame.valid=0)                                       "); }
        halt_loop()
    }
    let mut c = Console::new();
    let (w, h) = (c.width(), c.height());

    grad_v(&mut c,Color::new(0,8,0x10),Color::new(0,4,0x0C));
    dot_grid(&mut c,0,0,w,h,20,Color::new(0,0x14,0x20));
    draw_top_bar(&mut c,pal::PF_BLUE,Color::new(0,0x44,0x88));
    draw_corner_rip(&mut c,f.rip,f.valid);

    let tx=52usize; let ty=40usize;
    write_glow_tall(&mut c,"#BR  BOUND  RANGE",tx,ty,pal::PF_BLUE,Color::new(0,0x14,0x2A));
    c.fill_rect(tx,ty+30,w-tx-44,1,pal::PF_BLUE.dim(45));
    c.write_at("Indice fuera del rango definido por la instruccion BOUND.",tx,ty+38,pal::LIGHT);
    c.write_at("VECTOR  0x05  (#BR)",tx,ty+52,pal::MID);

    let d_y=ty+70;
    section_title(&mut c,"REGISTROS",tx,d_y,pal::MID);
    let regs: &[(&str,u64)] = &[("RIP ",f.rip),("RAX ",f.rax),("RCX ",f.rcx),("RSP ",f.rsp)];
    reg_grid_ncol(&mut c,regs,tx,d_y+16,2,200,16,pal::PF_BLUE.dim(130));

    draw_bottom_bar(&mut c,pal::PF_BLUE,Color::new(0,0x44,0x88),"#BR BOUND RANGE  |  SISTEMA DETENIDO");
    c.present(); halt_loop()
}

// ═══════════════════════════════════════════════════════════════════════════════
//  INVALID OPCODE  #UD
// ═══════════════════════════════════════════════════════════════════════════════

/// [T-027] Última combinación (pid, RIP) a la que ya se le reintentó un #UD
/// espurio. Evita el bucle infinito si el fallo se repitiera en el mismo sitio.
static UD_REINTENTOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(u64::MAX);

#[no_mangle]
extern "C" fn isr_ud_handler() -> u64 {
    // [T-027] Antes de matar al proceso: ¿fue un #UD espurio? La CPU pudo
    // captar bytes OBSOLETOS de código que el JIT reescribió (medido: al
    // terminar los tres hilos del pool, el compilador recompila mientras otro
    // hilo ejecuta). Si la instrucción vigente en memoria es válida, el fallo
    // fue de la entrada de TLB: se purga y se reintenta UNA vez.
    // El tope evita el bucle #UD -> reintento -> #UD si algo no cuadra.
    if is_from_ring3() {
        let f = frame();
        let rip = f.rip as usize;
        let pid = crate::process::current_process().map(|p| p.pid).unwrap_or(0);
        // [2.1.1] Los bytes de la instrucción rechazada: con KVM (-cpu host) los
        // programas glibc estáticos morían por SIGILL sin saber qué instrucción
        // era. Se decodifican fuera (objdump) con esta línea.
        {
            let mut cod = [0u8; 16];
            let n = crate::mem::paging::read_code(crate::mem::paging::read_cr3(), rip, &mut cod);
            crate::drivers::serial::write_str("[UD-BYTES] pid=");
            crate::drivers::serial::write_usize(pid as usize);
            crate::drivers::serial::write_str(" rip=");
            crate::drivers::serial::write_hex(rip);
            crate::drivers::serial::write_str(" bytes=");
            for b in &cod[..n] {
                const H: &[u8; 16] = b"0123456789abcdef";
                let pair = [H[(b >> 4) as usize], H[(b & 15) as usize], b' '];
                crate::drivers::serial::write_str(core::str::from_utf8(&pair).unwrap_or("?? "));
            }
            crate::drivers::serial::write_str("cr4=");
            let cr4: usize;
            unsafe { core::arch::asm!("mov {}, cr4", out(reg) cr4, options(nomem, nostack, preserves_flags)); }
            crate::drivers::serial::write_hex(cr4);
            crate::drivers::serial::write_str("\n");
        }
        // (pid, rip) empaquetados en u64: pid en los bits altos no cabe con RIP de
        // 64 bits, así que se usa un hash simple y estable del par.
        let key = (pid.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (rip as u64)).wrapping_add(0x1234_5678);
        let ya = UD_REINTENTOS.load(Ordering::Relaxed);
        if ya != key {
            let cr3 = crate::mem::paging::read_cr3();
            if crate::mem::paging::spurious_ud_fault(cr3, rip) {
                UD_REINTENTOS.store(key, Ordering::Relaxed);
                crate::drivers::serial::write_str("[UD-SPURIOUS] RIP=");
                crate::drivers::serial::write_hex(rip);
                crate::drivers::serial::write_str(" purgada la TLB y reintentado\n");
                return 0; // reanuda en el mismo RIP con la traducción fresca
            }
        }
    }
    let recovered = try_recover_ring3("invalid_opcode", 0, crate::process::signals::SIGILL);
    if recovered != 0 {
        return recovered;
    }

    // Si viene de ring 0, es un bug del kernel — no podemos continuar.
    // Avanzar RIP no es seguro sin saber el tamaño de la instrucción.
    // Mostrar pantalla y halt.
    let f = frame();
    if f.valid == 0 {
        unsafe {
            vga_error(
                b"  PORTIX-OS  #UD INVALID OPCODE  |  Sistema detenido         ",
                b"  (crash_frame.valid=0)                                       ",
            );
        }
        halt_loop()  // ← nunca retorna, correcto
    }


    // Mostrar pantalla de error y detener — igual que antes pero
    // asegurándonos que halt_loop() se llama SIEMPRE al final
    let mut c = Console::new();
        let (w, h) = (c.width(), c.height());

    grad_v(&mut c,Color::new(7,0,0x12),Color::new(3,0,0x0A));
    dot_grid(&mut c,0,0,w,h,20,Color::new(0x12,0,0x20));
    draw_top_bar(&mut c,pal::GP_VIOLET,pal::GP_MAGENTA);
    draw_corner_rip(&mut c,f.rip,f.valid);

    let tx=52usize; let ty=40usize;
    write_glow_tall(&mut c,"#UD  INVALID  OPCODE",tx,ty,pal::GP_VIOLET,Color::new(0x18,0,0x2E));
    c.fill_rect(tx,ty+30,w-tx-44,1,pal::GP_VIOLET.dim(45));
    c.write_at("La CPU encontro una instruccion no definida, UD2, o LOCK invalido.",tx,ty+38,pal::LIGHT);
    c.write_at("VECTOR  0x06  (#UD)",tx,ty+52,pal::MID);

    let d_y=ty+68;
    section_title(&mut c,"CAUSAS COMUNES",tx,d_y,pal::GP_VIOLET.dim(180));
    c.write_at("►  UD2 ejecutada intencionalmente (assert de CPU)",tx,d_y+16,pal::GP_PINK.dim(180));
    c.write_at("►  Binario para ISA superior (SSE4/AVX en CPU sin soporte)",tx,d_y+28,pal::GP_PINK.dim(180));
    c.write_at("►  Puntero de funcion invalido / salto a datos corrompidos",tx,d_y+40,pal::GP_PINK.dim(180));

    let reg_y=d_y+58;
    section_title(&mut c,"CONTEXTO AL MOMENTO DEL FALLO",tx,reg_y,pal::MID);
    let regs: &[(&str,u64)] = &[("RIP ",f.rip),("RSP ",f.rsp),("RAX ",f.rax),("RBX ",f.rbx)];
    reg_grid_ncol(&mut c,regs,tx,reg_y+16,2,200,16,pal::GP_VIOLET.dim(130));

    draw_bottom_bar(&mut c,pal::GP_VIOLET,pal::GP_MAGENTA,"#UD INVALID OPCODE  |  SISTEMA DETENIDO");
    c.present();
    halt_loop()  // ← asegúrate que está aquí y no falta
    }

// ═══════════════════════════════════════════════════════════════════════════════
//  HANDLER GENÉRICO
// ═══════════════════════════════════════════════════════════════════════════════

#[no_mangle]
extern "C" fn isr_generic_handler() -> u64 {
    let recovered = try_recover_ring3("generic_exception", 0, crate::process::signals::SIGSEGV);
    if recovered != 0 {
        return recovered;
    }

    let f = frame();
    if f.valid == 0 {
        unsafe { vga_error(b"  PORTIX-OS  CPU EXCEPTION  |  Sistema detenido              ",
                           b"  (crash_frame.valid=0)                                       "); }
        halt_loop()
    }
    let mut c = Console::new();
    let (w, h) = (c.width(), c.height());

    grad_v(&mut c,Color::new(5,6,8),Color::new(2,3,5));
    dot_grid(&mut c,0,0,w,h,16,Color::new(0x0E,0x10,0x14));
    draw_top_bar(&mut c,pal::AMBER,pal::MID);
    draw_corner_rip(&mut c,f.rip,f.valid);

    let tx=52usize; let ty=40usize;
    write_glow_tall(&mut c,"CPU  EXCEPTION",tx,ty,pal::AMBER,Color::new(0x22,0x16,0));
    c.fill_rect(tx,ty+30,w-tx-44,1,pal::AMBER.dim(45));
    c.write_at("Excepcion de CPU no manejada especificamente por este kernel.",tx,ty+38,pal::LIGHT);

    let reg_y=ty+56;
    section_title(&mut c,"CONTEXTO COMPLETO DE CPU",tx,reg_y,pal::MID);
    let regs: &[(&str,u64)] = &[
        ("RIP ",f.rip),("RSP ",f.rsp),("RFLG",f.rflags),("CR3 ",f.cr3),
        ("RAX ",f.rax),("RBX ",f.rbx),("RCX ",f.rcx),("RDX ",f.rdx),
        ("RSI ",f.rsi),("RDI ",f.rdi),("R8  ",f.r8),("R9  ",f.r9),
        ("R10 ",f.r10),("R11 ",f.r11),("R12 ",f.r12),("R13 ",f.r13),
        ("R14 ",f.r14),("R15 ",f.r15),
    ];
    reg_grid_ncol(&mut c,regs,tx,reg_y+16,3,(w.saturating_sub(tx+44))/3,16,pal::AMBER.dim(130));

    draw_bottom_bar(&mut c,pal::AMBER,pal::MID,"CPU EXCEPTION  |  SISTEMA DETENIDO");
    c.present(); halt_loop()
}

// ═══════════════════════════════════════════════════════════════════════════════
//  INTRÍNSECOS DE MEMORIA
// ═══════════════════════════════════════════════════════════════════════════════
