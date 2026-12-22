// Corte vertical T-006: servidor Wayland real para wl_shm + xdg-shell.
//
// Este fichero se compila DOS veces: como módulo de `portix-wl` (servidor
// autónomo: `run`/`serve`) y embebido en `portix-wm` vía `#[path]` (donde sólo
// se usa `WaylandServer`, que es el camino certificado en T-006). Por eso el
// binario `portix-wl` marca como no usados los elementos que sí usa el WM y
// viceversa: se silencia dead_code a nivel de módulo en lugar de duplicar el
// servidor, que es lo que mantiene ambos caminos con el mismo protocolo.
#![allow(dead_code)]
// No hay objetos ni superficies fabricadas: cada id procede de una petición
// del cliente y el primer PASS exige copiar un buffer memfd no uniforme.

use alloc::string::String;
use alloc::vec::Vec;
use portix_rt::{Framebuffer, println, yield_now};
use portix_rt::fs::{self, F_SETFL, O_NONBLOCK};
use portix_rt::syscall::{self, IoVec, MsgHdr, PollFd, POLLIN, POLLOUT};

// Submódulos separados de este fichero (T-268); se reexportan enteros.
#[path = "real/client.rs"]
mod client;
#[path = "real/requests.rs"]
mod requests;
#[path = "real/server.rs"]
mod server;
#[path = "real/standalone.rs"]
mod standalone;
pub use server::*;
pub use standalone::*;

const SOCKET_PATH: &[u8] = b"/tmp/wayland-0";
const WL_DISPLAY: u32 = 1;
const MSG_DONTWAIT: i32 = 0x40;
// Keymap US compilada y completamente expandida: no depende de xkb-data en el invitado.
const XKB_KEYMAP: &[u8] = include_bytes!("keymap.xkb");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Display, Registry, Compositor, Subcompositor, Subsurface, Output,
    Region, Shm, Seat, Keyboard, Pointer, XdgWmBase, XdgPositioner,
    Surface, XdgSurface, XdgToplevel, XdgPopup, ShmPool, Buffer, Callback,
    DataDeviceManager, DataDevice, DataSource, DataOffer, Viewporter, Viewport,
    // [T-181] xdg-decoration-unstable-v1.
    DecorationManager, ToplevelDecoration,
}

/// [T-181] zxdg_toplevel_decoration_v1.mode: el WM dibuja la barra y los
/// botones de toda ventana, así que el modo efectivo es siempre el del
/// servidor. Con él, Qt6 no dibuja su propia barra dentro de la del WM. Los
/// clientes que se decoran solos sin negociar (GTK4) son T-182.
const DECORATION_SERVER_SIDE: u32 = 2;

#[derive(Clone, Copy)]
struct Obj { id: u32, kind: Kind }

#[derive(Clone, Copy)]
struct Rect { x: i32, y: i32, width: i32, height: i32 }
struct Region { id: u32, rects: Vec<Rect> }

fn push_rect(rects: &mut Vec<Rect>, x0: i64, y0: i64, x1: i64, y1: i64) {
    if x1 > x0 && y1 > y0 {
        rects.push(Rect { x: x0 as i32, y: y0 as i32,
                          width: (x1 - x0) as i32, height: (y1 - y0) as i32 });
    }
}
fn region_contains(rects: &[Rect], x: usize, y: usize) -> bool {
    let px = x as i64;
    let py = y as i64;
    rects.iter().any(|r| {
        let x0 = r.x as i64;
        let y0 = r.y as i64;
        px >= x0 && py >= y0 && px < x0 + r.width.max(0) as i64 && py < y0 + r.height.max(0) as i64
    })
}

// wl_shm ARGB8888 y Cairo usan color premultiplicado por alfa:
// salida = fuente + destino * (1 - alfa), sin multiplicar la fuente dos veces.
fn composite_pixel(fb: &Framebuffer, x: usize, y: usize, color: u32, alpha: u8) {
    if alpha == 255 { fb.put_pixel(x, y, color); return; }
    if alpha == 0 { return; }
    let dst = fb.get_pixel(x, y);
    let inverse = 255 - alpha as u32;
    let blend = |shift: u32| -> u32 {
        let src = (color >> shift) & 0xff;
        let back = (dst >> shift) & 0xff;
        (src + (back * inverse + 127) / 255).min(255)
    };
    fb.put_pixel(x, y, (blend(16) << 16) | (blend(8) << 8) | blend(0));
}

