// console/terminal/commands/install.rs — `install` y `persistencia` en la consola
//
// La lógica vive en `drivers::storage::installer` y `persistence`, compartida
// con `/dev/recuperacion` (system::recuperacion, que usa portix-wm). Hasta 2.0.0
// este fichero instalaba el diseño de la v0.8 (raíz FAT32 sin ext2): el disco
// resultante arrancaba sin bash. Ver `installer.rs`.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::console::terminal::{Terminal, LineColor};

fn flush(t: &mut Terminal, lines: alloc::vec::Vec<alloc::string::String>) {
    for l in lines {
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

fn text(args: &[u8]) -> &str {
    core::str::from_utf8(args).unwrap_or("").trim()
}

pub fn cmd_install(t: &mut Terminal, args: &[u8]) {
    t.separator("INSTALACION - PORTIX EN DISCO");
    flush(t, crate::drivers::storage::installer::cmd_install(text(args)));
}

pub fn cmd_lines(t: &mut Terminal, lines: alloc::vec::Vec<alloc::string::String>) {
    for l in lines { t.write_line(&l, LineColor::Normal); }
    t.write_empty();
}

pub fn cmd_persistence(t: &mut Terminal, args: &[u8]) {
    t.separator("PERSISTENCIA DE LA ISO");
    flush(t, crate::drivers::storage::installer::cmd_persistence(text(args)));
}
