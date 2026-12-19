// ventanas.rs — La lógica de ventanas de portix-wm, sin pantalla ni llamadas al sistema (T-111 L1).
//
// Aquí se decide dónde está cada ventana, cuál recibe un clic o el teclado, cómo se reparte la
// pantalla en mosaico y qué hacen los botones de la barra de título. Son datos y funciones sin
// efectos: main.rs dibuja y llama, y scripts/test_t111_ventanas_host.py compila este mismo
// fichero en el anfitrión y lo prueba (antes no había pruebas: T-105 L6 borró los 15 títulos que
// nombraban esta lógica sin probarla).
//
// Reglas que fijan las pruebas:
//   * Una sola ventana activa, y es la de más arriba: abrir desde el menú o un icono, hacer clic,
//     pulsar Tab o elegirla en la barra de tareas la activa, la muestra y la sube (`enfocar`).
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
pub const BARRA_TITULO: usize = 28;
/// Píxeles que hay que mover el puntero desde la pulsación para que empiece el arrastre.
pub const UMBRAL_ARRASTRE: usize = 4;
/// Margen del área útil a la izquierda, a la derecha y arriba.
pub const MARGEN: usize = 10;
/// Separación entre ventanas en mosaico.
pub const HUECO: usize = 8;
/// Alto que se reserva abajo para la barra de tareas (42 px y sus márgenes).
pub const RESERVA_TAREAS: usize = 55;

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

    pub fn contiene(&self, px: usize, py: usize) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    #[allow(dead_code)] // lo usan las pruebas del anfitrión
    pub fn se_solapa(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    #[allow(dead_code)] // lo usan las pruebas del anfitrión
    pub fn dentro_de(&self, o: &Rect) -> bool {
        self.x >= o.x && self.y >= o.y && self.x + self.w <= o.x + o.w && self.y + self.h <= o.y + o.h
    }
}

/// Lo que el gestor sabe de una ventana, sin su contenido.
#[derive(Clone, Debug)]
pub struct Estado {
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
    pub maximizada: bool,
    /// Oculta, pero sigue en la barra de tareas.
    pub minimizada: bool,
}

impl AsRef<Estado> for Estado {
    fn as_ref(&self) -> &Estado {
        self
    }
}

impl AsMut<Estado> for Estado {
    fn as_mut(&mut self) -> &mut Estado {
        self
    }
}

impl Estado {
    pub fn nuevo(x: usize, y: usize, width: usize, height: usize, workspace: usize, z: usize, active: bool) -> Self {
        Estado {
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
            maximizada: false,
            minimizada: false,
        }
    }

    #[allow(dead_code)] // lo usan las pruebas del anfitrión
    pub fn marco(&self) -> Rect {
        Rect::new(self.x, self.y, self.width, self.height)
    }

    /// Coloca la ventana sin animación.
    pub fn fijar(&mut self, r: Rect) {
        self.x = r.x;
        self.y = r.y;
        self.target_x = r.x;
        self.target_y = r.y;
        self.width = r.w;
        self.height = r.h;
    }

    pub fn en_barra(&self, px: usize, py: usize) -> bool {
        self.visible && Rect::new(self.x, self.y, self.width, BARRA_TITULO.min(self.height)).contiene(px, py)
    }

    pub fn en_cliente(&self, px: usize, py: usize) -> bool {
        self.visible
            && self.height > BARRA_TITULO
            && Rect::new(self.x, self.y + BARRA_TITULO, self.width, self.height - BARRA_TITULO).contiene(px, py)
    }

    /// Botón de la izquierda de la barra, entre `x0` y `x1` px desde el borde.
    fn boton(&self, x0: usize, x1: usize, px: usize, py: usize) -> bool {
        self.visible && px >= self.x + x0 && px < self.x + x1 && py >= self.y + 6 && py < self.y + 22
    }

    /// Círculo rojo de la izquierda o [X] de la derecha.
    pub fn en_cerrar(&self, px: usize, py: usize) -> bool {
        let x_derecha = self.visible
            && self.width >= 26
            && px >= self.x + self.width - 26
            && px < self.x + self.width - 4
            && py >= self.y + 4
            && py < self.y + 24;
        self.boton(8, 24, px, py) || x_derecha
    }

