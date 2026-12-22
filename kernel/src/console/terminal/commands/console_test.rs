// console/terminal/commands/console_test.rs — `test_console`: la consola de texto del núcleo (T-112).
//
// Sustituye a `test_ui`, que recorría el escritorio del núcleo (borrado en T-112: el escritorio es
// portix-wm). Cada paso mira algo que puede fallar, sobre la consola de verdad (la que está en la
// pantalla) o sobre un intérprete aparte (`ui/vt.rs` y `ui/pantalla_vt.rs`, los mismos ficheros),
// y cada línea del resultado sale sólo si su paso pasó (T-106: `scripts/audit/banners.json`
// fija la guarda de cada línea que lee el runner). Las pruebas en el anfitrión de lo mismo están
// en scripts/test_t112_console_host.py.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use alloc::vec::Vec;

use crate::console::terminal::{screen_line, screen_prompt, LineColor, Terminal, BACKSPACE_ECHO};
use crate::ui::vt_screen::{Op, Screen};
use crate::ui::terminal_r3;
use crate::ui::vt::{Vt, BG_DEF, FG_DEF, MAX_COLS, MAX_ROWS, PALETTE16};

/// `PASOS_CONSOLA[n - 1]` es el paso `n`: `test_console` lo usa para decir cuál falló.
pub const CONSOLE_STEPS: [&str; 12] = [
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
const TEST_PID: u64 = u64::MAX - 7;

fn text(vt: &Vt, y: usize) -> Vec<u8> { vt.row_text(y) }

fn contains(h: &[u8], needle: &[u8]) -> bool { h.windows(needle.len()).any(|w| w == needle) }

/// Recorre la consola. `Ok(())` si pasan los 12 pasos; `Err(n)` con el primero que falla.
fn verify(t: &mut Terminal) -> Result<(), u8> {
    // 1. La consola existe, cubre la pantalla y no está en modo gráfico.
    let step = 1;
    let (w, h) = terminal_r3::pixels().ok_or(step)?;
    let (cols, rows) = terminal_r3::with_state(|vt, _| (vt.cols, vt.rows)).ok_or(step)?;
    if cols != (w / terminal_r3::CEL_W).clamp(20, MAX_COLS)
        || rows != (h.saturating_sub(terminal_r3::BAR_H) / terminal_r3::CEL_H).clamp(5, MAX_ROWS)
        || terminal_r3::in_graphics_mode() { return Err(step); }

    // 2. Colores: SGR 30-37 al texto, 40-47 al fondo, 0 vuelve a los de siempre.
    let step = 2;
    let mut vt = Vt::new(4, 40);
    for n in 0..8u8 {
        vt.feed(&[0x1b, b'[', b'3', b'0' + n, b';', b'4', b'0' + (7 - n), b'm', b'A' + n]);
    }
    vt.feed(b"\x1b[0mz");
    for n in 0..8usize {
        let c = vt.cell(n, 0);
        if c.ch != b'A' + n as u8 || c.fg != PALETTE16[n] || c.bg != PALETTE16[7 - n] { return Err(step); }
    }
    let z = vt.cell(8, 0);
    if z.fg != FG_DEF || z.bg != BG_DEF { return Err(step); }

    // 3. Cursor: CSI 3;10H (1-based) y A B C D relativos, con tope en los bordes.
    let step = 3;
    let mut vt = Vt::new(10, 40);
    vt.feed(b"\x1b[3;10H");
    if (vt.x, vt.y) != (9, 2) { return Err(step); }
    vt.feed(b"\x1b[2B\x1b[5C\x1b[A\x1b[3D");
    if (vt.x, vt.y) != (11, 3) { return Err(step); }
    vt.feed(b"\x1b[99A\x1b[99D");
    if (vt.x, vt.y) != (0, 0) { return Err(step); }
    vt.feed(b"\x1b[H\x1b[5;5HX");
    if vt.cell(4, 4).ch != b'X' { return Err(step); }

    // 4. Borrado: CSI K borra del cursor al final de la línea; CSI 2J la pantalla entera.
    let step = 4;
    let mut vt = Vt::new(3, 20);
    vt.feed(b"abcdefgh\r\nsegunda\x1b[1;4H\x1b[K");
    if text(&vt, 0) != b"abc" || text(&vt, 1) != b"segunda" { return Err(step); }
    vt.feed(b"\x1b[2J");
    if (0..3).any(|y| !text(&vt, y).is_empty()) { return Err(step); }

    // 5. Pantalla alterna (nano) y región de desplazamiento.
    let step = 5;
    let mut vt = Vt::new(5, 20);
    vt.feed(b"shell$ nano");
    vt.feed(b"\x1b[?1049h\x1b[Heditor");
    if text(&vt, 0) != b"editor" { return Err(step); }
    vt.feed(b"\x1b[?1049l");
    if text(&vt, 0) != b"shell$ nano" || (vt.x, vt.y) != (11, 0) { return Err(step); }
    vt.feed(b"\x1b[2J\x1b[H1\r\n2\r\n3\r\n4\r\n5\x1b[2;4r\x1b[4;1H\nX");
    if text(&vt, 0) != b"1" || text(&vt, 1) != b"3" || text(&vt, 3) != b"X" || text(&vt, 4) != b"5" { return Err(step); }

    // 6. La consola del núcleo de verdad: la línea queda en la fila de encima del cursor, con el
    //    color de su clase (Success = SGR 92, verde claro de la paleta).
    let step = 6;
    t.write_line("  [CONSOLE] linea de prueba en verde", LineColor::Success);
    let ok = terminal_r3::with_state(|vt, _| {
        let y = vt.y.checked_sub(1)?;
        let row = vt.row_text(y);
        let x = row.iter().position(|&b| b == b'[')?;
        Some(contains(&row, b"[CONSOLE] linea de prueba en verde") && vt.cell(x, y).fg == PALETTE16[10])
    }).flatten().unwrap_or(false);
    if !ok { return Err(step); }

    // 7. Prompt con la carpeta y eco de lo tecleado: los mismos bytes que manda `Terminal`.
    let step = 7;
    let mut vt = Vt::new(3, 60);
    vt.feed(&screen_prompt(b"/home/user"));
    vt.feed(b"lsx");
    vt.feed(BACKSPACE_ECHO);
    if text(&vt, 0) != b"root@portix:/home/user$ ls" || vt.x != 26 { return Err(step); }
    vt.feed(b"\r\n");
    vt.feed(&screen_line(b"a\x1bb", LineColor::Normal));
    if text(&vt, 1) != b"a.b" { return Err(step); } // un ESC de una línea no mueve el cursor

    // 8. Paso a gráficos y vuelta: en gráficos no se pinta nada; al volver se pinta entera, con
    //    lo escrito mientras tanto. Y en la consola de verdad, con un proceso que se queda con la
    //    pantalla y la suelta.
    let step = 8;
    let mut vt = Vt::new(4, 10);
    let mut p = Screen::new(&vt);
    vt.feed(b"antes");
    if p.changes(&mut vt).len() != 4 * 10 + 1 { return Err(step); }
    p.graphics_mode(true);
    vt.feed(b"\r\noculto");
    if !p.changes(&mut vt).is_empty() { return Err(step); }
    p.graphics_mode(false);
    let ops = p.changes(&mut vt);
    if ops.len() != 4 * 10 + 1 || !p.up_to_date(&vt) || text(&vt, 1) != b"oculto" { return Err(step); }
    terminal_r3::hand_over_screen(TEST_PID);
    let graphics = terminal_r3::in_graphics_mode();
    terminal_r3::release_screen(TEST_PID);
    if !graphics || terminal_r3::in_graphics_mode() { return Err(step); }
    terminal_r3::paint_pending();
    if !terminal_r3::with_state(|vt, p| p.up_to_date(vt)).unwrap_or(false) { return Err(step); }

    // 9. Repintado por diferencias: con la pantalla llena, una línea más mueve los píxeles una
    //    fila (Op::ScrollUp) y sólo pinta la fila nueva, la celda donde estaba el cursor y el cursor.
    let step = 9;
    let mut vt = Vt::new(5, 20);
    let mut p = Screen::new(&vt);
    vt.feed(b"1\r\n2\r\n3\r\n4\r\n5");
    let _ = p.changes(&mut vt);
    vt.feed(b"\r\nseis");
    let ops = p.changes(&mut vt);
    if ops.first() != Some(&Op::ScrollUp(1)) || ops.len() > 20 + 3 || !p.up_to_date(&vt) || text(&vt, 4) != b"seis" {
        return Err(step);
    }

    // 10. Un programa de usuario escribe en la consola: /bin/uname, con la pantalla limpia antes.
    let step = 10;
    terminal_r3::write(b"\x1b[2J\x1b[H");
    if !super::try_run_binary(t, b"uname", b"") { return Err(step); }
    let seen = terminal_r3::with_state(|vt, _| (0..vt.rows).any(|y| contains(&vt.row_text(y), b"Portix"))).unwrap_or(false);
    if !seen { return Err(step); }

    // 11. CSI 6n: la respuesta es la posición del cursor (1-based), para el programa que pregunta.
    let step = 11;
    let mut vt = Vt::new(10, 40);
    vt.feed(b"\x1b[4;7H\x1b[6n");
    if vt.take_reply() != b"\x1b[4;7R" { return Err(step); }

    // 12. Autoajuste (la letra 11 de una fila de 10 baja a la siguiente) y tabulador (cada 8).
    let step = 12;
    let mut vt = Vt::new(3, 10);
    vt.feed(b"0123456789X\r\n\tT");
    if text(&vt, 0) != b"0123456789" || text(&vt, 1) != b"X" || vt.cell(8, 2).ch != b'T' { return Err(step); }

    Ok(())
}

/// `test_console`: cada línea sale sólo si pasaron los pasos que describe.
pub fn cmd_test_console(t: &mut Terminal) {
    let r = verify(t);
    let passed: u8 = match r { Ok(()) => u8::MAX, Err(p) => p.saturating_sub(1) };
    let ok = |n: u8| passed >= n;
    if r.is_ok() { t.write_line("  [OK] Consola de texto del nucleo (VT a pantalla completa): 100% PASS", LineColor::Success); }
    if ok(1) {
        let (cols, rows) = terminal_r3::with_state(|vt, _| (vt.cols, vt.rows)).unwrap_or((0, 0));
        t.write_line(&alloc::format!("  - Pantalla: la consola cubre la pantalla entera ({}x{} celdas) OK", cols, rows), LineColor::Normal);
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
        let name = CONSOLE_STEPS.get((p as usize).wrapping_sub(1)).copied().unwrap_or("?");
        t.write_line(&alloc::format!("  [FAIL] Consola de texto: paso {} ({})", p, name), LineColor::Error);
    }
}

/// [T-112 L2] `escritorio`: vuelve al escritorio (como Ctrl+Alt+F1) o, si no hay, pide a init que
/// lo abra otra vez (después de 3 fallos seguidos init deja de reintentar y espera esta orden).
pub fn cmd_desktop(t: &mut Terminal) {
    use crate::ui::desktop::{to_desktop, Missing};
    match to_desktop() {
        Ok(()) => t.write_line("  Escritorio al frente. Ctrl+Alt+F2 vuelve a esta consola.", LineColor::Success),
        Err(Missing::Screen) => t.write_line("  Otro programa tiene la pantalla: cierralo antes de volver al escritorio.", LineColor::Warning),
        Err(Missing::Session) => {
            let init_alive = crate::process::with_process(crate::process::INIT_PID, |_| ()).is_some();
            if init_alive && crate::process::signals::raise_for_pid(crate::process::INIT_PID, crate::process::signals::SIGUSR1) {
                t.write_line("  Abriendo el escritorio...", LineColor::Info);
            } else {
                t.write_line("  No hay escritorio: el sistema arranco sin PID 1 (raiz no montada).", LineColor::Error);
            }
        }
    }
}
