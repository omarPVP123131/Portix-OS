//! `ptrace`: trazado y depuración de otro proceso.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub const PTRACE_TRACEME: i64 = 0;
pub const PTRACE_PEEKTEXT: i64 = 1;
pub const PTRACE_PEEKDATA: i64 = 2;
pub const PTRACE_POKETEXT: i64 = 4;
pub const PTRACE_POKEDATA: i64 = 5;
pub const PTRACE_CONT: i64 = 7;
pub const PTRACE_KILL: i64 = 8;
pub const PTRACE_SINGLESTEP: i64 = 9;
pub const PTRACE_GETREGS: i64 = 12;
pub const PTRACE_SETREGS: i64 = 13;
pub const PTRACE_ATTACH: i64 = 16;
pub const PTRACE_DETACH: i64 = 17;
// [CICLO v6.x] Extensiones de Portix: puntos de vigilancia por hardware.
// data = código de longitud DR7 (bits 0-7) | código de acceso (bits 8-15).
pub const PTRACE_SETWATCHPOINT: i64 = 0x50;
pub const PTRACE_CLEARWATCHPOINTS: i64 = 0x51;
pub const PTRACE_GETWATCHPOINTS: i64 = 0x52;
// [CICLO v6.x] Breakpoints condicionales: `addr` es la dirección del punto de
// parada y `data` un puntero a la especificación (registro, operador, valor).
pub const PTRACE_SETBPCOND: i64 = 0x53;
pub const PTRACE_GETBPCOND: i64 = 0x54;
pub const PTRACE_CLEARBPCOND: i64 = 0x55;
/// `ignore N` sobre una condición ya definida (`addr` = punto de parada, `data` = N).
pub const PTRACE_SETBPCIGNORE: i64 = 0x56;
/// Condición de DOS cláusulas (conjunción). La especificación son 40 bytes:
/// `n` (u32, 1..2) + dos cláusulas de 16 bytes (`reg` u32, `op` u32, `value` u64).
pub const PTRACE_SETBPCOND2: i64 = 0x57;
/// Lenguaje completo de condiciones: hasta cuatro cláusulas en dos grupos
/// (Y dentro del grupo, O entre grupos). Especificación de 72 bytes: `n` (u32),
/// `g2` (u32), y cuatro cláusulas de 16 bytes (`reg` u32, `op` u32, `value` u64).
pub const PTRACE_SETBPCONDN: i64 = 0x58;
/// [FRENTE C] Información de la última parada por #DB: 40 bytes
/// (DR6 u64, ranura u8 + 7 de relleno, dirección vigilada u64, código de
/// longitud u8 + 7 de relleno, RIP de la parada u64).
pub const PTRACE_GETTRAPINFO: i64 = 0x59;

