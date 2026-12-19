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
const MAX_SALIDA: usize = 512 * 1024;
/// Tope de una orden.
const MAX_ORDEN: usize = 256;

struct Salida {
    bytes: Vec<u8>,
    leido: usize,
}

static SALIDA: Spinlock<Salida> = Spinlock::new(Salida { bytes: Vec::new(), leido: 0 });
static OCUPADO: AtomicBool = AtomicBool::new(false);

pub fn es_root() -> bool {
    crate::process::current_process().map(|p| p.euid == 0).unwrap_or(false)
}

fn anadir(linea: &str) {
    let mut s = SALIDA.lock();
    if s.bytes.len() + linea.len() + 1 > MAX_SALIDA { return; }
    s.bytes.extend_from_slice(linea.as_bytes());
    s.bytes.push(b'\n');
}

/// Lee lo pendiente en `dst`; 0 si no hay nada.
pub fn leer(dst: &mut [u8]) -> usize {
    let mut s = SALIDA.lock();
    let n = (s.bytes.len() - s.leido).min(dst.len());
    let i = s.leido;
    dst[..n].copy_from_slice(&s.bytes[i..i + n]);
    s.leido += n;
    if s.leido == s.bytes.len() {
        s.bytes.clear();
        s.leido = 0;
    }
    n
}

/// Suelta el cerrojo grande hasta el siguiente tick (otros procesos entran al núcleo).
fn ceder() {
    crate::process::scheduler::wait_hlt_preemptible();
}

/// Ejecuta la orden escrita (`bytes`, una línea). Devuelve los bytes aceptados o un errno.
pub fn escribir(bytes: &[u8]) -> i64 {
    if !es_root() { return -1; } // EPERM
    if bytes.len() > MAX_ORDEN { return -7; } // E2BIG
    let texto = String::from_utf8_lossy(bytes);
    let orden = texto.trim();
    if orden.is_empty() { return bytes.len() as i64; }
    if OCUPADO.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return -16; // EBUSY
    }
    {
        let mut s = SALIDA.lock();
        s.bytes.clear();
        s.leido = 0;
    }
    let (nombre, args) = match orden.split_once(char::is_whitespace) {
        Some((n, a)) => (n, a.trim()),
        None => (orden, ""),
    };
    {
        let _linea = serial::bloque();
        serial::write_str("[RECUPERACION] orden '");
        serial::write_str(nombre);
        serial::write_str("' pid=");
        serial::write_usize(crate::process::current_pid() as usize);
        serial::write_str("\n");
    }
    match nombre {
        "install" | "instalar" => {
            // La copia lee la raíz en crudo: primero, lo diferido del ext2 al disco.
            if args.split_whitespace().nth(1) == Some("confirmar") {
                let _ = crate::drivers::storage::vfs::sincronizar_todos();
            }
            crate::drivers::storage::instalador::orden_install_con(args, &mut |l| anadir(&l), &mut ceder);
        }
        "persistencia" | "persistence" =>
            crate::drivers::storage::instalador::orden_persistencia(args).iter().for_each(|l| anadir(l)),
        "dmesg" => crate::system::dmesg::orden_dmesg(args).iter().for_each(|l| anadir(l)),
        "depuracion" | "debug" => crate::system::dmesg::orden_depuracion(args).iter().for_each(|l| anadir(l)),
        "ayuda" | "help" => ayuda().iter().for_each(|l| anadir(l)),
        otro => {
            anadir(&alloc::format!("Orden desconocida: {}", otro));
            ayuda().iter().for_each(|l| anadir(l));
        }
    }
    OCUPADO.store(false, Ordering::SeqCst);
    bytes.len() as i64
}

fn ayuda() -> Vec<&'static str> {
    alloc::vec![
        "Ordenes:",
        "  install [N [confirmar]]          instalar Portix en el disco N",
        "  persistencia [crear N [confirmar]] guardar los cambios de la ISO en un disco",
        "  dmesg [N | -g TEXTO]             registro del nucleo",
        "  depuracion [on | off]            trazas detalladas",
    ]
}
