// kernel/src/system/recuperacion.rs — /dev/recuperacion (T-111 L3, RFC-0015)
//
// Las órdenes de mantenimiento de la consola del núcleo (`install`, `persistencia`, `dmesg`,
// `depuracion`) desde Ring 3, sin una syscall nueva: se escribe la orden en /dev/recuperacion y
// se lee la salida del mismo dispositivo, línea a línea.
//
//   # echo persistencia > /dev/recuperacion; cat /dev/recuperacion
//
// Reglas:
//   * Sólo root (euid 0): al abrir (EACCES) y en cada lectura y escritura (EPERM), por si el descriptor
//     pasa a un proceso que bajó de privilegios.
//   * Una orden a la vez en todo el sistema: escribir con otra en marcha da EBUSY.
//   * La salida es una sola, del sistema (no de cada apertura): así funciona `echo … >` seguido
//     de `cat`, y un hijo que ejecuta `install` (bloqueado en su `write`) y su padre que lee el
//     progreso comparten lo mismo. Escribir una orden nueva descarta lo no leído de la anterior.
//   * Leer no bloquea nunca: devuelve lo que haya, o 0. `recuperacion` (userland) sabe si la
//     orden sigue en marcha por su hijo.
//   * `install N confirmar` vuelca antes el ext2 diferido (la copia es en crudo) y suelta el
//     cerrojo grande un tick por MiB copiado: el escritorio sigue pintando y el padre puede leer
//     el progreso. Lo que se escriba en la raíz mientras copia puede no llegar a la copia
//     (como un `dd` de un sistema montado): el instalador avisa de no usarla mientras tanto.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214).
#![deny(clippy::undocumented_unsafe_blocks)]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use crate::arch::spinlock::Spinlock;
use crate::drivers::serial;

/// Tope de la salida pendiente de leer (dmesg es un anillo de 128 KiB).
const MAX_OUTPUT: usize = 512 * 1024;
/// Tope de una orden.
const MAX_COMMAND: usize = 256;

struct Output {
    bytes: Vec<u8>,
    read_pos: usize,
}

static OUTPUT: Spinlock<Output> = Spinlock::new(Output { bytes: Vec::new(), read_pos: 0 });
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn es_root() -> bool {
    crate::process::current_process().map(|p| p.euid == 0).unwrap_or(false)
}

fn push_output(line: &str) {
    let mut s = OUTPUT.lock();
    if s.bytes.len() + line.len() + 1 > MAX_OUTPUT { return; }
    s.bytes.extend_from_slice(line.as_bytes());
    s.bytes.push(b'\n');
}

/// Lee lo pendiente en `dst`; 0 si no hay nada.
pub fn read(dst: &mut [u8]) -> usize {
    let mut s = OUTPUT.lock();
    let n = (s.bytes.len() - s.read_pos).min(dst.len());
    let i = s.read_pos;
    dst[..n].copy_from_slice(&s.bytes[i..i + n]);
    s.read_pos += n;
    if s.read_pos == s.bytes.len() {
        s.bytes.clear();
        s.read_pos = 0;
    }
    n
}

/// Suelta el cerrojo grande hasta el siguiente tick (otros procesos entran al núcleo).
fn yield_cpu() {
    crate::process::scheduler::wait_hlt_preemptible();
}

/// Ejecuta la orden escrita (`bytes`, una línea). Devuelve los bytes aceptados o un errno.
pub fn write(bytes: &[u8]) -> i64 {
    if !es_root() { return -1; } // EPERM
    if bytes.len() > MAX_COMMAND { return -7; } // E2BIG
    let text = String::from_utf8_lossy(bytes);
    let command = text.trim();
    if command.is_empty() { return bytes.len() as i64; }
    if BUSY.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return -16; // EBUSY
    }
    {
        let mut s = OUTPUT.lock();
        s.bytes.clear();
        s.read_pos = 0;
    }
    let (name, args) = match command.split_once(char::is_whitespace) {
        Some((n, a)) => (n, a.trim()),
        None => (command, ""),
    };
    {
        let _line = serial::block();
        serial::write_str("[RECUPERACION] orden '");
        serial::write_str(name);
        serial::write_str("' pid=");
        serial::write_usize(crate::process::current_pid() as usize);
        serial::write_str("\n");
    }
    match name {
        "install" | "instalar" => {
            // La copia lee la raíz en crudo: primero, lo diferido del ext2 al disco.
            if args.split_whitespace().nth(1) == Some("confirmar") {
                let _ = crate::drivers::storage::vfs::sync_all();
            }
            crate::drivers::storage::installer::cmd_install_with(args, &mut |l| push_output(&l), &mut yield_cpu);
        }
        "persistencia" | "persistence" =>
            crate::drivers::storage::installer::cmd_persistence(args).iter().for_each(|l| push_output(l)),
        "dmesg" => crate::system::dmesg::dmesg_command(args).iter().for_each(|l| push_output(l)),
        "depuracion" | "debug" => crate::system::dmesg::debug_command(args).iter().for_each(|l| push_output(l)),
        "ayuda" | "help" => help().iter().for_each(|l| push_output(l)),
        other => {
            push_output(&alloc::format!("Orden desconocida: {}", other));
            help().iter().for_each(|l| push_output(l));
        }
    }
    BUSY.store(false, Ordering::SeqCst);
    bytes.len() as i64
}

fn help() -> Vec<&'static str> {
    alloc::vec![
        "Ordenes:",
        "  install [N [confirmar]]          instalar Portix en el disco N",
        "  persistencia [crear N [confirmar]] guardar los cambios de la ISO en un disco",
        "  dmesg [N | -g TEXTO]             registro del nucleo",
        "  depuracion [on | off]            trazas detalladas",
    ]
}
