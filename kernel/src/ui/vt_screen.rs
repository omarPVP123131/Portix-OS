// pantalla_vt.rs — Qué hay que pintar de la rejilla de un `Vt` (T-112). Solo datos.
//
// La consola de texto del núcleo (`ui/terminal_r3.rs`) no pinta cada byte que llega: guarda aquí
// lo que ya está en la pantalla (`pintadas`) y, cuando toca pintar, pide los cambios. Así una
// ráfaga de salida (un `run` que imprime miles de líneas) cuesta un repintado, no miles.
//
//   * `Op::ScrollUp(n)`: la pantalla entera subió n filas; se mueven esos píxeles en vez de volver a
//     dibujar cada letra (el caso normal: salida que avanza línea a línea).
//   * `Op::Celda`: una celda que cambió (o la del cursor, con `cursor = true`).
//
// Paso entre gráficos y texto: mientras un programa tiene el framebuffer (portix-wm, o el
// escritorio en L2 de T-112) la consola sigue al día por dentro pero no pinta nada; al volver al
// texto lo que había en la pantalla ya no es suyo y se repinta entero, con lo que se escribió
// mientras tanto. scripts/test_t112_consola_host.py compila este fichero con `vt.rs` y lo prueba.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use alloc::vec;
use alloc::vec::Vec;

use super::vt::{Cell, Vt};

/// Una celda que no se puede confundir con ninguna real: obliga a repintar la suya.
const INVALID: Cell = Cell { ch: 0, fg: u32::MAX, bg: u32::MAX };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// La pantalla entera sube `n` filas (n < filas).
    ScrollUp(usize),
    /// Pintar la celda (x, y); `cursor` la pinta con los colores invertidos.
    Cell { x: usize, y: usize, cel: Cell, cursor: bool },
}

pub struct Screen {
    cols: usize,
    rows: usize,
    /// Lo que hay pintado ahora en cada celda (INVALIDA: no se sabe).
    painted: Vec<Cell>,
    /// Celda donde se pintó el cursor (hay que borrarlo en el siguiente repintado).
    cursor: Option<(usize, usize)>,
    graphics: bool,
}

impl Screen {
    pub fn new(vt: &Vt) -> Self {
        Screen { cols: vt.cols, rows: vt.rows, painted: vec![INVALID; vt.cols * vt.rows], cursor: None, graphics: false }
    }

    /// ¿Tiene un programa la pantalla en modo gráfico?
    pub fn in_graphics(&self) -> bool { self.graphics }

    /// Paso entre gráficos y texto. En los dos sentidos lo pintado deja de valer: al entrar lo
    /// tapa el programa gráfico y al salir hay que devolver la consola entera.
    pub fn graphics_mode(&mut self, si: bool) {
        if self.graphics != si { self.invalidate(); }
        self.graphics = si;
    }

    /// Olvida lo pintado: el siguiente `cambios` repinta todas las celdas.
    pub fn invalidate(&mut self) {
        for c in self.painted.iter_mut() { *c = INVALID; }
        self.cursor = None;
    }

    /// ¿Coincide lo pintado con la rejilla (sin contar el cursor)?
    pub fn up_to_date(&self, vt: &Vt) -> bool {
        self.cols == vt.cols && self.rows == vt.rows && self.painted == vt.cells
    }

    /// Lo que hay que pintar para que la pantalla muestre `vt`. En modo gráfico no hay nada.
    pub fn changes(&mut self, vt: &mut Vt) -> Vec<Op> {
        let scrolled = vt.take_scrolled();
        if self.graphics { return Vec::new(); }
        if vt.cols != self.cols || vt.rows != self.rows {
            *self = Screen { graphics: false, ..Screen::new(vt) };
        }
        let (cols, rows) = (self.cols, self.rows);
        let mut ops = Vec::new();
        let cursor = if vt.cursor_visible { Some((vt.x.min(cols - 1), vt.y.min(rows - 1))) } else { None };
        // Si el cursor se movió (o suben los píxeles, y con ellos su dibujo), su celda vieja se
        // vuelve a pintar normal.
        let old = self.cursor.take();
        if let Some((cx, cy)) = old {
            if (old != cursor || scrolled > 0) && cx < cols && cy < rows { self.painted[cy * cols + cx] = INVALID; }
        }
        // Mover los píxeles solo compensa si queda algo pintado que aprovechar.
        if scrolled > 0 && scrolled < rows && self.painted.iter().any(|c| *c != INVALID) {
            ops.push(Op::ScrollUp(scrolled));
            self.painted.copy_within(scrolled * cols.., 0);
            let from = (rows - scrolled) * cols;
            for c in &mut self.painted[from..] { *c = INVALID; }
        } else if scrolled >= rows {
            self.invalidate();
        }
        for y in 0..rows {
            for x in 0..cols {
                let i = y * cols + x;
                let cel = vt.cells[i];
                if self.painted[i] != cel {
                    ops.push(Op::Cell { x, y, cel, cursor: false });
                    self.painted[i] = cel;
                }
            }
        }
        // El cursor, si algo cambió o se movió (sin cambios no hay nada que pintar).
        if let Some((x, y)) = cursor {
            if !ops.is_empty() || old != cursor {
                ops.push(Op::Cell { x, y, cel: vt.cells[y * cols + x], cursor: true });
            }
            self.cursor = cursor;
        }
        ops
    }
}
