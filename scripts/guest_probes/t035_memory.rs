// T-035: ciclo de vida de páginas anónimas tras PROT_NONE. Sólo ABI Linux x86-64.
// Compilar: rustc -O -C target-feature=+crt-static -C strip=symbols
//           scripts/guest_probes/t035_memory.rs -o build/packages/t035_memory
// Los modos control-* omiten deliberadamente una operación y DEBEN salir 1.
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::{env, process};

// El manejador acepta sólo el RIP y la dirección de la carga de prueba.
core::arch::global_asm!(
    ".text",
    ".global t035_load",
    "t035_load:",
    ".global t035_instruction",
    "t035_instruction:",
    "movzx eax, byte ptr [rdi]",
    "ret",
    ".global t035_continuation",
    "t035_continuation:",
    "mov eax, 256",
    "ret",
    ".global t035_save",
    "t035_save:",
    ".global t035_write_instruction",
    "t035_write_instruction:",
    "mov byte ptr [rdi], sil",
    "ret",
    ".global t035_restorer",
    "t035_restorer:",
    "mov rax, 15",
    "syscall",
    "ud2",
);

extern "C" {
    fn t035_load(p: *const u8) -> u32;
    fn t035_save(p: *mut u8, v: u32);
    static t035_instruction: u8;
    static t035_write_instruction: u8;
    static t035_continuation: u8;
    static t035_restorer: u8;
}

#[repr(C)]
struct KernelAction { handler: usize, flags: u64, restorer: usize, mascara: u64 }
static ACTIVE: AtomicBool = AtomicBool::new(false);
static EXPECTED_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static SIGNAL_CODE: AtomicI32 = AtomicI32::new(0);
static SIGNAL_FAULTS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn receive_segv(sig: i32, info: *mut c_void, context: *mut c_void) {
    if sig != 11 || info.is_null() || context.is_null() || !ACTIVE.load(Ordering::SeqCst) { _exit(90); }
    let si = info as *const u8;
    let address = (si.add(16) as *const usize).read_volatile();
    let rip = (context as *mut u8).add(168) as *mut usize;
    let instruction = rip.read_volatile();
    if address != EXPECTED_ADDRESS.load(Ordering::SeqCst)
        || (instruction != std::ptr::addr_of!(t035_instruction) as usize
            && instruction != std::ptr::addr_of!(t035_write_instruction) as usize) { _exit(91); }
    SIGNAL_CODE.store((si.add(8) as *const i32).read_volatile(), Ordering::SeqCst);
    SIGNAL_FAULTS.fetch_add(1, Ordering::SeqCst);
    rip.write_volatile(std::ptr::addr_of!(t035_continuation) as usize);
}

fn install_segv() -> bool {
    let a = KernelAction { handler: receive_segv as *const () as usize, flags: 0x0400_0004,
        restorer: std::ptr::addr_of!(t035_restorer) as usize, mascara: 0 };
    unsafe { syscall(13, 11i32, &a as *const KernelAction, std::ptr::null_mut::<c_void>(), 8usize) == 0 }
}

const PAGE: usize = 4096;
const PROT_NONE: i32 = 0;
const PROT_READ: i32 = 1;
const PROT_RW: i32 = 3;
const MAP_PRIVATE: i32 = 2;
const MAP_FIXED: i32 = 16;
const MAP_ANONYMOUS: i32 = 32;
const MADV_DONTNEED: i32 = 4;
const EFAULT: i32 = 14;
const ENOMEM: i32 = 12;

extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn madvise(addr: *mut c_void, len: usize, advice: i32) -> i32;
    fn syscall(num: i64, ...) -> i64;
    fn __errno_location() -> *mut i32;
    fn _exit(code: i32) -> !;
}

