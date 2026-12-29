#!/usr/bin/env python3
"""T-111 L1: pruebas en el anfitrión de la lógica de ventanas de portix-wm.

Compila `userland/bin/portix-wm/src/window_logic.rs` (el mismo fichero que usa el gestor) con un
arnés de `#[test]` y la mezcla alfa de portix-rt (`alpha_blend`, extraída de `gfx.rs`). Cubre lo
que T-105 L6 borró sin probar: zonas de la barra de título, botones y área de cliente; apilamiento
y foco con clic, Tab, menú y barra de tareas; maximizar y restaurar con `orig_*`; arrastre y
límites del puntero; mosaico sin solapes; mezcla alfa.

Con `--before [fichero]` compila otra versión con la misma API (por defecto la copia de
`docs/evidencias/t111/windows_before.rs`, la lógica de `ebb3427`) y enseña qué pruebas fallan.
[T-268] La lógica vive ahora en `window_logic.rs`, con los nombres en inglés: la versión de
`--before` se compila tras cambiar sus nombres viejos por los de `OLD_NAMES`.
"""
from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host_rust  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
LOGIC = ROOT / "userland/bin/portix-wm/src/window_logic.rs"
BEFORE = ROOT / "docs/evidencias/t111/windows_before.rs"
GFX = ROOT / "userland/crates/portix-rt/src/gfx.rs"

# [T-268] Nombres de la API de ventanas.rs (y de windows_before.rs) → los de window_logic.rs.
OLD_NAMES = {
    "Abrir": "Open", "BARRA_TITULO": "TITLE_BAR", "Cerrar": "Close", "ClicMenu": "MenuClick",
    "Estado": "WindowState", "HUECO": "GAP", "MARGEN": "MARGIN", "MENU_ALTO": "MENU_HEIGHT",
    "MENU_ANCHO": "MENU_WIDTH", "MENU_FILA": "MENU_ROW", "MENU_PRIMERA_FILA": "MENU_FIRST_ROW",
    "MENU_SALIR": "MENU_EXIT", "Nada": "Nothing", "PESTANA_ANCHO": "TAB_WIDTH",
    "PESTANA_INICIO": "TAB_START", "PESTANA_PASO": "TAB_STEP", "PESTANA_RESERVA": "TAB_RESERVED",
    "RESERVA_TAREAS": "TASKBAR_RESERVED", "Salir": "Exit", "UMBRAL_ARRASTRE": "DRAG_THRESHOLD",
    "abrir": "open", "toggle_maximize": "toggle_maximize", "apply_tiling": "apply_tiling",
    "area_util": "usable_area", "arrastrar": "drag", "change_desktop": "switch_workspace",
    "cerrar": "close", "close_window": "close_window", "click_bar_tasks": "click_taskbar",
    "click_menu": "click_menu", "click_for_windows": "click_is_for_windows",
    "click_window": "click_window", "contiene": "contains", "inside": "inside",
    "start_drag": "start_drag", "in_bar": "on_title_bar",
    "in_taskbar": "in_taskbar", "on_close": "on_close", "in_client": "in_client",
    "on_maximize": "on_maximize", "on_minimize": "on_minimize", "enfocar": "focus",
    "entries_bar_tasks": "taskbar_entries", "enter_tiling": "enter_tiling",
    "fijar": "set_frame", "save_float": "save_floating", "limit_pointer": "clamp_pointer",
    "marco": "frame", "maximizada": "maximized", "menu_start": "start_menu_rect",
    "minimizada": "minimized", "minimizar": "minimize", "minimize_window": "minimize_window",
    "mosaico": "tile_rects", "nuevo": "new", "command_z": "z_order", "tab_in": "tab_at",
    "pestanas": "tabs", "exit_tiling": "leave_tiling", "overlaps": "overlaps",
    "next_tab": "next_tab", "soltar": "end_drag", "window_in": "window_at",
}


def translate_old_names(source: str) -> str:
    """La fuente de una versión con los nombres viejos, con los de ahora."""
    return re.sub(r"(?<![A-Za-z0-9_])[A-Za-z_][A-Za-z0-9_]*", lambda m: OLD_NAMES.get(m.group(0), m.group(0)), source)


