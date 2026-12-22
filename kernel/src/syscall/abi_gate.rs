//! [T-058, RFC-0005, RFC-0012 §2-§3] Personalidad por proceso y frontera entre las dos ABI.
//!
//! Cada proceso es `portix` o `linux`. Lo decide `execve` (y la carga inicial de un ELF):
//! un ELF con la nota `PT_NOTE` «Portix» de tipo 1 es nativo; cualquier otro, de Linux.
//! `fork`/`clone` la heredan. La puerta válida de un nativo es `int 0x80`; la de Linux,
//! `syscall`. Usar la otra es un cruce de la frontera:
//!
//! - modo `strict` (el de partida desde T-283): devuelve `-ENOSYS`, se cuenta y deja un aviso
//!   en `dmesg` la primera vez que lo hace cada proceso;
//! - modo `watch` (el de partida hasta T-283, RFC-0005): se permite, con el mismo recuento y
//!   el mismo aviso. Lo pide quien cruza a propósito (el estrés de portix-fuzz).
//!
//! El modo sale de `/etc/portix/abi` al montar la raíz y se cambia en caliente (root) en
//! `/proc/sys/portix/abi`. Los contadores y los últimos procesos que cruzaron están en
//! `/proc/abi`; la personalidad de cada proceso, en la línea `Abi:` de `/proc/<pid>/status`.
//!
//! Coste en la puerta (RFC-0012 §6.1-2): una búsqueda del proceso de esta CPU por la pista
//! de `percpu` y una comparación de un byte; lo demás sólo corre al cruzar.

#![deny(clippy::undocumented_unsafe_blocks)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU64, AtomicU8, Ordering};

use crate::arch::Spinlock;
use crate::drivers::serial;

/// Personalidad de Linux (también la de una ranura recién puesta a cero).
pub const ABI_LINUX: u8 = 0;
/// Personalidad nativa de Portix.
pub const ABI_PORTIX: u8 = 1;

/// Nombre y tipo de la nota ELF que marca un binario nativo.
pub const NOTE_NAME: &[u8] = b"Portix\0";
pub const NOTE_TYPE: u32 = 1;

/// Fichero con el modo que se aplica al montar la raíz («watch» o «strict»).
pub const CONFIG_PATH: &str = "/etc/portix/abi";

const MODE_WATCH: u8 = 0;
const MODE_STRICT: u8 = 1;
/// [T-283, RFC-0005] `strict` por defecto: con la suite completa en `watch`, ningún programa
/// cruzaba fuera de la sonda de la frontera (`scripts/abi_crossings.py`).
static MODE: AtomicU8 = AtomicU8::new(MODE_STRICT);

/// Cruces por puerta: [0] `syscall` desde un nativo, [1] `int 0x80` desde Linux.
static CROSSINGS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// De ellos, los rechazados con `ENOSYS` (modo `strict`).
static DENIED: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Procesos distintos que han cruzado (uno por aviso).
static WARNED: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
struct Crossing { pid: u64, name: [u8; 16], name_len: u8, abi: u8, nr: u64, denied: bool }
const RECENT_MAX: usize = 8;
static RECENT: Spinlock<([Option<Crossing>; RECENT_MAX], usize)> = Spinlock::new(([None; RECENT_MAX], 0));

pub fn abi_name(abi: u8) -> &'static str {
    if abi == ABI_PORTIX { "portix" } else { "linux" }
}

fn gate_name(gate: u8) -> &'static str {
    if gate == ABI_PORTIX { "int 0x80" } else { "syscall" }
}

pub fn strict() -> bool {
    MODE.load(Ordering::Relaxed) == MODE_STRICT
}

fn mode_name() -> &'static str {
    if strict() { "strict" } else { "watch" }
}

/// Versión de la ABI nativa que pide la nota «Portix» de un ELF (`None` sin nota).
/// `notes` son los bytes de un segmento `PT_NOTE`.
pub fn portix_note_version(notes: &[u8]) -> Option<u32> {
    let rd = |o: usize| notes.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let align = |n: usize| (n + 3) & !3;
    let mut off = 0usize;
    while off + 12 <= notes.len() {
        let namesz = rd(off)? as usize;
        let descsz = rd(off + 4)? as usize;
        let kind = rd(off + 8)?;
        let name_at = off + 12;
        let desc_at = name_at.checked_add(align(namesz))?;
        let next = desc_at.checked_add(align(descsz))?;
        if notes.get(name_at..name_at + namesz) == Some(NOTE_NAME) && kind == NOTE_TYPE && descsz >= 4 {
            return rd(desc_at);
        }
        off = next;
    }
    None
}

/// La comprobación de cada puerta: `gate` es la personalidad a la que pertenece
/// (`ABI_PORTIX` para `int 0x80`, `ABI_LINUX` para `syscall`). `false` = la llamada
/// se rechaza con `-ENOSYS`.
#[inline]
pub fn check(gate: u8, nr: u64) -> bool {
    // SAFETY: `current_strict` da null (comprobado) o la ranura del proceso en curso de esta
    // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`). Sólo se lee un byte.
    let p = unsafe { crate::process::current_strict() };
    if p.is_null() {
        return true;
    }
    // SAFETY: `p` no es null y es la ranura del proceso en curso (ver arriba).
    if unsafe { (*p).abi } == gate {
        return true;
    }
    crossing(p, gate, nr)
}

