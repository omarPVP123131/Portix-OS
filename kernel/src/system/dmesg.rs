// kernel/src/system/dmesg.rs — `dmesg`, /var/log/dmesg y el modo de depuración
//
// El registro del núcleo vive en un anillo de 128 KiB (`serial::kmsg_copy`)
// que se llena aunque no haya puerto serie. Aquí están:
//
//   * `orden_dmesg`         la orden `dmesg [N|-g PATRON]` de las terminales del
//                           núcleo (consola y terminal del escritorio).
//   * `guardar_arranque`    al terminar el arranque escribe /var/log/dmesg en
//                           la raíz (desde bash: `less /var/log/dmesg`).
//   * modo de depuración    trazas detalladas ([SYS], [RAMFS], SCHED…) desde
//                           el arranque si existe /etc/portix/depuracion en la
//                           raíz, o en caliente con `depuracion on|off`.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use crate::drivers::serial;
use crate::drivers::storage::vfs;

pub const RUTA_LOG: &str = "/var/log/dmesg";
pub const RUTA_INTERRUPTOR: &str = "/etc/portix/depuracion";

fn lineas() -> Vec<String> {
    let bruto = serial::kmsg_copy();
    let texto = String::from_utf8_lossy(&bruto);
    texto.lines().map(String::from).collect()
}

pub fn orden_dmesg(args: &str) -> Vec<String> {
    let mut l = lineas();
    let a = args.trim();
    let (escritos, perdidos) = serial::kmsg_state();
    if let Some(patron) = a.strip_prefix("-g ").map(str::trim) {
        // sin distinguir mayúsculas (ASCII): `dmesg -g ext2` encuentra «[EXT2]»
        let p = patron.to_ascii_lowercase();
        l.retain(|x| x.to_ascii_lowercase().contains(p.as_str()));
        if l.is_empty() {
            return alloc::vec![alloc::format!("dmesg: ninguna linea contiene \"{}\"", patron)];
        }
    } else if !a.is_empty() {
        match a.parse::<usize>() {
            Ok(n) => { let ini = l.len().saturating_sub(n); l.drain(..ini); }
            Err(_) => return alloc::vec![
                String::from("Uso: dmesg [N | -g PATRON]"),
                String::from("  N         solo las ultimas N lineas"),
                String::from("  -g TEXTO  solo las lineas que contienen TEXTO"),
                alloc::format!("Completo en {} (desde bash: less {}).", RUTA_LOG, RUTA_LOG),
            ],
        }
    }
    if perdidos > 0 {
        l.insert(0, alloc::format!("[dmesg] {} bytes antiguos descartados (anillo de 128 KiB; {} escritos)", perdidos, escritos));
    }
    l
}

pub fn orden_depuracion(args: &str) -> Vec<String> {
    match args.trim() {
        "on" | "si" | "1" => { serial::set_trace(true); alloc::vec![String::from("Trazas detalladas ACTIVADAS (dmesg / puerto serie).")] }
        "off" | "no" | "0" => { serial::set_trace(false); alloc::vec![String::from("Trazas detalladas desactivadas.")] }
        _ => alloc::vec![
            alloc::format!("Trazas detalladas: {}", if serial::trace_enabled() { "ACTIVADAS" } else { "desactivadas" }),
            String::from("Uso: depuracion on|off"),
            alloc::format!("Para activarlas desde el arranque: crea {} (p. ej. `touch` en bash).", RUTA_INTERRUPTOR),
        ],
    }
}

/// Tras montar la raíz: activa las trazas si el usuario lo pidió.
pub fn aplicar_interruptor() {
    crate::syscall::abi_gate::apply_config_file(); // [T-058] /etc/portix/abi
    if vfs::tam_fs(RUTA_INTERRUPTOR).is_some() {
        serial::set_trace(true);
        serial::write_str("[DEPURACION] /etc/portix/depuracion presente: trazas detalladas activadas\n");
    }
}

/// Al final del arranque: guarda el registro en /var/log/dmesg.
pub fn guardar_arranque() {
    if !vfs::es_dir_fs("/var/log") { return; }
    let datos = serial::kmsg_copy();
    if vfs::write_file_fs(RUTA_LOG, &datos) {
        serial::write_str("[DMESG] registro de arranque guardado en /var/log/dmesg\n");
    }
}