    /// Círculo amarillo (centro en x + 30).
    pub fn en_minimizar(&self, px: usize, py: usize) -> bool {
        self.boton(24, 38, px, py) && !self.en_cerrar(px, py)
    }

    /// Círculo verde (centro en x + 44).
    pub fn en_maximizar(&self, px: usize, py: usize) -> bool {
        self.boton(38, 52, px, py) && !self.en_cerrar(px, py)
    }

    pub fn cerrar(&mut self) {
        self.visible = false;
        self.minimizada = false;
        self.active = false;
        self.dragging = false;
    }

    pub fn minimizar(&mut self) {
        self.visible = false;
        self.minimizada = true;
        self.active = false;
        self.dragging = false;
    }

    pub fn en_barra_de_tareas(&self) -> bool {
        self.visible || self.minimizada
    }

    pub fn guardar_flotante(&mut self) {
        self.orig_x = self.x;
        self.orig_y = self.y;
        self.orig_width = self.width;
        self.orig_height = self.height;
    }

    pub fn restore_floating(&mut self) {
        self.fijar(Rect::new(self.orig_x, self.orig_y, self.orig_width, self.orig_height));
        self.maximizada = false;
    }

    /// Verde o doble clic en la barra: maximiza al área útil o vuelve a la posición flotante.
    pub fn alternar_maximizar(&mut self, ancho: usize, alto: usize) {
        if self.maximizada {
            self.restore_floating();
        } else {
            self.guardar_flotante();
            self.fijar(area_util(ancho, alto));
            self.maximizada = true;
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
    pub fn empezar_arrastre(&mut self, mx: usize, my: usize) {
        if self.maximizada {
            return;
        }
        self.dragging = true;
        self.drag_dx = mx.saturating_sub(self.x);
        self.drag_dy = my.saturating_sub(self.y);
    }

    /// Mueve la ventana con el botón pulsado. Un clic quieto en la barra no la mueve: hace falta
    /// alejarse más de `UMBRAL_ARRASTRE` px del punto de pulsación. La ventana no sale por la
    /// derecha ni por abajo de la pantalla. Devuelve si cambió algo que haya que pintar.
    pub fn arrastrar(&mut self, mx: usize, my: usize, ancho: usize, alto: usize) -> bool {
        if !self.dragging {
            return false;
        }
        let px = self.x + self.drag_dx;
        let py = self.y + self.drag_dy;
        if mx.abs_diff(px) <= UMBRAL_ARRASTRE && my.abs_diff(py) <= UMBRAL_ARRASTRE {
            return false;
        }
        self.target_x = mx.saturating_sub(self.drag_dx).min(ancho.saturating_sub(self.width));
        self.target_y = my.saturating_sub(self.drag_dy).min(alto.saturating_sub(self.height));
        self.update_physics()
    }

    /// Botón suelto: la ventana queda donde iba. Devuelve si había arrastre.
    pub fn soltar(&mut self) -> bool {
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
pub fn area_util(ancho: usize, alto: usize) -> Rect {
    Rect::new(
        MARGEN,
        MARGEN,
        ancho.saturating_sub(2 * MARGEN).max(1),
        alto.saturating_sub(MARGEN + RESERVA_TAREAS).max(1),
    )
}

/// Reparto en mosaico de `n` ventanas. De 1 a 4, como siempre (una entera; dos columnas; una a la
/// izquierda y dos apiladas a la derecha; 2×2). Desde 5, una rejilla de ⌈√n⌉ columnas en la que la
/// última fila reparte su ancho entre las que quedan.
pub fn mosaico(n: usize, ancho: usize, alto: usize) -> Vec<Rect> {
    let a = area_util(ancho, alto);
    let mut v = Vec::with_capacity(n);
    let mitad_w = (a.w.saturating_sub(HUECO) / 2).max(1);
    let mitad_h = (a.h.saturating_sub(HUECO) / 2).max(1);
    let derecha = a.x + mitad_w + HUECO;
    let abajo = a.y + mitad_h + HUECO;
    match n {
        0 => {}
        1 => v.push(a),
        2 => {
            v.push(Rect::new(a.x, a.y, mitad_w, a.h));
            v.push(Rect::new(derecha, a.y, mitad_w, a.h));
        }
        3 => {
            v.push(Rect::new(a.x, a.y, mitad_w, a.h));
            v.push(Rect::new(derecha, a.y, mitad_w, mitad_h));
            v.push(Rect::new(derecha, abajo, mitad_w, mitad_h));
        }
        4 => {
            v.push(Rect::new(a.x, a.y, mitad_w, mitad_h));
            v.push(Rect::new(derecha, a.y, mitad_w, mitad_h));
            v.push(Rect::new(a.x, abajo, mitad_w, mitad_h));
            v.push(Rect::new(derecha, abajo, mitad_w, mitad_h));
        }
        _ => {
            let mut cols = 1;
            while cols * cols < n {
                cols += 1;
            }
            let filas = (n + cols - 1) / cols;
            let alto_fila = (a.h.saturating_sub(HUECO * (filas - 1)) / filas).max(1);
            for f in 0..filas {
                let en_fila = if f + 1 == filas { n - cols * (filas - 1) } else { cols };
                let ancho_col = (a.w.saturating_sub(HUECO * (en_fila - 1)) / en_fila).max(1);
                for c in 0..en_fila {
                    v.push(Rect::new(a.x + c * (ancho_col + HUECO), a.y + f * (alto_fila + HUECO), ancho_col, alto_fila));
                }
            }
        }
    }
    v
}

/// Índices de las ventanas visibles del escritorio, en orden de la lista.
fn visibles<T: AsRef<Estado>>(ws: &[T], escritorio: usize) -> Vec<usize> {
    ws.iter()
        .enumerate()
        .filter(|(_, w)| w.as_ref().visible && w.as_ref().workspace == escritorio)
        .map(|(i, _)| i)
        .collect()
}

/// Coloca en mosaico las ventanas visibles del escritorio.
pub fn aplicar_mosaico<T: AsRef<Estado> + AsMut<Estado>>(ws: &mut [T], escritorio: usize, ancho: usize, alto: usize) {
    let idx = visibles(ws, escritorio);
    for (k, r) in mosaico(idx.len(), ancho, alto).into_iter().enumerate() {
        ws[idx[k]].as_mut().fijar(r);
    }
}

/// Activa el mosaico: guarda la posición flotante de todas las ventanas (la de una maximizada ya
/// estaba guardada) y coloca las del escritorio.
pub fn entrar_mosaico<T: AsRef<Estado> + AsMut<Estado>>(ws: &mut [T], escritorio: usize, ancho: usize, alto: usize) {
    for w in ws.iter_mut() {
        let e = w.as_mut();
        if e.maximizada {
            e.maximizada = false;
        } else {
            e.guardar_flotante();
        }
        e.dragging = false;
    }
    aplicar_mosaico(ws, escritorio, ancho, alto);
}

/// Desactiva el mosaico: cada ventana vuelve a su posición flotante.
pub fn salir_mosaico<T: AsMut<Estado>>(ws: &mut [T]) {
    for w in ws.iter_mut() {
        w.as_mut().restore_floating();
    }
}

/// Índices de abajo arriba según `z` (orden de pintado).
pub fn orden_z<T: AsRef<Estado>>(ws: &[T]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..ws.len()).collect();
    idx.sort_by_key(|&i| ws[i].as_ref().z);
    idx
}

/// La ventana visible más alta del escritorio bajo el punto.
pub fn ventana_en<T: AsRef<Estado>>(ws: &[T], escritorio: usize, px: usize, py: usize) -> Option<usize> {
    let mut mejor: Option<usize> = None;
    for (i, w) in ws.iter().enumerate() {
        let w = w.as_ref();
        if !w.visible || w.workspace != escritorio {
            continue;
        }
        if w.en_barra(px, py) || w.en_cliente(px, py) || w.en_cerrar(px, py) {
            if mejor.map_or(true, |b| w.z > ws[b].as_ref().z) {
                mejor = Some(i);
            }
        }
    }
    mejor
}

/// La muestra, la hace la única activa y la sube encima de todas.
pub fn enfocar<T: AsMut<Estado>>(ws: &mut [T], i: usize, z_contador: &mut usize) {
    for (k, w) in ws.iter_mut().enumerate() {
        w.as_mut().active = k == i;
    }
    let e = ws[i].as_mut();
    e.visible = true;
    e.minimizada = false;
    *z_contador += 1;
    e.z = *z_contador;
}

/// Abrir desde el menú de inicio o un icono del escritorio.
pub fn abrir<T: AsMut<Estado>>(ws: &mut [T], i: usize, z_contador: &mut usize) {
    enfocar(ws, i, z_contador);
}

/// Clic en una ventana (barra o área de cliente).
pub fn clic_ventana<T: AsMut<Estado>>(ws: &mut [T], i: usize, z_contador: &mut usize) {
    enfocar(ws, i, z_contador);
}

/// La siguiente visible del escritorio tras la activa, en orden de la lista y dando la vuelta.
pub fn siguiente_tab<T: AsRef<Estado>>(ws: &[T], escritorio: usize) -> Option<usize> {
    let vis = visibles(ws, escritorio);
    if vis.is_empty() {
        return None;
    }
    match vis.iter().position(|&i| ws[i].as_ref().active) {
        Some(k) => Some(vis[(k + 1) % vis.len()]),
        None => Some(vis[0]),
    }
}

/// Tab: enfoca la siguiente y la sube, para que el teclado vaya a una ventana que se ve.
pub fn tab<T: AsRef<Estado> + AsMut<Estado>>(ws: &mut [T], escritorio: usize, z_contador: &mut usize) -> Option<usize> {
    let t = siguiente_tab(ws, escritorio)?;
    enfocar(ws, t, z_contador);
    Some(t)
}

/// Activa la ventana visible más alta del escritorio (sin cambiar el apilamiento).
fn foco_a_la_de_arriba<T: AsRef<Estado> + AsMut<Estado>>(ws: &mut [T], escritorio: usize) {
    let arriba = visibles(ws, escritorio).into_iter().max_by_key(|&i| ws[i].as_ref().z);
    for (k, w) in ws.iter_mut().enumerate() {
        w.as_mut().active = Some(k) == arriba;
    }
}

/// Pasar a otro escritorio: el teclado va a su ventana de más arriba (o a ninguna si no hay).
pub fn cambiar_escritorio<T: AsRef<Estado> + AsMut<Estado>>(ws: &mut [T], nuevo: usize) {
    foco_a_la_de_arriba(ws, nuevo);
}

pub fn cerrar_ventana<T: AsRef<Estado> + AsMut<Estado>>(ws: &mut [T], i: usize) {
    let escritorio = ws[i].as_ref().workspace;
    let era_activa = ws[i].as_ref().active;
    ws[i].as_mut().cerrar();
    if era_activa {
        foco_a_la_de_arriba(ws, escritorio);
    }
}

pub fn minimizar_ventana<T: AsRef<Estado> + AsMut<Estado>>(ws: &mut [T], i: usize) {
    let escritorio = ws[i].as_ref().workspace;
    let era_activa = ws[i].as_ref().active;
    ws[i].as_mut().minimizar();
    if era_activa {
        foco_a_la_de_arriba(ws, escritorio);
    }
}

/// Lo que lista la barra de tareas: las visibles y las minimizadas del escritorio.
pub fn entradas_barra_tareas<T: AsRef<Estado>>(ws: &[T], escritorio: usize) -> Vec<usize> {
    ws.iter()
        .enumerate()
        .filter(|(_, w)| w.as_ref().en_barra_de_tareas() && w.as_ref().workspace == escritorio)
        .map(|(i, _)| i)
        .collect()
}

/// Pestañas de la barra de tareas: 114 px de ancho cada 120, desde `bar_x + 286` (tras inicio,
/// escritorios y TILE), hasta antes del reloj.
pub const PESTANA_ANCHO: usize = 114;
pub const PESTANA_PASO: usize = 120;
pub const PESTANA_INICIO: usize = 286;
/// Lo que ocupa a la derecha la bandeja (reloj y OFF): ninguna pestaña empieza a menos de esto.
pub const PESTANA_RESERVA: usize = 440;

/// Las pestañas que caben en la barra: (índice de ventana, x). Lo mismo para dibujar y para el clic.
pub fn pestanas<T: AsRef<Estado>>(ws: &[T], escritorio: usize, bar_x: usize, bar_w: usize) -> Vec<(usize, usize)> {
    let limite = (bar_x + bar_w).saturating_sub(PESTANA_RESERVA);
    let mut v = Vec::new();
    let mut x = bar_x + PESTANA_INICIO;
    for i in entradas_barra_tareas(ws, escritorio) {
        if x + PESTANA_ANCHO > limite {
            break;
        }
        v.push((i, x));
        x += PESTANA_PASO;
    }
    v
}

/// La ventana de la pestaña bajo `mx`, si hay una dibujada ahí.
pub fn pestana_en<T: AsRef<Estado>>(ws: &[T], escritorio: usize, bar_x: usize, bar_w: usize, mx: usize) -> Option<usize> {
    pestanas(ws, escritorio, bar_x, bar_w)
        .into_iter()
        .find(|&(_, x)| mx >= x && mx < x + PESTANA_ANCHO)
        .map(|(i, _)| i)
}

/// Clic en una entrada de la barra de tareas: la activa se minimiza; cualquier otra se enfoca.
pub fn clic_barra_tareas<T: AsRef<Estado> + AsMut<Estado>>(ws: &mut [T], i: usize, z_contador: &mut usize) {
    let e = ws[i].as_ref();
    if e.visible && e.active {
        minimizar_ventana(ws, i);
    } else {
        enfocar(ws, i, z_contador);
    }
}

/// Menú de inicio: 260×320 sobre la barra de tareas, filas de aplicaciones de 22 px desde
/// `y + 76` y «Salir al Shell» en las últimas 24 px.
pub const MENU_ANCHO: usize = 260;
pub const MENU_ALTO: usize = 320;
pub const MENU_FILA: usize = 22;
pub const MENU_PRIMERA_FILA: usize = 76;
pub const MENU_SALIR: usize = 296;

pub fn menu_inicio(alto: usize) -> Rect {
    Rect::new(16, alto.saturating_sub(56 + MENU_ALTO), MENU_ANCHO, MENU_ALTO)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClicMenu {
    /// Fila de la aplicación pulsada.
    Abrir(usize),
    Salir,
    /// Dentro del menú, fuera de las filas: no pasa nada.
    Nada,
    /// Fuera del menú y por encima de la barra de tareas: el menú se cierra.
    Cerrar,
}

/// Qué hace un clic con el menú abierto (`filas` aplicaciones; `bar_y`, arriba de la barra).
pub fn clic_menu(mx: usize, my: usize, alto: usize, filas: usize, bar_y: usize) -> ClicMenu {
    let m = menu_inicio(alto);
    if !m.contiene(mx, my) {
        return if my < bar_y { ClicMenu::Cerrar } else { ClicMenu::Nada };
    }
    let primera = m.y + MENU_PRIMERA_FILA;
    if my >= primera && my < primera + MENU_FILA * filas {
        ClicMenu::Abrir((my - primera) / MENU_FILA)
    } else if my >= m.y + MENU_SALIR {
        ClicMenu::Salir
    } else {
        ClicMenu::Nada
    }
}

/// ¿Un clic en (mx, my) es de las ventanas? No si cae en la barra de tareas (desde `bar_y`) o
/// dentro del menú de inicio abierto: antes la ventana de debajo también lo recibía y se quedaba
/// el foco (abrir la consola de recuperación desde el menú dejaba el teclado en la Calculadora).
pub fn clic_para_ventanas(mx: usize, my: usize, alto: usize, menu_abierto: bool, bar_y: usize) -> bool {
    my < bar_y && !(menu_abierto && menu_inicio(alto).contiene(mx, my))
}

/// Coordenadas del ratón dentro de la pantalla (el núcleo las da como `i32`).
pub fn limitar_puntero(x: i32, y: i32, ancho: usize, alto: usize) -> (usize, usize) {
    (
        (x.max(0) as usize).min(ancho.saturating_sub(1)),
        (y.max(0) as usize).min(alto.saturating_sub(1)),
    )
}
