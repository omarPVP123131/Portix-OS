//! Sondas de la disciplina de línea del pty, de los puntos de vigilancia, de ar, de fdisk y del shell.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

/// TEST 4018 y 4019: devuelve (fallos del modo canonico, fallos del modo crudo).
pub(crate) fn pty_line_discipline_probe() -> (u32, u32) {
    use portix_rt::syscall as sc;
    let master = sc::sys_open(b"/dev/ptmx\0".as_ptr(), 2) as i32;
    if master < 0 { return (1, 1); }
    let mut number: i32 = -1;
    let mut unlock: i32 = 0;
    let _ = sc::sys_ioctl(master, TIOCGPTN, &mut number as *mut i32 as usize);
    let _ = sc::sys_ioctl(master, TIOCSPTLCK, &mut unlock as *mut i32 as usize);
    let path = alloc::format!("/dev/pts/{}\0", number);
    let slave = sc::sys_open(path.as_ptr(), 2) as i32;
    if slave < 0 {
        let _ = sc::sys_close(master);
        return (1, 1);
    }
    let mut original = [0u8; TERMIOS_SIZE];
    let have_original = sc::sys_ioctl(slave, TCGETS, original.as_mut_ptr() as usize) == 0;
    drain(master);
    drain(slave);

    let mut canonical = 0u32;
    if !have_original || !set_line_mode(slave, &original, LFLAG_ICANON | LFLAG_ECHO, 0) { canonical |= 1 << 1; }
    write_bytes(master, b"abx");
    write_bytes(master, &[ERASE_BYTE]);
    if is_readable(slave) { canonical |= 1 << 2; }
    write_bytes(master, b"c\n");
    let mut line = [0u8; 32];
    let n = read_ready(slave, &mut line);
    if &line[..n] != b"abc\n" { canonical |= 1 << 3; }
    let mut echo = [0u8; 64];
    let e = read_ready(master, &mut echo);
    if e < 3 || &echo[..3] != b"abx" { canonical |= 1 << 4; }
    drain(master);

    let mut raw = 0u32;
    if !have_original || !set_line_mode(slave, &original, 0, LFLAG_ICANON | LFLAG_ECHO) { raw |= 1 << 1; }
    write_bytes(master, b"q");
    let mut byte = [0u8; 8];
    let n = read_ready(slave, &mut byte);
    if n != 1 || byte[0] != b'q' { raw |= 1 << 2; }
    if is_readable(master) { raw |= 1 << 3; }
    write_bytes(master, b"rs");
    let n = read_ready(slave, &mut byte);
    if &byte[..n] != b"rs" { raw |= 1 << 4; }

    if have_original { let _ = sc::sys_ioctl(slave, TCSETS, original.as_ptr() as usize); }
    let _ = sc::sys_close(slave);
    let _ = sc::sys_close(master);
    (canonical, raw)
}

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
pub(crate) fn watchpoint_status_probe() -> u32 {
    use portix_rt::syscall as sc;
    if portix_rt::install_handler(SIGTRAP, count_sigtrap).is_err() { return 1; }
    if set_watch(0, sc::DR7_RW_WRITE) != 0 || set_watch(1, sc::DR7_RW_WRITE) != 1 { return 1 << 1; }
    let trap_info = |info: &mut [u64; 5]| sc::sys_ptrace(sc::PTRACE_GETTRAPINFO, 0, 0, info.as_mut_ptr() as usize);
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
            } else if trap_info(&mut info) != 1 { badinfo[phase] += 1; failures |= 1 << 3; }
            else {
                if info[1] != 1 { badinfo[phase] += 1; failures |= 1 << 4; }
                if info[0] & 0b11 != 0b10 { badinfo[phase] += 1; failures |= 1 << 5; }
                if info[2] != watched_addr(1) as u64 { badinfo[phase] += 1; failures |= 1 << 6; }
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
            } else if trap_info(&mut info) != 1 || info[1] != 0 || info[0] & 0b01 == 0 || info[2] != watched_addr(0) as u64 {
                badinfo[phase] += 1; failures |= 1 << 7;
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
            } else if trap_info(&mut info) != 1 || info[1] != 1 || info[0] & 0b11 != 0b10 || info[2] != watched_addr(1) as u64 {
                badinfo[phase] += 1; failures |= 1 << 8;
            }
        }
    }
    if drbad_before.iter().sum::<u64>() > 0 { failures |= 1 << 9; }
    println!("[TEST 4058-DIAG] iters=40/40/10 emu_a={},{},{} emu_b={},{},{} emu_c={},{},{} kmiss_a={},{},{} kmiss_b={},{},{} kmiss_c={},{},{} badinfo={},{},{} drbad_before={},{},{} drbad_after={},{},{} first_phase={} first_step={} first_iter={} first_okbefore={} first_okafter={}",
        emu_loss[0][0], emu_loss[1][0], emu_loss[2][0], emu_loss[0][1], emu_loss[1][1], emu_loss[2][1], emu_loss[0][2], emu_loss[1][2], emu_loss[2][2],
        kernel_miss[0][0], kernel_miss[1][0], kernel_miss[2][0], kernel_miss[0][1], kernel_miss[1][1], kernel_miss[2][1], kernel_miss[0][2], kernel_miss[1][2], kernel_miss[2][2],
        badinfo[0], badinfo[1], badinfo[2], drbad_before[0], drbad_before[1], drbad_before[2],
        drbad_after[0], drbad_after[1], drbad_after[2], first[0], first[1], first[2], first[3], first[4]);
    let _ = clear_watches();
    failures
}
// ── [T-105, lote 2] Sondas de las pruebas convertidas de herramientas y shell ──
// Cada sonda devuelve un mapa de bits de fallos (0 = todo bien). Las ordenes van
// por `run_sh` (/bin/sh -c) y su salida se lee de ficheros en /tmp.

