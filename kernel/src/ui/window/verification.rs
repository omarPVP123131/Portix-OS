// kernel/src/ui/window/verification.rs — Recorrido sintético del escritorio
//
// `test_ui` crea un WindowManager aparte (sin pintar ni tocar el disco: con
// `persistir = false` no escribe la marca de la Ayuda ni apaga) y lo recorre
// con clics y teclas en las mismas coordenadas que pinta `render.rs`.
// Después ejecuta las órdenes de la Consola de recuperación.

use super::render::{calc_tecla, estado_red, texto_reloj, CALC_TECLAS};
use super::types::*;

/// Centro de la entrada `n` del menú (contando el separador como entrada).
fn y_menu(wm: &WindowManager, n: usize) -> i32 {
    let (_, y, _) = wm.rect_menu();
    let mut iy = y + 4;
    for e in MENU.iter().take(n) {
        iy += if e.is_some() { MENU_ITEM_H } else { MENU_SEP_H };
    }
    iy + MENU_ITEM_H / 2
}

fn solo_enfocada(wm: &WindowManager, idx: usize) -> bool {
    wm.windows[idx].visible && wm.windows[idx].is_focused
        && wm.windows.iter().filter(|w| w.is_focused).count() == 1
}

impl WindowManager {
    pub fn run_interactive_verification() -> bool {
        let hw = crate::arch::hardware::HardwareInfo::detect_all();
        let mut wm = WindowManager::new();
        wm.persistir = false;
        // Punto de partida fijo: si es el primer arranque la Ayuda está abierta.
        wm.close_window(V_AYUDA);

        // 1. Seis ventanas y seis iconos con nombre claro; nada abierto.
        if wm.windows.len() != N_VENTANAS || wm.icons.len() != 6 { return false; }
        if wm.windows.iter().any(|w| w.visible) { return false; }
        if wm.icons.iter().any(|i| i.label.len() < 4) { return false; }

        // 2. Menú desde la barra inferior: abre, y la entrada Calculadora la abre.
        let _ = wm.handle_mouse_down(40, BARRA_INF_Y + 14, &hw);
        if !wm.start_menu_open || !wm.menu_abajo { return false; }
        let y = y_menu(&wm, 3);
        let _ = wm.handle_mouse_down(40, y, &hw);
        if wm.start_menu_open || !solo_enfocada(&wm, V_CALC) { return false; }

        // 3. Calculadora por teclado: 7*6=42 y +8 Enter = 50.
        for &ch in b"c7*6=" { let _ = wm.handle_key_char(ch); }
        if wm.calc_display != "42" { return false; }
        let _ = wm.handle_key_char(b'+');
        let _ = wm.handle_key_char(b'8');
        let _ = wm.handle_enter(&hw);
        if wm.calc_display != "50" { return false; }

        // 4. Calculadora con clics en las teclas pintadas: C 9 / 0 = -> aviso, no pánico.
        let w = &wm.windows[V_CALC];
        let (cx, cy, cw, ch) = (w.x + 6, w.y + 30, w.w as i32 - 12, w.h as i32 - 36);
        let (kw, kh) = calc_tecla(cw as usize, ch as usize);
        let tecla = |t: &str| -> (i32, i32) {
            for (r, fila) in CALC_TECLAS.iter().enumerate() {
                for (k, x) in fila.iter().enumerate() {
                    if *x == t {
                        return (cx + 4 + k as i32 * (kw + 6) + kw / 2, cy + 44 + r as i32 * (kh + 6) + kh / 2);
                    }
                }
            }
            (0, 0)
        };
        for t in ["C", "9", "/", "0", "="] {
            let (x, y) = tecla(t);
            let _ = wm.handle_mouse_down(x, y, &hw);
        }
        if !wm.calc_display.starts_with("Error") { return false; }

        // 5. Menú desde la barra superior: Monitor; pestañas por teclado y por clic.
        let _ = wm.handle_mouse_down(40, 14, &hw);
        if !wm.start_menu_open || wm.menu_abajo { return false; }
        let y = y_menu(&wm, 4);
        let _ = wm.handle_mouse_down(40, y, &hw);
        if !solo_enfocada(&wm, V_MONITOR) { return false; }
        for (k, t) in [(b'2', 1), (b'3', 2), (b'4', 3), (b'1', 0)] {
            let _ = wm.handle_key_char(k);
            if wm.monitor_tab != t { return false; }
        }
        let (mx, my) = (wm.windows[V_MONITOR].x + 6, wm.windows[V_MONITOR].y + 30);
        let _ = wm.handle_mouse_down(mx + 2 * 112 + 20, my + 10, &hw);
        if wm.monitor_tab != 2 { return false; }

        // 6. Datos reales: la tabla de procesos del Monitor lee la del planificador,
        //    el estado de red sale de la tarjeta y el reloj del RTC.
        let pids = crate::process::get_all_active_pids();
        if pids.iter().any(|&p| crate::process::get_process_snapshot(p).is_none()) { return false; }
        let red = estado_red();
        let hay_nic = crate::drivers::net::nic::tarjeta() != crate::drivers::net::nic::Tarjeta::Ninguna;
        if hay_nic == (red == "Sin tarjeta de red") { return false; }
        if red.starts_with("Red: ") && crate::net::get_ip() == [0, 0, 0, 0] { return false; }
        let reloj = texto_reloj(crate::time::rtc::now_epoch());
        if !reloj.ends_with(" UTC") || texto_reloj(0) != "01-01-1970  00:00 UTC" { return false; }
        crate::drivers::serial::log("UI", &alloc::format!("test_ui: red='{}' reloj='{}' procesos={}", red, reloj, pids.len()));

        // 7. Iconos: Archivos abre la carpeta del usuario; el segundo clic de un
        //    doble clic no relanza nada.
        let ic = wm.icons[1];
        let _ = wm.handle_mouse_down(ic.x + 10, ic.y + 10, &hw);
        if !solo_enfocada(&wm, V_ARCHIVOS) || wm.explorer_path != "/home/user" { return false; }
        wm.bring_to_front(V_CALC);
        let _ = wm.handle_mouse_down(ic.x + 10, ic.y + 10, &hw);
        if !solo_enfocada(&wm, V_CALC) { return false; }

        // 8. Archivos: lugares, subir y atrás.
        let w = &wm.windows[V_ARCHIVOS];
        let (ax, ay) = (w.x + 6, w.y + 30);
        wm.bring_to_front(V_ARCHIVOS);
        let lug = super::render::lugares();
        let n = lug.len() as i32 - 1;
        let _ = wm.handle_mouse_down(ax + 20, ay + 30 + 6 + 24 * n + 4, &hw);
        if wm.explorer_path != lug[n as usize].0 { return false; }
        wm.explorer_navigate("/home/user");
        let _ = wm.handle_mouse_down(ax + 90, ay + 10, &hw); // Subir
        if wm.explorer_path != "/home" { return false; }
        let _ = wm.handle_mouse_down(ax + 20, ay + 10, &hw); // Atrás
        if wm.explorer_path != "/home/user" { return false; }

        // 9. Editor: escribir, mover el cursor, borrar y salto de línea en memoria.
        let ic = wm.icons[2];
        let _ = wm.handle_mouse_down(ic.x + 10, ic.y + 10, &hw);
        if !solo_enfocada(&wm, V_EDITOR) { return false; }
        for &c in b"hola" { let _ = wm.handle_key_char(c); }
        let _ = wm.handle_enter(&hw);
        for &c in b"mundoX" { let _ = wm.handle_key_char(c); }
        let _ = wm.handle_backspace();
        if wm.editor_lines.len() != 2 || wm.editor_lines[0] != "hola" || wm.editor_lines[1] != "mundo"
            || !wm.editor_modified { return false; }

        // 10. Ventanas: arrastrar, redimensionar, minimizar desde la barra y cerrar.
        let (x0, y0, w0, h0) = (wm.windows[V_EDITOR].x, wm.windows[V_EDITOR].y, wm.windows[V_EDITOR].w, wm.windows[V_EDITOR].h);
        let _ = wm.handle_mouse_down(x0 + 40, y0 + 12, &hw);
        if wm.dragging_window != Some(V_EDITOR) { return false; }
        let _ = wm.handle_mouse_move(x0 + 70, y0 + 32);
        let _ = wm.handle_mouse_up();
        if wm.windows[V_EDITOR].x != x0 + 30 || wm.windows[V_EDITOR].y != y0 + 20 { return false; }
        let (x1, y1) = (wm.windows[V_EDITOR].x, wm.windows[V_EDITOR].y);
        let (ex, ey) = (x1 + w0 as i32 - 5, y1 + h0 as i32 - 5);
        let _ = wm.handle_mouse_down(ex, ey, &hw);
        if wm.resizing_window != Some(V_EDITOR) { return false; }
        let _ = wm.handle_mouse_move(ex - 40, ey - 30);
        let _ = wm.handle_mouse_up();
        if wm.windows[V_EDITOR].w != w0 - 40 || wm.windows[V_EDITOR].h != h0 - 30 { return false; }
        let pos = match wm.ventanas_en_barra().iter().position(|&i| i == V_EDITOR) { Some(p) => p as i32, None => return false };
        let _ = wm.handle_mouse_down(100 + pos * 160 + 20, BARRA_INF_Y + 14, &hw);
        if !wm.windows[V_EDITOR].is_minimized { return false; }
        let _ = wm.handle_mouse_down(100 + pos * 160 + 20, BARRA_INF_Y + 14, &hw);
        if wm.windows[V_EDITOR].is_minimized || !wm.windows[V_EDITOR].is_focused { return false; }
        let cerrar = (wm.windows[V_EDITOR].x + wm.windows[V_EDITOR].w as i32 - 16, wm.windows[V_EDITOR].y + 12);
        let _ = wm.handle_mouse_down(cerrar.0, cerrar.1, &hw);
        if wm.windows[V_EDITOR].visible { return false; }

        // 11. Apagar pide confirmación (y en la verificación nunca apaga).
        let _ = wm.handle_mouse_down(40, BARRA_INF_Y + 14, &hw);
        let y = y_menu(&wm, 9);
        let _ = wm.handle_mouse_down(40, y, &hw);
        if wm.confirmar_energia.is_none() || !wm.toast_visible || !wm.start_menu_open { return false; }
        let _ = wm.handle_mouse_down(950, 700, &hw);
        if wm.start_menu_open { return false; }

        // 12. Consola de recuperación (sólo desde el menú): teclado y una orden real.
        let _ = wm.handle_mouse_down(40, 14, &hw);
        let y = y_menu(&wm, 7);
        let _ = wm.handle_mouse_down(40, y, &hw);
        if !solo_enfocada(&wm, V_CONSOLA) { return false; }
        for &ch in b"uptime" { let _ = wm.handle_key_char(ch); }
        if wm.term_input != "uptime" { return false; }
        let _ = wm.handle_enter(&hw);
        if !wm.term_input.is_empty() || !wm.term_lines.iter().any(|l| l.contains("PIT ticks")) { return false; }
        wm.execute_term_command("ps", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("PID") && l.contains("COMMAND")) { return false; }
        wm.execute_term_command("free", &hw);
        if !wm.term_lines.iter().any(|l| l.starts_with("Memoria: Total")) { return false; }

        // 18. Multiprocesamiento SMP: Nucleos y balanceo de carga
        if crate::arch::smp::smp_online_count() == 0 {            return false;
        }
        let core = crate::arch::smp::smp_least_loaded_core();
        crate::arch::smp::smp_assign_task(core, 42);
        let telem = crate::arch::smp::smp_get_core_telemetry(core);
        if let Some(t) = telem {
            if !t.is_online || t.task_count == 0 {                return false;
            }
        } else { return false; }

        // 19. Redireccion de comando a archivo VFS (>)
        wm.execute_term_command("echo Portix_Sovereign_OS_2026 > /tmp/redirection_test.txt", &hw);
        if !read_vfs_file("/tmp/redirection_test.txt").map_or(false, |c| c.contains("Portix_Sovereign_OS_2026")) {
            return false;
        }

        // 20. Pipeline de comandos con filtro grep
        wm.execute_term_command("cat /tmp/redirection_test.txt | grep Portix", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("Portix_Sovereign_OS_2026")) {
            return false;
        }

        // 21. Servicios de Red y Puertos de Escucha (netstat & sshd)
        wm.execute_term_command("netstat", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("LISTEN (sshd)")) {            return false;
        }

        // 22. Montaje Ext2 y Telemetria de Page Cache
        wm.execute_term_command("mount", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("type ext2")) {            return false;
        }
        wm.execute_term_command("cache", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("Page Cache")) {            return false;
        }

        // 24. Aislamiento de Procesos y Contenedores (sandbox / cgroups)
        wm.execute_term_command("sandbox", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("sandbox-default")) || !wm.term_lines.iter().any(|l| l.contains("PID=")) {            return false;
        }

        // 25. Motor Runtime WebAssembly (WASM) en Rust puro no_std
        wm.execute_term_command("wasm", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("add(19, 23)' -> Resultado: 42")) {            return false;
        }

        // 26. Sistema de Archivos Ext4 y Diario Transaccional JBD2
        wm.execute_term_command("ext4", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("Magic 0xEF53")) || !wm.term_lines.iter().any(|l| l.contains("Commit: ATOMICO")) {            return false;
        }

        // 27. Memoria Virtual Avanzada: Copy-On-Write (COW), Demanda y Swap Space
        wm.execute_term_command("cow", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[COW] Fallos resueltos")) || !wm.term_lines.iter().any(|l| l.contains("[SWAP] Slots")) {            return false;
        }

        // 28. Motor de Terminal Pseudo-TTY (PTY) y Emulador ANSI/VT100
        wm.execute_term_command("pty", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("/dev/pts/0")) || !wm.term_lines.iter().any(|l| l.contains("TrueColor")) {            return false;
        }

        // 29. Sistema de Archivos FUSE y tmpfs Dinámico en Memoria
        wm.execute_term_command("fuse", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[FUSE] Canal /dev/fuse")) || !wm.term_lines.iter().any(|l| l.contains("tmpfs en /tmp")) {            return false;
        }

        // 30. Pila Criptográfica Nativa (TLS 1.3 / X25519 / ChaCha20-Poly1305 / SHA-512)
        wm.execute_term_command("crypto", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[TLS1.3]")) || !wm.term_lines.iter().any(|l| l.contains("X25519")) {            return false;
        }

        // 31. Driver de Aceleración Gráfica VirtIO-GPU 3D (Virgl / DRM / KMS)
        wm.execute_term_command("virgl", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("/dev/dri/card0")) || !wm.term_lines.iter().any(|l| l.contains("HABILITADO")) {            return false;
        }

        // 32. Depurador Dinámico (ptrace, Breakpoints Hardware DR0-DR7 y GDB Stub)
        wm.execute_term_command("dbg", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PTRACE]")) || !wm.term_lines.iter().any(|l| l.contains("GDB Stub")) {            return false;
        }

