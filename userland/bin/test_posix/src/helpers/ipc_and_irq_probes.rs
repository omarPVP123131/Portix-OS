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
pub(crate) fn t175_probe_mailbox() -> u32 {
    use portix_rt::syscall as sc;
    const ROUNDS: u32 = 40;
    let (mut leaks, mut bad_sends, mut bad_mounts) = (0u32, 0u32, 0u32);
    let mut first_sample = (0i64, 0u64, 0u64, 0u64);
    for round in 0..ROUNDS {
        let v = sc::sys_fork();
        if v == 0 { loop { sc::sys_sleep(1); } }
        if v <= 0 { bad_mounts += 1; continue; }
        let data = (v as u32).to_le_bytes();
        for _ in 0..3 {
            if sc::sys_send(v as u64, 0x4977, data.as_ptr(), 4) != 0 { bad_sends += 1; }
        }
        let _ = sc::sys_kill(v as i32, 9);
        let mut st = 0i32;
        let _ = sc::sys_waitpid(v as i32, &mut st, 0);
        let mut pr = [-1i32; 2];
        if sc::sys_pipe(pr.as_mut_ptr()) != 0 { bad_mounts += 1; continue; }
        let c = sc::sys_fork();
        if c == 0 {
            let _ = sc::sys_close(pr[0]);
            if round % 2 == 1 && portix_rt::setresuid(1001, 1001, 1001).is_err() { sc::sys_exit(2); }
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
        if g != 24 { bad_mounts += 1; continue; }
        let n = u64::from_le_bytes([out[0], out[1], out[2], out[3], out[4], out[5], out[6], out[7]]);
        if n != 0 {
            leaks += 1;
            if first_sample.0 == 0 {
                let src = u64::from_le_bytes([out[8], out[9], out[10], out[11], out[12], out[13], out[14], out[15]]);
                let dst = u64::from_le_bytes([out[16], out[17], out[18], out[19], out[20], out[21], out[22], out[23]]);
                first_sample = (v, n, src, dst);
            }
        }
    }
    println!("[T4977-PROBE] {} rondas de tres mensajes sin leer y SIGKILL: rondas con fuga={} (primera: muerto={} mensajes={} src={} dst={}) send_bad={} bad_mount={}",
        ROUNDS, leaks, first_sample.0, first_sample.1, first_sample.2, first_sample.3, bad_sends, bad_mounts);
    let mut f = 0u32;
    if leaks != 0 { f |= 1; }
    if bad_sends != 0 { f |= 2; }
    if bad_mounts != 0 { f |= 4; }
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
/// [T-139, RFC-0004] Autoconcesión de teclado para las sondas de IRQ: puertos
/// 0x60/0x64 y la ruta de la IRQ 1. El llamador tiene que ser root (euid 0):
/// sin concesión explícita ni root toca el hardware, y como las concesiones no
/// se heredan en fork, cada proceso de la sonda se la pide al empezar.
pub(crate) fn grant_self_keyboard() -> bool {
    let yo = portix_rt::getpid() as u64;
    unsafe {
        portix_rt::syscall!(358u64, yo, 0u64, 0x60u64, 1u64) == 0
            && portix_rt::syscall!(358u64, yo, 0u64, 0x64u64, 1u64) == 0
            && portix_rt::syscall!(358u64, yo, 2u64, 1u64, 1u64) == 0
    }
}

pub(crate) fn t175_probe_irq() -> u32 {
    use portix_rt::syscall as sc;
    const ROUNDS: u32 = 160;
    // [T-139, RFC-0004] La sonda es root y se CONCIEDE el teclado: puertos
    // 0x60/0x64 y la IRQ 1. Sin la concesion explicita ni root toca el
    // hardware; al salir, el proceso se lleva sus concesiones.
    if !grant_self_keyboard() { return 1 << 2; }
    fn ior(port: u64) -> i64 { unsafe { portix_rt::syscall!(19u64, port) as i64 } }
    fn iow(port: u64, v: u64) -> i64 { unsafe { portix_rt::syscall!(20u64, port, v) as i64 } }
    fn register(port: u64, on: u64) -> i64 { unsafe { portix_rt::syscall!(18u64, port, on) as i64 } }
    fn reg_irq(irq: u64, pid: u64) -> i64 { unsafe { portix_rt::syscall!(16u64, irq, pid) as i64 } }
    fn inject() -> bool { iow(0x64, 0xD2) == 0 && iow(0x60, 0xAA) == 0 }
    // Vacia el buffer de salida del i8042 (con la ruta puesta nadie lo lee).
    fn drain_8042() { for _ in 0..4 { let s = ior(0x64); if s < 0 || s & 1 == 0 { break; } let _ = ior(0x60); } }
    fn drain_mailbox() -> u32 { let mut b = [0u8; 64]; let mut n = 0; while n < 64 && sc::sys_recv(b.as_mut_ptr(), 64, 1) > 0 { n += 1; } n }
    let m: u64 = 0b10;
    if sc::sys_sched_setaffinity(0, 8, &m) != 0 { return 1 << 2; }
    sc::sys_yield();
    if register(0x60, 1) != 0 || register(0x64, 1) != 0 { return 1 << 2; }
    let yo = portix_rt::getpid() as u64;
    drain_8042();
    let _ = drain_mailbox();
    if reg_irq(1, yo) != 0 { return 1 << 2; }
    let (mut leaks, mut bad_sends, mut bad_mounts, mut irqs) = (0u32, 0u32, 0u32, 0u32);
    let mut first_sample = (0i64, 0u64, 0u64, 0u64, 0u32);
    for round in 0..ROUNDS {
        let mut go = [-1i32; 2];
        if sc::sys_pipe(go.as_mut_ptr()) != 0 { bad_mounts += 1; continue; }
        let v = sc::sys_fork();
        if v == 0 {
            let _ = sc::sys_close(go[1]);
            let mut b = [0u8; 1];
            let _ = sc::sys_read(go[0], b.as_mut_ptr(), 1);
            // [T-139] La victima no hereda la concesión del padre: la suya propia.
            if !grant_self_keyboard() { sc::sys_exit(3); }
            let ok = register(0x60, 1) == 0 && register(0x64, 1) == 0 && inject();
            let steps = (round % 32) * 2000;
            let mut x = 0u64;
            for i in 0..steps { x = x.wrapping_add(i as u64); core::hint::black_box(x); }
            sc::sys_exit(if ok { 0 } else { 3 });
        }
        let _ = sc::sys_close(go[0]);
        if v <= 0 { let _ = sc::sys_close(go[1]); bad_mounts += 1; continue; }
        let data = (v as u32).to_le_bytes();
        for _ in 0..3 {
            if sc::sys_send(v as u64, 0x4978, data.as_ptr(), 4) != 0 { bad_sends += 1; }
        }
        let _ = sc::sys_write(go[1], data.as_ptr(), 1);
        let _ = sc::sys_close(go[1]);
        let mut st = 0i32;
        let _ = sc::sys_waitpid(v as i32, &mut st, 0);
        if (st >> 8) & 0xff != 0 { bad_mounts += 1; }
        drain_8042();
        irqs += drain_mailbox();
        let mut pr = [-1i32; 2];
        if sc::sys_pipe(pr.as_mut_ptr()) != 0 { bad_mounts += 1; continue; }
        let c = sc::sys_fork();
        if c == 0 {
            let _ = sc::sys_close(pr[0]);
            if round % 2 == 1 && portix_rt::setresuid(1001, 1001, 1001).is_err() { sc::sys_exit(2); }
            let (mut n, mut src, mut kind) = (0u64, 0u64, 0u64);
            for _ in 0..20 {
                let mut b = [0u8; 64];
                if sc::sys_recv(b.as_mut_ptr(), 64, 1) <= 0 { break; }
                n += 1;
                if n == 1 {
                    src = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
                    kind = u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]);
                }
            }
            let mut out = [0u8; 24];
            out[..8].copy_from_slice(&n.to_le_bytes());
            out[8..16].copy_from_slice(&src.to_le_bytes());
            out[16..].copy_from_slice(&kind.to_le_bytes());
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
        if g != 24 { bad_mounts += 1; continue; }
        let n = u64::from_le_bytes([out[0], out[1], out[2], out[3], out[4], out[5], out[6], out[7]]);
        if n != 0 {
            leaks += 1;
            if first_sample.0 == 0 {
                let src = u64::from_le_bytes([out[8], out[9], out[10], out[11], out[12], out[13], out[14], out[15]]);
                let kind = u64::from_le_bytes([out[16], out[17], out[18], out[19], out[20], out[21], out[22], out[23]]);
                first_sample = (v, n, src, kind, round);
            }
        }
    }
    // Quitar la ruta y comprobar que el driver del kernel vuelve a leer el
    // teclado: tras otra inyeccion el buffer del i8042 queda vacio.
    let r_remove = reg_irq(1, 0);
    drain_8042();
    let iny = inject();
    sc::sys_sleep(3);
    let state = ior(0x64);
    let full = state < 0 || state & 1 != 0;
    drain_8042();
    irqs += drain_mailbox();
    let _ = (register(0x60, 0), register(0x64, 0));
    println!("[T4978-PROBE] {} rondas con IRQ 1 inyectada (i8042 0xD2) mientras la victima sale en la otra CPU: rondas con fuga={} (primera: ronda={} muerto={} mensajes={} src={} tipo={:#x}) notices_irq_received={} send_bad={} bad_mount={}; quitar ruta={} inyeccion={} state_8042_after_remove={:#x}",
        ROUNDS, leaks, first_sample.4, first_sample.0, first_sample.1, first_sample.2, first_sample.3, irqs, bad_sends, bad_mounts, r_remove, iny, state);
    let mut f = 0u32;
    if leaks != 0 { f |= 1; }
    if bad_sends != 0 { f |= 2; }
    if bad_mounts != 0 || r_remove != 0 || !iny { f |= 4; }
    if full { f |= 8; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-186, RFC-0025] La IPC nativa en contexto de interrupcion (TEST 4982-4984)
// ═══════════════════════════════════════════════════════════════════════════════

fn t186_ior(port: u64) -> i64 { unsafe { portix_rt::syscall!(19u64, port) as i64 } }
fn t186_iow(port: u64, v: u64) -> i64 { unsafe { portix_rt::syscall!(20u64, port, v) as i64 } }
pub(crate) fn t186_register(port: u64, on: u64) -> i64 { unsafe { portix_rt::syscall!(18u64, port, on) as i64 } }
fn t186_reg_irq(irq: u64, pid: u64) -> i64 { unsafe { portix_rt::syscall!(16u64, irq, pid) as i64 } }
/// Mete un byte en el buffer de salida del i8042 (0xD2 + 0xAA): sube la IRQ 1.
fn t186_inject() -> bool { t186_iow(0x64, 0xD2) == 0 && t186_iow(0x60, 0xAA) == 0 }
pub(crate) fn t186_drain_8042() {
    for _ in 0..4 { let s = t186_ior(0x64); if s < 0 || s & 1 == 0 { break; } let _ = t186_ior(0x60); }
}
/// Vacia el buzon sin esperar: (mensajes, avisos de IRQ = tipo 0xFF de pid 0).
fn t186_drain_mailbox() -> (u32, u32) {
    let mut b = [0u8; 64];
    let (mut n, mut notices) = (0u32, 0u32);
    while n < 64 && portix_rt::syscall::sys_recv(b.as_mut_ptr(), 64, 1) > 0 {
        n += 1;
        let src = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
        let kind = u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]);
        if src == 0 && kind == 0xFF { notices += 1; }
    }
    (n, notices)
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
fn t186_ipc_counter(key: &str) -> Option<u64> {
    let t = portix_rt::fs::read_to_string("/proc/ipc").ok()?;
    for l in t.lines() {
        let mut it = l.split_whitespace();
        if it.next() == Some(key) { return it.next()?.parse().ok(); }
    }
    None
}

/// TEST 4982: la autocomprobacion con el buzon vacio, con 3 mensajes y lleno
/// (16); al final los 16 siguen en cola y en orden. Bits: 0 FALLO con 3, 1
/// FALLO lleno, 2 el buzon cambio, 3 sin montaje o FALLO vacio.
pub(crate) fn t186_probe_self_check() -> u32 {
    use portix_rt::syscall as sc;
    let yo = portix_rt::getpid() as u64;
    let _ = t186_drain_mailbox();
    let empty = t186_ipc_ok();
    let mut bad_sends = 0u32;
    for i in 0..3u32 {
        if sc::sys_send(yo, 0x4982, i.to_le_bytes().as_ptr(), 4) != 0 { bad_sends += 1; }
    }
    let with3 = t186_ipc_ok();
    for i in 3..16u32 {
        if sc::sys_send(yo, 0x4982, i.to_le_bytes().as_ptr(), 4) != 0 { bad_sends += 1; }
    }
    let full = t186_ipc_ok();
    let (mut n, mut bad_order) = (0u32, 0u32);
    let mut b = [0u8; 64];
    for i in 0..17u32 {
        if sc::sys_recv(b.as_mut_ptr(), 64, 1) <= 0 { break; }
        n += 1;
        let kind = u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]);
        let datum = u32::from_le_bytes([b[24], b[25], b[26], b[27]]);
        if kind != 0x4982 || datum != i { bad_order += 1; }
    }
    println!("[T4982-PROBE] autocomprobacion IPC con 0/3/16 mensajes en cola: {:?}/{:?}/{:?}; despues quedaban {} mensajes (command_bad={}) send_bad={}",
        empty, with3, full, n, bad_order, bad_sends);
    let mut f = 0u32;
    if with3 != Some(true) { f |= 1; }
    if full != Some(true) { f |= 2; }
    if n != 16 || bad_order != 0 { f |= 4; }
    if empty != Some(true) || bad_sends != 0 { f |= 8; }
    f
}