def alpha_blend() -> str:
    """La función real de portix-rt, copiada de su fuente."""
    source = GFX.read_text(encoding="utf-8")
    m = re.search(r"pub fn alpha_blend\(src: u32, dst: u32, alpha: u8\) -> u32 \{.*?\n\}\n", source, re.S)
    if not m:
        raise AssertionError("no encuentro alpha_blend en portix-rt/src/gfx.rs")
    return m.group(0)


TESTS = r'''
const ANCHO: usize = 1024;
const ALTO: usize = 768;

fn tres() -> Vec<WindowState> {
    // Tres ventanas que se solapan en (300, 200), en el escritorio 1; z = 1, 2, 3.
    vec![
        WindowState::new(100, 100, 400, 300, 1, 1, false),
        WindowState::new(200, 150, 400, 300, 1, 2, false),
        WindowState::new(250, 180, 400, 300, 1, 3, true),
    ]
}

fn active_one(ws: &[WindowState]) -> Option<usize> {
    let a: Vec<usize> = (0..ws.len()).filter(|&i| ws[i].active).collect();
    assert!(a.len() <= 1, "hay {} ventanas activas a la vez: {:?}", a.len(), a);
    a.first().copied()
}

fn upper_one(ws: &[WindowState], esc: usize) -> Option<usize> {
    (0..ws.len()).filter(|&i| ws[i].visible && ws[i].workspace == esc).max_by_key(|&i| ws[i].z)
}

#[test]
fn client_area() {
    let w = WindowState::new(100, 50, 400, 300, 1, 1, true);
    assert!(!w.in_client(300, 77) && w.in_client(300, 78), "el área de cliente empieza bajo la barra de 28 px");
    assert!(w.in_client(100, 200) && !w.in_client(99, 200), "borde izquierdo");
    assert!(w.in_client(499, 349) && !w.in_client(500, 349) && !w.in_client(499, 350), "borde derecho e inferior");
    // La superficie Wayland se compone en (x + 2, y + 30): su centro (donde pulsa la sonda) es cliente.
    assert!(w.in_client(100 + 200, 50 + 30 + (300 - 30) / 2));
    let mut oculta = w.clone();
    oculta.close();
    assert!(!oculta.in_client(300, 100), "una ventana cerrada no tiene área de cliente");
}

#[test]
fn title_bar() {
    let w = WindowState::new(100, 50, 400, 300, 1, 1, true);
    assert!(w.on_title_bar(300, 50) && w.on_title_bar(300, 77) && !w.on_title_bar(300, 78), "la barra mide 28 px");
    assert!(w.on_title_bar(100, 60) && w.on_title_bar(499, 60) && !w.on_title_bar(99, 60) && !w.on_title_bar(500, 60), "todo el ancho");
    // Donde pulsan las sondas para elevar y para el doble clic: barra, sin botón.
    for px in [100 + 80, 100 + 200] {
        assert!(w.on_title_bar(px, 64) && !w.on_close(px, 64) && !w.on_minimize(px, 64) && !w.on_maximize(px, 64));
    }
    let mut oculta = w.clone();
    oculta.minimize();
    assert!(!oculta.on_title_bar(300, 60), "una ventana minimizada no recibe clics");
}

#[test]
fn bar_buttons() {
    let w = WindowState::new(100, 50, 400, 300, 1, 1, true);
    // [T-297] Los tres botones van a la DERECHA (cerrar desde x+w-34, maximizar
    // desde x+w-62, minimizar desde x+w-90; 26 px de ancho, y en y+4..y+24);
    // el semáforo decorativo de la izquierda ya no existe.
    assert!(w.on_close(100 + 400 - 15, 50 + 14), "[X] de la derecha (donde pulsan las sondas)");
    assert!(!w.on_close(100 + 400 - 35, 64) && !w.on_close(100 + 400 - 7, 64), "bordes de la [X]");
    assert!(w.on_close(479, 64), "centro de la [X]: x+w-21");
    assert!(w.on_maximize(451, 64), "centro de maximizar: x+w-49");
    assert!(w.on_minimize(423, 64), "centro de minimizar: x+w-77");
    assert!(!w.on_close(116, 64) && !w.on_minimize(130, 64) && !w.on_maximize(144, 64),
            "T-297: donde estaban los círculos ya no hay botones");
    assert!(!w.on_close(451, 64) && !w.on_close(423, 64) && !w.on_minimize(451, 64) && !w.on_maximize(423, 64));
    for px in 100..500 {
        for py in 50..78 {
            let n = w.on_close(px, py) as u8 + w.on_minimize(px, py) as u8 + w.on_maximize(px, py) as u8;
            assert!(n <= 1, "zonas de botón solapadas en ({}, {})", px, py);
            if n == 1 {
                assert!(w.on_title_bar(px, py), "botón fuera de la barra en ({}, {})", px, py);
            }
        }
    }
    let mut oculta = w.clone();
    oculta.close();
    assert!(!oculta.on_close(479, 64) && !oculta.on_minimize(423, 64) && !oculta.on_maximize(451, 64));
}

#[test]
fn click_goes_to_upper_and_raises() {
    let mut ws = tres();
    let mut z = 3;
    assert_eq!(window_at(&ws, 1, 300, 200), Some(2), "el clic en la zona común va a la de z mayor");
    assert_eq!(window_at(&ws, 1, 120, 120), Some(0), "donde solo está la de abajo, a ella");
    assert_eq!(window_at(&ws, 2, 300, 200), None, "otro escritorio no recibe clics");
    click_window(&mut ws, 0, &mut z);
    assert_eq!(active_one(&ws), Some(0));
    assert_eq!(window_at(&ws, 1, 300, 200), Some(0), "tras el clic queda encima");
    assert_eq!(z_order(&ws).last(), Some(&0), "y se pinta la última");
}

#[test]
fn paint_order_and_click() {
    // Seis ventanas apiladas en el mismo punto, con z desordenadas.
    let zs = [4usize, 9, 1, 7, 3, 8];
    let mut ws: Vec<WindowState> = zs.iter().map(|&z| WindowState::new(100, 100, 300, 200, 1, z, false)).collect();
    assert_eq!(z_order(&ws), vec![2, 4, 0, 3, 5, 1], "se pintan de z menor a mayor");
    assert_eq!(window_at(&ws, 1, 200, 200), Some(1), "el clic va a la de z mayor");
    ws[1].close();
    assert_eq!(window_at(&ws, 1, 200, 200), Some(5), "una cerrada no tapa a las de debajo");
    ws[5].workspace = 2;
    assert_eq!(window_at(&ws, 1, 200, 200), Some(3), "ni una de otro escritorio");
    let mut z = 9;
    for i in [2, 0, 4] {
        click_window(&mut ws, i, &mut z);
        assert_eq!(*z_order(&ws).last().unwrap(), i, "cada clic deja la pulsada la última en pintarse");
        assert_eq!(window_at(&ws, 1, 200, 200), Some(i));
    }
    let o = z_order(&ws);
    assert_eq!(&o[o.len() - 3..], &[2, 0, 4], "y las anteriores quedan debajo en el orden de los clics");
}

#[test]
fn start_menu() {
    let bar_y = ALTO - 46;
    let m = start_menu_rect(ALTO);
    assert_eq!(m, Rect::new(16, ALTO - 376, 260, 320));
    // [T-111 L3, T-112] Las 10 del menú de portix-wm (con «Consola de recuperación», «Instalar en
    // un disco» y «Ayuda»): la última acaba justo en la raya de «Salir al Shell».
    let rows = 10;
    assert!(MENU_FIRST_ROW + MENU_ROW * rows <= MENU_EXIT, "las 10 filas caben encima de Salir");
    for f in 0..rows {
        let y = m.y + 76 + f * 22;
        assert_eq!(click_menu(100, y, ALTO, rows, bar_y), MenuClick::Open(f));
        assert_eq!(click_menu(100, y + 21, ALTO, rows, bar_y), MenuClick::Open(f), "toda la fila");
    }
    assert_eq!(click_menu(100, m.y + 75, ALTO, rows, bar_y), MenuClick::Nothing, "encima de la primera fila");
    assert_eq!(click_menu(100, m.y + 76 + 22 * rows, ALTO, rows, bar_y), MenuClick::Exit, "debajo de la última, Salir");
    assert_eq!(click_menu(100, m.y + 76 + 22 * 9, ALTO, 9, bar_y), MenuClick::Nothing, "con 9 filas queda un hueco sin nada");
    assert_eq!(click_menu(100, m.y + 296, ALTO, rows, bar_y), MenuClick::Exit);
    assert_eq!(click_menu(100, m.y + 319, ALTO, rows, bar_y), MenuClick::Exit);
    assert_eq!(click_menu(m.x + 260, m.y + 100, ALTO, rows, bar_y), MenuClick::Close, "un clic fuera, a la derecha, lo cierra");
    assert_eq!(click_menu(600, 100, ALTO, rows, bar_y), MenuClick::Close, "un clic en el escritorio lo cierra");
    assert_eq!(click_menu(600, bar_y + 10, ALTO, rows, bar_y), MenuClick::Nothing, "un clic en la barra de tareas lo deja a la barra");
    // [T-111 L3] El clic en el menú abierto o en la barra no llega a la ventana de debajo.
    assert!(!click_is_for_windows(100, m.y + 76 + 7 * 22 + 11, ALTO, true, bar_y), "una fila del menu abierto no es de la ventana de debajo");
    assert!(click_is_for_windows(100, m.y + 76 + 7 * 22 + 11, ALTO, false, bar_y), "con el menu cerrado ese punto es de las ventanas");
    assert!(click_is_for_windows(600, 100, ALTO, true, bar_y), "fuera del menu, aunque este abierto, si");
    assert!(!click_is_for_windows(60, bar_y + 20, ALTO, false, bar_y), "la barra de tareas no es de las ventanas");
}

#[test]
fn tab_focuses_next_and_raises() {
    let mut ws = tres();
    ws.push(WindowState::new(0, 0, 100, 100, 2, 4, false)); // otro escritorio
    ws.push(WindowState::new(0, 0, 100, 100, 1, 5, false));
    ws[4].close(); // cerrada
    let mut z = 5;
    assert_eq!(tab(&mut ws, 1, &mut z), Some(0), "tras la última da la vuelta y salta cerradas y otros escritorios");
    assert_eq!(active_one(&ws), Some(0));
    assert_eq!(upper_one(&ws, 1), Some(0), "con Tab la ventana enfocada queda encima: el teclado va a una ventana que se ve");
    assert_eq!(tab(&mut ws, 1, &mut z), Some(1));
    assert_eq!(upper_one(&ws, 1), Some(1));
    assert_eq!(window_at(&ws, 1, 300, 200), Some(1));
}

#[test]
fn open_from_menu_stays_active_on_top() {
    let mut ws = tres();
    let mut z = 3;
    ws[0].close();
    open(&mut ws, 0, &mut z);
    assert!(ws[0].visible);
    assert_eq!(active_one(&ws), Some(0), "abrir desde el menú quita el foco a las demás");
    assert_eq!(upper_one(&ws, 1), Some(0), "y no la deja tapada");
}

#[test]
fn closing_active_passes_focus_upward() {
    let mut ws = tres();
    close_window(&mut ws, 2);
    assert!(!ws[2].visible && !ws[2].in_taskbar());
    assert_eq!(active_one(&ws), Some(1), "tras cerrar, el teclado va a la de más arriba");
    close_window(&mut ws, 0); // no era la activa: el foco no cambia
    assert_eq!(active_one(&ws), Some(1));
}

#[test]
fn switching_desktop_focuses_upper() {
    let mut ws = tres();
    ws.push(WindowState::new(0, 0, 100, 100, 4, 1, false)); // la tienda, sola en el escritorio 4
    ws.push(WindowState::new(0, 0, 100, 100, 2, 5, false));
    ws.push(WindowState::new(0, 0, 100, 100, 2, 6, false));
    switch_workspace(&mut ws, 4);
    assert_eq!(active_one(&ws), Some(3), "en el escritorio 4 el teclado va a su única ventana");
    switch_workspace(&mut ws, 2);
    assert_eq!(active_one(&ws), Some(5), "a la de más arriba del nuevo escritorio");
    switch_workspace(&mut ws, 3);
    assert_eq!(active_one(&ws), None, "un escritorio vacío no deja el foco en una ventana que no se ve");
    switch_workspace(&mut ws, 1);
    assert_eq!(active_one(&ws), Some(2));
}

#[test]
fn taskbar_minimizes_and_restores() {
    let mut ws = tres();
    let mut z = 3;
    assert_eq!(taskbar_entries(&ws, 1), vec![0, 1, 2]);
    click_taskbar(&mut ws, 2, &mut z); // la activa: se minimiza
    assert!(!ws[2].visible);
    assert_eq!(taskbar_entries(&ws, 1), vec![0, 1, 2], "una ventana minimizada sigue en la barra de tareas");
    assert_eq!(active_one(&ws), Some(1));
    click_taskbar(&mut ws, 2, &mut z); // vuelve
    assert!(ws[2].visible && !ws[2].minimized);
    assert_eq!(active_one(&ws), Some(2));
    assert_eq!(upper_one(&ws, 1), Some(2));
    click_taskbar(&mut ws, 0, &mut z); // una inactiva: se enfoca
    assert_eq!(active_one(&ws), Some(0), "elegir otra en la barra deja una sola activa");
    assert_eq!(upper_one(&ws, 1), Some(0));
    minimize_window(&mut ws, 1);
    close_window(&mut ws, 1);
    assert!(!taskbar_entries(&ws, 1).contains(&1), "cerrada ya no está en la barra");
}

#[test]
fn tabs_only_where_drawn() {
    // Barra de 1008 px (pantalla de 1024): caben 3 pestañas antes del reloj
    // ([T-297] TAB_RESERVED=272: el reloj va pegado al botón de teclado).
    let (bar_x, bar_w) = (8usize, 1008usize);
    let ws: Vec<WindowState> = (0..8).map(|i| WindowState::new(0, 0, 100, 100, 1, i + 1, false)).collect();
    let p = tabs(&ws, 1, bar_x, bar_w);
    assert_eq!(p, vec![(0, 294), (1, 414), (2, 534)]);
    for &(_, x) in &p {
        assert!(x + TAB_WIDTH <= bar_x + bar_w - TAB_RESERVED, "pestaña en x={} encima del reloj", x);
    }
    assert_eq!(tab_at(&ws, 1, bar_x, bar_w, 300), Some(0));
    assert_eq!(tabs(&ws, 1, 8, 1904).len(), 8, "en 1920 px caben las 8");
    assert_eq!(tab_at(&ws, 1, bar_x, bar_w, 410), None, "entre pestañas no hay ninguna");
    assert_eq!(tab_at(&ws, 1, bar_x, bar_w, 654 + 10), None, "donde iría la cuarta (no dibujada), el clic no elige una ventana invisible");
}

#[test]
fn maximize_restore_with_orig() {
    let mut w = WindowState::new(100, 100, 400, 300, 1, 1, true);
    // La arrastra primero: restaurar tiene que volver a donde la dejó el usuario.
    w.start_drag(150, 110);
    assert!(w.drag(250, 210, ANCHO, ALTO));
    w.end_drag();
    let flotante = w.frame();
    assert_eq!(flotante, Rect::new(200, 200, 400, 300));
    w.toggle_maximize(ANCHO, ALTO);
    assert!(w.maximized, "el botón verde / doble clic maximiza");
    assert_eq!(w.frame(), usable_area(ANCHO, ALTO), "maximizada ocupa el área útil (sin la barra de tareas)");
    assert_eq!(usable_area(ANCHO, ALTO), Rect::new(10, 10, 1004, 703));
    w.start_drag(300, 20);
    assert!(!w.drag(600, 400, ANCHO, ALTO), "una ventana maximizada no se arrastra");
    assert_eq!(w.frame(), usable_area(ANCHO, ALTO));
    w.toggle_maximize(ANCHO, ALTO);
    assert!(!w.maximized);
    assert_eq!(w.frame(), flotante, "restaurar vuelve a la posición y el tamaño de antes");
}

#[test]
fn exit_tiling_returns_to_place() {
    let mut ws = tres();
    ws[0].start_drag(110, 110);
    ws[0].drag(310, 260, ANCHO, ALTO);
    ws[0].end_drag();
    let before: Vec<Rect> = ws.iter().map(|w| w.frame()).collect();
    enter_tiling(&mut ws, 1, ANCHO, ALTO);
    assert_ne!(ws[0].frame(), before[0]);
    leave_tiling(&mut ws);
    let after: Vec<Rect> = ws.iter().map(|w| w.frame()).collect();
    assert_eq!(after, before, "al salir del mosaico cada ventana vuelve a su sitio, también la arrastrada");
    // Maximizada al entrar: al salir vuelve a su posición flotante, no al tamaño maximizado.
    ws[1].toggle_maximize(ANCHO, ALTO);
    enter_tiling(&mut ws, 1, ANCHO, ALTO);
    leave_tiling(&mut ws);
    assert_eq!(ws[1].frame(), before[1]);
}

#[test]
fn drag_threshold_inside_screen() {
    let mut w = WindowState::new(100, 100, 400, 300, 1, 1, true);
    w.start_drag(150, 110);
    assert!(!w.drag(153, 113, ANCHO, ALTO), "un clic quieto (3 px) no mueve la ventana");
    assert_eq!((w.x, w.y), (100, 100));
    assert!(w.drag(160, 130, ANCHO, ALTO));
    assert_eq!((w.target_x, w.target_y), (110, 120), "la ventana sigue al puntero con el mismo desfase");
    w.drag(5000, 5000, ANCHO, ALTO);
    assert_eq!((w.target_x, w.target_y), (ANCHO - 400, ALTO - 300), "no sale por la derecha ni por abajo");
    w.drag(0, 0, ANCHO, ALTO);
    assert_eq!((w.target_x, w.target_y), (0, 0), "ni por la izquierda ni por arriba");
    assert!(w.end_drag());
    assert_eq!((w.x, w.y), (0, 0), "al soltar queda en el destino");
    assert!(!w.end_drag() && !w.drag(300, 300, ANCHO, ALTO), "sin botón pulsado no hay arrastre");
}

#[test]
fn pointer_inside_screen() {
    assert_eq!(clamp_pointer(10, 20, ANCHO, ALTO), (10, 20));
    assert_eq!(clamp_pointer(5000, 5000, ANCHO, ALTO), (ANCHO - 1, ALTO - 1));
    assert_eq!(clamp_pointer(-5, -3, ANCHO, ALTO), (0, 0), "una coordenada negativa es el borde izquierdo/superior, no el derecho");
}

#[test]
fn tiling_without_solapes_with_any_number() {
    let area = usable_area(ANCHO, ALTO);
    for n in 1..=10usize {
        let mut ws: Vec<WindowState> = (0..n).map(|i| WindowState::new(20 + 3 * i, 30 + 2 * i, 300, 200, 1, i + 1, false)).collect();
        ws.push(WindowState::new(5, 5, 50, 50, 2, 99, false)); // otro escritorio: no se toca
        enter_tiling(&mut ws, 1, ANCHO, ALTO);
        assert_eq!(ws[n].frame(), Rect::new(5, 5, 50, 50), "n={}: el mosaico movió una ventana de otro escritorio", n);
        for i in 0..n {
            let r = ws[i].frame();
            assert!(r.w > 0 && r.h > 0, "n={}: ventana {} vacía", n, i);
            assert!(r.inside(&area), "n={}: ventana {} {:?} fuera del área útil {:?}", n, i, r, area);
            for j in 0..i {
                assert!(!r.overlaps(&ws[j].frame()), "n={}: se solapan las ventanas {} {:?} y {} {:?}", n, j, ws[j].frame(), i, r);
            }
        }
    }
    assert_eq!(tile_rects(1, ANCHO, ALTO), vec![area]);
    assert_eq!(tile_rects(2, ANCHO, ALTO)[1], Rect::new(10 + 498 + 8, 10, 498, 703), "dos columnas como antes");
}

#[test]
fn mix_alfa_by_layers() {
    // Referencia: la misma cuenta, canal a canal.
    fn canal(s: u32, d: u32, a: u32) -> u32 { (s * a + d * (255 - a)) / 255 }
    fn referencia(src: u32, dst: u32, a: u8) -> u32 {
        let a = a as u32;
        (canal(src >> 16 & 0xFF, dst >> 16 & 0xFF, a) << 16)
            | (canal(src >> 8 & 0xFF, dst >> 8 & 0xFF, a) << 8)
            | canal(src & 0xFF, dst & 0xFF, a)
    }
    let fondo = 0x102030u32;
    let capas = [(0xFF0000u32, 128u8), (0x00FF00, 64), (0x0000FF, 200), (0xFFFFFF, 30)];
    let (mut pix, mut esperado) = (fondo, fondo);
    for &(c, a) in &capas {
        pix = alpha_blend(c, pix, a);
        esperado = referencia(c, esperado, a);
        assert_eq!(pix, esperado, "capa {:06x} a={}", c, a);
    }
    // El orden de las capas importa (no es conmutativa con alfa parcial)...
    let ab = alpha_blend(0x0000FF, alpha_blend(0xFF0000, fondo, 128), 128);
    let ba = alpha_blend(0xFF0000, alpha_blend(0x0000FF, fondo, 128), 128);
    assert_ne!(ab, ba);
    // ...y una capa opaca tapa todo lo de debajo.
    assert_eq!(alpha_blend(0x445566, pix, 255), 0x445566);
}

#[test]
fn mix_alfa() {
    let (blanco, negro, rojo, azul) = (0xFFFFFFu32, 0x000000u32, 0xFF0000u32, 0x0000FFu32);
    assert_eq!(alpha_blend(rojo, azul, 0), azul, "alfa 0: el fondo");
    assert_eq!(alpha_blend(rojo, azul, 255), rojo, "alfa 255: el color");
    assert_eq!(alpha_blend(0x123456, 0x123456, 77), 0x123456, "mismo color: no cambia");
    let medio = alpha_blend(blanco, negro, 128);
    for c in [medio >> 16 & 0xFF, medio >> 8 & 0xFF, medio & 0xFF] {
        assert!((127..=129).contains(&c), "blanco al 50 % sobre negro: {:06x}", medio);
    }
    let mut previous = 0;
    for a in 0..=255u8 {
        let r = alpha_blend(blanco, negro, a) >> 16 & 0xFF;
        assert!(r >= previous, "la mezcla tiene que crecer con alfa (a={})", a);
        previous = r;
        let m = alpha_blend(rojo, azul, a);
        assert_eq!(m >> 8 & 0xFF, 0, "un canal a 0 en los dos sigue a 0");
        assert_eq!(m >> 24, 0, "no se sale de 24 bits");
    }
}
'''