fn errno() -> i32 { unsafe { *__errno_location() } }
fn clear_errno() { unsafe { *__errno_location() = 0; } }
fn error(mode: &str, phase: &str, expected: &str, observed: &str) -> bool {
    println!("[T035-ERROR] modo={mode} fase={phase} esperado={expected} observado={observed}");
    false
}
fn operation_failure(mode: &str, phase: &str) -> bool {
    error(mode, phase, "rc:0", &format!("rc:-1,errno:{}", errno()))
}
fn reserve(mode: &str) -> Option<*mut c_void> {
    let p = unsafe { mmap(std::ptr::null_mut(), PAGE, PROT_RW, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0) };
    if p as usize == usize::MAX || p.is_null() {
        error(mode, "mmap", "direccion-valida", &format!("errno:{}", errno()));
        return None;
    }
    unsafe { (p as *mut u8).write_volatile(77); }
    Some(p)
}
fn protect(mode: &str, p: *mut c_void, prot: i32) -> bool {
    if unsafe { mprotect(p, PAGE, prot) } != 0 { return operation_failure(mode, "mprotect"); }
    true
}
fn clean_up(p: *mut c_void) { unsafe { munmap(p, PAGE); } }
fn byte(p: *mut c_void) -> u8 { unsafe { (p as *const u8).read_volatile() } }

fn desmapear(mode: &str, control: bool) -> bool {
    let p = match reserve(mode) { Some(p) => p, None => return false };
    if !protect(mode, p, PROT_NONE) { clean_up(p); return false; }
    if !control && unsafe { munmap(p, PAGE) } != 0 { return operation_failure(mode, "munmap"); }
    clear_errno();
    let rc = unsafe { mprotect(p, PAGE, PROT_READ) };
    let e = if rc == -1 { errno() } else { 0 };
    if rc != -1 || e != ENOMEM {
        clean_up(p);
        return error(mode, "desmapeada", "rc:-1,errno:12", &format!("rc:{rc},errno:{e}"));
    }
    println!("[T035] modo={mode} fase=desmapeada rc=-1 errno=12");
    let remapped = unsafe { mmap(p, PAGE, PROT_RW, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0) };
    if remapped != p { return error(mode, "remapeo", "misma-direccion", &format!("direccion:{:x}", remapped as usize)); }
    let initial = byte(p);
    if initial != 0 { clean_up(p); return error(mode, "remapeo", "valor:0", &format!("valor:{initial}")); }
    unsafe { (p as *mut u8).write_volatile(42); }
    println!("[T035] modo={mode} fase=remapeada inicial=0 nueva=42");
    clean_up(p);
    true
}

fn replace(mode: &str, control: bool) -> bool {
    let p = match reserve(mode) { Some(p) => p, None => return false };
    if !protect(mode, p, PROT_NONE) { clean_up(p); return false; }
    if !control {
        let remapped = unsafe { mmap(p, PAGE, PROT_RW, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0) };
        if remapped != p { return error(mode, "map-fixed", "misma-direccion", &format!("direccion:{:x}", remapped as usize)); }
    } else if !protect(mode, p, PROT_READ) {
        clean_up(p); return false;
    }
    let initial = byte(p);
    if initial != 0 { clean_up(p); return error(mode, "map-fixed", "valor:0", &format!("valor:{initial}")); }
    unsafe { (p as *mut u8).write_volatile(99); }
    println!("[T035] modo={mode} fase=map-fixed inicial=0 nueva=99");
    if unsafe { munmap(p, PAGE) } != 0 { return operation_failure(mode, "munmap"); }
    clear_errno();
    let rc = unsafe { mprotect(p, PAGE, PROT_READ) };
    let e = if rc == -1 { errno() } else { 0 };
    if rc != -1 || e != ENOMEM { return error(mode, "limpieza", "rc:-1,errno:12", &format!("rc:{rc},errno:{e}")); }
    println!("[T035] modo={mode} fase=limpieza rc=-1 errno=12");
    true
}

