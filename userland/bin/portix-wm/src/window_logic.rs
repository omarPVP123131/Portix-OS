// window_logic.rs — La lógica de ventanas de portix-wm, sin pantalla ni llamadas al sistema (T-111 L1).
//
// Aquí se decide dónde está cada ventana, cuál recibe un clic o el teclado, cómo se reparte la
// pantalla en mosaico y qué hacen los botones de la barra de título. Son datos y funciones sin
// efectos: main.rs dibuja y llama, y scripts/test_t111_windows_host.py compila este mismo
// fichero en el anfitrión y lo prueba (antes no había pruebas: T-105 L6 borró los 15 títulos que
// nombraban esta lógica sin probarla).
//
// Reglas que fijan las pruebas:
//   * Una sola ventana activa, y es la de más arriba: abrir desde el menú o un icono, hacer clic,
//     pulsar Tab o elegirla en la barra de tareas la activa, la muestra y la sube (`focus`).
//   * Cerrar o minimizar la activa pasa el foco a la de más arriba del mismo escritorio, y cambiar
//     de escritorio lo pasa a la de más arriba del nuevo.
//   * Una ventana minimizada sigue en la barra de tareas y vuelve desde ella; una cerrada, no.
//   * Los tres botones dibujados hacen algo: rojo cierra, amarillo minimiza, verde maximiza y
//     restaura (también con doble clic en la barra). Las zonas no se solapan.
//   * Maximizar, y entrar en mosaico, guardan la posición flotante en `orig_*`; restaurar y salir
//     del mosaico vuelven a ella, también después de arrastrar la ventana.
//   * El mosaico reparte el área útil sin solapes para cualquier número de ventanas.
//   * Una ventana maximizada no se arrastra.
//   * Las pestañas de la barra de tareas responden solo donde se dibujan (no detrás del reloj).
//   * El puntero se queda dentro de la pantalla también con coordenadas negativas.

use alloc::vec::Vec;

/// Alto de la barra de título.
pub const TITLE_BAR: usize = 28;
/// Píxeles que hay que mover el puntero desde la pulsación para que empiece el arrastre.
pub const DRAG_THRESHOLD: usize = 4;
/// Margen del área útil a la izquierda, a la derecha y arriba.
pub const MARGIN: usize = 10;
/// Separación entre ventanas en mosaico.
pub const GAP: usize = 8;
/// Alto que se reserva abajo para la barra de tareas (42 px y sus márgenes).
pub const TASKBAR_RESERVED: usize = 55;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Rect {
    pub const fn new(x: usize, y: usize, w: usize, h: usize) -> Self {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, px: usize, py: usize) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    #[allow(dead_code)] // lo usan las pruebas del anfitrión
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    #[allow(dead_code)] // lo usan las pruebas del anfitrión
    pub fn inside(&self, o: &Rect) -> bool {
        self.x >= o.x && self.y >= o.y && self.x + self.w <= o.x + o.w && self.y + self.h <= o.y + o.h
    }
}

/// Lo que el gestor sabe de una ventana, sin su contenido.
#[derive(Clone, Debug)]
pub struct WindowState {
    pub x: usize,
    pub y: usize,
    pub target_x: usize,
    pub target_y: usize,
    pub width: usize,
    pub height: usize,
    /// Posición y tamaño flotantes, para restaurar tras maximizar o salir del mosaico.
    pub orig_x: usize,
    pub orig_y: usize,
    pub orig_width: usize,
    pub orig_height: usize,
    pub active: bool,
    /// Orden de apilamiento (mayor = más arriba).
    pub z: usize,
    pub visible: bool,
    pub workspace: usize,
    pub dragging: bool,
    pub drag_dx: usize,
    pub drag_dy: usize,
    pub maximized: bool,
    /// Oculta, pero sigue en la barra de tareas.
    pub minimized: bool,
}

impl AsRef<WindowState> for WindowState {
    fn as_ref(&self) -> &WindowState {
        self
    }
}

impl AsMut<WindowState> for WindowState {
    fn as_mut(&mut self) -> &mut WindowState {
        self
    }
}

impl WindowState {
    pub fn new(x: usize, y: usize, width: usize, height: usize, workspace: usize, z: usize, active: bool) -> Self {
        WindowState {
            x,
            y,
            target_x: x,
            target_y: y,
            width,
            height,
            orig_x: x,
            orig_y: y,
            orig_width: width,
            orig_height: height,
            active,
            z,
            visible: true,
            workspace,
            dragging: false,
            drag_dx: 0,
            drag_dy: 0,
            maximized: false,
            minimized: false,
        }
    }

