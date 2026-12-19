// console/terminal/commands/install.rs — `install` y `persistencia` en la consola
//
// La lógica vive en `drivers::storage::instalador` y `persistencia`, compartida
// con `/dev/recuperacion` (system::recuperacion, que usa portix-wm). Hasta 2.0.0
// este fichero instalaba el diseño de la v0.8 (raíz FAT32 sin ext2): el disco
// resultante arrancaba sin bash. Ver `instalador.rs`.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::console::terminal::{Terminal, LineColor};

fn volcar(t: &mut Terminal, lineas: alloc::vec::Vec<alloc::string::String>) {
    for l in lineas {
        let color = if l.starts_with("install:") || l.starts_with("persistencia:") || l.starts_with("AVISO") {
            LineColor::Error
        } else if l.starts_with("Instalacion completada") || l.starts_with("Persistencia ACTIVA") || l.starts_with("Persistencia activa") {
            LineColor::Success
        } else {
            LineColor::Normal
        };
        t.write_line(&l, color);
    }
    t.write_empty();
}

fn texto(args: &[u8]) -> &str {
    core::str::from_utf8(args).unwrap_or("").trim()
}

pub fn cmd_install(t: &mut Terminal, args: &[u8]) {
    t.separador("INSTALACION - PORTIX EN DISCO");
    volcar(t, crate::drivers::storage::instalador::orden_install(texto(args)));
}

pub fn cmd_lineas(t: &mut Terminal, lineas: alloc::vec::Vec<alloc::string::String>) {
    for l in lineas { t.write_line(&l, LineColor::Normal); }
    t.write_empty();
}

pub fn cmd_persistencia(t: &mut Terminal, args: &[u8]) {
    t.separador("PERSISTENCIA DE LA ISO");
    volcar(t, crate::drivers::storage::instalador::orden_persistencia(texto(args)));
}
