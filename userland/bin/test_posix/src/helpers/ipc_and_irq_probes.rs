//! Sondas del buzón IPC (T-175), de las IRQ con ruta (T-186, T-191), de la vigilancia (T-174) y de AF_UNIX (T-223).
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-175, RFC-0025] El buzon IPC de un proceso muerto no pasa al siguiente
// ═══════════════════════════════════════════════════════════════════════════════

/// TEST 4977: en cada ronda un hijo V (root) duerme, el padre le encola tres
/// mensajes, lo mata con SIGKILL y lo recoge; despues un hijo C nuevo (que
/// ocupa la ranura de V, la primera libre) lee su buzon con IPC_NOWAIT y
/// cuenta lo que hay. En las rondas impares C baja antes a 1001/1001/1001:
/// un mensaje que llegue es de otro proceso y de otro uid. Bits: 0 algun C
/// recibio mensajes, 1 un SYS_SEND a V vivo no dio 0, 2 sin montaje.
pub(crate) fn t175_sonda_buzon() -> u32 {
    use portix_rt::syscall as sc;
    const RONDAS: u32 = 40;
    let (mut fugas, mut envios_mal, mut montaje_mal) = (0u32, 0u32, 0u32);
    let mut primera = (0i64, 0u64, 0u64, 0u64);
    for ronda in 0..RONDAS {
        let v = sc::sys_fork();
        if v == 0 { loop { sc::sys_sleep(1); } }
        if v <= 0 { montaje_mal += 1; continue; }
        let datos = (v as u32).to_le_bytes();
        for _ in 0..3 {
            if sc::sys_send(v as u64, 0x4977, datos.as_ptr(), 4) != 0 { envios_mal += 1; }
        }
        let _ = sc::sys_kill(v as i32, 9);
        let mut st = 0i32;
        let _ = sc::sys_waitpid(v as i32, &mut st, 0);
        let mut pr = [-1i32; 2];
        if sc::sys_pipe(pr.as_mut_ptr()) != 0 { montaje_mal += 1; continue; }
        let c = sc::sys_fork();
        if c == 0 {
            let _ = sc::sys_close(pr[0]);
            if ronda % 2 == 1 && portix_rt::setresuid(1001, 1001, 1001).is_err() { sc::sys_exit(2); }
            let (mut n, mut src, mut dst) = (0u64, 0u64, 0u64);
            for _ in 0..20 {
                let mut b = [0u8; 64];
                if sc::sys_recv(b.as_mut_ptr(), 64, 1) <= 0 { break; }
                n += 1;
                if n == 1 {
                    src = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
                    dst = u64::from_le_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]);
                }
            }
            let mut out = [0u8; 24];
            out[..8].copy_from_slice(&n.to_le_bytes());
            out[8..16].copy_from_slice(&src.to_le_bytes());
            out[16..].copy_from_slice(&dst.to_le_bytes());
            let _ = sc::sys_write(pr[1], out.as_ptr(), 24);
            sc::sys_exit(0);
        }
        let _ = sc::sys_close(pr[1]);
        let mut out = [0u8; 24];
        let mut g = 0usize;
        while g < 24 && c > 0 {
            let k = sc::sys_read(pr[0], out[g..].as_mut_ptr(), 24 - g);
            if k <= 0 { break; }
            g += k as usize;
        }
        let _ = sc::sys_close(pr[0]);
        if c > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(c as i32, &mut st, 0); }
        if g != 24 { montaje_mal += 1; continue; }
        let n = u64::from_le_bytes([out[0], out[1], out[2], out[3], out[4], out[5], out[6], out[7]]);
        if n != 0 {
            fugas += 1;
            if primera.0 == 0 {
                let src = u64::from_le_bytes([out[8], out[9], out[10], out[11], out[12], out[13], out[14], out[15]]);
                let dst = u64::from_le_bytes([out[16], out[17], out[18], out[19], out[20], out[21], out[22], out[23]]);
                primera = (v, n, src, dst);
            }
        }
    }
    println!("[T4977-SONDA] {} rondas de tres mensajes sin leer y SIGKILL: rondas con fuga={} (primera: muerto={} mensajes={} src={} dst={}) send_mal={} montaje_mal={}",
        RONDAS, fugas, primera.0, primera.1, primera.2, primera.3, envios_mal, montaje_mal);
    let mut f = 0u32;
    if fugas != 0 { f |= 1; }
    if envios_mal != 0 { f |= 2; }
    if montaje_mal != 0 { f |= 4; }
    f
}

