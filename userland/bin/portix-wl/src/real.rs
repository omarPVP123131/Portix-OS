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
const DECORACION_SERVIDOR: u32 = 2;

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
    id: u32,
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
    title: String,
    app_id: String,
    opaque_region: Vec<Rect>,
    input_region: Option<Vec<Rect>>,
    // [HITO2] wp_viewport: destino (px enteros) y origen (wl_fixed crudo).
    vp_dest: Option<(i32, i32)>,
    vp_src: Option<(i32, i32, i32, i32)>,
    // [T-181] zxdg_toplevel_decoration_v1 de la ventana (0 = sin negociar).
    decoration: u32,
}

struct Positioner {
    id: u32,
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
    id: u32,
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
const COLA_SALIDA_MAX: usize = 64 * 1024;
/// -ENOBUFS: la cola de salida del cliente está llena.
const COLA_LLENA: i64 = -105;

/// Un mensaje (o tanda) pendiente; `fd` viaja con su primer byte (SCM_RIGHTS)
/// y es propiedad de la cola hasta que se envía.
struct Pendiente { datos: Vec<u8>, hecho: usize, fd: i32 }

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

// [HITO2] Estado del portapapeles compartido por TODOS los clientes de este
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
    enfocados: Vec<i32>,
    reenvios: Vec<(i32, u32, String, i32)>, // (fd dueno, source, mime, fd a entregar)
    cancel_pend: Vec<(i32, u32)>, // (fd dueno, source) -> wl_data_source.cancelled
}
static mut CLIP: Option<ClipSel> = None;
fn clip() -> &'static mut ClipSel {
    unsafe {
        if CLIP.is_none() {
            CLIP = Some(ClipSel { owner_fd: -1, source: 0, mimes: Vec::new(),
                                  offers: Vec::new(), enfocados: Vec::new(), reenvios: Vec::new(),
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
    // [HITO2] Portapapeles entre procesos (ver ClipSel global).
    viewports: Vec<(u32, u32)>,
    data_device: u32,
    data_sources: Vec<(u32, Vec<String>)>,
    next_offer: u32,
    // [T-249] Cola de salida acotada (ver COLA_SALIDA_MAX).
    tx: alloc::collections::VecDeque<Pendiente>,
    tx_bytes: usize,
    desbordado: bool,
}

impl Client {
    fn new(fd: i32, once: bool) -> Self {
        Self {
            fd, rx: Vec::new(), fds: Vec::new(),
            objects: alloc::vec![Obj { id: WL_DISPLAY, kind: Kind::Display }],
            surfaces: Vec::new(), positioners: Vec::new(), regions: Vec::new(),
            pools: Vec::new(), buffers: Vec::new(),
            keyboard: 0, pointer: 0, pointer_inside: false,
            pointer_down: false, pointer_x: i32::MIN, pointer_y: i32::MIN, buttons_sent: 0,
            focus_surface: 0, focused: false, keys_sent: 0,
            serial: 100, frames: 0, valid_frames: 0,
            last_frame_hash: 0, input_frame_baseline: None, button_frame_baseline: None, once,
            done: false, failed: false,
            // WL_SERVER_ID_START=0xff000000: el mapa del cliente inserta el
            // primer id de servidor en el índice 0; empezar en 0xff000001
            // (índice 1 con count=0) hacía fallar wl_map_insert_at con EINVAL
            // silencioso → create_proxies → GDK "Error reading events".
            viewports: Vec::new(), data_device: 0, data_sources: Vec::new(), next_offer: 0xff000000,
            tx: alloc::collections::VecDeque::new(), tx_bytes: 0, desbordado: false,
        }
    }

    fn gc_pools(&mut self) {
        let buffers = &self.buffers;
        self.pools.retain(|p| {
            if p.destroyed && !buffers.iter().any(|b| b.pool == p.id) {
                let _ = syscall::sys_munmap(p.ptr, p.size);
                if p.fd >= 0 { let _ = syscall::sys_close(p.fd); }
                false
            } else {
                true
            }
        });
    }

    fn cleanup(&mut self) {
        for p in self.pools.drain(..) {
            let _ = syscall::sys_munmap(p.ptr, p.size);
            if p.fd >= 0 { let _ = syscall::sys_close(p.fd); }
        }
        for fd in self.fds.drain(..) {
            if fd >= 0 { let _ = syscall::sys_close(fd); }
        }
        for p in self.tx.drain(..) {
            if p.fd >= 0 { let _ = syscall::sys_close(p.fd); }
        }
        self.tx_bytes = 0;
    }

    /// [T-249] Encola `bytes` y escribe lo que quepa. Nunca espera: si la
    /// cola pasaría de COLA_SALIDA_MAX, el cliente queda marcado como
    /// desbordado, se devuelve COLA_LLENA y quien lo atiende lo desconecta.
    fn encolar(&mut self, bytes: &[u8]) -> Result<(), i64> {
        self.encolar_fd(bytes, -1)
    }

    /// Como `encolar`, con un descriptor que viaja con el primer byte. La
    /// cola se queda con `fd` (lo cierra al enviarlo o al descartarlo).
    fn encolar_fd(&mut self, bytes: &[u8], fd: i32) -> Result<(), i64> {
        log_txh(self.fd, bytes);
        if self.desbordado || self.tx_bytes + bytes.len() > COLA_SALIDA_MAX {
            if !self.desbordado {
                println!("[T249-COLA-LLENA] fd={} pendientes={} nuevos={} limite={}",
                         self.fd, self.tx_bytes, bytes.len(), COLA_SALIDA_MAX);
            }
            self.desbordado = true;
            if fd >= 0 { let _ = syscall::sys_close(fd); }
            return Err(COLA_LLENA);
        }
        self.tx_bytes += bytes.len();
        self.tx.push_back(Pendiente { datos: bytes.to_vec(), hecho: 0, fd });
        self.vaciar()
    }

    /// Escribe lo encolado hasta que el socket no admita más (EAGAIN). Un
    /// error del socket (el cliente cerró) se devuelve tal cual.
    fn vaciar(&mut self) -> Result<(), i64> {
        while let Some(p) = self.tx.front_mut() {
            let n = send_once(self.fd, &p.datos[p.hecho..], p.fd);
            if n > 0 {
                let n = n as usize;
                p.hecho += n;
                self.tx_bytes -= n;
                if p.fd >= 0 { let _ = syscall::sys_close(p.fd); p.fd = -1; }
                if p.hecho >= p.datos.len() { self.tx.pop_front(); }
                continue;
            }
            if n == -4 { continue; }
            if n == -11 || n == 0 { return Ok(()); }
            return Err(n);
        }
        Ok(())
    }

    fn pendiente(&self) -> bool { !self.tx.is_empty() }

    fn kind(&self, id: u32) -> Option<Kind> {
        self.objects.iter().find(|o| o.id == id).map(|o| o.kind)
    }
    fn add(&mut self, id: u32, kind: Kind) {
        if id == 0 || self.kind(id).is_some() { self.failed = true; return; }
        self.objects.push(Obj { id, kind });
    }
    fn remove(&mut self, id: u32) { self.objects.retain(|o| o.id != id); }

    fn globals(&self, registry: u32) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, interface, version) in [
            (1u32, "wl_compositor", 4u32),
            (2, "wl_shm", 1),
            (3, "wl_seat", 7),
            (4, "xdg_wm_base", 2),
            (5, "wl_data_device_manager", 3),
            (6, "wl_subcompositor", 1),
            (7, "wl_output", 3),
            (8, "wp_viewporter", 1),
            (9, "zxdg_decoration_manager_v1", 1),
        ] {
            let mut event = Vec::new();
            put32(&mut event, name);
            put_string(&mut event, interface);
            put32(&mut event, version);
            header(&mut out, registry, 0, (8 + event.len()) as u16);
            out.extend_from_slice(&event);
        }
        out
    }

    fn bind(&mut self, args: &mut Args<'_>, fb: &Framebuffer) -> Option<Vec<u8>> {
        let _name = args.u32()?;
        let interface = args.string()?;
        let version = args.u32()?;
        let id = args.u32()?;
        let kind = match interface.as_str() {
            "wl_compositor" => Kind::Compositor,
            "wl_subcompositor" => Kind::Subcompositor,
            "wl_output" => Kind::Output,
            "wl_shm" => Kind::Shm,
            "wl_seat" => Kind::Seat,
            "xdg_wm_base" => Kind::XdgWmBase,
            "wl_data_device_manager" => Kind::DataDeviceManager,
            "wp_viewporter" => Kind::Viewporter,
            "zxdg_decoration_manager_v1" => Kind::DecorationManager,
            _ => { self.failed = true; return None; }
        };
        self.add(id, kind);
        let mut out = Vec::new();
        match kind {
            Kind::Shm => {
                // wl_shm.format: ARGB8888=0, XRGB8888=1.
                for format in [0u32, 1] {
                    header(&mut out, id, 0, 12);
                    put32(&mut out, format);
                }
            }
            Kind::Seat => {
                // WL_SEAT_CAPABILITY_POINTER | WL_SEAT_CAPABILITY_KEYBOARD.
                header(&mut out, id, 0, 12);
                put32(&mut out, 3);
            }
            Kind::DataDeviceManager => {
                // [HITO2] wl_data_device_manager v3: sin eventos al enlazar.
            }
            Kind::XdgWmBase => {
                // [HITO2] xdg_wm_base v2-v6 negociado por el cliente (Qt6 pide v6):
                // solo cambia la version aceptada; el wire de v2 es compatible
                // con get_xdg_surface/create_positioner ya implementados.
            }
            Kind::Output => {
                // wl_output.geometry(x, y, phys_w, phys_h, subpixel, make, model, transform)
                let mut geom = Vec::new();
                put32(&mut geom, 0);
                put32(&mut geom, 0);
                put32(&mut geom, 270);
                put32(&mut geom, 203);
                put32(&mut geom, 0);
                put_string(&mut geom, "Portix");
                put_string(&mut geom, "VBE-LFB");
                put32(&mut geom, 0);
                header(&mut out, id, 0, (8 + geom.len()) as u16);
                out.extend_from_slice(&geom);
                // wl_output.mode(flags=CURRENT|PREFERRED=3, width, height, refresh=60000)
                header(&mut out, id, 1, 24);
                put32(&mut out, 3);
                put32(&mut out, fb.width as u32);
                put32(&mut out, fb.height as u32);
                put32(&mut out, 60_000);
                if version >= 2 {
                    // wl_output.scale(1) y wl_output.done()
                    header(&mut out, id, 3, 12);
                    put32(&mut out, 1);
                    header(&mut out, id, 2, 8);
                }
            }
            _ => {}
        }
        println!("[T006-BIND] interfaz={} id={}", interface, id);
        Some(out)
    }

    fn surface_index(&self, id: u32) -> Option<usize> {
        self.surfaces.iter().position(|s| s.id == id)
    }

    /// Complete a skipped frame: release the replaced buffer if any, exactly
    /// like the tail of `render`, so buffer pools never stall.
    fn solo_liberar(&self, previous: Option<u32>, buffer_id: u32) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        if let Some(prev) = previous {
            if prev != buffer_id && self.kind(prev).is_some() {
                header(&mut out, prev, 0, 8); // wl_buffer.release
            }
        }
        Some(out)
    }

    fn configure(&mut self, surface_id: u32) -> Option<Vec<u8>> {
        let i = self.surface_index(surface_id)?;
        let (xdg, toplevel, decoration) = {
            let s = &mut self.surfaces[i];
            if s.configured || s.xdg == 0 || s.toplevel == 0 { return None; }
            s.configured = true;
            (s.xdg, s.toplevel, s.decoration)
        };
        self.serial = self.serial.wrapping_add(1);
        let serial = self.serial;
        let mut out = Vec::new();
        // xdg_toplevel.configure(width=250,height=250,states=[])
        header(&mut out, toplevel, 0, 20);
        put32(&mut out, 250);
        put32(&mut out, 250);
        put32(&mut out, 0);
        // [T-181] zxdg_toplevel_decoration_v1.configure(mode) va en la misma
        // secuencia, antes del xdg_surface.configure que la confirma.
        if decoration != 0 {
            header(&mut out, decoration, 0, 12);
            put32(&mut out, DECORACION_SERVIDOR);
        }
        // xdg_surface.configure(serial)
        header(&mut out, xdg, 0, 12);
        put32(&mut out, serial);
        println!("[T006-CONFIGURE] surface={} serial={} 250x250", surface_id, serial);
        Some(out)
    }

    /// [T-181] Respuesta a get_toplevel_decoration, set_mode y unset_mode.
    /// Antes del primer configure no se manda nada: `configure` incluye el
    /// modo. Después, decoration.configure(server_side) y un xdg_surface.
    /// configure nuevo que el cliente confirma con ack_configure.
    fn configurar_decoracion(&mut self, decoration: u32, pedido: u32) -> Option<Vec<u8>> {
        let i = self.surfaces.iter().position(|s| s.decoration == decoration)?;
        let (configured, xdg, toplevel) = {
            let s = &self.surfaces[i];
            (s.configured, s.xdg, s.toplevel)
        };
        println!("[T181-DECO] toplevel={} pedido={} modo=server_side", toplevel, pedido);
        let mut out = Vec::new();
        if !configured || xdg == 0 { return Some(out); }
        self.serial = self.serial.wrapping_add(1);
        header(&mut out, decoration, 0, 12);
        put32(&mut out, DECORACION_SERVIDOR);
        header(&mut out, xdg, 0, 12);
        put32(&mut out, self.serial);
        Some(out)
    }

    fn render(&mut self, surface_id: u32, fb: &Framebuffer, draw: bool) -> Option<Vec<u8>> {
        let (buffer_id, previous_buffer, callbacks, title, app_id, opaque_region) = {
            let i = self.surface_index(surface_id)?;
            let s = &mut self.surfaces[i];
            // State-only commits (before the first configure, or with no buffer
            // attached or pending) are legal Wayland traffic — GTK4 emits one
            // on every internal state change. Complete their frame callbacks
            // and keep the connection; treating them as parse errors (None)
            // tore the client down with -22.
            if !s.configured || (s.attached_buffer.is_none() && s.pending_buffer.is_none()) {
                let cbs = core::mem::take(&mut s.callbacks);
                let now = monotonic_ms();
                let mut out = Vec::new();
                for cb in cbs { callback_done(&mut out, cb, now); self.remove(cb); }
                return Some(out);
            }
            let previous = s.attached_buffer;
            if s.pending_buffer.is_some() { s.attached_buffer = s.pending_buffer.take(); }
            let attached = s.attached_buffer;
            (attached.unwrap(), previous, core::mem::take(&mut s.callbacks), s.title.clone(),
             s.app_id.clone(), s.opaque_region.clone())
        };
        let b = match self.buffers.iter().find(|b| b.id == buffer_id) {
            Some(b) => *b,
            // wl_buffer.destroy after attach is legal; skip the frame but keep
            // the client alive and release the previous buffer as usual.
            None => return self.solo_liberar(previous_buffer, buffer_id),
        };
        let pool = match self.pools.iter().find(|p| p.id == b.pool) {
            Some(p) => p,
            None => return self.solo_liberar(previous_buffer, buffer_id),
        };
        if b.width == 0 || b.height == 0 || b.stride < b.width * 4 || (b.format != 0 && b.format != 1) {
            self.failed = true;
            return None;
        }
        let needed = match b.offset.checked_add((b.height - 1) * b.stride + b.width * 4) {
            Some(n) => n,
            None => { self.failed = true; return None; }
        };
        if needed > pool.size { self.failed = true; return None; }

        let x0 = fb.width.saturating_sub(b.width) / 2;
        let y0 = fb.height.saturating_sub(b.height) / 2;
        let mut hash = 2_166_136_261u32;
        let mut nonuniform = false;
        let first = unsafe { *(pool.ptr as *const u8).add(b.offset) };
        for y in 0..b.height {
            for x in 0..b.width {
                let p = unsafe { (pool.ptr as *const u8).add(b.offset + y * b.stride + x * 4) };
                let (blue, green, red) = unsafe { (*p, *p.add(1), *p.add(2)) };
                if blue != first { nonuniform = true; }
                hash ^= blue as u32;
                hash = hash.wrapping_mul(16_777_619);
                let color = ((red as u32) << 16) | ((green as u32) << 8) | blue as u32;
                if draw {
                    let alpha = if b.format == 1 || region_contains(&opaque_region, x, y) {
                        255
                    } else {
                        unsafe { *p.add(3) }
                    };
                    composite_pixel(fb, x0 + x, y0 + y, color, alpha);
                }
            }
        }
        if draw { fb.draw_rect(x0.saturating_sub(2), y0.saturating_sub(2), b.width + 4, b.height + 4, 0x00ffcc66); }
        self.frames += 1;
        let input_frame = match self.input_frame_baseline {
            Some((key_seq, frame_seq, previous_hash))
                if self.frames > frame_seq && hash != previous_hash && nonuniform =>
            {
                self.input_frame_baseline = None;
                Some((key_seq, previous_hash))
            }
            _ => None,
        };
        let button_frame = match self.button_frame_baseline {
            Some((btn_seq, frame_seq, previous_hash))
                if self.frames > frame_seq && hash != previous_hash && nonuniform =>
            {
                self.button_frame_baseline = None;
                Some((btn_seq, previous_hash))
            }
            _ => None,
        };
        self.last_frame_hash = hash;
        let mut out = Vec::new();
        if draw {
            // El corte --once ya copió el contenido y no volverá a leerlo.
            header(&mut out, buffer_id, 0, 8); // wl_buffer.release
        } else if let Some(previous) = previous_buffer {
            // En el WM el buffer actual sigue presentándose en cada repintado.
            // Sólo se libera el anterior después de instalar su sustituto.
            if previous != buffer_id && self.kind(previous).is_some() {
                header(&mut out, previous, 0, 8);
            }
        }
        let now = monotonic_ms();
        for cb in callbacks {
            callback_done(&mut out, cb, now);
            self.remove(cb);
        }
        if self.frames <= 4 {
            println!("[T006-FRAME] seq={} surface={} buffer={} {}x{} formato={} hash={} no_uniforme={}",
                     self.frames, surface_id, buffer_id, b.width, b.height, b.format, hash, nonuniform);
        }
        if let Some((key_seq, previous_hash)) = input_frame {
            println!("[T006-INPUT-FRAME] tecla={} frame={} hash={} hash_anterior={} no_uniforme=true",
                     key_seq, self.frames, hash, previous_hash);
        }
        if let Some((btn_seq, previous_hash)) = button_frame {
            println!("[T006-BUTTON-FRAME] boton={} frame={} hash={} hash_anterior={} no_uniforme=true",
                     btn_seq, self.frames, hash, previous_hash);
        }
        if nonuniform {
            self.valid_frames += 1;
            if self.valid_frames == 1 {
                println!("[T006-WINDOW] app_id={} titulo={} framebuffer={}x{}",
                         app_id, title, b.width, b.height);
            }
            if self.once { self.done = true; }
        } else if self.frames <= 4 {
            // [T-226] Un frame de un solo color es legítimo (DOOM y SDL2 empiezan en negro): se
            // compone y se libera como cualquier otro, pero todavía no cuenta como ventana real
            // (valid_frames, [T006-WINDOW], foco y puntero esperan al primer frame no uniforme).
            // Antes cortaba al cliente con rc=-22 y moría por SIGPIPE (run 49642763329).
            println!("[T006-UNIFORME] frame={} de un solo color: se compone; la ventana espera a uno no uniforme",
                     self.frames);
        }
        Some(out)
    }

    fn next_serial(&mut self) -> u32 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }

    fn push_modifiers(&mut self, out: &mut Vec<u8>, depressed: u32) {
        let serial = self.next_serial();
        header(out, self.keyboard, 4, 28); // wl_keyboard.modifiers
        put32(out, serial);
        put32(out, depressed);
        put32(out, 0); // latched
        put32(out, 0); // locked
        put32(out, 0); // group
    }

    // [HITO2] Entrega la seleccion vigente a ESTE cliente si esta enfocado:
    // data_offer + offer(mime)* + selection en su wl_data_device.
    fn entregar_seleccion(&mut self) -> Result<bool, i64> {
        if self.data_device == 0 { return Ok(false); }
        let (owner, source, mimes) = {
            let c = clip();
            (c.owner_fd, c.source, c.mimes.clone())
        };
        if owner < 0 || owner == self.fd || mimes.is_empty() { return Ok(false); }
        let offer = self.next_offer;
        self.next_offer = self.next_offer.wrapping_add(1);
        self.add(offer, Kind::DataOffer);
        clip().offers.push((offer, self.fd, source));
        let mut out = Vec::new();
        // wl_data_device.data_offer(new_id): cabecera + new_id.
        header(&mut out, self.data_device, 0, 12);
        put32(&mut out, offer);
        for mime in &mimes {
            // wl_data_offer.offer(mime)
            let mut ev = Vec::new();
            put_string(&mut ev, mime);
            header(&mut out, offer, 0, (8 + ev.len()) as u16);
            out.extend_from_slice(&ev);
        }
        // wl_data_device.selection(offer)
        header(&mut out, self.data_device, 5, 12);
        put32(&mut out, offer);
        println!("[WL-CLIPBOARD] seleccion->fd={} device={} offer={} mimes={}", self.fd, self.data_device, offer, mimes.len());
        println!("[CLIP-TX] fd={} bytes={} hash={}", self.fd, out.len(), hash_bytes(&out));
        self.encolar(&out)?;
        Ok(true)
    }

    fn set_focus(&mut self, active: bool) -> Result<bool, i64> {
        if !active {
            if !self.focused || self.keyboard == 0 { return Ok(false); }
            let serial = self.next_serial();
            let mut out = Vec::new();
            header(&mut out, self.keyboard, 2, 16); // wl_keyboard.leave
            put32(&mut out, serial);
            put32(&mut out, self.focus_surface);
            self.focused = false;
            clip().enfocados.retain(|f| *f != self.fd);
            println!("[T006-FOCUS] enter=0 surface={}", self.focus_surface);
            self.encolar(&out)?;
            return Ok(true);
        }
        if self.focused || self.keyboard == 0 || self.valid_frames == 0 { return Ok(false); }
        let surface = match self.surfaces.iter().find(|s| s.xdg != 0 && s.attached_buffer.is_some()) {
            Some(s) => s.id,
            None => return Ok(false),
        };
        let serial = self.next_serial();
        let mut out = Vec::new();
        header(&mut out, self.keyboard, 1, 20); // wl_keyboard.enter
        put32(&mut out, serial);
        put32(&mut out, surface);
        put32(&mut out, 0); // wl_array keys.length: no hay teclas retenidas
        self.push_modifiers(&mut out, 0);
            self.focus_surface = surface;
            self.focused = true;
            println!("[T006-FOCUS] enter=1 fd={} surface={} keyboard={}", self.fd, surface, self.keyboard);
        { let c = clip(); if !c.enfocados.contains(&self.fd) { c.enfocados.push(self.fd); } }
        self.encolar(&out)?;
        let _ = self.entregar_seleccion()?;
        Ok(true)
    }

    fn push_key(&mut self, out: &mut Vec<u8>, time: u32, key: u32, state: u32) {
        let serial = self.next_serial();
        header(out, self.keyboard, 3, 24); // wl_keyboard.key
        put32(out, serial);
        put32(out, time);
        put32(out, key); // código evdev; XKB usa key + 8 internamente
        put32(out, state);
    }

    fn key_char(&mut self, ch: char) -> Result<bool, i64> {
        if !self.focused || self.keyboard == 0 {
            println!("[T006-KEY-DROP] fd={} ascii={} focused={}", self.fd, ch as u32, self.focused);
            return Ok(false);
        }
        let (key, modifiers) = match ascii_to_evdev(ch) {
            Some(v) => v,
            None => return Ok(false),
        };
        let now = monotonic_ms();
        let mut out = Vec::new();
        if modifiers & 1 != 0 { self.push_key(&mut out, now, 42, 1); } // KEY_LEFTSHIFT
        if modifiers & 4 != 0 { self.push_key(&mut out, now, 29, 1); } // KEY_LEFTCTRL
        if modifiers != 0 { self.push_modifiers(&mut out, modifiers); }
        self.push_key(&mut out, now, key, 1);
        self.push_key(&mut out, now, key, 0);
        if modifiers & 4 != 0 { self.push_key(&mut out, now, 29, 0); }
        if modifiers & 1 != 0 { self.push_key(&mut out, now, 42, 0); }
        if modifiers != 0 { self.push_modifiers(&mut out, 0); }
        // [T-249] El estado se actualiza antes de encolar: si la cola se
        // llena, el cliente se desconecta, pero nada se reenvía.
        self.keys_sent = self.keys_sent.wrapping_add(1);
        self.input_frame_baseline = Some((self.keys_sent, self.frames, self.last_frame_hash));
        println!("[T006-KEY] fd={} ascii={} key={} modificadores={} secuencia={}", self.fd, ch as u32, key, modifiers, self.keys_sent);
        self.encolar(&out)?;
        Ok(true)
    }

    fn pointer_input(&mut self, mx: i32, my: i32, x0: i32, y0: i32,
                     left: bool, enabled: bool) -> Result<bool, i64> {
        if self.pointer == 0 || self.valid_frames == 0 { return Ok(false); }
        let lx = mx - x0;
        let ly = my - y0;
        let (surface, in_region) = match self.surfaces.iter()
                .find(|s| s.xdg != 0 && s.attached_buffer.is_some()) {
            Some(s) => {
                let buffer = s.attached_buffer.unwrap();
                let b = match self.buffers.iter().find(|b| b.id == buffer) {
                    Some(b) => b,
                    None => return Ok(false),
                };
                let in_buffer = lx >= 0 && ly >= 0 && lx < b.width as i32 && ly < b.height as i32;
                let hit = match s.input_region.as_ref() {
                    Some(rects) => in_buffer && region_contains(rects, lx as usize, ly as usize),
                    None => in_buffer,
                };
                (s.id, hit)
            }
            None => return Ok(false),
        };
        let inside = enabled && in_region;
        let was_inside = self.pointer_inside;
        let was_down = self.pointer_down;
        let moved = lx != self.pointer_x || ly != self.pointer_y;
        if !inside && !was_inside && !was_down {
            self.pointer_x = lx;
            self.pointer_y = ly;
            return Ok(false);
        }

        let now = monotonic_ms();
        let mut out = Vec::new();
        let mut focus = was_inside;
        if !inside && was_inside && !was_down {
            let serial = self.next_serial();
            header(&mut out, self.pointer, 1, 16); // wl_pointer.leave
            put32(&mut out, serial);
            put32(&mut out, surface);
            focus = false;
            println!("[T006-POINTER] enter=0 surface={}", surface);
        }
        if inside && !was_inside {
            let serial = self.next_serial();
            // wl_pointer.enter(serial, surface, surface_x: fixed, surface_y: fixed)
            // — firma "uoff", 24 bytes (wayland.xml). NO es un wl_array:
            // mandarlo con 20 B provocaba "message too short, object (N),
            // message enter(uoff)" → EINVAL → GDK "Error reading events".
            header(&mut out, self.pointer, 0, 24); // wl_pointer.enter
            put32(&mut out, serial);
            put32(&mut out, surface);
            put32(&mut out, (lx * 256) as u32);
            put32(&mut out, (ly * 256) as u32);
            focus = true;
            println!("[T006-POINTER] enter=1 surface={} x={} y={}", surface, lx, ly);
        }
        if focus && moved && (inside || was_down) {
            header(&mut out, self.pointer, 2, 20); // wl_pointer.motion
            put32(&mut out, now);
            put32(&mut out, (lx * 256) as u32);
            put32(&mut out, (ly * 256) as u32);
        }
        if left != was_down && ((left && inside) || (!left && was_down)) {
            let serial = self.next_serial();
            let state = if left { 1u32 } else { 0u32 };
            header(&mut out, self.pointer, 3, 24); // wl_pointer.button
            put32(&mut out, serial);
            put32(&mut out, now);
            put32(&mut out, 0x110); // BTN_LEFT
            put32(&mut out, state);
            self.buttons_sent = self.buttons_sent.wrapping_add(1);
            self.button_frame_baseline = Some((self.buttons_sent, self.frames, self.last_frame_hash));
            println!("[T006-BUTTON] state={} x={} y={} secuencia={}", state, lx, ly, self.buttons_sent);
        }
        if !inside && was_inside && was_down && !left {
            let serial = self.next_serial();
            header(&mut out, self.pointer, 1, 16);
            put32(&mut out, serial);
            put32(&mut out, surface);
            focus = false;
            println!("[T006-POINTER] enter=0 surface={}", surface);
        }
        // [T-249] Primero el estado y después el envío: antes un fallo de
        // send_all dejaba pointer_inside sin tocar y la vuelta siguiente
        // repetía el mismo wl_pointer.leave para siempre.
        self.pointer_inside = focus;
        self.pointer_down = left && (inside || was_down);
        self.pointer_x = lx;
        self.pointer_y = ly;
        if !out.is_empty() { self.encolar(&out)?; }
        Ok(inside || was_down)
    }

    fn configure_popup(&mut self, surface_id: u32) -> Option<Vec<u8>> {
        let i = self.surface_index(surface_id)?;
        let (xdg, popup, rect) = {
            let s = &mut self.surfaces[i];
            if s.configured || s.xdg == 0 || s.popup == 0 { return None; }
            s.configured = true;
            (s.xdg, s.popup, s.popup_rect)
        };
        self.serial = self.serial.wrapping_add(1);
        let serial = self.serial;
        let mut out = Vec::new();
        // xdg_popup.configure(x, y, width, height)
        header(&mut out, popup, 0, 24);
        put32(&mut out, rect.x as u32);
        put32(&mut out, rect.y as u32);
        put32(&mut out, rect.width.max(1) as u32);
        put32(&mut out, rect.height.max(1) as u32);
        // xdg_surface.configure(serial)
        header(&mut out, xdg, 0, 12);
        put32(&mut out, serial);
        println!("[T006-POPUP-CONFIGURE] surface={} serial={} {}x{}@({},{})",
                 surface_id, serial, rect.width, rect.height, rect.x, rect.y);
        Some(out)
    }

    fn commit_overlay(&mut self, surface_id: u32, draw: bool) -> Option<Vec<u8>> {
        let i = self.surface_index(surface_id)?;
        let previous = self.surfaces[i].attached_buffer;
        if self.surfaces[i].pending_buffer.is_some() {
            self.surfaces[i].attached_buffer = self.surfaces[i].pending_buffer.take();
        }
        let attached = self.surfaces[i].attached_buffer;
        // Contabilizar frames de SUBSUPERFICIES/popup (GTK4 con GSK-GL compone
        // en una subsuperficie). Sin esto valid_frames se quedaba en 0: el
        // slot no anunciaba ventana ([WM-SLOT]/[T006-WM-PASS] no aparecian),
        // el puntero quedaba bloqueado y las sondas no podian certificar la
        // fase 8 pese a que la ventana SI se componia.
        if attached.is_some() {
            self.frames += 1;
            self.valid_frames += 1;
            if self.frames <= 4 {
                println!("[T006-FRAME] seq={} via=sub surface={} buffer={}",
                         self.frames, surface_id, attached.unwrap_or(0));
            }
        }
        let callbacks = core::mem::take(&mut self.surfaces[i].callbacks);
        let mut out = Vec::new();
        if draw {
            if let Some(buffer) = attached {
                if self.kind(buffer).is_some() { header(&mut out, buffer, 0, 8); }
            }
        } else if let Some(prev) = previous {
            if Some(prev) != attached && self.kind(prev).is_some() {
                header(&mut out, prev, 0, 8);
            }
        }
        let now = monotonic_ms();
        for cb in callbacks {
            callback_done(&mut out, cb, now);
            self.remove(cb);
        }
        Some(out)
    }

    fn commit_plain(&mut self, surface_id: u32) -> Option<Vec<u8>> {
        // Una superficie sin rol xdg ni subsuperficie es superficie de cursor o auxiliar.
        let i = self.surface_index(surface_id)?;
        if self.surfaces[i].xdg != 0 || self.surfaces[i].parent_surface != 0 { return None; }
        let previous = self.surfaces[i].attached_buffer.take();
        let pending = self.surfaces[i].pending_buffer.take();
        let callbacks = core::mem::take(&mut self.surfaces[i].callbacks);
        let mut out = Vec::new();
        if let Some(buffer) = previous {
            if self.kind(buffer).is_some() { header(&mut out, buffer, 0, 8); }
        }
        if let Some(buffer) = pending {
            if Some(buffer) != previous && self.kind(buffer).is_some() {
                header(&mut out, buffer, 0, 8);
            }
        }
        let now = monotonic_ms();
        for cb in callbacks {
            callback_done(&mut out, cb, now);
            self.remove(cb);
        }
        Some(out)
    }

    fn request(&mut self, id: u32, opcode: u16, data: &[u8], fb: &Framebuffer, draw: bool) -> Option<Vec<u8>> {
        let kind = self.kind(id)?;
        let mut a = Args { data, pos: 0 };
        match (kind, opcode) {
            (Kind::Display, 0) => { // sync(new callback)
                let cb = a.u32()?;
                self.add(cb, Kind::Callback);
                let mut out = Vec::new();
                callback_done(&mut out, cb, monotonic_ms());
                self.remove(cb);
                Some(out)
            }
            (Kind::Display, 1) => { // get_registry
                let registry = a.u32()?;
                self.add(registry, Kind::Registry);
                Some(self.globals(registry))
            }
            (Kind::Registry, 0) => self.bind(&mut a, fb),
            (Kind::Output, 0) => { self.remove(id); Some(Vec::new()) } // release
            (Kind::Subcompositor, 0) => { self.remove(id); Some(Vec::new()) } // destroy
            (Kind::Subcompositor, 1) => { // get_subsurface(new id, surface, parent)
                let sub = a.u32()?;
                let sid = a.u32()?;
                let parent = a.u32()?;
                if sid == parent || self.surface_index(parent).is_none() {
                    self.failed = true;
                    return None;
                }
                let si = self.surface_index(sid)?;
                self.add(sub, Kind::Subsurface);
                self.surfaces[si].subsurface = sub;
                self.surfaces[si].parent_surface = parent;
                Some(Vec::new())
            }
            (Kind::Subsurface, 0) => { // destroy
                self.remove(id);
                if let Some(s) = self.surfaces.iter_mut().find(|s| s.subsurface == id) {
                    s.subsurface = 0;
                    s.parent_surface = 0;
                }
                Some(Vec::new())
            }
            (Kind::Subsurface, 1) => { // set_position(x, y)
                let x = a.i32()?;
                let y = a.i32()?;
                if let Some(s) = self.surfaces.iter_mut().find(|s| s.subsurface == id) {
                    s.sub_x = x;
                    s.sub_y = y;
                }
                Some(Vec::new())
            }
            (Kind::Subsurface, 2..=5) => Some(Vec::new()), // place_above/below, set_sync/desync
            (Kind::DataDeviceManager, 0) => { // create_data_source(new id)
                let source = a.u32()?;
                self.add(source, Kind::DataSource);
                self.data_sources.push((source, Vec::new()));
                Some(Vec::new())
            }
            (Kind::DataDeviceManager, 1) => { // get_data_device(new id, wl_seat)
                let device = a.u32()?;
                let seat = a.u32()?;
                if self.kind(seat) != Some(Kind::Seat) { self.failed = true; return None; }
                self.add(device, Kind::DataDevice);
                self.data_device = device;
                println!("[CLIP-DEV] fd={} device={} seat={}", self.fd, device, seat);
                Some(Vec::new())
            }
            (Kind::DataSource, 0) => { // offer(mime_type)
                let mime = a.string()?;
                if let Some(src) = self.data_sources.iter_mut().find(|(sid, _)| *sid == id) {
                    if !src.1.contains(&mime) { src.1.push(mime); }
                } else {
                    self.data_sources.push((id, alloc::vec![mime]));
                }
                Some(Vec::new())
            }
            (Kind::DataSource, 1) => { self.remove(id); Some(Vec::new()) } // destroy
            (Kind::DataSource, 2) => { // set_actions(dnd_actions), desde versión 3
                let _actions = a.u32()?;
                Some(Vec::new())
            }
            (Kind::DataDevice, 0) => { // start_drag(source, origin, icon, serial)
                let source = a.u32()?;
                let _origin = a.u32()?;
                let _icon = a.u32()?;
                let _serial = a.u32()?;
                let mut out = Vec::new();
                if source != 0 && self.kind(source) == Some(Kind::DataSource) {
                    header(&mut out, source, 2, 8); // wl_data_source.cancelled
                }
                Some(out)
            }
            (Kind::DataDevice, 1) => { // set_selection(source, serial)
                let source = a.u32()?;
                let _serial = a.u32()?;
                if source == 0 {
                    let c = clip();
                    if c.owner_fd == self.fd {
                        if c.source != 0 { c.cancel_pend.push((c.owner_fd, c.source)); }
                        c.owner_fd = -1; c.source = 0; c.mimes.clear();
                    }
                    return Some(Vec::new());
                }
                let mimes = self.data_sources.iter().find(|(sid, _)| *sid == source)
                    .map(|(_, m)| m.clone()).unwrap_or_default();
                let c = clip();
                // [HITO2] wl_data_source.cancelled a la fuente anterior cuando
                // otro cliente (o la misma con source nuevo) toma el
                // portapapeles: sin ese evento el cliente antiguo seguía
                // creyéndose dueño y clipboard()->text() devolvía su caché
                // local en vez de pedir los datos (fase 5b, dirección inversa).
                let prev_fd = c.owner_fd;
                let prev_src = c.source;
                if prev_src != 0 && prev_fd >= 0 && (prev_fd != self.fd || prev_src != source) {
                    c.cancel_pend.push((prev_fd, prev_src));
                }
                c.owner_fd = self.fd;
                c.source = source;
                c.mimes = mimes;
                println!("[WL-CLIPBOARD] oferta fd={} source={} mimes={}", self.fd, source, c.mimes.len());
                Some(Vec::new())
            }
            (Kind::DataDevice, 2) => { // release
                if self.data_device == id { self.data_device = 0; }
                self.remove(id);
                Some(Vec::new())
            }
            // wl_data_offer requests: accept=0, receive=1, destroy=2,
            // finish=3, set_actions=4. The old mapping read accept as receive
            // and treated set_actions as destroy: any client that answered a
            // selection (GTK4, Qt) hit "receive without SCM_RIGHTS fd" and was
            // torn down with failed=true.
            (Kind::DataOffer, 0) => { // accept(serial, mime_type may be NULL)
                let _serial = a.u32()?;
                let _mime = a.string()?;
                Some(Vec::new())
            }
            (Kind::DataOffer, 1) => { // receive(mime_type, fd via SCM_RIGHTS)
                let mime = a.string()?;
                if self.fds.is_empty() { self.failed = true; return None; }
                let fd = self.fds.remove(0);
                let dueno = clip().offers.iter()
                    .find(|(oid, dfd, _)| *oid == id && *dfd == self.fd)
                    .map(|(_, _, src)| *src);
                match dueno {
                    Some(_src) => {
                        let owner = clip().owner_fd;
                        let srcid = clip().source;
                        clip().reenvios.push((owner, srcid, mime, fd));
                        println!("[WL-CLIPBOARD] receive fd={} offer={}", self.fd, id);
                    }
                    None => { let _ = syscall::sys_close(fd); }
                }
                Some(Vec::new())
            }
            (Kind::DataOffer, 2) => { // destroy: server-allocated id, no delete_id
                clip().offers.retain(|(oid, _, _)| *oid != id);
                self.objects.retain(|o| o.id != id);
                Some(Vec::new())
            }
            (Kind::DataOffer, 3..=4) => Some(Vec::new()), // finish / set_actions (drag-n-drop only)
            (Kind::Compositor, 0) => { // create_surface
                let sid = a.u32()?;
                self.add(sid, Kind::Surface);
                self.surfaces.push(Surface {
                    id: sid, xdg: 0, toplevel: 0, popup: 0, popup_parent_xdg: 0,
                    popup_rect: Rect { x: 0, y: 0, width: 120, height: 80 },
                    subsurface: 0, parent_surface: 0, sub_x: 0, sub_y: 0,
                    pending_buffer: None, attached_buffer: None, callbacks: Vec::new(),
                    configured: false, title: String::new(), app_id: String::new(),
                    opaque_region: Vec::new(), input_region: None,
                    vp_dest: None, vp_src: None, decoration: 0,
                });
                Some(Vec::new())
            }
            (Kind::Compositor, 1) => { // create_region
                let region = a.u32()?;
                self.add(region, Kind::Region);
                self.regions.push(Region { id: region, rects: Vec::new() });
                Some(Vec::new())
            }
            (Kind::Viewporter, 0) => { self.remove(id); Some(Vec::new()) } // destroy
            (Kind::Viewporter, 1) => { // get_viewport(new_id, surface)
                let vp = a.u32()?;
                let surface = a.u32()?;
                if self.kind(surface) != Some(Kind::Surface) { self.failed = true; return None; }
                self.add(vp, Kind::Viewport);
                self.viewports.push((vp, surface));
                println!("[WL-VIEWPORT] get_viewport vp={} surface={}", vp, surface);
                Some(Vec::new())
            }
            (Kind::Viewport, 0) => { // destroy
                self.viewports.retain(|(v, _)| *v != id);
                self.remove(id);
                Some(Vec::new())
            }
            (Kind::Viewport, 1) => { // set_source(x, y, width, height) en wl_fixed
                let (x, y, w, h) = (a.u32()? as i32, a.u32()? as i32, a.u32()? as i32, a.u32()? as i32);
                // El viewport no referencia su superficie en el request: se
                // aplica a la superficie cuyo viewport coincida por orden de
                // creacion; guardamos en la primera superficie sin vp_src
                // explicito marcado por el cliente actual. Simplificacion
                // documentada: ultima superficie toplevel o la primera.
                let sid = self.viewports.iter().find(|(v, _)| *v == id).map(|(_, sf)| *sf).unwrap_or(0);
                let idx = self.surfaces.iter().position(|sf| sf.id == sid);
                if let Some(idx) = idx {
                    let surf = &mut self.surfaces[idx];
                    surf.vp_src = if w <= 0 || h <= 0 { None } else { Some((x, y, w, h)) };
                    println!("[WL-VIEWPORT] set_source {}.{} {}x{} (fixed)", x >> 8, (x & 0xff) * 100 / 256, w >> 8, h >> 8);
                }
                Some(Vec::new())
            }
            (Kind::Viewport, 2) => { // set_destination(width, height)
                let (w, h) = (a.u32()? as i32, a.u32()? as i32);
                let sid = self.viewports.iter().find(|(v, _)| *v == id).map(|(_, sf)| *sf).unwrap_or(0);
                let idx = self.surfaces.iter().position(|sf| sf.id == sid);
                if let Some(idx) = idx {
                    let surf = &mut self.surfaces[idx];
                    surf.vp_dest = if w <= 0 || h <= 0 { None } else { Some((w, h)) };
                    println!("[WL-VIEWPORT] set_destination {}x{}", w, h);
                }
                Some(Vec::new())
            }
            (Kind::Region, 0) => {
                self.remove(id);
                self.regions.retain(|r| r.id != id);
                Some(Vec::new())
            }
            (Kind::Region, 1) => { // add(x,y,width,height): la lista representa la unión
                let rect = Rect { x: a.u32()? as i32, y: a.u32()? as i32,
                                  width: a.u32()? as i32, height: a.u32()? as i32 };
                let region = self.regions.iter_mut().find(|r| r.id == id)?;
                if rect.width > 0 && rect.height > 0 { region.rects.push(rect); }
                Some(Vec::new())
            }
            (Kind::Region, 2) => { // subtract(x,y,width,height)
                let rect = Rect { x: a.u32()? as i32, y: a.u32()? as i32,
                                  width: a.u32()? as i32, height: a.u32()? as i32 };
                let region = self.regions.iter_mut().find(|r| r.id == id)?;
                if rect.width > 0 && rect.height > 0 { subtract_rect(&mut region.rects, rect); }
                Some(Vec::new())
            }
            (Kind::XdgWmBase, 0) => { self.remove(id); Some(Vec::new()) }
            (Kind::XdgWmBase, 1) => { // create_positioner(new id)
                let pid = a.u32()?;
                self.add(pid, Kind::XdgPositioner);
                self.positioners.push(Positioner {
                    id: pid, width: 120, height: 80,
                    anchor_x: 0, anchor_y: 0, offset_x: 0, offset_y: 0,
                });
                Some(Vec::new())
            }
            (Kind::XdgWmBase, 2) => { // get_xdg_surface(new id, wl_surface)
                let xdg = a.u32()?;
                let sid = a.u32()?;
                let i = self.surface_index(sid)?;
                self.add(xdg, Kind::XdgSurface);
                self.surfaces[i].xdg = xdg;
                Some(Vec::new())
            }
            (Kind::XdgWmBase, 3) => Some(Vec::new()), // pong
            (Kind::XdgPositioner, 0) => {
                self.remove(id);
                self.positioners.retain(|p| p.id != id);
                Some(Vec::new())
            }
            (Kind::XdgPositioner, 1) => { // set_size(width, height)
                let w = a.i32()?;
                let h = a.i32()?;
                if let Some(p) = self.positioners.iter_mut().find(|p| p.id == id) {
                    p.width = w.max(1);
                    p.height = h.max(1);
                }
                Some(Vec::new())
            }
            (Kind::XdgPositioner, 2) => { // set_anchor_rect(x, y, width, height)
                let x = a.i32()?;
                let y = a.i32()?;
                let _w = a.i32()?;
                let _h = a.i32()?;
                if let Some(p) = self.positioners.iter_mut().find(|p| p.id == id) {
                    p.anchor_x = x;
                    p.anchor_y = y;
                }
                Some(Vec::new())
            }
            (Kind::XdgPositioner, 6) => { // set_offset(x, y)
                let ox = a.i32()?;
                let oy = a.i32()?;
                if let Some(p) = self.positioners.iter_mut().find(|p| p.id == id) {
                    p.offset_x = ox;
                    p.offset_y = oy;
                }
                Some(Vec::new())
            }
            (Kind::XdgPositioner, 3..=9) => Some(Vec::new()),
            (Kind::XdgSurface, 0) => {
                self.remove(id);
                if let Some(s) = self.surfaces.iter_mut().find(|s| s.xdg == id) {
                    s.xdg = 0;
                    s.configured = false;
                }
                Some(Vec::new())
            }
            (Kind::XdgSurface, 1) => { // get_toplevel
                let top = a.u32()?;
                let i = self.surfaces.iter().position(|s| s.xdg == id)?;
                self.add(top, Kind::XdgToplevel);
                self.surfaces[i].toplevel = top;
                Some(Vec::new())
            }
            (Kind::XdgSurface, 2) => { // get_popup(new id, parent, positioner)
                let popup = a.u32()?;
                let parent_xdg = a.u32()?;
                let pos_id = a.u32()?;
                let rect = match self.positioners.iter().find(|p| p.id == pos_id) {
                    Some(p) => Rect {
                        x: p.anchor_x + p.offset_x,
                        y: p.anchor_y + p.offset_y,
                        width: p.width.max(1),
                        height: p.height.max(1),
                    },
                    None => Rect { x: 0, y: 0, width: 120, height: 80 },
                };
                let i = self.surfaces.iter().position(|s| s.xdg == id)?;
                self.add(popup, Kind::XdgPopup);
                self.surfaces[i].popup = popup;
                self.surfaces[i].popup_parent_xdg = parent_xdg;
                self.surfaces[i].popup_rect = rect;
                Some(Vec::new())
            }
            (Kind::XdgSurface, 3) => Some(Vec::new()), // set_window_geometry
            (Kind::XdgSurface, 4) => Some(Vec::new()), // ack_configure(serial)
            (Kind::XdgPopup, 0) => {
                self.remove(id);
                if let Some(s) = self.surfaces.iter_mut().find(|s| s.popup == id) {
                    s.popup = 0;
                    s.popup_parent_xdg = 0;
                }
                Some(Vec::new())
            }
            (Kind::XdgPopup, 1..=2) => Some(Vec::new()), // grab, reposition
            (Kind::DecorationManager, 0) => { self.remove(id); Some(Vec::new()) } // destroy
            (Kind::DecorationManager, 1) => { // get_toplevel_decoration(new id, toplevel)
                let deco = a.u32()?;
                let top = a.u32()?;
                // Errores del protocolo: un toplevel que no existe o una segunda
                // decoración (already_constructed). unconfigured_buffer no se
                // aplica: cortar al cliente no gana nada.
                let i = match self.surfaces.iter().position(|s| s.toplevel == top && top != 0) {
                    Some(i) => i,
                    None => { self.failed = true; return None; }
                };
                if self.surfaces[i].decoration != 0 {
                    self.failed = true;
                    return None;
                }
                self.add(deco, Kind::ToplevelDecoration);
                self.surfaces[i].decoration = deco;
                self.configurar_decoracion(deco, 0)
            }
            (Kind::ToplevelDecoration, 0) => { // destroy
                self.remove(id);
                if let Some(s) = self.surfaces.iter_mut().find(|s| s.decoration == id) {
                    s.decoration = 0;
                }
                Some(Vec::new())
            }
            (Kind::ToplevelDecoration, 1) => { // set_mode(mode): 1 client_side, 2 server_side
                let modo = a.u32()?;
                if modo != 1 && modo != 2 { self.failed = true; return None; }
                self.configurar_decoracion(id, modo)
            }
            (Kind::ToplevelDecoration, 2) => self.configurar_decoracion(id, 0), // unset_mode
            (Kind::XdgToplevel, 0) => {
                self.remove(id);
                if let Some(s) = self.surfaces.iter_mut().find(|s| s.toplevel == id) {
                    s.toplevel = 0;
                }
                Some(Vec::new())
            }
            (Kind::XdgToplevel, 2) => { // set_title
                let title = a.string()?;
                let i = self.surfaces.iter().position(|s| s.toplevel == id)?;
                self.surfaces[i].title = title;
                Some(Vec::new())
            }
            (Kind::XdgToplevel, 3) => { // set_app_id
                let app = a.string()?;
                let i = self.surfaces.iter().position(|s| s.toplevel == id)?;
                self.surfaces[i].app_id = app;
                Some(Vec::new())
            }
            (Kind::XdgToplevel, 1) | (Kind::XdgToplevel, 4..=13) => Some(Vec::new()),
            (Kind::Shm, 0) => { // create_pool(new id, fd por SCM_RIGHTS, size)
                let pool_id = a.u32()?;
                let size = a.u32()? as usize;
                if size == 0 || self.fds.is_empty() { self.failed = true; return None; }
                let fd = self.fds.remove(0);
                let ptr = syscall::sys_mmap_off(0, size, 3, 1, fd, 0);
                if ptr < 0 {
                    let _ = syscall::sys_close(fd);
                    self.failed = true;
                    return None;
                }
                self.add(pool_id, Kind::ShmPool);
                self.pools.push(Pool { id: pool_id, fd, ptr: ptr as usize, size, destroyed: false });
                println!("[T006-SHM] pool={} bytes={} mapping={}", pool_id, size, ptr);
                Some(Vec::new())
            }
            (Kind::ShmPool, 0) => { // create_buffer
                let bid = a.u32()?;
                let offset = a.u32()? as usize;
                let width = a.u32()? as usize;
                let height = a.u32()? as usize;
                let stride = a.u32()? as usize;
                let format = a.u32()?;
                self.add(bid, Kind::Buffer);
                self.buffers.push(Buffer { id: bid, pool: id, offset, width, height, stride, format });
                Some(Vec::new())
            }
            (Kind::ShmPool, 1) => { // destroy (la memoria persiste hasta destruir sus wl_buffer)
                self.remove(id);
                if let Some(p) = self.pools.iter_mut().find(|p| p.id == id) {
                    p.destroyed = true;
                    if p.fd >= 0 {
                        let _ = syscall::sys_close(p.fd);
                        p.fd = -1;
                    }
                }
                self.gc_pools();
                Some(Vec::new())
            }
            (Kind::ShmPool, 2) => { // resize(new_size)
                let new_size = a.u32()? as usize;
                let pool = self.pools.iter_mut().find(|p| p.id == id)?;
                if new_size > pool.size {
                    if pool.fd < 0 { self.failed = true; return None; }
                    let new_ptr = syscall::sys_mmap_off(0, new_size, 3, 1, pool.fd, 0);
                    if new_ptr < 0 { self.failed = true; return None; }
                    let _ = syscall::sys_munmap(pool.ptr, pool.size);
                    pool.ptr = new_ptr as usize;
                    pool.size = new_size;
                    println!("[T006-SHM-RESIZE] pool={} bytes={} mapping={}", id, new_size, new_ptr);
                }
                Some(Vec::new())
            }
            (Kind::Buffer, 0) => {
                self.remove(id);
                self.buffers.retain(|b| b.id != id);
                self.gc_pools();
                Some(Vec::new())
            }
            (Kind::Surface, 0) => {
                self.remove(id);
                self.surfaces.retain(|s| s.id != id);
                Some(Vec::new())
            }
            (Kind::Surface, 1) => { // attach(buffer,x,y)
                let buffer = a.u32()?;
                let i = self.surface_index(id)?;
                self.surfaces[i].pending_buffer = if buffer == 0 { None } else { Some(buffer) };
                Some(Vec::new())
            }
            (Kind::Surface, 2) | (Kind::Surface, 7) | (Kind::Surface, 8) | (Kind::Surface, 9) => {
                Some(Vec::new()) // damage, set_buffer_transform, set_buffer_scale, damage_buffer
            }
            (Kind::Surface, 3) => { // frame(new callback)
                let cb = a.u32()?;
                self.add(cb, Kind::Callback);
                let i = self.surface_index(id)?;
                self.surfaces[i].callbacks.push(cb);
                Some(Vec::new())
            }
            (Kind::Surface, 4) | (Kind::Surface, 5) => { // set_opaque/input_region
                let region_id = a.u32()?;
                let rects = if region_id == 0 {
                    None
                } else {
                    Some(self.regions.iter().find(|r| r.id == region_id)?.rects.clone())
                };
                let i = self.surface_index(id)?;
                if opcode == 4 {
                    self.surfaces[i].opaque_region = rects.unwrap_or_default();
                } else {
                    self.surfaces[i].input_region = rects;
                }
                Some(Vec::new())
            }
            (Kind::Surface, 6) => { // commit
                let (xdg, popup, parent_surface) = self.surface_index(id).map(|i| {
                    let s = &self.surfaces[i];
                    (s.xdg, s.popup, s.parent_surface)
                })?;
                if parent_surface != 0 {
                    return self.commit_overlay(id, draw);
                }
                if xdg == 0 {
                    return self.commit_plain(id);
                }
                if popup != 0 {
                    if let Some(out) = self.configure_popup(id) { return Some(out); }
                    return self.commit_overlay(id, draw);
                }
                if let Some(out) = self.configure(id) { return Some(out); }
                self.render(id, fb, draw)
            }
            (Kind::Seat, 0) => { // get_pointer(new wl_pointer)
                let pointer = a.u32()?;
                self.add(pointer, Kind::Pointer);
                self.pointer = pointer;
                println!("[T006-POINTER-ID] fd={} id={}", self.fd, pointer);
                Some(Vec::new())
            }
            (Kind::Seat, 1) => { // get_keyboard(new wl_keyboard)
                let keyboard = a.u32()?;
                self.add(keyboard, Kind::Keyboard);
                self.keyboard = keyboard;
                let enviado = match keymap_memfd(keyboard) {
                    Ok((fd, event)) => self.encolar_fd(&event, fd),
                    Err(e) => Err(e),
                };
                if let Err(e) = enviado {
                    println!("[T006-FAIL] keymap rc={}", e);
                    self.failed = true;
                    return None;
                }
                Some(Vec::new())
            }
            (Kind::Seat, 3) => { self.remove(id); Some(Vec::new()) }
            (Kind::Pointer, 0) => { // set_cursor(serial, surface, hotspot_x, hotspot_y)
                let _serial = a.u32()?;
                let _surface = a.u32()?;
                let _hotspot_x = a.u32()?;
                let _hotspot_y = a.u32()?;
                // El WM dibuja su cursor nativo; la superficie de cursor no es una ventana.
                Some(Vec::new())
            }
            (Kind::Pointer, 1) => {
                if self.pointer == id { self.pointer = 0; }
                self.remove(id);
                Some(Vec::new())
            }
            (Kind::Keyboard, 0) => {
                if self.keyboard == id { self.keyboard = 0; }
                self.remove(id);
                Some(Vec::new())
            }
            _ => {
                println!("[T006-REQUEST] omitida kind={:?} id={} opcode={}", kind, id, opcode);
                Some(Vec::new())
            }
        }
    }

    fn parse(&mut self, fb: &Framebuffer, draw: bool) -> Result<bool, i64> {
        loop {
            if self.rx.len() < 8 { return Ok(true); }
            let object = u32::from_ne_bytes(self.rx[0..4].try_into().unwrap());
            let word = u32::from_ne_bytes(self.rx[4..8].try_into().unwrap());
            let opcode = (word & 0xffff) as u16;
            let size = (word >> 16) as usize;
            if size < 8 || size & 3 != 0 { return Err(-22); }
            if self.rx.len() < size { return Ok(true); }
            let message: Vec<u8> = self.rx.drain(..size).collect();
            if self.frames == 0 {
                println!("[T006-REQUEST] id={} kind={:?} opcode={} size={}", object, self.kind(object), opcode, size);
            }
            // [DIAG-CLIP] Trace every clipboard-family request and every parse
            // failure: a silent None here used to kill the client with no trace.
            let kdbg = self.kind(object);
            if matches!(kdbg, Some(Kind::DataOffer) | Some(Kind::DataDevice)
                        | Some(Kind::DataSource) | Some(Kind::DataDeviceManager)) {
                println!("[CLIP-REQ] id={} kind={:?} opcode={} size={} fds={}",
                         object, kdbg, opcode, size, self.fds.len());
            }
            let out = match self.request(object, opcode, &message[8..], fb, draw) {
                Some(o) => o,
                None => {
                    println!("[CLIP-FAIL] id={} kind={:?} opcode={} size={} fds={}",
                             object, kdbg, opcode, size, self.fds.len());
                    return Err(-22);
                }
            };
            if !out.is_empty() {
                if self.frames == 0 { println!("[T006-TX] bytes={} hash={}", out.len(), hash_bytes(&out)); }
                self.encolar(&out)?;
            }
            if self.done || self.failed { return Ok(true); }
        }
    }

    fn receive(&mut self) -> Result<bool, i64> {
        let mut data = [0u8; 8192];
        #[repr(align(8))]
        struct Control([u8; 256]);
        let mut control = Control([0; 256]);
        let mut iov = [IoVec { iov_base: data.as_mut_ptr(), iov_len: data.len() }];
        let mut msg = MsgHdr::default();
        msg.msg_iov = iov.as_mut_ptr() as usize;
        msg.msg_iovlen = 1;
        msg.msg_control = control.0.as_mut_ptr() as usize;
        msg.msg_controllen = control.0.len();
        let n = syscall::sys_recvmsg(self.fd, &mut msg, MSG_DONTWAIT);
        if n == -11 { return Ok(true); }
        if n == -4 { return Ok(true); }
        if n < 0 { return Err(n); }
        if n == 0 { return Ok(false); }
        self.rx.extend_from_slice(&data[..n as usize]);
        if self.frames == 0 { println!("[T006-RX] bytes={} control={}", n, msg.msg_controllen); }

        // CMSG_NXTHDR real: se avanza con cmsg_len alineado y se ignoran los
        // tipos que no son SCM_RIGHTS. Antes el bucle exigia off+16<=controllen
        // y un cmsg de 20 bytes (SCM_CREDENTIALS) con el siguiente en off=24
        // quedaba fuera, de modo que se perdia el descriptor del wl_shm.
        let mut off = 0usize;
        let total = msg.msg_controllen.min(control.0.len());
        let fds_antes = self.fds.len();
        while off + 16 <= total {
            let len = usize::from_ne_bytes(control.0[off..off + 8].try_into().unwrap());
            let level = i32::from_ne_bytes(control.0[off + 8..off + 12].try_into().unwrap());
            let kind = i32::from_ne_bytes(control.0[off + 12..off + 16].try_into().unwrap());
            if len < 16 || off + len > total { break; }
            if level == 1 && kind == 1 { // SOL_SOCKET/SCM_RIGHTS
                for p in (off + 16..off + len).step_by(4) {
                    if p + 4 <= control.0.len() {
                        self.fds.push(i32::from_ne_bytes(control.0[p..p + 4].try_into().unwrap()));
                    }
                }
            }
            off += (len + 7) & !7;
        }
        if self.fds.len() != fds_antes {
            println!("[CLIP-FDS] fd={} recvmsg n={} control={} fds={} ({} nuevos)",
                     self.fd, n, total, self.fds.len(), self.fds.len() - fds_antes);
        }
        Ok(true)
    }
}