fn subtract_rect(rects: &mut Vec<Rect>, cut: Rect) {
    let cx0 = cut.x as i64;
    let cy0 = cut.y as i64;
    let cx1 = cx0 + cut.width.max(0) as i64;
    let cy1 = cy0 + cut.height.max(0) as i64;
    let old = core::mem::take(rects);
    for r in old {
        let x0 = r.x as i64;
        let y0 = r.y as i64;
        let x1 = x0 + r.width.max(0) as i64;
        let y1 = y0 + r.height.max(0) as i64;
        let ix0 = x0.max(cx0);
        let iy0 = y0.max(cy0);
        let ix1 = x1.min(cx1);
        let iy1 = y1.min(cy1);
        if ix0 >= ix1 || iy0 >= iy1 {
            rects.push(r);
            continue;
        }
        push_rect(rects, x0, y0, ix0, y1);       // izquierda
        push_rect(rects, ix1, y0, x1, y1);       // derecha
        push_rect(rects, ix0, y0, ix1, iy0);     // superior
        push_rect(rects, ix0, iy1, ix1, y1);     // inferior
    }
}

struct Surface {
    pub(super) id: u32,
    xdg: u32,
    toplevel: u32,
    popup: u32,
    popup_parent_xdg: u32,
    popup_rect: Rect,
    subsurface: u32,
    parent_surface: u32,
    sub_x: i32,
    sub_y: i32,
    pending_buffer: Option<u32>,
    attached_buffer: Option<u32>,
    callbacks: Vec<u32>,
    configured: bool,
    pub(super) title: String,
    app_id: String,
    opaque_region: Vec<Rect>,
    input_region: Option<Vec<Rect>>,
    // [MILESTONE2] wp_viewport: destino (px enteros) y origen (wl_fixed crudo).
    vp_dest: Option<(i32, i32)>,
    vp_src: Option<(i32, i32, i32, i32)>,
    // [T-181] zxdg_toplevel_decoration_v1 de la ventana (0 = sin negociar).
    decoration: u32,
}

struct Positioner {
    pub(super) id: u32,
    width: i32,
    height: i32,
    anchor_x: i32,
    anchor_y: i32,
    offset_x: i32,
    offset_y: i32,
}

struct Pool { id: u32, fd: i32, ptr: usize, size: usize, destroyed: bool }
#[derive(Clone, Copy)]
struct Buffer {
    pub(super) id: u32,
    pool: u32,
    offset: usize,
    width: usize,
    height: usize,
    stride: usize,
    format: u32,
}

struct Args<'a> { data: &'a [u8], pos: usize }
impl<'a> Args<'a> {
    fn u32(&mut self) -> Option<u32> {
        if self.pos + 4 > self.data.len() { return None; }
        let v = u32::from_ne_bytes(self.data[self.pos..self.pos + 4].try_into().ok()?);
        self.pos += 4;
        Some(v)
    }
    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
    fn string(&mut self) -> Option<String> {
        let len = self.u32()? as usize;
        // Wire format: length includes the trailing NUL. 0 = empty string and
        // 0xFFFFFFFF is the NULL sentinel (wl arguments flagged allow-null).
        if len == 0 || len == 0xFFFF_FFFF { return Some(String::new()); }
        if self.pos + len > self.data.len() { return None; }
        let raw = &self.data[self.pos..self.pos + len];
        let text = String::from_utf8_lossy(&raw[..len - 1]).into_owned();
        self.pos += (len + 3) & !3;
        if self.pos > self.data.len() { return None; }
        Some(text)
    }
}