fn bifurcar(mode: &str, control: bool) -> bool {
    let p = match reserve(mode) { Some(p) => p, None => return false };
    if !protect(mode, p, PROT_NONE) { clean_up(p); return false; }
    if control {
        if !protect(mode, p, PROT_RW) { clean_up(p); return false; }
        unsafe { (p as *mut u8).write_volatile(99); }
    } else {
        let child = unsafe { syscall(57) }; // fork real
        if child == 0 {
            let ok = unsafe { mprotect(p, PAGE, PROT_RW) } == 0 && byte(p) == 77;
            if !ok { unsafe { _exit(71); } }
            unsafe { (p as *mut u8).write_volatile(99); _exit(0); }
        }
        if child < 0 { clean_up(p); return error(mode, "fork", "pid-positivo", &format!("errno:{}", errno())); }
        let mut status: i32 = -1;
        let received = unsafe { syscall(61, child, &mut status as *mut i32, 0i32, 0usize) }; // wait4
        if received != child || status != 0 {
            clean_up(p);
            return error(mode, "hijo", "pid-correcto,estado:0", &format!("pid:{received},esperado:{child},estado:{status}"));
        }
        println!("[T035] modo={mode} fase=hijo estado=0");
    }
    if !protect(mode, p, PROT_READ) { clean_up(p); return false; }
    let parent = byte(p);
    if parent != 77 { clean_up(p); return error(mode, "aislamiento", "valor:77", &format!("valor:{parent}")); }
    println!("[T035] modo={mode} fase=aislamiento padre=77 hijo=99");
    clean_up(p);
    true
}

fn discard(mode: &str, control: bool, previous: i32) -> bool {
    let p = match reserve(mode) { Some(p) => p, None => return false };
    if !protect(mode, p, previous) { clean_up(p); return false; }
    if !control && unsafe { madvise(p, PAGE, MADV_DONTNEED) } != 0 { clean_up(p); return operation_failure(mode, "madvise"); }
    if !protect(mode, p, PROT_READ) { clean_up(p); return false; }
    let value = byte(p);
    if value != 0 { clean_up(p); return error(mode, "descarte", "valor:0", &format!("valor:{value}")); }
    println!("[T035] modo={mode} fase=descarte valor=0");
    clean_up(p);
    true
}

fn user_buffer(mode: &str, control: bool, read: bool) -> bool {
    let p = match reserve(mode) { Some(p) => p, None => return false };
    if !control && !protect(mode, p, if read { PROT_READ } else { PROT_NONE }) { clean_up(p); return false; }
    let mut fds = [-1i32; 2];
    if unsafe { syscall(22, fds.as_mut_ptr()) } != 0 { clean_up(p); return operation_failure(mode, "pipe"); }
    clear_errno();
    let rc = unsafe { syscall(1, fds[1], p, 1usize) }; // write lee la dirección de usuario
    let e = if rc == -1 { errno() } else { 0 };
    let valid = if read { rc == 1 } else { rc == -1 && e == EFAULT };
    if !valid {
        unsafe { syscall(3, fds[0]); syscall(3, fds[1]); }
        clean_up(p);
        return error(mode, "write", if read { "rc:1,errno:0" } else { "rc:-1,errno:14" }, &format!("rc:{rc},errno:{e}"));
    }
    if read {
        let mut value = 0u8;
        let n = unsafe { syscall(0, fds[0], &mut value as *mut u8, 1usize) };
        if n != 1 || value != 77 {
            unsafe { syscall(3, fds[0]); syscall(3, fds[1]); }
            clean_up(p);
            return error(mode, "lectura-pipe", "rc:1,valor:77", &format!("rc:{n},valor:{value}"));
        }
        println!("[T035] modo={mode} fase=write rc=1 valor=77");
    } else {
        println!("[T035] modo={mode} fase=write rc=-1 errno=14");
    }
    unsafe { syscall(3, fds[0]); syscall(3, fds[1]); }
    clean_up(p);
    true
}

