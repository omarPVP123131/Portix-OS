//! Pasos del bucle principal del escritorio: lanzar los clientes Wayland, seguir sus ranuras, leer
//! las sesiones en pty, los clics en el área de cliente, las acciones sobre ventanas y el repintado.
//!
//! Separados de `main()` en `main.rs` sin cambiar lo que hacen (T-268): cada función es un tramo
//! del bucle copiado tal cual; lo que el tramo marcaba (`needs_redraw` y afines) se devuelve.

use super::*;


/// Lo que se hace con una ventana tras recorrerlas todas (cambia el foco de las demás).
#[derive(Clone, Copy)]
pub(super) enum Action {
    Close,
    Minimize,
    Maximize,
}

/// Una ventana Wayland dibuja su contenido al tamaño que elige el cliente: tras maximizar o
/// restaurar se le pide el nuevo (xdg_toplevel.configure). El marco sigue después a la superficie.
fn request_client_size(win: &Window, wayland: Option<&mut wayland::WaylandServer>) {
    if !(11..=14).contains(&win.id) {
        println!("[WM-RESIZE] ventana={} maximizada={} {}x{}", win.id, win.maximized, win.width, win.height);
        return;
    }
    let slot = win.id - 11;
    let cw = win.width.saturating_sub(4) as u32;
    let ch = win.height.saturating_sub(32) as u32;
    match wayland.map(|server| server.request_resize_slot(slot, cw, ch)) {
        Some(Ok(true)) => println!("[WM-RESIZE] slot={} -> {}x{} maximizada={}", slot, cw, ch, win.maximized),
        Some(Ok(false)) | None => println!("[WM-RESIZE] slot={} sin cliente", slot),
        Some(Err(e)) => println!("[WM-RESIZE] slot={} rc={}", slot, e),
    }
}

/// Índices de ventana ordenados de abajo arriba según `z` (orden de pintado).
pub(super) fn z_order(wins: &[Window]) -> alloc::vec::Vec<usize> {
    window_logic::z_order(wins)
}

/// Ventana visible más alta (mayor `z`) del workspace que contiene el punto.
pub(super) fn top_window_at(wins: &[Window], ws: usize, px: usize, py: usize) -> Option<usize> {
    window_logic::window_at(wins, ws, px, py)
}

/// [MILESTONE2] Lanza los clientes Wayland que piden `--wayland-exec` (uno por grupo), `--wayland-client`,
/// `--wayland-terminal` o `--wayland-gtk4`. Devuelve el pid del cliente principal (-1 si no arrancó).
pub(super) fn launch_wayland_clients(server: &wayland::WaylandServer, exec_groups: &[Vec<&[u8]>], exec_cmd: &[&[u8]],
                                     launch_exec: bool, launch_terminal: bool, launch_gtk4: bool, wayland_gl: bool,
                                     wayland_children: &mut Vec<i32>) -> i32 {
    let mut wayland_child = -1i32;
    // [MILESTONE2] Un hijo por cada --wayland-exec (slots 0..3 del servidor).
    if launch_exec && exec_groups.len() > 1 {
        for group in exec_groups {
            match server.launch_exec_env(group[0], &group[..], env_for(group[0])) {
                Ok(pid) => {
                    wayland_children.push(pid);
                    let name = core::str::from_utf8(group[0]).unwrap_or("exec");
                    println!("[T006-WM-CLIENT] Linux {} pid={}", name, pid);
                }
                Err(e) => println!("[T006-WM-FAIL] fork cliente rc={}", e),
            }
        }
    }
    let launched = if wayland_gl && launch_exec && exec_groups.len() <= 1 {
        server.launch_exec_gl(exec_cmd[0], &exec_cmd[..])
    } else if launch_exec && exec_groups.len() > 1 {
        Ok(wayland_children.first().copied().unwrap_or(-1))
    } else if launch_exec {
        server.launch_exec_env(exec_cmd[0], &exec_cmd[..], env_for(exec_cmd[0]))
    } else if launch_terminal {
        server.launch_debian_terminal()
    } else if launch_gtk4 {
        server.launch_gtk4()
    } else {
        server.launch_debian_client()
    };
    match launched {
        Ok(pid) => {
            wayland_child = pid;
            if pid > 0 && wayland_children.is_empty() { wayland_children.push(pid); }
            if launch_exec {
                let name = core::str::from_utf8(exec_cmd[0]).unwrap_or("exec");
                println!("[T006-WM-CLIENT] Linux {} pid={}", name, pid);
            } else {
                let name = if launch_terminal {
                    "weston-terminal"
                } else if launch_gtk4 {
                    "gtk4-widget-factory"
                } else {
                    "weston-simple-shm"
                };
                println!("[T006-WM-CLIENT] Debian {} pid={}", name, pid);
            }
        }
        Err(e) => println!("[T006-WM-FAIL] fork cliente rc={}", e),
    }
    wayland_child
}