/// TEST 4983: este proceso (root) va en la CPU 1 y enruta la IRQ 1 a si
/// mismo. En cada ronda escribe «irq1_with_lock» en /proc/ipc: el nucleo
/// toma el cerrojo de la IPC, inyecta un byte en el i8042 y no lo suelta hasta
/// que la CPU 0 ha atendido la IRQ 1. Despues, tras un par de ticks, debe
/// haber un aviso en el buzon y el byte debe seguir en el i8042 (OBF del 0x64:
/// el driver del kernel no lo leyo). Bits: 0 IRQ sin aviso, 1 el kernel leyo
/// el byte, 2 sin montaje (sin segunda CPU, sin gancho o sin ruta).
pub(crate) fn t186_probe_busy_path() -> u32 {
    // [T-139] Igual que la sonda T-175: autoconcesion de teclado (0x60/0x64 + IRQ 1).
    if !grant_self_keyboard() { return 1 << 2; }
    use portix_rt::syscall as sc;
    const ROUNDS: u32 = 20;
    let m1: u64 = 0b10;
    if sc::sys_sched_setaffinity(0, 8, &m1) != 0 { return 1 << 2; }
    sc::sys_yield();
    if t186_register(0x60, 1) != 0 || t186_register(0x64, 1) != 0 { return 1 << 2; }
    let yo = portix_rt::getpid() as u64;
    t186_drain_8042();
    let _ = t186_drain_mailbox();
    if t186_reg_irq(1, yo) != 0 { return 1 << 2; }
    let (mut unnoticed, mut read_by_kernel, mut notices, mut bad_mounts) = (0u32, 0u32, 0u32, 0u32);
    let mut hook = 0i64;
    for _ in 0..ROUNDS {
        t186_drain_8042();
        let _ = t186_drain_mailbox();
        let fd = sc::sys_open(b"/proc/ipc\0".as_ptr(), 1);
        if fd < 0 { bad_mounts += 1; hook = fd as i64; continue; }
        let order = b"irq1_with_lock";
        let w = sc::sys_write(fd as i32, order.as_ptr(), order.len());
        let _ = sc::sys_close(fd as i32);
        if w != order.len() as i64 { bad_mounts += 1; hook = w as i64; continue; }
        sc::sys_sleep(2);
        let state = t186_ior(0x64);
        let obf = state >= 0 && state & 1 != 0;
        let (_, a) = t186_drain_mailbox();
        notices += a;
        if a == 0 { unnoticed += 1; }
        if !obf { read_by_kernel += 1; }
    }
    let r_remove = t186_reg_irq(1, 0);
    t186_drain_8042();
    let _ = t186_drain_mailbox();
    let _ = (t186_register(0x60, 0), t186_register(0x64, 0));
    println!("[T4983-PROBE] {} IRQ 1 (i8042) atendidas en la CPU 0 con el cerrojo de la IPC tomado en la CPU 1: without_notice={} byte_read_by_kernel={} avisos={} bad_mount={} (ultimo error del gancho {}) remove_path={}",
        ROUNDS, unnoticed, read_by_kernel, notices, bad_mounts, hook, r_remove);
    let mut f = 0u32;
    if unnoticed != 0 { f |= 1; }
    if read_by_kernel != 0 { f |= 2; }
    if bad_mounts != 0 || r_remove != 0 { f |= 4; }
    f
}