/// TEST 4978: como la sonda de la 4977, pero con el cerrojo de la IPC
/// ocupado de verdad. La IRQ 1 se enruta a este proceso (root), que va en la
/// CPU 1 con sus hijos. En cada ronda la victima V recibe tres mensajes y,
/// ya sin leerlos, mete un byte en el i8042 (0xD2 y 0xAA, soltar Shift
/// izquierdo), espera un retardo que barre la ventana y sale: la IRQ llega a
/// la CPU 0 (8259) y `notify_irq` tiene el cerrojo de la IPC (busca el pid en
/// la tabla y escribe en la serie) mientras la CPU 1 vacia el buzon de V. Un
/// hijo nuevo (uid 1001 en las rondas impares) cuenta su buzon. Al final,
/// REG_IRQ(1, 0) quita la ruta: otra inyeccion la consume el driver del
/// kernel (el bit OBF del 0x64 queda a 0). Bits: 0 algun hijo nuevo recibio
/// mensajes, 1 un SYS_SEND a V vivo fallo, 2 sin montaje, 3 la ruta no se
/// quito.
pub(crate) fn t175_sonda_irq() -> u32 {
    use portix_rt::syscall as sc;
    const RONDAS: u32 = 160;
    fn ior(port: u64) -> i64 { unsafe { portix_rt::syscall!(19u64, port) as i64 } }
    fn iow(port: u64, v: u64) -> i64 { unsafe { portix_rt::syscall!(20u64, port, v) as i64 } }
    fn alta(port: u64, on: u64) -> i64 { unsafe { portix_rt::syscall!(18u64, port, on) as i64 } }
    fn reg_irq(irq: u64, pid: u64) -> i64 { unsafe { portix_rt::syscall!(16u64, irq, pid) as i64 } }
    fn inyectar() -> bool { iow(0x64, 0xD2) == 0 && iow(0x60, 0xAA) == 0 }
    // Vacia el buffer de salida del i8042 (con la ruta puesta nadie lo lee).
    fn vaciar_8042() { for _ in 0..4 { let s = ior(0x64); if s < 0 || s & 1 == 0 { break; } let _ = ior(0x60); } }
    fn vaciar_buzon() -> u32 { let mut b = [0u8; 64]; let mut n = 0; while n < 64 && sc::sys_recv(b.as_mut_ptr(), 64, 1) > 0 { n += 1; } n }
    let m: u64 = 0b10;
    if sc::sys_sched_setaffinity(0, 8, &m) != 0 { return 1 << 2; }
    sc::sys_yield();
    if alta(0x60, 1) != 0 || alta(0x64, 1) != 0 { return 1 << 2; }
    let yo = portix_rt::getpid() as u64;
    vaciar_8042();
    let _ = vaciar_buzon();
    if reg_irq(1, yo) != 0 { return 1 << 2; }
    let (mut fugas, mut envios_mal, mut montaje_mal, mut irqs) = (0u32, 0u32, 0u32, 0u32);
    let mut primera = (0i64, 0u64, 0u64, 0u64, 0u32);
    for ronda in 0..RONDAS {
        let mut go = [-1i32; 2];
        if sc::sys_pipe(go.as_mut_ptr()) != 0 { montaje_mal += 1; continue; }
        let v = sc::sys_fork();
        if v == 0 {
            let _ = sc::sys_close(go[1]);
            let mut b = [0u8; 1];
            let _ = sc::sys_read(go[0], b.as_mut_ptr(), 1);
            let ok = alta(0x60, 1) == 0 && alta(0x64, 1) == 0 && inyectar();
            let pasos = (ronda % 32) * 2000;
            let mut x = 0u64;
            for i in 0..pasos { x = x.wrapping_add(i as u64); core::hint::black_box(x); }
            sc::sys_exit(if ok { 0 } else { 3 });
        }
        let _ = sc::sys_close(go[0]);
        if v <= 0 { let _ = sc::sys_close(go[1]); montaje_mal += 1; continue; }
        let datos = (v as u32).to_le_bytes();
        for _ in 0..3 {
            if sc::sys_send(v as u64, 0x4978, datos.as_ptr(), 4) != 0 { envios_mal += 1; }
        }
        let _ = sc::sys_write(go[1], datos.as_ptr(), 1);
        let _ = sc::sys_close(go[1]);
        let mut st = 0i32;
        let _ = sc::sys_waitpid(v as i32, &mut st, 0);
        if (st >> 8) & 0xff != 0 { montaje_mal += 1; }
        vaciar_8042();
        irqs += vaciar_buzon();
        let mut pr = [-1i32; 2];
        if sc::sys_pipe(pr.as_mut_ptr()) != 0 { montaje_mal += 1; continue; }
        let c = sc::sys_fork();
        if c == 0 {
            let _ = sc::sys_close(pr[0]);
            if ronda % 2 == 1 && portix_rt::setresuid(1001, 1001, 1001).is_err() { sc::sys_exit(2); }
            let (mut n, mut src, mut tipo) = (0u64, 0u64, 0u64);
            for _ in 0..20 {
                let mut b = [0u8; 64];
                if sc::sys_recv(b.as_mut_ptr(), 64, 1) <= 0 { break; }
                n += 1;
                if n == 1 {
                    src = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
                    tipo = u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]);
                }
            }
            let mut out = [0u8; 24];
            out[..8].copy_from_slice(&n.to_le_bytes());
            out[8..16].copy_from_slice(&src.to_le_bytes());
            out[16..].copy_from_slice(&tipo.to_le_bytes());
            let _ = sc::sys_write(pr[1], out.as_ptr(), 24);
            sc::sys_exit(0);
        }
        let _ = sc::sys_close(pr[1]);
        let mut out = [0u8; 24];
        let mut g = 0usize;
        while g < 24 && c > 0 {
            let k = sc::sys_read(pr[0], out[g..].as_mut_ptr(), 24 - g);
            if k <= 0 { break; }
            g += k as usize;
        }
        let _ = sc::sys_close(pr[0]);
        if c > 0 { let mut st = 0i32; let _ = sc::sys_waitpid(c as i32, &mut st, 0); }
        if g != 24 { montaje_mal += 1; continue; }
        let n = u64::from_le_bytes([out[0], out[1], out[2], out[3], out[4], out[5], out[6], out[7]]);
        if n != 0 {
            fugas += 1;
            if primera.0 == 0 {
                let src = u64::from_le_bytes([out[8], out[9], out[10], out[11], out[12], out[13], out[14], out[15]]);
                let tipo = u64::from_le_bytes([out[16], out[17], out[18], out[19], out[20], out[21], out[22], out[23]]);
                primera = (v, n, src, tipo, ronda);
            }
        }
    }
    // Quitar la ruta y comprobar que el driver del kernel vuelve a leer el
    // teclado: tras otra inyeccion el buffer del i8042 queda vacio.
    let r_quitar = reg_irq(1, 0);
    vaciar_8042();
    let iny = inyectar();
    sc::sys_sleep(3);
    let estado = ior(0x64);
    let lleno = estado < 0 || estado & 1 != 0;
    vaciar_8042();
    irqs += vaciar_buzon();
    let _ = (alta(0x60, 0), alta(0x64, 0));
    println!("[T4978-SONDA] {} rondas con IRQ 1 inyectada (i8042 0xD2) mientras la victima sale en la otra CPU: rondas con fuga={} (primera: ronda={} muerto={} mensajes={} src={} tipo={:#x}) avisos_irq_recibidos={} send_mal={} montaje_mal={}; quitar ruta={} inyeccion={} estado_8042_tras_quitar={:#x}",
        RONDAS, fugas, primera.4, primera.0, primera.1, primera.2, primera.3, irqs, envios_mal, montaje_mal, r_quitar, iny, estado);
    let mut f = 0u32;
    if fugas != 0 { f |= 1; }
    if envios_mal != 0 { f |= 2; }
    if montaje_mal != 0 || r_quitar != 0 || !iny { f |= 4; }
    if lleno { f |= 8; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-186, RFC-0025] La IPC nativa en contexto de interrupcion (TEST 4982-4984)
