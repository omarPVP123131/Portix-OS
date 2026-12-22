// T-033: observaciones reales desde un hilo fijado a la segunda CPU.
// La prueba no afirma haber identificado marcos físicos ni haber agotado las carreras SMP.
// Compilación: rustc -O -C target-feature=+crt-static -C strip=symbols
//              scripts/guest_probes/t033_smp.rs -o build/packages/t033_smp
// Los controles omiten DELIBERADAMENTE munmap/mprotect y deben salir con 1.
use std::ffi::c_void;
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use std::{env, process, thread};

const PAGE: usize = 4096;
const PRIVATE: i32 = 0x02;
const FIXED: i32 = 0x10;
const ANONYMOUS: i32 = 0x20;
const READ_WRITE: i32 = 3;
const NO_ACCESS: i32 = 0;
const SIGSEGV: i32 = 11;
const MAPERR: i32 = 1;
const ACCERR: i32 = 2;
const FAULT: u32 = 256;

// La instrucción de lectura y su continuación tienen símbolos inequívocos.
// El manejador sólo recupera exactamente esa lectura, y rechaza cualquier otra
// excepción: una SIGSEGV ajena jamás se puede convertir en un éxito de prueba.
core::arch::global_asm!(
    ".text",
    ".global t033_smp_load",
    "t033_smp_load:",
    ".global t033_smp_instruction",
    "t033_smp_instruction:",
    "movzx eax, byte ptr [rdi]",
    "ret",
    ".global t033_smp_continuation",
    "t033_smp_continuation:",
    "mov eax, 256",
    "ret",
    ".global t033_smp_restorer",
    "t033_smp_restorer:",
    "mov rax, 15",
    "syscall",
    "ud2",
);

extern "C" {
    fn t033_smp_load(dir: *const u8) -> u32;
    static t033_smp_instruction: u8;
    static t033_smp_continuation: u8;
    static t033_smp_restorer: u8;
    fn syscall(num: i64, ...) -> i64;
    fn _exit(code: i32) -> !;
    fn sched_setaffinity(pid: i32, size: usize, mask: *const u64) -> i32;
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn pthread_attr_init(attr: *mut PthreadAttr) -> i32;
    fn pthread_attr_destroy(attr: *mut PthreadAttr) -> i32;
    fn pthread_attr_setaffinity_np(attr: *mut PthreadAttr, size: usize, mask: *const u64) -> i32;
    fn pthread_create(tid: *mut usize, attr: *const PthreadAttr,
                      start: extern "C" fn(*mut c_void) -> *mut c_void, arg: *mut c_void) -> i32;
    fn pthread_join(tid: usize, value: *mut *mut c_void) -> i32;
}

#[repr(C, align(8))]
struct PthreadAttr([u8; 56]);

// ABI rt_sigaction de Linux x86-64. Portix usa SA_SIGINFO y un trampolín
// propio; Linux usa el restaurador indicado. No se instala SIG_IGN.
#[repr(C)]
struct KernelAction {
    handler: usize,
    flags: u64,
    restorer: usize,
    mascara: u64,
}

static READY: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static INITIAL_AP_CPU: AtomicU32 = AtomicU32::new(u32::MAX);
static CPU_AP_FINAL: AtomicU32 = AtomicU32::new(u32::MAX);
static COMMAND: AtomicU32 = AtomicU32::new(0);
static ACK: AtomicU32 = AtomicU32::new(0);
static ADDRESS: AtomicUsize = AtomicUsize::new(0);
static EXPECTED_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static ACCESS_ACTIVE: AtomicBool = AtomicBool::new(false);
static FAULTS: AtomicU32 = AtomicU32::new(0);
static FAULT_CODE: AtomicI32 = AtomicI32::new(0);
static VALUE: AtomicU32 = AtomicU32::new(0);
static FAULTS_DELTA: AtomicU32 = AtomicU32::new(0);
static OBSERVED_CODE: AtomicI32 = AtomicI32::new(0);