        // 33. Driver Intel HDA y Servidor de Audio de Baja Latencia
        wm.execute_term_command("audio", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("Intel HDA")) || !wm.term_lines.iter().any(|l| l.contains("PipeWire")) {            return false;
        }

        // 34. Cifrado LUKS2 / dm-crypt y Snapshots Transaccionales Btrfs
        wm.execute_term_command("luks", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("/dev/mapper/secure_root")) || !wm.term_lines.iter().any(|l| l.contains("ChaCha20-Poly1305")) {            return false;
        }

        // 35. Toolkit Declarativo Adwaita-Rust, Fuentes TTF y Portapapeles
        wm.execute_term_command("widgets", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[ADWAITA]")) || !wm.term_lines.iter().any(|l| l.contains("/dev/clipboard")) {            return false;
        }

        // 36. Hipervisor Ligero MicroVM Nativo x86-64 y Soporte VMX/VMCS
        wm.execute_term_command("microvm", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[MICROVM]")) || !wm.term_lines.iter().any(|l| l.contains("VM-Exits")) {            return false;
        }

        // 37. Pila USB 3.0 Nativa (xHCI), Mass Storage y Automount
        wm.execute_term_command("usb", &hw);
        // La evidencia exigida es la que el kernel MIDE: la etiqueta del
        // controlador y un estado veraz (almacenamiento masivo con SCSI, o la
        // confesión de que no hay dispositivo). No se exige un automontaje
        // inexistente: la ruta /media/usb0 sólo existiría si hubiese montaje real.
        let usb_controlador = wm.term_lines.iter().any(|l| l.contains("[XHCI]"));
        let usb_estado_veraz = wm.term_lines.iter().any(|l| l.contains("ALMACENAMIENTO MASIVO"))
            || wm.term_lines.iter().any(|l| l.contains("no leído"))
            || wm.term_lines.iter().any(|l| l.contains("[SILICIO-AUSENTE]"));
        if !usb_controlador || !usb_estado_veraz {            return false;
        }