/// TEST 4984: con la IRQ 1 enrutada a este proceso (root), 32 inyecciones
/// deben dar 32 avisos sin que el contador `locks_with_wait_notice_irq`
/// de /proc/ipc suba. Despues un hijo enruta la IRQ 1 a si mismo y se bloquea
/// en SYS_RECV; tras una inyeccion debe despertar con el aviso (plazo 3 s).
/// Si no despierta, un SYS_SEND del padre lo suelta (el rescate es anterior a
/// T-190, cuando SIGKILL no despertaba a un bloqueado en SYS_RECV). Bits: 0 tomas con espera, 1 faltan
/// avisos, 2 el bloqueado no desperto, 3 sin montaje.
pub(crate) fn t186_probe_irq_lockless() -> u32 {
    // [T-139] Autoconcesion de teclado (0x60/0x64 + IRQ 1), como en busy_path.
    if !grant_self_keyboard() { return 1 << 3; }
    use portix_rt::syscall as sc;
    const ROUNDS: u32 = 32;
    if t186_register(0x60, 1) != 0 || t186_register(0x64, 1) != 0 { return 1 << 3; }
    let yo = portix_rt::getpid() as u64;
    t186_drain_8042();
    let _ = t186_drain_mailbox();
    let c0 = t186_ipc_counter("locks_with_wait_notice_irq");
    if c0.is_none() || t186_reg_irq(1, yo) != 0 { return 1 << 3; }
    let (mut notices, mut bad_mounts) = (0u32, 0u32);
    for _ in 0..ROUNDS {
        t186_drain_8042();
        if !t186_inject() { bad_mounts += 1; continue; }
        sc::sys_sleep(2);
        notices += t186_drain_mailbox().1;
    }
    t186_drain_8042();
    let c1 = t186_ipc_counter("locks_with_wait_notice_irq");
    let takes = match (c0, c1) { (Some(a), Some(b)) => b.wrapping_sub(a), _ => u64::MAX };
    // Receptor bloqueado: enruta la IRQ 1 a si mismo y espera en SYS_RECV.
    let mut pr = [-1i32; 2];
    let mut woke = false;
    let mut c_status = -1i32;
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { bad_mounts += 1; } else {
        let c = sc::sys_fork();
        if c == 0 {
            let _ = sc::sys_close(pr[0]);
            let yo_c = portix_rt::getpid() as u64;
            // [T-139] La ruta de la IRQ 1 exige la concesión: el hijo se la pide.
            if !grant_self_keyboard() { sc::sys_exit(4); }
            if t186_reg_irq(1, yo_c) != 0 { sc::sys_exit(4); }
            let _ = sc::sys_write(pr[1], b"l".as_ptr(), 1);
            let mut b = [0u8; 64];
            for _ in 0..50 {
                if sc::sys_recv(b.as_mut_ptr(), 64, 0) > 0 {
                    let kind = u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]);
                    if kind == 0xFF { sc::sys_exit(0); }
                    sc::sys_exit(6);
                }
            }
            sc::sys_exit(5);
        }
        let _ = sc::sys_close(pr[1]);
        if c <= 0 { bad_mounts += 1; } else {
            let mut l = [0u8; 1];
            let ok = sc::sys_read(pr[0], l.as_mut_ptr(), 1) == 1;
            sc::sys_sleep(5); // el hijo ya esta Blocked en SYS_RECV
            t186_drain_8042();
            if !ok || !t186_inject() { bad_mounts += 1; }
            let mut st = 0i32;
            for _ in 0..150 {
                if sc::sys_waitpid(c as i32, &mut st, 1) == c { woke = true; break; }
                sc::sys_sleep(2);
            }
            if woke { c_status = (st >> 8) & 0xff; } else {
                // Soltarlo con un mensaje (SYS_SEND despierta al bloqueado).
                let d = [0x84u8, 0x49, 0, 0];
                if sc::sys_send(c as u64, 0x4984, d.as_ptr(), 4) != 0 { let _ = sc::sys_kill(c as i32, 9); }
                let _ = sc::sys_waitpid(c as i32, &mut st, 0);
            }
        }
        let _ = sc::sys_close(pr[0]);
    }
    let r_remove = t186_reg_irq(1, 0);
    t186_drain_8042();
    let _ = t186_drain_mailbox();
    let _ = (t186_register(0x60, 0), t186_register(0x64, 0));
    println!("[T4984-PROBE] {} inyecciones con ruta de root: avisos={} sockets_with_wait_en_notice_irq={} (de {:?} a {:?}); receptor bloqueado desperto={} salida={} bad_mount={} remove_path={}",
        ROUNDS, notices, takes as i64, c0, c1, woke, c_status, bad_mounts, r_remove);
    let mut f = 0u32;
    if takes != 0 { f |= 1; }
    if notices != ROUNDS { f |= 2; }
    if !woke || c_status != 0 { f |= 4; }
    if bad_mounts != 0 || r_remove != 0 { f |= 8; }
    f
}

