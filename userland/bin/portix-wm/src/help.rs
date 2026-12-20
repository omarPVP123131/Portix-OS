//! La Ayuda del primer arranque: texto, marca de «vista» y vuelta de la consola (SIGCONT).
//!
//! Separado de `main.rs` sin cambios en el código (T-268).

use super::*;

/// Texto de la Ayuda (una pantalla). [T-227] Con acentos: la fuente TrueType los tiene.
pub(super) const HELP_TEXT: &[&str] = &[
    "BIENVENIDO A PORTIX",
    "",
    "La terminal",
    "  Botón PORTIX OS > Terminal: GNU bash en una ventana.",
    "  Editor de texto abre nano: Ctrl+O guarda y Ctrl+X sale.",
    "",
    "Instalar programas (en la terminal, con red)",
    "  pkg deb-update            descarga el índice de Debian 13",
    "  pkg deb-add tcc           instala un paquete y sus dependencias",
    "",
    "Dónde están tus ficheros",
    "  /home/user es tu carpeta. Ábrela con Archivos;",
    "  los ficheros de texto se abren en el Editor de texto.",
    "",
    "Instalar Portix en un disco",
    "  Botón PORTIX OS > Instalar en un disco: eliges el disco y,",
    "  si escribes confirmar, se BORRA y se instala Portix en él.",
    "",
    "Si algo falla",
    "  Botón PORTIX OS > Consola de recuperación. Si el escritorio no",
    "  arranca, queda la consola de texto del sistema.",
    "  Informa del fallo en github.com/omarPVP123131/Portix-OS/issues",
    "",
    "Cierra esta ventana con la x; no volverá a abrirse sola.",
    "Para verla otra vez: Botón PORTIX OS > Ayuda.",
];

/// [T-112 L2] La sesión volvió de la consola (SIGCONT): la pantalla la pintó la consola.
pub(super) static RESUMED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub(super) extern "C" fn on_resume(_signal: u64) {
    RESUMED.store(true, core::sync::atomic::Ordering::Release);
}

/// ¿Se abre sola la Ayuda? Sólo en la sesión que lanza `init` (`--sesion`), si nunca se cerró
/// (la marca no existe) y hay un /var donde dejarla. Un `run portix-wm` de la suite o con
/// clientes Wayland no la abre: taparía la Terminal a la que se teclea.
pub(super) fn first_boot_help(session: bool) -> bool {
    session && !exists(HELP_SEEN_MARK.as_bytes(), 0) && exists(b"/var", 0)
}

/// Cerrar la Ayuda la da por vista (como hacía el escritorio del núcleo).
pub(super) fn mark_help_seen() {
    for d in ["/var/lib", "/var/lib/portix"] { let _ = portix_rt::fs::mkdir(d, 0o755); }
    use portix_rt::fs::{File, O_WRONLY, O_CREAT};
    match File::open(HELP_SEEN_MARK, O_WRONLY | O_CREAT) {
        Ok(f) => {
            let _ = f.write(b"1\n");
            println!("[PORTIX-WM] Ayuda vista: {} (no vuelve a abrirse sola)", HELP_SEEN_MARK);
        }
        Err(e) => println!("[PORTIX-WM] no se pudo crear {} rc={}", HELP_SEEN_MARK, e),
    }
}
