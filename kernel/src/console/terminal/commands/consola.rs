// console/terminal/commands/consola.rs — `test_consola`: la consola de texto del núcleo (T-112).
//
// Sustituye a `test_ui`, que recorría el escritorio del núcleo (borrado en T-112: el escritorio es
// portix-wm). Cada paso mira algo que puede fallar, sobre la consola de verdad (la que está en la
// pantalla) o sobre un intérprete aparte (`ui/vt.rs` y `ui/pantalla_vt.rs`, los mismos ficheros),
// y cada línea del resultado sale sólo si su paso pasó (T-106: `scripts/auditoria/banners.json`
// fija la guarda de cada línea que lee el runner). Las pruebas en el anfitrión de lo mismo están
// en scripts/test_t112_consola_host.py.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use alloc::vec::Vec;

use crate::console::terminal::{linea_pantalla, prompt_pantalla, LineColor, Terminal, ECO_RETROCESO};
use crate::ui::pantalla_vt::{Op, Pantalla};
use crate::ui::terminal_r3;
use crate::ui::vt::{Vt, BG_DEF, FG_DEF, MAX_COLS, MAX_FILAS, PALETA16};

/// `PASOS_CONSOLA[n - 1]` es el paso `n`: `test_consola` lo usa para decir cuál falló.
pub const PASOS_CONSOLA: [&str; 12] = [
    "la consola cubre la pantalla entera",
    "colores SGR 30-37 y 40-47",
    "cursor: CSI fila;col H y movimientos relativos",
    "borrado: CSI 2J y CSI K",
    "pantalla alterna y region de desplazamiento",
    "cada linea de la consola llega a la pantalla con su color",
    "prompt y eco de lo tecleado",
    "paso a graficos y vuelta al texto",
    "repintado por diferencias",
    "la salida de un programa llega a la pantalla",
    "informe de posicion del cursor (CSI 6n)",
    "autoajuste y tabulador",
];

/// Pid que no puede tener ningún proceso: el paso 8 lo usa para quedarse con la pantalla.
const PID_PRUEBA: u64 = u64::MAX - 7;

fn texto(vt: &Vt, y: usize) -> Vec<u8> { vt.texto_fila(y) }

fn contiene(h: &[u8], aguja: &[u8]) -> bool { h.windows(aguja.len()).any(|w| w == aguja) }