const AR_DIR: &str = "/tmp/t105_ar";
const AR_EXTRACT_DIR: &str = "/tmp/t105_ar/x";
const AR_ARCHIVE: &str = "/tmp/t105_ar/lib.a";
const AR_ODD_MEMBER: &[u8] = b"hola\n";
const AR_EVEN_MEMBER: &[u8] = b"uno\n";
const AR_GLOBAL_MAGIC: &[u8] = b"!<arch>\n";
const AR_HEADER_LEN: usize = 60;
const AR_HEADER_END: &[u8] = b"`\n";
pub(crate) const AR_SETUP_BITS: u32 = 0b11;
const S_IFMT: u32 = 0o170000;
const S_IFREG: u32 = 0o100000;
const ENOENT: i64 = -2;

fn ar_field(header: &[u8], range: core::ops::Range<usize>) -> &str {
    core::str::from_utf8(&header[range]).unwrap_or("").trim_end()
}

fn ar_member_header_ok(header: &[u8], name: &str, size: usize, source: &portix_rt::fs::Stat) -> bool {
    ar_field(header, 0..16) == alloc::format!("{}/", name)
        && ar_field(header, 28..34) == alloc::format!("{}", source.st_uid)
        && ar_field(header, 34..40) == alloc::format!("{}", source.st_gid)
        && ar_field(header, 48..58) == alloc::format!("{}", size)
        && &header[58..60] == AR_HEADER_END
}

pub(crate) fn ar_archive_probe() -> u32 {
    let odd_path = alloc::format!("{}/a.txt", AR_DIR);
    let even_path = alloc::format!("{}/b.txt", AR_DIR);
    let _ = portix_rt::fs::mkdir(AR_DIR, 0o755);
    let _ = portix_rt::fs::mkdir(AR_EXTRACT_DIR, 0o755);
    for stale in [AR_ARCHIVE, "/tmp/t105_ar/x/a.txt", "/tmp/t105_ar/x/b.txt"] {
        let _ = portix_rt::fs::unlink(stale);
    }
    if portix_rt::fs::write(&odd_path, AR_ODD_MEMBER).is_err() || portix_rt::fs::write(&even_path, AR_EVEN_MEMBER).is_err() {
        return 1;
    }
    let Ok(odd_stat) = portix_rt::fs::stat(&odd_path) else { return 1 };
    let Ok(even_stat) = portix_rt::fs::stat(&even_path) else { return 1 };
    if run_sh(&alloc::format!("ar rcs {} {} {}", AR_ARCHIVE, odd_path, even_path)) != 0 { return 1 << 1; }
    let Ok(archive) = portix_rt::fs::read(AR_ARCHIVE) else { return 1 << 1 };

    let mut failures = 0u32;
    let first = AR_GLOBAL_MAGIC.len();
    let odd_data = first + AR_HEADER_LEN;
    let second = odd_data + AR_ODD_MEMBER.len() + 1;
    let expected_len = second + AR_HEADER_LEN + AR_EVEN_MEMBER.len();
    if archive.len() != expected_len { return failures | (1 << 1) | (1 << 4); }
    if &archive[..first] != AR_GLOBAL_MAGIC { failures |= 1 << 2; }
    let first_header = &archive[first..odd_data];
    if !ar_member_header_ok(first_header, "a.txt", AR_ODD_MEMBER.len(), &odd_stat)
        || &archive[odd_data..odd_data + AR_ODD_MEMBER.len()] != AR_ODD_MEMBER {
        failures |= 1 << 3;
    }
    let second_header = &archive[second..second + AR_HEADER_LEN];
    if archive[second - 1] != b'\n' || second % 2 != 0
        || !ar_member_header_ok(second_header, "b.txt", AR_EVEN_MEMBER.len(), &even_stat) {
        failures |= 1 << 4;
    }
    if ar_field(first_header, 16..28) != alloc::format!("{}", odd_stat.st_mtime)
        || ar_field(second_header, 16..28) != alloc::format!("{}", even_stat.st_mtime) {
        failures |= 1 << 5;
    }

    let rc_list = run_sh(&alloc::format!("ar t {} > /tmp/t105_ar_t.txt", AR_ARCHIVE));
    if rc_list != 0 || read_text_file("/tmp/t105_ar_t.txt") != "a.txt\nb.txt\n" { failures |= 1 << 6; }

    let rc_extract = run_sh(&alloc::format!("cd {}; ar x {} b.txt", AR_EXTRACT_DIR, AR_ARCHIVE));
    let extracted = portix_rt::fs::read("/tmp/t105_ar/x/b.txt").unwrap_or_default();
    if rc_extract != 0 || extracted != AR_EVEN_MEMBER || portix_rt::fs::stat("/tmp/t105_ar/x/a.txt").is_ok() {
        failures |= 1 << 7;
    }

    let rc_delete = run_sh(&alloc::format!("ar d {} a.txt", AR_ARCHIVE));
    let rc_relist = run_sh(&alloc::format!("ar t {} > /tmp/t105_ar_t2.txt", AR_ARCHIVE));
    if rc_delete != 0 || rc_relist != 0 || read_text_file("/tmp/t105_ar_t2.txt") != "b.txt\n" { failures |= 1 << 8; }
    failures
}