#[cold]
#[inline(never)]
fn crossing(p: *mut crate::process::Process, gate: u8, nr: u64) -> bool {
    let denied = strict();
    let i = (gate == ABI_PORTIX) as usize;
    CROSSINGS[i].fetch_add(1, Ordering::Relaxed);
    if denied {
        DENIED[i].fetch_add(1, Ordering::Relaxed);
    }
    // SAFETY: `p` es la ranura del proceso en curso de esta CPU (ver `check`); sólo él
    // escribe sus campos de la frontera, desde sus propias syscalls.
    let (first, pid, abi, name, name_len) = unsafe {
        let proc = &mut *p;
        let first = !proc.abi_warned;
        proc.abi_warned = true;
        proc.abi_crossings = proc.abi_crossings.saturating_add(1);
        let mut name = [0u8; 16];
        let n = proc.name_len.min(16);
        name[..n].copy_from_slice(&proc.name[..n]);
        (first, proc.pid, proc.abi, name, n as u8)
    };
    if first {
        WARNED.fetch_add(1, Ordering::Relaxed);
        {
            let mut r = RECENT.lock();
            let at = r.1 % RECENT_MAX;
            r.0[at] = Some(Crossing { pid, name, name_len, abi, nr, denied });
            r.1 += 1;
        }
        let shown = core::str::from_utf8(&name[..name_len as usize]).unwrap_or("?");
        serial::line(format_args!(
            "[ABI] aviso: pid={} ({}) personalidad {} uso la puerta {} (nr {}): {} (modo {})\n",
            pid, shown, abi_name(abi), gate_name(gate), nr,
            if denied { "ENOSYS" } else { "permitida" }, mode_name()));
    }
    !denied
}

/// Escritura en `/proc/sys/portix/abi` (sólo root la abre para escribir).
pub fn proc_write(data: &[u8]) -> i64 {
    let text = core::str::from_utf8(data).unwrap_or("").trim();
    match set_mode(text) {
        true => data.len() as i64,
        false => -22, // -EINVAL
    }
}

fn set_mode(text: &str) -> bool {
    let mode = match text {
        "watch" => MODE_WATCH,
        "strict" => MODE_STRICT,
        _ => return false,
    };
    if MODE.swap(mode, Ordering::Relaxed) != mode {
        serial::line(format_args!("[ABI] frontera en modo {}\n", mode_name()));
    }
    true
}

/// Lectura de `/proc/sys/portix/abi`.
pub fn proc_text() -> String {
    format!("{}\n", mode_name())
}

/// Al montar la raíz: aplica `/etc/portix/abi` si existe.
pub fn apply_config_file() {
    let mut buf = [0u8; 32];
    let Ok(n) = crate::drivers::storage::vfs::read_fs(CONFIG_PATH, 0, &mut buf) else { return };
    let text = core::str::from_utf8(&buf[..n]).unwrap_or("").trim();
    if !set_mode(text) {
        serial::line(format_args!("[ABI] {}: modo desconocido \"{}\" (watch o strict)\n", CONFIG_PATH, text));
    }
}

/// Sección de la frontera en `/proc/abi`.
pub fn report() -> String {
    let mut out = String::new();
    out.push_str("\n  >> FRONTERA ENTRE LAS DOS ABI (T-058, RFC-0005)\n");
    out.push_str(&format!("    Modo de la frontera        : {}\n", mode_name()));
    out.push_str("    Personalidad               : nota ELF \"Portix\" (tipo 1) = portix; sin ella, linux\n");
    out.push_str(&format!("    Version de ABI de la nota  : hasta {} (una mayor da ENOEXEC)\n",
        crate::system::self_check::ABI_VERSION));
    out.push_str(&format!("    Cruces syscall desde portix: {} (rechazados {})\n",
        CROSSINGS[0].load(Ordering::Relaxed), DENIED[0].load(Ordering::Relaxed)));
    out.push_str(&format!("    Cruces int 0x80 desde linux: {} (rechazados {})\n",
        CROSSINGS[1].load(Ordering::Relaxed), DENIED[1].load(Ordering::Relaxed)));
    out.push_str(&format!("    Procesos que cruzaron      : {}\n", WARNED.load(Ordering::Relaxed)));
    let r = RECENT.lock();
    let total = r.1;
    for k in total.saturating_sub(RECENT_MAX)..total {
        if let Some(c) = r.0[k % RECENT_MAX] {
            let shown = core::str::from_utf8(&c.name[..c.name_len as usize]).unwrap_or("?");
            out.push_str(&format!("      pid {} ({}) {} -> {} nr {}{}\n", c.pid, shown, abi_name(c.abi),
                gate_name(if c.abi == ABI_PORTIX { ABI_LINUX } else { ABI_PORTIX }), c.nr,
                if c.denied { " ENOSYS" } else { "" }));
        }
    }
    out
}
