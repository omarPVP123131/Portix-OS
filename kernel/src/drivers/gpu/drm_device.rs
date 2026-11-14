// kernel/src/drivers/gpu/drm_device.rs — Dispositivo DRM/KMS acotado sobre el LFB de firmware.
//
// No es Virgl ni un backend atomic: ofrece discovery de un CRTC/conector/encoder,
// dumb buffers XRGB8888 y un SETCRTC con copia de shadow al framebuffer real.
// Cada marco pertenece al objeto y a cada mapping mediante el contador de frames.

use alloc::vec::Vec;
use crate::arch::spinlock::Spinlock;
use crate::drivers::serial;
use crate::mem::{frames, paging};

const MAX_DUMB_BYTES: usize = 16 * 1024 * 1024;
const MAX_TOTAL_DUMB_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy)]
pub struct DumbInfo {
    pub handle: u32,
    pub width: u32,
    pub height: u32,
    pub bpp: u32,
    pub pitch: u32,
    pub size: u64,
    pub map_offset: u64,
}

struct DumbObject {
    info: DumbInfo,
    pages: Vec<usize>,
}

#[derive(Clone, Copy)]
pub struct FbInfo {
    pub id: u32,
    pub handle: u32,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub bpp: u32,
    pub depth: u32,
}

struct DrmState {
    objects: Vec<DumbObject>,
    framebuffers: Vec<FbInfo>,
    next_handle: u32,
    next_fb: u32,
    current_fb: u32,
    total_dumb_bytes: usize,
}

impl DrmState {
    const fn new() -> Self {
        Self {
            objects: Vec::new(), framebuffers: Vec::new(),
            next_handle: 1, next_fb: 1, current_fb: 0, total_dumb_bytes: 0,
        }
    }
}

static STATE: Spinlock<DrmState> = Spinlock::new(DrmState::new());

// Una cola de eventos por apertura real: dup/fork comparten el identificador y
// una segunda apertura no puede leer los eventos de la primera. El límite de
// 128 eventos de 32 bytes corresponde a 4 KiB de espacio por archivo.
const MAX_DRM_FILES: usize = 64;
const MAX_DRM_EVENTS: usize = 128;
#[repr(C)]
#[derive(Clone, Copy)]
struct FlipEvent {
    kind: u32, length: u32, user_data: u64,
    tv_sec: u32, tv_usec: u32, sequence: u32, crtc_id: u32,
}
const _: [(); 32] = [(); core::mem::size_of::<FlipEvent>()];

struct DrmFile {
    id: u32,
    refs: u32,
    flags: u32,
    pending: usize,
    events: Vec<FlipEvent>,
}
struct DrmFiles {
    files: Vec<DrmFile>,
    next_id: u32,
    sequence: u32,
}
impl DrmFiles {
    const fn new() -> Self { Self { files: Vec::new(), next_id: 1, sequence: 0 } }
}
static FILES: Spinlock<DrmFiles> = Spinlock::new(DrmFiles::new());
static FLIP_BUSY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static FIRST_FLIP_REPORTED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub fn abrir_archivo(flags: u32) -> Result<u32, i64> {
    let mut files = FILES.lock();
    if files.files.len() >= MAX_DRM_FILES { return Err(-23); } // ENFILE
    if files.files.try_reserve(1).is_err() { return Err(-12); }
    let id = files.next_id;
    files.next_id = files.next_id.checked_add(1).ok_or(-23i64)?;
    files.files.push(DrmFile { id, refs: 1, flags: flags & (3 | 0x800), pending: 0, events: Vec::new() });
    Ok(id)
}

pub fn retener_archivo(id: u32) {
    if let Some(file) = FILES.lock().files.iter_mut().find(|f| f.id == id) {
        file.refs = file.refs.saturating_add(1);
    }
}

pub fn cerrar_archivo(id: u32) {
    let mut files = FILES.lock();
    if let Some(i) = files.files.iter().position(|f| f.id == id) {
        let file = &mut files.files[i];
        file.refs = file.refs.saturating_sub(1);
        if file.refs == 0 && file.pending == 0 { files.files.remove(i); }
    }
}

pub fn flags_archivo(id: u32) -> Result<u32, i64> {
    FILES.lock().files.iter().find(|f| f.id == id && f.refs != 0).map(|f| f.flags).ok_or(-9)
}