// ═══════════════════════════════════════════════════════════════════════════════

fn t186_ior(port: u64) -> i64 { unsafe { portix_rt::syscall!(19u64, port) as i64 } }
fn t186_iow(port: u64, v: u64) -> i64 { unsafe { portix_rt::syscall!(20u64, port, v) as i64 } }
pub(crate) fn t186_alta(port: u64, on: u64) -> i64 { unsafe { portix_rt::syscall!(18u64, port, on) as i64 } }
fn t186_reg_irq(irq: u64, pid: u64) -> i64 { unsafe { portix_rt::syscall!(16u64, irq, pid) as i64 } }
/// Mete un byte en el buffer de salida del i8042 (0xD2 + 0xAA): sube la IRQ 1.
fn t186_inyectar() -> bool { t186_iow(0x64, 0xD2) == 0 && t186_iow(0x60, 0xAA) == 0 }
pub(crate) fn t186_vaciar_8042() {
    for _ in 0..4 { let s = t186_ior(0x64); if s < 0 || s & 1 == 0 { break; } let _ = t186_ior(0x60); }
}
/// Vacia el buzon sin esperar: (mensajes, avisos de IRQ = tipo 0xFF de pid 0).
fn t186_vaciar_buzon() -> (u32, u32) {
    let mut b = [0u8; 64];
    let (mut n, mut avisos) = (0u32, 0u32);
    while n < 64 && portix_rt::syscall::sys_recv(b.as_mut_ptr(), 64, 1) > 0 {
        n += 1;
        let src = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
        let tipo = u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]);
        if src == 0 && tipo == 0xFF { avisos += 1; }
    }
    (n, avisos)
}
/// Estado de la comprobacion IPC de /proc/certification (lo lee este proceso,
/// asi que se comprueba su buzon): Some(true) = OK.
fn t186_ipc_ok() -> Option<bool> {
    let t = portix_rt::fs::read_to_string("/proc/certification").ok()?;
    for l in t.lines() {
        let s = l.trim_start();
        if s.starts_with("IPC ") { return Some(s.contains(" OK ")); }
    }
    None
}
fn t186_contador_ipc(clave: &str) -> Option<u64> {
    let t = portix_rt::fs::read_to_string("/proc/ipc").ok()?;
    for l in t.lines() {
        let mut it = l.split_whitespace();
        if it.next() == Some(clave) { return it.next()?.parse().ok(); }
    }
    None
}

/// TEST 4982: la autocomprobacion con el buzon vacio, con 3 mensajes y lleno
/// (16); al final los 16 siguen en cola y en orden. Bits: 0 FALLO con 3, 1
/// FALLO lleno, 2 el buzon cambio, 3 sin montaje o FALLO vacio.
pub(crate) fn t186_sonda_autocomprobacion() -> u32 {
    use portix_rt::syscall as sc;
    let yo = portix_rt::getpid() as u64;
    let _ = t186_vaciar_buzon();
    let vacio = t186_ipc_ok();
    let mut envios_mal = 0u32;
    for i in 0..3u32 {
        if sc::sys_send(yo, 0x4982, i.to_le_bytes().as_ptr(), 4) != 0 { envios_mal += 1; }
    }
    let con3 = t186_ipc_ok();
    for i in 3..16u32 {
        if sc::sys_send(yo, 0x4982, i.to_le_bytes().as_ptr(), 4) != 0 { envios_mal += 1; }
    }
    let lleno = t186_ipc_ok();
    let (mut n, mut orden_mal) = (0u32, 0u32);
    let mut b = [0u8; 64];
    for i in 0..17u32 {
        if sc::sys_recv(b.as_mut_ptr(), 64, 1) <= 0 { break; }
        n += 1;
        let tipo = u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]);
        let dato = u32::from_le_bytes([b[24], b[25], b[26], b[27]]);
        if tipo != 0x4982 || dato != i { orden_mal += 1; }
    }
    println!("[T4982-SONDA] autocomprobacion IPC con 0/3/16 mensajes en cola: {:?}/{:?}/{:?}; despues quedaban {} mensajes (orden_mal={}) send_mal={}",
        vacio, con3, lleno, n, orden_mal, envios_mal);
    let mut f = 0u32;
    if con3 != Some(true) { f |= 1; }
    if lleno != Some(true) { f |= 2; }
    if n != 16 || orden_mal != 0 { f |= 4; }
    if vacio != Some(true) || envios_mal != 0 { f |= 8; }
    f
}

