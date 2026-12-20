//! [T-227] Lector de fuentes TrueType y rasterizador con suavizado, sin crates externas.
//!
//! Lee las tablas que hacen falta para pintar texto (`head`, `hhea`, `hmtx`, `maxp`, `cmap`
//! formato 4, `loca` y `glyf`, con glifos simples y compuestos: la «á» de DejaVu es la «a» más el
//! acento) y convierte cada glifo en un mapa de cobertura de 0 a 255. El rasterizador acumula el
//! área con signo que cada segmento del contorno deja en cada píxel y luego la suma por filas
//! (el método de font-rs): da el suavizado sin supermuestreo. No hay *hinting*: a 13–20 px la
//! fuente se lee bien sin él.
//!
//! Solo usa `core` y `alloc`, para que la prueba del anfitrión (`scripts/test_t227_fuente_host.py`)
//! compile este mismo fichero.

use alloc::vec;
use alloc::vec::Vec;

/// Una fuente TrueType leída de un trozo de memoria (los bytes del `.ttf`).
pub struct Font<'a> {
    data: &'a [u8],
    glyf: usize,
    glyph_offsets: usize,
    hmtx: usize,
    cmap4: usize,
    long_offsets: bool,
    glyph_count: u16,
    h_metrics: u16,
    /// Unidades por em (2048 en DejaVu).
    pub units_per_em: u16,
    /// Ascendente y descendente de `hhea`, en unidades de la fuente (el descendente es negativo).
    pub ascent: i16,
    pub descent: i16,
}

/// Mapa de cobertura de un glifo: `coverage[y * width + x]` va de 0 (nada) a 255 (lleno).
pub struct GlyphBitmap {
    pub width: usize,
    pub height: usize,
    /// Desplazamiento del borde izquierdo respecto al origen de la pluma, en píxeles.
    pub left: i32,
    /// Distancia de la línea base al borde de arriba, en píxeles (positiva hacia arriba).
    pub top: i32,
    /// Avance horizontal, en píxeles (redondeado).
    pub advance: i32,
    pub coverage: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    on_curve: bool,
}

/// Transformación de un componente de un glifo compuesto: x' = a·x + c·y + dx, y' = b·x + d·y + dy.
#[derive(Clone, Copy)]
struct Transform {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    dx: f32,
    dy: f32,
}

const IDENTITY: Transform = Transform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, dx: 0.0, dy: 0.0 };
/// Profundidad máxima de glifos compuestos anidados (una fuente mal hecha no hace un bucle).
const MAX_DEPTH: u32 = 6;

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]))
}

fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    u16_at(data, at).map(|v| v as i16)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*data.get(at)?, *data.get(at + 1)?, *data.get(at + 2)?, *data.get(at + 3)?]))
}

fn floor(v: f32) -> f32 {
    let t = v as i32 as f32;
    if t > v { t - 1.0 } else { t }
}

fn ceil(v: f32) -> f32 {
    let t = v as i32 as f32;
    if t < v { t + 1.0 } else { t }
}

fn abs(v: f32) -> f32 {
    if v < 0.0 { -v } else { v }
}