pub fn cambiar_flags_archivo(id: u32, flags: u32) -> Result<(), i64> {
    let mut files = FILES.lock();
    let file = files.files.iter_mut().find(|f| f.id == id && f.refs != 0).ok_or(-9i64)?;
    file.flags = (file.flags & !0x800) | (flags & 0x800); // F_SETFL: O_NONBLOCK
    Ok(())
}

pub fn tiene_eventos(id: u32) -> bool {
    FILES.lock().files.iter().any(|f| f.id == id && f.refs != 0 && !f.events.is_empty())
}

/// Devuelve sólo eventos completos; un búfer pequeño no consume el siguiente.
/// -EAGAIN indica cola vacía; el syscall decide si debe bloquear o devolverlo.
pub fn leer_eventos(id: u32, buf: usize, count: usize) -> Result<usize, i64> {
    let mut files = FILES.lock();
    let file = files.files.iter_mut().find(|f| f.id == id && f.refs != 0).ok_or(-9i64)?;
    if file.events.is_empty() { return Err(-11); }
    let size = core::mem::size_of::<FlipEvent>();
    let mut copied = 0usize;
    while !file.events.is_empty() && count - copied >= size {
        let event = file.events[0];
        let bytes = unsafe { core::slice::from_raw_parts(&event as *const FlipEvent as *const u8, size) };
        if paging::copy_to_user(buf + copied, bytes).is_err() {
            return if copied == 0 { Err(-14) } else { Ok(copied) };
        }
        file.events.remove(0);
        copied += size;
    }
    Ok(copied)
}

fn reservar_evento(id: u32) -> Result<(), i64> {
    let mut files = FILES.lock();
    let file = files.files.iter_mut().find(|f| f.id == id && f.refs != 0).ok_or(-9i64)?;
    if file.events.len() + file.pending >= MAX_DRM_EVENTS { return Err(-12); }
    if file.events.try_reserve(file.pending + 1).is_err() { return Err(-12); }
    file.pending += 1;
    Ok(())
}

fn completar_flip(id: u32, user_data: u64, reservado: bool, exito: bool) {
    let mut files = FILES.lock();
    if exito { files.sequence = files.sequence.wrapping_add(1); }
    let sequence = files.sequence;
    if !reservado { return; }
    let ticks = crate::time::pit::ticks();
    if let Some(i) = files.files.iter().position(|f| f.id == id) {
        let file = &mut files.files[i];
        file.pending = file.pending.saturating_sub(1);
        if exito && file.refs != 0 {
            file.events.push(FlipEvent {
                kind: 2, length: 32, user_data,
                tv_sec: (ticks / 100) as u32, tv_usec: ((ticks % 100) * 10_000) as u32,
                sequence, crtc_id: 1,
            });
        }
        if file.refs == 0 && file.pending == 0 { files.files.remove(i); }
    }
}

pub fn disponible() -> bool {
    let mode = crate::graphics::driver::framebuffer::FB_MODE.lock();
    mode.phys != 0 && mode.width != 0 && mode.height != 0 && matches!(mode.bpp, 24 | 32)
}

fn liberar_paginas(pages: &[usize]) {
    for &page in pages { paging::liberar_marco_usuario(page); }
}

pub fn create_dumb(width: u32, height: u32, bpp: u32, flags: u32) -> Result<DumbInfo, i64> {
    if flags != 0 || bpp != 32 || width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(-22);
    }
    if !disponible() { return Err(-19); }
    let pitch = (width as usize).checked_mul(4).ok_or(-22i64)?;
    let size = pitch.checked_mul(height as usize).ok_or(-12i64)?;
    if size > MAX_DUMB_BYTES { return Err(-12); }
    let size = (size + paging::PAGE_SIZE - 1) & !(paging::PAGE_SIZE - 1);
    let count = size / paging::PAGE_SIZE;

    let mut state = STATE.lock();
    if state.total_dumb_bytes.saturating_add(size) > MAX_TOTAL_DUMB_BYTES { return Err(-12); }
    let mut pages = Vec::new();
    if pages.try_reserve(count).is_err() { return Err(-12); }
    for _ in 0..count {
        let Some(page) = paging::asignar_marco_usuario() else {
            liberar_paginas(&pages);
            return Err(-12);
        };
        unsafe { core::ptr::write_bytes(paging::phys_to_virt(page) as *mut u8, 0, paging::PAGE_SIZE); }
        if frames::retain(page) == 0 {
            paging::liberar_marco_usuario(page);
            liberar_paginas(&pages);
            return Err(-12);
        }
        pages.push(page);
    }
    let handle = state.next_handle;
    state.next_handle = state.next_handle.checked_add(1).unwrap_or(1);
    let info = DumbInfo {
        handle, width, height, bpp, pitch: pitch as u32, size: size as u64,
        map_offset: (handle as u64) << 32,
    };
    state.total_dumb_bytes += size;
    state.objects.push(DumbObject { info, pages });
    Ok(info)
}

