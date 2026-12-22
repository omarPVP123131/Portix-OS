//! Estado de un cliente Wayland: cola de salida, objetos, superficies, foco y entrada.
//!
//! Separado de `real.rs` sin cambios en el código (T-268).

use super::*;

impl Client {
    pub(super) fn new(fd: i32, once: bool) -> Self {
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
            tx: alloc::collections::VecDeque::new(), tx_bytes: 0, overflowed: false,
        }
    }

    pub(super) fn gc_pools(&mut self) {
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

    pub(super) fn cleanup(&mut self) {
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
    /// cola pasaría de TX_QUEUE_MAX, el cliente queda marcado como
    /// desbordado, se devuelve QUEUE_FULL y quien lo atiende lo desconecta.
    pub(super) fn encolar(&mut self, bytes: &[u8]) -> Result<(), i64> {
        self.encolar_fd(bytes, -1)
    }

    /// Como `encolar`, con un descriptor que viaja con el primer byte. La
    /// cola se queda con `fd` (lo cierra al enviarlo o al descartarlo).
    pub(super) fn encolar_fd(&mut self, bytes: &[u8], fd: i32) -> Result<(), i64> {
        log_txh(self.fd, bytes);
        if self.overflowed || self.tx_bytes + bytes.len() > TX_QUEUE_MAX {
            if !self.overflowed {
                println!("[T249-QUEUE-FULL] fd={} pendientes={} nuevos={} limite={}",
                         self.fd, self.tx_bytes, bytes.len(), TX_QUEUE_MAX);
            }
            self.overflowed = true;
            if fd >= 0 { let _ = syscall::sys_close(fd); }
            return Err(QUEUE_FULL);
        }
        self.tx_bytes += bytes.len();
        self.tx.push_back(PendingWrite { data: bytes.to_vec(), written: 0, fd });
        self.flush()
    }

    /// Escribe lo encolado hasta que el socket no admita más (EAGAIN). Un
    /// error del socket (el cliente cerró) se devuelve tal cual.
    pub(super) fn flush(&mut self) -> Result<(), i64> {
        while let Some(p) = self.tx.front_mut() {
            let n = send_once(self.fd, &p.data[p.written..], p.fd);
            if n > 0 {
                let n = n as usize;
                p.written += n;
                self.tx_bytes -= n;
                if p.fd >= 0 { let _ = syscall::sys_close(p.fd); p.fd = -1; }
                if p.written >= p.data.len() { self.tx.pop_front(); }
                continue;
            }
            if n == -4 { continue; }
            if n == -11 || n == 0 { return Ok(()); }
            return Err(n);
        }
        Ok(())
    }

    pub(super) fn pending(&self) -> bool { !self.tx.is_empty() }

    pub(super) fn kind(&self, id: u32) -> Option<Kind> {
        self.objects.iter().find(|o| o.id == id).map(|o| o.kind)
    }
    pub(super) fn add(&mut self, id: u32, kind: Kind) {
        if id == 0 || self.kind(id).is_some() { self.failed = true; return; }
        self.objects.push(Obj { id, kind });
    }
    pub(super) fn remove(&mut self, id: u32) { self.objects.retain(|o| o.id != id); }

    pub(super) fn globals(&self, registry: u32) -> Vec<u8> {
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

    pub(super) fn bind(&mut self, args: &mut Args<'_>, fb: &Framebuffer) -> Option<Vec<u8>> {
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
                // [MILESTONE2] wl_data_device_manager v3: sin eventos al enlazar.
            }
            Kind::XdgWmBase => {
                // [MILESTONE2] xdg_wm_base v2-v6 negociado por el cliente (Qt6 pide v6):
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

    pub(super) fn surface_index(&self, id: u32) -> Option<usize> {
        self.surfaces.iter().position(|s| s.id == id)
    }

    /// Complete a skipped frame: release the replaced buffer if any, exactly
    /// like the tail of `render`, so buffer pools never stall.
    fn release_only(&self, previous: Option<u32>, buffer_id: u32) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        if let Some(prev) = previous {
            if prev != buffer_id && self.kind(prev).is_some() {
                header(&mut out, prev, 0, 8); // wl_buffer.release
            }
        }
        Some(out)
    }

    pub(super) fn configure(&mut self, surface_id: u32) -> Option<Vec<u8>> {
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
            put32(&mut out, DECORATION_SERVER_SIDE);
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
    pub(super) fn configure_decoration(&mut self, decoration: u32, requested: u32) -> Option<Vec<u8>> {
        let i = self.surfaces.iter().position(|s| s.decoration == decoration)?;
        let (configured, xdg, toplevel) = {
            let s = &self.surfaces[i];
            (s.configured, s.xdg, s.toplevel)
        };
        println!("[T181-DECO] toplevel={} pedido={} modo=server_side", toplevel, requested);
        let mut out = Vec::new();
        if !configured || xdg == 0 { return Some(out); }
        self.serial = self.serial.wrapping_add(1);
        header(&mut out, decoration, 0, 12);
        put32(&mut out, DECORATION_SERVER_SIDE);
        header(&mut out, xdg, 0, 12);
        put32(&mut out, self.serial);
        Some(out)
    }

    pub(super) fn render(&mut self, surface_id: u32, fb: &Framebuffer, draw: bool) -> Option<Vec<u8>> {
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
            None => return self.release_only(previous_buffer, buffer_id),
        };
        let pool = match self.pools.iter().find(|p| p.id == b.pool) {
            Some(p) => p,
            None => return self.release_only(previous_buffer, buffer_id),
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
            println!("[T006-FRAME] seq={} surface={} buffer={} {}x{} formato={} hash={} no_uniform={}",
                     self.frames, surface_id, buffer_id, b.width, b.height, b.format, hash, nonuniform);
        }
        if let Some((key_seq, previous_hash)) = input_frame {
            println!("[T006-INPUT-FRAME] tecla={} frame={} hash={} hash_previous={} no_uniform=true",
                     key_seq, self.frames, hash, previous_hash);
        }
        if let Some((btn_seq, previous_hash)) = button_frame {
            println!("[T006-BUTTON-FRAME] boton={} frame={} hash={} hash_previous={} no_uniform=true",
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
            println!("[T006-UNIFORM] frame={} de un solo color: se compone; la ventana espera a uno no uniforme",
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

    // [MILESTONE2] Entrega la seleccion vigente a ESTE cliente si esta enfocado:
    // data_offer + offer(mime)* + selection en su wl_data_device.
    fn deliver_selection(&mut self) -> Result<bool, i64> {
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

    pub(super) fn set_focus(&mut self, active: bool) -> Result<bool, i64> {
        if !active {
            if !self.focused || self.keyboard == 0 { return Ok(false); }
            let serial = self.next_serial();
            let mut out = Vec::new();
            header(&mut out, self.keyboard, 2, 16); // wl_keyboard.leave
            put32(&mut out, serial);
            put32(&mut out, self.focus_surface);
            self.focused = false;
            clip().focused.retain(|f| *f != self.fd);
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
        { let c = clip(); if !c.focused.contains(&self.fd) { c.focused.push(self.fd); } }
        self.encolar(&out)?;
        let _ = self.deliver_selection()?;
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

    pub(super) fn key_char(&mut self, ch: char) -> Result<bool, i64> {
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

    pub(super) fn pointer_input(&mut self, mx: i32, my: i32, x0: i32, y0: i32,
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

    pub(super) fn configure_popup(&mut self, surface_id: u32) -> Option<Vec<u8>> {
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

    pub(super) fn commit_overlay(&mut self, surface_id: u32, draw: bool) -> Option<Vec<u8>> {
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

    pub(super) fn commit_plain(&mut self, surface_id: u32) -> Option<Vec<u8>> {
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
}