TESTS_RUST = re.findall(r"#\[test\]\nfn (\w+)\(\)", TESTS)

# Los 15 títulos que T-105 L6 borró porque nombraban esta lógica sin probarla (T-111). Vuelven
# con su número, un nombre que dice lo que se prueba y las pruebas de arriba que lo respaldan:
# la suite (headless_runner, sección de portix-wm) los cuenta y cada uno pasa solo si pasan todas
# las suyas.
TITLES = [
    ("TEST 3089: portix-wm compone capas con la mezcla alfa de portix-rt (anfitrion)",
     ["mix_alfa_by_layers"]),
    ("TEST 3096: portix-wm separa el area de cliente de la barra de titulo (anfitrion)",
     ["client_area"]),
    ("TEST 3097: portix-wm reconoce la barra de titulo como zona de arrastre (anfitrion)",
     ["title_bar"]),
    ("TEST 3098: botones de la barra de portix-wm: cerrar, minimizar y maximizar sin solaparse (anfitrion)",
     ["bar_buttons"]),
    ("TEST 3101: en portix-wm el clic sube y activa la ventana de mas arriba (anfitrion)",
     ["click_goes_to_upper_and_raises"]),
    ("TEST 3102: en portix-wm cerrar, minimizar o cambiar de escritorio pasa el foco a la de mas arriba (anfitrion)",
     ["closing_active_passes_focus_upward", "switching_desktop_focuses_upper"]),
    ("TEST 3104: menu de inicio de portix-wm: filas, Salir y cierre con un clic fuera (anfitrion)",
     ["start_menu"]),
    ("TEST 3218: portix-wm arrastra con umbral de 4 px sin sacar la ventana de la pantalla (anfitrion)",
     ["drag_threshold_inside_screen"]),
    ("TEST 3221: portix-wm pinta y reparte los clics por profundidad con varias ventanas (anfitrion)",
     ["paint_order_and_click"]),
    ("TEST 3867: en portix-wm Tab enfoca la siguiente ventana y la sube (anfitrion)",
     ["tab_focuses_next_and_raises"]),
    ("TEST 3869: portix-wm maximiza y restaura con orig_*, tambien al salir del mosaico (anfitrion)",
     ["maximize_restore_with_orig", "exit_tiling_returns_to_place"]),
    ("TEST 3875: el puntero de portix-wm no sale de la pantalla, tampoco con coordenadas negativas (anfitrion)",
     ["pointer_inside_screen"]),
    ("TEST 3940: mezcla alfa de portix-rt canal a canal de 8 bits (anfitrion)",
     ["mix_alfa"]),
    ("TEST 4181: mosaico de portix-wm sin solapes de 1 a 10 ventanas en 1024x768 (anfitrion)",
     ["tiling_without_solapes_with_any_number"]),
    ("TEST 4582: portix-wm enfoca y sube al abrir desde el menu o la barra de tareas (anfitrion)",
     ["open_from_menu_stays_active_on_top", "taskbar_minimizes_and_restores",
      "tabs_only_where_drawn"]),
]


