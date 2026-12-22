// userland/bin/abi-portix/src/border.rs — [T-058] prueba de armonía 5 de RFC-0012 §9
//
// `abi-portix border`: la frontera entre las dos ABI con la personalidad por proceso.
// Este programa es nativo (lleva la nota «Portix» del linker.ld común). Escribe en /tmp
// dos ELF mínimos hechos a mano y los lanza con fork+execve:
//
// - `/tmp/frontera-linux`, SIN nota (personalidad linux): pide su pid por `syscall` (39) y
//   luego por `int 0x80` (getpid nativo, 2) y sale por `syscall` (231) con 0 si las dos
//   coinciden (cruce permitido), 1 si `int 0x80` dio -ENOSYS (rechazado) y 2 si otra cosa.
// - `/tmp/frontera-nueva`, con la nota pidiendo la ABI 65535: `execve` tiene que dar ENOEXEC.
//
// En modo `watch` (a) este proceso nativo usa `syscall` y pasa, (b) el ELF de Linux usa
// `int 0x80` y pasa. En `strict` (c) un hijo nativo con `syscall` y (d) el ELF de Linux
// con `int 0x80` reciben -ENOSYS. Cada uno deja su aviso en dmesg (lo cruza la suite con
// los pids que se imprimen) y el modo vuelve al de antes.
//
// [T-283] Hasta T-283 era `abi-linux border`; `abi-linux` es ahora un binario de Linux y la
// sonda, el único nativo que cruza a propósito, vive aquí.

use portix_rt::println;
use portix_rt::syscall::{sys_close, sys_execve, sys_exit, sys_fork, sys_getpid, sys_open, sys_open_mode,
    sys_read, sys_waitpid, sys_write};

/// getpid de Linux (39) por la puerta `syscall` desde este nativo: el cruce a propósito de
/// los pasos (a) y (c).
fn linux_getpid() -> i64 {
    let ret: i64;
    // SAFETY: getpid no toca memoria del proceso; `syscall` destruye RCX y R11.
    unsafe {
        core::arch::asm!("syscall", inlateout("rax") 39i64 => ret,
            lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    ret
}

const LINUX_PATH: &[u8] = b"/tmp/frontera-linux\0";
const NEWER_PATH: &[u8] = b"/tmp/frontera-nueva\0";
const MODE_PATH: &[u8] = b"/proc/sys/portix/abi\0";
const VADDR: u64 = 0x40_0000;

/// getpid por las dos puertas y salida por `syscall` con el veredicto (ver la cabecera).
const PROGRAM: [u8; 48] = [
    0xB8, 39, 0, 0, 0,            // mov eax, 39 (getpid de Linux)
    0x0F, 0x05,                   // syscall
    0x49, 0x89, 0xC4,             // mov r12, rax
    0xB8, 2, 0, 0, 0,             // mov eax, 2 (getpid nativo)
    0xCD, 0x80,                   // int 0x80
    0xBF, 1, 0, 0, 0,             // mov edi, 1
    0x48, 0x83, 0xF8, 0xDA,       // cmp rax, -38
    0x74, 0x0F,                   // je salida
    0xBF, 0, 0, 0, 0,             // mov edi, 0
    0x4C, 0x39, 0xE0,             // cmp rax, r12
    0x74, 0x05,                   // je salida
    0xBF, 2, 0, 0, 0,             // mov edi, 2
    0xB8, 0xE7, 0, 0, 0,          // salida: mov eax, 231 (exit_group de Linux)
];
const EXIT_TAIL: [u8; 2] = [0x0F, 0x05]; // syscall

/// ELF64 estático mínimo: cabecera, PT_LOAD R+X y, con `note`, PT_NOTE «Portix».
fn tiny_elf(out: &mut [u8; 512], note: Option<u32>) -> usize {
    let phnum: u16 = if note.is_some() { 2 } else { 1 };
    let note_at = 64 + 56 * phnum as usize;
    let code_at = note_at + if note.is_some() { 24 } else { 0 };
    let total = code_at + PROGRAM.len() + EXIT_TAIL.len();
    let mut w = Writer { buf: out, at: 0 };
    w.bytes(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    w.u16(2); w.u16(0x3E); w.u32(1);
    w.u64(VADDR + code_at as u64); w.u64(64); w.u64(0); w.u32(0);
    w.u16(64); w.u16(56); w.u16(phnum); w.u16(0); w.u16(0); w.u16(0);
    // PT_LOAD R+X con todo el fichero
    w.u32(1); w.u32(5); w.u64(0); w.u64(VADDR); w.u64(VADDR);
    w.u64(total as u64); w.u64(total as u64); w.u64(0x1000);
    if let Some(version) = note {
        w.u32(4); w.u32(4); w.u64(note_at as u64); w.u64(VADDR + note_at as u64);
        w.u64(VADDR + note_at as u64); w.u64(24); w.u64(24); w.u64(4);
        w.u32(7); w.u32(4); w.u32(1); w.bytes(b"Portix\0\0"); w.u32(version);
    }
    w.bytes(&PROGRAM);
    w.bytes(&EXIT_TAIL);
    w.at
}

struct Writer<'a> { buf: &'a mut [u8; 512], at: usize }
impl Writer<'_> {
    fn bytes(&mut self, b: &[u8]) { self.buf[self.at..self.at + b.len()].copy_from_slice(b); self.at += b.len(); }
    fn u16(&mut self, v: u16) { self.bytes(&v.to_le_bytes()); }
    fn u32(&mut self, v: u32) { self.bytes(&v.to_le_bytes()); }
    fn u64(&mut self, v: u64) { self.bytes(&v.to_le_bytes()); }
}

fn write_file(path: &[u8], data: &[u8], flags: u32, mode: u32) -> bool {
    let fd = sys_open_mode(path.as_ptr(), flags, mode);
    if fd < 0 { return false; }
    let n = sys_write(fd as i32, data.as_ptr(), data.len());
    sys_close(fd as i32);
    n == data.len() as i64
}

fn read_file(path: &[u8], buf: &mut [u8]) -> usize {
    let fd = sys_open(path.as_ptr(), 0);
    if fd < 0 { return 0; }
    let mut total = 0usize;
    while total < buf.len() {
        let n = sys_read(fd as i32, buf[total..].as_mut_ptr(), buf.len() - total);
        if n <= 0 { break; }
        total += n as usize;
    }
    sys_close(fd as i32);
    total
}

fn set_mode(mode: &[u8]) -> bool {
    write_file(MODE_PATH, mode, 1, 0)
}

/// fork + execve de `path`; devuelve (pid del hijo, código de salida o -1).
fn run(path: &[u8], envp: *const *const u8) -> (i64, i32) {
    let argv = [path.as_ptr(), core::ptr::null()];
    let pid = sys_fork();
    if pid == 0 {
        let r = sys_execve(path.as_ptr(), argv.as_ptr() as *const u8, envp as *const u8);
        // Sólo se llega aquí si execve falla: 0 si fue ENOEXEC (lo que se pide a la nota nueva).
        sys_exit(if r == -8 { 0 } else { 100 });
    }
    (pid, wait_code(pid))
}

fn wait_code(pid: i64) -> i32 {
    let mut status = 0i32;
    let w = sys_waitpid(pid as i32, &mut status, 0);
    if w != pid || status & 0x7F != 0 { -1 } else { (status >> 8) & 0xFF }
}

/// Valor de la línea `key` de un texto «Clave:\tvalor».
fn field<'a>(text: &'a str, key: &str) -> &'a str {
    text.lines().find_map(|l| l.strip_prefix(key)).map(str::trim).unwrap_or("?")
}