/// TEST 4983: este proceso (root) va en la CPU 1 y enruta la IRQ 1 a si
/// mismo. En cada ronda escribe «irq1_con_cerrojo» en /proc/ipc: el nucleo
/// toma el cerrojo de la IPC, inyecta un byte en el i8042 y no lo suelta hasta
/// que la CPU 0 ha atendido la IRQ 1. Despues, tras un par de ticks, debe
/// haber un aviso en el buzon y el byte debe seguir en el i8042 (OBF del 0x64:
/// el driver del kernel no lo leyo). Bits: 0 IRQ sin aviso, 1 el kernel leyo
/// el byte, 2 sin montaje (sin segunda CPU, sin gancho o sin ruta).
pub(crate) fn t186_sonda_ruta_ocupada() -> u32 {
    use portix_rt::syscall as sc;
    const RONDAS: u32 = 20;
    let m1: u64 = 0b10;
    if sc::sys_sched_setaffinity(0, 8, &m1) != 0 { return 1 << 2; }
    sc::sys_yield();
    if t186_alta(0x60, 1) != 0 || t186_alta(0x64, 1) != 0 { return 1 << 2; }
    let yo = portix_rt::getpid() as u64;
    t186_vaciar_8042();
    let _ = t186_vaciar_buzon();
    if t186_reg_irq(1, yo) != 0 { return 1 << 2; }
    let (mut sin_aviso, mut leido_por_kernel, mut avisos, mut montaje_mal) = (0u32, 0u32, 0u32, 0u32);
    let mut gancho = 0i64;
    for _ in 0..RONDAS {
        t186_vaciar_8042();
        let _ = t186_vaciar_buzon();
        let fd = sc::sys_open(b"/proc/ipc\0".as_ptr(), 1);
        if fd < 0 { montaje_mal += 1; gancho = fd as i64; continue; }
        let orden = b"irq1_con_cerrojo";
        let w = sc::sys_write(fd as i32, orden.as_ptr(), orden.len());
        let _ = sc::sys_close(fd as i32);
        if w != orden.len() as i64 { montaje_mal += 1; gancho = w as i64; continue; }
        sc::sys_sleep(2);
        let estado = t186_ior(0x64);
        let obf = estado >= 0 && estado & 1 != 0;
        let (_, a) = t186_vaciar_buzon();
        avisos += a;
        if a == 0 { sin_aviso += 1; }
        if !obf { leido_por_kernel += 1; }
    }
    let r_quitar = t186_reg_irq(1, 0);
    t186_vaciar_8042();
    let _ = t186_vaciar_buzon();
    let _ = (t186_alta(0x60, 0), t186_alta(0x64, 0));
    println!("[T4983-SONDA] {} IRQ 1 (i8042) atendidas en la CPU 0 con el cerrojo de la IPC tomado en la CPU 1: sin_aviso={} byte_leido_por_kernel={} avisos={} montaje_mal={} (ultimo error del gancho {}) quitar_ruta={}",
        RONDAS, sin_aviso, leido_por_kernel, avisos, montaje_mal, gancho, r_quitar);
    let mut f = 0u32;
    if sin_aviso != 0 { f |= 1; }
    if leido_por_kernel != 0 { f |= 2; }
    if montaje_mal != 0 || r_quitar != 0 { f |= 4; }
    f
}