// La página nunca se materializa antes de la lectura. Compara una reserva
// PROT_NONE contra una página válida y otra realmente desmapeada.
fn lazy_reserve(mode: &str, control: u8, fixed_stack: bool) -> bool {
    if !install_segv() { return error(mode, "sigaction", "rc:0", &format!("errno:{}", errno())); }
    let prot = if control == 1 { PROT_RW } else { PROT_NONE };
    // En Portix: comienzo del área potencial de crecimiento de pila, más una
    // página. MAP_FIXED afecta sólo a este proceso de prueba independiente.
    let address = if fixed_stack { (0x7f00_0000_0000usize - 8 * 1024 * 1024 + PAGE) as *mut c_void } else { std::ptr::null_mut() };
    let flags = MAP_PRIVATE | MAP_ANONYMOUS | if fixed_stack { MAP_FIXED } else { 0 };
    let p = unsafe { mmap(address, PAGE, prot, flags, -1, 0) };
    if p.is_null() || p as usize == usize::MAX { return error(mode, "mmap", "direccion-valida", &format!("errno:{}", errno())); }
    if fixed_stack && p != address { clean_up(p); return error(mode, "mmap", "direccion-fija", &format!("direccion:{:x}", p as usize)); }
    if control == 2 && unsafe { munmap(p, PAGE) } != 0 { return operation_failure(mode, "munmap"); }
    EXPECTED_ADDRESS.store(p as usize, Ordering::SeqCst);
    SIGNAL_CODE.store(0, Ordering::SeqCst);
    SIGNAL_FAULTS.store(0, Ordering::SeqCst);
    ACTIVE.store(true, Ordering::SeqCst);
    let value = unsafe { t035_load(p as *const u8) };
    ACTIVE.store(false, Ordering::SeqCst);
    let code = SIGNAL_CODE.load(Ordering::SeqCst);
    let faults = SIGNAL_FAULTS.load(Ordering::SeqCst);
    if value != 256 || code != 2 || faults != 1 {
        if control != 2 { clean_up(p); }
        return error(mode, "lectura", "senal:11,codigo:2,faltas:1", &format!("valor:{value},codigo:{code},faltas:{faults}"));
    }
    println!("[T035] modo={mode} fase=lectura senal=11 codigo=2 faltas=1 direccion=correcta");
    if !protect(mode, p, PROT_RW) { clean_up(p); return false; }
    let initial = byte(p);
    if initial != 0 { clean_up(p); return error(mode, "restauracion", "valor:0", &format!("valor:{initial}")); }
    unsafe { (p as *mut u8).write_volatile(77); }
    println!("[T035] modo={mode} fase=restauracion inicial=0 nueva=77");
    clean_up(p);
    true
}

// Comprobación específica del mecanismo de pila de Portix: no sustituye una
// comparación con Linux, cuyo mapa y política de crecimiento son diferentes.
fn growing_stack(mode: &str) -> bool {
    if !install_segv() { return error(mode, "sigaction", "rc:0", &format!("errno:{}", errno())); }
    let p = (0x7f00_0000_0000usize - 8 * 1024 * 1024 + PAGE) as *mut c_void;
    clear_errno();
    let rc = unsafe { mprotect(p, PAGE, PROT_READ) };
    let e = if rc == -1 { errno() } else { 0 };
    if rc != -1 || e != ENOMEM { return error(mode, "precondicion", "rc:-1,errno:12", &format!("rc:{rc},errno:{e}")); }
    EXPECTED_ADDRESS.store(p as usize, Ordering::SeqCst);
    SIGNAL_CODE.store(0, Ordering::SeqCst);
    SIGNAL_FAULTS.store(0, Ordering::SeqCst);
    ACTIVE.store(true, Ordering::SeqCst);
    let value = unsafe { t035_load(p as *const u8) };
    ACTIVE.store(false, Ordering::SeqCst);
    let code = SIGNAL_CODE.load(Ordering::SeqCst);
    let faults = SIGNAL_FAULTS.load(Ordering::SeqCst);
    if value != 0 || code != 0 || faults != 0 {
        return error(mode, "crecimiento", "valor:0,codigo:0,faltas:0", &format!("valor:{value},codigo:{code},faltas:{faults}"));
    }
    unsafe { (p as *mut u8).write_volatile(77); }
    println!("[T035] modo={mode} fase=crecimiento inicial=0 nueva=77");
    if unsafe { munmap(p, PAGE) } != 0 { return operation_failure(mode, "munmap"); }
    true
}

