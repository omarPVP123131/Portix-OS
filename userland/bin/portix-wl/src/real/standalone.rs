//! El servidor autónomo de `portix-wl --serve` y la simulación del bucle del WM.
//!
//! Separado de `real.rs` sin cambios en el código (T-268).

use super::*;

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
        let pending = client.as_ref().unwrap().pending();
        let mut p = PollFd { fd, events: if pending { POLLIN | POLLOUT } else { POLLIN }, revents: 0 };
        let rc = syscall::sys_poll(&mut p, 1, 1000);
        if rc < 0 && rc != -4 { return 1; }
        if pending {
            let c = client.as_mut().unwrap();
            if let Err(e) = c.flush() {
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
                if !c.pending() || c.flush().is_err() { break; }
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
    let start = monotonic_ms();
    let mut previous = start;
    let mut max_iteration_ms = 0u32;
    let mut iterations = 0u64;
    let mut had_clients = false;
    let mut empty_since: Option<u32> = None;
    loop {
        if let Err(e) = server.poll(&fb) {
            println!("[T249-SIM] protocolo rc={}", e);
        }
        let x = 10 + (iterations & 1) as i32;
        for slot in 0..4usize {
            if let Err(e) = server.slot_pointer_input(slot, x, 10, 0, 0, false, true) {
                println!("[T249-SIM] puntero slot={} rc={}", slot, e);
            }
        }
        iterations += 1;
        let now = monotonic_ms();
        max_iteration_ms = max_iteration_ms.max(now.wrapping_sub(previous));
        previous = now;
        if server.has_client() {
            had_clients = true;
            empty_since = None;
        } else if had_clients {
            match empty_since {
                None => empty_since = Some(now),
                Some(t) if now.wrapping_sub(t) >= 300 => break,
                Some(_) => {}
            }
        }
        if now.wrapping_sub(start) > 60_000 {
            println!("[T249-SIM] tope de 60 s vueltas={} vuelta_max_ms={}", iterations, max_iteration_ms);
            server.shutdown();
            return 1;
        }
        yield_now();
    }
    println!("[T249-SIM] fin vueltas={} vuelta_max_ms={}", iterations, max_iteration_ms);
    server.shutdown();
    0
}
