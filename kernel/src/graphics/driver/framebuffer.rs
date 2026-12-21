// kernel/src/framebuffer.rs — PORTIX v0.9.0
//
// CAMBIOS RESPECTO A v0.8:
//   [+] Restauradas TODAS las constantes de Color del v0.8 (RED, GREEN, GRAY, CYAN, etc.)
//   [+] Color::blend()  — método original restaurado (alias de blend_fast para compatibilidad)
//   [+] gradient_bar()  — método original restaurado en Console (alias de fill_gradient_dither)
//   [+] DirtyRegion     — mejora #2: present() solo vuelca zonas modificadas
//   [+] rep stosd/movsd — mejora #1: blit por hardware x86 (3-5× más rápido)
//   [+] Alpha LUT       — mejora #6: blending sin divisiones en caliente
//   [+] fill_gradient_dither — mejora #4: degradado sin banding
//   [+] Bresenham, fill_circle, scroll_region_up, blit_sprite — nuevas primitivas
//   [+] Layout::new() 100% responsivo — sin constantes de resolución hardcodeadas
//   [-] NO se eliminó ningún método ni constante existente en v0.8
//
#![allow(dead_code)]
#![allow(clippy::missing_safety_doc)]

use crate::bootinfo;
use crate::drivers::bus::pci;
use crate::drivers::serial;

// Submódulos separados de este fichero (T-266); se reexportan enteros.
mod draw;
mod console;
pub use console::*;

const LEGACY_LFB_PTR_ADDR: *const u32 = 0x5004 as *const u32;
const LEGACY_WIDTH_ADDR:   *const u16 = 0x5008 as *const u16;
const LEGACY_HEIGHT_ADDR:  *const u16 = 0x500A as *const u16;
const LEGACY_PITCH_ADDR:   *const u16 = 0x500C as *const u16;
const LEGACY_BPP_ADDR:     *const u8  = 0x500E as *const u8;

/// [Fase B.2] Back buffer en físico 0x05000000, escrito SIEMPRE por su alias alto.
const BACKBUF_ADDR: u64 = (crate::mem::paging::KERNEL_VMA_OFFSET + crate::mem::paging::BACKBUF_PHYS) as u64;

// Matriz Bayer 4×4 para dithering ordenado (mejora #4)
const BAYER_4X4: [[u8; 4]; 4] = [
    [ 0,  8,  2, 10],
    [12,  4, 14,  6],
    [ 3, 11,  1,  9],
    [15,  7, 13,  5],
];

// ── Alpha LUT (mejora #6) ─────────────────────────────────────────────────────
static mut ALPHA_LUT: [[u8; 256]; 256] = [[0u8; 256]; 256];

// ── Bochs VBE I/O ports ────────────────────────────────────────────────
const VBE_DISPI_PORT_INDEX: u16 = 0x1CE;
const VBE_DISPI_PORT_DATA:  u16 = 0x1CF;

#[inline(always)]
unsafe fn vbe_inw(reg: u16) -> u16 {
    let v: u16;
    core::arch::asm!(
        "mov dx, {idx}",
        "out dx, ax",
        "mov dx, {data}",
        "in ax, dx",
        idx = const VBE_DISPI_PORT_INDEX,
        data = const VBE_DISPI_PORT_DATA,
        inout("ax") reg => v,
        out("dx") _,
        options(nostack, nomem)
    );
    v
}

/// Escribe un registro Bochs VBE.
#[inline(always)]
unsafe fn vbe_outw(reg: u16, val: u16) {
    core::arch::asm!("out dx, ax", in("dx") VBE_DISPI_PORT_INDEX, in("ax") reg, options(nostack, nomem));
    core::arch::asm!("out dx, ax", in("dx") VBE_DISPI_PORT_DATA,  in("ax") val, options(nostack, nomem));
}

