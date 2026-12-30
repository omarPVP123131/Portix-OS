//! Sondas de puntos de vigilancia por hardware (4056-4058): ranuras DR,
//! armado con DR7 y DR6 por PTRACE_GETTRAPINFO.
//!
//! Separado de `pty_watchpoint_and_shell_probes.rs` sin cambios en el
//! código (tope de 800 líneas por fichero que vigila code_order).

use crate::*;

/// Variables vigiladas de 4056-4058: una palabra de 8 bytes cada una, alineada.
#[repr(C, align(64))]
struct WatchedWords([u64; 6]);

static mut WATCHED: WatchedWords = WatchedWords([0; 6]);
static SIGTRAP_COUNT: AtomicU64 = AtomicU64::new(0);
const SIGTRAP: i32 = 5;
const ENOSPC: i64 = -28;
const DR7_LEN_8: u8 = 2;

extern "C" fn count_sigtrap(signal: u64) {
    if signal == SIGTRAP as u64 {
        SIGTRAP_COUNT.fetch_add(1, Ordering::SeqCst);
    }
}

fn watched_addr(index: usize) -> usize {
    // SAFETY: solo se calcula la direccion de un elemento del arreglo estatico.
    unsafe { core::ptr::addr_of_mut!(WATCHED.0[index]) as usize }
}

fn watched_read(index: usize) -> u64 {
    // SAFETY: lectura de un u64 alineado del arreglo estatico.
    unsafe { core::ptr::read_volatile(watched_addr(index) as *const u64) }
}

fn watched_write(index: usize, value: u64) {
    // SAFETY: escritura de un u64 alineado del arreglo estatico.
    unsafe { core::ptr::write_volatile(watched_addr(index) as *mut u64, value) }
}

fn set_watch(index: usize, access: u64) -> i64 {
    use portix_rt::syscall as sc;
    sc::sys_ptrace(sc::PTRACE_SETWATCHPOINT, 0, watched_addr(index), sc::watch_cfg(8, access))
}

fn clear_watches() -> i64 {
    use portix_rt::syscall as sc;
    sc::sys_ptrace(sc::PTRACE_CLEARWATCHPOINTS, 0, 0, 0)
}

/// TEST 4056 (en un hijo): ranuras DR0-DR3, -ENOSPC y lectura de los registros.
pub(crate) fn watchpoint_slots_probe() -> u32 {
    use portix_rt::syscall as sc;
    let mut failures = 0u32;
    for index in 0..4 {
        if set_watch(index, sc::DR7_RW_WRITE) != index as i64 { failures |= 1; }
    }
    if set_watch(4, sc::DR7_RW_WRITE) != ENOSPC { failures |= 1 << 1; }
    // Formato: n, 4 direcciones de 8 bytes, 4 codigos de longitud y 4 de acceso.
    let mut report = [0u8; 41];
    let count = sc::sys_ptrace(sc::PTRACE_GETWATCHPOINTS, 0, 0, report.as_mut_ptr() as usize);
    if count != 4 || report[0] != 4 { failures |= 1 << 2; }
    for index in 0..4 {
        let mut word = [0u8; 8];
        word.copy_from_slice(&report[1 + 8 * index..9 + 8 * index]);
        if u64::from_ne_bytes(word) != watched_addr(index) as u64 { failures |= 1 << 3; }
        if report[33 + index] != DR7_LEN_8 || report[37 + index] != sc::DR7_RW_WRITE as u8 { failures |= 1 << 4; }
    }
    if clear_watches() != 0 { failures |= 1 << 5; }
    if sc::sys_ptrace(sc::PTRACE_GETWATCHPOINTS, 0, 0, report.as_mut_ptr() as usize) != 0 { failures |= 1 << 6; }
    failures
}