    #[allow(dead_code)] // lo usan las pruebas del anfitrión
    pub fn frame(&self) -> Rect {
        Rect::new(self.x, self.y, self.width, self.height)
    }

    /// Coloca la ventana sin animación.
    pub fn set_frame(&mut self, r: Rect) {
        self.x = r.x;
        self.y = r.y;
        self.target_x = r.x;
        self.target_y = r.y;
        self.width = r.w;
        self.height = r.h;
    }

    pub fn on_title_bar(&self, px: usize, py: usize) -> bool {
        self.visible && Rect::new(self.x, self.y, self.width, TITLE_BAR.min(self.height)).contains(px, py)
    }

    pub fn in_client(&self, px: usize, py: usize) -> bool {
        self.visible
            && self.height > TITLE_BAR
            && Rect::new(self.x, self.y + TITLE_BAR, self.width, self.height - TITLE_BAR).contains(px, py)
    }

    /// Botón de la barra de título desde la derecha: `from_right` px desde el
    /// borde derecho, 26 × 20 en y+4..y+24 (lo que dibuja window.rs, T-297).
    fn title_button(&self, from_right: usize, px: usize, py: usize) -> bool {
        self.visible
            && self.width >= 112
            && px >= self.x + self.width - from_right
            && px < self.x + self.width - from_right + 26
            && py >= self.y + 4
            && py < self.y + 24
    }

    /// Botón de cerrar: el de la derecha del todo (antes también el círculo rojo).
    pub fn on_close(&self, px: usize, py: usize) -> bool {
        self.title_button(34, px, py)
    }

    /// Botón de maximizar: el del medio.
    pub fn on_maximize(&self, px: usize, py: usize) -> bool {
        self.title_button(62, px, py)
    }

    /// Botón de minimizar: el tercero desde la derecha.
    pub fn on_minimize(&self, px: usize, py: usize) -> bool {
        self.title_button(90, px, py)
    }

    pub fn close(&mut self) {
        self.visible = false;
        self.minimized = false;
        self.active = false;
        self.dragging = false;
    }

    pub fn minimize(&mut self) {
        self.visible = false;
        self.minimized = true;
        self.active = false;
        self.dragging = false;
    }

    pub fn in_taskbar(&self) -> bool {
        self.visible || self.minimized
    }

    pub fn save_floating(&mut self) {
        self.orig_x = self.x;
        self.orig_y = self.y;
        self.orig_width = self.width;
        self.orig_height = self.height;
    }

    pub fn restore_floating(&mut self) {
        self.set_frame(Rect::new(self.orig_x, self.orig_y, self.orig_width, self.orig_height));
        self.maximized = false;
    }

    /// Verde o doble clic en la barra: maximiza al área útil o vuelve a la posición flotante.
    pub fn toggle_maximize(&mut self, width: usize, height: usize) {
        if self.maximized {
            self.restore_floating();
        } else {
            self.save_floating();
            self.set_frame(usable_area(width, height));
            self.maximized = true;
        }
        self.dragging = false;
    }

    /// Acerca `x`/`y` a su destino (animación del arrastre). Devuelve si cambió algo.
    pub fn update_physics(&mut self) -> bool {
        let mut changed = false;
        if self.x != self.target_x {
            let diff = self.target_x as isize - self.x as isize;
            let step = if diff.abs() <= 2 { diff } else { diff * 3 / 4 };
            self.x = (self.x as isize + step) as usize;
            changed = true;
        }
        if self.y != self.target_y {
            let diff = self.target_y as isize - self.y as isize;
            let step = if diff.abs() <= 2 { diff } else { diff * 3 / 4 };
            self.y = (self.y as isize + step) as usize;
            changed = true;
        }
        changed
    }

    /// Una ventana maximizada no se arrastra (se restaura antes con el verde o un doble clic).
    pub fn start_drag(&mut self, mx: usize, my: usize) {
        if self.maximized {
            return;
        }
        self.dragging = true;
        self.drag_dx = mx.saturating_sub(self.x);
        self.drag_dy = my.saturating_sub(self.y);
    }

    /// Mueve la ventana con el botón pulsado. Un clic quieto en la barra no la mueve: hace falta
    /// alejarse más de `DRAG_THRESHOLD` px del punto de pulsación. La ventana no sale por la
    /// derecha ni por abajo de la pantalla. Devuelve si cambió algo que haya que pintar.
    pub fn drag(&mut self, mx: usize, my: usize, width: usize, height: usize) -> bool {
        if !self.dragging {
            return false;
        }
        let px = self.x + self.drag_dx;
        let py = self.y + self.drag_dy;
        if mx.abs_diff(px) <= DRAG_THRESHOLD && my.abs_diff(py) <= DRAG_THRESHOLD {
            return false;
        }
        self.target_x = mx.saturating_sub(self.drag_dx).min(width.saturating_sub(self.width));
        self.target_y = my.saturating_sub(self.drag_dy).min(height.saturating_sub(self.height));
        self.update_physics()
    }