/// Intenta inicializar/leer el modo Bochs VBE.
/// Si VBE no está activo, lo inicializa a 1024x768x32.
/// Devuelve (width, height, bpp, pitch_bytes) o (0,0,0,0) si falla.
fn bochs_vbe_setup() -> (u32, u32, u32, u32) {
    unsafe {
        let id = vbe_inw(0);
        let active = id == 0xB0C0 || id == 0xB0C1 || id == 0xB0C2 || id == 0xB0C3 || id == 0xB0C4;

        if active {
            serial::log("VBE", "already active, mode: 1024x768x32");
        } else {
            serial::log("VBE", "not active — initializing to 1024x768x32");
            vbe_outw(0, 0xB0C4);        // set ID
            vbe_outw(4, 0);             // disable
            vbe_outw(1, 1024);          // X resolution
            vbe_outw(2, 768);           // Y resolution
            vbe_outw(3, 32);            // BPP
            vbe_outw(6, 1024);          // virtual width
            vbe_outw(4, 0x41);          // enable + LFB
        }

        let xres = vbe_inw(1) as u32;
        let yres = vbe_inw(2) as u32;
        let bpp  = vbe_inw(3) as u32;
        if xres == 0 || yres == 0 || bpp < 15 {
            serial::log("VBE", "invalid resolution after init");
            return (0, 0, 0, 0);
        }

        // Leer stride real del HW: registro 6 = virtual width (pixels per scanline)
        let stride_dwords = vbe_inw(6) as u32;
        let pitch = if stride_dwords > 0 {
            stride_dwords * 4
        } else {
            xres * (bpp / 8)
        };

        serial::log("VBE", if active { "resolution OK (active)" } else { "resolution OK (init)" });
        { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            serial::write_str("[VBE] stride_dwords=");
            serial::write_usize(stride_dwords as usize);
            serial::write_str(" pitch_bytes=");
            serial::write_usize(pitch as usize);
            serial::write_byte(b'\n');
        }
        (xres, yres, bpp, pitch)
    }
}

pub fn init_alpha_lut() {
    unsafe {
        for a in 0usize..256 {
            for v in 0usize..256 {
                ALPHA_LUT[a][v] = ((v * a) / 255) as u8;
            }
        }
    }
}

#[inline(always)]
fn alpha_mul(v: u8, a: u8) -> u8 {
    unsafe { ALPHA_LUT[a as usize][v as usize] }
}