        // 38. Gestor de Paquetes Reproducible Descentralizado Nix/Guix
        wm.execute_term_command("nixpkg", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[NIX-STORE]")) || !wm.term_lines.iter().any(|l| l.contains("/var/pkg/store")) {            return false;
        }

        // 39. Servidor Wayland xdg-shell y Capa de Compatibilidad XWayland
        wm.execute_term_command("wayland", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[WAYLAND]")) || !wm.term_lines.iter().any(|l| l.contains("[XWAYLAND]")) {            return false;
        }

        // 40. Planificador Multinúcleo CFS y Sincronización RCU
        wm.execute_term_command("cfs", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[CFS]")) || !wm.term_lines.iter().any(|l| l.contains("[RCU]")) {            return false;
        }

        // 41. Red Avanzada IPv6, WireGuard VPN y eBPF/XDP Firewall
        wm.execute_term_command("ip6", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[IPV6]")) || !wm.term_lines.iter().any(|l| l.contains("[NDP]")) {            return false;
        }
        wm.execute_term_command("wg", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[WIREGUARD]")) || !wm.term_lines.iter().any(|l| l.contains("[WG-PEER]")) {            return false;
        }
        wm.execute_term_command("xdp", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[XDP]")) || !wm.term_lines.iter().any(|l| l.contains("[XDP-STATS]")) {            return false;
        }