def harness(windows: Path) -> str:
    path = str(windows).replace("\\", "/")
    header = f'#![allow(dead_code)]\nextern crate alloc;\n#[path = "{path}"]\nmod window_logic;\nuse window_logic::*;\n'
    return header + alpha_blend() + TESTS


def results(windows: Path = LOGIC) -> tuple[dict[str, bool] | None, str]:
    """Compila y corre el arnés. Devuelve ({prueba: pasó}, salida); None si no hay rustc o no compila."""
    import subprocess
    import tempfile
    import toolchain
    compiler = host_rust.rustc()
    if not compiler:
        return None, "sin rustc en el anfitrion"
    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp) / "t111_windows_host.rs"
        binary = Path(tmp) / "t111_windows_host"
        if windows.resolve() != LOGIC.resolve():
            translated = Path(tmp) / "window_logic.rs"
            translated.write_text(translate_old_names(windows.read_text(encoding="utf-8")), encoding="utf-8")
            windows = translated
        source.write_text(harness(windows.resolve()), encoding="utf-8")
        r = subprocess.run([compiler, toolchain.more(ROOT), "--edition=2021", "--test", str(source),
                            "-o", str(binary)], cwd=ROOT, capture_output=True, text=True, timeout=300)
        if r.returncode:
            return None, "no compila\n" + r.stderr[-3000:]
        r = subprocess.run([str(binary), "--test-threads=1"], capture_output=True, text=True, timeout=120)
    output = r.stdout + r.stderr
    state = {n: e == "ok" for n, e in re.findall(r"^test (\w+) \.\.\. (ok|FAILED)$", r.stdout, re.M)}
    return state, output


