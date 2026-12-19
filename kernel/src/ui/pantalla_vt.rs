// pantalla_vt.rs — Qué hay que pintar de la rejilla de un `Vt` (T-112). Solo datos.
//
// La consola de texto del núcleo (`ui/terminal_r3.rs`) no pinta cada byte que llega: guarda aquí
// lo que ya está en la pantalla (`pintadas`) y, cuando toca pintar, pide los cambios. Así una
// ráfaga de salida (un `run` que imprime miles de líneas) cuesta un repintado, no miles.
//
//   * `Op::Subir(n)`: la pantalla entera subió n filas; se mueven esos píxeles en vez de volver a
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

use super::vt::{Celda, Vt};

/// Una celda que no se puede confundir con ninguna real: obliga a repintar la suya.
const INVALIDA: Celda = Celda { ch: 0, fg: u32::MAX, bg: u32::MAX };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// La pantalla entera sube `n` filas (n < filas).
    Subir(usize),
    /// Pintar la celda (x, y); `cursor` la pinta con los colores invertidos.
    Celda { x: usize, y: usize, cel: Celda, cursor: bool },
}

pub struct Pantalla {
    cols: usize,
    filas: usize,
    /// Lo que hay pintado ahora en cada celda (INVALIDA: no se sabe).
    pintadas: Vec<Celda>,
    /// Celda donde se pintó el cursor (hay que borrarlo en el siguiente repintado).
    cursor: Option<(usize, usize)>,
    grafico: bool,
}

impl Pantalla {
    pub fn nueva(vt: &Vt) -> Self {
        Pantalla { cols: vt.cols, filas: vt.filas, pintadas: vec![INVALIDA; vt.cols * vt.filas], cursor: None, grafico: false }
    }

    /// ¿Tiene un programa la pantalla en modo gráfico?
    pub fn en_grafico(&self) -> bool { self.grafico }

    /// Paso entre gráficos y texto. En los dos sentidos lo pintado deja de valer: al entrar lo
    /// tapa el programa gráfico y al salir hay que devolver la consola entera.
    pub fn modo_grafico(&mut self, si: bool) {
        if self.grafico != si { self.invalidar(); }
        self.grafico = si;
    }

    /// Olvida lo pintado: el siguiente `cambios` repinta todas las celdas.
    pub fn invalidar(&mut self) {
        for c in self.pintadas.iter_mut() { *c = INVALIDA; }
        self.cursor = None;
    }

    /// ¿Coincide lo pintado con la rejilla (sin contar el cursor)?
    pub fn al_dia(&self, vt: &Vt) -> bool {
        self.cols == vt.cols && self.filas == vt.filas && self.pintadas == vt.celdas
    }

    /// Lo que hay que pintar para que la pantalla muestre `vt`. En modo gráfico no hay nada.
    pub fn cambios(&mut self, vt: &mut Vt) -> Vec<Op> {
        let subidas = vt.tomar_subidas();
        if self.grafico { return Vec::new(); }
        if vt.cols != self.cols || vt.filas != self.filas {
            *self = Pantalla { grafico: false, ..Pantalla::nueva(vt) };
        }
        let (cols, filas) = (self.cols, self.filas);
        let mut ops = Vec::new();
        let cursor = if vt.cursor_visible { Some((vt.x.min(cols - 1), vt.y.min(filas - 1))) } else { None };
        // Si el cursor se movió (o suben los píxeles, y con ellos su dibujo), su celda vieja se
        // vuelve a pintar normal.
        let viejo = self.cursor.take();
        if let Some((cx, cy)) = viejo {
            if (viejo != cursor || subidas > 0) && cx < cols && cy < filas { self.pintadas[cy * cols + cx] = INVALIDA; }
        }
        // Mover los píxeles solo compensa si queda algo pintado que aprovechar.
        if subidas > 0 && subidas < filas && self.pintadas.iter().any(|c| *c != INVALIDA) {
            ops.push(Op::Subir(subidas));
            self.pintadas.copy_within(subidas * cols.., 0);
            let desde = (filas - subidas) * cols;
            for c in &mut self.pintadas[desde..] { *c = INVALIDA; }
        } else if subidas >= filas {
            self.invalidar();
        }
        for y in 0..filas {
            for x in 0..cols {
                let i = y * cols + x;
                let cel = vt.celdas[i];
                if self.pintadas[i] != cel {
                    ops.push(Op::Celda { x, y, cel, cursor: false });
                    self.pintadas[i] = cel;
                }
            }
        }
        // El cursor, si algo cambió o se movió (sin cambios no hay nada que pintar).
        if let Some((x, y)) = cursor {
            if !ops.is_empty() || viejo != cursor {
                ops.push(Op::Celda { x, y, cel: vt.celdas[y * cols + x], cursor: true });
            }
            self.cursor = cursor;
        }
        ops
    }
}