/// Recorre la consola. `Ok(())` si pasan los 12 pasos; `Err(n)` con el primero que falla.
fn verificar(t: &mut Terminal) -> Result<(), u8> {
    // 1. La consola existe, cubre la pantalla y no está en modo gráfico.
    let paso = 1;
    let (w, h) = terminal_r3::pixeles().ok_or(paso)?;
    let (cols, filas) = terminal_r3::con_estado(|vt, _| (vt.cols, vt.filas)).ok_or(paso)?;
    if cols != (w / terminal_r3::CEL_W).clamp(20, MAX_COLS)
        || filas != (h.saturating_sub(terminal_r3::BARRA_H) / terminal_r3::CEL_H).clamp(5, MAX_FILAS)
        || terminal_r3::en_modo_grafico() { return Err(paso); }

    // 2. Colores: SGR 30-37 al texto, 40-47 al fondo, 0 vuelve a los de siempre.
    let paso = 2;
    let mut vt = Vt::nuevo(4, 40);
    for n in 0..8u8 {
        vt.alimentar(&[0x1b, b'[', b'3', b'0' + n, b';', b'4', b'0' + (7 - n), b'm', b'A' + n]);
    }
    vt.alimentar(b"\x1b[0mz");
    for n in 0..8usize {
        let c = vt.celda(n, 0);
        if c.ch != b'A' + n as u8 || c.fg != PALETA16[n] || c.bg != PALETA16[7 - n] { return Err(paso); }
    }
    let z = vt.celda(8, 0);
    if z.fg != FG_DEF || z.bg != BG_DEF { return Err(paso); }

    // 3. Cursor: CSI 3;10H (1-based) y A B C D relativos, con tope en los bordes.
    let paso = 3;
    let mut vt = Vt::nuevo(10, 40);
    vt.alimentar(b"\x1b[3;10H");
    if (vt.x, vt.y) != (9, 2) { return Err(paso); }
    vt.alimentar(b"\x1b[2B\x1b[5C\x1b[A\x1b[3D");
    if (vt.x, vt.y) != (11, 3) { return Err(paso); }
    vt.alimentar(b"\x1b[99A\x1b[99D");
    if (vt.x, vt.y) != (0, 0) { return Err(paso); }
    vt.alimentar(b"\x1b[H\x1b[5;5HX");
    if vt.celda(4, 4).ch != b'X' { return Err(paso); }

    // 4. Borrado: CSI K borra del cursor al final de la línea; CSI 2J la pantalla entera.
    let paso = 4;
    let mut vt = Vt::nuevo(3, 20);
    vt.alimentar(b"abcdefgh\r\nsegunda\x1b[1;4H\x1b[K");
    if texto(&vt, 0) != b"abc" || texto(&vt, 1) != b"segunda" { return Err(paso); }
    vt.alimentar(b"\x1b[2J");
    if (0..3).any(|y| !texto(&vt, y).is_empty()) { return Err(paso); }

    // 5. Pantalla alterna (nano) y región de desplazamiento.
    let paso = 5;
    let mut vt = Vt::nuevo(5, 20);
    vt.alimentar(b"shell$ nano");
    vt.alimentar(b"\x1b[?1049h\x1b[Heditor");
    if texto(&vt, 0) != b"editor" { return Err(paso); }
    vt.alimentar(b"\x1b[?1049l");
    if texto(&vt, 0) != b"shell$ nano" || (vt.x, vt.y) != (11, 0) { return Err(paso); }
    vt.alimentar(b"\x1b[2J\x1b[H1\r\n2\r\n3\r\n4\r\n5\x1b[2;4r\x1b[4;1H\nX");
    if texto(&vt, 0) != b"1" || texto(&vt, 1) != b"3" || texto(&vt, 3) != b"X" || texto(&vt, 4) != b"5" { return Err(paso); }

    // 6. La consola del núcleo de verdad: la línea queda en la fila de encima del cursor, con el
    //    color de su clase (Success = SGR 92, verde claro de la paleta).
    let paso = 6;
    t.write_line("  [CONSOLA] linea de prueba en verde", LineColor::Success);
    let ok = terminal_r3::con_estado(|vt, _| {
        let y = vt.y.checked_sub(1)?;
        let fila = vt.texto_fila(y);
        let x = fila.iter().position(|&b| b == b'[')?;
        Some(contiene(&fila, b"[CONSOLA] linea de prueba en verde") && vt.celda(x, y).fg == PALETA16[10])
    }).flatten().unwrap_or(false);
    if !ok { return Err(paso); }

    // 7. Prompt con la carpeta y eco de lo tecleado: los mismos bytes que manda `Terminal`.
    let paso = 7;
    let mut vt = Vt::nuevo(3, 60);
    vt.alimentar(&prompt_pantalla(b"/home/user"));
    vt.alimentar(b"lsx");
    vt.alimentar(ECO_RETROCESO);
    if texto(&vt, 0) != b"root@portix:/home/user$ ls" || vt.x != 26 { return Err(paso); }
    vt.alimentar(b"\r\n");
    vt.alimentar(&linea_pantalla(b"a\x1bb", LineColor::Normal));
    if texto(&vt, 1) != b"a.b" { return Err(paso); } // un ESC de una línea no mueve el cursor

    // 8. Paso a gráficos y vuelta: en gráficos no se pinta nada; al volver se pinta entera, con
    //    lo escrito mientras tanto. Y en la consola de verdad, con un proceso que se queda con la
    //    pantalla y la suelta.
    let paso = 8;
    let mut vt = Vt::nuevo(4, 10);
    let mut p = Pantalla::nueva(&vt);
    vt.alimentar(b"antes");
    if p.cambios(&mut vt).len() != 4 * 10 + 1 { return Err(paso); }
    p.modo_grafico(true);
    vt.alimentar(b"\r\noculto");
    if !p.cambios(&mut vt).is_empty() { return Err(paso); }
    p.modo_grafico(false);
    let ops = p.cambios(&mut vt);
    if ops.len() != 4 * 10 + 1 || !p.al_dia(&vt) || texto(&vt, 1) != b"oculto" { return Err(paso); }
    terminal_r3::ceder_pantalla(PID_PRUEBA);
    let grafico = terminal_r3::en_modo_grafico();
    terminal_r3::soltar_pantalla(PID_PRUEBA);
    if !grafico || terminal_r3::en_modo_grafico() { return Err(paso); }
    terminal_r3::pintar_pendiente();
    if !terminal_r3::con_estado(|vt, p| p.al_dia(vt)).unwrap_or(false) { return Err(paso); }

    // 9. Repintado por diferencias: con la pantalla llena, una línea más mueve los píxeles una
    //    fila (Op::Subir) y sólo pinta la fila nueva, la celda donde estaba el cursor y el cursor.
    let paso = 9;
    let mut vt = Vt::nuevo(5, 20);
    let mut p = Pantalla::nueva(&vt);
    vt.alimentar(b"1\r\n2\r\n3\r\n4\r\n5");
    let _ = p.cambios(&mut vt);
    vt.alimentar(b"\r\nseis");
    let ops = p.cambios(&mut vt);
    if ops.first() != Some(&Op::Subir(1)) || ops.len() > 20 + 3 || !p.al_dia(&vt) || texto(&vt, 4) != b"seis" {
        return Err(paso);
    }

    // 10. Un programa de usuario escribe en la consola: /bin/uname, con la pantalla limpia antes.
    let paso = 10;
    terminal_r3::escribir(b"\x1b[2J\x1b[H");
    if !super::try_run_binary(t, b"uname", b"") { return Err(paso); }
    let visto = terminal_r3::con_estado(|vt, _| (0..vt.filas).any(|y| contiene(&vt.texto_fila(y), b"Portix"))).unwrap_or(false);
    if !visto { return Err(paso); }

    // 11. CSI 6n: la respuesta es la posición del cursor (1-based), para el programa que pregunta.
    let paso = 11;
    let mut vt = Vt::nuevo(10, 40);
    vt.alimentar(b"\x1b[4;7H\x1b[6n");
    if vt.tomar_respuesta() != b"\x1b[4;7R" { return Err(paso); }

    // 12. Autoajuste (la letra 11 de una fila de 10 baja a la siguiente) y tabulador (cada 8).
    let paso = 12;
    let mut vt = Vt::nuevo(3, 10);
    vt.alimentar(b"0123456789X\r\n\tT");
    if texto(&vt, 0) != b"0123456789" || texto(&vt, 1) != b"X" || vt.celda(8, 2).ch != b'T' { return Err(paso); }

    Ok(())
}