fn listener() -> Result<i32, i64> {
    let _ = fs::mkdir("/tmp", 0o1777);
    let _ = fs::mkdir("/tmp/xdg-runtime", 0o700);
    let _ = fs::chmod("/tmp/xdg-runtime", 0o700);
    let _ = fs::unlink("/tmp/wayland-0");
    let _ = fs::unlink("/tmp/xdg-runtime/wayland-0");
    let raw_fd = syscall::sys_socket(1, 1, 0); // AF_UNIX/SOCK_STREAM
    if raw_fd < 0 { return Err(raw_fd); }
    let fd = raw_fd as i32;
    let mut addr = [0u8; 110];
    addr[0] = 1; // sa_family_t AF_UNIX, little endian
    addr[2..2 + SOCKET_PATH.len()].copy_from_slice(SOCKET_PATH);
    let rc = syscall::sys_bind(fd, addr.as_ptr(), (2 + SOCKET_PATH.len() + 1) as u32);
    if rc < 0 { let _ = syscall::sys_close(fd); return Err(rc); }
    let rc = syscall::sys_listen(fd, 8);
    if rc < 0 { let _ = syscall::sys_close(fd); return Err(rc as i64); }
    let _ = syscall::sys_fcntl(fd, F_SETFL, O_NONBLOCK as usize);
    let _ = fs::symlink("/tmp/wayland-0", "/tmp/xdg-runtime/wayland-0");
    Ok(fd)
}

