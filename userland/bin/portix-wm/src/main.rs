#![no_std]
#![no_main]

use portix_rt::{println, getpid, yield_now, Framebuffer, get_mouse};

/// [T-112] Pausa corta de la sesión cuando una vuelta del bucle no tuvo trabajo.
fn idle_pause() {
    let req = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 5_000_000 };
    let _ = portix_rt::process::nanosleep(&req, None);
}
use portix_rt::gfx::{poll_key_code, keys};

extern crate alloc;

mod font;
mod truetype; // [T-227] lector y rasterizador de la fuente de `font.rs`
mod pty_session;
mod store;
mod window_logic;
// [T-112] Un solo intérprete VT: el de la consola del núcleo, que la Terminal comparte.
// `tomar_subidas` es de la consola del núcleo (repintado por diferencias); aquí no se usa.
#[allow(dead_code)]
#[path = "../../../../kernel/src/ui/vt.rs"]
mod vt;
#[path = "../../portix-wl/src/real.rs"]
mod wayland;
use store::{Store, StoreHit};

// Submódulos separados de este fichero (T-268); se reexportan enteros.
mod calculator;
mod sessions;
mod help;
mod doom;
mod window;
mod draw;
mod args;
mod main_loop;
mod keyboard_layout; // [T-229]
use calculator::*;
use sessions::*;
use help::*;
use doom::*;
use window::*;
use draw::*;
use args::*;
use main_loop::*;

// ── Window Definition ────────────────────────────────────────────────────────
// Posiciones en `wins` (el `id` de cada ventana no cambia).
// [T-107] La ventana «Cliente externo» (id 4, índice 3) se retiró el 2026-12-07: solo contaba
// clics y aparecía si `winclient` dejaba un fichero en /tmp/wm. Los índices bajaron uno.
const IDX_FILES: usize = 3;
const IDX_VISOR: usize = 4;
const IDX_STORE: usize = 5;
const IDX_WL0: usize = 6; // primera de las cuatro ranuras Wayland (ids 11-14)
const IDX_TERMINAL: usize = 1;
/// [T-111 L2] Editor de texto (id 7): nano en su pty. Va detrás de las ranuras Wayland.
const IDX_EDITOR: usize = 10;
/// [T-111 L3] Consola de recuperación (id 8): /bin/recuperacion en su pty (/dev/recuperacion).
const IDX_RECOVERY: usize = 11;
/// Fila del menú que abre la recuperación con el asistente de instalación.
const MENU_INSTALL: &str = "Instalar en un disco";
/// [T-112] La Ayuda (ventana 15), que antes era del escritorio del núcleo.
const IDX_HELP: usize = 12;
/// Existe en cuanto se cierra la Ayuda: desde entonces no vuelve a abrirse sola.
const HELP_SEEN_MARK: &str = "/var/lib/portix/ayuda-vista";

/// Aplicaciones del menú de inicio, en orden, con el índice de su ventana en `wins`.
const MENU_APPS: [(&str, u32, usize); 10] = [
    ("Terminal", 0x60a5fa, IDX_TERMINAL),
    ("Archivos", 0xfbbf24, IDX_FILES),
    ("Editor de texto", 0xf0abfc, IDX_EDITOR),
    ("Portix-Store", 0x34d399, IDX_STORE),
    ("Visor de texto", 0x818cf8, IDX_VISOR),
    ("Calculadora", 0xa3e635, 2),
    ("Monitor del Sistema", 0x93c5fd, 0),
    // [T-111 L3] Las dos abren la ventana de recuperación: la consola, o el asistente de `install`.
    ("Consola de recuperación", 0xfb923c, IDX_RECOVERY),
    (MENU_INSTALL, 0xf43f5e, IDX_RECOVERY),
    ("Ayuda", 0x22d3ee, IDX_HELP),
];