/// `test_consola`: cada línea sale sólo si pasaron los pasos que describe.
pub fn cmd_test_consola(t: &mut Terminal) {
    let r = verificar(t);
    let superados: u8 = match r { Ok(()) => u8::MAX, Err(p) => p.saturating_sub(1) };
    let ok = |n: u8| superados >= n;
    if r.is_ok() { t.write_line("  [OK] Consola de texto del nucleo (VT a pantalla completa): 100% PASS", LineColor::Success); }
    if ok(1) {
        let (cols, filas) = terminal_r3::con_estado(|vt, _| (vt.cols, vt.filas)).unwrap_or((0, 0));
        t.write_line(&alloc::format!("  - Pantalla: la consola cubre la pantalla entera ({}x{} celdas) OK", cols, filas), LineColor::Normal);
    }
    if ok(2) { t.write_line("  - Colores: SGR 30-37 (texto) y 40-47 (fondo) con la paleta xterm OK", LineColor::Normal); }
    if ok(3) { t.write_line("  - Cursor: CSI fila;col H y movimientos relativos A B C D OK", LineColor::Normal); }
    if ok(4) { t.write_line("  - Borrado: CSI 2J (pantalla) y CSI K (linea) OK", LineColor::Normal); }
    if ok(5) { t.write_line("  - Pantalla alterna (?1049) y region de desplazamiento OK", LineColor::Normal); }
    if ok(6) { t.write_line("  - Consola del nucleo: cada linea llega a la pantalla con su color OK", LineColor::Normal); }
    if ok(7) { t.write_line("  - Prompt y eco de lo tecleado, con retroceso OK", LineColor::Normal); }
    if ok(8) { t.write_line("  - Paso a graficos y vuelta al texto: se repinta entera OK", LineColor::Normal); }
    if ok(9) { t.write_line("  - Repintado: una linea nueva mueve la pantalla y no repinta el resto OK", LineColor::Normal); }
    if ok(10) { t.write_line("  - Programas: la salida de /bin/uname llega a la pantalla OK", LineColor::Normal); }
    if ok(11) { t.write_line("  - Informes: CSI 6n responde la posicion del cursor OK", LineColor::Normal); }
    if ok(12) { t.write_line("  - Autoajuste y tabulador OK", LineColor::Normal); }
    if let Err(p) = r {
        let nombre = PASOS_CONSOLA.get((p as usize).wrapping_sub(1)).copied().unwrap_or("?");
        t.write_line(&alloc::format!("  [FAIL] Consola de texto: paso {} ({})", p, nombre), LineColor::Error);
    }
}

/// [T-112 L2] `escritorio`: vuelve al escritorio (como Ctrl+Alt+F1) o, si no hay, pide a init que
/// lo abra otra vez (después de 3 fallos seguidos init deja de reintentar y espera esta orden).
pub fn cmd_escritorio(t: &mut Terminal) {
    use crate::ui::escritorio::{al_escritorio, NoHay};
    match al_escritorio() {
        Ok(()) => t.write_line("  Escritorio al frente. Ctrl+Alt+F2 vuelve a esta consola.", LineColor::Success),
        Err(NoHay::Pantalla) => t.write_line("  Otro programa tiene la pantalla: cierralo antes de volver al escritorio.", LineColor::Warning),
        Err(NoHay::Sesion) => {
            let init_vivo = crate::process::with_process(crate::process::INIT_PID, |_| ()).is_some();
            if init_vivo && crate::process::signals::raise_for_pid(crate::process::INIT_PID, crate::process::signals::SIGUSR1) {
                t.write_line("  Abriendo el escritorio...", LineColor::Info);
            } else {
                t.write_line("  No hay escritorio: el sistema arranco sin PID 1 (raiz no montada).", LineColor::Error);
            }
        }
    }
}