pub fn map_dumb(handle: u32) -> Result<u64, i64> {
    STATE.lock().objects.iter().find(|o| o.info.handle == handle)
        .map(|o| o.info.map_offset).ok_or(-2)
}

/// Toma una referencia por página para un nuevo mapping. El guard de sys_mmap
/// las devuelve si cualquier paso posterior falla.
pub fn retain_mapping(offset: u64, len: usize) -> Result<Vec<usize>, i64> {
    if len == 0 { return Err(-22); }
    let state = STATE.lock();
    let object = state.objects.iter().find(|o| o.info.map_offset == offset).ok_or(-2i64)?;
    if len as u64 > object.info.size { return Err(-22); }
    let count = (len + paging::PAGE_SIZE - 1) / paging::PAGE_SIZE;
    let mut pages = Vec::new();
    if pages.try_reserve(count).is_err() { return Err(-12); }
    for &page in &object.pages[..count] {
        if frames::retain(page) == 0 {
            liberar_paginas(&pages);
            return Err(-12);
        }
        pages.push(page);
    }
    Ok(pages)
}

pub fn add_fb(handle: u32, width: u32, height: u32, pitch: u32, bpp: u32, depth: u32) -> Result<FbInfo, i64> {
    if bpp != 32 || depth != 24 || width == 0 || height == 0 { return Err(-22); }
    let mut state = STATE.lock();
    let valid = state.objects.iter().any(|o| {
        let b = &o.info;
        b.handle == handle && width <= b.width && height <= b.height
            && pitch >= width.saturating_mul(4) && pitch <= b.pitch
            && (pitch as u64).saturating_mul(height as u64) <= b.size
    });
    if !valid { return Err(-2); }
    let id = state.next_fb;
    state.next_fb = state.next_fb.checked_add(1).unwrap_or(1);
    let fb = FbInfo { id, handle, width, height, pitch, bpp, depth };
    state.framebuffers.push(fb);
    Ok(fb)
}

pub fn get_fb(id: u32) -> Result<FbInfo, i64> {
    STATE.lock().framebuffers.iter().copied().find(|fb| fb.id == id).ok_or(-2)
}

pub fn fb_ids() -> Vec<u32> {
    STATE.lock().framebuffers.iter().map(|fb| fb.id).collect()
}

pub fn current_fb() -> u32 { STATE.lock().current_fb }

pub fn rm_fb(id: u32) -> Result<(), i64> {
    let mut state = STATE.lock();
    let Some(index) = state.framebuffers.iter().position(|fb| fb.id == id) else { return Err(-2); };
    state.framebuffers.remove(index);
    if state.current_fb == id { state.current_fb = 0; }
    Ok(())
}

pub fn destroy_dumb(handle: u32) -> Result<(), i64> {
    let pages = {
        let mut state = STATE.lock();
        if state.framebuffers.iter().any(|fb| fb.handle == handle) { return Err(-16); }
        let Some(index) = state.objects.iter().position(|o| o.info.handle == handle) else { return Err(-2); };
        let object = state.objects.remove(index);
        state.total_dumb_bytes = state.total_dumb_bytes.saturating_sub(object.info.size as usize);
        object.pages
    };
    liberar_paginas(&pages);
    Ok(())
}