fn cstr_vec(raw: &[u8]) -> Vec<u8> {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let mut v = Vec::with_capacity(end + 1);
    v.extend_from_slice(&raw[..end]);
    v.push(0);
    v
}

fn spawn_wayland_process(listener_fd: i32, path: &[u8], args: &[&[u8]], full_gui_env: bool, debug_wl: bool) -> Result<i32, i64> {
    spawn_wayland_process_gl(listener_fd, path, args, full_gui_env, debug_wl, false)
}

// [HITO2] gl=true: NO se fuerza GSK_RENDERER=cairo (sesion GTK4 con GL real).
fn spawn_wayland_process_gl(listener_fd: i32, path: &[u8], args: &[&[u8]], full_gui_env: bool, debug_wl: bool, gl: bool) -> Result<i32, i64> {
    spawn_wayland_process_env(listener_fd, path, args, full_gui_env, debug_wl, gl, &[])
}

/// [T-226] `extra_env`: variables «NOMBRE=valor\0» que se añaden al final del entorno del hijo
/// (DOOM pide el renderer GLES2 de SDL); deben terminar en NUL.
fn spawn_wayland_process_env(listener_fd: i32, path: &[u8], args: &[&[u8]], full_gui_env: bool, debug_wl: bool, gl: bool, extra_env: &[&[u8]]) -> Result<i32, i64> {
    let path_c = cstr_vec(path);
    let mut argv_storage: Vec<Vec<u8>> = Vec::new();
    if args.is_empty() {
        let base = match path_c[..path_c.len() - 1].iter().rposition(|&b| b == b'/') {
            Some(idx) if idx + 1 < path_c.len() - 1 => &path_c[idx + 1..path_c.len() - 1],
            _ => &path_c[..path_c.len() - 1],
        };
        argv_storage.push(cstr_vec(base));
    } else {
        for a in args {
            argv_storage.push(cstr_vec(a));
        }
    }
    let pid = syscall::sys_fork();
    if pid == 0 {
        if listener_fd >= 0 {
            let _ = syscall::sys_close(listener_fd);
        }
        let mut argv_ptrs: Vec<*const u8> = Vec::with_capacity(argv_storage.len() + 1);
        for item in &argv_storage {
            argv_ptrs.push(item.as_ptr());
        }
        argv_ptrs.push(core::ptr::null());

        let mut envp: Vec<*const u8> = Vec::with_capacity(12);
        envp.push(b"WAYLAND_DISPLAY=/tmp/wayland-0\0".as_ptr());
        envp.push(b"XDG_RUNTIME_DIR=/tmp/xdg-runtime\0".as_ptr());
        // IBus: SDL2 lee el fichero de direccion de IBus al iniciar el input
        // method. Apuntando a un fichero propio (creado por build.py) se
        // evita el camino fallido de IBus_ReadAddressFromFile con archivos
        // inexistentes que terminaba en un #PF (CR2=0x80) en SDL 2.32.4.
        envp.push(b"IBUS_ADDRESS=/etc/ibus-bus\0".as_ptr());
        if debug_wl {
            envp.push(b"WAYLAND_DEBUG=1\0".as_ptr());
        }
        if full_gui_env {
            // El cliente arranca con execve y SU PROPIO envp terminado en NULL:
            // sin DBUS_SESSION_BUS_ADDRESS, GTK4 no adquiere el bus de sesión.
            envp.push(b"GDK_BACKEND=wayland\0".as_ptr());
            if !gl { envp.push(b"GSK_RENDERER=cairo\0".as_ptr()); }
            envp.push(b"GSK_DEBUG=renderer\0".as_ptr());
            envp.push(b"GTK_A11Y=none\0".as_ptr());
            envp.push(b"DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/dbus-0\0".as_ptr());
            envp.push(b"PATH=/usr/local/bin:/usr/local:/usr/bin:/bin\0".as_ptr());
            envp.push(b"HOME=/root\0".as_ptr());
        }
        for v in extra_env {
            if v.last() == Some(&0) { envp.push(v.as_ptr()); }
        }
        envp.push(core::ptr::null());

        let rc = syscall::sys_execve(
            path_c.as_ptr(),
            argv_ptrs.as_ptr() as *const u8,
            envp.as_ptr() as *const u8,
        );
        println!("[T006-CLIENT-FAIL] execve rc={}", rc);
        syscall::sys_exit(127);
    }
    if pid < 0 { Err(pid) } else { Ok(pid as i32) }
}

