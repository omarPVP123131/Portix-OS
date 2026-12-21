//! Primitivas de dibujo del `Framebuffer`: rectángulos, degradados, líneas, círculos, desplazamiento, sprites y cursor.
//!
//! Separado de `graphics/driver/framebuffer.rs` sin cambios en el código (T-266).

use super::*;

impl Framebuffer {
    pub fn fill_rect(&mut self, sx: usize, sy: usize, w: usize, h: usize, c: Color) {
        if (self.backbuf == 0 && !self.direct_lfb) || w == 0 || h == 0 { return; }
        let ex = sx.saturating_add(w).min(self.width);
        let ey = sy.saturating_add(h).min(self.height);
        if sx >= ex || sy >= ey { return; }
        let rw  = ex - sx;
        let val = c.0;
        unsafe {
            for y in sy..ey {
                if self.direct_lfb {
                    for x in sx..ex {
                        self.draw_pixel(x, y, c);
                    }
                } else {
                    let row = (self.backbuf + (y * self.back_pitch + sx * 4) as u64) as *mut u32;
                    Self::fast_fill_u32(row, val, rw);
                }
            }
        }
        self.dirty.mark(sx, sy, rw, ey - sy);
    }

    pub fn hline(&mut self, x: usize, y: usize, l: usize, c: Color) { self.fill_rect(x,y,l,1,c); }
    pub fn vline(&mut self, x: usize, y: usize, l: usize, c: Color) { self.fill_rect(x,y,1,l,c); }

    pub fn draw_rect_border(&mut self, sx: usize, sy: usize, w: usize, h: usize, t: usize, c: Color) {
        self.fill_rect(sx, sy, w, t, c);
        self.fill_rect(sx, sy + h.saturating_sub(t), w, t, c);
        self.fill_rect(sx, sy, t, h, c);
        self.fill_rect(sx + w.saturating_sub(t), sy, t, h, c);
    }

    pub fn fill_rounded(&mut self, sx: usize, sy: usize, w: usize, h: usize, r: usize, c: Color) {
        if w == 0 || h == 0 { return; }
        let r = r.min(w / 2).min(h / 2);
        self.fill_rect(sx, sy + r, w, h.saturating_sub(r * 2), c);
        self.fill_rect(sx + r, sy, w.saturating_sub(r * 2), r, c);
        self.fill_rect(sx + r, sy + h.saturating_sub(r), w.saturating_sub(r * 2), r, c);
        for dy in 0..r {
            let trim = r - dy;
            self.fill_rect(sx + trim, sy + dy,                       w.saturating_sub(trim * 2), 1, c);
            self.fill_rect(sx + trim, sy + h.saturating_sub(dy + 1), w.saturating_sub(trim * 2), 1, c);
        }
    }

    pub fn draw_progress_bar(&mut self, x: usize, y: usize, w: usize, h: usize,
                              pct: u32, fg: Color, bg: Color, border: Color) {
        self.fill_rect(x, y, w, h, bg);
        self.draw_rect_border(x, y, w, h, 1, border);
        let filled = (w.saturating_sub(2)) as u64 * pct.min(100) as u64 / 100;
        if filled > 0 { self.fill_rect(x+1, y+1, filled as usize, h.saturating_sub(2), fg); }
    }

    /// gradient_bar original — mantenido para compatibilidad
    pub fn draw_gradient_bar(&mut self, x: usize, y: usize, w: usize, h: usize,
                              pct: u32, fg: Color, bg: Color) {
        self.fill_rect(x, y, w, h, bg);
        let filled = w as u64 * pct.min(100) as u64 / 100;
        for i in 0..filled as usize {
            let alpha = 255u8.saturating_sub((i * 80 / filled.max(1) as usize) as u8);
            self.fill_rect(x + i, y, 1, h, fg.dim(alpha));
        }
    }

    /// fill_gradient_dither — degradado con dithering Bayer (mejora #4)
    pub fn fill_gradient_dither(&mut self, x: usize, y: usize, w: usize, h: usize,
                                 c0: Color, c1: Color) {
        if w == 0 || h == 0 { return; }
        for py in y..(y + h).min(self.height) {
            let brow = &BAYER_4X4[py & 3];
            for px in x..(x + w).min(self.width) {
                let t   = ((px - x) as u32 * 255) / w as u32;
                let dith = brow[px & 3] as u32;
                let td  = (t + dith / 2).min(255) as u8;
                let it  = 255 - td;
                let r = (c0.r() as u32 * td as u32 / 255 + c1.r() as u32 * it as u32 / 255) as u8;
                let g = (c0.g() as u32 * td as u32 / 255 + c1.g() as u32 * it as u32 / 255) as u8;
                let b = (c0.b() as u32 * td as u32 / 255 + c1.b() as u32 * it as u32 / 255) as u8;
                unsafe { self.draw_pixel(px, py, Color::new(r, g, b)); }
            }
        }
        self.dirty.mark(x, y, w, h);
    }

    /// fill_rect_alpha con LUT (mejora #6)
    pub fn fill_rect_alpha_fast(&mut self, sx: usize, sy: usize, w: usize, h: usize,
                                 color: Color, alpha: u8) {
        if alpha == 0 { return; }
        if alpha == 255 { self.fill_rect(sx, sy, w, h, color); return; }
        let ex = (sx + w).min(self.width);
        let ey = (sy + h).min(self.height);
        for y in sy..ey {
            for x in sx..ex {
                unsafe {
                    let bg  = self.read_back_pixel(x, y);
                    let out = color.blend_fast(bg, alpha);
                    self.draw_pixel(x, y, out);
                }
            }
        }
        self.dirty.mark(sx, sy, ex - sx, ey - sy);
    }