    /// Botón suelto: la ventana queda donde iba. Devuelve si había arrastre.
    pub fn end_drag(&mut self) -> bool {
        if !self.dragging {
            return false;
        }
        self.dragging = false;
        self.x = self.target_x;
        self.y = self.target_y;
        true
    }
}

/// Zona de la pantalla para ventanas: sin la barra de tareas y con márgenes.
pub fn usable_area(width: usize, height: usize) -> Rect {
    Rect::new(
        MARGIN,
        MARGIN,
        width.saturating_sub(2 * MARGIN).max(1),
        height.saturating_sub(MARGIN + TASKBAR_RESERVED).max(1),
    )
}

/// Reparto en mosaico de `n` ventanas. De 1 a 4, como siempre (una entera; dos columnas; una a la
/// izquierda y dos apiladas a la derecha; 2×2). Desde 5, una rejilla de ⌈√n⌉ columnas en la que la
/// última fila reparte su ancho entre las que quedan.
pub fn tile_rects(n: usize, width: usize, height: usize) -> Vec<Rect> {
    let a = usable_area(width, height);
    let mut v = Vec::with_capacity(n);
    let half_w = (a.w.saturating_sub(GAP) / 2).max(1);
    let half_h = (a.h.saturating_sub(GAP) / 2).max(1);
    let right = a.x + half_w + GAP;
    let bottom = a.y + half_h + GAP;
    match n {
        0 => {}
        1 => v.push(a),
        2 => {
            v.push(Rect::new(a.x, a.y, half_w, a.h));
            v.push(Rect::new(right, a.y, half_w, a.h));
        }
        3 => {
            v.push(Rect::new(a.x, a.y, half_w, a.h));
            v.push(Rect::new(right, a.y, half_w, half_h));
            v.push(Rect::new(right, bottom, half_w, half_h));
        }
        4 => {
            v.push(Rect::new(a.x, a.y, half_w, half_h));
            v.push(Rect::new(right, a.y, half_w, half_h));
            v.push(Rect::new(a.x, bottom, half_w, half_h));
            v.push(Rect::new(right, bottom, half_w, half_h));
        }
        _ => {
            let mut cols = 1;
            while cols * cols < n {
                cols += 1;
            }
            let rows = (n + cols - 1) / cols;
            let row_height = (a.h.saturating_sub(GAP * (rows - 1)) / rows).max(1);
            for f in 0..rows {
                let in_row = if f + 1 == rows { n - cols * (rows - 1) } else { cols };
                let col_width = (a.w.saturating_sub(GAP * (in_row - 1)) / in_row).max(1);
                for c in 0..in_row {
                    v.push(Rect::new(a.x + c * (col_width + GAP), a.y + f * (row_height + GAP), col_width, row_height));
                }
            }
        }
    }
    v
}

/// Índices de las ventanas visibles del escritorio, en orden de la lista.
fn visible_on<T: AsRef<WindowState>>(ws: &[T], workspace: usize) -> Vec<usize> {
    ws.iter()
        .enumerate()
        .filter(|(_, w)| w.as_ref().visible && w.as_ref().workspace == workspace)
        .map(|(i, _)| i)
        .collect()
}

/// Coloca en mosaico las ventanas visibles del escritorio.
pub fn apply_tiling<T: AsRef<WindowState> + AsMut<WindowState>>(ws: &mut [T], workspace: usize, width: usize, height: usize) {
    let idx = visible_on(ws, workspace);
    for (k, r) in tile_rects(idx.len(), width, height).into_iter().enumerate() {
        ws[idx[k]].as_mut().set_frame(r);
    }
}

/// Activa el mosaico: guarda la posición flotante de todas las ventanas (la de una maximizada ya
/// estaba guardada) y coloca las del escritorio.
pub fn enter_tiling<T: AsRef<WindowState> + AsMut<WindowState>>(ws: &mut [T], workspace: usize, width: usize, height: usize) {
    for w in ws.iter_mut() {
        let e = w.as_mut();
        if e.maximized {
            e.maximized = false;
        } else {
            e.save_floating();
        }
        e.dragging = false;
    }
    apply_tiling(ws, workspace, width, height);
}