fn blit_surface_buffer(
    fb: &Framebuffer,
    s: &Surface,
    b: &Buffer,
    pool: &Pool,
    origin_x: isize,
    origin_y: isize,
) -> bool {
    if b.width == 0 || b.height == 0 || (b.format != 0 && b.format != 1) || b.stride < b.width * 4 {
        return false;
    }
    let needed = match b.offset.checked_add((b.height - 1) * b.stride + b.width * 4) {
        Some(n) if n <= pool.size => n,
        _ => return false,
    };
    let _ = needed;
    // [HITO2] wp_viewport: rect origen (wl_fixed/256) y tamano destino.
    let (src_x, src_y, src_w, src_h) = match s.vp_src {
        Some((x, y, w, h)) if w > 0 && h > 0 => (
            (x >> 8).max(0) as usize, (y >> 8).max(0) as usize,
            ((w >> 8).max(1) as usize).min(b.width), ((h >> 8).max(1) as usize).min(b.height)),
        _ => (0usize, 0usize, b.width, b.height),
    };
    let (dst_w, dst_h) = match s.vp_dest {
        Some((w, h)) if w > 0 && h > 0 => (w as usize, h as usize),
        _ => (src_w, src_h),
    };
    for dyi in 0..dst_h {
        let dy = origin_y + dyi as isize;
        if dy < 0 { continue; }
        let dy = dy as usize;
        if dy >= fb.height { break; }
        let y = src_y + dyi * src_h / dst_h.max(1);
        for dxi in 0..dst_w {
            let dx = origin_x + dxi as isize;
            if dx < 0 { continue; }
            let dx = dx as usize;
            if dx >= fb.width { break; }
            let x = src_x + dxi * src_w / dst_w.max(1);
            let p = unsafe { (pool.ptr as *const u8).add(b.offset + y * b.stride + x * 4) };
            let (blue, green, red) = unsafe { (*p, *p.add(1), *p.add(2)) };
            let color = ((red as u32) << 16) | ((green as u32) << 8) | blue as u32;
            let alpha = if b.format == 1 || region_contains(&s.opaque_region, x, y) {
                255
            } else {
                unsafe { *p.add(3) }
            };
            composite_pixel(fb, dx, dy, color, alpha);
        }
    }
    true
}