// offsets ABI x86-64: si_code=8, si_addr=16, uc_mcontext.gregs[REG_RIP]=168.
// Las operaciones compartidas son atómicas nativas y no se usa ninguna función
// no segura para manejadores de señales. _exit rechaza una excepción inesperada.
unsafe extern "C" fn segv_fault(sig: i32, info: *mut c_void, context: *mut c_void) {
    if sig != SIGSEGV || info.is_null() || context.is_null() || !ACCESS_ACTIVE.load(Ordering::SeqCst) {
        _exit(90);
    }
    let si = info as *const u8;
    let code = (si.add(8) as *const i32).read_volatile();
    let address = (si.add(16) as *const usize).read_volatile();
    let rip = (context as *mut u8).add(168) as *mut usize;
    if address != EXPECTED_ADDRESS.load(Ordering::SeqCst)
        || rip.read_volatile() != std::ptr::addr_of!(t033_smp_instruction) as usize {
        _exit(91);
    }
    FAULT_CODE.store(code, Ordering::SeqCst);
    FAULTS.fetch_add(1, Ordering::SeqCst);
    rip.write_volatile(std::ptr::addr_of!(t033_smp_continuation) as usize);
}

fn install_handler() -> bool {
    const SA_SIGINFO: u64 = 0x0000_0004;
    const SA_RESTORER: u64 = 0x0400_0000;
    let action = KernelAction {
        handler: segv_fault as *const () as usize,
        flags: SA_SIGINFO | SA_RESTORER,
        restorer: std::ptr::addr_of!(t033_smp_restorer) as usize,
        mascara: 0,
    };
    unsafe { syscall(13, SIGSEGV, &action as *const KernelAction, std::ptr::null_mut::<c_void>(), 8usize) == 0 }
}

fn cpu_actual() -> Option<u32> {
    let mut cpu = u32::MAX;
    let rc = unsafe { syscall(309, &mut cpu as *mut u32, std::ptr::null_mut::<u32>(), 0usize) };
    if rc == 0 { Some(cpu) } else { None }
}

fn pin_leader() -> bool {
    let mascara = 1u64;
    if unsafe { sched_setaffinity(0, 8, &mascara) } != 0 { return false; }
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if cpu_actual() == Some(0) { return true; }
        thread::yield_now();
    }
    false
}

extern "C" fn worker(_: *mut c_void) -> *mut c_void {
    INITIAL_AP_CPU.store(cpu_actual().unwrap_or(u32::MAX), Ordering::SeqCst);
    READY.store(true, Ordering::SeqCst);
    let mut previous = 0;
    loop {
        if STOP.load(Ordering::SeqCst) { break; }
        let command = COMMAND.load(Ordering::SeqCst);
        if command == previous { std::hint::spin_loop(); continue; }
        let address = ADDRESS.load(Ordering::SeqCst);
        EXPECTED_ADDRESS.store(address, Ordering::SeqCst);
        FAULT_CODE.store(0, Ordering::SeqCst);
        let before = FAULTS.load(Ordering::SeqCst);
        ACCESS_ACTIVE.store(true, Ordering::SeqCst);
        let value = unsafe { t033_smp_load(address as *const u8) };
        ACCESS_ACTIVE.store(false, Ordering::SeqCst);
        let after = FAULTS.load(Ordering::SeqCst);
        VALUE.store(value, Ordering::SeqCst);
        FAULTS_DELTA.store(after.wrapping_sub(before), Ordering::SeqCst);
        OBSERVED_CODE.store(FAULT_CODE.load(Ordering::SeqCst), Ordering::SeqCst);
        previous = command;
        ACK.store(command, Ordering::SeqCst);
    }
    CPU_AP_FINAL.store(cpu_actual().unwrap_or(u32::MAX), Ordering::SeqCst);
    std::ptr::null_mut()
}

fn create_worker() -> Option<usize> {
    let mut attr = PthreadAttr([0; 56]);
    let mut tid = 0usize;
    let mascara = 2u64;
    if unsafe { pthread_attr_init(&mut attr) } != 0 { return None; }
    let affinity = unsafe { pthread_attr_setaffinity_np(&mut attr, 8, &mascara) };
    let rc = if affinity == 0 { unsafe { pthread_create(&mut tid, &attr, worker, std::ptr::null_mut()) } } else { affinity };
    unsafe { pthread_attr_destroy(&mut attr); }
    if rc != 0 { return None; }
    let deadline = Instant::now() + Duration::from_secs(5);
    while !READY.load(Ordering::SeqCst) && Instant::now() < deadline { thread::yield_now(); }
    if !READY.load(Ordering::SeqCst) || INITIAL_AP_CPU.load(Ordering::SeqCst) != 1 {
        STOP.store(true, Ordering::SeqCst);
        unsafe { pthread_join(tid, std::ptr::null_mut()); }
        return None;
    }
    Some(tid)
}