/// TEST 4984: con la IRQ 1 enrutada a este proceso (root), 32 inyecciones
/// deben dar 32 avisos sin que el contador `cerrojos_con_espera_en_aviso_irq`
/// de /proc/ipc suba. Despues un hijo enruta la IRQ 1 a si mismo y se bloquea
/// en SYS_RECV; tras una inyeccion debe despertar con el aviso (plazo 3 s).
/// Si no despierta, un SYS_SEND del padre lo suelta (el rescate es anterior a
/// T-190, cuando SIGKILL no despertaba a un bloqueado en SYS_RECV). Bits: 0 tomas con espera, 1 faltan
/// avisos, 2 el bloqueado no desperto, 3 sin montaje.
pub(crate) fn t186_sonda_irq_sin_cerrojos() -> u32 {
    use portix_rt::syscall as sc;
    const RONDAS: u32 = 32;
    if t186_alta(0x60, 1) != 0 || t186_alta(0x64, 1) != 0 { return 1 << 3; }
    let yo = portix_rt::getpid() as u64;
    t186_vaciar_8042();
    let _ = t186_vaciar_buzon();
    let c0 = t186_contador_ipc("cerrojos_con_espera_en_aviso_irq");
    if c0.is_none() || t186_reg_irq(1, yo) != 0 { return 1 << 3; }
    let (mut avisos, mut montaje_mal) = (0u32, 0u32);
    for _ in 0..RONDAS {
        t186_vaciar_8042();
        if !t186_inyectar() { montaje_mal += 1; continue; }
        sc::sys_sleep(2);
        avisos += t186_vaciar_buzon().1;
    }
    t186_vaciar_8042();
    let c1 = t186_contador_ipc("cerrojos_con_espera_en_aviso_irq");
    let tomas = match (c0, c1) { (Some(a), Some(b)) => b.wrapping_sub(a), _ => u64::MAX };
    // Receptor bloqueado: enruta la IRQ 1 a si mismo y espera en SYS_RECV.
    let mut pr = [-1i32; 2];
    let mut desperto = false;
    let mut c_estado = -1i32;
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { montaje_mal += 1; } else {
        let c = sc::sys_fork();
        if c == 0 {
            let _ = sc::sys_close(pr[0]);
            let yo_c = portix_rt::getpid() as u64;
            if t186_reg_irq(1, yo_c) != 0 { sc::sys_exit(4); }
            let _ = sc::sys_write(pr[1], b"l".as_ptr(), 1);
            let mut b = [0u8; 64];
            for _ in 0..50 {
                if sc::sys_recv(b.as_mut_ptr(), 64, 0) > 0 {
                    let tipo = u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]);
                    if tipo == 0xFF { sc::sys_exit(0); }
                    sc::sys_exit(6);
                }
            }
            sc::sys_exit(5);
        }
        let _ = sc::sys_close(pr[1]);
        if c <= 0 { montaje_mal += 1; } else {
            let mut l = [0u8; 1];
            let ok = sc::sys_read(pr[0], l.as_mut_ptr(), 1) == 1;
            sc::sys_sleep(5); // el hijo ya esta Blocked en SYS_RECV
            t186_vaciar_8042();
            if !ok || !t186_inyectar() { montaje_mal += 1; }
            let mut st = 0i32;
            for _ in 0..150 {
                if sc::sys_waitpid(c as i32, &mut st, 1) == c { desperto = true; break; }
                sc::sys_sleep(2);
            }
            if desperto { c_estado = (st >> 8) & 0xff; } else {
                // Soltarlo con un mensaje (SYS_SEND despierta al bloqueado).
                let d = [0x84u8, 0x49, 0, 0];
                if sc::sys_send(c as u64, 0x4984, d.as_ptr(), 4) != 0 { let _ = sc::sys_kill(c as i32, 9); }
                let _ = sc::sys_waitpid(c as i32, &mut st, 0);
            }
        }
        let _ = sc::sys_close(pr[0]);
    }
    let r_quitar = t186_reg_irq(1, 0);
    t186_vaciar_8042();
    let _ = t186_vaciar_buzon();
    let _ = (t186_alta(0x60, 0), t186_alta(0x64, 0));
    println!("[T4984-SONDA] {} inyecciones con ruta de root: avisos={} tomas_con_espera_en_aviso_irq={} (de {:?} a {:?}); receptor bloqueado desperto={} salida={} montaje_mal={} quitar_ruta={}",
        RONDAS, avisos, tomas as i64, c0, c1, desperto, c_estado, montaje_mal, r_quitar);
    let mut f = 0u32;
    if tomas != 0 { f |= 1; }
    if avisos != RONDAS { f |= 2; }
    if !desperto || c_estado != 0 { f |= 4; }
    if montaje_mal != 0 || r_quitar != 0 { f |= 8; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-191, RFC-0025] Escenarios de las TEST 4985 y 4986 (la IRQ 1 sin ruta)
// ═══════════════════════════════════════════════════════════════════════════════

pub(crate) fn t191_inyectar(b: u64) -> bool { t186_iow(0x64, 0xD2) == 0 && t186_iow(0x60, b) == 0 }

/// Hijo lector: abre /dev/tty y, `n` veces, avisa por `aviso` y lee (se
/// bloquea en el teclado hasta un Intro). Un read que devuelve 0 es un EOF
/// falso (no hay fin de fichero en la consola sin ^D): lo cuenta y vuelve a
/// leer. Sale con 0 si las `n` lecturas trajeron su «\n» sin ningun 0;
/// 10 + n con n EOF falsos (hasta 40); 4 sin /dev/tty, 5 lectura con error,
/// 6 sin «\n», 7 mas de 50 EOF falsos seguidos.
fn t191_lector(n: u32, aviso: i32) -> ! {
    use portix_rt::syscall as sc;
    let fd = sc::sys_open(b"/dev/tty\0".as_ptr(), 0);
    if fd < 0 { sc::sys_exit(4); }
    let mut b = [0u8; 16];
    let (mut lineas, mut falsos) = (0u32, 0u32);
    for _ in 0..n {
        let _ = sc::sys_write(aviso, b"l".as_ptr(), 1);
        let mut seguidos = 0u32;
        loop {
            let r = sc::sys_read(fd as i32, b.as_mut_ptr(), b.len());
            if r < 0 { sc::sys_exit(5); }
            if r == 0 {
                falsos += 1;
                seguidos += 1;
                if seguidos > 50 { sc::sys_exit(7); }
                continue;
            }
            if b[..r as usize].contains(&b'\n') { lineas += 1; }
            break;
        }
    }
    sc::sys_exit(if lineas != n { 6 } else if falsos != 0 { 10 + falsos.min(40) as i32 } else { 0 });
}

