//! `Console`: el texto y las primitivas sobre el `Framebuffer` con posición y márgenes.
//!
//! Separado de `graphics/driver/framebuffer.rs` sin cambios en el código (T-266).

use super::*;

// ── Console ───────────────────────────────────────────────────────────────────
pub struct Console {
    fb:           Framebuffer,
    pub cursor_x: usize,
    pub cursor_y: usize,
    pub margin_x: usize,
    pub fg_color: Color,
    pub bg_color: Color,
    font_w:       usize,
    font_h:       usize,
}

impl Console {
    pub fn new() -> Self {
        Self {
            fb: Framebuffer::new(),
            cursor_x: 0, cursor_y: 0, margin_x: 0,
            fg_color: Color::WHITE,
            bg_color: Color::PORTIX_BG,
            font_w: 8, font_h: 8,
        }
    }

    pub fn fb(&self)         -> &Framebuffer     { &self.fb }
    pub fn fb_mut(&mut self) -> &mut Framebuffer { &mut self.fb }
    pub fn width(&self)      -> usize            { self.fb.width  }
    pub fn height(&self)     -> usize            { self.fb.height }

    pub fn present(&mut self)                        { self.fb.present(); }
    pub fn present_full(&mut self)                   { self.fb.present_full(); }
    pub fn draw_cursor(&mut self, mx: i32, my: i32) { self.fb.draw_cursor(mx, my); }

    pub fn clear(&mut self, color: Color) {
        self.bg_color = color;
        self.fb.clear(color);
        self.fb.dirty.mark(0, 0, self.fb.width, self.fb.height);
        self.cursor_x = 0; self.cursor_y = 0; self.margin_x = 0;
    }

    pub fn set_position(&mut self, x: usize, y: usize) {
        self.cursor_x = x; self.cursor_y = y; self.margin_x = x;
    }
    pub fn set_margin(&mut self, mx: usize) { self.margin_x = mx; }