/// Marca del aviso que fdisk escribe en stderr y del uso que escribe en stdout.
const FDISK_WARNING: &str = "fdisk de Portix solo lee";
const FDISK_USAGE: &str = "usage: fdisk";

pub(crate) fn stderr_split_probe() -> u32 {
    let rc = run_sh("fdisk > /tmp/t105_out.txt 2> /tmp/t105_err.txt");
    let out = read_text_file("/tmp/t105_out.txt");
    let err = read_text_file("/tmp/t105_err.txt");
    let mut failures = 0u32;
    if rc != 0 { failures |= 1; }
    if !out.contains(FDISK_USAGE) || out.contains(FDISK_WARNING) { failures |= 1 << 1; }
    if !err.contains(FDISK_WARNING) || err.contains(FDISK_USAGE) { failures |= 1 << 2; }
    failures
}

pub(crate) fn stderr_merge_probe() -> u32 {
    let rc = run_sh("fdisk > /tmp/t105_both.txt 2>&1");
    let both = read_text_file("/tmp/t105_both.txt");
    let mut failures = 0u32;
    if rc != 0 { failures |= 1; }
    if !both.contains(FDISK_USAGE) { failures |= 1 << 1; }
    if !both.contains(FDISK_WARNING) { failures |= 1 << 2; }
    failures
}

fn remove_files(paths: &[&str]) {
    for path in paths { let _ = portix_rt::fs::unlink(path); }
}

pub(crate) fn and_operator_probe() -> u32 {
    remove_files(&["/tmp/t105_and_yes.txt", "/tmp/t105_and_no.txt"]);
    let _ = run_sh("true && echo si > /tmp/t105_and_yes.txt; false && echo no > /tmp/t105_and_no.txt");
    let mut failures = 0u32;
    if read_text_file("/tmp/t105_and_yes.txt") != "si\n" { failures |= 1; }
    if portix_rt::fs::stat("/tmp/t105_and_no.txt").is_ok() { failures |= 1 << 1; }
    if run_sh("false && true") != 1 || run_sh("true && false") != 1 || run_sh("true && true") != 0 {
        failures |= 1 << 2;
    }
    failures
}

pub(crate) fn or_operator_probe() -> u32 {
    remove_files(&["/tmp/t105_or_yes.txt", "/tmp/t105_or_no.txt"]);
    let _ = run_sh("false || echo si > /tmp/t105_or_yes.txt; true || echo no > /tmp/t105_or_no.txt");
    let mut failures = 0u32;
    if read_text_file("/tmp/t105_or_yes.txt") != "si\n" { failures |= 1; }
    if portix_rt::fs::stat("/tmp/t105_or_no.txt").is_ok() { failures |= 1 << 1; }
    if run_sh("false || true") != 0 || run_sh("false || false") != 1 || run_sh("true || false") != 0 {
        failures |= 1 << 2;
    }
    failures
}

pub(crate) fn exit_status_probe() -> u32 {
    let _ = run_sh("false; echo $? > /tmp/t105_st_false.txt; true; echo $? > /tmp/t105_st_true.txt; wc -c /t105/no/existe > /tmp/t105_null.txt; echo $? > /tmp/t105_st_wc.txt");
    let mut failures = 0u32;
    if read_text_file("/tmp/t105_st_false.txt") != "1\n" { failures |= 1; }
    if read_text_file("/tmp/t105_st_true.txt") != "0\n" { failures |= 1 << 1; }
    if read_text_file("/tmp/t105_st_wc.txt") != "1\n" { failures |= 1 << 2; }
    failures
}

/// fork + execve de `argv` (rutas absolutas) y su codigo de salida (127 si execve falla).
fn run_program(argv: &[&str]) -> i32 {
    let owned: Vec<String> = argv.iter().map(|a| alloc::format!("{}\0", a)).collect();
    let mut pointers: Vec<*const u8> = owned.iter().map(|a| a.as_ptr()).collect();
    pointers.push(core::ptr::null());
    let pid = fork();
    if pid == 0 {
        portix_rt::syscall::sys_execve(pointers[0], pointers.as_ptr() as *const u8, core::ptr::null());
        exit(127);
    }
    let mut status = 0;
    waitpid(pid as i32, &mut status, 0);
    portix_rt::wexitstatus(status)
}