use alloc::string::String;
use alloc::vec::Vec;

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, envp: *const *const u8) -> i32 {
    let pid = getpid();
    println!("==========================================================");
    println!(" [PORTIX-WM] Iniciando Servidor de Ventanas Interactivo   ");
    println!(" [PORTIX-WM] PID: {} | Espacio de Usuario (Ring 3 Rust)   ", pid);
    println!("==========================================================");

    let fb = match Framebuffer::acquire() {
        Some(fb) => fb,
        None => {
            println!("[PORTIX-WM] Error: No se pudo mapear el framebuffer");
            return 1;
        }
    };
    keyboard_layout::load(); // [T-229] la distribución que tiene el núcleo, para la barra
    font::init(fb.width, fb.height); // [T-227] glifos de la fuente TrueType, antes de pintar

    println!("[PORTIX-WM] Framebuffer mapeado: {}x{}x{} pitch={} (modo real via SYS_FB_INFO)", fb.width, fb.height, fb.bpp, fb.pitch);

    let mut wayland = match wayland::WaylandServer::new() {
        Ok(server) => Some(server),
        Err(e) => {
            println!("[T006-WM-FAIL] socket Wayland rc={}", e);
            None
        }
    };
    let mut wayland_child = -1i32;
    let mut wayland_children: alloc::vec::Vec<i32> = alloc::vec::Vec::new();
    // [T-226] DOOM lanzado desde el icono: la sesión no se cierra por inactividad mientras viva
    // (un timedemo, o jugar solo con el teclado del cliente), y se recoge al terminar.
    let mut doom_pid = -1i32;
    let exec_groups = argument_exec_multi(argc, argv);
    let exec_cmd = argument_exec_slice(argc, argv);
    let launch_exec = !exec_cmd.is_empty();
    let launch_simple = argument_present(argc, argv, b"--wayland-client");
    let launch_terminal = argument_present(argc, argv, b"--wayland-terminal");
    let launch_gtk4 = argument_present(argc, argv, b"--wayland-gtk4");
    let wayland_gl = argument_present(argc, argv, b"--wayland-gl");
    if launch_exec || launch_simple || launch_terminal || launch_gtk4 {
        if let Some(server) = wayland.as_ref() {
            wayland_child = launch_wayland_clients(server, &exec_groups, &exec_cmd, launch_exec, launch_terminal,
                                                   launch_gtk4, wayland_gl, &mut wayland_children);
        }
    }

    // [T-111 L2] Terminal y Editor de texto: 80x32 celdas si caben (T-227: 8x16 px cada una).
    let vt_width = (80 * font::cell_w() + 12).min(fb.width.saturating_sub(24));
    let vt_height = (32 * CEL_H + 38).min(fb.height.saturating_sub(100));
    let mut wins = [
        Window::new(1, 60, 45, 460, 310, "Monitor del Sistema (Ring 3)", false, 1),
        Window::new(2, fb.width.saturating_sub(vt_width + 12), 40, vt_width, vt_height, "Terminal", true, 1),
        Window::new(3, 60, 370, 420, 290, "Calculadora Nativa en Rust (Ring 3)", true, 1),
        Window::new(5, 70, 50, 480, 320, "Archivos", true, 2),
        Window::new(6, 560, 50, 440, 320, "Visor de texto", false, 2),
        Window::new(9, 20, 60, 470, 340, "Portix-Store (pkg real: HTTPS + SHA-256)", true, 4),
        Window::new(11, 340, 190, 254, 282, "Cliente Wayland (wl_shm)", true, 1),
        Window::new(12, 620, 210, 254, 282, "Cliente Wayland 2 (wl_shm)", false, 1),
        Window::new(13, 60, 420, 254, 282, "Cliente Wayland 3 (wl_shm)", false, 1),
        Window::new(14, 620, 420, 254, 282, "Cliente Wayland 4 (wl_shm)", false, 1),
        Window::new(7, 80, 60, vt_width, vt_height, "Editor de texto", false, 1),
        Window::new(8, 100, 70, vt_width, vt_height, "Consola de recuperación", false, 1),
        Window::new(15, 120, 60, (68 * font::cell_w() + 40).min(fb.width.saturating_sub(24)), (HELP_TEXT.len() * 16 + 60).min(fb.height.saturating_sub(100)), "Ayuda", false, 1),
    ];
    for w in wins.iter_mut().skip(IDX_WL0) { w.visible = false; }
    wins[IDX_VISOR].path = alloc::string::String::from("/etc/os-release");
    for w in wins.iter_mut() { w.refresh(); }
    // [HITO2] Con clientes Wayland (--wayland-exec y afines) el escritorio
    // arranca SIN las ventanas demo builtin: solapaban los marcos de los
    // slots (la Terminal en (530,45,470,310) cubria todo el slot 1) y los
    // clics de titulo/X caian en las builtin segun el z-order, impidiendo
    // enfocar o cerrar los clientes reales (sondas 5b/5d/6).
    if launch_exec || launch_simple || launch_terminal || launch_gtk4 {
        for w in wins.iter_mut().take(IDX_WL0) { w.visible = false; }
    }
    {
        let mut menu = alloc::string::String::new();
        for (i, &(name, _, _)) in MENU_APPS.iter().enumerate() {
            if i > 0 { menu.push_str(", "); }
            menu.push_str(name);
        }
        println!("[PORTIX-WM] Menu de inicio: {}", menu);
    }

    let mut current_workspace = 1usize;
    let mut tiling_mode = false;

    let mut calc = Calculator::new();
    let mut sessions = Sessions { terminal: None, editor: None, recovery: None, envp };
    // La Terminal abierta al empezar es bash de verdad (sin clientes Wayland, que la ocultan).
    if wins[IDX_TERMINAL].visible { sessions.open_terminal(&wins[IDX_TERMINAL]); }
    let mut store = Store::new();
    println!("[PORTIX-WM] Portix-Store: {} paquetes en el indice ({}), {} instalados", store.pkgs.len(), store.index_source, store.pkgs.iter().filter(|p| p.installed).count());
    let mut start_menu_open = false;

    // Initial Desktop Rendering
    draw_wallpaper(&fb);
    draw_desktop_icons(&fb);
    for i in z_order(&wins) {
        let win = &wins[i];
        if win.workspace == current_workspace {
            win.draw(&fb, &calc, &sessions, &store);
            if (11..=14).contains(&win.id) && win.visible {
                if let Some(server) = wayland.as_ref() {
                    server.composite_slot_at(win.id - 11, &fb, win.x + 2, win.y + 30);
                }
            }
        }
    }
    draw_taskbar(&fb, &wins, start_menu_open, current_workspace, tiling_mode);

    println!("[PORTIX-WM] Escritorio y ventanas interactivas renderizadas con exito.");
    println!("[PORTIX-WM] Servidor de ventanas listo para interaccion de usuario.");

    let mut prev_mx = 512usize;
    let mut prev_my = 384usize;
    draw_cursor(&fb, prev_mx, prev_my);

    let mut idle_ticks = 0usize;
    let mut prev_lbtn = false;
    let mut prev_rbtn = false;
    let mut z_counter: usize = wins.len() + 1;
    // Una sola ventana activa al empezar, y encima: la Terminal (si se ve; con clientes Wayland
    // las propias están ocultas y el foco lo toma el primer cliente que pinta).
    for w in wins.iter_mut() { w.active = false; }
    if wins[1].visible { window_logic::focus(&mut wins, 1, &mut z_counter); }
    // [T-112] La Ayuda del primer arranque, encima de todo (la única que se abre sola).
    // [T-112 L2] `--sesion`: lo lanza init. No se cierra por inactividad, no lee la serie (eso lo
    // decide el núcleo) y, cuando vuelve de la consola (Ctrl+Alt+F1, SIGCONT), se repinta entero.
    let is_session = argument_present(argc, argv, b"--sesion");
    if is_session {
        if portix_rt::process::install_handler(portix_rt::syscall::SIGCONT, on_resume).is_err() {
            println!("[PORTIX-WM] aviso: sin manejador de SIGCONT; al volver de la consola no se repintara");
        }
        println!("[PORTIX-WM] sesion de escritorio de init (Ctrl+Alt+F2: consola de texto)");
    }
    if !(launch_exec || launch_simple || launch_terminal || launch_gtk4) && first_boot_help(is_session) {
        window_logic::open(&mut wins, IDX_HELP, &mut z_counter);
        println!("[PORTIX-WM] Ayuda de primer arranque abierta ({} no existe)", HELP_SEEN_MARK);
    }
    let wayland_had_frame = false;
    let wayland_pass_pending = false;
    // [HITO2] Estado por slot (ventanas 11..14 = indices 10..13).
    let mut slot_had_frame = [false; 4];
    let mut slot_pass_pending = [false; 4];
    // [HITO2] Doble clic en barra de titulo de ventana Wayland = resize.
    let mut last_title_click_ms = 0u64;
    let mut last_title_click_win = 0usize;
    // [FRENTE B-3] La sesion se cierra tras IDLE_EXIT_MS reales sin entrada
    // (CLOCK_MONOTONIC), no tras N vueltas de bucle: asi un operador (o la
    // suite por serial) tiene tiempo real para interactuar con Portix-Store.
    const IDLE_EXIT_MS: u64 = 8000;
    fn mono_ms() -> u64 {
        let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let _ = portix_rt::clock_gettime(1, &mut ts);
        (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
    }
    let mut last_input_ms = mono_ms();
    // [2.2.0] Contabilidad de la entrada, para que una prueba que no ve su
    // orden diga por qué: no llegó nada, llegó sin el salto de línea, o llegó
    // con el foco en otra ventana (y se descartó).
    let mut keys_received = 0usize;
    let mut keys_to_terminal = 0usize;
    let mut keys_unrouted = 0usize;

    loop {
        let mut user_active = false;
        let mut needs_redraw = RESUMED.swap(false, core::sync::atomic::Ordering::AcqRel);

        if doom_pid > 0 {
            let mut st = 0i32;
            // WNOHANG: el bucle del compositor no espera nunca al juego.
            if portix_rt::syscall::sys_waitpid(doom_pid, &mut st as *mut i32, 1) == doom_pid as i64 {
                println!("[WM-DOOM] terminado pid={} status={}", doom_pid, st);
                doom_pid = -1;
                needs_redraw = true;
            }
        }

        if let Some(server) = wayland.as_mut() {
            match server.poll(&fb) {
                Ok(changed) => { if changed { needs_redraw = true; } }
                Err(e) => {
                    println!("[T006-WM-FAIL] protocolo Wayland rc={}", e);
                    needs_redraw = true;
                }
            }
        }
        // [HITO2] Estado por slot: ventana 11+slot por cliente simultaneo.
        let mut slot_frames = [false; 4];
        if let Some(server) = wayland.as_ref() {
            let (frames, redraw) = update_wayland_slots(server, &mut wins, &fb, tiling_mode, &mut slot_had_frame,
                                                        &mut slot_pass_pending, &mut z_counter);
            slot_frames = frames;
            if redraw { needs_redraw = true; }
        }
        let _wayland_frame_now = slot_frames.iter().any(|f| *f);
        let _ = wayland_had_frame; let _ = wayland_pass_pending;
        let focused_slot = (0..4usize).find(|&slot| wins[IDX_WL0 + slot].active && wins[IDX_WL0 + slot].visible && wins[IDX_WL0 + slot].workspace == current_workspace);
        let wayland_focused = focused_slot.is_some();
        if let Some(server) = wayland.as_mut() {
            for slot in 0..4usize {
                let is_active = focused_slot == Some(slot);
                if let Err(e) = server.set_slot_focus(slot, is_active) {
                    println!("[T006-WM-FAIL] foco Wayland rc={}", e);
                }
            }
        }

        if pump_sessions(&mut sessions, &mut wins) { needs_redraw = true; }

        // 1. Teclado. Atajos del escritorio (con cualquier ventana delante, también la Terminal):
        //    F5-F8 escritorio 1-4, F9 mosaico, F11 siguiente ventana, F12 salir al shell. Con la
        //    Terminal o el Editor delante, todas las demás teclas (Tab, q, Esc, flechas, Ctrl+…)
        //    son de bash o nano. Varias teclas por vuelta mientras vayan a una sesión.
        let mut quit = false;
        for _ in 0..32 {
            let Some(cod) = poll_key_code() else { break };
            user_active = true;
            keys_received += 1;
            let mut workspace_switch = None;
            match cod {
                c if c == keys::F1 + 11 => { quit = true; break; } // F12
                c if c == keys::F1 + 10 => { // F11
                    if window_logic::tab(&mut wins, current_workspace, &mut z_counter).is_some() { needs_redraw = true; }
                    break;
                }
                c if c == keys::F1 + 8 => { // F9
                    tiling_mode = !tiling_mode;
                    if tiling_mode { window_logic::enter_tiling(&mut wins, current_workspace, fb.width, fb.height); }
                    else { window_logic::leave_tiling(&mut wins); }
                    needs_redraw = true;
                    break;
                }
                c if c >= keys::F1 + 4 && c <= keys::F1 + 7 => workspace_switch = Some((c - keys::F1 - 3) as usize),
                _ => {}
            }
            if let Some(n) = workspace_switch {
                current_workspace = n;
                window_logic::switch_workspace(&mut wins, current_workspace);
                if tiling_mode { apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height); }
                println!("[WM-ESCRITORIO] {}", n);
                needs_redraw = true;
                break;
            }
            let in_front = |i: usize| wins[i].active && wins[i].visible && wins[i].workspace == current_workspace;
            if in_front(IDX_TERMINAL) {
                keys_to_terminal += 1;
                match sessions.terminal.as_mut() {
                    Some(s) if s.alive => s.send_key(cod),
                    _ => if cod == 0x0A || cod == 0x0D { sessions.open_terminal(&wins[IDX_TERMINAL]); needs_redraw = true; },
                }
                continue;
            }
            if in_front(IDX_EDITOR) {
                if let Some(s) = sessions.editor.as_mut() { if s.alive { s.send_key(cod); } }
                continue;
            }
            if in_front(IDX_RECOVERY) {
                match sessions.recovery.as_mut() {
                    Some(s) if s.alive => s.send_key(cod),
                    _ => if cod == 0x0A || cod == 0x0D { sessions.open_recovery(&wins[IDX_RECOVERY], false); needs_redraw = true; },
                }
                continue;
            }
            if cod >= 0x100 { keys_unrouted += 1; break; }
            let ch = cod as u8 as char;
            if ch == '\t' {
                // Tab, fuera de la Terminal y el Editor, es del WM: deja el foco Wayland y sale con q.
                // La ventana enfocada sube encima: el teclado va a una ventana que se ve.
                if window_logic::tab(&mut wins, current_workspace, &mut z_counter).is_some() {
                    needs_redraw = true;
                }
            } else if wayland_focused {
                if let Some(server) = wayland.as_mut() {
                    match server.slot_key_char(focused_slot.unwrap_or(0), ch) {
                        Ok(true) => needs_redraw = true,
                        Ok(false) => {}
                        Err(e) => println!("[T006-WM-FAIL] tecla Wayland rc={}", e),
                    }
                }
            } else {
                if ch == 'q' || ch == 'Q' || ch == '\x1B' {
                    quit = true;
                    break;
                }
                // Teclado hacia Portix-Store (ventana 9) cuando esta visible y activa
                if in_front(IDX_STORE) {
                    if ch == 'u' { store.update(); needs_redraw = true; }
                    else if let Some(d) = ch.to_digit(10) { if d >= 1 { store.toggle((d - 1) as usize); needs_redraw = true; } }
                } else {
                    keys_unrouted += 1;
                }
            }
            break;
        }
        if quit { break; }

        // 2. Process Mouse input
        if let Some(mouse) = get_mouse() {
            let (mx, my) = window_logic::clamp_pointer(mouse.x, mouse.y, fb.width, fb.height);
            let lbtn = mouse.buttons & 0x01 != 0;
            let lclick = lbtn && !prev_lbtn;
            let mut wayland_consumed = false;
            let mut consumed_slot: Option<usize> = None;
            if mx != prev_mx || my != prev_my || lbtn != prev_lbtn {
                for slot in 0..4usize {
                    let wi = IDX_WL0 + slot;
                    if !wins[wi].visible || wins[wi].workspace != current_workspace { continue; }
                    let x0 = wins[wi].x + 2;
                    let y0 = wins[wi].y + 30;
                if let Some(server) = wayland.as_mut() {
                    match server.slot_pointer_input(slot, mx as i32, my as i32, x0 as i32, y0 as i32, lbtn, true) {
                        Ok(consumed) => {
                            if consumed {
                                if !wayland_consumed { consumed_slot = Some(slot); }
                                wayland_consumed = true;
                            }
                        }
                        Err(e) => println!("[T006-WM-FAIL] puntero Wayland rc={}", e),
                    }
                }
                // SIN break: el evento debe llegar a TODOS los slots para que
                // cada cliente actualice su estado de puntero (enter/leave).
                // Cortar en el primer consumidor dejaba al cliente anterior
                // con pointer_inside=true para siempre y sus clics futuros se
                // descartaban por la region/estado obsoleto.
                }
            }
            if wayland_consumed && lclick {
                let wi = IDX_WL0 + consumed_slot.unwrap_or(0);
                window_logic::click_window(&mut wins, wi, &mut z_counter);
                needs_redraw = true;
            }
            // Z-order: sólo la ventana visible más alta bajo el puntero recibe el clic.
            // [T-111 L3] Ni la barra de tareas ni el menú abierto pasan el clic a la ventana de debajo.
            let for_windows = window_logic::click_is_for_windows(mx, my, fb.height, start_menu_open, fb.height.saturating_sub(46));
            let top_hit = if lclick && !wayland_consumed && for_windows { top_window_at(&wins, current_workspace, mx, my) } else { None };
            if lclick {
                let mut det = [0u32; 20];
                let mut n = 0usize;
                for w in wins.iter() {
                    if (11..=14).contains(&w.id) && w.visible && n + 4 <= det.len() {
                        det[n] = w.id as u32; det[n+1] = w.x as u32;
                        det[n+2] = w.y as u32; det[n+3] = (w.width as u32) << 16 | w.height as u32;
                        n += 4;
                    }
                }
                println!("[WM-CLICK] x={} y={} ws={} consumido={} top={:?} slots={:x?}",
                         mx, my, current_workspace, wayland_consumed, top_hit, &det[..n]);
            }
            // Boton derecho: informa la posicion real del puntero (sin accion en el escritorio).
            let rbtn = mouse.buttons & 0x02 != 0;
            if rbtn && !prev_rbtn { println!("[WM-POINTER] x={} y={}", mx, my); }
            prev_rbtn = rbtn;

            if mx != prev_mx || my != prev_my || lbtn {
                user_active = true;
            }

            // A. Check Taskbar & Start Menu Clicks
            let bar_h = 42;
            let bar_y = fb.height - bar_h - 4;
            let bar_x = 8;
            let bar_w = fb.width - 16;
            if lclick && !wayland_consumed && my >= bar_y {
                // Click on Start Button
                if mx >= bar_x + 8 && mx <= bar_x + 118 {
                    start_menu_open = !start_menu_open;
                    println!("[WM-MENU] {}", if start_menu_open { "abierto" } else { "cerrado" });
                    needs_redraw = true;
                } else if mx >= bar_x + bar_w - 48 && mx < bar_x + bar_w - 8 {
                    // Click on OFF / Exit button
                    break;
                } else if keyboard_layout::hit(mx, bar_x, bar_w) {
                    keyboard_layout::cycle(); // [T-229] US -> ES -> LA, y se guarda
                    needs_redraw = true;
                } else if mx >= bar_x + 124 && mx < bar_x + 124 + 4 * 26 {
                    // Click on Workspace buttons [1] [2] [3] [4]
                    let target_ws = 1 + (mx - (bar_x + 124)) / 26;
                    if target_ws >= 1 && target_ws <= 4 {
                        current_workspace = target_ws;
                        window_logic::switch_workspace(&mut wins, current_workspace);
                        if tiling_mode {
                            apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height);
                        }
                        needs_redraw = true;
                    }
                } else if mx >= bar_x + 124 + 4 * 26 + 4 && mx < bar_x + 124 + 4 * 26 + 52 {
                    // Click on TILE / FLOAT toggle button
                    tiling_mode = !tiling_mode;
                    if tiling_mode {
                        window_logic::enter_tiling(&mut wins, current_workspace, fb.width, fb.height);
                    } else {
                        window_logic::leave_tiling(&mut wins);
                    }
                    needs_redraw = true;
                } else {
                    // Pestañas: la misma lista que se dibuja (no hay clics detrás del reloj).
                    if let Some(i) = window_logic::tab_at(&wins, current_workspace, bar_x, bar_w, mx) {
                        window_logic::click_taskbar(&mut wins, i, &mut z_counter);
                        if tiling_mode {
                            apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height);
                        }
                        needs_redraw = true;
                    }
                }
            }

            // B. Check Start Menu Item Clicks
            if lclick && !wayland_consumed && start_menu_open {
                // Mismo orden que draw_start_menu (window_logic::click_menu).
                match window_logic::click_menu(mx, my, fb.height, MENU_APPS.len(), bar_y) {
                    window_logic::MenuClick::Open(row) => {
                        let t_idx = MENU_APPS[row].2;
                        if t_idx == IDX_EDITOR || t_idx == IDX_RECOVERY { wins[t_idx].workspace = current_workspace; }
                        current_workspace = wins[t_idx].workspace;
                        window_logic::open(&mut wins, t_idx, &mut z_counter);
                        if t_idx == IDX_TERMINAL { sessions.open_terminal(&wins[IDX_TERMINAL]); }
                        if t_idx == IDX_EDITOR { sessions.open_editor(&wins[IDX_EDITOR], None); }
                        if t_idx == IDX_RECOVERY {
                            sessions.open_recovery(&wins[IDX_RECOVERY], MENU_APPS[row].0 == MENU_INSTALL);
                        }
                        println!("[WM-MENU] {}", MENU_APPS[row].0);
                        if tiling_mode {
                            apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height);
                        }
                        start_menu_open = false;
                        needs_redraw = true;
                    }
                    window_logic::MenuClick::Exit => break,
                    window_logic::MenuClick::Close => {
                        start_menu_open = false;
                        needs_redraw = true;
                    }
                    window_logic::MenuClick::Nothing => {}
                }
            }

            // C. Check Desktop Icon Clicks
            if lclick && !wayland_consumed && !start_menu_open && mx >= 16 && mx <= 92 && my >= 32 && my < 32 + 6 * 68 {
                let icon_idx = (my - 32) / 68;
                if icon_idx == 5 && doom_pid > 0 {
                    println!("[WM-DOOM] ya en marcha pid={}", doom_pid);
                } else if icon_idx == 5 {
                    // [T-226] DOOM: cliente Wayland en una ranura libre, o cómo instalarlo.
                    match doom_iwad().filter(|_| doom_missing_gl().is_none()) {
                        Some(iwad) => {
                            doom_prepare_config();
                            let args = doom_args(iwad);
                            let launched = match wayland.as_ref() {
                                Some(server) => server.launch_exec_env(DOOM_BIN, &args, env_for(DOOM_BIN)),
                                None => Err(-1),
                            };
                            match launched {
                                Ok(pid) => {
                                    doom_pid = pid;
                                    println!("[WM-DOOM] lanzado pid={} iwad={}", pid,
                                             core::str::from_utf8(iwad).unwrap_or("?"));
                                }
                                Err(e) => {
                                    println!("[WM-DOOM] no se pudo lanzar rc={}", e);
                                    if let Some(s) = sessions.terminal.as_mut() { s.notice("DOOM: no se pudo lanzar (ver la consola)."); }
                                }
                            }
                        }
                        None => {
                            let missing = if doom_iwad().is_none() { DOOM_BIN } else { doom_missing_gl().unwrap_or(b"?") };
                            println!("[WM-DOOM] no instalado: falta {} (motor, IWAD de Freedoom o GL); {} && {}",
                                     core::str::from_utf8(missing).unwrap_or("?"), DOOM_INSTALL, DOOM_INSTALL_GL);
                            current_workspace = wins[IDX_TERMINAL].workspace;
                            window_logic::open(&mut wins, IDX_TERMINAL, &mut z_counter);
                            sessions.open_terminal(&wins[IDX_TERMINAL]);
                            if let Some(s) = sessions.terminal.as_mut() {
                                s.notice(&alloc::format!("DOOM no esta instalado. Con red: {} && {}", DOOM_INSTALL, DOOM_INSTALL_GL));
                            }
                        }
                    }
                    needs_redraw = true;
                }
                let target_win = match icon_idx {
                    0 => Some(IDX_TERMINAL),
                    1 => Some(IDX_FILES),
                    2 => Some(2), // Calculadora
                    3 => Some(IDX_VISOR),
                    4 => Some(0), // Monitor
                    _ => None,
                };
                if let Some(t_idx) = target_win {
                    current_workspace = wins[t_idx].workspace;
                    window_logic::open(&mut wins, t_idx, &mut z_counter);
                    if t_idx == IDX_TERMINAL { sessions.open_terminal(&wins[IDX_TERMINAL]); }
                    if tiling_mode {
                        apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height);
                    }
                    needs_redraw = true;
                }
            }

            // D. Window Dragging & Client Area Interaction
            let mut clicked_win_idx = None;
            let mut need_tiling_recalc = false;
            // Cerrar, minimizar y maximizar se aplican tras el bucle: cambian el foco de todas.
            let mut action: Option<(usize, Action)> = None;
            let mut open_in_editor: Option<alloc::string::String> = None;

            for (w_idx, win) in wins.iter_mut().enumerate() {
                if !win.visible || win.workspace != current_workspace { continue; }
                let lclick = lclick && top_hit == Some(w_idx);

                if lclick {
                    println!("[WM-DBG] clic w_idx={} id={} close={} px={} py={} win=({},{}) top_hit={:?}",
                             w_idx, win.id, win.on_close(mx, my), mx, my, win.x, win.y, top_hit);
                    if win.on_close(mx, my) {
                        if (11..=14).contains(&win.id) {
                            if let Some(server) = wayland.as_mut() {
                                match server.request_close_slot(win.id - 11) {
                                    Ok(sent) => println!("[WM-DBG] request_close_slot({}) -> {}", win.id - 11, sent),
                                    Err(e) => println!("[WM-DBG] request_close_slot({}) rc={}", win.id - 11, e),
                                }
                            }
                        }
                        // Marcador estable que las sondas usan como veredicto
                        // del cierre por la boton X de la barra de titulo.
                        println!("[WM-CLOSE] slot={} visible=false", win.id.saturating_sub(11));
                        action = Some((w_idx, Action::Close));
                        needs_redraw = true;
                        continue;
                    } else if win.on_minimize(mx, my) {
                        println!("[WM-MIN] ventana={}", win.id);
                        action = Some((w_idx, Action::Minimize));
                        needs_redraw = true;
                        continue;
                    } else if win.on_maximize(mx, my) {
                        action = Some((w_idx, Action::Maximize));
                        needs_redraw = true;
                        continue;
                    } else if win.on_title_bar(mx, my) {
                        // Doble clic en la barra: maximizar o restaurar (como el botón verde).
                        // En una ventana Wayland se pide el tamaño al cliente (xdg_toplevel.configure).
                        let now = mono_ms();
                        if now.saturating_sub(last_title_click_ms) < 600 && last_title_click_win == win.id {
                            last_title_click_ms = 0;
                            action = Some((w_idx, Action::Maximize));
                            needs_redraw = true;
                            continue;
                        }
                        last_title_click_ms = now;
                        last_title_click_win = win.id;
                        if !tiling_mode {
                            win.start_drag(mx, my);
                        }
                        clicked_win_idx = Some(w_idx);
                        needs_redraw = true;
                        continue;
                    } else if win.in_client(mx, my) {
                        clicked_win_idx = Some(w_idx);
                        let (redraw, path) = click_client_area(win, mx, my, &mut calc, &mut store);
                        if redraw { needs_redraw = true; }
                        if path.is_some() { open_in_editor = path; }
                    }
                } else if lbtn && win.dragging && !tiling_mode {
                    // Umbral de arrastre (window_logic::DRAG_THRESHOLD): un clic quieto en la barra
                    // no mueve la ventana (la calibración del puntero PS/2 del siguiente clic la
                    // arrastraba y los clics de la sonda perdían su objetivo).
                    if win.drag(mx, my, fb.width, fb.height) {
                        needs_redraw = true;
                    }
                } else if !lbtn && win.end_drag() {
                    needs_redraw = true;
                }
            }

            if let Some(path) = open_in_editor {
                wins[IDX_EDITOR].workspace = current_workspace;
                window_logic::open(&mut wins, IDX_EDITOR, &mut z_counter);
                println!("[WM-EDITOR] abrir {}", path);
                sessions.open_editor(&wins[IDX_EDITOR], Some(&path));
                needs_redraw = true;
            }

            if let Some((w_idx, a)) = action {
                if apply_window_action(w_idx, a, &mut wins, &mut sessions, &mut z_counter, tiling_mode, &fb,
                                       &mut wayland) {
                    need_tiling_recalc = true;
                }
            }

            if need_tiling_recalc && tiling_mode {
                apply_tiling_layout(&mut wins, current_workspace, fb.width, fb.height);
            }

            // Bring clicked window to active/front
            if let Some(w_idx) = clicked_win_idx {
                window_logic::click_window(&mut wins, w_idx, &mut z_counter);
                needs_redraw = true;
            }

            // Portix-Store: recoger (sin bloquear) el /bin/pkg en curso.
            if store.poll() { needs_redraw = true; }
            if store.busy { user_active = true; }
            // [T-111 L3] Con la recuperación abierta el escritorio no se cierra por inactividad: el
            // cierre mandaría SIGHUP a `recuperacion` a mitad de una instalación (como la Store con pkg).
            if sessions.recovery.as_ref().map(|s| s.alive).unwrap_or(false) { user_active = true; }

            // [2.2.0 etapa 2] Fuera la «auto-interaccion demostrativa»: cada vez
            // que el raton se quedaba quieto tecleaba `uptime`, pulsaba 7*6 en la
            // calculadora y forzaba la pestaña Memoria, pisando lo que el usuario
            // habia elegido. Sin entrada sólo cuenta el tiempo para la salida por
            // inactividad (la suite cierra así la sesion de una pasada).
            if !user_active {
                idle_ticks += 1;
                // Los clientes interactivos permanecen abiertos también mientras
                // cargan, antes de aceptar su conexión; simple-shm conserva el
                // cierre por inactividad usado por la regresión de una pasada.
                if !is_session && idle_ticks >= 60 && !((launch_terminal || launch_gtk4 || launch_exec) && wayland_child > 0) && doom_pid <= 0 &&
                        mono_ms().wrapping_sub(last_input_ms) >= IDLE_EXIT_MS {
                    break;
                }
            } else {
                idle_ticks = 0;
                last_input_ms = mono_ms();
            }

            // Repaint Desktop if anything changed or mouse moved
            if needs_redraw || mx != prev_mx || my != prev_my {
                repaint(&fb, &wins, current_workspace, &calc, &sessions, &store, &wayland, &mut slot_pass_pending,
                        start_menu_open, tiling_mode, mx, my);
                prev_mx = mx;
                prev_my = my;
            }

            prev_lbtn = lbtn;
        }

        // [T-112] La sesión que lanza init se queda encendida todo el rato: si la vuelta no
        // trajo nada (ni entrada ni nada que pintar) duerme 5 ms en vez de ceder y volver a
        // girar. Con solo `yield_now` el escritorio ocupaba una CPU entera y un proceso
        // despertado en esa CPU esperaba al tick (TEST 4937: 998 ms en vez de 15).
        if is_session && !user_active && !needs_redraw {
            idle_pause();
        } else {
            yield_now();
        }
    }

    if let Some(server) = wayland.as_ref() {
        println!("[T006-INPUT] teclas_enviadas={} botones_enviados={}", server.keys_sent(), server.buttons_sent());
    }
    {
        let focused_id = wins.iter().find(|w| w.active).map(|w| w.id).unwrap_or(0);
        let pending = sessions.terminal.as_ref().map(|s| s.pending.as_str()).unwrap_or("");
        println!("[WM-ENTRADA] teclas={} a_terminal={} sin_destino={} foco={} linea_pendiente='{}'",
                 keys_received, keys_to_terminal, keys_unrouted, focused_id, pending);
    }
    if wayland_child > 0 {
        let status = wayland::stop_child(wayland_child);
        println!("[T006-WM-CLIENT] finalizado status={}", status);
    }
    if doom_pid > 0 {
        let status = wayland::stop_child(doom_pid);
        println!("[WM-DOOM] detenido al cerrar la sesion status={}", status);
    }
    // [T-111 L2] bash y nano reciben SIGHUP y se recogen: no quedan procesos sueltos.
    if let Some(mut s) = sessions.editor.take() { s.terminate(); }
    if let Some(mut s) = sessions.recovery.take() { s.terminate(); }
    if let Some(mut s) = sessions.terminal.take() { s.terminate(); }
    if let Some(server) = wayland.as_mut() { server.shutdown(); }
    println!("[PORTIX-WM] Sesion grafica finalizada con exito.");
    0
}