pub(super) fn sys_ptrace(request: i64, pid: i64, addr: usize, data: usize) -> i64 {
    let cur_pid = process::current_pid();
    // [CICLO v6.x] Cualquier operación de depuración dirigida a OTRO proceso
    // convierte al llamador en trazador activo: desde ese momento el objetivo
    // se detiene en los traps y la parada se entrega por `waitpid`. Sin esta
    // marca, `PTRACE_TRACEME` por sí solo dejaría colgado a cualquier proceso
    // que sólo verifique el ABI (es lo que hacía la suite POSIX: el proceso se
    // declaraba trazable, disparaba un trap y nadie lo reanudaba).
    //
    // [T-159, RFC-0025] Antes de tocar a OTRO proceso se comprueba el permiso
    // (`process_access`: root, un descendiente propio con las mismas
    // credenciales o quien lo autorizó con PR_SET_PTRACER). Antes se marcaba
    // al trazador y se operaba sobre cualquier pid, también uno de root.
    if request != PTRACE_TRACEME && pid > 0 && pid as u64 != cur_pid {
        if let Err(e) = process_access::check(pid as u64, process_access::Mode::Trace) {
            return e;
        }
        process::mark_tracer_engaged(pid as u64);
    }
    match request {
        // [T-159] Como Linux: el trazador es el padre real, una sola vez (ya
        // trazado por un proceso vivo, EPERM), y un proceso con privilegios no
        // se entrega a un padre sin ellos (`cap_ptrace_traceme`). Sin padre vivo
        // no hay a quién entregar las paradas: EPERM.
        PTRACE_TRACEME => {
            let Some(proc) = process::current_process() else { return -1 };
            let alive_one = |pid: u64| pid != 0 && matches!(process::process_by_pid(pid),
                Some(p) if p.state != process::ProcessState::Dead && p.state != process::ProcessState::Zombie);
            if proc.ptrace_traced && alive_one(proc.ptrace_tracer) { return -1; }
            let ppid = proc.ppid;
            if !alive_one(ppid) { return -1; }
            let privileged = proc.uid == 0 || proc.euid == 0 || proc.suid == 0;
            let root_parent = process::process_by_pid(ppid).map(|p| p.euid == 0).unwrap_or(false);
            if privileged && !root_parent { return -1; }
            proc.ptrace_traced = true;
            proc.ptrace_tracer = ppid;
            0
        }
        PTRACE_ATTACH => {
            if pid <= 0 || pid as u64 == cur_pid {
                return -22; // -EINVAL
            }
            if process::set_process_traced(pid as u64, cur_pid) {
                0
            } else {
                -3 // -ESRCH
            }
        }
        PTRACE_DETACH => {
            if pid <= 0 { return -22; }
            if process::set_process_traced(pid as u64, 0) {
                // Un proceso detenido no puede quedarse colgado al soltarlo:
                // se limpia TF y se reanuda, como exige la semántica de ptrace.
                let _ = process::cont_process(pid as u64, false);
                0
            } else {
                -3 // -ESRCH
            }
        }
        // [CICLO v6.x] PEEK/POKE operan sobre el espacio de direcciones del
        // PROCESO OBJETIVO (antes leían el del llamador, lo que impedía
        // depurar de verdad). La escritura atraviesa el bit de sólo lectura
        // del PTE: es la semántica que necesita un depurador para instalar
        // puntos de parada en la página de código.
        PTRACE_PEEKTEXT | PTRACE_PEEKDATA => {
            if addr == 0 { return -14; }
            let target_cr3 = if pid == 0 {
                process::current_process().map(|p| p.cr3)
            } else {
                process::get_process_cr3(pid as u64)
            };
            let Some(cr3) = target_cr3 else { return -3; }; // -ESRCH
            let mut bytes = [0u8; 8];
            if paging::read_remote(cr3, addr, &mut bytes) {
                if data != 0 {
                    // Convención depurador: con puntero de salida, el valor
                    // viaja por `data` y el retorno sólo indica éxito (0) o
                    // error, evitando ambigüedad con valores negativos.
                    if paging::copy_to_user(data, &bytes).is_ok() { 0 } else { -14 }
                } else {
                    i64::from_ne_bytes(bytes)
                }
            } else {
                -14 // -EFAULT
            }
        }
        PTRACE_POKETEXT | PTRACE_POKEDATA => {
            if addr == 0 { return -14; }
            let target_cr3 = if pid == 0 {
                process::current_process().map(|p| p.cr3)
            } else {
                process::get_process_cr3(pid as u64)
            };
            let Some(cr3) = target_cr3 else { return -3; };
            let bytes = (data as u64).to_ne_bytes();
            // [T-160, RFC-0025] En una copia privada del objetivo (FOLL_FORCE).
            if paging::escribir_forzado(cr3, addr, &bytes) { 0 } else { -14 }
        }
        // [CICLO v6.x] Vigilancia por hardware (DR0-DR3): el proceso objetivo
        // queda armado y el kernel carga los registros en cada cambio de
        // contexto. `pid == 0` designa al propio invocador.
        PTRACE_SETBPCOND => {
            // Especificación de la condición: reg (u32) | op (u32) | valor (u64)
            let mut spec = [0u8; 16];
            if data == 0 || paging::copy_from_user(&mut spec, data, 16).is_err() {
                return -14; // -EFAULT
            }
            let reg = u32::from_le_bytes([spec[0], spec[1], spec[2], spec[3]]) as u8;
            let op = u32::from_le_bytes([spec[4], spec[5], spec[6], spec[7]]) as u8;
            let value = u64::from_le_bytes([spec[8], spec[9], spec[10], spec[11], spec[12], spec[13], spec[14], spec[15]]);
            process::set_bp_cond(pid as u64, addr as u64, reg, op, value)
        }
        PTRACE_SETBPCOND2 => {
            let mut spec = [0u8; 40];
            if data == 0 || paging::copy_from_user(&mut spec, data, 40).is_err() {
                return -14; // -EFAULT
            }
            let u32at = |o: usize| u32::from_le_bytes([spec[o], spec[o + 1], spec[o + 2], spec[o + 3]]) as u8;
            let u64at = |o: usize| u64::from_le_bytes([spec[o], spec[o + 1], spec[o + 2], spec[o + 3], spec[o + 4], spec[o + 5], spec[o + 6], spec[o + 7]]);
            // El layout debe coincidir byte a byte con `portix_rt::BpCond2`
            // (repr(C)): n(0), _pad(4), reg(8), op(12), value(16), reg2(24), op2(28),
            // value2(32). Un desajuste aquí produce condiciones con registros y
            // valores equivocados, que es un fallo silencioso: se evaluaba `rax`
            // con una constante basura en lugar de `rdi` con la del programa.
            process::set_bp_cond2(
                pid as u64, addr as u64,
                u32at(8), u32at(12), u64at(16),
                u32at(24), u32at(28), u64at(32),
            )
        }
        PTRACE_SETBPCONDN => {
            let mut spec = [0u8; 72];
            if data == 0 || paging::copy_from_user(&mut spec, data, 72).is_err() {
                return -14; // -EFAULT
            }
            let u32at = |o: usize| u32::from_le_bytes([spec[o], spec[o + 1], spec[o + 2], spec[o + 3]]) as u8;
            let u64at = |o: usize| u64::from_le_bytes([spec[o], spec[o + 1], spec[o + 2], spec[o + 3], spec[o + 4], spec[o + 5], spec[o + 6], spec[o + 7]]);
            let n = u32at(0);
            let g2 = u32at(4);
            let mut cl = [(0u8, 0u8, 0u64); 4];
            for c in 0..4usize {
                let base = 8 + c * 16;
                cl[c] = (u32at(base), u32at(base + 4), u64at(base + 8));
            }
            process::set_bp_condn(pid as u64, addr as u64, n, g2, &cl)
        }
        PTRACE_SETBPCIGNORE => {
            let n = (data & 0xFFFF_FFFF) as u32;
            process::set_bp_cond_ignore(pid as u64, addr as u64, n)
        }
        PTRACE_GETBPCOND => {
            let (hits, skips, ignore, n, g2, cl) = match process::bp_cond_stats(pid as u64, addr as u64) {
                Some(v) => v,
                None => return -2, // -ENOENT
            };
            // Estado de 80 bytes: contadores, forma de la condición y sus cuatro
            // cláusulas. El layout coincide con `portix_rt::BpCondStat` (repr(C)).
            let mut out = [0u8; 80];
            out[0..4].copy_from_slice(&hits.to_le_bytes());
            out[4..8].copy_from_slice(&skips.to_le_bytes());
            out[8..12].copy_from_slice(&ignore.to_le_bytes());
            out[12] = n;
            out[13] = g2;
            for c in 0..4usize {
                let base = 16 + c * 16;
                out[base..base + 4].copy_from_slice(&(cl[c].0 as u32).to_le_bytes());
                out[base + 4..base + 8].copy_from_slice(&(cl[c].1 as u32).to_le_bytes());
                out[base + 8..base + 16].copy_from_slice(&cl[c].2.to_le_bytes());
            }
            if paging::copy_to_user(data, &out).is_err() {
                return -14;
            }
            0
        }
        PTRACE_CLEARBPCOND => process::clear_bp_cond(pid as u64, addr as u64),
        PTRACE_SETWATCHPOINT => {
            let target = if pid <= 0 { cur_pid } else { pid as u64 };
            let len_code = (data & 0xFF) as u8;
            let rw = ((data >> 8) & 0xFF) as u8;
            process::set_watchpoint(target, addr as u64, len_code, rw)
        }
        PTRACE_GETTRAPINFO => {
            let target = if pid <= 0 { cur_pid } else { pid as u64 };
            if data == 0 || !verify_user_buffer(data, 40) { return -14; }
            let Some((dr6, slot, vaddr, lcode, rip)) = process::trap_info(target) else { return -3 };
            let mut buf = alloc::vec::Vec::with_capacity(40);
            buf.extend_from_slice(&dr6.to_ne_bytes());
            buf.extend_from_slice(&(slot as u64).to_ne_bytes());
            buf.extend_from_slice(&vaddr.to_ne_bytes());
            buf.extend_from_slice(&(lcode as u64).to_ne_bytes());
            buf.extend_from_slice(&rip.to_ne_bytes());
            let _ = paging::copy_to_user(data, &buf);
            if slot == 0xFF { 0 } else { 1 }
        }
        PTRACE_CLEARWATCHPOINTS => {
            let target = if pid <= 0 { cur_pid } else { pid as u64 };
            if process::clear_watchpoints(target) { 0 } else { -3 }
        }
        PTRACE_GETWATCHPOINTS => {
            let target = if pid <= 0 { cur_pid } else { pid as u64 };
            let (mut n, mut addrs, mut lens, mut rws) = process::get_watchpoints(target);
            // Si el objetivo es el proceso que está en el CPU, la respuesta se
            // lee de los registros de depuración REALES (DR0-DR3/DR7), no de las
            // estructuras del kernel: el depurador comprueba así el hardware.
            if target == cur_pid {
                let snap = crate::arch::debug_regs::snapshot();
                let d = [snap.0, snap.1, snap.2, snap.3];
                let dr7 = snap.5;
                let (mut cnt, mut a2, mut l2, mut r2) = (0usize, [0u64; 4], [0u8; 4], [0u8; 4]);
                for i in 0..4 {
                    if (dr7 >> (2 * i)) & 1 == 1 {
                        a2[cnt] = d[i];
                        r2[cnt] = ((dr7 >> (16 + 4 * i)) & 3) as u8;
                        l2[cnt] = ((dr7 >> (18 + 4 * i)) & 3) as u8;
                        cnt += 1;
                    }
                }
                n = cnt; addrs = a2; lens = l2; rws = r2;
            }
            if data == 0 || !verify_user_buffer(data, 1 + 4 * 8 + 4 + 4) { return -14; }
            let mut buf = alloc::vec::Vec::new();
            buf.push(n as u8);
            for i in 0..4 { buf.extend_from_slice(&addrs[i].to_ne_bytes()); }
            for i in 0..4 { buf.push(lens[i]); }
            for i in 0..4 { buf.push(rws[i]); }
            let _ = paging::copy_to_user(data, &buf);
            n as i64
        }
        // [CICLO v6.x] Reanudación real: el proceso detenido vuelve a ser
        // planificable y su contexto (guardado en el kernel stack) se restaura
        // en el siguiente cambio de contexto.
        PTRACE_CONT => {
            if pid <= 0 { return -22; }
            if process::cont_process(pid as u64, false) { 0 } else { -3 }
        }
        PTRACE_KILL => {
            if pid <= 0 { return -22; }
            // [T-162] Ya pasó la regla de ptrace: SIGKILL sin la de kill.
            match process::kill_matching(pid, 9, 0) { Ok(_) => 0, Err(e) => e as i64 }
        }
        // [CICLO v6.x] Paso a paso real: la bandera TF del frame de retorno
        // hace que el procesador entregue #DB tras UNA instrucción, lo que
        // detiene otra vez al objetivo y notifica al trazador.
        PTRACE_SINGLESTEP => {
            if pid <= 0 { return -22; }
            if process::cont_process(pid as u64, true) { 0 } else { -3 }
        }
        PTRACE_GETREGS => {
            if data == 0 || !verify_user_buffer(data, core::mem::size_of::<process::UserRegs>()) {
                return -14;
            }
            let target_pid = if pid == 0 { cur_pid } else { pid as u64 };
            if let Some(regs) = process::get_process_regs(target_pid) {
                let bytes = crate::mem::plain::as_bytes(&regs);
                if paging::copy_to_user(data, bytes).is_ok() {
                    0
                } else {
                    -14
                }
            } else {
                -3 // -ESRCH
            }
        }
        PTRACE_SETREGS => {
            if data == 0 || !verify_user_buffer(data, core::mem::size_of::<process::UserRegs>()) {
                return -14;
            }
            let target_pid = if pid == 0 { cur_pid } else { pid as u64 };
            let mut regs = process::UserRegs::default();
            let bytes = crate::mem::plain::as_bytes_mut(&mut regs);
            if paging::copy_from_user(bytes, data, core::mem::size_of::<process::UserRegs>()).is_ok() {
                if process::set_process_regs(target_pid, &regs) {
                    0
                } else {
                    -3
                }
            } else {
                -14
            }
        }
        _ => -22, // -EINVAL
    }
}