// Página ya materializada (contenido 77) y después protegida: en x86-64 una
// página PRESENTE siempre se puede LEER aunque no sea escribible, así que una
// lectura exitosa tras PROT_NONE significa que la protección no existe.
fn protected_materialized(mode: &str) -> bool {
    if !install_segv() { return error(mode, "sigaction", "rc:0", &format!("errno:{}", errno())); }
    let p = match reserve(mode) { Some(p) => p, None => return false };
    if byte(p) != 77 { clean_up(p); return error(mode, "materializada", "valor:77", &format!("valor:{}", byte(p))); }
    println!("[T035] modo={mode} fase=materializada valor=77");
    if !protect(mode, p, PROT_NONE) { clean_up(p); return false; }
    if let Some(fault) = access(mode, p, false, "lectura-prohibida") { clean_up(p); return fault; }
    if !protect(mode, p, PROT_READ) { clean_up(p); return false; }
    let kept = byte(p);
    if kept != 77 { clean_up(p); return error(mode, "lectura-permitida", "valor:77", &format!("valor:{kept}")); }
    println!("[T035] modo={mode} fase=lectura-permitida valor=77");
    if let Some(fault) = access(mode, p, true, "escritura-prohibida") { clean_up(p); return fault; }
    if !protect(mode, p, PROT_RW) { clean_up(p); return false; }
    if byte(p) != 77 { clean_up(p); return error(mode, "restauracion", "inicial:77", &format!("inicial:{}", byte(p))); }
    unsafe { t035_save(p as *mut u8, 88); }
    if byte(p) != 88 { clean_up(p); return error(mode, "escritura-permitida", "nueva:88", &format!("nueva:{}", byte(p))); }
    println!("[T035] modo={mode} fase=restauracion inicial=77 nueva=88");
    clean_up(p);
    true
}

// Devuelve Some(false-con-mensaje) si el acceso NO produjo la señal esperada.
fn access(mode: &str, p: *mut c_void, write: bool, phase: &str) -> Option<bool> {
    EXPECTED_ADDRESS.store(p as usize, Ordering::SeqCst);
    SIGNAL_CODE.store(0, Ordering::SeqCst);
    SIGNAL_FAULTS.store(0, Ordering::SeqCst);
    ACTIVE.store(true, Ordering::SeqCst);
    let value = if write { unsafe { t035_save(p as *mut u8, 88) }; 256 } else { unsafe { t035_load(p as *const u8) } };
    ACTIVE.store(false, Ordering::SeqCst);
    let code = SIGNAL_CODE.load(Ordering::SeqCst);
    let faults = SIGNAL_FAULTS.load(Ordering::SeqCst);
    if value != 256 || code != 2 || faults != 1 {
        return Some(error(mode, phase, "senal:11,codigo:2,faltas:1", &format!("valor:{value},codigo:{code},faltas:{faults}")));
    }
    println!("[T035] modo={mode} fase={phase} senal=11 codigo=2 faltas=1 direccion=correcta");
    None
}