/// Servidor embebible en portix-wm. El WM conserva la propiedad del framebuffer:
/// el protocolo se procesa sin bloquear y el buffer vigente se vuelve a copiar en
/// cada repintado, dentro de la ventana y en su posición del orden Z.
pub struct WaylandServer {
    listener: i32,
    // [HITO2] Hasta 4 clientes simultaneos (slots 0..3): la multiventana real
    // exige componer, enfocar y enrutar entrada por cliente, no en serie.
    clients: Vec<Option<Client>>,
    closed_keys_sent: u32,
    closed_buttons_sent: u32,
}

impl WaylandServer {
    pub fn new() -> Result<Self, i64> {
        let listener = listener()?;
        println!("[T006-WM-READY] AF_UNIX /tmp/wayland-0 wl_shm+xdg-shell");
        Ok(Self { listener, clients: alloc::vec![None, None, None, None], closed_keys_sent: 0, closed_buttons_sent: 0 })
    }

    fn close_client(&mut self) {
        for slot in self.clients.iter_mut() {
            if let Some(mut c) = slot.take() {
                self.closed_keys_sent = c.keys_sent;
                self.closed_buttons_sent = c.buttons_sent;
                c.cleanup();
                let _ = syscall::sys_close(c.fd);
            }
        }
    }

