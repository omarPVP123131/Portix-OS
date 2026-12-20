//! ioctl de DRM: recursos, modos, framebuffers y búferes tontos.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmVersion {
        major: i32, minor: i32, patch: i32,
        // [T-224] Relleno explícito (el que antes ponía el compilador): `Plain` no admite huecos.
        _pad0: u32,
        name_len: u64, name: u64, date_len: u64, date: u64, desc_len: u64, desc: u64,
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmGetCap { capability: u64, value: u64 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmModeInfo {
        clock: u32,
        hdisplay: u16, hsync_start: u16, hsync_end: u16, htotal: u16, hskew: u16,
        vdisplay: u16, vsync_start: u16, vsync_end: u16, vtotal: u16, vscan: u16,
        vrefresh: u32, flags: u32, type_: u32, name: [u8; 32],
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmCardRes {
        fb_ptr: u64, crtc_ptr: u64, connector_ptr: u64, encoder_ptr: u64,
        count_fbs: u32, count_crtcs: u32, count_connectors: u32, count_encoders: u32,
        min_width: u32, max_width: u32, min_height: u32, max_height: u32,
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmConnector {
        encoders_ptr: u64, modes_ptr: u64, props_ptr: u64, prop_values_ptr: u64,
        count_modes: u32, count_props: u32, count_encoders: u32,
        encoder_id: u32, connector_id: u32, connector_type: u32, connector_type_id: u32,
        connection: u32, mm_width: u32, mm_height: u32, subpixel: u32, pad: u32,
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmEncoder { encoder_id: u32, encoder_type: u32, crtc_id: u32, possible_crtcs: u32, possible_clones: u32 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmCrtc {
        connectors_ptr: u64, count_connectors: u32, crtc_id: u32, fb_id: u32,
        x: u32, y: u32, gamma_size: u32, mode_valid: u32, mode: DrmModeInfo,
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmPageFlip { crtc_id: u32, fb_id: u32, flags: u32, reserved: u32, user_data: u64 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmFb { fb_id: u32, width: u32, height: u32, pitch: u32, bpp: u32, depth: u32, handle: u32 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmFb2 {
        fb_id: u32, width: u32, height: u32, pixel_format: u32, flags: u32,
        handles: [u32; 4], pitches: [u32; 4], offsets: [u32; 4], pad: u32,
        modifier: [u64; 4],
    }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmCreateDumb { height: u32, width: u32, bpp: u32, flags: u32, handle: u32, pitch: u32, size: u64 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmMapDumb { handle: u32, pad: u32, offset: u64 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmDestroyDumb { handle: u32 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmGemClose { handle: u32, pad: u32 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmPlaneRes { plane_id_ptr: u64, count_planes: u32, pad: u32 }
}
crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DrmObjProps {
        props_ptr: u64, prop_values_ptr: u64, count_props: u32,
        obj_id: u32, obj_type: u32, pad: u32,
    }
}

const _: [(); 64] = [(); core::mem::size_of::<DrmVersion>()];
const _: [(); 68] = [(); core::mem::size_of::<DrmModeInfo>()];
const _: [(); 64] = [(); core::mem::size_of::<DrmCardRes>()];
const _: [(); 80] = [(); core::mem::size_of::<DrmConnector>()];
const _: [(); 104] = [(); core::mem::size_of::<DrmCrtc>()];
const _: [(); 24] = [(); core::mem::size_of::<DrmPageFlip>()];
const _: [(); 28] = [(); core::mem::size_of::<DrmFb>()];
const _: [(); 104] = [(); core::mem::size_of::<DrmFb2>()];
const _: [(); 32] = [(); core::mem::size_of::<DrmCreateDumb>()];
const _: [(); 16] = [(); core::mem::size_of::<DrmMapDumb>()];
const _: [(); 16] = [(); core::mem::size_of::<DrmPlaneRes>()];
const _: [(); 32] = [(); core::mem::size_of::<DrmObjProps>()];

const DRM_IOCTL_VERSION: u64 = 0xc0406400;
const DRM_IOCTL_GET_CAP: u64 = 0xc010640c;
const DRM_IOCTL_GEM_CLOSE: u64 = 0x40086409;
const DRM_IOCTL_MODE_GETRESOURCES: u64 = 0xc04064a0;
const DRM_IOCTL_MODE_GETCRTC: u64 = 0xc06864a1;
const DRM_IOCTL_MODE_SETCRTC: u64 = 0xc06864a2;
const DRM_IOCTL_MODE_GETENCODER: u64 = 0xc01464a6;
const DRM_IOCTL_MODE_GETCONNECTOR: u64 = 0xc05064a7;
const DRM_IOCTL_MODE_GETFB: u64 = 0xc01c64ad;
const DRM_IOCTL_MODE_ADDFB: u64 = 0xc01c64ae;
const DRM_IOCTL_MODE_RMFB: u64 = 0xc00464af;
const DRM_IOCTL_MODE_PAGE_FLIP: u64 = 0xc01864b0;
const DRM_IOCTL_MODE_ADDFB2: u64 = 0xc06864b8;
const DRM_IOCTL_MODE_CREATE_DUMB: u64 = 0xc02064b2;
const DRM_IOCTL_MODE_MAP_DUMB: u64 = 0xc01064b3;
const DRM_IOCTL_MODE_DESTROY_DUMB: u64 = 0xc00464b4;
const DRM_IOCTL_MODE_GETPLANERESOURCES: u64 = 0xc01064b5;
const DRM_IOCTL_MODE_OBJ_GETPROPERTIES: u64 = 0xc02064b9;

pub(super) fn es_ioctl_drm(request: u64) -> bool {
    matches!(request,
        DRM_IOCTL_VERSION | DRM_IOCTL_GET_CAP | DRM_IOCTL_GEM_CLOSE |
        DRM_IOCTL_MODE_GETRESOURCES | DRM_IOCTL_MODE_GETCRTC | DRM_IOCTL_MODE_SETCRTC |
        DRM_IOCTL_MODE_GETENCODER | DRM_IOCTL_MODE_GETCONNECTOR | DRM_IOCTL_MODE_GETFB |
        DRM_IOCTL_MODE_ADDFB | DRM_IOCTL_MODE_ADDFB2 | DRM_IOCTL_MODE_RMFB | DRM_IOCTL_MODE_PAGE_FLIP |
        DRM_IOCTL_MODE_CREATE_DUMB | DRM_IOCTL_MODE_MAP_DUMB | DRM_IOCTL_MODE_DESTROY_DUMB |
        DRM_IOCTL_MODE_GETPLANERESOURCES | DRM_IOCTL_MODE_OBJ_GETPROPERTIES)
}

fn drm_leer<T: crate::mem::plain::Plain>(arg: usize) -> Result<T, i64> {
    if !verify_user_buffer(arg, core::mem::size_of::<T>()) { return Err(-14); }
    let mut value: T = crate::mem::plain::zeroed();
    let bytes = crate::mem::plain::as_bytes_mut(&mut value);
    let len = bytes.len();
    paging::copy_from_user(bytes, arg, len).map_err(|_| -14i64)?;
    Ok(value)
}

fn drm_escribir<T: crate::mem::plain::Plain>(arg: usize, value: &T) -> i64 {
    if !verify_user_buffer(arg, core::mem::size_of::<T>()) { return -14; }
    let bytes = crate::mem::plain::as_bytes(value);
    if paging::copy_to_user(arg, bytes).is_err() { -14 } else { 0 }
}

fn drm_cadena(ptr: u64, capacity: u64, text: &[u8]) -> i64 {
    if capacity == 0 { return 0; }
    if ptr == 0 || !verify_user_buffer(ptr as usize, capacity as usize) { return -14; }
    // DRM_VERSION devuelve longitudes sin contar el NUL. libdrm reserva
    // longitud + 1, pero pasa solo `longitud` como capacidad en el segundo
    // ioctl y añade el NUL ella misma. Reservar otro byte aquí truncaba el
    // último carácter del nombre ("portix-vbe" -> "portix-vb").
    let n = (capacity as usize).min(text.len());
    if paging::copy_to_user(ptr as usize, &text[..n]).is_err() { return -14; }
    0
}

fn drm_ids(ptr: u64, capacity: u32, ids: &[u32]) -> i64 {
    if ids.is_empty() || (capacity as usize) < ids.len() { return 0; }
    let bytes = crate::mem::plain::slice_as_bytes(ids);
    if ptr == 0 || !verify_user_buffer(ptr as usize, bytes.len()) { return -14; }
    if paging::copy_to_user(ptr as usize, bytes).is_err() { -14 } else { 0 }
}

fn drm_modo() -> Result<DrmModeInfo, i64> {
    let fb = *crate::graphics::driver::framebuffer::FB_MODE.lock();
    if fb.phys == 0 || fb.width == 0 || fb.height == 0 || !matches!(fb.bpp, 24 | 32) { return Err(-19); }
    let w = fb.width as u16;
    let h = fb.height as u16;
    let mut mode = DrmModeInfo {
        clock: (fb.width * fb.height * 60 / 1000) as u32,
        hdisplay: w, hsync_start: w, hsync_end: w, htotal: w, hskew: 0,
        vdisplay: h, vsync_start: h, vsync_end: h, vtotal: h, vscan: 0,
        vrefresh: 60, flags: 0, type_: (1 << 6) | (1 << 3), name: [0; 32],
    };
    let name = alloc::format!("{}x{}", fb.width, fb.height);
    let n = name.len().min(mode.name.len() - 1);
    mode.name[..n].copy_from_slice(&name.as_bytes()[..n]);
    Ok(mode)
}

pub(super) fn sys_drm_ioctl(file_id: u32, request: u64, arg: usize) -> i64 {
    if !crate::drivers::gpu::drm_device::disponible() { return -19; }
    match request {
        DRM_IOCTL_VERSION => {
            let mut v = match drm_leer::<DrmVersion>(arg) { Ok(v) => v, Err(e) => return e };
            v.major = 1; v.minor = 0; v.patch = 0;
            let name = b"portix-vbe";
            let date = b"20261105";
            let desc = b"Portix firmware framebuffer dumb KMS";
            v.name_len = name.len() as u64; v.date_len = date.len() as u64; v.desc_len = desc.len() as u64;
            let rc = drm_cadena(v.name, match drm_leer::<DrmVersion>(arg) { Ok(old) => old.name_len, Err(e) => return e }, name);
            if rc != 0 { return rc; }
            let old = match drm_leer::<DrmVersion>(arg) { Ok(old) => old, Err(e) => return e };
            let rc = drm_cadena(v.date, old.date_len, date); if rc != 0 { return rc; }
            let rc = drm_cadena(v.desc, old.desc_len, desc); if rc != 0 { return rc; }
            drm_escribir(arg, &v)
        }
        DRM_IOCTL_GET_CAP => {
            let mut cap = match drm_leer::<DrmGetCap>(arg) { Ok(v) => v, Err(e) => return e };
            cap.value = match cap.capability { 1 => 1, 3 => 24, 4 => 1, _ => return -22 };
            drm_escribir(arg, &cap)
        }
        DRM_IOCTL_MODE_OBJ_GETPROPERTIES => {
            let mut p = match drm_leer::<DrmObjProps>(arg) { Ok(v) => v, Err(e) => return e };
            let valid = p.obj_id == 1 && matches!(p.obj_type, 0xcccccccc | 0xc0c0c0c0);
            if !valid { return -2; }
            // El backend VBE legacy todavia no expone propiedades KMS.
            p.count_props = 0;
            drm_escribir(arg, &p)
        }
        DRM_IOCTL_MODE_GETPLANERESOURCES => {
            let mut p = match drm_leer::<DrmPlaneRes>(arg) { Ok(v) => v, Err(e) => return e };
            // SETCRTC es la ruta legacy real; no hay planos universales que enumerar.
            p.count_planes = 0;
            drm_escribir(arg, &p)
        }
        DRM_IOCTL_MODE_GETRESOURCES => {
            let mut r = match drm_leer::<DrmCardRes>(arg) { Ok(v) => v, Err(e) => return e };
            let fbs = crate::drivers::gpu::drm_device::fb_ids();
            let crtcs = [1u32]; let connectors = [1u32]; let encoders = [1u32];
            let rc = drm_ids(r.fb_ptr, r.count_fbs, &fbs); if rc != 0 { return rc; }
            let rc = drm_ids(r.crtc_ptr, r.count_crtcs, &crtcs); if rc != 0 { return rc; }
            let rc = drm_ids(r.connector_ptr, r.count_connectors, &connectors); if rc != 0 { return rc; }
            let rc = drm_ids(r.encoder_ptr, r.count_encoders, &encoders); if rc != 0 { return rc; }
            let fb = *crate::graphics::driver::framebuffer::FB_MODE.lock();
            r.count_fbs = fbs.len() as u32; r.count_crtcs = 1; r.count_connectors = 1; r.count_encoders = 1;
            r.min_width = fb.width as u32; r.max_width = fb.width as u32;
            r.min_height = fb.height as u32; r.max_height = fb.height as u32;
            drm_escribir(arg, &r)
        }
        DRM_IOCTL_MODE_GETCONNECTOR => {
            let old = match drm_leer::<DrmConnector>(arg) { Ok(v) => v, Err(e) => return e };
            if old.connector_id != 1 { return -2; }
            let mode = match drm_modo() { Ok(v) => v, Err(e) => return e };
            let mut c = old;
            c.encoder_id = 1; c.connector_type = 15; c.connector_type_id = 1;
            c.connection = 1; c.mm_width = 0; c.mm_height = 0; c.subpixel = 0; c.pad = 0;
            if old.count_modes >= 1 {
                if old.modes_ptr == 0 { return -14; }
                let rc = drm_escribir(old.modes_ptr as usize, &mode); if rc != 0 { return rc; }
            }
            let rc = drm_ids(old.encoders_ptr, old.count_encoders, &[1]); if rc != 0 { return rc; }
            c.count_modes = 1; c.count_props = 0; c.count_encoders = 1;
            drm_escribir(arg, &c)
        }
        DRM_IOCTL_MODE_GETENCODER => {
            let old = match drm_leer::<DrmEncoder>(arg) { Ok(v) => v, Err(e) => return e };
            if old.encoder_id != 1 { return -2; }
            let e = DrmEncoder { encoder_id: 1, encoder_type: 5, crtc_id: 1, possible_crtcs: 1, possible_clones: 0 };
            drm_escribir(arg, &e)
        }
        DRM_IOCTL_MODE_GETCRTC => {
            let old = match drm_leer::<DrmCrtc>(arg) { Ok(v) => v, Err(e) => return e };
            if old.crtc_id != 1 { return -2; }
            let mode = match drm_modo() { Ok(v) => v, Err(e) => return e };
            let c = DrmCrtc { connectors_ptr: 0, count_connectors: 0, crtc_id: 1,
                fb_id: crate::drivers::gpu::drm_device::current_fb(), x: 0, y: 0,
                gamma_size: 0, mode_valid: 1, mode };
            drm_escribir(arg, &c)
        }
        DRM_IOCTL_MODE_SETCRTC => {
            let c = match drm_leer::<DrmCrtc>(arg) { Ok(v) => v, Err(e) => return e };
            if c.count_connectors != 1 || c.connectors_ptr == 0 { return -22; }
            let connector = match drm_leer::<u32>(c.connectors_ptr as usize) { Ok(v) => v, Err(e) => return e };
            if connector != 1 { return -2; }
            match crate::drivers::gpu::drm_device::set_crtc(c.crtc_id, c.fb_id, c.x, c.y,
                c.mode_valid, c.mode.hdisplay, c.mode.vdisplay) {
                Ok(()) => 0,
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_PAGE_FLIP => {
            let f = match drm_leer::<DrmPageFlip>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::page_flip(file_id, f.crtc_id, f.fb_id, f.flags, f.reserved, f.user_data) {
                Ok(()) => 0,
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_ADDFB => {
            let f = match drm_leer::<DrmFb>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::add_fb(f.handle, f.width, f.height, f.pitch, f.bpp, f.depth) {
                Ok(n) => drm_escribir(arg, &DrmFb { fb_id: n.id, width: n.width, height: n.height,
                    pitch: n.pitch, bpp: n.bpp, depth: n.depth, handle: n.handle }),
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_ADDFB2 => {
            let mut f = match drm_leer::<DrmFb2>(arg) { Ok(v) => v, Err(e) => return e };
            let linear = f.flags == 0 || (f.flags == 2 && f.modifier.iter().all(|&m| m == 0));
            let one_plane = f.handles[1..].iter().all(|&v| v == 0)
                && f.pitches[1..].iter().all(|&v| v == 0)
                && f.offsets.iter().all(|&v| v == 0);
            if f.pixel_format != 0x34325258 || !linear || !one_plane { return -22; }
            match crate::drivers::gpu::drm_device::add_fb(
                f.handles[0], f.width, f.height, f.pitches[0], 32, 24) {
                Ok(n) => { f.fb_id = n.id; drm_escribir(arg, &f) },
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_GETFB => {
            let f = match drm_leer::<DrmFb>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::get_fb(f.fb_id) {
                Ok(n) => drm_escribir(arg, &DrmFb { fb_id: n.id, width: n.width, height: n.height,
                    pitch: n.pitch, bpp: n.bpp, depth: n.depth, handle: n.handle }),
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_RMFB => {
            let id = match drm_leer::<u32>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::rm_fb(id) { Ok(()) => 0, Err(e) => e }
        }
        DRM_IOCTL_MODE_CREATE_DUMB => {
            let c = match drm_leer::<DrmCreateDumb>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::create_dumb(c.width, c.height, c.bpp, c.flags) {
                Ok(n) => drm_escribir(arg, &DrmCreateDumb { height: n.height, width: n.width, bpp: n.bpp,
                    flags: 0, handle: n.handle, pitch: n.pitch, size: n.size }),
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_MAP_DUMB => {
            let m = match drm_leer::<DrmMapDumb>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::map_dumb(m.handle) {
                Ok(offset) => drm_escribir(arg, &DrmMapDumb { handle: m.handle, pad: 0, offset }),
                Err(e) => e,
            }
        }
        DRM_IOCTL_MODE_DESTROY_DUMB => {
            let d = match drm_leer::<DrmDestroyDumb>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::destroy_dumb(d.handle) { Ok(()) => 0, Err(e) => e }
        }
        DRM_IOCTL_GEM_CLOSE => {
            let d = match drm_leer::<DrmGemClose>(arg) { Ok(v) => v, Err(e) => return e };
            match crate::drivers::gpu::drm_device::destroy_dumb(d.handle) { Ok(()) => 0, Err(e) => e }
        }
        _ => -22,
    }
}