/// Desactiva el mosaico: cada ventana vuelve a su posición flotante.
pub fn leave_tiling<T: AsMut<WindowState>>(ws: &mut [T]) {
    for w in ws.iter_mut() {
        w.as_mut().restore_floating();
    }
}

/// Índices de abajo arriba según `z` (orden de pintado).
pub fn z_order<T: AsRef<WindowState>>(ws: &[T]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..ws.len()).collect();
    idx.sort_by_key(|&i| ws[i].as_ref().z);
    idx
}

/// La ventana visible más alta del escritorio bajo el punto.
pub fn window_at<T: AsRef<WindowState>>(ws: &[T], workspace: usize, px: usize, py: usize) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, w) in ws.iter().enumerate() {
        let w = w.as_ref();
        if !w.visible || w.workspace != workspace {
            continue;
        }
        if w.on_title_bar(px, py) || w.in_client(px, py) || w.on_close(px, py) {
            if best.map_or(true, |b| w.z > ws[b].as_ref().z) {
                best = Some(i);
            }
        }
    }
    best
}

/// La muestra, la hace la única activa y la sube encima de todas.
pub fn focus<T: AsMut<WindowState>>(ws: &mut [T], i: usize, z_counter: &mut usize) {
    for (k, w) in ws.iter_mut().enumerate() {
        w.as_mut().active = k == i;
    }
    let e = ws[i].as_mut();
    e.visible = true;
    e.minimized = false;
    *z_counter += 1;
    e.z = *z_counter;
}

/// Abrir desde el menú de inicio o un icono del escritorio.
pub fn open<T: AsMut<WindowState>>(ws: &mut [T], i: usize, z_counter: &mut usize) {
    focus(ws, i, z_counter);
}

/// Clic en una ventana (barra o área de cliente).
pub fn click_window<T: AsMut<WindowState>>(ws: &mut [T], i: usize, z_counter: &mut usize) {
    focus(ws, i, z_counter);
}

/// La siguiente visible del escritorio tras la activa, en orden de la lista y dando la vuelta.
pub fn next_tab<T: AsRef<WindowState>>(ws: &[T], workspace: usize) -> Option<usize> {
    let vis = visible_on(ws, workspace);
    if vis.is_empty() {
        return None;
    }
    match vis.iter().position(|&i| ws[i].as_ref().active) {
        Some(k) => Some(vis[(k + 1) % vis.len()]),
        None => Some(vis[0]),
    }
}

/// Tab: enfoca la siguiente y la sube, para que el teclado vaya a una ventana que se ve.
pub fn tab<T: AsRef<WindowState> + AsMut<WindowState>>(ws: &mut [T], workspace: usize, z_counter: &mut usize) -> Option<usize> {
    let t = next_tab(ws, workspace)?;
    focus(ws, t, z_counter);
    Some(t)
}

/// Activa la ventana visible más alta del escritorio (sin cambiar el apilamiento).
fn focus_topmost<T: AsRef<WindowState> + AsMut<WindowState>>(ws: &mut [T], workspace: usize) {
    let topmost = visible_on(ws, workspace).into_iter().max_by_key(|&i| ws[i].as_ref().z);
    for (k, w) in ws.iter_mut().enumerate() {
        w.as_mut().active = Some(k) == topmost;
    }
}

/// Pasar a otro escritorio: el teclado va a su ventana de más arriba (o a ninguna si no hay).
pub fn switch_workspace<T: AsRef<WindowState> + AsMut<WindowState>>(ws: &mut [T], new_ws: usize) {
    focus_topmost(ws, new_ws);
}

pub fn close_window<T: AsRef<WindowState> + AsMut<WindowState>>(ws: &mut [T], i: usize) {
    let workspace = ws[i].as_ref().workspace;
    let was_active = ws[i].as_ref().active;
    ws[i].as_mut().close();
    if was_active {
        focus_topmost(ws, workspace);
    }
}

pub fn minimize_window<T: AsRef<WindowState> + AsMut<WindowState>>(ws: &mut [T], i: usize) {
    let workspace = ws[i].as_ref().workspace;
    let was_active = ws[i].as_ref().active;
    ws[i].as_mut().minimize();
    if was_active {
        focus_topmost(ws, workspace);
    }
}

/// Lo que lista la barra de tareas: las visibles y las minimizadas del escritorio.
pub fn taskbar_entries<T: AsRef<WindowState>>(ws: &[T], workspace: usize) -> Vec<usize> {
    ws.iter()
        .enumerate()
        .filter(|(_, w)| w.as_ref().in_taskbar() && w.as_ref().workspace == workspace)
        .map(|(i, _)| i)
        .collect()
}

