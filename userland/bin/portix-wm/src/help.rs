//! La Ayuda del primer arranque: texto, marca de «vista» y vuelta de la consola (SIGCONT).
//!
//! Separado de `main.rs` sin cambios en el código (T-268).

use super::*;

/// Texto de la Ayuda (una pantalla). Solo ASCII: la fuente no tiene acentos.
pub(super) const AYUDA: &[&str] = &[
    "BIENVENIDO A PORTIX",
    "",
    "La terminal",
    "  Boton PORTIX OS > Terminal: GNU bash en una ventana.",
    "  Editor de texto abre nano: Ctrl+O guarda y Ctrl+X sale.",
    "",
    "Instalar programas (en la terminal, con red)",
    "  pkg deb-update            descarga el indice de Debian 13",
    "  pkg deb-add tcc           instala un paquete y sus dependencias",
    "",
    "Donde estan tus ficheros",
    "  /home/user es tu carpeta. Abrela con Archivos;",
    "  los ficheros de texto se abren en el Editor de texto.",
    "",
    "Instalar Portix en un disco",
    "  Boton PORTIX OS > Instalar en un disco: eliges el disco y,",
    "  si escribes confirmar, se BORRA y se instala Portix en el.",
    "",
    "Si algo falla",
    "  Boton PORTIX OS > Consola de recuperacion. Si el escritorio no",
    "  arranca, queda la consola de texto del sistema.",
    "  Informa del fallo en github.com/omarPVP123131/Portix-OS/issues",
    "",
    "Cierra esta ventana con la x; no volvera a abrirse sola.",
    "Para verla otra vez: Boton PORTIX OS > Ayuda.",
];

/// [T-112 L2] La sesión volvió de la consola (SIGCONT): la pantalla la pintó la consola.
pub(super) static REANUDADO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub(super) extern "C" fn al_reanudar(_senal: u64) {
    REANUDADO.store(true, core::sync::atomic::Ordering::Release);
}

/// ¿Se abre sola la Ayuda? Sólo en la sesión que lanza `init` (`--sesion`), si nunca se cerró
/// (la marca no existe) y hay un /var donde dejarla. Un `run portix-wm` de la suite o con
/// clientes Wayland no la abre: taparía la Terminal a la que se teclea.
pub(super) fn ayuda_primer_arranque(sesion: bool) -> bool {
    sesion && !existe(MARCA_AYUDA.as_bytes(), 0) && existe(b"/var", 0)
}

/// Cerrar la Ayuda la da por vista (como hacía el escritorio del núcleo).
pub(super) fn marcar_ayuda_vista() {
    for d in ["/var/lib", "/var/lib/portix"] { let _ = portix_rt::fs::mkdir(d, 0o755); }
    use portix_rt::fs::{File, O_WRONLY, O_CREAT};
    match File::open(MARCA_AYUDA, O_WRONLY | O_CREAT) {
        Ok(f) => {
            let _ = f.write(b"1\n");
            println!("[PORTIX-WM] Ayuda vista: {} (no vuelve a abrirse sola)", MARCA_AYUDA);
        }
        Err(e) => println!("[PORTIX-WM] no se pudo crear {} rc={}", MARCA_AYUDA, e),
    }
}