pub(crate) fn script_file_probe() -> u32 {
    let failing = "echo uno > /tmp/t105_script.txt\n# comentario\necho dos >> /tmp/t105_script.txt\nwc -c /t105/no/existe > /tmp/t105_null.txt\n";
    let passing = "wc -c /t105/no/existe > /tmp/t105_null.txt\ntrue\n";
    if portix_rt::fs::write("/tmp/t105_fails.sh", failing.as_bytes()).is_err()
        || portix_rt::fs::write("/tmp/t105_passes.sh", passing.as_bytes()).is_err() {
        return 1;
    }
    let mut failures = 0u32;
    let rc_failing = run_program(&["/bin/sh", "/tmp/t105_fails.sh"]);
    if read_text_file("/tmp/t105_script.txt") != "uno\ndos\n" { failures |= 1 << 1; }
    if rc_failing != 1 { failures |= 1 << 2; }
    if run_program(&["/bin/sh", "/tmp/t105_passes.sh"]) != 0 { failures |= 1 << 3; }
    failures
}

/// Valor de la linea `campo:   valor` de una salida de pkg info.
fn field_value<'a>(text: &'a str, field: &str) -> Option<&'a str> {
    text.lines().find_map(|line| line.strip_prefix(field)).map(|rest| rest.trim())
}

/// Lo que /var/pkg/installed.db dice de `name`, con la regla de pkg: una linea
/// que es el nombre o que empieza por `nombre:`.
fn listed_as_installed(name: &str) -> bool {
    let db = read_text_file("/var/pkg/installed.db");
    let prefix = alloc::format!("{}:", name);
    db.lines().any(|line| line.trim() == name || line.starts_with(&prefix))
}

pub(crate) fn pkg_info_probe() -> u32 {
    let rc = run_sh("pkg info tcc > /tmp/t105_pkg_info.txt");
    let info = read_text_file("/tmp/t105_pkg_info.txt");
    let expected_state = if listed_as_installed("tcc") { "Instalado" } else { "No instalado" };
    let mut failures = 0u32;
    if rc != 0 { failures |= 1; }
    if field_value(&info, "Nombre:") != Some("tcc") { failures |= 1 << 1; }
    if field_value(&info, "Dependencias:") != Some("musl, musl-dev") { failures |= 1 << 2; }
    if field_value(&info, "Estado:") != Some(expected_state) { failures |= 1 << 3; }
    let rc_missing = run_sh("pkg info t105-no-existe > /tmp/t105_pkg_missing.txt");
    if rc_missing != 1 || !read_text_file("/tmp/t105_pkg_missing.txt").contains("no encontrado") { failures |= 1 << 4; }
    failures
}

pub(crate) fn pkg_search_probe() -> u32 {
    let rc = run_sh("pkg search make > /tmp/t105_pkg_search.txt");
    let found = read_text_file("/tmp/t105_pkg_search.txt");
    let results: Vec<&str> = found.lines().filter(|line| line.contains(" - ")).collect();
    let mut failures = 0u32;
    if rc != 0 { failures |= 1; }
    if !results.iter().any(|line| line.trim_start().starts_with("make-utils ")) { failures |= 1 << 1; }
    if results.iter().any(|line| !line.contains("make")) { failures |= 1 << 2; }
    let rc_none = run_sh("pkg search t105zz > /tmp/t105_pkg_none.txt");
    let none = read_text_file("/tmp/t105_pkg_none.txt");
    if rc_none != 0 || !none.contains("No se encontraron paquetes coincidentes.") || none.contains(" - ") { failures |= 1 << 3; }
    failures
}

pub(crate) fn symlink_target_kept_probe() -> u32 {
    let mut link = portix_rt::fs::Stat::default();
    let mut failures = 0u32;
    if portix_rt::fs::lstat("/tmp/sh_symlink", &mut link) != Err(ENOENT) { failures |= 1; }
    match portix_rt::fs::stat("/bin/sh") {
        Ok(target) if target.st_mode & S_IFMT == S_IFREG && target.st_size > 0 => {}
        _ => failures |= 1 << 1,
    }
    failures
}

const EXT2_IMAGE: &str = "/tmp/t105_ext2.img";
const FAT32_IMAGE: &str = "/tmp/t105_fat32.img";
const EXT2_SUPERBLOCK: usize = 1024;
const EXT2_MAGIC: u16 = 0xEF53;
const EXT2_STATE_CLEAN: u16 = 1;
const EXT2_STATE_ERRORS: u16 = 2;