/// [MILESTONE2] Estado por slot: ventana 11+slot por cliente simultaneo. Ajusta el marco al tamaño y al
/// título de cada superficie y la muestra u oculta según tenga frame. Devuelve qué ranuras tienen
/// frame y si hay que repintar.
pub(super) fn update_wayland_slots(server: &wayland::WaylandServer, wins: &mut [Window], fb: &Framebuffer,
                                   tiling_mode: bool, slot_had_frame: &mut [bool; 4],
                                   slot_pass_pending: &mut [bool; 4], z_counter: &mut usize) -> ([bool; 4], bool) {
    let mut slot_frames = [false; 4];
    let mut needs_redraw = false;
    for slot in 0..4usize {
        let wi = IDX_WL0 + slot;
        slot_frames[slot] = server.slot_has_frame(slot);
        if slot_frames[slot] {
            if let Some((cw, ch)) = server.slot_size(slot) {
                let target_w = (cw + 4).max(160).min(fb.width.saturating_sub(wins[wi].x));
                let target_h = (ch + 32).max(120).min(fb.height.saturating_sub(wins[wi].y));
                if wins[wi].width != target_w || wins[wi].height != target_h {
                    wins[wi].width = target_w;
                    wins[wi].height = target_h;
                    // Maximizada o en mosaico, orig_* guarda el tamaño flotante al que volver.
                    if !wins[wi].maximized && !tiling_mode {
                        wins[wi].orig_width = target_w;
                        wins[wi].orig_height = target_h;
                    }
                    println!("[WM-SLOT] slot={} ventana={} x={} y={} w={} h={}", slot, wins[wi].id, wins[wi].x, wins[wi].y, target_w, target_h);
                    needs_redraw = true;
                }
            }
            if let Some(t) = server.slot_title(slot) {
                if wins[wi].dynamic_title.as_deref() != Some(t) {
                    wins[wi].dynamic_title = Some(alloc::string::String::from(t));
                    needs_redraw = true;
                }
            }
        }
        if slot_frames[slot] != slot_had_frame[slot] {
            slot_had_frame[slot] = slot_frames[slot];
            wins[wi].visible = slot_frames[slot];
            if slot_frames[slot] {
                window_logic::open(wins, wi, z_counter);
                slot_pass_pending[slot] = true;
                // Always announce the geometry when a slot maps its
                // first frame: a surface whose size equals the slot's
                // default (254x282) would otherwise never be reported
                // (the size-change branch above stays silent) and the
                // test harness could not see the window at all.
                println!("[WM-SLOT] slot={} ventana={} x={} y={} w={} h={}", slot, wins[wi].id, wins[wi].x, wins[wi].y, wins[wi].width, wins[wi].height);
            }
            needs_redraw = true;
        }
    }
    (slot_frames, needs_redraw)
}