    // Delegaciones — API idéntica a v0.8
    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, c: Color)
        { self.fb.fill_rect(x,y,w,h,c); }
    pub fn fill_rounded(&mut self, x: usize, y: usize, w: usize, h: usize, r: usize, c: Color)
        { self.fb.fill_rounded(x,y,w,h,r,c); }
    pub fn draw_rect(&mut self, x: usize, y: usize, w: usize, h: usize, t: usize, c: Color)
        { self.fb.draw_rect_border(x,y,w,h,t,c); }
    pub fn hline(&mut self, x: usize, y: usize, l: usize, c: Color) { self.fb.hline(x,y,l,c); }
    pub fn vline(&mut self, x: usize, y: usize, l: usize, c: Color) { self.fb.fill_rect(x,y,1,l,c); }
    pub fn progress_bar(&mut self, x: usize, y: usize, w: usize, h: usize,
                        pct: u32, fg: Color, bg: Color, br: Color)
        { self.fb.draw_progress_bar(x,y,w,h,pct,fg,bg,br); }

    /// gradient_bar — nombre original v0.8, mantenido para compatibilidad
    pub fn gradient_bar(&mut self, x: usize, y: usize, w: usize, h: usize,
                        pct: u32, fg: Color, bg: Color)
        { self.fb.draw_gradient_bar(x,y,w,h,pct,fg,bg); }

    /// gradient — versión nueva con dithering Bayer (mejora #4)
    pub fn gradient(&mut self, x: usize, y: usize, w: usize, h: usize, c0: Color, c1: Color)
        { self.fb.fill_gradient_dither(x,y,w,h,c0,c1); }

    pub fn fill_rect_alpha(&mut self, x: usize, y: usize, w: usize, h: usize,
                           color: Color, alpha: u8) {
        if alpha == 0 { return; }
        if alpha == 255 { self.fb.fill_rect(x,y,w,h,color); return; }
        let ex = (x + w).min(self.fb.width);
        let ey = (y + h).min(self.fb.height);
        for py in y..ey {
            for px in x..ex {
                unsafe {
                    let bg  = self.fb.read_back_pixel(px, py);
                    let out = color.blend_fast(bg, alpha);
                    self.fb.draw_pixel(px, py, out);
                }
            }
        }
        self.fb.dirty.mark(x, y, ex - x, ey - y);
    }

    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Color)
        { self.fb.draw_line(x0,y0,x1,y1,c); }
    pub fn fill_circle(&mut self, cx: i32, cy: i32, r: i32, c: Color)
        { self.fb.fill_circle(cx,cy,r,c); }
    pub fn scroll_region_up(&mut self, x: usize, y: usize, w: usize, h: usize,
                             lines: usize, fill: Color)
        { self.fb.scroll_region_up(x,y,w,h,lines,fill); }
    pub fn blit_sprite(&mut self, dx: usize, dy: usize, sw: usize, sh: usize,
                        data: &[Color], key: Color)
        { self.fb.blit_sprite(dx,dy,sw,sh,data,key); }

    fn draw_char(&mut self, x: usize, y: usize, ch: char, fg: Color, bg: Color) {
        let a = ch as usize;
        if a < 32 || a > 127 { return; }
        let glyph = crate::graphics::render::font::FONT_8X8[a - 32];
        for (row, &byte) in glyph.iter().enumerate() {
            for col in 0..8usize {
                let on = (byte & (1u8 << col)) != 0;
                let px = x + col; let py = y + row;
                if px < self.fb.width && py < self.fb.height {
                    unsafe { self.fb.draw_pixel(px, py, if on { fg } else { bg }); }
                }
            }
        }
    }

    pub fn draw_char_tall(&mut self, x: usize, y: usize, ch: char, fg: Color, bg: Color) {
        let a = ch as usize;
        if a < 32 || a > 127 { return; }
        let glyph = crate::graphics::render::font::FONT_8X8[a - 32];
        for (row, &byte) in glyph.iter().enumerate() {
            for col in 0..8usize {
                let on = (byte & (1u8 << col)) != 0;
                let px = x + col;
                for dy in 0..2usize {
                    let py = y + row * 2 + dy;
                    if px < self.fb.width && py < self.fb.height {
                        unsafe { self.fb.draw_pixel(px, py, if on { fg } else { bg }); }
                    }
                }
            }
        }
    }

    pub fn write(&mut self, s: &str, color: Color) {
        self.fg_color = color;
        let fw = self.font_w + 1;
        let fh = self.font_h + 5;
        for ch in s.chars() {
            match ch {
                '\n' => { self.cursor_x = self.margin_x; self.cursor_y += fh; }
                '\r' => { self.cursor_x = self.margin_x; }
                '\t' => { let tw = fw * 4; self.cursor_x = (self.cursor_x / tw + 1) * tw; }
                _ => {
                    self.draw_char(self.cursor_x, self.cursor_y, ch, self.fg_color, self.bg_color);
                    self.fb.dirty.mark(self.cursor_x, self.cursor_y, 8, 8);
                    self.cursor_x += fw;
                }
            }
            if self.cursor_x + fw >= self.fb.width {
                self.cursor_x  = self.margin_x;
                self.cursor_y += fh;
            }
            if self.cursor_y + self.font_h >= self.fb.height {
                self.cursor_y = 60;
            }
        }
    }

    pub fn write_at(&mut self, s: &str, x: usize, y: usize, color: Color) {
        let (ox, oy, om) = (self.cursor_x, self.cursor_y, self.margin_x);
        self.cursor_x = x; self.cursor_y = y; self.margin_x = x;
        self.write(s, color);
        self.cursor_x = ox; self.cursor_y = oy; self.margin_x = om;
    }

    /// [2.1.1] Como `write_at`, pero sin pintar el fondo de cada carácter: el
    /// escritorio escribe sobre botones y paneles de colores distintos y la caja
    /// del color de fondo de la consola dejaba un recuadro oscuro detrás del texto.
    pub fn write_at_transparent(&mut self, s: &str, x: usize, y: usize, color: Color) {
        let fw = self.font_w + 1;
        let mut cx = x;
        for ch in s.chars() {
            let a = ch as usize;
            if (32..=127).contains(&a) {
                let glyph = crate::graphics::render::font::FONT_8X8[a - 32];
                for (row, &byte) in glyph.iter().enumerate() {
                    for col in 0..8usize {
                        if byte & (1u8 << col) != 0 {
                            let (px, py) = (cx + col, y + row);
                            if px < self.fb.width && py < self.fb.height {
                                unsafe { self.fb.draw_pixel(px, py, color); }
                            }
                        }
                    }
                }
                self.fb.dirty.mark(cx, y, 8, 8);
            }
            cx += fw;
            if cx + fw >= self.fb.width { break; }
        }
    }

    pub fn write_at_tall(&mut self, s: &str, x: usize, y: usize, color: Color) {
        let bg  = self.bg_color;
        let mut cx = x;
        for ch in s.chars() {
            self.draw_char_tall(cx, y, ch, color, bg);
            cx += 9;
        }
    }

    pub fn write_at_bg(&mut self, s: &str, x: usize, y: usize, fg: Color, bg: Color) {
        let old = self.bg_color;
        self.bg_color = bg;
        self.write_at(s, x, y, fg);
        self.bg_color = old;
    }
}