    fn close_slot(&mut self, n: usize) {
        if let Some(slot) = self.clients.get_mut(n) {
            if let Some(mut c) = slot.take() {
                self.closed_keys_sent = c.keys_sent;
                self.closed_buttons_sent = c.buttons_sent;
                let fd = c.fd;
                c.cleanup();
                let _ = syscall::sys_close(fd);
                let cl = clip();
                cl.offers.retain(|(_, dfd, _)| *dfd != fd);
                cl.enfocados.retain(|f| *f != fd);
                if cl.owner_fd == fd { cl.owner_fd = -1; cl.source = 0; cl.mimes.clear(); }
            }
        }
    }

    /// [T-249] Corta a un cliente al que no se le puede escribir (cola de
    /// salida llena o socket roto) y deja el motivo en el serial. El WM sigue
    /// con los demás.
    fn desconectar_por_envio(&mut self, n: usize, rc: i64) {
        let (fd, pendientes, desbordado) = match self.clients.get(n).and_then(|c| c.as_ref()) {
            Some(c) => (c.fd, c.tx_bytes, c.desbordado),
            None => return,
        };
        let motivo = if desbordado || rc == COLA_LLENA { "cola de salida llena" } else { "error al escribir" };
        println!("[T249-WL-DESCONECTA] slot={} fd={} motivo={} rc={} pendientes={} limite={}",
                 n, fd, motivo, rc, pendientes, COLA_SALIDA_MAX);
        self.close_slot(n);
    }

    /// Resultado de un envío del WM a un cliente: un error desconecta a ese
    /// cliente y no se propaga al bucle.
    fn tras_envio(&mut self, n: usize, r: Result<bool, i64>) -> Result<bool, i64> {
        match r {
            Ok(v) => Ok(v),
            Err(e) => { self.desconectar_por_envio(n, e); Ok(false) }
        }
    }

    fn launch_debian(&self, path: &'static [u8], arg0: &'static [u8], gtk4: bool) -> Result<i32, i64> {
        spawn_wayland_process(self.listener, path, &[arg0], gtk4, false)
    }

    pub fn launch_debian_client(&self) -> Result<i32, i64> {
        self.launch_debian(b"/usr/local/weston-simple-shm\0", b"weston-simple-shm\0", false)
    }

    pub fn launch_debian_terminal(&self) -> Result<i32, i64> {
        self.launch_debian(b"/usr/local/weston-terminal\0", b"weston-terminal\0", false)
    }

    pub fn launch_gtk4(&self) -> Result<i32, i64> {
        self.launch_debian(b"/usr/local/gtk4-widget-factory\0", b"gtk4-widget-factory\0", true)
    }

    pub fn launch_exec(&self, path: &[u8], args: &[&[u8]]) -> Result<i32, i64> {
        spawn_wayland_process(self.listener, path, args, true, false)
    }

    /// Como `launch_exec`, con variables de entorno extra («NOMBRE=valor\0»).
    pub fn launch_exec_env(&self, path: &[u8], args: &[&[u8]], extra_env: &[&[u8]]) -> Result<i32, i64> {
        spawn_wayland_process_env(self.listener, path, args, true, false, false, extra_env)
    }

    pub fn launch_exec_gl(&self, path: &[u8], args: &[&[u8]]) -> Result<i32, i64> {
        spawn_wayland_process_gl(self.listener, path, args, true, false, true)
    }