/// Lee lo que escribieron los programas de la Terminal, el Editor y la recuperación, y ajusta su
/// rejilla al tamaño de la ventana. Devuelve si hay que repintar.
pub(super) fn pump_sessions(sessions: &mut Sessions, wins: &mut [Window]) -> bool {
    let mut needs_redraw = false;
    // [T-111 L2] Lo que escriben bash y nano: al emulador (y se repinta). No cuenta como
    // actividad del usuario: la sesión se cierra igual por inactividad.
    if let Some(s) = sessions.terminal.as_mut() {
        let alive = s.alive;
        if s.read_output() { needs_redraw = true; }
        if alive && !s.alive { s.notice("bash ha terminado. Pulsa Intro para abrir otro."); }
    }
    if let Some(s) = sessions.editor.as_mut() {
        if s.read_output() { needs_redraw = true; }
        if !s.alive {
            // Al salir nano (Ctrl+X) se cierra su ventana.
            s.terminate();
            sessions.editor = None;
            window_logic::close_window(wins, IDX_EDITOR);
            needs_redraw = true;
        }
    }
    if let Some(s) = sessions.recovery.as_mut() {
        let alive = s.alive;
        if s.read_output() { needs_redraw = true; }
        // La ventana se queda abierta: el resultado de la instalación sigue a la vista.
        if alive && !s.alive { s.notice("La recuperacion ha terminado. Pulsa Intro para abrir la consola."); }
    }
    // La rejilla sigue al tamaño de la ventana (maximizar, mosaico): TIOCSWINSZ y SIGWINCH.
    for (idx, s) in [(IDX_TERMINAL, sessions.terminal.as_mut()), (IDX_EDITOR, sessions.editor.as_mut()),
                     (IDX_RECOVERY, sessions.recovery.as_mut())] {
        if let Some(s) = s {
            let (f, c) = grid_size(&wins[idx]);
            if (f, c) != (s.vt.rows, s.vt.cols) { s.redimensionar(f, c); needs_redraw = true; }
        }
    }
    needs_redraw
}

/// Clic en el área de cliente de una ventana: pestañas del Monitor, calculadora, Archivos y
/// Portix-Store. Devuelve si hay que repintar y, si se eligió un fichero en Archivos, su ruta para
/// abrirlo en el Editor.
pub(super) fn click_client_area(win: &mut Window, mx: usize, my: usize, calc: &mut Calculator,
                                store: &mut Store) -> (bool, Option<alloc::string::String>) {
    let mut needs_redraw = false;
    let mut open_in_editor: Option<alloc::string::String> = None;
    // ── Interaction with Window 1: Monitor Tabs & Refresh ──
    if win.id == 1 {
        // Check tab clicks
        let tabs_y = win.y + 32;
        if my >= tabs_y && my < tabs_y + 22 {
            for i in 0..4 {
                let bx = win.x + 12 + i * 86;
                if mx >= bx && mx < bx + 80 {
                    win.tab_idx = i;
                    win.refresh();
                    needs_redraw = true;
                    break;
                }
            }
            // Check refresh button
            let r_btn_x = win.x + win.width - 100;
            if mx >= r_btn_x && mx < r_btn_x + 88 {
                win.metric_refresh_cnt += 1;
                win.refresh();
                needs_redraw = true;
            }
        }
    }

    // ── Interaction with Window 3: Calculator Buttons ──────
    if win.id == 3 {
        let lcd_x = win.x + 20;
        let lcd_y = win.y + 36;
        let lcd_w = win.width - 40;
        let start_y = lcd_y + 46;
        let btn_w = (lcd_w - 24) / 4;
        let btn_h = 30;

        let grid = [
            ["7", "8", "9", "/"],
            ["4", "5", "6", "*"],
            ["1", "2", "3", "-"],
            ["C", "0", "=", "+"],
        ];

        for (row_idx, row) in grid.iter().enumerate() {
            for (col_idx, &label) in row.iter().enumerate() {
                let bx = lcd_x + col_idx * (btn_w + 8);
                let by = start_y + row_idx * (btn_h + 8);
                if mx >= bx && mx < bx + btn_w && my >= by && my < by + btn_h {
                    calc.click_btn(label);
                    needs_redraw = true;
                }
            }
        }
    }

    // ── Ventana 5: Archivos (Subir y entrar en directorios) ──
    if win.id == 5 {
        let btn_x = win.x + win.width - 90;
        if mx >= btn_x && mx < btn_x + 76 && my >= win.y + 38 && my < win.y + 58 {
            let r = win.path.trim_end_matches('/');
            let parent = match r.rfind('/') { Some(0) | None => "/", Some(k) => &r[..k] };
            win.path = alloc::string::String::from(parent);
            win.refresh();
            needs_redraw = true;
        } else if my >= win.y + 64 {
            let row = (my - win.y - 64) / 18;
            match win.entries.get(row).cloned() {
                Some((name, true)) => {
                    let base = win.path.trim_end_matches('/');
                    win.path = alloc::format!("{}/{}", base, name);
                    win.refresh();
                    needs_redraw = true;
                }
                // [T-111 L2] Un fichero se abre con nano en el Editor de texto.
                Some((name, false)) => {
                    let base = win.path.trim_end_matches('/');
                    open_in_editor = Some(alloc::format!("{}/{}", base, name));
                }
                None => {}
            }
        }
    }

    // ── Interaccion con la ventana 9: Portix-Store (acciones reales via /bin/pkg) ──
    if win.id == 9 && mx >= win.x && my >= win.y {
        match store.hit(mx - win.x, my - win.y, win.width) {
            Some(StoreHit::Update) => { store.update(); needs_redraw = true; }
            Some(StoreHit::Row(i)) => { store.toggle(i); needs_redraw = true; }
            None => {}
        }
    }
    (needs_redraw, open_in_editor)
}