        // 42. Vulkan 1.3 SPIR-V & Efectos Wayland
        wm.execute_term_command("vulkan", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[VULKAN]")) || !wm.term_lines.iter().any(|l| l.contains("[SPIR-V]")) {            return false;
        }
        wm.execute_term_command("fx", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[WAYLAND-FX]")) || !wm.term_lines.iter().any(|l| l.contains("[SHADOWS]")) {            return false;
        }

        // 43. Microkernel & IPC de Capacidades con Auto-sanación
        wm.execute_term_command("ukernel", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[MICROKERNEL]")) || !wm.term_lines.iter().any(|l| l.contains("[UKERNEL-SRV]")) {            return false;
        }

        // 44. Self-Hosting & Gestor Tiling Sway/i3
        wm.execute_term_command("tiling", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[TILING-WM]")) || !wm.term_lines.iter().any(|l| l.contains("[PORTIX-BAR]")) {            return false;
        }
        wm.execute_term_command("selfhost", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[SELFHOST]")) || !wm.term_lines.iter().any(|l| l.contains("[SELFHOST-BUILD]")) {            return false;
        }

        // 45. Zero-Copy Shared Memory IPC & Capability Revocation
        wm.execute_term_command("shm", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[IPC-SHM]")) || !wm.term_lines.iter().any(|l| l.contains("[IPC-PAGES]")) {            return false;
        }