    /// Bresenham (mejora #10)
    pub fn draw_line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, c: Color) {
        let dx  =  (x1 - x0).abs();
        let sx  = if x0 < x1 { 1i32 } else { -1 };
        let dy  = -(y1 - y0).abs();
        let sy  = if y0 < y1 { 1i32 } else { -1 };
        let mut err = dx + dy;
        loop {
            if x0 >= 0 && y0 >= 0 {
                unsafe { self.draw_pixel(x0 as usize, y0 as usize, c); }
            }
            if x0 == x1 && y0 == y1 { break; }
            let e2 = 2 * err;
            if e2 >= dy { err += dy; x0 += sx; }
            if e2 <= dx { err += dx; y0 += sy; }
        }
        let bx = x0.min(x1).max(0) as usize;
        let by = y0.min(y1).max(0) as usize;
        let ex = x0.max(x1).max(0) as usize;
        let ey = y0.max(y1).max(0) as usize;
        self.dirty.mark(bx, by, (ex - bx).max(1), (ey - by).max(1));
    }

    /// fill_circle Midpoint (mejora #11)
    pub fn fill_circle(&mut self, cx: i32, cy: i32, r: i32, c: Color) {
        if r <= 0 { return; }
        let mut x = 0i32; let mut y = r;
        let mut d = 1 - r;
        while x <= y {
            let draw = |fb: &mut Framebuffer, yy: i32, xl: i32, xr: i32| {
                if yy < 0 || yy >= fb.height as i32 { return; }
                let xl = xl.max(0) as usize;
                let xr = (xr.min(fb.width as i32 - 1) as usize).max(xl);
                fb.fill_rect(xl, yy as usize, xr - xl + 1, 1, c);
            };
            draw(self, cy + x, cx - y, cx + y);
            draw(self, cy - x, cx - y, cx + y);
            draw(self, cy + y, cx - x, cx + x);
            draw(self, cy - y, cx - x, cx + x);
            if d < 0 { d += 2 * x + 3; } else { d += 2 * (x - y) + 5; y -= 1; }
            x += 1;
        }
    }

    /// scroll_region_up — memmove vertical (mejora #13)
    pub fn scroll_region_up(&mut self, sx: usize, sy: usize, w: usize, h: usize,
                             lines: usize, fill: Color) {
        if lines == 0 || lines >= h || w == 0 { return; }
        let visible = h - lines;
        if self.direct_lfb {
            for row in 0..visible {
                let src_y = sy + row + lines;
                let dst_y = sy + row;
                if src_y >= self.height { break; }
                let cols = w.min(self.width - sx);
                for col in 0..cols {
                    unsafe {
                        let c = self.read_back_pixel(sx + col, src_y);
                        self.draw_pixel(sx + col, dst_y, c);
                    }
                }
            }
        } else {
            for row in 0..visible {
                let src_y = sy + row + lines;
                let dst_y = sy + row;
                if src_y >= self.height { break; }
                let src = (self.backbuf + (src_y * self.back_pitch + sx * 4) as u64) as *const u32;
                let dst = (self.backbuf + (dst_y * self.back_pitch + sx * 4) as u64) as *mut u32;
                unsafe { Self::fast_copy_u32(dst, src, w.min(self.width - sx)); }
            }
        }
        for row in visible..h {
            self.fill_rect(sx, sy + row, w, 1, fill);
        }
        self.dirty.mark(sx, sy, w, h);
    }

    /// blit_sprite con color-key transparente (mejora #12)
    pub fn blit_sprite(&mut self, dx: usize, dy: usize, sw: usize, sh: usize,
                        data: &[Color], key: Color) {
        for row in 0..sh {
            for col in 0..sw {
                let c = data[row * sw + col];
                if c == key { continue; }
                unsafe { self.draw_pixel(dx + col, dy + row, c); }
            }
        }
        self.dirty.mark(dx, dy, sw, sh);
    }

    // ── Cursor del mouse ──────────────────────────────────────────────────────
    const CURSOR_W: usize = 12;
    const CURSOR_H: usize = 12;
    const ARROW: &'static [u16] = &[
        0b1000_0000_0000_0000,
        0b1100_0000_0000_0000,
        0b1110_0000_0000_0000,
        0b1111_0000_0000_0000,
        0b1111_1000_0000_0000,
        0b1111_1100_0000_0000,
        0b1111_1110_0000_0000,
        0b1111_0000_0000_0000,
        0b1101_1000_0000_0000,
        0b1000_1100_0000_0000,
        0b0000_0110_0000_0000,
        0b0000_0000_0000_0000,
    ];

    pub fn draw_cursor(&mut self, mx: i32, my: i32) {
        let cx = mx.max(0) as usize;
        let cy = my.max(0) as usize;
        for (row, &mask) in Self::ARROW.iter().enumerate() {
            for col in 0..Self::CURSOR_W {
                if (mask >> (15 - col)) & 1 != 0 {
                    unsafe {
                        self.draw_pixel(
                            (cx + col + 1).min(self.width.saturating_sub(1)),
                            (cy + row + 1).min(self.height.saturating_sub(1)),
                            Color::new(0, 0, 0),
                        );
                    }
                }
            }
        }
        for (row, &mask) in Self::ARROW.iter().enumerate() {
            for col in 0..Self::CURSOR_W {
                if (mask >> (15 - col)) & 1 != 0 {
                    let c = if col == 0 || row == 0 { Color::new(20, 20, 20) } else { Color::WHITE };
                    unsafe { self.draw_pixel(cx + col, cy + row, c); }
                }
            }
        }
        unsafe { self.draw_pixel(cx, cy, Color::new(10, 10, 10)); }
        self.dirty.mark(cx, cy, Self::CURSOR_W + 1, Self::CURSOR_H + 1);
    }
}