impl<'a> Font<'a> {
    /// Lee el directorio de tablas. `None` si falta alguna tabla o el fichero está cortado.
    pub fn parse(data: &'a [u8]) -> Option<Font<'a>> {
        let tables = u16_at(data, 4)? as usize;
        let find = |tag: &[u8; 4]| -> Option<usize> {
            (0..tables).map(|i| 12 + 16 * i).find(|&rec| data.get(rec..rec + 4) == Some(&tag[..]))
                .and_then(|rec| u32_at(data, rec + 8)).map(|off| off as usize)
        };
        let head = find(b"head")?;
        let hhea = find(b"hhea")?;
        let maxp = find(b"maxp")?;
        let cmap = find(b"cmap")?;
        let font = Font {
            data,
            glyf: find(b"glyf")?,
            glyph_offsets: find(b"loca")?,
            hmtx: find(b"hmtx")?,
            cmap4: Self::find_cmap4(data, cmap)?,
            long_offsets: i16_at(data, head + 50)? != 0,
            glyph_count: u16_at(data, maxp + 4)?,
            h_metrics: u16_at(data, hhea + 34)?,
            units_per_em: u16_at(data, head + 18)?,
            ascent: i16_at(data, hhea + 4)?,
            descent: i16_at(data, hhea + 6)?,
        };
        if font.units_per_em == 0 || font.h_metrics == 0 { return None; }
        Some(font)
    }

    /// La subtabla Unicode de formato 4 (plataforma 3/1 o 0/3).
    fn find_cmap4(data: &[u8], cmap: usize) -> Option<usize> {
        let count = u16_at(data, cmap + 2)? as usize;
        (0..count).map(|i| cmap + 4 + 8 * i).find_map(|rec| {
            let (platform, encoding) = (u16_at(data, rec)?, u16_at(data, rec + 2)?);
            let sub = cmap + u32_at(data, rec + 4)? as usize;
            let unicode = (platform == 3 && encoding == 1) || (platform == 0 && encoding == 3);
            (unicode && u16_at(data, sub)? == 4).then_some(sub)
        })
    }

    /// Índice del glifo de un carácter; 0 (el glifo «no hay») si la fuente no lo tiene.
    pub fn glyph_index(&self, ch: char) -> u16 {
        let code = ch as u32;
        if code > 0xFFFF { return 0; }
        self.lookup_cmap4(code as u16).unwrap_or(0)
    }

    fn lookup_cmap4(&self, code: u16) -> Option<u16> {
        let (d, t) = (self.data, self.cmap4);
        let segments = (u16_at(d, t + 6)? / 2) as usize;
        let ends = t + 14;
        let starts = ends + 2 * segments + 2;
        let deltas = starts + 2 * segments;
        let ranges = deltas + 2 * segments;
        let seg = (0..segments).find(|&i| u16_at(d, ends + 2 * i).is_some_and(|end| end >= code))?;
        let start = u16_at(d, starts + 2 * seg)?;
        if start > code { return Some(0); }
        let delta = u16_at(d, deltas + 2 * seg)?;
        let range_at = ranges + 2 * seg;
        let range = u16_at(d, range_at)? as usize;
        if range == 0 { return Some(code.wrapping_add(delta)); }
        let glyph = u16_at(d, range_at + range + 2 * (code - start) as usize)?;
        Some(if glyph == 0 { 0 } else { glyph.wrapping_add(delta) })
    }

    /// Avance horizontal del glifo, en unidades de la fuente.
    pub fn advance(&self, glyph: u16) -> u16 {
        let i = glyph.min(self.h_metrics - 1) as usize;
        u16_at(self.data, self.hmtx + 4 * i).unwrap_or(0)
    }

    /// Dónde empieza y acaba el glifo dentro de `glyf` (vacío para el espacio).
    fn glyph_range(&self, glyph: u16) -> Option<(usize, usize)> {
        if glyph >= self.glyph_count { return None; }
        let i = glyph as usize;
        let (a, b) = if self.long_offsets {
            (u32_at(self.data, self.glyph_offsets + 4 * i)? as usize, u32_at(self.data, self.glyph_offsets + 4 * i + 4)? as usize)
        } else {
            (u16_at(self.data, self.glyph_offsets + 2 * i)? as usize * 2, u16_at(self.data, self.glyph_offsets + 2 * i + 2)? as usize * 2)
        };
        Some((self.glyf + a, self.glyf + b))
    }

    /// Caja del glifo (xMin, yMin, xMax, yMax) en unidades de la fuente; `None` si no tiene contorno.
    fn bounds(&self, glyph: u16) -> Option<(i16, i16, i16, i16)> {
        let (a, b) = self.glyph_range(glyph)?;
        if b <= a { return None; }
        let d = self.data;
        Some((i16_at(d, a + 2)?, i16_at(d, a + 4)?, i16_at(d, a + 6)?, i16_at(d, a + 8)?))
    }

    /// Los contornos del glifo, ya con las transformaciones de los componentes aplicadas.
    fn outline(&self, glyph: u16, tf: Transform, depth: u32, out: &mut Vec<Vec<Point>>) -> Option<()> {
        let (a, b) = self.glyph_range(glyph)?;
        if b <= a { return Some(()); }
        let contours = i16_at(self.data, a)?;
        if contours >= 0 {
            self.simple_outline(a, contours as usize, tf, out)
        } else if depth < MAX_DEPTH {
            self.composite_outline(a + 10, tf, depth, out)
        } else {
            None
        }
    }

    fn simple_outline(&self, at: usize, contours: usize, tf: Transform, out: &mut Vec<Vec<Point>>) -> Option<()> {
        let d = self.data;
        let mut ends = Vec::with_capacity(contours);
        for i in 0..contours { ends.push(u16_at(d, at + 10 + 2 * i)? as usize); }
        let points = ends.last().map_or(0, |&e| e + 1);
        let instructions = u16_at(d, at + 10 + 2 * contours)? as usize;
        let mut p = at + 12 + 2 * contours + instructions;
        let mut flags = Vec::with_capacity(points);
        while flags.len() < points {
            let f = *d.get(p)?;
            p += 1;
            flags.push(f);
            if f & 0x08 != 0 {
                let repeat = *d.get(p)?;
                p += 1;
                for _ in 0..repeat { flags.push(f); }
            }
        }
        flags.truncate(points);
        let mut xs = Vec::with_capacity(points);
        let mut v = 0i32;
        for &f in &flags {
            v += Self::coord_delta(d, &mut p, f, 0x02, 0x10)?;
            xs.push(v);
        }
        let mut v = 0i32;
        let mut start = 0;
        let mut contour = Vec::new();
        for (i, &f) in flags.iter().enumerate() {
            v += Self::coord_delta(d, &mut p, f, 0x04, 0x20)?;
            let (x, y) = (xs[i] as f32, v as f32);
            contour.push(Point { x: tf.a * x + tf.c * y + tf.dx, y: tf.b * x + tf.d * y + tf.dy, on_curve: f & 1 != 0 });
            if ends.get(start) == Some(&i) {
                out.push(core::mem::take(&mut contour));
                start += 1;
            }
        }
        Some(())
    }

    /// Una coordenada de `glyf`: corta (1 byte con signo en la bandera), igual que la anterior o larga.
    fn coord_delta(d: &[u8], p: &mut usize, flag: u8, short: u8, same_or_positive: u8) -> Option<i32> {
        if flag & short != 0 {
            let v = *d.get(*p)? as i32;
            *p += 1;
            Some(if flag & same_or_positive != 0 { v } else { -v })
        } else if flag & same_or_positive != 0 {
            Some(0)
        } else {
            let v = i16_at(d, *p)? as i32;
            *p += 2;
            Some(v)
        }
    }

    fn composite_outline(&self, mut p: usize, tf: Transform, depth: u32, out: &mut Vec<Vec<Point>>) -> Option<()> {
        let d = self.data;
        loop {
            let flags = u16_at(d, p)?;
            let component = u16_at(d, p + 2)?;
            p += 4;
            let (arg1, arg2) = if flags & 0x0001 != 0 {
                p += 4;
                (i16_at(d, p - 4)? as f32, i16_at(d, p - 2)? as f32)
            } else {
                p += 2;
                (d[p - 2] as i8 as f32, d[p - 1] as i8 as f32)
            };
            let f2dot14 = |at: usize| i16_at(d, at).map(|v| v as f32 / 16384.0);
            let mut c = IDENTITY;
            if flags & 0x0008 != 0 {
                c.a = f2dot14(p)?;
                c.d = c.a;
                p += 2;
            } else if flags & 0x0040 != 0 {
                c.a = f2dot14(p)?;
                c.d = f2dot14(p + 2)?;
                p += 4;
            } else if flags & 0x0080 != 0 {
                c.a = f2dot14(p)?;
                c.b = f2dot14(p + 2)?;
                c.c = f2dot14(p + 4)?;
                c.d = f2dot14(p + 6)?;
                p += 8;
            }
            // Con ARGS_ARE_XY_VALUES los argumentos son el desplazamiento; si no, son puntos que se
            // hacen coincidir (raro en fuentes de texto): el componente se deja sin desplazar.
            if flags & 0x0002 != 0 {
                c.dx = arg1;
                c.dy = arg2;
            }
            let combined = Transform {
                a: tf.a * c.a + tf.c * c.b,
                b: tf.b * c.a + tf.d * c.b,
                c: tf.a * c.c + tf.c * c.d,
                d: tf.b * c.c + tf.d * c.d,
                dx: tf.a * c.dx + tf.c * c.dy + tf.dx,
                dy: tf.b * c.dx + tf.d * c.dy + tf.dy,
            };
            self.outline(component, combined, depth + 1, out)?;
            if flags & 0x0020 == 0 { return Some(()); }
        }
    }

    /// Pinta el carácter a `px` píxeles por em. Un carácter sin glifo da el glifo 0 (un rectángulo
    /// en DejaVu); el espacio da un mapa vacío con su avance.
    pub fn rasterize(&self, ch: char, px: f32) -> GlyphBitmap {
        let glyph = self.glyph_index(ch);
        let scale = px / self.units_per_em as f32;
        let advance = (self.advance(glyph) as f32 * scale + 0.5) as i32;
        let empty = GlyphBitmap { width: 0, height: 0, left: 0, top: 0, advance, coverage: Vec::new() };
        let Some((x_min, y_min, x_max, y_max)) = self.bounds(glyph) else { return empty; };
        let mut contours = Vec::new();
        if self.outline(glyph, IDENTITY, 0, &mut contours).is_none() { return empty; }
        let left = floor(x_min as f32 * scale);
        let top = ceil(y_max as f32 * scale);
        let width = (ceil(x_max as f32 * scale) - left) as usize + 1;
        let height = (top - floor(y_min as f32 * scale)) as usize + 1;
        let mut raster = Raster::new(width, height);
        let map = |p: Point| (p.x * scale - left, top - p.y * scale, p.on_curve);
        for contour in &contours {
            let pts: Vec<(f32, f32, bool)> = contour.iter().map(|&p| map(p)).collect();
            raster.contour(&pts);
        }
        GlyphBitmap { width, height, left: left as i32, top: top as i32, advance, coverage: raster.finish() }
    }
}

/// Acumulador de área con signo de un glifo (`width` × `height` píxeles).
struct Raster {
    width: usize,
    height: usize,
    acc: Vec<f32>,
}

impl Raster {
    fn new(width: usize, height: usize) -> Raster {
        // +3: una línea que acaba en el borde derecho escribe hasta dos celdas más allá; como
        // la suma recorre todo el búfer, lo que cae al principio de la fila siguiente se anula.
        Raster { width, height, acc: vec![0.0; width * height + 3] }
    }