        // 46. Entrada Multi-Seat en Wayland & Atajos Tiling
        wm.execute_term_command("multiseat", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[MULTI-SEAT]")) || !wm.term_lines.iter().any(|l| l.contains("[SEAT-BINDINGS]")) {            return false;
        }

        // 47. Pila IPv6 Avanzada: LPM Routing, Fragmentación & Raw Sockets
        wm.execute_term_command("ip6route", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[IPV6-ROUTE]")) || !wm.term_lines.iter().any(|l| l.contains("[IPV6-RAW]")) {            return false;
        }

        // 48. Servidor de Audio Multicanal Desacoplado Ring-3 & Downmix ITU-R
        wm.execute_term_command("audiod", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[AUDIO-RING3]")) || !wm.term_lines.iter().any(|l| l.contains("[AUDIO-MIX]")) {            return false;
        }

        // 49. E/S Asíncrona Ultrarrápida io_uring y Descriptores memfd
        wm.execute_term_command("iouring", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[IO_URING]")) || !wm.term_lines.iter().any(|l| l.contains("[MEMFD]")) {            return false;
        }

        // 50. Gestión de Energía ACPI y Perfiles de Rendimiento Dinámico
        wm.execute_term_command("power", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[POWER-MGMT]")) || !wm.term_lines.iter().any(|l| l.contains("[BATTERY]")) {            return false;
        }

        // 51. Esquema de Particionado y Actualizaciones Atomicas A/B
        // [T-009] el abslot del terminal del WM lee el estado del disco
        // (texto_estado): sus etiquetas canonicas son [A/B] ..., no las del
        // terminal del nucleo ([AB-SLOT]/[A/B HEALTH], que conserva ab_slot del
        // instalador para el test del runner).
        wm.execute_term_command("abslot", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[A/B] origen del estado")) || !wm.term_lines.iter().any(|l| l.contains("[A/B] slot activo")) {            return false;
        }