/// Aplica el cierre, la minimización o la maximización elegidos en el recorrido de las ventanas.
/// Devuelve si hay que recalcular el mosaico.
pub(super) fn apply_window_action(w_idx: usize, a: Action, wins: &mut [Window], sessions: &mut Sessions,
                                  z_counter: &mut usize, tiling_mode: bool, fb: &Framebuffer,
                                  wayland: &mut Option<wayland::WaylandServer>) -> bool {
    let mut need_tiling_recalc = false;
    match a {
        Action::Close => {
            // Cerrar la Terminal o el Editor cierra su programa (SIGHUP), como en Linux.
            if w_idx == IDX_TERMINAL { if let Some(mut t) = sessions.terminal.take() { t.terminate(); } }
            if w_idx == IDX_EDITOR { if let Some(mut t) = sessions.editor.take() { t.terminate(); } }
            if w_idx == IDX_RECOVERY { if let Some(mut t) = sessions.recovery.take() { t.terminate(); } }
            if w_idx == IDX_HELP { mark_help_seen(); }
            window_logic::close_window(wins, w_idx);
            need_tiling_recalc = true;
        }
        Action::Minimize => {
            window_logic::minimize_window(wins, w_idx);
            need_tiling_recalc = true;
        }
        Action::Maximize => {
            window_logic::click_window(wins, w_idx, z_counter);
            if tiling_mode {
                // En mosaico las posiciones las pone el mosaico: no se maximiza.
                println!("[WM-RESIZE] ventana={} en mosaico: sin cambios", wins[w_idx].id);
            } else {
                wins[w_idx].toggle_maximize(fb.width, fb.height);
                request_client_size(&wins[w_idx], wayland.as_mut());
            }
        }
    }
    need_tiling_recalc
}

/// Repinta el escritorio: fondo, iconos, ventanas del escritorio actual (con la superficie de cada
/// cliente Wayland), menú de inicio, barra de tareas y cursor.
pub(super) fn repaint(fb: &Framebuffer, wins: &[Window], current_workspace: usize, calc: &Calculator,
                      sessions: &Sessions, store: &Store, wayland: &Option<wayland::WaylandServer>,
                      slot_pass_pending: &mut [bool; 4], start_menu_open: bool, tiling_mode: bool,
                      mx: usize, my: usize) {
    draw_wallpaper(&fb);
    draw_desktop_icons(&fb);
    for i in z_order(&wins) {
        let win = &wins[i];
        if win.workspace == current_workspace {
            win.draw(&fb, &calc, &sessions, &store);
            if (11..=14).contains(&win.id) && win.visible {
                let slot = win.id - 11;
                if let Some(server) = wayland.as_ref() {
                    if server.composite_slot_at(slot, &fb, win.x + 2, win.y + 30) && slot_pass_pending[slot] {
                        println!("[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm slot={}", slot);
                        slot_pass_pending[slot] = false;
                    }
                }
            }
        }
    }
    draw_start_menu(&fb, start_menu_open);
    draw_taskbar(&fb, &wins, start_menu_open, current_workspace, tiling_mode);
    draw_cursor(&fb, mx, my);
}