    /// Un contorno cerrado de TrueType: puntos sobre la curva y puntos de control de curvas
    /// cuadráticas; entre dos puntos de control seguidos hay un punto sobre la curva implícito.
    fn contour(&mut self, pts: &[(f32, f32, bool)]) {
        let n = pts.len();
        if n < 2 { return; }
        let mid = |a: (f32, f32, bool), b: (f32, f32, bool)| ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        // Empieza en un punto sobre la curva (o en el medio del primero y el último si no hay).
        let (start, first) = match pts.iter().position(|p| p.2) {
            Some(i) => (i, (pts[i].0, pts[i].1)),
            None => (0, mid(pts[n - 1], pts[0])),
        };
        let mut pen = first;
        let mut control: Option<(f32, f32)> = None;
        let begin = if pts[start].2 { 1 } else { 0 };
        for k in begin..=n {
            let p = pts[(start + k) % n];
            let target = if k == n && !pts[start].2 { first } else { (p.0, p.1) };
            let on = p.2 || k == n;
            match (control, on) {
                (None, true) => { self.line(pen, target); pen = target; }
                (None, false) => control = Some(target),
                (Some(c), true) => { self.quad(pen, c, target); pen = target; control = None; }
                (Some(c), false) => {
                    let m = ((c.0 + target.0) * 0.5, (c.1 + target.1) * 0.5);
                    self.quad(pen, c, m);
                    pen = m;
                    control = Some(target);
                }
            }
        }
        if let Some(c) = control { self.quad(pen, c, first); pen = first; }
        if pen != first { self.line(pen, first); }
    }