#[derive(Clone, Copy)]
struct Read { value: u32, code: i32, faults: u32 }

fn read_ap(dir: *mut c_void) -> Result<Read, &'static str> {
    let previous = COMMAND.load(Ordering::SeqCst);
    if previous == u32::MAX { return Err("demasiadas órdenes"); }
    ADDRESS.store(dir as usize, Ordering::SeqCst);
    let next_command = previous + 1;
    COMMAND.store(next_command, Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(5);
    while ACK.load(Ordering::SeqCst) != next_command {
        if Instant::now() >= deadline { return Err("trabajador sin respuesta"); }
        std::hint::spin_loop();
    }
    Ok(Read {
        value: VALUE.load(Ordering::SeqCst),
        code: OBSERVED_CODE.load(Ordering::SeqCst),
        faults: FAULTS_DELTA.load(Ordering::SeqCst),
    })
}

fn ap_value(mode: &str, phase: &str, dir: *mut c_void, expected: u32) -> bool {
    match read_ap(dir) {
        Ok(r) if r.value == expected && r.code == 0 && r.faults == 0 => true,
        Ok(r) => {
            eprintln!("[T033-SMP-ERROR] modo={mode} fase={phase} esperado=valor:{expected} observado=valor:{},codigo:{},faltas:{}", r.value, r.code, r.faults);
            false
        }
        Err(e) => { eprintln!("[T033-SMP-ERROR] modo={mode} fase={phase} {e}"); false }
    }
}

fn ap_fault(mode: &str, phase: &str, dir: *mut c_void, expected: i32) -> bool {
    match read_ap(dir) {
        Ok(r) if r.value == FAULT && r.code == expected && r.faults == 1 => true,
        Ok(r) => {
            eprintln!("[T033-SMP-ERROR] modo={mode} fase={phase} esperado=senal:11,codigo:{expected} observado=valor:{},codigo:{},faltas:{}", r.value, r.code, r.faults);
            false
        }
        Err(e) => { eprintln!("[T033-SMP-ERROR] modo={mode} fase={phase} {e}"); false }
    }
}

fn read_leader(dir: *mut c_void) -> Read {
    // El trabajador está en su bucle de espera; esta lectura sólo la hace CPU 0.
    EXPECTED_ADDRESS.store(dir as usize, Ordering::SeqCst);
    FAULT_CODE.store(0, Ordering::SeqCst);
    let before = FAULTS.load(Ordering::SeqCst);
    ACCESS_ACTIVE.store(true, Ordering::SeqCst);
    let value = unsafe { t033_smp_load(dir as *const u8) };
    ACCESS_ACTIVE.store(false, Ordering::SeqCst);
    Read { value, code: FAULT_CODE.load(Ordering::SeqCst),
              faults: FAULTS.load(Ordering::SeqCst).wrapping_sub(before) }
}

fn pause_frames(mode: &str, phase: &str, a: *mut c_void, b: *mut c_void, c: *mut c_void) {
    if mode != "frames" { return; }
    // Ventana de observación, no control de la corrección: el ejecutor pausa
    // QEMU por QMP y lee las tablas del CR3 a través de memoria física.
    println!("[T033-FRAMES] fase={phase} a=0x{:x} b=0x{:x} c=0x{:x}", a as usize, b as usize, c as usize);
    let _ = io::stdout().flush();
    thread::sleep(Duration::from_secs(2));
}

fn reserve() -> Option<*mut c_void> {
    let p = unsafe { mmap(std::ptr::null_mut(), PAGE, READ_WRITE, PRIVATE | ANONYMOUS, -1, 0) };
    if p as isize == -1 || p.is_null() { None } else { Some(p) }
}

fn remapear(dir: *mut c_void) -> bool {
    unsafe { mmap(dir, PAGE, READ_WRITE, PRIVATE | ANONYMOUS | FIXED, -1, 0) == dir }
}

unsafe fn set(dir: *mut c_void, value: u8) { (dir as *mut u8).write_volatile(value); }
unsafe fn get(dir: *mut c_void) -> u8 { (dir as *const u8).read_volatile() }

