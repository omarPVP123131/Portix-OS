//! Lanzamiento de clientes, copia de buffers y el `WaylandServer` que usa portix-wm.
//!
//! Separado de `real.rs` sin cambios en el código (T-268).

use super::*;

pub(super) fn listener() -> Result<i32, i64> {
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

pub(super) fn spawn_wayland_process(listener_fd: i32, path: &[u8], args: &[&[u8]], full_gui_env: bool, debug_wl: bool) -> Result<i32, i64> {
    spawn_wayland_process_gl(listener_fd, path, args, full_gui_env, debug_wl, false)
}

// [MILESTONE2] gl=true: NO se fuerza GSK_RENDERER=cairo (sesion GTK4 con GL real).
pub(super) fn spawn_wayland_process_gl(listener_fd: i32, path: &[u8], args: &[&[u8]], full_gui_env: bool, debug_wl: bool, gl: bool) -> Result<i32, i64> {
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
    // [MILESTONE2] wp_viewport: rect origen (wl_fixed/256) y tamano destino.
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
    // [MILESTONE2] Hasta 4 clientes simultaneos (slots 0..3): la multiventana real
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
                cl.focused.retain(|f| *f != fd);
                if cl.owner_fd == fd { cl.owner_fd = -1; cl.source = 0; cl.mimes.clear(); }
            }
        }
    }

    /// [T-249] Corta a un cliente al que no se le puede escribir (cola de
    /// salida llena o socket roto) y deja el motivo en el serial. El WM sigue
    /// con los demás.
    fn disconnect_on_send_error(&mut self, n: usize, rc: i64) {
        let (fd, pending_bytes, overflowed) = match self.clients.get(n).and_then(|c| c.as_ref()) {
            Some(c) => (c.fd, c.tx_bytes, c.overflowed),
            None => return,
        };
        let reason = if overflowed || rc == QUEUE_FULL { "cola de salida llena" } else { "error al escribir" };
        println!("[T249-WL-DESCONECTA] slot={} fd={} motivo={} rc={} pendientes={} limite={}",
                 n, fd, reason, rc, pending_bytes, TX_QUEUE_MAX);
        self.close_slot(n);
    }

    /// Resultado de un envío del WM a un cliente: un error desconecta a ese
    /// cliente y no se propaga al bucle.
    fn after_send(&mut self, n: usize, r: Result<bool, i64>) -> Result<bool, i64> {
        match r {
            Ok(v) => Ok(v),
            Err(e) => { self.disconnect_on_send_error(n, e); Ok(false) }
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
                Some(c) if c.overflowed => Err(QUEUE_FULL),
                Some(c) if c.pending() => c.flush(),
                _ => Ok(()),
            };
            if let Err(e) = r {
                self.disconnect_on_send_error(slot, e);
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
            let overflowed = self.clients[slot].as_ref().map(|c| c.overflowed).unwrap_or(false);
            if overflowed || outcome == Err(QUEUE_FULL) {
                self.disconnect_on_send_error(slot, QUEUE_FULL);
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
        // [MILESTONE2] wl_data_source.cancelled pendiente a la fuente anterior
        // (otro cliente tomo el portapapeles). encolar deja rastro TXH; si la
        // cola se llena, la vuelta siguiente desconecta al cliente.
        loop {
            let item = { let c = clip(); if c.cancel_pend.is_empty() { None } else { Some(c.cancel_pend.remove(0)) } };
            let Some((fd, src)) = item else { break };
            let mut sent = false;
            for slot in self.clients.iter_mut().flatten() {
                if slot.fd == fd {
                    let mut out = Vec::new();
                    header(&mut out, src, 2, 8); // wl_data_source.cancelled
                    if slot.encolar(&out).is_ok() {
                        println!("[WL-CLIPBOARD] cancelled source={} ->fd={}", src, fd);
                        sent = true;
                    }
                    break;
                }
            }
            if !sent {
                println!("[WL-CLIPBOARD] cancelled descartado source={} fd={}", src, fd);
            }
            changed = true;
        }
        // [MILESTONE2] Reenvios del portapapeles: fd del destino al dueno (send).
        loop {
            let forward = { let c = clip(); if c.reenvios.is_empty() { None } else { Some(c.reenvios.remove(0)) } };
            let Some((owner_fd, source, mime, fd)) = forward else { break };
            let mut delivered = false;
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
                        delivered = true;
                    }
                    break;
                }
            }
            if !delivered && !self.clients.iter().flatten().any(|c| c.fd == owner_fd) {
                let _ = syscall::sys_close(fd);
            }
            if !delivered { println!("[WL-CLIPBOARD] dueno ausente, transfer descartado"); }
            changed = true;
            let _ = delivered;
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
        self.after_send(n, r)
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
        self.after_send(n, r)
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
        self.after_send(n, r)
    }

    /// Cierre limpio pedido por el WM (boton X): xdg_toplevel.close.
    pub fn request_close_slot(&mut self, n: usize) -> Result<bool, i64> {
        let r = self.request_close_slot_inner(n);
        self.after_send(n, r)
    }
    fn request_close_slot_inner(&mut self, n: usize) -> Result<bool, i64> {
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
        let r = self.request_resize_slot_inner(n, w, h);
        self.after_send(n, r)
    }
    fn request_resize_slot_inner(&mut self, n: usize, w: u32, h: u32) -> Result<bool, i64> {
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