/// Espera al lector 3 s. Si no termina, lo suelta con más Intro (desde T-190
/// también lo haría SIGKILL; el Intro mantiene la prueba independiente). Devuelve (termino_solo, salida, rescates).
fn t191_esperar_lector(c: i64) -> (bool, i32, u32) {
    use portix_rt::syscall as sc;
    let mut st = 0i32;
    for _ in 0..150 {
        if sc::sys_waitpid(c as i32, &mut st, 1) == c { return (true, (st >> 8) & 0xff, 0); }
        sc::sys_sleep(2);
    }
    let mut rescates = 0u32;
    for _ in 0..32 {
        t186_vaciar_8042();
        let _ = t191_inyectar(0x1C);
        rescates += 1;
        sc::sys_sleep(5);
        if sc::sys_waitpid(c as i32, &mut st, 1) == c { return (false, (st >> 8) & 0xff, rescates); }
    }
    let _ = sc::sys_kill(c as i32, 9);
    let _ = sc::sys_waitpid(c as i32, &mut st, 0);
    (false, -1, rescates)
}

/// TEST 4985: 8 Intro por el i8042, cada uno con el lector ya bloqueado en
/// /dev/tty; `cerrojos_con_espera_en_aviso_irq` no debe subir y ningun read
/// del lector debe dar 0. Bits: 0 tomas con espera, 1 el lector no leyo sus
/// 8 lineas solo o hubo EOF falsos, 2 sin montaje.
pub(crate) fn t191_sonda_sin_cerrojos() -> u32 {
    use portix_rt::syscall as sc;
    const TECLAS: u32 = 8;
    if t186_alta(0x60, 1) != 0 || t186_alta(0x64, 1) != 0 { return 1 << 2; }
    t186_vaciar_8042();
    let c0 = t186_contador_ipc("cerrojos_con_espera_en_aviso_irq");
    let mut pr = [-1i32; 2];
    if c0.is_none() || sc::sys_pipe(pr.as_mut_ptr()) != 0 { return 1 << 2; }
    let c = sc::sys_fork();
    if c == 0 { let _ = sc::sys_close(pr[0]); t191_lector(TECLAS, pr[1]); }
    let _ = sc::sys_close(pr[1]);
    if c <= 0 { let _ = sc::sys_close(pr[0]); return 1 << 2; }
    let mut montaje_mal = 0u32;
    for _ in 0..TECLAS {
        let mut l = [0u8; 1];
        if sc::sys_read(pr[0], l.as_mut_ptr(), 1) != 1 { break; } // el lector ya salio: lo dice su salida
        sc::sys_sleep(5); // el lector ya esta bloqueado en el teclado
        t186_vaciar_8042();
        if !t191_inyectar(0x1C) { montaje_mal += 1; }
    }
    let (solo, salida, rescates) = t191_esperar_lector(c);
    let _ = sc::sys_close(pr[0]);
    t186_vaciar_8042();
    let c1 = t186_contador_ipc("cerrojos_con_espera_en_aviso_irq");
    let _ = (t186_alta(0x60, 0), t186_alta(0x64, 0));
    let tomas = match (c0, c1) { (Some(a), Some(b)) => b.wrapping_sub(a), _ => u64::MAX };
    println!("[T4985-SONDA] {} Intro (i8042, sin ruta) con el lector bloqueado en /dev/tty: tomas_con_espera_en_aviso_irq={} (de {:?} a {:?}); lector termino_solo={} salida={} rescates={} montaje_mal={}",
        TECLAS, tomas as i64, c0, c1, solo, salida, rescates, montaje_mal);
    let mut f = 0u32;
    if tomas != 0 { f |= 1; }
    if !solo || salida != 0 { f |= 2; }
    if montaje_mal != 0 { f |= 4; }
    f
}