fn test_munmap(mode: &str, control: bool) -> bool {
    let (a, b, c) = match (reserve(), reserve(), reserve()) {
        (Some(a), Some(b), Some(c)) if a != b && a != c && b != c => (a, b, c),
        _ => { eprintln!("[T033-SMP-ERROR] modo={mode} reservas distintas fallaron"); return false; }
    };
    unsafe { set(a, 49); }
    if !ap_value(mode, "presente", a, 49) { return false; }
    println!("[T033-SMP] modo={mode} fase=presente valor=49");
    let _ = io::stdout().flush();
    pause_frames(mode, "antes", a, b, c);
    if !control && unsafe { munmap(a, PAGE) } != 0 {
        eprintln!("[T033-SMP-ERROR] modo={mode} munmap inicial falló"); return false;
    }
    // B y C ya estaban reservadas en direcciones distintas pero sin tocar.
    // Al tocar B tras munmap existe una oportunidad de reutilizar el marco;
    // no se presupone ni se afirma que el asignador haya elegido ese marco.
    unsafe { set(b, 183); }
    pause_frames(mode, "liberada", a, b, c);
    if !ap_fault(mode, "desmapeada", a, MAPERR) { return false; }
    println!("[T033-SMP] modo={mode} fase=desmapeada senal=11 codigo=1 direccion=correcta faltas=1");
    if !remapear(a) { eprintln!("[T033-SMP-ERROR] modo={mode} MAP_FIXED inicial falló"); return false; }
    if !ap_value(mode, "remapeada-cero", a, 0) { return false; }
    unsafe { set(a, 90); }
    if !ap_value(mode, "remapeada-nueva", a, 90) || unsafe { get(b) } != 183 {
        eprintln!("[T033-SMP-ERROR] modo={mode} aislamiento de B falló"); return false;
    }
    println!("[T033-SMP] modo={mode} fase=remapeada inicial=0 nueva=90 candidata=183 aislada=si");
    let _ = io::stdout().flush();
    pause_frames(mode, "remapeada", a, b, c);
    // La última lectura de A calienta de nuevo su traducción en CPU 1. Ahora
    // CPU 0 desmapea y vuelve a mapear ANTES de que CPU 1 acceda a A: no se
    // intercala el sondeo de SIGSEGV, que podría por sí mismo alterar la TLB.
    if unsafe { munmap(a, PAGE) } != 0 { eprintln!("[T033-SMP-ERROR] modo={mode} segundo munmap falló"); return false; }
    unsafe { set(c, 195); }
    pause_frames(mode, "segunda-liberada", a, b, c);
    if !remapear(a) { eprintln!("[T033-SMP-ERROR] modo={mode} MAP_FIXED directo falló"); return false; }
    if !ap_value(mode, "directa-cero", a, 0) { return false; }
    unsafe { set(a, 109); }
    if !ap_value(mode, "directa-nueva", a, 109) || unsafe { get(b) } != 183 || unsafe { get(c) } != 195 {
        eprintln!("[T033-SMP-ERROR] modo={mode} aislamiento de B/C falló"); return false;
    }
    println!("[T033-SMP] modo={mode} fase=remapeo-directo inicial=0 nueva=109 candidatas=183,195 aisladas=si");
    pause_frames(mode, "segunda-remapeada", a, b, c);
    if unsafe { munmap(a, PAGE) } != 0 || unsafe { munmap(b, PAGE) } != 0 || unsafe { munmap(c, PAGE) } != 0 {
        eprintln!("[T033-SMP-ERROR] modo={mode} limpieza falló"); return false;
    }
    true
}

fn test_protection(mode: &str, control: bool) -> bool {
    let a = match reserve() { Some(p) => p, None => { eprintln!("[T033-SMP-ERROR] modo={mode} reserva falló"); return false; } };
    unsafe { set(a, 77); }
    if !ap_value(mode, "presente", a, 77) { return false; }
    println!("[T033-SMP] modo={mode} fase=presente valor=77");
    let _ = io::stdout().flush();
    if !control && unsafe { mprotect(a, PAGE, NO_ACCESS) } != 0 {
        eprintln!("[T033-SMP-ERROR] modo={mode} mprotect PROT_NONE falló"); return false;
    }
    if !ap_fault(mode, "protegida", a, ACCERR) { return false; }
    println!("[T033-SMP] modo={mode} fase=protegida senal=11 codigo=2 direccion=correcta faltas=1");
    if unsafe { mprotect(a, PAGE, READ_WRITE) } != 0 || !ap_value(mode, "restaurada", a, 77) {
        eprintln!("[T033-SMP-ERROR] modo={mode} restauración falló"); return false;
    }
    println!("[T033-SMP] modo={mode} fase=restaurada valor=77");
    if unsafe { munmap(a, PAGE) } != 0 { eprintln!("[T033-SMP-ERROR] modo={mode} limpieza falló"); return false; }
    true
}