fn put32(out: &mut Vec<u8>, v: u32) { out.extend_from_slice(&v.to_ne_bytes()); }
fn hash_bytes(bytes: &[u8]) -> u32 {
    bytes.iter().fold(2_166_136_261u32, |h, b| (h ^ *b as u32).wrapping_mul(16_777_619))
}
fn header(out: &mut Vec<u8>, id: u32, opcode: u16, size: u16) {
    put32(out, id);
    put32(out, ((size as u32) << 16) | opcode as u32);
}
fn put_string(out: &mut Vec<u8>, text: &str) {
    let len = text.len() + 1;
    put32(out, len as u32);
    out.extend_from_slice(text.as_bytes());
    out.push(0);
    while out.len() & 3 != 0 { out.push(0); }
}
/// [DIAG-TX] Cabeceras de cada mensaje saliente: en el serial se ve
/// exactamente que (id, opcode, tamaño) recibió el cliente justo antes de
/// abortar (caso GDK "Error reading events: Invalid argument").
fn log_txh(fd: i32, bytes: &[u8]) {
    let mut off = 0usize;
    while off + 8 <= bytes.len() {
        let id = u32::from_ne_bytes(bytes[off..off + 4].try_into().unwrap());
        let w = u32::from_ne_bytes(bytes[off + 4..off + 8].try_into().unwrap());
        let op = (w & 0xffff) as u16;
        let sz = (w >> 16) as usize;
        if sz < 8 || off + sz > bytes.len() {
            println!("[TXH] fd={} off={} id={} op={} sz={} INVALIDA", fd, off, id, op, sz);
            break;
        }
        println!("[TXH] fd={} id={} op={} sz={}", fd, id, op, sz);
        off += sz;
    }
}

/// [T-249] Cola de salida por cliente. El bucle del WM no espera nunca a un
/// cliente: cada evento se encola y se escribe lo que quepa en el socket
/// (no bloqueante); el resto sale en las vueltas siguientes. Antes `send_all`
/// esperaba hasta 1 s con poll(POLLOUT) por evento cuando el cliente no leía,
/// y el escritorio se congelaba un segundo con cada movimiento del ratón.
/// 64 KiB son unos 3000 movimientos del puntero: un cliente ocupado unos
/// segundos no se pierde nada; uno parado se desconecta.
const TX_QUEUE_MAX: usize = 64 * 1024;
/// -ENOBUFS: la cola de salida del cliente está llena.
const QUEUE_FULL: i64 = -105;

/// Un mensaje (o tanda) pendiente; `fd` viaja con su primer byte (SCM_RIGHTS)
/// y es propiedad de la cola hasta que se envía.
struct PendingWrite { data: Vec<u8>, written: usize, fd: i32 }

#[repr(C)]
struct OneFdControl {
    len: u64,
    level: i32,
    kind: i32,
    fd: i32,
    pad: u32,
}

/// Un sendmsg no bloqueante de `bytes`, con `fd` (SCM_RIGHTS) si es >= 0. El
/// núcleo duplica el fd en cuanto acepta el primer byte, así que tras un
/// envío parcial el emisor ya puede cerrarlo.
fn send_once(sock: i32, bytes: &[u8], fd: i32) -> i64 {
    let mut iov = [IoVec { iov_base: bytes.as_ptr() as *mut u8, iov_len: bytes.len() }];
    let mut control = OneFdControl {
        len: 20, // CMSG_LEN(sizeof(int)) en x86_64
        level: 1, // SOL_SOCKET
        kind: 1,  // SCM_RIGHTS
        fd,
        pad: 0,
    };
    let mut msg = MsgHdr::default();
    msg.msg_iov = iov.as_mut_ptr() as usize;
    msg.msg_iovlen = 1;
    if fd >= 0 {
        msg.msg_control = (&mut control as *mut OneFdControl) as usize;
        msg.msg_controllen = core::mem::size_of::<OneFdControl>();
    }
    syscall::sys_sendmsg(sock, &msg, MSG_DONTWAIT)
}