// ═══════════════════════════════════════════════════════════════════════════════
//  [T-191, RFC-0025] Escenarios de las TEST 4985 y 4986 (la IRQ 1 sin ruta)
// ═══════════════════════════════════════════════════════════════════════════════

pub(crate) fn t191_inject(b: u64) -> bool { t186_iow(0x64, 0xD2) == 0 && t186_iow(0x60, b) == 0 }

/// Hijo lector: abre /dev/tty y, `n` veces, avisa por `aviso` y lee (se
/// bloquea en el teclado hasta un Intro). Un read que devuelve 0 es un EOF
/// falso (no hay fin de fichero en la consola sin ^D): lo cuenta y vuelve a
/// leer. Sale con 0 si las `n` lecturas trajeron su «\n» sin ningun 0;
/// 10 + n con n EOF falsos (hasta 40); 4 sin /dev/tty, 5 lectura con error,
/// 6 sin «\n», 7 mas de 50 EOF falsos seguidos.
fn t191_reader(n: u32, notice: i32) -> ! {
    use portix_rt::syscall as sc;
    let fd = sc::sys_open(b"/dev/tty\0".as_ptr(), 0);
    if fd < 0 { sc::sys_exit(4); }
    let mut b = [0u8; 16];
    let (mut lines, mut spurious) = (0u32, 0u32);
    for _ in 0..n {
        let _ = sc::sys_write(notice, b"l".as_ptr(), 1);
        let mut in_a_row = 0u32;
        loop {
            let r = sc::sys_read(fd as i32, b.as_mut_ptr(), b.len());
            if r < 0 { sc::sys_exit(5); }
            if r == 0 {
                spurious += 1;
                in_a_row += 1;
                if in_a_row > 50 { sc::sys_exit(7); }
                continue;
            }
            if b[..r as usize].contains(&b'\n') { lines += 1; }
            break;
        }
    }
    sc::sys_exit(if lines != n { 6 } else if spurious != 0 { 10 + spurious.min(40) as i32 } else { 0 });
}