// ── Color ─────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    // ── Constantes originales v0.8 — NO ELIMINAR ─────────────────────────────
    pub const BLACK:        Color = Color(0x000000);
    pub const WHITE:        Color = Color(0xFFFFFF);
    pub const RED:          Color = Color(0xEE2222);
    pub const GREEN:        Color = Color(0x00CC44);
    pub const BLUE:         Color = Color(0x0055FF);
    pub const YELLOW:       Color = Color(0xFFFF00);
    pub const PORTIX_BG:    Color = Color(0x0F1E30);
    pub const PORTIX_PANEL: Color = Color(0x030C18);
    pub const PORTIX_GOLD:  Color = Color(0xFFD700);
    pub const PORTIX_AMBER: Color = Color(0xFFAA00);
    pub const HEADER_BG:    Color = Color(0x060F1E);
    pub const TAB_ACTIVE:   Color = Color(0x0E2240);
    pub const TAB_INACTIVE: Color = Color(0x030912);
    pub const SEPARATOR:    Color = Color(0x0E1828);
    pub const SEP_BRIGHT:   Color = Color(0x1A3050);
    pub const GRAY:         Color = Color(0x506070);
    pub const LIGHT_GRAY:   Color = Color(0xAABBCC);
    pub const MID_GRAY:     Color = Color(0x2A3848);
    pub const DARK_GRAY:    Color = Color(0x080E16);
    pub const CYAN:         Color = Color(0x00CCEE);
    pub const TEAL:         Color = Color(0x00998B);
    pub const ORANGE:       Color = Color(0xFF6600);
    pub const TERM_BG:      Color = Color(0x000509);
    pub const CARD_BG:      Color = Color(0x040E1C);
    pub const ACCENT_BLUE:  Color = Color(0x1060C0);
    pub const NEON_GREEN:   Color = Color(0x00FF88);
    pub const MAGENTA:      Color = Color(0xFF00CC);
    pub const PINK:         Color = Color(0xFF88CC);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self(((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }
    #[inline(always)] pub const fn r(self) -> u8 { ((self.0 >> 16) & 0xFF) as u8 }
    #[inline(always)] pub const fn g(self) -> u8 { ((self.0 >>  8) & 0xFF) as u8 }
    #[inline(always)] pub const fn b(self) -> u8 { ( self.0        & 0xFF) as u8 }

    pub const fn dim(self, a: u8) -> Self {
        let r = (self.r() as u32) * a as u32 / 255;
        let g = (self.g() as u32) * a as u32 / 255;
        let b = (self.b() as u32) * a as u32 / 255;
        Color((r << 16) | (g << 8) | b)
    }

    /// blend() — método original v0.8, mantenido para compatibilidad binaria
    pub const fn blend(self, other: Color, a: u8) -> Self {
        let ia = 255 - a as u32;
        let a  = a as u32;
        let r = (self.r() as u32 * a + other.r() as u32 * ia) / 255;
        let g = (self.g() as u32 * a + other.g() as u32 * ia) / 255;
        let b = (self.b() as u32 * a + other.b() as u32 * ia) / 255;
        Color((r << 16) | (g << 8) | b)
    }

    /// blend_fast() — versión nueva con LUT (mejora #6), idéntica semántica
    #[inline]
    pub fn blend_fast(self, dst: Color, alpha: u8) -> Self {
        let ia = 255 - alpha;
        Color::new(
            alpha_mul(self.r(), alpha).wrapping_add(alpha_mul(dst.r(), ia)),
            alpha_mul(self.g(), alpha).wrapping_add(alpha_mul(dst.g(), ia)),
            alpha_mul(self.b(), alpha).wrapping_add(alpha_mul(dst.b(), ia)),
        )
    }
}

// ── DirtyRegion (mejora #2) ───────────────────────────────────────────────────
#[derive(Clone, Copy)]
pub struct DirtyRegion {
    pub min_x: usize,
    pub min_y: usize,
    pub max_x: usize,
    pub max_y: usize,
    pub dirty: bool,
}

impl DirtyRegion {
    pub const fn clean() -> Self {
        Self { min_x: usize::MAX, min_y: usize::MAX, max_x: 0, max_y: 0, dirty: false }
    }
    #[inline]
    pub fn mark(&mut self, x: usize, y: usize, w: usize, h: usize) {
        self.dirty = true;
        if x < self.min_x { self.min_x = x; }
        if y < self.min_y { self.min_y = y; }
        let ex = x + w; if ex > self.max_x { self.max_x = ex; }
        let ey = y + h; if ey > self.max_y { self.max_y = ey; }
    }
    pub fn reset(&mut self) { *self = Self::clean(); }
}

// ── Layout ────────────────────────────────────────────────────────────────────
// Ahora 100% responsivo — calcula todo en proporción a (fw, fh).
// Compatible con cualquier resolución VESA.
#[derive(Clone, Copy)]
pub struct Layout {
    pub fw:        usize,
    pub fh:        usize,
    pub header_h:  usize,
    pub gold_h:    usize,
    pub tab_h:     usize,
    pub tab_y:     usize,
    pub tab_w:     usize,
    pub content_y: usize,
    pub bottom_y:  usize,
    pub status_h:  usize,
    pub pad:       usize,
    pub col_div:   usize,
    pub right_x:   usize,
    pub line_h:    usize,
    pub font_w:    usize,
    pub font_h:    usize,
}

impl Layout {
    pub fn new(fw: usize, fh: usize) -> Self {
        let font_w   = 8usize;
        let font_h   = 8usize;

        // Proporciones de fh con mínimos/máximos razonables
        let header_h = ((fh * 65) / 1000).max(38).min(60);
        let gold_h   = 4usize;
        let tab_h    = ((fh * 35) / 1000).max(22).min(32);
        let status_h = ((fh * 28) / 1000).max(18).min(24);

        let tab_y     = header_h + gold_h;
        let content_y = tab_y + tab_h;
        let bottom_y  = fh.saturating_sub(status_h);

        let pad     = (fw / 80).max(8).min(18);
        let col_div = fw * 5 / 12;
        let tab_w   = fw / 6;

        Layout {
            fw, fh,
            header_h, gold_h, tab_h, tab_y, tab_w,
            content_y, bottom_y, status_h,
            pad, col_div,
            right_x: col_div + pad + 4,
            line_h:  font_h + font_h / 2,
            font_w, font_h,
        }
    }

    pub fn left_w(&self)        -> usize { self.col_div.saturating_sub(self.pad * 2) }
    pub fn right_w(&self)       -> usize { self.fw.saturating_sub(self.right_x + self.pad) }
    pub fn content_h(&self)     -> usize { self.bottom_y.saturating_sub(self.content_y) }
    pub fn content_lines(&self) -> usize { self.content_h() / self.line_h }

    pub fn tab_hit(&self, mx: i32, my: i32) -> i32 {
        let x = mx as usize; let y = my as usize;
        if y < self.tab_y || y >= self.tab_y + self.tab_h { return -1; }
        let idx = x / self.tab_w;
        if idx < 6 { idx as i32 } else { -1 }
    }
}

fn clamp(v: usize, lo: usize, hi: usize) -> usize { v.max(lo).min(hi) }

// ── Framebuffer ───────────────────────────────────────────────────────────────
pub struct Framebuffer {
    lfb:        u64,
    backbuf:    u64,
    pub width:  usize,
    pub height: usize,
    lfb_pitch:  usize,
    bpp:        u8,
    back_pitch: usize,
    pub dirty:  DirtyRegion,
    pub direct_lfb: bool,
}

/// Modo real del framebuffer lineal (para SYS_FB_INFO).
#[derive(Clone, Copy)]
pub struct FbMode { pub phys: u64, pub width: usize, pub height: usize, pub bpp: u8, pub pitch: usize }
impl FbMode {
    pub const fn empty() -> Self { FbMode { phys: 0, width: 0, height: 0, bpp: 0, pitch: 0 } }
    fn set(&mut self, phys: u64, w: usize, h: usize, bpp: u8, pitch: usize) {
        self.phys = phys; self.width = w; self.height = h; self.bpp = bpp; self.pitch = pitch;
    }
}
pub static FB_MODE: crate::arch::spinlock::Spinlock<FbMode> = crate::arch::spinlock::Spinlock::new(FbMode::empty());
impl Framebuffer {
    pub fn new() -> Self {
        // SAFETY: arranque, un solo hilo: lee el bootinfo o las direcciones fijas de stage2, los puertos de Bochs VBE y el back buffer, ya mapeado.
        unsafe {
            let mut needs_vbe_init;
            let (mut lfb, mut w_raw, mut h_raw, mut p_raw, mut bpp_raw) =
                if let Some(info) = bootinfo::get() {
                    let fb = &info.framebuffer;
                    needs_vbe_init = !(fb.source == 1 || (fb.source == 2 && fb.base != 0 && fb.width > 0)); // [T-278] VBE de stage2 o GOP: se respeta
                    (
                        fb.base,
                        fb.width as usize,
                        fb.height as usize,
                        fb.pitch_bytes as usize,
                        fb.bpp as u8,
                    )
                } else {
                    needs_vbe_init = true;
                    (
                        core::ptr::read_volatile(LEGACY_LFB_PTR_ADDR) as u64,
                        core::ptr::read_volatile(LEGACY_WIDTH_ADDR) as usize,
                        core::ptr::read_volatile(LEGACY_HEIGHT_ADDR) as usize,
                        core::ptr::read_volatile(LEGACY_PITCH_ADDR) as usize,
                        core::ptr::read_volatile(LEGACY_BPP_ADDR),
                    )
                };

            // Fallback: si no hay framebuffer via bootinfo, escanear PCI
            if lfb == 0 {
                let pci_fb = pci::pci_find_vga_framebuffer();
                if pci_fb != 0 {
                    serial::log("FB", "framebuffer via PCI BAR");
                    lfb = pci_fb;
                    needs_vbe_init = true;
                } else {
                    serial::log("FB", "PCI BAR fallback: no VGA found");
                }
            }

            if needs_vbe_init && lfb != 0 {
                let (vbe_w, vbe_h, vbe_bpp, vbe_pitch) = bochs_vbe_setup();
                serial::log("FB", "VBE resolution (w x h x bpp):");
                serial::write_usize(vbe_w as usize);
                serial::write_byte(b'x');
                serial::write_usize(vbe_h as usize);
                serial::write_byte(b'x');
                serial::write_usize(vbe_bpp as usize);
                serial::write_byte(b'\n');
                if vbe_w > 0 && vbe_h > 0 && vbe_bpp >= 15 {
                    w_raw = vbe_w as usize;
                    h_raw = vbe_h as usize;
                    bpp_raw = vbe_bpp as u8;
                    if vbe_pitch > 0 {
                        p_raw = vbe_pitch as usize;
                    }
                } else {
                    w_raw = 1024;
                    h_raw = 768;
                    bpp_raw = 32;
                }
            }

            let (w, h, lfb_pitch, bpp) = if w_raw == 0 || h_raw == 0 {
                (1024, 768, 4096, 32u8)
            } else {
                let bpp = if bpp_raw < 15 { 32 } else { bpp_raw };
                let bpp_b = (bpp as usize + 7) / 8;
                let p = if p_raw == 0 { w_raw * bpp_b } else { p_raw };
                (w_raw, h_raw, p, bpp)
            };

            serial::log("FB", "VBE resolution (w x h x bpp):");
            serial::write_usize(w);
            serial::write_byte(b'x');
            serial::write_usize(h);
            serial::write_byte(b'x');
            serial::write_usize(bpp as usize);
            serial::write_byte(b'\n');
            serial::line(format_args!("[VBE] framebuffer activo {}x{}x{} pitch_bytes={}\n", w, h, bpp as usize, lfb_pitch));
            // [FRENTE B-3] Modo real publicado para Ring 3 (SYS_FB_INFO): el
            // compositor portix-wm no debe suponer 32 bpp ni pitch = ancho*4.
            FB_MODE.lock().set(lfb, w, h, bpp, lfb_pitch);

            let back_pitch = w * 4;

            // rep stosd: limpia back buffer (mejora #1)
            Self::fast_fill_u32(BACKBUF_ADDR as *mut u32, 0, w * h);

            init_alpha_lut(); // mejora #6

            let cr3 = crate::mem::paging::read_cr3();
            let is_backbuf_mapped = crate::mem::paging::translate(cr3, BACKBUF_ADDR as usize).is_some();
            let direct_lfb = !is_backbuf_mapped || lfb == 0;

            Self {
                lfb, backbuf: BACKBUF_ADDR,
                width: w, height: h,
                lfb_pitch, bpp, back_pitch,
                dirty: DirtyRegion::clean(),
                direct_lfb,
            }
        }
    }

    // ── rep stosd ─────────────────────────────────────────────────────────────
    #[cfg(target_arch = "x86_64")]
    #[inline]
    unsafe fn fast_fill_u32(dst: *mut u32, val: u32, count: usize) {
        core::arch::asm!(
            "cld", "rep stosd",
            inout("rdi") dst   => _,
            inout("rcx") count => _,
            in("eax")    val,
            options(nostack)
        );
    }
    #[cfg(not(target_arch = "x86_64"))]
    #[inline]
    unsafe fn fast_fill_u32(dst: *mut u32, val: u32, count: usize) {
        for i in 0..count { core::ptr::write_volatile(dst.add(i), val); }
    }

    // ── rep movsd ─────────────────────────────────────────────────────────────
    #[cfg(target_arch = "x86_64")]
    #[inline]
    unsafe fn fast_copy_u32(dst: *mut u32, src: *const u32, count: usize) {
        core::arch::asm!(
            "cld", "rep movsd",
            inout("rdi") dst   => _,
            inout("rsi") src   => _,
            inout("rcx") count => _,
            options(nostack)
        );
    }
    #[cfg(not(target_arch = "x86_64"))]
    #[inline]
    unsafe fn fast_copy_u32(dst: *mut u32, src: *const u32, count: usize) {
        for i in 0..count {
            core::ptr::write_volatile(dst.add(i), core::ptr::read(src.add(i)));
        }
    }

    pub fn lfb_addr(&self) -> u64  { self.lfb }
    pub fn is_valid(&self) -> bool  { self.lfb != 0 }
    pub fn bpp(&self)      -> u8    { self.bpp }

    #[inline(always)]
    pub unsafe fn draw_pixel(&mut self, x: usize, y: usize, color: Color) {
        if x >= self.width || y >= self.height { return; }
        if self.direct_lfb {
            if self.lfb == 0 { return; }
            match self.bpp {
                32 => {
                    let off = (y * self.lfb_pitch + x * 4) as u64;
                    core::ptr::write_volatile((self.lfb + off) as *mut u32, color.0);
                }
                24 => {
                    let off = (y * self.lfb_pitch + x * 3) as u64;
                    let dst = (self.lfb + off) as *mut u8;
                    core::ptr::write_volatile(dst,       ( color.0        & 0xFF) as u8);
                    core::ptr::write_volatile(dst.add(1), ((color.0 >>  8) & 0xFF) as u8);
                    core::ptr::write_volatile(dst.add(2), ((color.0 >> 16) & 0xFF) as u8);
                }
                16 => {
                    let off = (y * self.lfb_pitch + x * 2) as u64;
                    let r = ((color.0 >> 16) & 0xFF) as u16;
                    let g = ((color.0 >>  8) & 0xFF) as u16;
                    let bv = ( color.0        & 0xFF) as u16;
                    let val = ((r & 0xF8) << 8) | ((g & 0xFC) << 3) | (bv >> 3);
                    core::ptr::write_volatile((self.lfb + off) as *mut u16, val);
                }
                _ => {
                    let bpp_b = (self.bpp as usize + 7) / 8;
                    let off = (y * self.lfb_pitch + x * bpp_b) as u64;
                    let dst = (self.lfb + off) as *mut u8;
                    core::ptr::write_volatile(dst,   ( color.0        & 0xFF) as u8);
                    if bpp_b > 1 { core::ptr::write_volatile(dst.add(1), ((color.0>>8)&0xFF)  as u8); }
                    if bpp_b > 2 { core::ptr::write_volatile(dst.add(2), ((color.0>>16)&0xFF) as u8); }
                }
            }
        } else {
            if self.backbuf == 0 { return; }
            let off = (y * self.back_pitch + x * 4) as u64;
            core::ptr::write_volatile((self.backbuf + off) as *mut u32, color.0);
        }
    }

    #[inline(always)]
    pub unsafe fn read_back_pixel(&self, x: usize, y: usize) -> Color {
        if x >= self.width || y >= self.height { return Color::BLACK; }
        if self.direct_lfb {
            if self.lfb == 0 { return Color::BLACK; }
            match self.bpp {
                32 => {
                    let off = (y * self.lfb_pitch + x * 4) as u64;
                    Color(core::ptr::read_volatile((self.lfb + off) as *const u32))
                }
                24 => {
                    let off = (y * self.lfb_pitch + x * 3) as u64;
                    let src = (self.lfb + off) as *const u8;
                    let r = core::ptr::read_volatile(src.add(2)) as u32;
                    let g = core::ptr::read_volatile(src.add(1)) as u32;
                    let b = core::ptr::read_volatile(src) as u32;
                    Color((r << 16) | (g << 8) | b)
                }
                16 => {
                    let off = (y * self.lfb_pitch + x * 2) as u64;
                    let val = core::ptr::read_volatile((self.lfb + off) as *const u16) as u32;
                    let r = ((val >> 11) & 0x1F) << 3;
                    let g = ((val >> 5) & 0x3F) << 2;
                    let b = (val & 0x1F) << 3;
                    Color((r << 16) | (g << 8) | b)
                }
                _ => Color::BLACK,
            }
        } else {
            if self.backbuf == 0 { return Color::BLACK; }
            let off = (y * self.back_pitch + x * 4) as u64;
            Color(core::ptr::read_volatile((self.backbuf + off) as *const u32))
        }
    }

    // ── present() — dirty-rect (mejora #2) + rep movsd (mejora #1) ───────────
    pub fn present(&mut self) {
        if self.direct_lfb || self.lfb == 0 || !self.dirty.dirty { return; }
        let x0 = self.dirty.min_x.min(self.width);
        let y0 = self.dirty.min_y.min(self.height);
        let x1 = self.dirty.max_x.min(self.width);
        let y1 = self.dirty.max_y.min(self.height);
        self.dirty.reset();
        if x0 >= x1 || y0 >= y1 { return; }
        let cols = x1 - x0;

        unsafe {
            match self.bpp {
                32 => {
                    for y in y0..y1 {
                        let src = (self.backbuf + (y * self.back_pitch + x0 * 4) as u64) as *const u32;
                        let dst = (self.lfb     + (y * self.lfb_pitch  + x0 * 4) as u64) as *mut   u32;
                        Self::fast_copy_u32(dst, src, cols);
                    }
                }
                24 => {
                    for y in y0..y1 {
                        let src = (self.backbuf + (y * self.back_pitch + x0 * 4) as u64) as *const u32;
                        let dst = (self.lfb     + (y * self.lfb_pitch  + x0 * 3) as u64) as *mut u8;
                        for x in 0..cols {
                            let px = core::ptr::read(src.add(x));
                            let b = x * 3;
                            core::ptr::write_volatile(dst.add(b),     ( px        & 0xFF) as u8);
                            core::ptr::write_volatile(dst.add(b + 1), ((px >>  8) & 0xFF) as u8);
                            core::ptr::write_volatile(dst.add(b + 2), ((px >> 16) & 0xFF) as u8);
                        }
                    }
                }
                16 => {
                    for y in y0..y1 {
                        let s = (self.backbuf + (y * self.back_pitch + x0 * 4) as u64) as *const u32;
                        let d = (self.lfb     + (y * self.lfb_pitch  + x0 * 2) as u64) as *mut u16;
                        for x in 0..cols {
                            let px = core::ptr::read(s.add(x));
                            let r = ((px >> 16) & 0xFF) as u16;
                            let g = ((px >>  8) & 0xFF) as u16;
                            let bv = ( px        & 0xFF) as u16;
                            core::ptr::write_volatile(d.add(x),
                                ((r & 0xF8) << 8) | ((g & 0xFC) << 3) | (bv >> 3));
                        }
                    }
                }
                _ => {
                    let bpp_b = (self.bpp as usize + 7) / 8;
                    for y in y0..y1 {
                        let src = (self.backbuf + (y * self.back_pitch + x0 * 4) as u64) as *const u32;
                        let dst = (self.lfb     + (y * self.lfb_pitch  + x0 * bpp_b) as u64) as *mut u8;
                        for x in 0..cols {
                            let px = core::ptr::read(src.add(x));
                            let base = x * bpp_b;
                            core::ptr::write_volatile(dst.add(base),   ( px        & 0xFF) as u8);
                            if bpp_b > 1 { core::ptr::write_volatile(dst.add(base+1), ((px>>8)&0xFF)  as u8); }
                            if bpp_b > 2 { core::ptr::write_volatile(dst.add(base+2), ((px>>16)&0xFF) as u8); }
                        }
                    }
                }
            }
        }
    }

    /// Fuerza un blit completo de toda la pantalla (cambio de tab, etc.)
    pub fn present_full(&mut self) {
        self.dirty.mark(0, 0, self.width, self.height);
        self.present();
    }

    // ── Primitivas ────────────────────────────────────────────────────────────

    pub fn clear(&self, color: Color) {
        let val   = color.0;
        let total = self.width * self.height;
        if self.direct_lfb {
            if self.lfb == 0 { return; }
            unsafe {
                match self.bpp {
                    32 => {
                        Self::fast_fill_u32(self.lfb as *mut u32, val, total);
                    }
                    _ => {
                        for y in 0..self.height {
                            for x in 0..self.width {
                                let ptr = self as *const Self as *mut Self;
                                (*ptr).draw_pixel(x, y, color);
                            }
                        }
                    }
                }
            }
        } else {
            if self.backbuf == 0 { return; }
            unsafe { Self::fast_fill_u32(self.backbuf as *mut u32, val, total); }
        }
    }

}