/// memfd con la keymap XKB y el evento wl_keyboard.keymap que lo acompaña.
fn keymap_memfd(keyboard: u32) -> Result<(i32, Vec<u8>), i64> {
    let fd = syscall::sys_memfd_create(b"portix-wayland-keymap\0".as_ptr(), 0);
    if fd < 0 { return Err(fd); }
    let fd = fd as i32;
    let size = XKB_KEYMAP.len() + 1; // Wayland exige el NUL dentro del mapa.
    let mut written = 0usize;
    let mut result = Ok(());
    while written < XKB_KEYMAP.len() {
        let n = syscall::sys_write(fd, XKB_KEYMAP[written..].as_ptr(), XKB_KEYMAP.len() - written);
        if n > 0 { written += n as usize; continue; }
        if n == -4 { continue; }
        result = Err(if n < 0 { n } else { -5 });
        break;
    }
    if result.is_ok() {
        let nul = [0u8; 1];
        let n = syscall::sys_write(fd, nul.as_ptr(), 1);
        if n != 1 { result = Err(if n < 0 { n } else { -5 }); }
    }
    if let Err(e) = result { let _ = syscall::sys_close(fd); return Err(e); }
    let mut event = Vec::new();
    // wl_keyboard.keymap(format: uint, fd: fd, size: uint) = 8 + 12 = 20.
    // La palabra del fd (indice SCM_RIGHTS) es OBLIGATORIA en el cuerpo:
    // sin ella el cliente interpretaba `size` como indice de fd, no
    // recibia keymap valido y xkbcommon descartaba TODAS las teclas
    // (GTK4/SDL2/Qt6 no generaban eventos; solo EGL, que usa codigos
    // crudos, reaccionaba).
    header(&mut event, keyboard, 0, 20); // wl_keyboard.keymap(uint, fd, uint)
    put32(&mut event, 1); // WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1
    put32(&mut event, 0); // slot 0 del fd en el SCM_RIGHTS
    put32(&mut event, size as u32);
    println!("[T006-KEYMAP] keyboard={} bytes={} formato=xkb_v1", keyboard, size);
    Ok((fd, event))
}

fn ascii_to_evdev(ch: char) -> Option<(u32, u32)> {
    if !ch.is_ascii() { return None; }
    let mut c = ch as u8;
    // La entrada representa Ctrl+A..Z como ETX..SUB. La máscara XKB usa
    // Shift=1 y Control=4. Conserva los controles con tecla especial previa.
    if (1..=26).contains(&c) && !matches!(c, 8 | 9 | 10 | 13) {
        let (key, _) = ascii_to_evdev((c + b'a' - 1) as char)?;
        return Some((key, 4));
    }
    let mut modifiers = 0u32;
    if c.is_ascii_uppercase() {
        c = c.to_ascii_lowercase();
        modifiers = 1;
    }
    if c.is_ascii_lowercase() {
        const CODES: [u8; 26] = [
            16, 17, 18, 19, 20, 21, 22, 23, 24, 25, // qwertyuiop
            30, 31, 32, 33, 34, 35, 36, 37, 38,    // asdfghjkl
            44, 45, 46, 47, 48, 49, 50,            // zxcvbnm
        ];
        let letters = *b"qwertyuiopasdfghjklzxcvbnm";
        let i = letters.iter().position(|v| *v == c)?;
        return Some((CODES[i] as u32, modifiers));
    }
    if c.is_ascii_digit() {
        let key = if c == b'0' { 11 } else { 2 + c - b'1' };
        return Some((key as u32, 0));
    }
    let (key, punctuation_shift) = match c {
        b'\n' | b'\r' => (28, false), // KEY_ENTER
        8 => (14, false),             // KEY_BACKSPACE
        b'\t' => (15, false),
        27 => (1, false),
        b' ' => (57, false),
        b'`' => (41, false), b'~' => (41, true),
        b'-' => (12, false), b'_' => (12, true),
        b'=' => (13, false), b'+' => (13, true),
        b'[' => (26, false), b'{' => (26, true),
        b']' => (27, false), b'}' => (27, true),
        b'\\' => (43, false), b'|' => (43, true),
        b';' => (39, false), b':' => (39, true),
        b'\'' => (40, false), b'"' => (40, true),
        b',' => (51, false), b'<' => (51, true),
        b'.' => (52, false), b'>' => (52, true),
        b'/' => (53, false), b'?' => (53, true),
        b'!' => (2, true), b'@' => (3, true), b'#' => (4, true),
        b'$' => (5, true), b'%' => (6, true), b'^' => (7, true),
        b'&' => (8, true), b'*' => (9, true), b'(' => (10, true), b')' => (11, true),
        _ => return None,
    };
    Some((key, modifiers | if punctuation_shift { 1 } else { 0 }))
}