/// TEST 4057 (en un hijo): armado de DR7 y condicion de acceso.
pub(crate) fn watchpoint_arming_probe() -> u32 {
    use portix_rt::syscall as sc;
    if portix_rt::install_handler(SIGTRAP, count_sigtrap).is_err() { return 1; }
    let mut failures = 0u32;
    if set_watch(0, sc::DR7_RW_WRITE) != 0 { return 1 << 1; }
    let _ = watched_read(0);
    if SIGTRAP_COUNT.load(Ordering::SeqCst) != 0 { failures |= 1 << 2; }
    watched_write(0, 0xA1);
    if SIGTRAP_COUNT.load(Ordering::SeqCst) != 1 { failures |= 1 << 3; }
    watched_write(0, 0xA2);
    if SIGTRAP_COUNT.load(Ordering::SeqCst) != 2 { failures |= 1 << 4; }
    watched_write(1, 0xB1);
    if SIGTRAP_COUNT.load(Ordering::SeqCst) != 2 { failures |= 1 << 5; }
    if clear_watches() != 0 { failures |= 1 << 6; }
    watched_write(0, 0xA3);
    if SIGTRAP_COUNT.load(Ordering::SeqCst) != 2 { failures |= 1 << 6; }
    if set_watch(2, sc::DR7_RW_RW) != 0 { failures |= 1 << 1; }
    let _ = watched_read(2);
    if SIGTRAP_COUNT.load(Ordering::SeqCst) != 3 { failures |= 1 << 7; }
    let _ = clear_watches();
    failures
}

