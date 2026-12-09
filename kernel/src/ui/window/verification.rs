// kernel/src/ui/window/verification.rs — Recorrido sintético del escritorio
//
// `test_ui` crea un WindowManager aparte (sin pintar ni tocar el disco: con
// `persistir = false` no escribe la marca de la Ayuda ni apaga) y lo recorre
// con clics y teclas en las mismas coordenadas que pinta `render.rs`.
// Después ejecuta las órdenes de la Consola de recuperación.

use super::render::{calc_tecla, estado_red, texto_reloj, CALC_TECLAS};
use super::types::*;

/// Centro de la entrada `n` del menú (contando el separador como entrada).
fn y_menu(wm: &WindowManager, n: usize) -> i32 {
    let (_, y, _) = wm.rect_menu();
    let mut iy = y + 4;
    for e in MENU.iter().take(n) {
        iy += if e.is_some() { MENU_ITEM_H } else { MENU_SEP_H };
    }
    iy + MENU_ITEM_H / 2
}

/// [T-106] Nombre de cada paso de `run_interactive_verification`, en orden:
/// `PASOS_UI[n - 1]` es el paso `n`. `test_ui` lo usa para decir cuál falló.
pub const PASOS_UI: [&str; 15] = [
    "seis ventanas y seis iconos, nada abierto",
    "menu desde la barra inferior abre la Calculadora",
    "Calculadora por teclado (7*6=42, +8=50)",
    "Calculadora con clics (division por 0 avisa)",
    "Monitor desde la barra superior y sus 4 pestanas",
    "datos reales: procesos, red y reloj del RTC",
    "iconos: Archivos y doble clic",
    "Archivos: lugares, Subir y Atras",
    "Editor: escritura, salto de linea y borrado",
    "ventanas: arrastrar, redimensionar, minimizar y cerrar",
    "Apagar pide confirmacion",
    "Consola de recuperacion: teclado, uptime, ps y free",
    "redireccion > a un fichero del VFS",
    "tuberia cat | grep",
    "mount (ext2) y cache (Page Cache)",
];

fn solo_enfocada(wm: &WindowManager, idx: usize) -> bool {
    wm.windows[idx].visible && wm.windows[idx].is_focused
        && wm.windows.iter().filter(|w| w.is_focused).count() == 1
}