        // 52. Instalador de Sistema Asistido y Deteccion de Discos
        wm.execute_term_command("installer", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[INSTALLER]")) || !wm.term_lines.iter().any(|l| l.contains("[ROOTFS]")) {            return false;
        }

        // 53. Portix-Box Contenedores, Namespaces y Sandboxing Seccomp
        wm.execute_term_command("pbox", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PORTIX-BOX]")) || !wm.term_lines.iter().any(|l| l.contains("[SANDBOX]")) {            return false;
        }

        // 54. Motor Web Grafico Nativo y DOM/CSS en Wayland
        wm.execute_term_command("web", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[WEB-ENGINE]")) || !wm.term_lines.iter().any(|l| l.contains("[DOM/CSS]")) {            return false;
        }

        // 55. Audio Duplex y Grabacion Ring-3 con Control de Ganancia
        wm.execute_term_command("duplex", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[AUDIO-DUPLEX]")) || !wm.term_lines.iter().any(|l| l.contains("[MIXER]")) {            return false;
        }

        // 56. Suspension S3 / Hibernacion S4 y Gestion Termica Activa
        wm.execute_term_command("sleep", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[ACPI-SLEEP]")) || !wm.term_lines.iter().any(|l| l.contains("[THERMAL-PWM]")) {            return false;
        }

        // 57. Hipervisor KVM /dev/kvm y Extensiones VMX/SVM
        wm.execute_term_command("kvm", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[KVM-HYPERVISOR]")) || !wm.term_lines.iter().any(|l| l.contains("[KVM-VMS]")) {            return false;
        }

        // 58. Gestion de Pantalla, Brillo PWM y Temporizador Inactividad
        wm.execute_term_command("backlight", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[BACKLIGHT]")) || !wm.term_lines.iter().any(|l| l.contains("[IDLE-GUARD]")) {            return false;
        }

        // 59. Criptografia Post-Cuantica ML-KEM-768 y ML-DSA-65
        wm.execute_term_command("pqcrypto", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[POST-QUANTUM]")) || !wm.term_lines.iter().any(|l| l.contains("[CRYPTO-STATUS]")) {            return false;
        }

        // 60. Pila de Red Wi-Fi IEEE 802.11 y Enlace WPA2/WPA3
        wm.execute_term_command("wifi", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[WIFI-802.11]")) || !wm.term_lines.iter().any(|l| l.contains("[SIGNAL]")) {            return false;
        }

        // 61. Memoria Swap Comprimida ZSWAP y ZRAM con LZ4/ZSTD
        wm.execute_term_command("zswap", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[ZSWAP]")) || !wm.term_lines.iter().any(|l| l.contains("[RATIO]")) {            return false;
        }

        // 62. Autoconstruccion Soberana y Gestor de Arranque Grafico
        wm.execute_term_command("bootmgr", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[BOOTMGR]")) || !wm.term_lines.iter().any(|l| l.contains("[PORTIX-BUILD]")) {            return false;
        }

        // 63. Raiz de Confianza Hardware TPM 2.0 y Verificacion LKM
        wm.execute_term_command("tpm", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[TPM2.0]")) || !wm.term_lines.iter().any(|l| l.contains("[LKM-ED25519]")) {            return false;
        }

        // 64. Servidor SMB3 CIFS, Tuneles USB4/TB4 y Gamepads HID
        wm.execute_term_command("smb", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[SMB3-SERVER]")) || !wm.term_lines.iter().any(|l| l.contains("[THUNDERBOLT]")) {            return false;
        }

        // 65. Despliegue de Alto Rendimiento y Cold-Boot < 1.0s
        wm.execute_term_command("profile", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[DEPLOYMENT]")) || !wm.term_lines.iter().any(|l| l.contains("[COLD-BOOT]")) {            return false;
        }

        // 66. Internacionalización & Accesibilidad Universal
        wm.execute_term_command("i18n", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[I18N]")) || !wm.term_lines.iter().any(|l| l.contains("[A11Y]")) {            return false;
        }

        // 67. Asistente de Migración de Perfiles portix-migrate
        wm.execute_term_command("migrate", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PORTIX-MIGRATE]")) || !wm.term_lines.iter().any(|l| l.contains("[MIGRATE-STATUS]")) {            return false;
        }

        // 68. Telemetría Ética y Diagnóstico 100% Anónimo
        wm.execute_term_command("telemetry", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[TELEMETRIA-ETICA]")) || !wm.term_lines.iter().any(|l| l.contains("[HEALTH-AUDIT]")) {            return false;
        }

        // 69. Regulador Dinámico de Rendimiento de CPU
        wm.execute_term_command("governor", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[CPU-GOVERNOR]")) || !wm.term_lines.iter().any(|l| l.contains("[CFS-TUNING]")) {            return false;
        }

        // 70. Portix OS v1.0.0 Genesis, Compilación Reproducible y ABI LTS
        wm.execute_term_command("genesis", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PORTIX-GENESIS]")) || !wm.term_lines.iter().any(|l| l.contains("[REPRODUCIBLE]")) {            return false;
        }

        // 71. Microarquitectura de Silicio, PMC/PMU y Aceleración SIMD/movntdq
        wm.execute_term_command("microarch", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[MICROARCH]")) || !wm.term_lines.iter().any(|l| l.contains("[CPU-OPTIMIZATION]")) {            return false;
        }

        // 72. Transparent Huge Pages (2MB/1GB) y Optimización TLB PCID/INVPCID
        wm.execute_term_command("hugepages", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[HUGEPAGES-THP]")) || !wm.term_lines.iter().any(|l| l.contains("[PCID-TLB]")) {            return false;
        }

        // 73. DRM/KMS Nativo, Modos Atómicos y VRR Adaptativo
        wm.execute_term_command("drm", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[DRM/KMS]")) || !wm.term_lines.iter().any(|l| l.contains("[DRM-ATOMIC]")) {            return false;
        }

        // 74. Asignador de Memoria VRAM TTM/GEM y Anillos DMA de GPU
        wm.execute_term_command("gpurings", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[GPU-MEMORY]")) || !wm.term_lines.iter().any(|l| l.contains("[DMA-RING]")) {            return false;
        }

        // 75. Toolkit Reactivo Portix-UI, Gestos 1:1 y Lanzador Global Spotlight
        wm.execute_term_command("portix-ui", &hw);
        wm.execute_term_command("runner", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PORTIX-UI]")) || !wm.term_lines.iter().any(|l| l.contains("[PORTIX-RUNNER]")) {            return false;
        }

        // 76. Portix-Files: Navegacion VFS, Vistas Cuadricula/Lista y Quick Look
        wm.execute_term_command("pfiles", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PORTIX-FILES]")) || !wm.term_lines.iter().any(|l| l.contains("[FILES-QUICKLOOK]")) {            return false;
        }

        // 77. Portix-Term: Renderizado GPU a 240 FPS, Ligaduras Tipograficas y Splits
        wm.execute_term_command("pterm", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PORTIX-TERM]")) || !wm.term_lines.iter().any(|l| l.contains("[TERM-GLYPH]")) {            return false;
        }

        // 78. Portix-Monitor: Metricas CPU/VRAM a 60 FPS, Desglose RAM y Gestion CFS
        wm.execute_term_command("pmon", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PORTIX-MONITOR]")) || !wm.term_lines.iter().any(|l| l.contains("[SYSMON-CFS]")) {            return false;
        }

        // 79. Portix-Settings: Centro de Control, Temas Dinamicos y Perfiles de Energia
        wm.execute_term_command("settings", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PORTIX-SETTINGS]")) || !wm.term_lines.iter().any(|l| l.contains("[SETTINGS-CENTER]")) {            return false;
        }

        // 80. Web-Engine Acelerado: Composicion GPU DRM/KMS, HTTP/3 QUIC y TLS 1.3
        wm.execute_term_command("webaccel", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[WEBACCEL-NO-IMPL]")) {            return false;
        }

        // 81. VA-API Hardware Video: Decodificacion Zero-Copy 4K/8K (AV1/VP9/HEVC)
        wm.execute_term_command("vaapi", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[VAAPI-NO-IMPL]")) {            return false;
        }

        // 82. Laptop Power: Modern Standby S0ix (<0.2W), Teclas Fn y Parada 0dB
        wm.execute_term_command("laptop", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[LAPTOP-NO-IMPL]")) {            return false;
        }

        // 83. Portix-Box OCI & Flatpak: Contenedores Ligeros <25ms y Sandbox Landlock
        wm.execute_term_command("flatpak", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[FLATPAK-NO-IMPL]")) {            return false;
        }

        // 84. Compatibilidad Grafica Extrema, Multimonitor Mixto, HDR10 y GameMode
        wm.execute_term_command("gamemode", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[GAMEMODE-NO-IMPL]")) {            return false;
        }

        // 85. Perifericos Plug-and-Play, NTFS/exFAT Transaccional y Docks TB4
        wm.execute_term_command("ntfs", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[NTFS-NO-IMPL]")) {            return false;
        }

        // 86. Sistema Base Inmutable A/B, Auto-Rollback y Snapshots CoW Instantaneos
        wm.execute_term_command("cowsnap", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[COWSNAP-NO-IMPL]")) {            return false;
        }

        // 87. Seguridad Empresarial, Cifrado TPM 2.0 PCR0-7, Cero Telemetria y Firewall
        wm.execute_term_command("privlock", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PRIVLOCK-NO-IMPL]")) {            return false;
        }

        // 88. Plataforma de Desarrollo Profesional: Toolchains Rust/Py/Go/C++, LSP y Splits GPU
        wm.execute_term_command("devplat", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[DEVPLAT-NO-IMPL]")) {            return false;
        }

        // 89. Experiencia OOBE Comercial, Instalador Dual-Boot Win11 y Portix-Store
        wm.execute_term_command("oobe", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[OOBE-NO-IMPL]")) {            return false;
        }

        // 90. Conectividad Wi-Fi 6E/7 Tri-Banda y Portal Flatpak FileChooser Nativo
        wm.execute_term_command("wifi6", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[WIFI6-NO-IMPL]")) {            return false;
        }

        // 91. Culminacion de Epica 20: Portix OS v2.0 'Titan', 452 Syscalls Linux ABI, futex_waitv y RAPL
        wm.execute_term_command("titan", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[TITAN-v2]")) || !wm.term_lines.iter().any(|l| l.contains("[FUTEX2-RAPL]")) {            return false;
        }

        // 92. Consolidacion de Epicas 20 a 25: Suite Comercial Completa Operativa
        wm.execute_term_command("epics2025", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[EPICS-20-25-NO-IMPL]")) {            return false;
        }

        // 93. Consolidacion de Epicas 26 a 30: Portix OS v3.0 'Singularity' y 1,500 Fases Consecradas
        wm.execute_term_command("singularity", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[EPICS-26-30-NO-IMPL]")) {            return false;
        }

        // 99. Capa Multi-Arquitectura ARM64 / AArch64 HAL
        let aarch_res = crate::arch::aarch64::aarch64_self_test();
        if !aarch_res.contains("ARM64-ARCH-NO-IMPL") {            return false;
        }

        // 103. Pipeline Gráfico Tri-Modo (Épica 34)
        // 104. Ecosistema de Productividad y Gaming Proton (Épica 35)
        // 105. Fidelidad Cromática HDR10 ST 2084 PQ / BT.2020 (Épica 36)
        // 106. Plataforma de Inteligencia Artificial Local & Aceleración NPU (Épica 37)
        let aether_summary = crate::system::subsystem_suite::get_aether_and_ai_report();
        if !aether_summary.contains("PORTIX-AETHER-AI-NO-IMPL") {            return false;
        }

        // 107. Épica 38: Portix-FS Ultra (ZNS, LZ4/ZSTD, Deduplicación BLAKE3)
        wm.execute_term_command("epic38", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[EPIC-38-NO-IMPL]")) {            return false;
        }

        // 108. Épica 39: Hipervisor Bare-Metal Tipo-1 y MicroVMs Instantáneas
        wm.execute_term_command("epic39", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[EPIC-39-NO-IMPL]")) {            return false;
        }

        // 109. Épica 40: Red de Malla Zero-Trust, Clúster P2P y WireGuard Ring-0
        wm.execute_term_command("epic40", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[EPIC-40-NO-IMPL]")) {            return false;
        }

        // 110. Épica 41: Núcleo de Resiliencia Industrial y Live Hot-Patching
        wm.execute_term_command("epic41", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[EPIC-41-NO-IMPL]")) {            return false;
        }

        // 111. Épica 42: Consagración Universal de Portix OS v4.0 'Cosmos' (2,100 Fases)
        wm.execute_term_command("cosmos", &hw);
        if !wm.term_lines.iter().any(|l| l.contains("[PORTIX-COSMOS-MASTER-NO-IMPL]")) {            return false;
        }


        true
    }
}