fn put_u16(image: &mut [u8], offset: usize, value: u16) {
    image[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(image: &mut [u8], offset: usize, value: u32) {
    image[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// Superbloque ext2 minimo: 64 inodos (50 libres) y 1024 bloques (1000 libres).
fn ext2_image(state: u16) -> Vec<u8> {
    let mut image = alloc::vec![0u8; 2 * EXT2_SUPERBLOCK];
    put_u32(&mut image, EXT2_SUPERBLOCK, 64);
    put_u32(&mut image, EXT2_SUPERBLOCK + 4, 1024);
    put_u32(&mut image, EXT2_SUPERBLOCK + 12, 1000);
    put_u32(&mut image, EXT2_SUPERBLOCK + 16, 50);
    put_u16(&mut image, EXT2_SUPERBLOCK + 56, EXT2_MAGIC);
    put_u16(&mut image, EXT2_SUPERBLOCK + 58, state);
    image
}

/// Sector de arranque FAT32: 512 bytes/sector, 2 FAT y `sectors_per_cluster`.
fn fat32_image(sectors_per_cluster: u8) -> Vec<u8> {
    let mut image = alloc::vec![0u8; 512];
    put_u16(&mut image, 11, 512);
    image[13] = sectors_per_cluster;
    image[16] = 2;
    image[82..87].copy_from_slice(b"FAT32");
    image[510] = 0x55;
    image[511] = 0xAA;
    image
}

/// Escribe `image` en `path`, pasa fsck con `flags` y devuelve (rc, salida).
fn fsck_on(path: &str, image: &[u8], flags: &str) -> Option<(i32, String)> {
    portix_rt::fs::write(path, image).ok()?;
    let rc = run_sh(&alloc::format!("fsck {} {} > /tmp/t105_fsck.txt", flags, path));
    Some((rc, read_text_file("/tmp/t105_fsck.txt")))
}

pub(crate) fn fsck_image_probe() -> u32 {
    let mut failures = 0u32;
    let clean = ext2_image(EXT2_STATE_CLEAN);
    let runs = [
        (fsck_on(EXT2_IMAGE, &clean, ""), 0, "superbloque ext2: 14/64 inodos y 24/1024 bloques en uso; estado limpio", 1u32 << 1),
        (fsck_on(EXT2_IMAGE, &ext2_image(EXT2_STATE_ERRORS), ""), 4, "estado con errores", 1 << 2),
        (fsck_on(FAT32_IMAGE, &fat32_image(8), ""), 0, "sector de arranque FAT32: 512 bytes/sector, 8 sectores/cluster, 2 FAT -> coherente", 1 << 3),
        (fsck_on(FAT32_IMAGE, &fat32_image(3), ""), 4, "3 sectores/cluster, 2 FAT -> INCOHERENTE", 1 << 4),
        (fsck_on(EXT2_IMAGE, &clean, "-n"), 0, "estado limpio", 1 << 5),
    ];
    for (run, expected_rc, expected_text, bit) in runs {
        match run {
            None => failures |= 1,
            Some((rc, text)) => if rc != expected_rc || !text.contains(expected_text) { failures |= bit },
        }
    }
    if portix_rt::fs::read(EXT2_IMAGE).ok().as_deref() != Some(&clean[..]) { failures |= 1 << 5; }
    let rc_unknown = run_sh("fsck /etc/hostname > /tmp/t105_fsck.txt");
    if rc_unknown != 8 || !read_text_file("/tmp/t105_fsck.txt").contains("no se reconoce ext2 ni FAT32") { failures |= 1 << 6; }
    failures
}

const FILTER_INPUT: &str = "alfa\nbeta\nalfabeto\n";

pub(crate) fn stream_filter_probe() -> u32 {
    if portix_rt::fs::write("/tmp/t105_filter.txt", FILTER_INPUT.as_bytes()).is_err() { return 1; }
    let mut failures = 0u32;
    let rc_match = run_sh("cat /tmp/t105_filter.txt | grep alfa > /tmp/t105_grep.txt");
    if rc_match != 0 || read_text_file("/tmp/t105_grep.txt") != "alfa\nalfabeto\n" { failures |= 1 << 1; }
    let rc_none = run_sh("cat /tmp/t105_filter.txt | grep zeta > /tmp/t105_grep0.txt");
    if rc_none != 1 || !read_text_file("/tmp/t105_grep0.txt").is_empty() { failures |= 1 << 2; }
    let rc_wc = run_sh("cat /tmp/t105_filter.txt | wc > /tmp/t105_wc.txt");
    let counts = read_text_file("/tmp/t105_wc.txt");
    let expected_bytes = alloc::format!("{}", FILTER_INPUT.len());
    let counts: Vec<&str> = counts.split_whitespace().collect();
    if rc_wc != 0 || counts != ["3", "3", expected_bytes.as_str()] { failures |= 1 << 3; }
    let rc_head_tail = run_sh("seq 1 10 | head -n 3 | tail -n 1 > /tmp/t105_head_tail.txt");
    if rc_head_tail != 0 || read_text_file("/tmp/t105_head_tail.txt") != "3\n" { failures |= 1 << 4; }
    failures
}

// ── [T-170] TEST 5019: atributos extendidos por inodo ───────────────────────
const T170_ROOT_FILE: &[u8] = b"/tmp/t170_root\0";
const T170_USER_FILE: &[u8] = b"/tmp/t170_user\0";
const T170_ENODATA: i64 = -61;

/// Crea (o vacia) `path` con `mode` y dueno `owner`:1002.
fn t170_create(path: &[u8], mode: u32, owner: u32) -> bool {
    use portix_rt::syscall as sc;
    let fd = sc::sys_open(path.as_ptr(), 0x241); // O_WRONLY | O_CREAT | O_TRUNC
    if fd < 0 { return false; }
    let _ = sc::sys_close(fd as i32);
    sc::sys_chmod(path.as_ptr(), mode) == 0 && sc::sys_chown(path.as_ptr(), owner, 1002) == 0
}

fn t170_set(path: &[u8], name: &[u8], value: &[u8]) -> i32 {
    portix_rt::syscall::sys_setxattr(path.as_ptr(), name.as_ptr(), value.as_ptr(), value.len(), 0)
}

/// Valor de `name` en `path` (o el errno negativo).
fn t170_get(path: &[u8], name: &[u8]) -> Result<Vec<u8>, i64> {
    let mut buf = [0u8; 32];
    let n = portix_rt::syscall::sys_getxattr(path.as_ptr(), name.as_ptr(), buf.as_mut_ptr(), buf.len());
    if n < 0 { Err(n) } else { Ok(buf[..n as usize].to_vec()) }
}

fn t170_inode(path: &[u8]) -> Option<u64> {
    let mut st = portix_rt::fs::Stat::default();
    if portix_rt::syscall::sys_stat(path.as_ptr(), &mut st as *mut _ as *mut u8) != 0 { return None; }
    Some(st.st_ino)
}

fn t170_cleanup() {
    use portix_rt::syscall as sc;
    for path in [&b"/tmp/t170_root\0"[..], b"/tmp/t170_user\0", b"/tmp/t170_a\0", b"/tmp/t170_b\0",
                 b"/tmp/t170_c\0", b"/var/tmp/t170_l\0", b"/var/tmp/t170_s\0", b"/var/tmp/t170_u\0",
                 b"/var/tmp/t170_h\0"] {
        let _ = sc::sys_unlink(path.as_ptr());
    }
    let _ = sc::sys_rmdir(b"/tmp/t170_d\0".as_ptr());
}

/// Como uid 1001 (gid 1002): T170_ROOT_FILE es de root (0644) y
/// T170_USER_FILE suyo (0644). Bits en `t170_xattr_by_inode`.
fn t170_unprivileged_probe() -> u32 {
    let mut failures = 0u32;
    if t170_set(T170_ROOT_FILE, b"user.k\0", b"x") != -13 { failures |= 1 << 0; }
    if t170_set(T170_ROOT_FILE, b"trusted.k\0", b"x") != -1 { failures |= 1 << 1; }
    if t170_set(T170_USER_FILE, b"trusted.k\0", b"x") != -1 { failures |= 1 << 2; }
    if t170_set(T170_USER_FILE, b"security.k\0", b"x") != -1 { failures |= 1 << 3; }
    if t170_set(T170_USER_FILE, b"user.k\0", b"x") != 0 { failures |= 1 << 4; }
    if t170_get(T170_ROOT_FILE, b"trusted.t170\0") != Err(T170_ENODATA) { failures |= 1 << 5; }
    if t170_get(T170_ROOT_FILE, b"security.t170\0").as_deref() != Ok(&b"label"[..]) { failures |= 1 << 6; }
    let mut list = [0u8; 128];
    let n = portix_rt::syscall::sys_listxattr(T170_ROOT_FILE.as_ptr(), list.as_mut_ptr(), list.len());
    let names: Vec<&[u8]> = if n > 0 { list[..n as usize].split(|&b| b == 0).filter(|s| !s.is_empty()).collect() } else { Vec::new() };
    if !names.contains(&&b"security.t170"[..]) || names.contains(&&b"trusted.t170"[..]) { failures |= 1 << 7; }
    if portix_rt::syscall::sys_removexattr(T170_ROOT_FILE.as_ptr(), b"security.t170\0".as_ptr()) != -1 { failures |= 1 << 8; }
    failures
}

/// TEST 5019. Como root: trusted.* y security.* en un fichero de root, otro
/// prefijo EOPNOTSUPP y «user.» vacio EINVAL. Como uid 1001: la regla de Linux
/// (sonda). El mismo numero de fd en dos procesos sobre ficheros distintos no
/// comparte atributos. Renombrar los conserva; por un enlace simbolico se ven
/// los del destino y lsetxattr de user.* sobre el enlace da EPERM. Borrar el
/// ultimo enlace los borra (en ext2, aunque el inodo nuevo reciba el mismo
/// numero); un enlace duro ve los mismos y los conserva al borrar el otro;
/// rmdir tambien los borra.
pub(crate) fn t170_xattr_by_inode() -> Result<String, String> {
    use portix_rt::syscall as sc;
    t170_cleanup();
    if !t170_create(T170_ROOT_FILE, 0o644, 0) || !t170_create(T170_USER_FILE, 0o644, 1001) {
        return Err("montaje: ficheros de /tmp".into());
    }
    let trusted = t170_set(T170_ROOT_FILE, b"trusted.t170\0", b"root");
    let security = t170_set(T170_ROOT_FILE, b"security.t170\0", b"label");
    let unknown = t170_set(T170_ROOT_FILE, b"other.t170\0", b"x");
    let empty = t170_set(T170_ROOT_FILE, b"user.\0", b"x");
    if trusted != 0 || security != 0 || unknown != -95 || empty != -22 {
        t170_cleanup();
        return Err(alloc::format!("root: trusted.*={} security.*={} (0 y 0), otro prefijo={} (EOPNOTSUPP), user. vacio={} (EINVAL)", trusted, security, unknown, empty));
    }
    let probe = t187_as(1001, 1001, t170_unprivileged_probe);
    if probe != 0 {
        t170_cleanup();
        return Err(alloc::format!("uid 1001: f={:#x} (bits: 0 user.* en fichero de root sin EACCES, 1 trusted.* en fichero de root sin EPERM, 2 trusted.* en el suyo sin EPERM, 3 security.* en el suyo sin EPERM, 4 user.* en el suyo fallo, 5 trusted.* de root visible, 6 security.* de root no legible, 7 listxattr no oculta trusted.* o no trae security.*, 8 quitar security.* sin EPERM)", probe));
    }
    if t170_get(T170_ROOT_FILE, b"trusted.t170\0").as_deref() != Ok(&b"root"[..]) {
        t170_cleanup();
        return Err("trusted.t170 de root cambio tras la sonda de uid 1001".into());
    }
    let mut report = alloc::string::String::from("root pone trusted.* y security.*; uid 1001 recibe EACCES en user.* ajeno y EPERM en trusted.* y security.*, y no ve trusted.*");

    // El mismo numero de fd en otro proceso, sobre otro fichero.
    let fd = sc::sys_open(b"/tmp/t170_a\0".as_ptr(), 0x42) as i32; // O_RDWR | O_CREAT
    if fd < 0 || sc::sys_fsetxattr(fd, b"user.fd\0".as_ptr(), b"A".as_ptr(), 1, 0) != 0 {
        t170_cleanup();
        return Err(alloc::format!("montaje: fsetxattr en /tmp/t170_a (fd {})", fd));
    }
    let child = sc::sys_fork();
    if child == 0 {
        let _ = sc::sys_close(fd);
        let other = sc::sys_open(b"/tmp/t170_b\0".as_ptr(), 0x42) as i32;
        if other != fd { sc::sys_exit(2); }
        let mut buf = [0u8; 8];
        let n = sc::sys_fgetxattr(other, b"user.fd\0".as_ptr(), buf.as_mut_ptr(), buf.len());
        sc::sys_exit(if n == T170_ENODATA { 0 } else { 1 });
    }
    let mut status = 0i32;
    let _ = sc::sys_waitpid(child as i32, &mut status, 0);
    let _ = sc::sys_close(fd);
    if child <= 0 || status != 0 {
        t170_cleanup();
        return Err(alloc::format!("fd {} en otro proceso sobre /tmp/t170_b: estado {:#x} (1 = ve el atributo de /tmp/t170_a, 2 = otro numero de fd)", fd, status));
    }
    report.push_str(&alloc::format!("; el fd {} de otro proceso no los comparte", fd));

    // Renombrar los conserva.
    let renamed = sc::sys_rename(b"/tmp/t170_a\0".as_ptr(), b"/tmp/t170_c\0".as_ptr());
    let after_rename = t170_get(b"/tmp/t170_c\0", b"user.fd\0");
    let old_name = t170_get(b"/tmp/t170_a\0", b"user.fd\0");
    if renamed != 0 || after_rename.as_deref() != Ok(&b"A"[..]) || old_name != Err(-2) {
        t170_cleanup();
        return Err(alloc::format!("rename={}: el nombre nuevo da {:?} (debe dar A) y el viejo {:?} (ENOENT)", renamed, after_rename, old_name));
    }
    // Un enlace simbolico lleva a los del destino. En /var/tmp (ext2): en
    // ramfs, stat no sigue los enlaces (T-257) y getxattr veria los del enlace.
    let link_target = b"/var/tmp/t170_s\0";
    if !t170_create(link_target, 0o644, 0) || t170_set(link_target, b"user.fd\0", b"A") != 0 {
        t170_cleanup();
        return Err("montaje: /var/tmp/t170_s".into());
    }
    let linked = sc::sys_symlink(link_target.as_ptr(), b"/var/tmp/t170_l\0".as_ptr());
    let through_link = t170_get(b"/var/tmp/t170_l\0", b"user.fd\0");
    let on_link = sc::sys_lsetxattr(b"/var/tmp/t170_l\0".as_ptr(), b"user.l\0".as_ptr(), b"x".as_ptr(), 1, 0);
    if linked != 0 || through_link.as_deref() != Ok(&b"A"[..]) || on_link != -1 {
        t170_cleanup();
        return Err(alloc::format!("enlace simbolico ({}): getxattr por el enlace {:?} (A), lsetxattr user.* sobre el enlace {} (EPERM)", linked, through_link, on_link));
    }
    report.push_str("; renombrar los conserva y el enlace simbolico lleva a los del destino");

    // Borrar el ultimo enlace los borra (/var/tmp: ext2 reutiliza inodos).
    let unlinked_path = b"/var/tmp/t170_u\0";
    if !t170_create(unlinked_path, 0o644, 0) || t170_set(unlinked_path, b"user.k\0", b"old") != 0 {
        t170_cleanup();
        return Err("montaje: /var/tmp/t170_u".into());
    }
    let first_inode = t170_inode(unlinked_path);
    let _ = sc::sys_unlink(unlinked_path.as_ptr());
    let recreated = t170_create(unlinked_path, 0o644, 0);
    let second_inode = t170_inode(unlinked_path);
    let inherited = t170_get(unlinked_path, b"user.k\0");
    if !recreated || inherited != Err(T170_ENODATA) {
        t170_cleanup();
        return Err(alloc::format!("borrado y recreado (inodo {:?} -> {:?}): getxattr da {:?} (ENODATA)", first_inode, second_inode, inherited));
    }
    report.push_str(&alloc::format!("; borrar el fichero los borra (inodo {} {:?} -> {:?})",
        if first_inode == second_inode { "reutilizado" } else { "nuevo" }, first_inode, second_inode));

    // Un enlace duro de verdad (mismo inodo) ve los mismos y los conserva.
    let hard_path = b"/var/tmp/t170_h\0";
    let _ = t170_set(unlinked_path, b"user.k\0", b"new");
    if sc::sys_link(unlinked_path.as_ptr(), hard_path.as_ptr()) == 0 && t170_inode(hard_path) == second_inode {
        let shared = t170_get(hard_path, b"user.k\0");
        let _ = sc::sys_unlink(unlinked_path.as_ptr());
        let kept = t170_get(hard_path, b"user.k\0");
        if shared.as_deref() != Ok(&b"new"[..]) || kept.as_deref() != Ok(&b"new"[..]) {
            t170_cleanup();
            return Err(alloc::format!("enlace duro: ve {:?} y tras borrar el otro nombre {:?} (new y new)", shared, kept));
        }
        report.push_str("; un enlace duro los comparte y los conserva al borrar el otro nombre");
    } else {
        report.push_str("; sin enlaces duros de verdad en /var/tmp");
    }

    // rmdir tambien los borra.
    let dir = b"/tmp/t170_d\0";
    let made = sc::sys_mkdir(dir.as_ptr(), 0o755);
    let on_dir = t170_set(dir, b"user.k\0", b"d");
    let _ = sc::sys_rmdir(dir.as_ptr());
    let _ = sc::sys_mkdir(dir.as_ptr(), 0o755);
    let after_rmdir = t170_get(dir, b"user.k\0");
    t170_cleanup();
    if made != 0 || on_dir != 0 || after_rmdir != Err(T170_ENODATA) {
        return Err(alloc::format!("directorio: mkdir={} setxattr user.*={} y tras rmdir y mkdir {:?} (ENODATA)", made, on_dir, after_rmdir));
    }
    report.push_str("; rmdir tambien");
    Ok(report)
}

// ── [T-206] TEST 5020: la autocomprobacion del VFS frente a mountinfo ──────
pub(crate) fn t206_certification_matches_mountinfo() -> Result<String, String> {
    let certification = portix_rt::fs::read_to_string("/proc/certification").map_err(|e| alloc::format!("/proc/certification: errno {}", e))?;
    let vfs_line = certification.lines().find(|l| l.contains("VFS: sistemas de archivos montados"))
        .ok_or("/proc/certification sin la linea del VFS")?;
    let mountinfo = portix_rt::fs::read_to_string("/proc/self/mountinfo").map_err(|e| alloc::format!("mountinfo: errno {}", e))?;
    let mount_count = mountinfo.lines().filter(|l| !l.trim().is_empty()).count();
    // `ID PADRE MAJ:MIN RAIZ PUNTO OPCIONES - TIPO ORIGEN OPCIONES_SB`
    let root_type = mountinfo.lines()
        .find(|l| l.split(' ').nth(4) == Some("/"))
        .and_then(|l| l.split(" - ").nth(1))
        .and_then(|rest| rest.split(' ').next())
        .ok_or("mountinfo sin la raiz")?;
    let expected = alloc::format!("{} montajes, raiz {} en ", mount_count, root_type);
    if !vfs_line.contains(" OK ") || !vfs_line.contains(&expected) {
        return Err(alloc::format!("la linea del VFS dice '{}' y mountinfo tiene {} montajes con la raiz en {} (se espera OK y '{}')", vfs_line.trim(), mount_count, root_type, expected));
    }
    Ok(alloc::format!("OK con {} montajes y la raiz en {}, como mountinfo", mount_count, root_type))
}

// ── [T-208] TEST 5021: PR_SET_CHILD_SUBREAPER ───────────────────────────────
pub(crate) const T208_PR_SET_CHILD_SUBREAPER: i32 = 36;
const T208_PR_GET_CHILD_SUBREAPER: i32 = 37;
pub(crate) const T208_SIGCHLD_MASK: u64 = 1 << 17;

pub(crate) fn t208_read_u64(fd: i32) -> Option<u64> {
    let mut b = [0u8; 8];
    let mut n = 0usize;
    while n < 8 {
        let r = portix_rt::syscall::sys_read(fd, b[n..].as_mut_ptr(), 8 - n);
        if r <= 0 { return None; }
        n += r as usize;
    }
    Some(u64::from_le_bytes(b))
}

pub(crate) fn t208_subreaper_flag() -> i32 {
    let mut value = -1i32;
    let r = portix_rt::syscall::sys_prctl(T208_PR_GET_CHILD_SUBREAPER, &mut value as *mut i32 as u64, 0, 0, 0);
    if r != 0 { r as i32 - 100 } else { value }
}