impl WindowManager {
    /// Recorre el escritorio paso a paso. `Ok(())` si pasan los 15 pasos;
    /// `Err(n)` con el primer paso que falla (1..=15, ver [`PASOS_UI`]): los
    /// pasos `1..n` sí pasaron y `test_ui` sólo imprime las líneas de esos.
    pub fn run_interactive_verification() -> Result<(), u8> {
        let mut paso: u8;
        let hw = crate::arch::hardware::HardwareInfo::detect_all();
        let mut wm = WindowManager::new();
        wm.persistir = false;
        // Punto de partida fijo: si es el primer arranque la Ayuda está abierta.
        wm.close_window(V_AYUDA);

        // 1. Seis ventanas y seis iconos con nombre claro; nada abierto.
        paso = 1;
        if wm.windows.len() != N_VENTANAS || wm.icons.len() != 6 { return Err(paso); }
        if wm.windows.iter().any(|w| w.visible) { return Err(paso); }
        if wm.icons.iter().any(|i| i.label.len() < 4) { return Err(paso); }

        // 2. Menú desde la barra inferior: abre, y la entrada Calculadora la abre.
        paso = 2;
        let _ = wm.handle_mouse_down(40, BARRA_INF_Y + 14, &hw);
        if !wm.start_menu_open || !wm.menu_abajo { return Err(paso); }
        let y = y_menu(&wm, 3);
        let _ = wm.handle_mouse_down(40, y, &hw);
        if wm.start_menu_open || !solo_enfocada(&wm, V_CALC) { return Err(paso); }

        // 3. Calculadora por teclado: 7*6=42 y +8 Enter = 50.
        paso = 3;
        for &ch in b"c7*6=" { let _ = wm.handle_key_char(ch); }
        if wm.calc_display != "42" { return Err(paso); }
        let _ = wm.handle_key_char(b'+');
        let _ = wm.handle_key_char(b'8');
        let _ = wm.handle_enter(&hw);
        if wm.calc_display != "50" { return Err(paso); }

        // 4. Calculadora con clics en las teclas pintadas: C 9 / 0 = -> aviso, no pánico.
        paso = 4;
        let w = &wm.windows[V_CALC];
        let (cx, cy, cw, ch) = (w.x + 6, w.y + 30, w.w as i32 - 12, w.h as i32 - 36);
        let (kw, kh) = calc_tecla(cw as usize, ch as usize);
        let tecla = |t: &str| -> (i32, i32) {
            for (r, fila) in CALC_TECLAS.iter().enumerate() {
                for (k, x) in fila.iter().enumerate() {
                    if *x == t {
                        return (cx + 4 + k as i32 * (kw + 6) + kw / 2, cy + 44 + r as i32 * (kh + 6) + kh / 2);
                    }
                }
            }
            (0, 0)
        };
        for t in ["C", "9", "/", "0", "="] {
            let (x, y) = tecla(t);
            let _ = wm.handle_mouse_down(x, y, &hw);
        }
        if !wm.calc_display.starts_with("Error") { return Err(paso); }

        // 5. Menú desde la barra superior: Monitor; pestañas por teclado y por clic.
        paso = 5;
        let _ = wm.handle_mouse_down(40, 14, &hw);
        if !wm.start_menu_open || wm.menu_abajo { return Err(paso); }
        let y = y_menu(&wm, 4);
        let _ = wm.handle_mouse_down(40, y, &hw);
        if !solo_enfocada(&wm, V_MONITOR) { return Err(paso); }
        for (k, t) in [(b'2', 1), (b'3', 2), (b'4', 3), (b'1', 0)] {
            let _ = wm.handle_key_char(k);
            if wm.monitor_tab != t { return Err(paso); }
        }
        let (mx, my) = (wm.windows[V_MONITOR].x + 6, wm.windows[V_MONITOR].y + 30);
        let _ = wm.handle_mouse_down(mx + 2 * 112 + 20, my + 10, &hw);
        if wm.monitor_tab != 2 { return Err(paso); }

        // 6. Datos reales: la tabla de procesos del Monitor lee la del planificador,
        //    el estado de red sale de la tarjeta y el reloj del RTC.
        paso = 6;
        let pids = crate::process::get_all_active_pids();
        if pids.iter().any(|&p| crate::process::get_process_snapshot(p).is_none()) { return Err(paso); }
        let red = estado_red();
        let hay_nic = crate::drivers::net::nic::tarjeta() != crate::drivers::net::nic::Tarjeta::Ninguna;
        if hay_nic == (red == "Sin tarjeta de red") { return Err(paso); }
        if red.starts_with("Red: ") && crate::net::get_ip() == [0, 0, 0, 0] { return Err(paso); }
        let reloj = texto_reloj(crate::time::rtc::now_epoch());
        if !reloj.ends_with(" UTC") || texto_reloj(0) != "01-01-1970  00:00 UTC" { return Err(paso); }
        crate::drivers::serial::log("UI", &alloc::format!("test_ui: red='{}' reloj='{}' procesos={}", red, reloj, pids.len()));

        // 7. Iconos: Archivos abre la carpeta del usuario; el segundo clic de un
        //    doble clic no relanza nada.
        paso = 7;
        let ic = wm.icons[1];
        let _ = wm.handle_mouse_down(ic.x + 10, ic.y + 10, &hw);
        if !solo_enfocada(&wm, V_ARCHIVOS) || wm.explorer_path != "/home/user" { return Err(paso); }
        wm.bring_to_front(V_CALC);
        let _ = wm.handle_mouse_down(ic.x + 10, ic.y + 10, &hw);
        if !solo_enfocada(&wm, V_CALC) { return Err(paso); }

        // 8. Archivos: lugares, subir y atrás.
        paso = 8;
        let w = &wm.windows[V_ARCHIVOS];
        let (ax, ay) = (w.x + 6, w.y + 30);
        wm.bring_to_front(V_ARCHIVOS);
        let lug = super::render::lugares();
        let n = lug.len() as i32 - 1;
        let _ = wm.handle_mouse_down(ax + 20, ay + 30 + 6 + 24 * n + 4, &hw);
        if wm.explorer_path != lug[n as usize].0 { return Err(paso); }
        wm.explorer_navigate("/home/user");
        let _ = wm.handle_mouse_down(ax + 90, ay + 10, &hw); // Subir
        if wm.explorer_path != "/home" { return Err(paso); }
        let _ = wm.handle_mouse_down(ax + 20, ay + 10, &hw); // Atrás
        if wm.explorer_path != "/home/user" { return Err(paso); }

        // 9. Editor: escribir, mover el cursor, borrar y salto de línea en memoria.
        paso = 9;
        let ic = wm.icons[2];
        let _ = wm.handle_mouse_down(ic.x + 10, ic.y + 10, &hw);
        if !solo_enfocada(&wm, V_EDITOR) { return Err(paso); }
        for &c in b"hola" { let _ = wm.handle_key_char(c); }
        let _ = wm.handle_enter(&hw);
        for &c in b"mundoX" { let _ = wm.handle_key_char(c); }
        let _ = wm.handle_backspace();
        if wm.editor_lines.len() != 2 || wm.editor_lines[0] != "hola" || wm.editor_lines[1] != "mundo"
            || !wm.editor_modified { return Err(paso); }

        // 10. Ventanas: arrastrar, redimensionar, minimizar desde la barra y cerrar.
        paso = 10;
        let (x0, y0, w0, h0) = (wm.windows[V_EDITOR].x, wm.windows[V_EDITOR].y, wm.windows[V_EDITOR].w, wm.windows[V_EDITOR].h);
        let _ = wm.handle_mouse_down(x0 + 40, y0 + 12, &hw);
        if wm.dragging_window != Some(V_EDITOR) { return Err(paso); }
        let _ = wm.handle_mouse_move(x0 + 70, y0 + 32);
        let _ = wm.handle_mouse_up();
        if wm.windows[V_EDITOR].x != x0 + 30 || wm.windows[V_EDITOR].y != y0 + 20 { return Err(paso); }
        let (x1, y1) = (wm.windows[V_EDITOR].x, wm.windows[V_EDITOR].y);
        let (ex, ey) = (x1 + w0 as i32 - 5, y1 + h0 as i32 - 5);
        let _ = wm.handle_mouse_down(ex, ey, &hw);
        if wm.resizing_window != Some(V_EDITOR) { return Err(paso); }
        let _ = wm.handle_mouse_move(ex - 40, ey - 30);
        let _ = wm.handle_mouse_up();
        if wm.windows[V_EDITOR].w != w0 - 40 || wm.windows[V_EDITOR].h != h0 - 30 { return Err(paso); }
        let pos = match wm.ventanas_en_barra().iter().position(|&i| i == V_EDITOR) { Some(p) => p as i32, None => return Err(paso) };
        let _ = wm.handle_mouse_down(100 + pos * 160 + 20, BARRA_INF_Y + 14, &hw);
        if !wm.windows[V_EDITOR].is_minimized { return Err(paso); }
        let _ = wm.handle_mouse_down(100 + pos * 160 + 20, BARRA_INF_Y + 14, &hw);
        if wm.windows[V_EDITOR].is_minimized || !wm.windows[V_EDITOR].is_focused { return Err(paso); }
        let cerrar = (wm.windows[V_EDITOR].x + wm.windows[V_EDITOR].w as i32 - 16, wm.windows[V_EDITOR].y + 12);
        let _ = wm.handle_mouse_down(cerrar.0, cerrar.1, &hw);
        if wm.windows[V_EDITOR].visible { return Err(paso); }

        // 11. Apagar pide confirmación (y en la verificación nunca apaga).
        paso = 11;
        let _ = wm.handle_mouse_down(40, BARRA_INF_Y + 14, &hw);
        let y = y_menu(&wm, 9);
        let _ = wm.handle_mouse_down(40, y, &hw);
        if wm.confirmar_energia.is_none() || !wm.toast_visible || !wm.start_menu_open { return Err(paso); }
        let _ = wm.handle_mouse_down(950, 700, &hw);
        if wm.start_menu_open { return Err(paso); }

        // 12. Consola de recuperación (sólo desde el menú): teclado y una orden real.
        paso = 12;
        let _ = wm.handle_mouse_down(40, 14, &hw);
        let y = y_menu(&wm, 7);
        let _ = wm.handle_mouse_down(40, y, &hw);
        if !solo_enfocada(&wm, V_CONSOLA) { return Err(paso); }
        for &ch in b"uptime" { let _ = wm.handle_key_char(ch); }
        if wm.term_input != "uptime" { return Err(paso); }
        let _ = wm.handle_enter(&hw);
        if !wm.term_input.is_empty() || !wm.term_lines.iter().any(|l| l.contains("PIT ticks")) { return Err(paso); }
        wm.execute_term_command("ps", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("PID") && l.contains("COMMAND")) { return Err(paso); }
        wm.execute_term_command("free", &hw);
        if !wm.term_lines.iter().any(|l| l.starts_with("Memoria: Total")) { return Err(paso); }

        // 13. Redireccion de comando a archivo VFS (>)
        paso = 13;
        wm.execute_term_command("echo Portix_Sovereign_OS_2026 > /tmp/redirection_test.txt", &hw);
        if !read_vfs_file("/tmp/redirection_test.txt").map_or(false, |c| c.contains("Portix_Sovereign_OS_2026")) {
            return Err(paso);
        }

        // 14. Pipeline de comandos con filtro grep
        paso = 14;
        wm.execute_term_command("cat /tmp/redirection_test.txt | grep Portix", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("Portix_Sovereign_OS_2026")) {
            return Err(paso);
        }


        // 15. Montaje Ext2 y Telemetria de Page Cache
        paso = 15;
        wm.execute_term_command("mount", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("type ext2")) {            return Err(paso);
        }
        wm.execute_term_command("cache", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("Page Cache")) {            return Err(paso);
        }

        Ok(())
    }
}