    /// Curva cuadrática partida en tramos rectos; más tramos cuanto más se curva.
    fn quad(&mut self, p0: (f32, f32), c: (f32, f32), p1: (f32, f32)) {
        let dev = abs(p0.0 - 2.0 * c.0 + p1.0) + abs(p0.1 - 2.0 * c.1 + p1.1);
        let mut n = 1usize;
        while n < 32 && dev > 0.8 * (n * n) as f32 { n += 1; }
        let mut prev = p0;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let p = (u * u * p0.0 + 2.0 * u * t * c.0 + t * t * p1.0, u * u * p0.1 + 2.0 * u * t * c.1 + t * t * p1.1);
            self.line(prev, p);
            prev = p;
        }
    }

    /// Reparte el área con signo que deja el segmento en cada píxel de las filas que cruza.
    fn line(&mut self, p0: (f32, f32), p1: (f32, f32)) {
        if p0.1 == p1.1 { return; }
        let (dir, p0, p1) = if p0.1 < p1.1 { (1.0, p0, p1) } else { (-1.0, p1, p0) };
        let w = self.width as f32;
        let clamp_x = |x: f32| if x < 0.0 { 0.0 } else if x > w { w } else { x };
        let dxdy = (p1.0 - p0.0) / (p1.1 - p0.1);
        let mut x = p0.0;
        let y_start = if p0.1 < 0.0 { x -= p0.1 * dxdy; 0 } else { p0.1 as usize };
        let y_end = (ceil(p1.1) as usize).min(self.height);
        for y in y_start..y_end {
            let row = y * self.width;
            let yf = y as f32;
            let dy = (if yf + 1.0 < p1.1 { yf + 1.0 } else { p1.1 }) - (if yf > p0.1 { yf } else { p0.1 });
            let x_next = x + dxdy * dy;
            let d = dy * dir;
            let (xa, xb) = if x < x_next { (clamp_x(x), clamp_x(x_next)) } else { (clamp_x(x_next), clamp_x(x)) };
            let xa_floor = floor(xa);
            let xa_i = xa_floor as usize;
            let xb_ceil = ceil(xb);
            let xb_i = xb_ceil as usize;
            if xb_i <= xa_i + 1 {
                let mid = 0.5 * (xa + xb) - xa_floor;
                self.acc[row + xa_i] += d - d * mid;
                self.acc[row + xa_i + 1] += d * mid;
            } else {
                let s = 1.0 / (xb - xa);
                let xa_frac = xa - xa_floor;
                let a0 = 0.5 * s * (1.0 - xa_frac) * (1.0 - xa_frac);
                let xb_frac = xb - xb_ceil + 1.0;
                let am = 0.5 * s * xb_frac * xb_frac;
                self.acc[row + xa_i] += d * a0;
                if xb_i == xa_i + 2 {
                    self.acc[row + xa_i + 1] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - xa_frac);
                    self.acc[row + xa_i + 1] += d * (a1 - a0);
                    for xi in xa_i + 2..xb_i - 1 { self.acc[row + xi] += d * s; }
                    let a2 = a1 + (xb_i - xa_i - 3) as f32 * s;
                    self.acc[row + xb_i - 1] += d * (1.0 - a2 - am);
                }
                self.acc[row + xb_i] += d * am;
            }
            x = x_next;
        }
    }

    /// Suma el área acumulada: la cobertura de cada píxel es el valor absoluto, hasta 1.
    fn finish(self) -> Vec<u8> {
        let mut sum = 0.0f32;
        self.acc[..self.width * self.height].iter().map(|&a| {
            sum += a;
            let c = abs(sum);
            (if c > 1.0 { 255.0 } else { c * 255.0 + 0.5 }) as u8
        }).collect()
    }
}
