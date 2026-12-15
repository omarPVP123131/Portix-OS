// kernel/src/ui/window/mod.rs — Escritorio de Portix (v2.1.1, «simple y real»)
//
// Diseño y reglas en docs/ESCRITORIO.md. Barra superior (menú, reloj del RTC,
// estado de red real y teclado), seis iconos, barra inferior con las ventanas
// abiertas. Terminal = GNU bash a pantalla completa; la terminal del núcleo es
// la Consola de recuperación y sólo se abre desde el menú.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
pub mod types;
pub mod input;
pub mod terminal_exec;
pub mod render;
pub mod verification;

pub use types::*;

use alloc::string::String;
use alloc::vec::Vec;

fn ventana(kind: WindowKind, title: &'static str, x: i32, y: i32, w: usize, h: usize) -> Window {
    Window {
        kind, title, x, y, w, h,
        orig_x: x, orig_y: y, orig_w: w, orig_h: h,
        is_focused: false, is_minimized: false, is_maximized: false, visible: false,
    }
}

impl WindowManager {
    pub fn new() -> Self {
        let mut term_lines = Vec::new();
        term_lines.push(String::from("Consola de recuperacion de Portix (ordenes del nucleo)."));
        term_lines.push(String::from("Sirve aunque la raiz no monte. 'help' lista las ordenes;"));
        term_lines.push(String::from("'install' instala Portix en un disco. Para el dia a dia,"));
        term_lines.push(String::from("usa el icono Terminal (GNU bash)."));

        let x0 = 16;
        let icono = |i: i32, label: &'static str, accion: Accion| DesktopIcon {
            label, accion, x: x0, y: BARRA_SUP + 16 + i * (ICONO_H + 12),
        };