/// Espera al lector 3 s. Si no termina, lo suelta con más Intro (desde T-190
/// también lo haría SIGKILL; el Intro mantiene la prueba independiente). Devuelve (ended_only, salida, rescates).
fn t191_wait_reader(c: i64) -> (bool, i32, u32) {
    use portix_rt::syscall as sc;
    let mut st = 0i32;
    for _ in 0..150 {
        if sc::sys_waitpid(c as i32, &mut st, 1) == c { return (true, (st >> 8) & 0xff, 0); }
        sc::sys_sleep(2);
    }
    let mut rescues = 0u32;
    for _ in 0..32 {
        t186_drain_8042();
        let _ = t191_inject(0x1C);
        rescues += 1;
        sc::sys_sleep(5);
        if sc::sys_waitpid(c as i32, &mut st, 1) == c { return (false, (st >> 8) & 0xff, rescues); }
    }
    let _ = sc::sys_kill(c as i32, 9);
    let _ = sc::sys_waitpid(c as i32, &mut st, 0);
    (false, -1, rescues)
}

/// TEST 4985: 8 Intro por el i8042, cada uno con el lector ya bloqueado en
/// /dev/tty; `locks_with_wait_notice_irq` no debe subir y ningun read
/// del lector debe dar 0. Bits: 0 tomas con espera, 1 el lector no leyo sus
/// 8 lineas solo o hubo EOF falsos, 2 sin montaje.
pub(crate) fn t191_probe_lockless() -> u32 {
    use portix_rt::syscall as sc;
    const KEYS: u32 = 8;
    // [T-139] La inyeccion por el i8042 exige la concesión de los puertos.
    if !grant_self_keyboard() { return 1 << 2; }
    if t186_register(0x60, 1) != 0 || t186_register(0x64, 1) != 0 { return 1 << 2; }
    t186_drain_8042();
    let c0 = t186_ipc_counter("locks_with_wait_notice_irq");
    let mut pr = [-1i32; 2];
    if c0.is_none() || sc::sys_pipe(pr.as_mut_ptr()) != 0 { return 1 << 2; }
    let c = sc::sys_fork();
    if c == 0 { let _ = sc::sys_close(pr[0]); t191_reader(KEYS, pr[1]); }
    let _ = sc::sys_close(pr[1]);
    if c <= 0 { let _ = sc::sys_close(pr[0]); return 1 << 2; }
    let mut bad_mounts = 0u32;
    for _ in 0..KEYS {
        let mut l = [0u8; 1];
        if sc::sys_read(pr[0], l.as_mut_ptr(), 1) != 1 { break; } // el lector ya salio: lo dice su salida
        sc::sys_sleep(5); // el lector ya esta bloqueado en el teclado
        t186_drain_8042();
        if !t191_inject(0x1C) { bad_mounts += 1; }
    }
    let (only, output, rescues) = t191_wait_reader(c);
    let _ = sc::sys_close(pr[0]);
    t186_drain_8042();
    let c1 = t186_ipc_counter("locks_with_wait_notice_irq");
    let _ = (t186_register(0x60, 0), t186_register(0x64, 0));
    let takes = match (c0, c1) { (Some(a), Some(b)) => b.wrapping_sub(a), _ => u64::MAX };
    println!("[T4985-PROBE] {} Intro (i8042, sin ruta) con el lector bloqueado en /dev/tty: sockets_with_wait_en_notice_irq={} (de {:?} a {:?}); lector ended_only={} salida={} rescates={} bad_mount={}",
        KEYS, takes as i64, c0, c1, only, output, rescues, bad_mounts);
    let mut f = 0u32;
    if takes != 0 { f |= 1; }
    if !only || output != 0 { f |= 2; }
    if bad_mounts != 0 { f |= 4; }
    f
}

