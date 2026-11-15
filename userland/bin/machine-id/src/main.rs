// userland/bin/machine-id/src/main.rs — Genera y persiste /etc/machine-id.
//
// POR QUE EXISTE ESTO
// -------------------
// Al ejecutar gtk4-widget-factory oficial dentro de Portix, GTK responde:
//
//   (gtk4-widget-factory:169): Gtk-WARNING: Unable to acquire session bus:
//     Cannot spawn a message bus without a machine-id:
//     Unable to load /var/lib/dbus/machine-id or /etc/machine-id:
//     Failed to open "/var/lib/dbus/machine-id"...
//
// Es decir: el escritorio funcionaba, pero **no habia identidad de maquina**,
// y sin ella ni siquiera se puede levantar un bus de sesion. Cualquier app
// que use GApplication (casi todas las de GNOME) aborta sin esto.
//
// Y no vale poner una cadena cualquiera: machine-id tiene formato obligatorio
// (32 hex en minusculas, y no puede ser todo ceros), y dbus-daemon lo valida.
//
// DERIVACION
// ----------
// Se deriva de la MAC real del e1000 (que Portix ya conoce) y de la version
// del nucleo, con FNV-1a de 128 bits en dos pasadas. Consecuencia honesta:
// dos maquinas con la misma MAC dan el mismo id — en QEMU todas las instancias
// comparten MAC, asi que no es un id unico por instalacion, es estable y
// verificable. Se documenta tal cual en vez de fingir unicidad global.

#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use portix_rt::{println, File, O_WRONLY, O_CREAT, O_TRUNC};

const RUTA_ETC: &str = "/etc/machine-id";
const RUTA_VAR: &str = "/var/lib/dbus/machine-id";

/// FNV-1a de 128 bits: dos acumuladores de 64 con primos distintos.
fn fnv128(datos: &[u8]) -> [u8; 16] {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x9e3779b97f4a7c15;
    for &b in datos {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.rotate_left(7) ^ (b as u64).wrapping_mul(0xff51afd7ed558ccd);
        h2 = h2.wrapping_mul(0xc4ceb9fe1a85ec53);
    }
    let mut out = [0u8; 16];
    out[0..8].copy_from_slice(&h1.to_be_bytes());
    out[8..16].copy_from_slice(&h2.to_be_bytes());
    out
}

fn hex32(b: &[u8; 16]) -> String {
    let mut s = String::new();
    for byte in b.iter() {
        s.push(char::from_digit((byte >> 4) as u32, 16).unwrap_or('0'));
        s.push(char::from_digit((byte & 0xF) as u32, 16).unwrap_or('0'));
    }
    s
}

/// Valida el formato que exige systemd/dbus: 32 hex, no todo ceros.
fn es_valido(s: &str) -> bool {
    let s = s.trim();
    if s.len() != 32 { return false; }
    if !s.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) { return false; }
    s.chars().any(|c| c != '0')
}

fn leer_mac() -> Option<String> {
    // /proc/net/dev o /sys/class/net no: se usa lo que el kernel expone en
    // /proc/net/mac que ya escribe la pila e1000.
    for ruta in ["/proc/net/mac", "/sys/class/net/eth0/address", "/proc/net/dev"] {
        let Ok(bytes) = portix_rt::fs::read(ruta) else { continue };
        let Ok(texto) = core::str::from_utf8(&bytes) else { continue };
        // Se buscan 6 grupos hex separados por ':' en cualquier parte.
        let mut candidato = String::new();
        let mut grupos = 0;
        let mut hex_en_grupo = 0;
        for c in texto.chars() {
            if c == ':' && hex_en_grupo == 2 {
                grupos += 1;
                hex_en_grupo = 0;
                if grupos == 6 { return Some(candidato); }
                continue;
            }
            if c.is_ascii_hexdigit() && hex_en_grupo < 2 {
                candidato.push(c.to_ascii_lowercase());
                hex_en_grupo += 1;
            } else if hex_en_grupo == 2 && grupos < 6 {
                // separador distinto de ':'
            } else if grupos < 6 {
                candidato.clear();
                grupos = 0;
                hex_en_grupo = 0;
            }
        }
    }
    None
}

fn leer_actual(ruta: &str) -> Option<String> {
    let bytes = portix_rt::fs::read(ruta).ok()?;
    let s = core::str::from_utf8(&bytes).ok()?;
    let limpio = s.trim();
    if es_valido(limpio) { Some(String::from(limpio)) } else { None }
}

/// `mkdir -p`: crea cada nivel del camino. `fs::mkdir` NO es recursivo y
/// `/var/lib/dbus` no existe en la imagen base, asi que sin esto falla.
fn mkdir_p(ruta: &str) {
    let mut acumulado = String::new();
    for parte in ruta.split('/') {
        if parte.is_empty() { acumulado.push('/'); continue; }
        acumulado.push_str(parte);
        let _ = portix_rt::fs::mkdir(&acumulado, 0o755);
        acumulado.push('/');
    }
}

fn escribir(ruta: &str, valor: &str) -> bool {
    if let Some(pos) = ruta.rfind('/') {
        mkdir_p(&ruta[..pos]);
    }
    let con_salto = alloc::format!("{}\n", valor);
    // Dos intentos: el primero puede fallar si el mkdir del padre aun no se
    // ha consolidado en la cache de inodos.
    for intento in 0..2 {
        match File::open(ruta, O_WRONLY | O_CREAT | O_TRUNC) {
            Ok(f) => return f.write(con_salto.as_bytes()).is_ok(),
            Err(e) => {
                if intento == 1 { println!("[MACHINE-ID] no se pudo abrir {} (errno {})", ruta, e); }
            }
        }
    }
    false
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    // 1. Si ya existe y es valido, no se toca: la identidad es estable.
    if let Some(existente) = leer_actual(RUTA_ETC) {
        println!("[MACHINE-ID] existente: {} (se conserva)", existente);
        let _ = escribir(RUTA_VAR, &existente);
        return 0;
    }

    // 2. Si no, se deriva de la MAC real.
    let mac = leer_mac();
    let mut semilla: Vec<u8> = Vec::new();
    semilla.extend_from_slice(b"portix-machine-id-v1");
    match &mac {
        Some(m) => { semilla.extend_from_slice(m.as_bytes()); println!("[MACHINE-ID] fuente: MAC {}", m); }
        None => { println!("[MACHINE-ID] AVISO: no se pudo leer la MAC; se usa solo la constante"); }
    }
    semilla.extend_from_slice(b"kernel-0.9.5");

    let id = hex32(&fnv128(&semilla));
    if !es_valido(&id) {
        println!("[MACHINE-ID] ERROR: el id generado no es valido (32 hex, no todo ceros)");
        return 1;
    }

    let ok_etc = escribir(RUTA_ETC, &id);
    let ok_var = escribir(RUTA_VAR, &id);
    if !ok_etc || !ok_var {
        println!("[MACHINE-ID] ERROR: no se pudo escribir {} / {}", RUTA_ETC, RUTA_VAR);
        return 1;
    }
    println!("[MACHINE-ID] creado: {}", id);
    println!("[MACHINE-ID-GENERATED] {}", id);
    0
}