    /// Procesa como máximo una tanda ya disponible. Nunca espera por red/input.
    pub fn poll(&mut self, fb: &Framebuffer) -> Result<bool, i64> {
        let mut changed = false;
        // [T-249] Lo que quedó en las colas de salida, sin esperar a nadie.
        for slot in 0..self.clients.len() {
            let r = match self.clients[slot].as_mut() {
                Some(c) if c.desbordado => Err(COLA_LLENA),
                Some(c) if c.pendiente() => c.vaciar(),
                _ => Ok(()),
            };
            if let Err(e) = r {
                self.desconectar_por_envio(slot, e);
                changed = true;
            }
        }
        // Aceptar en un slot libre.
        if self.clients.iter().any(|c| c.is_none()) {
            let mut p = PollFd { fd: self.listener, events: POLLIN, revents: 0 };
            let rc = syscall::sys_poll(&mut p, 1, 0);
            if rc < 0 && rc != -4 { return Err(rc as i64); }
            if rc > 0 {
                let fd = syscall::sys_accept(self.listener, core::ptr::null_mut(), core::ptr::null_mut());
                if fd >= 0 {
                    let _ = syscall::sys_fcntl(fd, F_SETFL, O_NONBLOCK as usize);
                    let slot = self.clients.iter().position(|c| c.is_none()).unwrap();
                    println!("[T006-CONNECT] cliente fd={} slot={}", fd, slot);
                    self.closed_keys_sent = 0;
                    self.closed_buttons_sent = 0;
                    self.clients[slot] = Some(Client::new(fd, false));
                    changed = true;
                }
            }
        }
        // Atender a cada cliente conectado (una tanda por cliente y vuelta).
        for slot in 0..self.clients.len() {
            if self.clients[slot].is_none() { continue; }
            let fd = self.clients[slot].as_ref().unwrap().fd;
            let mut p = PollFd { fd, events: POLLIN, revents: 0 };
            let rc = syscall::sys_poll(&mut p, 1, 0);
            if rc < 0 && rc != -4 { return Err(rc as i64); }
            if rc == 0 { continue; }
            let mut disconnected = false;
            let mut outcome = Ok(());
            {
                let c = self.clients[slot].as_mut().unwrap();
                match c.receive() {
                    Ok(true) => {
                        if let Err(e) = c.parse(fb, false) { outcome = Err(e); }
                        else if c.failed { outcome = Err(-22); }
                    }
                    Ok(false) => { disconnected = true; }
                    Err(e) => { outcome = Err(e); }
                }
            }
            if let Err(-32) = outcome { disconnected = true; }
            let desbordado = self.clients[slot].as_ref().map(|c| c.desbordado).unwrap_or(false);
            if desbordado || outcome == Err(COLA_LLENA) {
                self.desconectar_por_envio(slot, COLA_LLENA);
                changed = true;
                continue;
            }
            if disconnected {
                println!("[T006-DISCONNECT] cliente Wayland slot={}", slot);
                self.close_slot(slot);
                changed = true;
                continue;
            }
            if let Err(e) = outcome {
                self.close_slot(slot);
                return Err(e);
            }
            changed = true;
        }
        // [HITO2] wl_data_source.cancelled pendiente a la fuente anterior
        // (otro cliente tomo el portapapeles). encolar deja rastro TXH; si la
        // cola se llena, la vuelta siguiente desconecta al cliente.
        loop {
            let item = { let c = clip(); if c.cancel_pend.is_empty() { None } else { Some(c.cancel_pend.remove(0)) } };
            let Some((fd, src)) = item else { break };
            let mut enviado = false;
            for slot in self.clients.iter_mut().flatten() {
                if slot.fd == fd {
                    let mut out = Vec::new();
                    header(&mut out, src, 2, 8); // wl_data_source.cancelled
                    if slot.encolar(&out).is_ok() {
                        println!("[WL-CLIPBOARD] cancelled source={} ->fd={}", src, fd);
                        enviado = true;
                    }
                    break;
                }
            }
            if !enviado {
                println!("[WL-CLIPBOARD] cancelled descartado source={} fd={}", src, fd);
            }
            changed = true;
        }
        // [HITO2] Reenvios del portapapeles: fd del destino al dueno (send).
        loop {
            let reenvio = { let c = clip(); if c.reenvios.is_empty() { None } else { Some(c.reenvios.remove(0)) } };
            let Some((owner_fd, source, mime, fd)) = reenvio else { break };
            let mut entregado = false;
                for slot in self.clients.iter_mut().flatten() {
                    if slot.fd == owner_fd {
                        let mut out = Vec::new();
                        let mut ev = Vec::new();
                        put_string(&mut ev, &mime);
                        // wl_data_source.send = evento opcode 1 (0 es target:
                        // con opcode 0 el dueno nunca escribia el contenido y
                        // el receptor se quedaba sin datos — fase 5b).
                        header(&mut out, source, 1, (8 + ev.len()) as u16);
                        out.extend_from_slice(&ev);
                    // La cola se queda con el fd y lo cierra al enviarlo.
                    if slot.encolar_fd(&out, fd).is_ok() {
                        println!("[WL-CLIPBOARD] transfer mime={} ->fd={}", mime, owner_fd);
                        entregado = true;
                    }
                    break;
                }
            }
            if !entregado && !self.clients.iter().flatten().any(|c| c.fd == owner_fd) {
                let _ = syscall::sys_close(fd);
            }
            if !entregado { println!("[WL-CLIPBOARD] dueno ausente, transfer descartado"); }
            changed = true;
            let _ = entregado;
        }
        Ok(changed)
    }

    pub fn has_frame(&self) -> bool {
        self.clients.iter().flatten().any(|c| c.valid_frames > 0)
    }
    pub fn slot_has_frame(&self, n: usize) -> bool {
        self.clients.get(n).and_then(|c| c.as_ref()).map(|c| c.valid_frames > 0).unwrap_or(false)
    }

    pub fn client_size(&self) -> Option<(usize, usize)> {
        let c = self.clients[0].as_ref()?;
        if c.valid_frames == 0 { return None; }
        let s = c.surfaces.iter().find(|s| s.toplevel != 0 && s.attached_buffer.is_some())?;
        let bid = s.attached_buffer?;
        let b = c.buffers.iter().find(|b| b.id == bid)?;
        if b.width > 0 && b.height > 0 { Some((b.width, b.height)) } else { None }
    }

    pub fn client_title(&self) -> Option<&str> {
        let c = self.clients[0].as_ref()?;
        let s = c.surfaces.iter().find(|s| s.toplevel != 0 && !s.title.is_empty())?;
        Some(s.title.as_str())
    }

    pub fn slot_size(&self, n: usize) -> Option<(usize, usize)> {
        let c = self.clients.get(n)?.as_ref()?;
        if c.valid_frames == 0 { return None; }
        let s = c.surfaces.iter().find(|s| s.toplevel != 0 && s.attached_buffer.is_some())?;
        if let Some((w, h)) = s.vp_dest { if w > 0 && h > 0 { return Some((w as usize, h as usize)); } }
        let bid = s.attached_buffer?;
        let b = c.buffers.iter().find(|b| b.id == bid)?;
        if b.width > 0 && b.height > 0 { Some((b.width, b.height)) } else { None }
    }
    pub fn slot_title(&self, n: usize) -> Option<&str> {
        let c = self.clients.get(n)?.as_ref()?;
        let s = c.surfaces.iter().find(|s| s.toplevel != 0 && !s.title.is_empty())?;
        Some(s.title.as_str())
    }
    pub fn set_keyboard_focus(&mut self, active: bool) -> Result<bool, i64> {
        self.set_slot_focus(0, active)
    }
    pub fn set_slot_focus(&mut self, n: usize, active: bool) -> Result<bool, i64> {
        let r = match self.clients.get_mut(n).and_then(|c| c.as_mut()) {
            Some(c) => c.set_focus(active),
            None => Ok(false),
        };
        self.tras_envio(n, r)
    }

    pub fn key_char(&mut self, ch: char) -> Result<bool, i64> {
        self.slot_key_char(0, ch)
    }
    pub fn slot_key_char(&mut self, n: usize, ch: char) -> Result<bool, i64> {
        let r = match self.clients.get_mut(n).and_then(|c| c.as_mut()) {
            Some(c) => c.key_char(ch),
            None => {
                println!("[T006-KEY-DROP] slot={} ascii={} sin cliente", n, ch as u32);
                Ok(false)
            }
        };
        self.tras_envio(n, r)
    }

    /// Usado por las pruebas internas del WM (T-006); el bucle principal
    /// consulta `self.client` directamente.
    #[allow(dead_code)]
    pub fn has_client(&self) -> bool {
        self.clients.iter().any(|c| c.is_some())
    }

    pub fn keys_sent(&self) -> u32 {
        self.clients[0].as_ref().map(|c| c.keys_sent).unwrap_or(self.closed_keys_sent)
    }

    pub fn buttons_sent(&self) -> u32 {
        self.clients[0].as_ref().map(|c| c.buttons_sent).unwrap_or(self.closed_buttons_sent)
    }

    pub fn pointer_input(&mut self, mx: i32, my: i32, x0: i32, y0: i32,
                         left: bool, enabled: bool) -> Result<bool, i64> {
        self.slot_pointer_input(0, mx, my, x0, y0, left, enabled)
    }
    pub fn slot_pointer_input(&mut self, n: usize, mx: i32, my: i32, x0: i32, y0: i32,
                              left: bool, enabled: bool) -> Result<bool, i64> {
        let r = match self.clients.get_mut(n).and_then(|c| c.as_mut()) {
            Some(c) => c.pointer_input(mx, my, x0, y0, left, enabled),
            None => Ok(false),
        };
        self.tras_envio(n, r)
    }

    /// Cierre limpio pedido por el WM (boton X): xdg_toplevel.close.
    pub fn request_close_slot(&mut self, n: usize) -> Result<bool, i64> {
        let r = self.request_close_slot_sin_corte(n);
        self.tras_envio(n, r)
    }
    fn request_close_slot_sin_corte(&mut self, n: usize) -> Result<bool, i64> {
        let c = match self.clients.get_mut(n).and_then(|c| c.as_mut()) {
            Some(c) => c, None => return Ok(false),
        };
        let toplevel = c.surfaces.iter().find(|s| s.toplevel != 0).map(|s| s.toplevel);
        match toplevel {
            Some(t) => {
                let mut out = Vec::new();
                header(&mut out, t, 1, 8); // xdg_toplevel.close
                c.encolar(&out)?;
                println!("[WM-CLOSE] slot={} toplevel={}", n, t);
                Ok(true)
            }
            None => {
                println!("[WM-DBG] close slot={} sin toplevel (surfaces={})", n, c.surfaces.len());
                Ok(false)
            }
        }
    }