/// TEST 4986: este proceso (CPU 1) escribe 4 veces «irq1_with_table» en
/// /proc/ipc con el lector ya bloqueado en /dev/tty. Bits: 0 el gancho no vio
/// terminar la IRQ con la tabla ocupada, 1 el lector no desperto solo, 2
/// `wakeups_keyboard_deferred` no subio, 3 sin montaje. No se exigen 4
/// aplazados: con la CPU 0 sin otro proceso listo, el lector espera en `hlt`
/// y quita y pone su registro en cada tick; un Intro que cae en ese hueco no
/// tiene a quien despertar y el lector lo ve al volver del `hlt`.
pub(crate) fn t191_probe_busy_table() -> u32 {
    use portix_rt::syscall as sc;
    const ROUNDS: u32 = 4;
    let m1: u64 = 0b10;
    if sc::sys_sched_setaffinity(0, 8, &m1) != 0 { return 1 << 3; }
    sc::sys_yield();
    // [T-139] La inyeccion por el i8042 exige la concesión de los puertos.
    if !grant_self_keyboard() { return 1 << 3; }
    if t186_register(0x60, 1) != 0 || t186_register(0x64, 1) != 0 { return 1 << 3; }
    t186_drain_8042();
    let a0 = t186_ipc_counter("wakeups_keyboard_deferred");
    let mut pr = [-1i32; 2];
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 { return 1 << 3; }
    let c = sc::sys_fork();
    if c == 0 {
        let m0: u64 = 0b01; // el lector, en la CPU 0 (la de la IRQ 1)
        let _ = sc::sys_sched_setaffinity(0, 8, &m0);
        sc::sys_yield();
        let _ = sc::sys_close(pr[0]);
        t191_reader(ROUNDS, pr[1]);
    }
    let _ = sc::sys_close(pr[1]);
    if c <= 0 { let _ = sc::sys_close(pr[0]); return 1 << 3; }
    let (mut unfinished, mut bad_mounts) = (0u32, 0u32);
    let mut hook = 0i64;
    for _ in 0..ROUNDS {
        let mut l = [0u8; 1];
        if sc::sys_read(pr[0], l.as_mut_ptr(), 1) != 1 { break; } // el lector ya salio: lo dice su salida
        sc::sys_sleep(10); // el lector ya esta bloqueado en el teclado
        t186_drain_8042();
        let fd = sc::sys_open(b"/proc/ipc\0".as_ptr(), 1);
        if fd < 0 { bad_mounts += 1; hook = fd as i64; continue; }
        let order = b"irq1_with_table";
        let w = sc::sys_write(fd as i32, order.as_ptr(), order.len());
        let _ = sc::sys_close(fd as i32);
        if w == -62 { unfinished += 1; hook = w as i64; }
        else if w != order.len() as i64 { bad_mounts += 1; hook = w as i64; }
    }
    let (only, output, rescues) = t191_wait_reader(c);
    let _ = sc::sys_close(pr[0]);
    t186_drain_8042();
    let a1 = t186_ipc_counter("wakeups_keyboard_deferred");
    let _ = (t186_register(0x60, 0), t186_register(0x64, 0));
    let deferred = match (a0, a1) { (Some(a), Some(b)) => b.wrapping_sub(a) as i64, _ => -1 };
    println!("[T4986-PROBE] {} Intro (i8042, sin ruta) con la tabla de procesos tomada en la CPU 1: irq_without_finish={} wakeups_deferred={} (de {:?} a {:?}); lector ended_only={} salida={} rescates={} bad_mount={} (ultimo error del gancho {})",
        ROUNDS, unfinished, deferred, a0, a1, only, output, rescues, bad_mounts, hook);
    let mut f = 0u32;
    if unfinished != 0 { f |= 1; }
    if !only || output != 0 { f |= 2; }
    if deferred < 1 { f |= 4; }
    if bad_mounts != 0 { f |= 8; }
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
pub(crate) fn t174_probe_watchdog() -> u32 {
    use portix_rt::syscall as sc;
    // El planificador de la otra CPU toma la tabla una vez por tick: lo que
    // cuenta es el tiempo, no el número de llamadas (5000 rondas son ~20
    // ticks y el núcleo viejo falló una vez; 15000 rondas, 57 ticks, ninguna).
    const TICKS: u64 = 500;
    const TEST_T221: u64 = 4979;
    let mark: u64 = 0x4979_7777;
    let dir = &mark as *const u64 as usize;
    let dir_cond = t174_probe_watchdog as usize;
    let mut block_pipe = [-1i32; 2];
    if sc::sys_pipe(block_pipe.as_mut_ptr()) != 0 { return 1 << 3; }
    let victim = sc::sys_fork();
    if victim == 0 {
        let _ = sc::sys_close(block_pipe[1]);
        let mut b = [0u8; 1];
        loop { if sc::sys_read(block_pipe[0], b.as_mut_ptr(), 1) <= 0 { sc::sys_exit(0); } }
    }
    let _ = sc::sys_close(block_pipe[0]);
    if victim <= 0 { return 1 << 3; }
    t221_step(TEST_T221, 1, victim);
    let mut load = [0i64; 12];
    for (i, c) in load.iter_mut().enumerate() {
        let h = sc::sys_fork();
        if h == 0 {
            if i < 4 { loop { core::hint::spin_loop(); } }
            loop { sc::sys_sleep(1); }
        }
        *c = h;
        t221_write(4 + i, h as u64);
        t221_step(0, 2, h);
    }
    // Condición de una cláusula: n=1, g2=0, (reg 0 = rax, op 0 = igual, 0x4979).
    let mut spec = [0u8; 72];
    spec[0..4].copy_from_slice(&1u32.to_le_bytes());
    spec[16..24].copy_from_slice(&0x4979u64.to_le_bytes());
    // [eagain, vacios, otros] y el primer resultado raro de cada llamada.
    let (mut eagain, mut empties, mut others) = (0u32, 0u32, 0u32);
    let mut per_call = [0u32; 6];
    let mut first = (0usize, 0i64);
    let t0 = sc::sys_uptime();
    let mut rounds = 0u32;
    while sc::sys_uptime().wrapping_sub(t0) < TICKS {
        rounds += 1;
        t221_step(0, 3, rounds as i64);
        let mut wp = [0u8; 41];
        let r = [
            sc::sys_ptrace(sc::PTRACE_SETWATCHPOINT, victim, dir, 3 | (1 << 8)),
            sc::sys_ptrace(sc::PTRACE_GETWATCHPOINTS, victim, 0, wp.as_mut_ptr() as usize),
            sc::sys_ptrace(sc::PTRACE_SETBPCONDN, victim, dir_cond, spec.as_ptr() as usize),
            sc::sys_ptrace(sc::PTRACE_SETBPCIGNORE, victim, dir_cond, 5),
            sc::sys_ptrace(sc::PTRACE_CLEARBPCOND, victim, dir_cond, 0),
            sc::sys_ptrace(sc::PTRACE_CLEARWATCHPOINTS, victim, 0, 0),
        ];
        let wp_dir = u64::from_ne_bytes([wp[1], wp[2], wp[3], wp[4], wp[5], wp[6], wp[7], wp[8]]);
        for (k, &v) in r.iter().enumerate() {
            // Consecuencias, no fallos propios: sin el punto puesto, un
            // GETWATCHPOINTS vacío es la verdad; sin la condición puesta,
            // SETBPCIGNORE y CLEARBPCOND dan ENOENT con razón.
            if k == 1 && r[0] != 0 { continue; }
            if (k == 3 || k == 4) && r[2] != 0 && v == -2 { continue; }
            let good = match k {
                1 => v == 1 && wp[0] == 1 && wp_dir == dir as u64,
                _ => v == 0,
            };
            if good { continue; }
            per_call[k] += 1;
            if v == -11 { eagain += 1; }
            else if k == 1 && v == 0 { empties += 1; }
            else { others += 1; }
            if first.1 == 0 { first = (k, if v != 0 { v } else { i64::MIN }); }
        }
    }
    let ticks = sc::sys_uptime().wrapping_sub(t0);
    for &c in load.iter() {
        if c > 0 {
            t221_step(0, 4, c);
            let _ = sc::sys_kill(c as i32, 9);
            let mut st = 0i32;
            let w = sc::sys_waitpid(c as i32, &mut st, 0);
            t221_step(0, 5, w);
        }
    }
    let _ = sc::sys_close(block_pipe[1]);
    let mut st = 0i32;
    t221_step(0, 6, victim);
    let w = sc::sys_waitpid(victim as i32, &mut st, 0);
    t221_step(0, 7, w);
    println!("[T4979-PROBE] {} rondas de vigilancia y condiciones en {} ticks con la otra CPU girando sobre la tabla: EAGAIN={} empty_false={} otros={} por llamada [set_wp, get_wp, set_cond, ignore, clear_cond, clear_wp]={:?} (primero: llamada={} r={}) carga={:?}",
        rounds, ticks, eagain, empties, others, per_call, first.0, first.1, load);
    let mut f = 0u32;
    if eagain != 0 { f |= 1; }
    if empties != 0 { f |= 2; }
    if others != 0 { f |= 4; }
    if load.iter().any(|&c| c <= 0) { f |= 8; }
    f
}

// ── T-223 y T-188: bind como Linux (TEST 5014 a 5016) ─────────────────────

/// sockaddr_un con `ruta` (sin NUL) y su longitud con el NUL.
pub(crate) fn t223_sa(path: &[u8]) -> ([u8; 110], u32) {
    let mut sa = [0u8; 110];
    sa[0] = 1; // AF_UNIX
    sa[2..2 + path.len()].copy_from_slice(path);
    (sa, (2 + path.len() + 1) as u32)
}

/// bind de un socket AF_UNIX nuevo a `ruta`: (resultado, fd abierto).
pub(crate) fn t223_bind(path: &[u8]) -> (i64, i32) {
    use portix_rt::syscall as sc;
    let s = sc::sys_socket(1, 1, 0) as i32;
    if s < 0 { return (-999, -1); }
    let (sa, l) = t223_sa(path);
    (sc::sys_bind(s, sa.as_ptr(), l), s)
}

/// (modo, uid) de `ruta_c` (con NUL), o None si no existe.
pub(crate) fn t223_stat(path_c: &[u8]) -> Option<(u32, u32)> {
    let mut st = [0u8; 144];
    if portix_rt::syscall::sys_stat(path_c.as_ptr(), st.as_mut_ptr()) != 0 { return None; }
    Some((u32::from_le_bytes([st[24], st[25], st[26], st[27]]), u32::from_le_bytes([st[28], st[29], st[30], st[31]])))
}

pub(crate) fn t223_es_socket(path_c: &[u8]) -> bool {
    t223_stat(path_c).map(|(m, _)| m & 0o170000 == 0o140000).unwrap_or(false)
}

pub(crate) fn t223_close(fd: i32) { if fd >= 0 { let _ = portix_rt::syscall::sys_close(fd); } }