def by_title(state: dict[str, bool] | None) -> list[tuple[str, bool, str]]:
    """(título, pasó, detalle) para los 15 títulos; una prueba que no corrió cuenta como fallo."""
    rows = []
    for title, tests in TITLES:
        if state is None:
            rows.append((title, False, "el arnes no corrio"))
            continue
        bad = [p for p in tests if not state.get(p, False)]
        rows.append((title, not bad, ("fallan: " + ", ".join(bad)) if bad else ", ".join(tests)))
    return rows


class LogicWindows(unittest.TestCase):
    def test_each_title_has_its_tests(self):
        backed = [p for _, ps in TITLES for p in ps]
        self.assertEqual(len(TITLES), 15)
        self.assertEqual(len({t.split(":")[0] for t, _ in TITLES}), 15, "números repetidos")
        self.assertEqual(sorted(set(backed)), sorted(TESTS_RUST),
                         "cada prueba respalda algún título y cada título nombra pruebas que existen")

    def test_logic_of_windows_of_portix_wm(self):
        output = host_rust.run(self, "t111_windows_host", harness(LOGIC))
        self.assertIn(f"test result: ok. {len(TESTS_RUST)} passed", output)


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--before":
        state, output = results(Path(sys.argv[2]) if len(sys.argv) > 2 else BEFORE)
        print(output)
        for title, ok, detail in by_title(state):
            print(("PASS " if ok else "FAIL ") + title + "  (" + detail + ")")
        sys.exit(0)
    unittest.main()