/// TEST 4058 (en un hijo): DR6 de la trampa por PTRACE_GETTRAPINFO.
/// [T-277] La secuencia ranura 1 → ranura 0 → ranura 1 se repite en tres
/// fases: hueco vacío entre la primera y la segunda escritura (fiel a la
/// original), con sched_yield (fuerza replanificación y recarga de DR) y con
/// sleep. Antes de cada escritura se lee el estado REAL de DR0-DR3/DR7
/// (PTRACE_GETWATCHPOINTS sobre sí mismo se responde desde los registros) y
/// tras cada trampa perdida se re-lee: pérdida con los DR correctos antes y
/// después se cuenta APARTE como del emulador (TCG puede perder un #DB de
/// datos; no se ha visto con KVM), y solo es fallo si los DR
/// estaban mal (el núcleo dejó de programarlos). Contadores: [TEST 4058-DIAG].
/// [T-277b] El primer badinfo (trampa entregada con GETTRAPINFO incorrecto)
/// se detalla con una segunda lectura inmediata en /tmp/t4058bad.txt (bad1
/// en el DIAG) y el padre lo lleva en la línea FAIL: en la CI el bit solo
/// (7 u 8) no decía si falló el retorno, la ranura, el DR6 o la dirección.
pub(crate) fn watchpoint_status_probe() -> u32 {
    use portix_rt::syscall as sc;
    if portix_rt::install_handler(SIGTRAP, count_sigtrap).is_err() { return 1; }
    if set_watch(0, sc::DR7_RW_WRITE) != 0 || set_watch(1, sc::DR7_RW_WRITE) != 1 { return 1 << 1; }
    let trap_info = |info: &mut [u64; 5]| sc::sys_ptrace(sc::PTRACE_GETTRAPINFO, 0, 0, info.as_mut_ptr() as usize);
    // [T-277b] Primer badinfo detallado: (fase, paso, iteración, retorno, DR6,
    // ranura, dirección, esperada, retorno2, DR6_2, ranura2).
    let mut bad_first: [i64; 11] = [-1; 11];
    let note_bad = |phase: usize, step: usize, iter: u64, ret: i64, info: &[u64; 5],
                    expected: u64, bad_first: &mut [i64; 11]| {
        if bad_first[0] >= 0 { return; }
        bad_first[0] = phase as i64;
        bad_first[1] = step as i64;
        bad_first[2] = iter as i64;
        bad_first[3] = ret;
        bad_first[4] = info[0] as i64;
        bad_first[5] = info[1] as i64;
        bad_first[6] = info[2] as i64;
        bad_first[7] = expected as i64;
        // Segunda lectura inmediata: distingue lo transitorio de lo estable.
        let mut info2 = [0u64; 5];
        bad_first[8] = trap_info(&mut info2);
        bad_first[9] = info2[0] as i64;
        bad_first[10] = info2[1] as i64;
        let line = alloc::format!(
            "fase{} paso{} iter{} ret{} dr6={:#x} ranura{} dir={:#x} esp={:#x} ret2{} dr6_2={:#x} ranura2{}",
            bad_first[0], bad_first[1], bad_first[2], bad_first[3], bad_first[4], bad_first[5],
            bad_first[6], bad_first[7], bad_first[8], bad_first[9], bad_first[10]);
        let _ = portix_rt::fs::write("/tmp/t4058bad.txt", line.as_bytes());
    };
    // DR real correcto: 2 ranuras, direcciones W0/W1 en orden, len 8, escritura.
    let dr_ok = || {
        let mut report = [0u8; 41];
        let n = sc::sys_ptrace(sc::PTRACE_GETWATCHPOINTS, 0, 0, report.as_mut_ptr() as usize);
        if n != 2 || report[0] != 2 { return false; }
        for index in 0..2 {
            let mut word = [0u8; 8];
            word.copy_from_slice(&report[1 + 8 * index..9 + 8 * index]);
            if u64::from_ne_bytes(word) != watched_addr(index) as u64 { return false; }
            if report[33 + index] != DR7_LEN_8 || report[37 + index] != sc::DR7_RW_WRITE as u8 { return false; }
        }
        true
    };
    let mut failures = 0u32;
    let mut emu_loss = [[0u64; 3]; 3]; // [fase][paso a=ranura1, b=ranura0, c=ranura1], DR correcto
    let mut kernel_miss = [[0u64; 3]; 3]; // [fase][paso], DR incorrecto antes o después
    let mut badinfo = [0u64; 3];
    let mut drbad_before = [0u64; 3];
    let mut drbad_after = [0u64; 3];
    let mut first: [i64; 5] = [-1, -1, -1, -1, -1]; // fase, paso, iteración, dr_ok antes, dr_ok después (1.a pérdida)
    const PHASE_ITERS: [u64; 3] = [40, 40, 10];
    for phase in 0usize..3 {
        for iter in 0..PHASE_ITERS[phase] {
            let mut info = [0u64; 5];
            // (a) ranura 1: checks estrictos (bits 3-6).
            let ok_a = dr_ok();
            if !ok_a { drbad_before[phase] += 1; }
            let ca = SIGTRAP_COUNT.load(Ordering::SeqCst);
            watched_write(1, 0xC1);
            if SIGTRAP_COUNT.load(Ordering::SeqCst) != ca + 1 {
                let ok_after = dr_ok();
                if !ok_after { drbad_after[phase] += 1; }
                if first[0] < 0 { first = [phase as i64, 0, iter as i64, ok_a as i64, ok_after as i64]; }
                if ok_a && ok_after { emu_loss[phase][0] += 1; } else { kernel_miss[phase][0] += 1; failures |= 1 << 2; }
            } else {
                let ret = trap_info(&mut info);
                if ret != 1 {
                    badinfo[phase] += 1; failures |= 1 << 3;
                    note_bad(phase, 0, iter, ret, &info, watched_addr(1) as u64, &mut bad_first);
                } else {
                    if info[1] != 1 { badinfo[phase] += 1; failures |= 1 << 4; }
                    if info[0] & 0b11 != 0b10 { badinfo[phase] += 1; failures |= 1 << 5; }
                    if info[2] != watched_addr(1) as u64 { badinfo[phase] += 1; failures |= 1 << 6; }
                    if info[1] != 1 || info[0] & 0b11 != 0b10 || info[2] != watched_addr(1) as u64 {
                        note_bad(phase, 0, iter, ret, &info, watched_addr(1) as u64, &mut bad_first);
                    }
                }
            }
            // Hueco entre la escritura de la 1 y la de la 0, según la fase.
            match phase {
                1 => { for _ in 0..3 { let _ = sc::sys_sched_yield(); } }
                2 => sc::sys_sleep(2),
                _ => {}
            }
            // (b) ranura 0: se exige su bit (DR6 puede traer el B1 residual: T-105).
            let ok_b = dr_ok();
            if !ok_b { drbad_before[phase] += 1; }
            let cb = SIGTRAP_COUNT.load(Ordering::SeqCst);
            watched_write(0, 0xC0);
            if SIGTRAP_COUNT.load(Ordering::SeqCst) != cb + 1 {
                let ok_after = dr_ok();
                if !ok_after { drbad_after[phase] += 1; }
                if first[0] < 0 { first = [phase as i64, 1, iter as i64, ok_b as i64, ok_after as i64]; }
                if ok_b && ok_after { emu_loss[phase][1] += 1; } else { kernel_miss[phase][1] += 1; failures |= 1 << 2; }
            } else {
                let ret = trap_info(&mut info);
                if ret != 1 || info[1] != 0 || info[0] & 0b01 == 0 || info[2] != watched_addr(0) as u64 {
                    badinfo[phase] += 1; failures |= 1 << 7;
                    note_bad(phase, 1, iter, ret, &info, watched_addr(0) as u64, &mut bad_first);
                }
            }
            // (c) otra vez la 1: si el núcleo no limpiara DR6, se atribuiría a la 0.
            let ok_c = dr_ok();
            if !ok_c { drbad_before[phase] += 1; }
            let cc = SIGTRAP_COUNT.load(Ordering::SeqCst);
            watched_write(1, 0xC2);
            if SIGTRAP_COUNT.load(Ordering::SeqCst) != cc + 1 {
                let ok_after = dr_ok();
                if !ok_after { drbad_after[phase] += 1; }
                if first[0] < 0 { first = [phase as i64, 2, iter as i64, ok_c as i64, ok_after as i64]; }
                if ok_c && ok_after { emu_loss[phase][2] += 1; } else { kernel_miss[phase][2] += 1; failures |= 1 << 2; }
            } else {
                let ret = trap_info(&mut info);
                if ret != 1 || info[1] != 1 || info[0] & 0b11 != 0b10 || info[2] != watched_addr(1) as u64 {
                    badinfo[phase] += 1; failures |= 1 << 8;
                    note_bad(phase, 2, iter, ret, &info, watched_addr(1) as u64, &mut bad_first);
                }
            }
        }
    }
    if drbad_before.iter().sum::<u64>() > 0 { failures |= 1 << 9; }
    println!("[TEST 4058-DIAG] iters=40/40/10 emu_a={},{},{} emu_b={},{},{} emu_c={},{},{} kmiss_a={},{},{} kmiss_b={},{},{} kmiss_c={},{},{} badinfo={},{},{} drbad_before={},{},{} drbad_after={},{},{} first_phase={} first_step={} first_iter={} first_okbefore={} first_okafter={} bad1={},{},{},{},{:#x},{},{:#x},{:#x},{},{:#x},{}",
        emu_loss[0][0], emu_loss[1][0], emu_loss[2][0], emu_loss[0][1], emu_loss[1][1], emu_loss[2][1], emu_loss[0][2], emu_loss[1][2], emu_loss[2][2],
        kernel_miss[0][0], kernel_miss[1][0], kernel_miss[2][0], kernel_miss[0][1], kernel_miss[1][1], kernel_miss[2][1], kernel_miss[0][2], kernel_miss[1][2], kernel_miss[2][2],
        badinfo[0], badinfo[1], badinfo[2], drbad_before[0], drbad_before[1], drbad_before[2],
        drbad_after[0], drbad_after[1], drbad_after[2], first[0], first[1], first[2], first[3], first[4],
        bad_first[0], bad_first[1], bad_first[2], bad_first[3], bad_first[4], bad_first[5],
        bad_first[6], bad_first[7], bad_first[8], bad_first[9], bad_first[10]);
    let _ = clear_watches();
    failures
}