pub fn check(envp: *const *const u8) -> i32 {
    let mut prev = [0u8; 16];
    let n = read_file(MODE_PATH, &mut prev);
    let prev_mode = match prev[..n].trim_ascii() { b"strict" => &b"strict"[..], _ => &b"watch"[..] };
    let mut elf = [0u8; 512];
    let len = tiny_elf(&mut elf, None);
    let files = write_file(LINUX_PATH, &elf[..len], 0x241, 0o755);
    let len = tiny_elf(&mut elf, Some(0xFFFF));
    let files = files && write_file(NEWER_PATH, &elf[..len], 0x241, 0o755);

    // watch: los dos cruces pasan
    let watch = set_mode(b"watch");
    let me = sys_getpid() as i64;
    let via_linux = linux_getpid();
    let mut st = [0u8; 2048];
    let n = read_file(b"/proc/self/status\0", &mut st);
    let status = core::str::from_utf8(&st[..n]).unwrap_or("");
    let (abi, crossings) = (field(status, "Abi:"), field(status, "AbiCruces:"));
    let (pid_b, code_b) = run(LINUX_PATH, envp);
    let (pid_e, code_e) = run(NEWER_PATH, envp);

    // strict: los dos cruces dan ENOSYS
    let strict = set_mode(b"strict");
    let pid_c = sys_fork();
    if pid_c == 0 {
        let r = linux_getpid();
        sys_exit(if r == -38 { 1 } else { 0 });
    }
    let code_c = wait_code(pid_c);
    let (pid_d, code_d) = run(LINUX_PATH, envp);
    let restored = set_mode(prev_mode);

    println!("[T058] pids a={} b={} c={} d={} e={}", me, pid_b, pid_c, pid_d, pid_e);
    println!("[T058] vigilar: syscall desde portix={} (pid {}), int 0x80 desde linux sale {}; status Abi={} AbiCruces={}",
        via_linux, me, code_b, abi, crossings);
    println!("[T058] estricto: syscall desde portix sale {} (1 = ENOSYS), int 0x80 desde linux sale {} (1 = ENOSYS)",
        code_c, code_d);
    println!("[T058] nota con ABI 65535: el hijo sale {} (0 = execve dio ENOEXEC); modo restaurado a {}",
        code_e, core::str::from_utf8(prev_mode).unwrap_or("?"));
    let ok = files && watch && strict && restored && via_linux == me && code_b == 0 && abi == "portix"
        && crossings == "1" && code_c == 1 && code_d == 1 && code_e == 0;
    if ok {
        println!("[T058-FRONTERA-PASS] vigilar deja pasar y cuenta los dos cruces; estricto los rechaza con ENOSYS; nota nueva -> ENOEXEC");
        0
    } else {
        println!("[T058-FRONTERA-FAIL] la frontera no se comporta como pide RFC-0012 §3");
        1
    }
}