        let mut wm = Self {
            windows: [
                ventana(WindowKind::Terminal, "Consola de recuperacion", 150, 60, 620, 440),
                ventana(WindowKind::SystemMonitor, "Monitor", 170, 70, 640, 460),
                ventana(WindowKind::Calculator, "Calculadora", 420, 110, 300, 380),
                ventana(WindowKind::Explorer, "Archivos", 140, 56, 700, 470),
                ventana(WindowKind::Editor, "Editor", 160, 64, 680, 480),
                ventana(WindowKind::Help, "Ayuda", 200, 60, 620, 520),
            ],
            z_order: [0, 1, 2, 3, 4, 5],
            dragging_window: None,
            drag_ox: 0,
            drag_oy: 0,
            resizing_window: None,
            resize_ox: 0,
            resize_oy: 0,
            resize_initial_w: 0,
            resize_initial_h: 0,

            icons: [
                icono(0, "Terminal", Accion::Terminal),
                icono(1, "Archivos", Accion::Ventana(V_ARCHIVOS)),
                icono(2, "Editor", Accion::Ventana(V_EDITOR)),
                icono(3, "Calculadora", Accion::Ventana(V_CALC)),
                icono(4, "Monitor", Accion::Ventana(V_MONITOR)),
                icono(5, "Ayuda", Accion::Ventana(V_AYUDA)),
            ],
            ultimo_icono: None,

            start_menu_open: false,
            menu_abajo: false,
            confirmar_energia: None,
            pending_exec: None,
            persistir: true,

            calc_display: String::from("0"),
            calc_operand: 0,
            calc_op: None,
            calc_clear_on_next: false,

            monitor_tab: 0,

            term_lines,
            term_input: String::new(),
            term_cwd: String::from("/home/user"),
            term_history: Vec::new(),
            term_hist_idx: 0,

            editor_lines: alloc::vec![String::new()],
            editor_path: String::from("/home/user/nota.txt"),
            editor_modified: false,
            editor_status: String::from("Fichero nuevo. Ctrl+S guarda."),
            editor_cursor_row: 0,
            editor_cursor_col: 0,
            editor_scroll: 0,

            explorer_path: String::new(),
            explorer_selected: 0,
            explorer_scroll: 0,
            explorer_items: Vec::new(),
            explorer_history: Vec::new(),
            explorer_status: String::new(),
            explorer_ultimo_clic: 0,

            toast_title: String::new(),
            toast_msg: String::new(),
            toast_visible: false,
            toast_ticks: 0,
        };
        // La lista de Archivos se lee al abrir la ventana (no en cada arranque).
        // Regla 4: sólo la Ayuda se abre sola, y sólo la primera vez.
        if !crate::drivers::storage::vfs::existe_fs(MARCA_AYUDA)
            && crate::drivers::storage::vfs::es_dir_fs("/var")
        {
            wm.windows[V_AYUDA].visible = true;
            wm.bring_to_front(V_AYUDA);
        }
        wm
    }

    pub fn set_toast(&mut self, title: &str, msg: &str) {
        self.toast_title = String::from(title);
        self.toast_msg = String::from(msg);
        self.toast_visible = true;
        self.toast_ticks = crate::time::pit::ticks();
    }

    /// Abre (o trae delante) la ventana `idx`, preparando su contenido.
    pub fn restore_window(&mut self, idx: usize) {
        if idx >= self.windows.len() { return; }
        if idx == V_ARCHIVOS && self.explorer_path.is_empty() {
            self.explorer_navigate("/home/user");
        }
        self.windows[idx].visible = true;
        self.windows[idx].is_minimized = false;
        self.bring_to_front(idx);
    }

    /// Cierra la ventana `idx`. Cerrar la Ayuda la da por vista.
    pub fn close_window(&mut self, idx: usize) {
        if idx >= self.windows.len() { return; }
        self.windows[idx].visible = false;
        self.windows[idx].is_focused = false;
        if idx == V_AYUDA && self.persistir {
            let _ = crate::drivers::storage::vfs::crear_directorios("/var/lib/portix");
            let _ = write_vfs_file(MARCA_AYUDA, b"1\n");
        }
        // El foco pasa a la ventana visible de más arriba.
        for i in (0..self.z_order.len()).rev() {
            let w = self.z_order[i];
            if self.windows[w].visible && !self.windows[w].is_minimized {
                self.windows[w].is_focused = true;
                break;
            }
        }
    }

    pub fn bring_to_front(&mut self, idx: usize) {
        if idx >= self.windows.len() { return; }
        for w in &mut self.windows {
            w.is_focused = false;
        }
        self.windows[idx].is_focused = true;
        self.windows[idx].visible = true;
        self.windows[idx].is_minimized = false;
        let mut new_z = [0usize; N_VENTANAS];
        let mut pos = 0;
        for &w_idx in &self.z_order {
            if w_idx != idx {
                new_z[pos] = w_idx;
                pos += 1;
            }
        }
        new_z[N_VENTANAS - 1] = idx;
        self.z_order = new_z;
    }

    /// Ventana con el foco, si hay alguna visible.
    pub fn enfocada(&self) -> Option<usize> {
        let idx = self.z_order[N_VENTANAS - 1];
        let w = &self.windows[idx];
        if w.visible && !w.is_minimized && w.is_focused { Some(idx) } else { None }
    }

    pub fn minimize_window(&mut self, idx: usize) {
        if idx >= self.windows.len() { return; }
        self.windows[idx].is_minimized = true;
        self.windows[idx].is_focused = false;
    }

    pub fn toggle_maximize(&mut self, idx: usize) {
        if idx >= self.windows.len() { return; }
        let w = &mut self.windows[idx];
        if w.is_maximized {
            w.x = w.orig_x;
            w.y = w.orig_y;
            w.w = w.orig_w;
            w.h = w.orig_h;
            w.is_maximized = false;
        } else {
            w.orig_x = w.x;
            w.orig_y = w.y;
            w.orig_w = w.w;
            w.orig_h = w.h;
            w.x = 0;
            w.y = BARRA_SUP;
            w.w = ANCHO as usize;
            w.h = (BARRA_INF_Y - BARRA_SUP) as usize;
            w.is_maximized = true;
        }
    }

    /// Tab fuera del editor: pasa el foco a la siguiente ventana abierta.
    pub fn cycle_focus(&mut self) {
        for i in 0..self.z_order.len() {
            let idx = self.z_order[i];
            if self.windows[idx].visible && !self.windows[idx].is_minimized && !self.windows[idx].is_focused {
                self.bring_to_front(idx);
                break;
            }
        }
    }

    /// Ejecuta lo que pide un icono o el menú.
    pub fn ejecutar_accion(&mut self, accion: Accion) {
        match accion {
            Accion::Terminal => self.abrir_bash(),
            Accion::Ventana(i) => self.restore_window(i),
            Accion::Reiniciar | Accion::Apagar => {
                let ahora = crate::time::pit::ticks();
                let confirmado = matches!(self.confirmar_energia,
                    Some((a, t)) if a == accion && ahora.wrapping_sub(t) < 500);
                if !confirmado {
                    self.confirmar_energia = Some((accion, ahora));
                    let que = if accion == Accion::Apagar { "apagar" } else { "reiniciar" };
                    self.set_toast("Confirmar",
                        &alloc::format!("Pulsa otra vez en 5 s para {}. Se guardan los discos.", que));
                    return;
                }
                if !self.persistir { return; } // verificación: nunca apaga
                if accion == Accion::Apagar {
                    crate::drivers::bus::acpi::poweroff();
                } else {
                    crate::drivers::bus::acpi::reboot();
                }
            }
        }
    }
}