/// Pestañas de la barra de tareas: 114 px de ancho cada 120, desde `bar_x + 286` (tras inicio,
/// escritorios y TILE), hasta antes del reloj.
pub const TAB_WIDTH: usize = 114;
pub const TAB_STEP: usize = 120;
pub const TAB_START: usize = 286;
/// Lo que ocupa a la derecha la bandeja (reloj pegado al teclado, teclado y OFF):
/// ninguna pestaña empieza a menos de esto (antes 440 reservando de más: a 1024
/// solo cabían dos pestañas, T-297).
pub const TAB_RESERVED: usize = 272;

/// Las pestañas que caben en la barra: (índice de ventana, x). Lo mismo para dibujar y para el clic.
pub fn tabs<T: AsRef<WindowState>>(ws: &[T], workspace: usize, bar_x: usize, bar_w: usize) -> Vec<(usize, usize)> {
    let limit = (bar_x + bar_w).saturating_sub(TAB_RESERVED);
    let mut v = Vec::new();
    let mut x = bar_x + TAB_START;
    for i in taskbar_entries(ws, workspace) {
        if x + TAB_WIDTH > limit {
            break;
        }
        v.push((i, x));
        x += TAB_STEP;
    }
    v
}

/// La ventana de la pestaña bajo `mx`, si hay una dibujada ahí.
pub fn tab_at<T: AsRef<WindowState>>(ws: &[T], workspace: usize, bar_x: usize, bar_w: usize, mx: usize) -> Option<usize> {
    tabs(ws, workspace, bar_x, bar_w)
        .into_iter()
        .find(|&(_, x)| mx >= x && mx < x + TAB_WIDTH)
        .map(|(i, _)| i)
}

/// Clic en una entrada de la barra de tareas: la activa se minimiza; cualquier otra se enfoca.
pub fn click_taskbar<T: AsRef<WindowState> + AsMut<WindowState>>(ws: &mut [T], i: usize, z_counter: &mut usize) {
    let e = ws[i].as_ref();
    if e.visible && e.active {
        minimize_window(ws, i);
    } else {
        focus(ws, i, z_counter);
    }
}

/// Menú de inicio: 260×320 sobre la barra de tareas, filas de aplicaciones de 22 px desde
/// `y + 76` y «Salir al Shell» en las últimas 24 px.
pub const MENU_WIDTH: usize = 260;
pub const MENU_HEIGHT: usize = 320;
pub const MENU_ROW: usize = 22;
pub const MENU_FIRST_ROW: usize = 76;
pub const MENU_EXIT: usize = 296;

pub fn start_menu_rect(height: usize) -> Rect {
    Rect::new(16, height.saturating_sub(56 + MENU_HEIGHT), MENU_WIDTH, MENU_HEIGHT)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuClick {
    /// Fila de la aplicación pulsada.
    Open(usize),
    Exit,
    /// Dentro del menú, fuera de las filas: no pasa nada.
    Nothing,
    /// Fuera del menú y por encima de la barra de tareas: el menú se cierra.
    Close,
}

/// Qué hace un clic con el menú abierto (`filas` aplicaciones; `bar_y`, arriba de la barra).
pub fn click_menu(mx: usize, my: usize, height: usize, rows: usize, bar_y: usize) -> MenuClick {
    let m = start_menu_rect(height);
    if !m.contains(mx, my) {
        return if my < bar_y { MenuClick::Close } else { MenuClick::Nothing };
    }
    let first = m.y + MENU_FIRST_ROW;
    if my >= first && my < first + MENU_ROW * rows {
        MenuClick::Open((my - first) / MENU_ROW)
    } else if my >= m.y + MENU_EXIT {
        MenuClick::Exit
    } else {
        MenuClick::Nothing
    }
}

/// ¿Un clic en (mx, my) es de las ventanas? No si cae en la barra de tareas (desde `bar_y`) o
/// dentro del menú de inicio abierto: antes la ventana de debajo también lo recibía y se quedaba
/// el foco (abrir la consola de recuperación desde el menú dejaba el teclado en la Calculadora).
pub fn click_is_for_windows(mx: usize, my: usize, height: usize, menu_open: bool, bar_y: usize) -> bool {
    my < bar_y && !(menu_open && start_menu_rect(height).contains(mx, my))
}

/// Coordenadas del ratón dentro de la pantalla (el núcleo las da como `i32`).
pub fn clamp_pointer(x: i32, y: i32, width: usize, height: usize) -> (usize, usize) {
    (
        (x.max(0) as usize).min(width.saturating_sub(1)),
        (y.max(0) as usize).min(height.saturating_sub(1)),
    )
}