fn copiar_a_lfb(crtc_id: u32, fb_id: u32, x: u32, y: u32,
                 mode_valid: u32, width: u16, height: u16, anunciar: bool) -> Result<(), i64> {
    if crtc_id != 1 || fb_id == 0 || x != 0 || y != 0 || mode_valid != 1 { return Err(-22); }
    let mode = *crate::graphics::driver::framebuffer::FB_MODE.lock();
    if !disponible() || mode.width != width as usize || mode.height != height as usize { return Err(-22); }
    let fb = get_fb(fb_id)?;
    if fb.width as usize != mode.width || fb.height as usize != mode.height { return Err(-22); }
    let (offset, size) = {
        let state = STATE.lock();
        let object = state.objects.iter().find(|o| o.info.handle == fb.handle).ok_or(-2i64)?;
        (object.info.map_offset, object.info.size)
    };
    // Referencias temporales: RMFB/DESTROY concurrentes no pueden liberar los
    // marcos durante el blit. Las referencias del usuario, si existen, quedan intactas.
    let pages = retain_mapping(offset, size as usize)?;
    match mode.bpp {
        32 => {
            for row in 0..mode.height {
                let mut done = 0usize;
                let row_bytes = mode.width * 4;
                let row_offset = row * fb.pitch as usize;
                while done < row_bytes {
                    let object_offset = row_offset + done;
                    let page_index = object_offset / paging::PAGE_SIZE;
                    let within = object_offset & (paging::PAGE_SIZE - 1);
                    let chunk = (paging::PAGE_SIZE - within).min(row_bytes - done);
                    if page_index >= pages.len() { liberar_paginas(&pages); return Err(-22); }
                    unsafe {
                        let src = (paging::phys_to_virt(pages[page_index]) + within) as *const u8;
                        let dst = (mode.phys as usize + row * mode.pitch + done) as *mut u8;
                        core::ptr::copy_nonoverlapping(src, dst, chunk);
                    }
                    done += chunk;
                }
            }
        }
        24 => {
            // El BO sigue siendo XRGB8888; el LFB VBE de QEMU es BGR24.
            for row in 0..mode.height {
                for x in 0..mode.width {
                    let object_offset = row * fb.pitch as usize + x * 4;
                    let page_index = object_offset / paging::PAGE_SIZE;
                    let within = object_offset & (paging::PAGE_SIZE - 1);
                    if page_index >= pages.len() { liberar_paginas(&pages); return Err(-22); }
                    unsafe {
                        let src = (paging::phys_to_virt(pages[page_index]) + within) as *const u8;
                        let dst = (mode.phys as usize + row * mode.pitch + x * 3) as *mut u8;
                        core::ptr::write_volatile(dst, core::ptr::read_volatile(src));
                        core::ptr::write_volatile(dst.add(1), core::ptr::read_volatile(src.add(1)));
                        core::ptr::write_volatile(dst.add(2), core::ptr::read_volatile(src.add(2)));
                    }
                }
            }
        }
        _ => { liberar_paginas(&pages); return Err(-19); }
    }
    liberar_paginas(&pages);
    STATE.lock().current_fb = fb_id;
    if anunciar {
        serial::write_str("[DRM] SETCRTC shadow->LFB fb=");
        serial::write_usize(fb_id as usize);
        serial::write_str(" mode=");
        serial::write_usize(mode.width);
        serial::write_byte(b'x');
        serial::write_usize(mode.height);
        serial::write_byte(b'\n');
    }
    Ok(())
}

pub fn set_crtc(crtc_id: u32, fb_id: u32, x: u32, y: u32,
                mode_valid: u32, width: u16, height: u16) -> Result<(), i64> {
    copiar_a_lfb(crtc_id, fb_id, x, y, mode_valid, width, height, true)
}

/// Presentación software acotada: se copia el BO al LFB y SOLO después se
/// encola el evento. No hay interrupción vblank ni garantía de ausencia de
/// tearing; sequence cuenta presentaciones completadas, no refrescos físicos.
pub fn page_flip(id: u32, crtc_id: u32, fb_id: u32, flags: u32,
                 reserved: u32, user_data: u64) -> Result<(), i64> {
    use core::sync::atomic::Ordering;
    if crtc_id != 1 || fb_id == 0 || reserved != 0 || (flags & !1) != 0 { return Err(-22); }
    flags_archivo(id)?;
    if current_fb() == 0 { return Err(-22); }
    if FLIP_BUSY.swap(true, Ordering::Acquire) { return Err(-16); }
    struct FlipGuard;
    impl Drop for FlipGuard {
        fn drop(&mut self) { FLIP_BUSY.store(false, Ordering::Release); }
    }
    let _guard = FlipGuard;
    let reservar = flags & 1 != 0;
    if reservar { reservar_evento(id)?; }
    let mode = *crate::graphics::driver::framebuffer::FB_MODE.lock();
    let result = copiar_a_lfb(crtc_id, fb_id, 0, 0, 1, mode.width as u16, mode.height as u16, false);
    completar_flip(id, user_data, reservar, result.is_ok());
    if result.is_ok() && !FIRST_FLIP_REPORTED.swap(true, Ordering::Relaxed) {
        // Marca informativa de la primera copia real, útil para capturar la
        // pantalla mientras el cliente vive. No implica vblank de hardware.
        serial::write_str("[DRM] PAGE_FLIP copia software completada fb=");
        serial::write_usize(fb_id as usize);
        serial::write_byte(b'\n');
    }
    result
}