    /// Redimension pedido por el WM (agarre): configure con el tamano nuevo.
    pub fn request_resize_slot(&mut self, n: usize, w: u32, h: u32) -> Result<bool, i64> {
        let r = self.request_resize_slot_sin_corte(n, w, h);
        self.tras_envio(n, r)
    }
    fn request_resize_slot_sin_corte(&mut self, n: usize, w: u32, h: u32) -> Result<bool, i64> {
        let c = match self.clients.get_mut(n).and_then(|c| c.as_mut()) {
            Some(c) => c, None => return Ok(false),
        };
        let ids = c.surfaces.iter().find(|s| s.toplevel != 0 && s.xdg != 0)
            .map(|s| (s.xdg, s.toplevel));
        match ids {
            Some((xdg, toplevel)) => {
                c.serial = c.serial.wrapping_add(1);
                let serial = c.serial;
                let mut out = Vec::new();
                header(&mut out, toplevel, 0, 20); // xdg_toplevel.configure
                put32(&mut out, w);
                put32(&mut out, h);
                put32(&mut out, 0); // states[]
                header(&mut out, xdg, 0, 12); // xdg_surface.configure
                put32(&mut out, serial);
                c.encolar(&out)?;
                println!("[T006-RESIZE] slot={} {}x{}", n, w, h);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Copia el buffer todavía retenido (toplevel + subsurfaces + popups); no genera `release`.
    pub fn composite_at(&self, fb: &Framebuffer, x0: usize, y0: usize) -> bool {
        self.composite_slot_at(0, fb, x0, y0)
    }
    pub fn composite_slot_at(&self, n: usize, fb: &Framebuffer, x0: usize, y0: usize) -> bool {
        let c = match self.clients.get(n).and_then(|c| c.as_ref()) { Some(c) => c, None => return false };
        let main = match c.surfaces.iter().find(|s| s.toplevel != 0 && s.attached_buffer.is_some())
            .or_else(|| c.surfaces.iter().find(|s| s.parent_surface == 0 && s.popup == 0 && s.attached_buffer.is_some()))
        {
            Some(s) => s,
            None => return false,
        };
        let bid = match main.attached_buffer { Some(id) => id, None => return false };
        let b = match c.buffers.iter().find(|b| b.id == bid) { Some(b) => b, None => return false };
        let pool = match c.pools.iter().find(|p| p.id == b.pool) { Some(p) => p, None => return false };
        if !blit_surface_buffer(fb, main, b, pool, x0 as isize, y0 as isize) {
            return false;
        }
        // Componer subsuperficies hijas encima de la ventana principal
        for sub in &c.surfaces {
            if sub.parent_surface == main.id {
                if let Some(sbid) = sub.attached_buffer {
                    if let Some(sb) = c.buffers.iter().find(|buf| buf.id == sbid) {
                        if let Some(sp) = c.pools.iter().find(|p| p.id == sb.pool) {
                            let _ = blit_surface_buffer(
                                fb, sub, sb, sp,
                                x0 as isize + sub.sub_x as isize,
                                y0 as isize + sub.sub_y as isize,
                            );
                        }
                    }
                }
            }
        }
        // Componer popups hijos encima
        if main.xdg != 0 {
            for pop in &c.surfaces {
                if pop.popup != 0 && (pop.popup_parent_xdg == main.xdg || pop.popup_parent_xdg == 0) {
                    if let Some(pbid) = pop.attached_buffer {
                        if let Some(pb) = c.buffers.iter().find(|buf| buf.id == pbid) {
                            if let Some(pp) = c.pools.iter().find(|p| p.id == pb.pool) {
                                let _ = blit_surface_buffer(
                                    fb, pop, pb, pp,
                                    x0 as isize + pop.popup_rect.x as isize,
                                    y0 as isize + pop.popup_rect.y as isize,
                                );
                            }
                        }
                    }
                }
            }
        }
        true
    }

    pub fn shutdown(&mut self) {
        self.close_client();
        let _ = syscall::sys_close(self.listener);
        self.listener = -1;
    }
}

fn serve(listener: i32, fb: Framebuffer, once: bool) -> i32 {
    let mut client: Option<Client> = None;
    loop {
        if client.is_none() {
            let mut p = PollFd { fd: listener, events: POLLIN, revents: 0 };
            let rc = syscall::sys_poll(&mut p, 1, 1000);
            if rc < 0 && rc != -4 { let _ = syscall::sys_close(listener); return 1; }
            if rc > 0 && p.revents & POLLIN != 0 {
                let fd = syscall::sys_accept(listener, core::ptr::null_mut(), core::ptr::null_mut());
                if fd >= 0 {
                    let _ = syscall::sys_fcntl(fd, F_SETFL, O_NONBLOCK as usize);
                    println!("[T006-CONNECT] cliente fd={}", fd);
                    client = Some(Client::new(fd, once));
                }
            }
            continue;
        }

        let fd = client.as_ref().unwrap().fd;
        // [T-249] Con salida pendiente también se espera a POLLOUT. Este
        // servidor sólo atiende a un cliente, así que esperarle no frena a
        // nadie más (el WM usa WaylandServer::poll, que no espera nunca).
        let pendiente = client.as_ref().unwrap().pendiente();
        let mut p = PollFd { fd, events: if pendiente { POLLIN | POLLOUT } else { POLLIN }, revents: 0 };
        let rc = syscall::sys_poll(&mut p, 1, 1000);
        if rc < 0 && rc != -4 { return 1; }
        if pendiente {
            let c = client.as_mut().unwrap();
            if let Err(e) = c.vaciar() {
                println!("[T006-FAIL] envio rc={}", e);
                c.cleanup();
                let _ = syscall::sys_close(c.fd);
                if once { let _ = syscall::sys_close(listener); return 1; }
                client = None;
                continue;
            }
        }
        if rc == 0 { yield_now(); continue; }
        let c = client.as_mut().unwrap();
        match c.receive() {
            Ok(true) => {}
            Ok(false) => {
                println!("[T006-DISCONNECT] frames={} validos={}", c.frames, c.valid_frames);
                c.cleanup();
                let _ = syscall::sys_close(c.fd);
                if once { let _ = syscall::sys_close(listener); return 1; }
                client = None;
                continue;
            }
            Err(e) => { println!("[T006-FAIL] recvmsg rc={}", e); c.cleanup(); return 1; }
        }
        let c = client.as_mut().unwrap();
        if let Err(e) = c.parse(&fb, true) {
            println!("[T006-FAIL] protocolo rc={}", e);
            c.cleanup();
            let _ = syscall::sys_close(c.fd);
            let _ = syscall::sys_close(listener);
            return 1;
        }
        if c.failed {
            c.cleanup();
            let _ = syscall::sys_close(c.fd);
            let _ = syscall::sys_close(listener);
            return 1;
        }
        if c.done {
            println!("[T006-PASS] ventana wl_shm real compuesta frames={}", c.valid_frames);
            // Las últimas respuestas (release, frame done) salen antes de
            // cerrar: hasta 1 s si el cliente tarda en leerlas.
            for _ in 0..100 {
                if !c.pendiente() || c.vaciar().is_err() { break; }
                let mut p = PollFd { fd: c.fd, events: POLLOUT, revents: 0 };
                let _ = syscall::sys_poll(&mut p, 1, 10);
            }
            c.cleanup();
            let _ = syscall::sys_close(c.fd);
            let _ = syscall::sys_close(listener);
            return 0;
        }
    }
}

pub fn stop_child(pid: i32) -> i32 {
    if pid <= 0 { return 0; }
    let _ = syscall::sys_kill(pid, 2); // SIGINT: salida normal de weston-simple-shm
    let mut status = -1i32;
    for _ in 0..200 {
        let r = syscall::sys_waitpid(pid, &mut status, 1);
        if r == pid as i64 { println!("[T006-CLIENT] pid={} status={}", pid, status); return status; }
        let ts = syscall::Timespec { tv_sec: 0, tv_nsec: 10_000_000 };
        let _ = syscall::sys_nanosleep(&ts, core::ptr::null_mut());
    }
    let _ = syscall::sys_kill(pid, 9);
    let _ = syscall::sys_waitpid(pid, &mut status, 0);
    println!("[T006-CLIENT] pid={} terminado_forzado status={}", pid, status);
    status
}

pub fn run_exec(once: bool, exec_cmd: Option<(&[u8], &[&[u8]])>, launch_default: bool) -> i32 {
    let fb = match Framebuffer::acquire() {
        Some(fb) => fb,
        None => { println!("[T006-FAIL] no hay framebuffer"); return 1; }
    };
    fb.clear(0x00101828);
    let listener = match listener() {
        Ok(fd) => fd,
        Err(e) => { println!("[T006-FAIL] socket AF_UNIX rc={}", e); return 1; }
    };
    let has_child = exec_cmd.is_some() || launch_default;
    println!("[T006-READY] AF_UNIX /tmp/wayland-0 wl_shm+xdg-shell once={} cliente={}", once, has_child);

    let mut child = -1i32;
    if let Some((path, args)) = exec_cmd {
        match spawn_wayland_process(listener, path, args, true, false) {
            Ok(pid) => {
                child = pid;
                println!("[T006-CLIENT] lanzado exec pid={}", child);
            }
            Err(e) => {
                println!("[T006-FAIL] fork cliente rc={}", e);
                let _ = syscall::sys_close(listener);
                return 1;
            }
        }
    } else if launch_default {
        match spawn_wayland_process(
            listener,
            b"/usr/local/weston-simple-shm",
            &[b"weston-simple-shm"],
            false,
            true, // La sonda standalone comprueba ack_configure/create_buffer en WAYLAND_DEBUG=1
        ) {
            Ok(pid) => {
                child = pid;
                println!("[T006-CLIENT] lanzado Debian weston-simple-shm pid={}", child);
            }
            Err(e) => {
                println!("[T006-FAIL] fork cliente rc={}", e);
                let _ = syscall::sys_close(listener);
                return 1;
            }
        }
    }

    let rc = serve(listener, fb, once);
    let status = stop_child(child);
    let _ = syscall::sys_close(listener);
    if rc == 0 && has_child && status != 0 {
        println!("[T006-FAIL] cliente Debian status={}", status);
        return 1;
    }
    rc
}

pub fn run(once: bool, launch_client: bool) -> i32 {
    run_exec(once, None, launch_client)
}

pub fn run_gl(once: bool, launch_client: bool) -> i32 {
    run_exec_gl(once, None, launch_client)
}

// [HITO2] Igual que run_exec pero el cliente NO recibe GSK_RENDERER=cairo.
pub fn run_exec_gl(once: bool, exec_cmd: Option<(&[u8], &[&[u8]])>, launch_default: bool) -> i32 {
    let fb = match Framebuffer::acquire() {
        Some(fb) => fb,
        None => { println!("[T006-FAIL] no hay framebuffer"); return 1; }
    };
    fb.clear(0x00101828);
    let listener = match listener() {
        Ok(fd) => fd,
        Err(e) => { println!("[T006-FAIL] socket AF_UNIX rc={}", e); return 1; }
    };
    let has_child = exec_cmd.is_some() || launch_default;
    println!("[T006-READY] AF_UNIX /tmp/wayland-0 wl_shm+xdg-shell (GL) once={} cliente={}", once, has_child);
    let mut child = -1i32;
    if let Some((path, args)) = exec_cmd {
        match spawn_wayland_process_gl(listener, path, args, true, false, true) {
            Ok(pid) => { child = pid; println!("[T006-CLIENT] lanzado exec pid={}", child); }
            Err(e) => { println!("[T006-FAIL] fork cliente rc={}", e); let _ = syscall::sys_close(listener); return 1; }
        }
    } else if launch_default {
        match spawn_wayland_process_gl(listener, b"/usr/local/weston-simple-shm", &[b"weston-simple-shm"], false, true, true) {
            Ok(pid) => { child = pid; println!("[T006-CLIENT] lanzado Debian weston-simple-shm pid={}", child); }
            Err(e) => { println!("[T006-FAIL] fork cliente rc={}", e); let _ = syscall::sys_close(listener); return 1; }
        }
    }
    let rc = serve(listener, fb, once);
    let status = stop_child(child);
    let _ = syscall::sys_close(listener);
    if rc == 0 && has_child && status != 0 {
        println!("[T006-FAIL] cliente Debian status={}", status);
        return 1;
    }
    rc
}

/// [T-249] Banco del bucle del WM sin pantalla ni ratón: `WaylandServer` (el
/// mismo código que embebe `portix-wm`) con hasta 4 clientes. En cada vuelta
/// atiende a los clientes y mueve el puntero un píxel sobre cada ventana, como
/// hace el WM con el ratón. Termina 300 ms después de quedarse sin clientes
/// (tope de 60 s). La prueba del sistema para un cliente con SIGSTOP y mide,
/// con otro cliente, si el bucle sigue contestando.
pub fn run_wm_sim() -> i32 {
    let fb = match Framebuffer::acquire() {
        Some(fb) => fb,
        None => { println!("[T249-SIM] sin framebuffer"); return 1; }
    };
    let mut server = match WaylandServer::new() {
        Ok(s) => s,
        Err(e) => { println!("[T249-SIM] socket rc={}", e); return 1; }
    };
    let inicio = monotonic_ms();
    let mut anterior = inicio;
    let mut vuelta_max = 0u32;
    let mut vueltas = 0u64;
    let mut tuvo_clientes = false;
    let mut vacio_desde: Option<u32> = None;
    loop {
        if let Err(e) = server.poll(&fb) {
            println!("[T249-SIM] protocolo rc={}", e);
        }
        let x = 10 + (vueltas & 1) as i32;
        for slot in 0..4usize {
            if let Err(e) = server.slot_pointer_input(slot, x, 10, 0, 0, false, true) {
                println!("[T249-SIM] puntero slot={} rc={}", slot, e);
            }
        }
        vueltas += 1;
        let ahora = monotonic_ms();
        vuelta_max = vuelta_max.max(ahora.wrapping_sub(anterior));
        anterior = ahora;
        if server.has_client() {
            tuvo_clientes = true;
            vacio_desde = None;
        } else if tuvo_clientes {
            match vacio_desde {
                None => vacio_desde = Some(ahora),
                Some(t) if ahora.wrapping_sub(t) >= 300 => break,
                Some(_) => {}
            }
        }
        if ahora.wrapping_sub(inicio) > 60_000 {
            println!("[T249-SIM] tope de 60 s vueltas={} vuelta_max_ms={}", vueltas, vuelta_max);
            server.shutdown();
            return 1;
        }
        yield_now();
    }
    println!("[T249-SIM] fin vueltas={} vuelta_max_ms={}", vueltas, vuelta_max);
    server.shutdown();
    0
}
