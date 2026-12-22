//! Peticiones del protocolo de un cliente (`request`) y su lectura del socket.
//!
//! Separado de `real.rs` sin cambios en el código (T-268).

use super::*;

impl Client {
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
                // [MILESTONE2] wl_data_source.cancelled a la fuente anterior cuando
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
                let offer_owner = clip().offers.iter()
                    .find(|(oid, dfd, _)| *oid == id && *dfd == self.fd)
                    .map(|(_, _, src)| *src);
                match offer_owner {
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
                self.configure_decoration(deco, 0)
            }
            (Kind::ToplevelDecoration, 0) => { // destroy
                self.remove(id);
                if let Some(s) = self.surfaces.iter_mut().find(|s| s.decoration == id) {
                    s.decoration = 0;
                }
                Some(Vec::new())
            }
            (Kind::ToplevelDecoration, 1) => { // set_mode(mode): 1 client_side, 2 server_side
                let mode = a.u32()?;
                if mode != 1 && mode != 2 { self.failed = true; return None; }
                self.configure_decoration(id, mode)
            }
            (Kind::ToplevelDecoration, 2) => self.configure_decoration(id, 0), // unset_mode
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
                let sent = match keymap_memfd(keyboard) {
                    Ok((fd, event)) => self.encolar_fd(&event, fd),
                    Err(e) => Err(e),
                };
                if let Err(e) = sent {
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

    pub(super) fn parse(&mut self, fb: &Framebuffer, draw: bool) -> Result<bool, i64> {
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

    pub(super) fn receive(&mut self) -> Result<bool, i64> {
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
        let fds_before = self.fds.len();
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
        if self.fds.len() != fds_before {
            println!("[CLIP-FDS] fd={} recvmsg n={} control={} fds={} ({} nuevos)",
                     self.fd, n, total, self.fds.len(), self.fds.len() - fds_before);
        }
        Ok(true)
    }
}