/// TEST 4986: este proceso (CPU 1) escribe 4 veces «irq1_con_tabla» en
/// /proc/ipc con el lector ya bloqueado en /dev/tty. Bits: 0 el gancho no vio
/// terminar la IRQ con la tabla ocupada, 1 el lector no desperto solo, 2
/// `despertares_teclado_aplazados` no subio, 3 sin montaje. No se exigen 4
/// aplazados: con la CPU 0 sin otro proceso listo, el lector espera en `hlt`
/// y quita y pone su registro en cada tick; un Intro que cae en ese hueco no
/// tiene a quien despertar y el lector lo ve al volver del `hlt`.
pub(crate) fn t191_sonda_tabla_ocupada() -> u32 {
    use portix_rt::syscall as sc;
    const RONDAS: u32 = 4;
    let m1: u64 = 0b10;
    if sc::sys_sched_setaffinity(0, 8, &m1) != 0 { return 1 << 3; }
    sc::sys_yield();
    if t186_alta(0x60, 1) != 0 || t186_alta(0x64, 1) != 0 { return 1 << 3; }
    t186_vaciar_8042();
    let a0 = t186_contador_ipc("despertares_teclado_aplazados");
    let mut pr = [-1i32; 2];
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { return 1 << 3; }
    let c = sc::sys_fork();
    if c == 0 {
        let m0: u64 = 0b01; // el lector, en la CPU 0 (la de la IRQ 1)
        let _ = sc::sys_sched_setaffinity(0, 8, &m0);
        sc::sys_yield();
        let _ = sc::sys_close(pr[0]);
        t191_lector(RONDAS, pr[1]);
    }
    let _ = sc::sys_close(pr[1]);
    if c <= 0 { let _ = sc::sys_close(pr[0]); return 1 << 3; }
    let (mut sin_terminar, mut montaje_mal) = (0u32, 0u32);
    let mut gancho = 0i64;
    for _ in 0..RONDAS {
        let mut l = [0u8; 1];
        if sc::sys_read(pr[0], l.as_mut_ptr(), 1) != 1 { break; } // el lector ya salio: lo dice su salida
        sc::sys_sleep(10); // el lector ya esta bloqueado en el teclado
        t186_vaciar_8042();
        let fd = sc::sys_open(b"/proc/ipc\0".as_ptr(), 1);
        if fd < 0 { montaje_mal += 1; gancho = fd as i64; continue; }
        let orden = b"irq1_con_tabla";
        let w = sc::sys_write(fd as i32, orden.as_ptr(), orden.len());
        let _ = sc::sys_close(fd as i32);
        if w == -62 { sin_terminar += 1; gancho = w as i64; }
        else if w != orden.len() as i64 { montaje_mal += 1; gancho = w as i64; }
    }
    let (solo, salida, rescates) = t191_esperar_lector(c);
    let _ = sc::sys_close(pr[0]);
    t186_vaciar_8042();
    let a1 = t186_contador_ipc("despertares_teclado_aplazados");
    let _ = (t186_alta(0x60, 0), t186_alta(0x64, 0));
    let aplazados = match (a0, a1) { (Some(a), Some(b)) => b.wrapping_sub(a) as i64, _ => -1 };
    println!("[T4986-SONDA] {} Intro (i8042, sin ruta) con la tabla de procesos tomada en la CPU 1: irq_sin_terminar={} despertares_aplazados={} (de {:?} a {:?}); lector termino_solo={} salida={} rescates={} montaje_mal={} (ultimo error del gancho {})",
        RONDAS, sin_terminar, aplazados, a0, a1, solo, salida, rescates, montaje_mal, gancho);
    let mut f = 0u32;
    if sin_terminar != 0 { f |= 1; }
    if !solo || salida != 0 { f |= 2; }
    if aplazados < 1 { f |= 4; }
    if montaje_mal != 0 { f |= 8; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-174, RFC-0014] Escenario de la TEST 4979 (vigilancia de ptrace con la tabla ocupada)
// ═══════════════════════════════════════════════════════════════════════════════

/// TEST 4979: la carga de la TEST 4965 (cuatro procesos de cómputo puro y
/// ocho dormilones, para que el planificador de la otra CPU tome la tabla de
/// procesos en cada tick) y root hace rondas durante 500 ticks (5 s) sobre
/// una víctima viva:
/// SETWATCHPOINT (escritura, 8 bytes) → ranura 0; GETWATCHPOINTS → un punto
/// en esa dirección; SETBPCONDN (rax == 0x4979) → ranura 0; SETBPCIGNORE → 0;
/// CLEARBPCOND → 0; CLEARWATCHPOINTS → 0. Bits: 0 algún EAGAIN, 1
/// GETWATCHPOINTS vacío o distinto con el punto puesto, 2 otro error o valor
/// equivocado, 3 sin montaje.
pub(crate) fn t174_sonda_vigilancia() -> u32 {
    use portix_rt::syscall as sc;
    // El planificador de la otra CPU toma la tabla una vez por tick: lo que
    // cuenta es el tiempo, no el número de llamadas (5000 rondas son ~20
    // ticks y el núcleo viejo falló una vez; 15000 rondas, 57 ticks, ninguna).
    const TICKS: u64 = 500;
    const PRUEBA_T221: u64 = 4979;
    let marca: u64 = 0x4979_7777;
    let dir = &marca as *const u64 as usize;
    let dir_cond = t174_sonda_vigilancia as usize;
    let mut bloqueo = [-1i32; 2];
    if sc::sys_pipe(bloqueo.as_mut_ptr()) != 0 { return 1 << 3; }
    let victima = sc::sys_fork();
    if victima == 0 {
        let _ = sc::sys_close(bloqueo[1]);
        let mut b = [0u8; 1];
        loop { if sc::sys_read(bloqueo[0], b.as_mut_ptr(), 1) <= 0 { sc::sys_exit(0); } }
    }
    let _ = sc::sys_close(bloqueo[0]);
    if victima <= 0 { return 1 << 3; }
    t221_paso(PRUEBA_T221, 1, victima);
    let mut carga = [0i64; 12];
    for (i, c) in carga.iter_mut().enumerate() {
        let h = sc::sys_fork();
        if h == 0 {
            if i < 4 { loop { core::hint::spin_loop(); } }
            loop { sc::sys_sleep(1); }
        }
        *c = h;
        t221_escribir(4 + i, h as u64);
        t221_paso(0, 2, h);
    }
    // Condición de una cláusula: n=1, g2=0, (reg 0 = rax, op 0 = igual, 0x4979).
    let mut spec = [0u8; 72];
    spec[0..4].copy_from_slice(&1u32.to_le_bytes());
    spec[16..24].copy_from_slice(&0x4979u64.to_le_bytes());
    // [eagain, vacios, otros] y el primer resultado raro de cada llamada.
    let (mut eagain, mut vacios, mut otros) = (0u32, 0u32, 0u32);
    let mut por_llamada = [0u32; 6];
    let mut primero = (0usize, 0i64);
    let t0 = sc::sys_uptime();
    let mut rondas = 0u32;
    while sc::sys_uptime().wrapping_sub(t0) < TICKS {
        rondas += 1;
        t221_paso(0, 3, rondas as i64);
        let mut wp = [0u8; 41];
        let r = [
            sc::sys_ptrace(sc::PTRACE_SETWATCHPOINT, victima, dir, 3 | (1 << 8)),
            sc::sys_ptrace(sc::PTRACE_GETWATCHPOINTS, victima, 0, wp.as_mut_ptr() as usize),
            sc::sys_ptrace(sc::PTRACE_SETBPCONDN, victima, dir_cond, spec.as_ptr() as usize),
            sc::sys_ptrace(sc::PTRACE_SETBPCIGNORE, victima, dir_cond, 5),
            sc::sys_ptrace(sc::PTRACE_CLEARBPCOND, victima, dir_cond, 0),
            sc::sys_ptrace(sc::PTRACE_CLEARWATCHPOINTS, victima, 0, 0),
        ];
        let wp_dir = u64::from_ne_bytes([wp[1], wp[2], wp[3], wp[4], wp[5], wp[6], wp[7], wp[8]]);
        for (k, &v) in r.iter().enumerate() {
            // Consecuencias, no fallos propios: sin el punto puesto, un
            // GETWATCHPOINTS vacío es la verdad; sin la condición puesta,
            // SETBPCIGNORE y CLEARBPCOND dan ENOENT con razón.
            if k == 1 && r[0] != 0 { continue; }
            if (k == 3 || k == 4) && r[2] != 0 && v == -2 { continue; }
            let bien = match k {
                1 => v == 1 && wp[0] == 1 && wp_dir == dir as u64,
                _ => v == 0,
            };
            if bien { continue; }
            por_llamada[k] += 1;
            if v == -11 { eagain += 1; }
            else if k == 1 && v == 0 { vacios += 1; }
            else { otros += 1; }
            if primero.1 == 0 { primero = (k, if v != 0 { v } else { i64::MIN }); }
        }
    }
    let ticks = sc::sys_uptime().wrapping_sub(t0);
    for &c in carga.iter() {
        if c > 0 {
            t221_paso(0, 4, c);
            let _ = sc::sys_kill(c as i32, 9);
            let mut st = 0i32;
            let w = sc::sys_waitpid(c as i32, &mut st, 0);
            t221_paso(0, 5, w);
        }
    }
    let _ = sc::sys_close(bloqueo[1]);
    let mut st = 0i32;
    t221_paso(0, 6, victima);
    let w = sc::sys_waitpid(victima as i32, &mut st, 0);
    t221_paso(0, 7, w);
    println!("[T4979-SONDA] {} rondas de vigilancia y condiciones en {} ticks con la otra CPU girando sobre la tabla: EAGAIN={} vacios_falsos={} otros={} por llamada [set_wp, get_wp, set_cond, ignore, clear_cond, clear_wp]={:?} (primero: llamada={} r={}) carga={:?}",
        rondas, ticks, eagain, vacios, otros, por_llamada, primero.0, primero.1, carga);
    let mut f = 0u32;
    if eagain != 0 { f |= 1; }
    if vacios != 0 { f |= 2; }
    if otros != 0 { f |= 4; }
    if carga.iter().any(|&c| c <= 0) { f |= 8; }
    f
}

// ── T-223 y T-188: bind como Linux (TEST 5014 a 5016) ─────────────────────

/// sockaddr_un con `ruta` (sin NUL) y su longitud con el NUL.
pub(crate) fn t223_sa(ruta: &[u8]) -> ([u8; 110], u32) {
    let mut sa = [0u8; 110];
    sa[0] = 1; // AF_UNIX
    sa[2..2 + ruta.len()].copy_from_slice(ruta);
    (sa, (2 + ruta.len() + 1) as u32)
}

/// bind de un socket AF_UNIX nuevo a `ruta`: (resultado, fd abierto).
pub(crate) fn t223_bind(ruta: &[u8]) -> (i64, i32) {
    use portix_rt::syscall as sc;
    let s = sc::sys_socket(1, 1, 0) as i32;
    if s < 0 { return (-999, -1); }
    let (sa, l) = t223_sa(ruta);
    (sc::sys_bind(s, sa.as_ptr(), l), s)
}

/// (modo, uid) de `ruta_c` (con NUL), o None si no existe.
pub(crate) fn t223_stat(ruta_c: &[u8]) -> Option<(u32, u32)> {
    let mut st = [0u8; 144];
    if portix_rt::syscall::sys_stat(ruta_c.as_ptr(), st.as_mut_ptr()) != 0 { return None; }
    Some((u32::from_le_bytes([st[24], st[25], st[26], st[27]]), u32::from_le_bytes([st[28], st[29], st[30], st[31]])))
}

pub(crate) fn t223_es_socket(ruta_c: &[u8]) -> bool {
    t223_stat(ruta_c).map(|(m, _)| m & 0o170000 == 0o140000).unwrap_or(false)
}

pub(crate) fn t223_cerrar(fd: i32) { if fd >= 0 { let _ = portix_rt::syscall::sys_close(fd); } }