fn delete_id(out: &mut Vec<u8>, id: u32) {
    header(out, WL_DISPLAY, 1, 12);
    put32(out, id);
}
fn callback_done(out: &mut Vec<u8>, id: u32, time: u32) {
    header(out, id, 0, 12);
    put32(out, time);
    delete_id(out, id);
}
fn monotonic_ms() -> u32 {
    let mut ts = syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    let _ = syscall::sys_clock_gettime(1, &mut ts);
    (ts.tv_sec as u32).wrapping_mul(1000).wrapping_add((ts.tv_nsec / 1_000_000) as u32)
}

// [MILESTONE2] Estado del portapapeles compartido por TODOS los clientes de este
// compositor (el WM es un unico proceso: clientes distintos, un solo ClipSel).
// El dueno ofrece tipos MIME con wl_data_source.offer; el cliente enfocado
// recibe wl_data_device.data_offer+selection y puede pedir el contenido con
// wl_data_offer.receive(mime, fd); el compositor reenvia el fd al dueno con
// wl_data_source.send. Los ids de oferta son >= 0xff000000 (nunca delete_id).
struct ClipSel {
    owner_fd: i32,
    source: u32,
    mimes: Vec<String>,
    offers: Vec<(u32, i32, u32)>, // (offer_id, fd del destino, source del dueno)
    focused: Vec<i32>,
    reenvios: Vec<(i32, u32, String, i32)>, // (fd dueno, source, mime, fd a entregar)
    cancel_pend: Vec<(i32, u32)>, // (fd dueno, source) -> wl_data_source.cancelled
}
static mut CLIP: Option<ClipSel> = None;
fn clip() -> &'static mut ClipSel {
    unsafe {
        if CLIP.is_none() {
            CLIP = Some(ClipSel { owner_fd: -1, source: 0, mimes: Vec::new(),
                                  offers: Vec::new(), focused: Vec::new(), reenvios: Vec::new(),
                                  cancel_pend: Vec::new() });
        }
        CLIP.as_mut().unwrap()
    }
}

struct Client {
    fd: i32,
    rx: Vec<u8>,
    fds: Vec<i32>,
    objects: Vec<Obj>,
    surfaces: Vec<Surface>,
    positioners: Vec<Positioner>,
    regions: Vec<Region>,
    pools: Vec<Pool>,
    buffers: Vec<Buffer>,
    keyboard: u32,
    pointer: u32,
    pointer_inside: bool,
    pointer_down: bool,
    pointer_x: i32,
    pointer_y: i32,
    buttons_sent: u32,
    focus_surface: u32,
    focused: bool,
    keys_sent: u32,
    serial: u32,
    frames: u64,
    valid_frames: u64,
    last_frame_hash: u32,
    // (secuencia de tecla, frame y hash previos): acota la evidencia de un
    // commit visualmente distinto posterior a una entrada, sin seriar todos.
    input_frame_baseline: Option<(u32, u64, u32)>,
    button_frame_baseline: Option<(u32, u64, u32)>,
    once: bool,
    done: bool,
    failed: bool,
    // [MILESTONE2] Portapapeles entre procesos (ver ClipSel global).
    viewports: Vec<(u32, u32)>,
    data_device: u32,
    data_sources: Vec<(u32, Vec<String>)>,
    next_offer: u32,
    // [T-249] Cola de salida acotada (ver TX_QUEUE_MAX).
    tx: alloc::collections::VecDeque<PendingWrite>,
    tx_bytes: usize,
    overflowed: bool,
}