fn invalid_write(mode: &str, control: bool, socket: bool, partial: bool) -> bool {
    let p = unsafe { mmap(std::ptr::null_mut(), PAGE * 2, PROT_RW, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0) };
    if p as usize == usize::MAX || p.is_null() { return error(mode, "mmap", "direccion-valida", &format!("errno:{}", errno())); }
    unsafe { std::ptr::write_bytes(p as *mut u8, 90, PAGE); }
    let second = unsafe { (p as *mut u8).add(PAGE) };
    if !control && unsafe { munmap(second as *mut c_void, PAGE) } != 0 {
        clean_up(p); return operation_failure(mode, "munmap");
    }
    let mut fds = [-1i32; 2];
    let created = if socket { unsafe { syscall(53, 1i32, 1i32, 0i32, fds.as_mut_ptr()) } }
                 else { unsafe { syscall(22, fds.as_mut_ptr()) } };
    if created != 0 {
        clean_up(p); if control { unsafe { munmap(second as *mut c_void, PAGE); } }
        return operation_failure(mode, if socket { "socketpair" } else { "pipe" });
    }
    let (read, write) = if socket { (fds[1], fds[0]) } else { (fds[0], fds[1]) };
    let origin = if partial { unsafe { second.sub(128) } } else { second };
    let length = if partial { 256usize } else { 1usize };
    clear_errno();
    let rc = unsafe { syscall(1, write, origin, length) };
    let e = if rc == -1 { errno() } else { 0 };
    if rc != -1 || e != EFAULT {
        unsafe { syscall(3, fds[0]); syscall(3, fds[1]); }
        clean_up(p); if control { unsafe { munmap(second as *mut c_void, PAGE); } }
        return error(mode, "write-invalida", "rc:-1,errno:14", &format!("rc:{rc},errno:{e}"));
    }
    // Un fallo del primer bloque no debe insertar datos en el receptor.
    if unsafe { syscall(72, read, 4i32, 0x800i32) } != 0 {
        unsafe { syscall(3, fds[0]); syscall(3, fds[1]); }
        clean_up(p); return operation_failure(mode, "fcntl");
    }
    let mut value = 0u8;
    clear_errno();
    let received = unsafe { syscall(0, read, &mut value as *mut u8, 1usize) };
    let er = if received == -1 { errno() } else { 0 };
    unsafe { syscall(3, fds[0]); syscall(3, fds[1]); }
    clean_up(p); if control { unsafe { munmap(second as *mut c_void, PAGE); } }
    if received != -1 || er != 11 {
        return error(mode, "receptor-vacio", "rc:-1,errno:11", &format!("rc:{received},errno:{er}"));
    }
    println!("[T035] modo={mode} fase=write-invalida rc=-1 errno=14 receptor-vacio=si");
    true
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("");
    if args.len() != 1 || !matches!(mode, "control-munmap" | "munmap" | "control-fixed" | "fixed" |
        "control-fork" | "fork" | "control-madvise" | "madvise" | "control-madvise-ro" | "madvise-ro" |
        "control-madvise-rw" | "madvise-rw" | "control-user" | "user" | "user-read" |
        "control-pipe" | "pipe-invalid" | "control-socket" | "socket-invalid" |
        "control-pipe-partial" | "pipe-partial" | "control-socket-partial" | "socket-partial" |
        "lazy" | "control-lazy-accessible" | "control-lazy-unmapped" |
        "guarded-stack" | "control-stack-accessible" | "growing-stack" | "guarded-materialized") {
        eprintln!("[T035-ERROR] modo inválido"); process::exit(2);
    }
    println!("[T035] modo={mode} inicio");
    let ok = match mode {
        "control-munmap" => desmapear(mode, true),
        "munmap" => desmapear(mode, false),
        "control-fixed" => replace(mode, true),
        "fixed" => replace(mode, false),
        "control-fork" => bifurcar(mode, true),
        "fork" => bifurcar(mode, false),
        "control-madvise" => discard(mode, true, PROT_NONE),
        "madvise" => discard(mode, false, PROT_NONE),
        "control-madvise-ro" => discard(mode, true, PROT_READ),
        "madvise-ro" => discard(mode, false, PROT_READ),
        "control-madvise-rw" => discard(mode, true, PROT_RW),
        "madvise-rw" => discard(mode, false, PROT_RW),
        "control-user" => user_buffer(mode, true, false),
        "user" => user_buffer(mode, false, false),
        "user-read" => user_buffer(mode, false, true),
        "control-pipe" => invalid_write(mode, true, false, false),
        "pipe-invalid" => invalid_write(mode, false, false, false),
        "control-socket" => invalid_write(mode, true, true, false),
        "socket-invalid" => invalid_write(mode, false, true, false),
        "control-pipe-partial" => invalid_write(mode, true, false, true),
        "pipe-partial" => invalid_write(mode, false, false, true),
        "control-socket-partial" => invalid_write(mode, true, true, true),
        "socket-partial" => invalid_write(mode, false, true, true),
        "lazy" => lazy_reserve(mode, 0, false),
        "control-lazy-accessible" => lazy_reserve(mode, 1, false),
        "control-lazy-unmapped" => lazy_reserve(mode, 2, false),
        "guarded-stack" => lazy_reserve(mode, 0, true),
        "control-stack-accessible" => lazy_reserve(mode, 1, true),
        "growing-stack" => growing_stack(mode),
        "guarded-materialized" => protected_materialized(mode),
        _ => false,
    };
    println!("[T035] modo={mode} fin");
    if !ok { process::exit(1); }
    println!("[T035] PASS modo={mode}");
}