fn test_protection_local(mode: &str, control: bool) -> bool {
    let a = match reserve() { Some(p) => p, None => { eprintln!("[T033-SMP-ERROR] modo={mode} reserva falló"); return false; } };
    unsafe { set(a, 77); }
    let initial = read_leader(a);
    if initial.value != 77 || initial.code != 0 || initial.faults != 0 {
        eprintln!("[T033-SMP-ERROR] modo={mode} lectura local inicial incorrecta"); return false;
    }
    println!("[T033-SMP] modo={mode} fase=presente-local valor=77");
    let _ = io::stdout().flush();
    if !control && unsafe { mprotect(a, PAGE, NO_ACCESS) } != 0 {
        eprintln!("[T033-SMP-ERROR] modo={mode} mprotect PROT_NONE falló"); return false;
    }
    let r = read_leader(a);
    if r.value != FAULT || r.code != ACCERR || r.faults != 1 {
        eprintln!("[T033-SMP-ERROR] modo={mode} fase=protegida-local esperado=senal:11,codigo:2 observado=valor:{},codigo:{},faltas:{}", r.value, r.code, r.faults);
        return false;
    }
    println!("[T033-SMP] modo={mode} fase=protegida-local senal=11 codigo=2 direccion=correcta faltas=1");
    if unsafe { mprotect(a, PAGE, READ_WRITE) } != 0 {
        eprintln!("[T033-SMP-ERROR] modo={mode} restauración falló"); return false;
    }
    let after = read_leader(a);
    if after.value != 77 || after.code != 0 || after.faults != 0 {
        eprintln!("[T033-SMP-ERROR] modo={mode} lectura local restaurada incorrecta"); return false;
    }
    println!("[T033-SMP] modo={mode} fase=restaurada-local valor=77");
    if unsafe { munmap(a, PAGE) } != 0 { eprintln!("[T033-SMP-ERROR] modo={mode} limpieza falló"); return false; }
    true
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("");
    if args.len() != 1 || !matches!(mode, "munmap" | "control-munmap" | "protection" | "control-protection" | "frames" | "protection-local" | "control-protection-local") {
        eprintln!("[T033-SMP-ERROR] uso: t033_smp munmap|control-munmap|protection|control-protection|frames|protection-local|control-protection-local"); process::exit(2);
    }
    if !install_handler() || !pin_leader() { eprintln!("[T033-SMP-ERROR] modo={mode} manejador o CPU líder falló"); process::exit(3); }
    let tid = match create_worker() { Some(t) => t, None => { eprintln!("[T033-SMP-ERROR] modo={mode} trabajador CPU 1 falló"); process::exit(4); } };
    println!("[T033-SMP] modo={mode} inicio cpu_leader=0 cpu_ap=1 paginas=1");
    let _ = io::stdout().flush();
    let ok = match mode {
        "munmap" => test_munmap(mode, false),
        "control-munmap" => test_munmap(mode, true),
        "protection" => test_protection(mode, false),
        "control-protection" => test_protection(mode, true),
        "frames" => test_munmap(mode, false),
        "protection-local" => test_protection_local(mode, false),
        "control-protection-local" => test_protection_local(mode, true),
        _ => false,
    };
    STOP.store(true, Ordering::SeqCst);
    if unsafe { pthread_join(tid, std::ptr::null_mut()) } != 0 {
        eprintln!("[T033-SMP-ERROR] modo={mode} pthread_join falló"); process::exit(5);
    }
    if cpu_actual() != Some(0) || CPU_AP_FINAL.load(Ordering::SeqCst) != 1 {
        eprintln!("[T033-SMP-ERROR] modo={mode} CPU final distinta"); process::exit(6);
    }
    println!("[T033-SMP] modo={mode} fin cpu_leader=0 cpu_ap=1");
    if !ok { process::exit(1); }
    println!("[T033-SMP] PASS modo={mode}");
}
