//! [T-008 cierre, RFC-0021] TEST 5035: driver de red Ring 3 reiniciable (L1).
//!
//! El supervisor del kernel lanza `/bin/netdrv` (e1000) y solo delega en él
//! los doorbells cuando el proceso avisa por `SYS_NET_DRIVER_UP` tras mapear
//! el MMIO concedido. La prueba abre una descarga TCP real (hijo que pide
//! `/prueba-ventana.bin` al servidor del anfitrión y la lee despacio, con
//! suma de comprobación del cuerpo) y, **con la descarga en curso y el mismo
//! hijo sin reiniciarlo**, mata al driver con `kill -9` **dos veces seguidas**.
//! Tras cada muerte exige, leyendo `/proc/net/driver`, que el proxy vuelva a
//! `state ring3` con un **pid nuevo**, que el hijo de la descarga siga vivo en
//! ese instante y que al final complete los 262144 bytes íntegros: relanzar el
//! proceso no basta si la delegación no se reactiva (el kernel seguiría
//! trabajando por el respaldo de polling y la red funcionaría igual, que es
//! el falso positivo que esta prueba existe para cazar), y que la descarga
//! termine mientras el driver nuevo aún no ha avisado tampoco contaría.
//!
//! Sin e1000 el supervisor no lanza driver (`kernel-polling`, pid 0) y la
//! prueba se omite sin fallar: L1 solo cubre el e1000 (virtio-net y ATA/USB
//! son tickets hijos de T-008).

use crate::*;

pub(crate) fn run() {
    use portix_rt::syscall as sc;

    // (state, pid) tal como los publica /proc/net/driver.
    fn driver_state() -> Option<(alloc::string::String, u64)> {
        let s = portix_rt::fs::read_to_string("/proc/net/driver").ok()?;
        let mut state: Option<alloc::string::String> = None;
        let mut pid: Option<u64> = None;
        for line in s.lines() {
            if let Some(v) = line.strip_prefix("state ") {
                state = Some(alloc::string::String::from(v.trim()));
            } else if let Some(v) = line.strip_prefix("pid ") {
                pid = v.trim().parse().ok();
            }
        }
        match (state, pid) {
            (Some(st), Some(p)) => Some((st, p)),
            _ => None,
        }
    }

    // Espera a que el proxy vuelva a `ring3` con un pid distinto de `old`
    // (o con el mismo si antes se vio el estado inactivo: pid reutilizado).
    fn wait_ring3_ne(old: u64) -> Option<u64> {
        let mut saw_inactive = false;
        for _ in 0..400 {
            if let Some((st, pid)) = driver_state() {
                if st == "ring3" && pid != 0 && (pid != old || saw_inactive) {
                    return Some(pid);
                }
                if st != "ring3" {
                    saw_inactive = true;
                }
            }
            t181_sleep_ms(25);
        }
        None
    }

    // Hijo de la descarga: GET HTTP/1.0 de 256 KiB al servidor de la suite
    // (10.0.2.2:8000, el `prueba-ventana.bin` de `start_http_server`), leyendo
    // despacio para que la transferencia siga abierta durante los dos kill.
    // Sale 0 solo si el cuerpo llega entero (262144 B) y con la suma del
    // patrón del servidor (`(i*7 + (i>>8)) & 0xFF`); otro código = el fallo.
    fn download_child(ready_w: i32) -> ! {
        let fail = |code: i32| -> ! { sc::sys_exit(code) };
        let sock = sc::sys_socket(2, 1, 0) as i32;
        if sock < 0 {
            fail(10);
        }
        let mut saddr = [0u8; 16];
        saddr[0] = 2; // AF_INET
        saddr[2] = 0x1F;
        saddr[3] = 0x40; // puerto 8000
        saddr[4] = 10;
        saddr[5] = 0;
        saddr[6] = 2;
        saddr[7] = 2; // 10.0.2.2
        if sc::sys_connect(sock, saddr.as_ptr(), 16) != 0 {
            fail(11);
        }
        let req = b"GET /prueba-ventana.bin HTTP/1.0\r\nHost: 10.0.2.2\r\n\r\n";
        if sc::sys_write(sock, req.as_ptr(), req.len()) != req.len() as i64 {
            fail(12);
        }
        let mut resp: alloc::vec::Vec<u8> = alloc::vec::Vec::with_capacity(262200);
        let mut buf = [0u8; 4096];
        let mut first = true;
        loop {
            if !first {
                t181_sleep_ms(100); // lector lento: la descarga dura varios s
            }
            let r = sc::sys_read(sock, buf.as_mut_ptr(), buf.len());
            if r == 0 {
                break; // FIN del HTTP/1.0
            }
            if r < 0 {
                if r == -4 || r == -11 {
                    continue; // EINTR/EAGAIN: reintentar
                }
                fail(13);
            }
            resp.extend_from_slice(&buf[..r as usize]);
            if first {
                first = false;
                // Descarga en curso y leída su primera tanda: avisar al padre.
                let _ = sc::sys_write(ready_w, b"R".as_ptr(), 1);
            }
            if resp.len() > 300_000 {
                fail(14);
            }
        }
        let _ = sc::sys_close(sock);
        let sep = match resp.windows(4).position(|w| w == b"\r\n\r\n") {
            Some(p) => p + 4,
            None => fail(15),
        };
        let head = core::str::from_utf8(&resp[..sep]).unwrap_or("");
        if !head.starts_with("HTTP/1.") || !head.contains(" 200 ") {
            fail(16);
        }
        let body = &resp[sep..];
        if body.len() != 262_144 {
            fail(17);
        }
        let mut suma: u64 = 0;
        for (i, b) in body.iter().enumerate() {
            suma += *b as u64;
            let esperado = ((i as u64).wrapping_mul(7).wrapping_add((i as u64) >> 8) & 0xFF) as u8;
            if *b != esperado {
                fail(18);
            }
        }
        let _ = suma;
        sc::sys_exit(0)
    }

    let mut f = 0u32;
    match driver_state() {
        None => f |= 1, // /proc/net/driver ilegible o sin los campos
        Some((st, pid)) if st == "kernel-polling" && pid == 0 => {
            println!("[TEST 5035] sin driver Ring 3 en esta tarjeta (state kernel-polling, pid 0): omitido sin fallo, L1 solo cubre e1000");
            return;
        }
        Some((st, pid)) => {
            // Arranque: puede llegar `pending` si la suite corre justo tras
            // el lanzamiento; se espera al aviso como tras un kill.
            let pid1 = if st == "ring3" && pid != 0 {
                pid
            } else {
                match wait_ring3_ne(pid) {
                    Some(p) => p,
                    None => {
                        f |= 2;
                        0
                    }
                }
            };
            if pid1 != 0 {
                // Descarga en curso en un hijo: tubo de «listo» tras la
                // primera tanda leída. El padre mata al driver dos veces;
                // el hijo no se toca ni se relanza.
                let mut ready = [0i32; 2];
                let mut child: i64 = -1;
                // O_NONBLOCK (0x800) + sondeo con plazo: una lectura bloqueante
                // sin datos dejaría al padre dormido si el hijo muere antes de
                // avisar, y el plazo mantiene el test acotado de todas formas.
                if sc::sys_pipe2(ready.as_mut_ptr(), 0x800) != 0 {
                    f |= 128;
                } else {
                    child = fork();
                    if child == 0 {
                        let _ = sc::sys_close(ready[0]);
                        download_child(ready[1]);
                    }
                    let _ = sc::sys_close(ready[1]);
                    if child < 0 {
                        f |= 128;
                        let _ = sc::sys_close(ready[0]);
                    } else {
                        let mut uno = [0u8; 1];
                        let mut got = false;
                        for _ in 0..3000 {
                            let r = sc::sys_read(ready[0], uno.as_mut_ptr(), 1);
                            if r == 1 && uno[0] == b'R' {
                                got = true;
                                break;
                            }
                            if r == 0 {
                                break; // el hijo murió sin avisar: EOF
                            }
                            t181_sleep_ms(10);
                        }
                        if !got {
                            f |= 256; // el hijo no llegó a leer: sin descarga en curso
                        }
                        let _ = sc::sys_close(ready[0]);
                    }
                }

                // ¿Sigue vivo el hijo de la descarga? (sin recogerlo).
                let mut child_status = 0i32;
                let mut child_reaped = false;
                let mut vivo = |bit: u32, f: &mut u32| {
                    if child > 0 && !child_reaped {
                        let r = sc::sys_waitpid(child as i32, &mut child_status, WNOHANG);
                        if r == child {
                            child_reaped = true;
                            *f |= bit; // terminó antes de que el proxy se reactivara
                        } else if r < 0 {
                            *f |= bit;
                        }
                    }
                };

                // Muerte 1: el supervisor debe relanzar activo, con pid nuevo.
                t181_sleep_ms(150);
                if sc::sys_kill(pid1 as i32, sc::SIGKILL) != 0 {
                    f |= 4;
                }
                let pid2 = match wait_ring3_ne(pid1) {
                    Some(p) => p,
                    None => {
                        f |= 8;
                        0
                    }
                };
                vivo(2048, &mut f);
                if pid2 != 0 {
                    // Muerte 2: no vale que solo funcione la primera vez.
                    if sc::sys_kill(pid2 as i32, sc::SIGKILL) != 0 {
                        f |= 16;
                    }
                    match wait_ring3_ne(pid2) {
                        Some(pid3) => {
                            vivo(4096, &mut f);
                            if sc::sys_kill(pid3 as i32, 0) != 0 {
                                f |= 32;
                            }
                        }
                        None => f |= 64,
                    }
                }
                // El mismo hijo de la descarga tiene que completarla íntegra.
                if child > 0 {
                    if !child_reaped {
                        let r = sc::sys_waitpid(child as i32, &mut child_status, 0);
                        if r != child {
                            f |= 512;
                        } else {
                            child_reaped = true;
                        }
                    }
                    if child_reaped && (child_status >> 8) & 0xff != 0 {
                        f |= 512;
                    }
                }
            }
        }
    }
    if f == 0 {
        println!("[TEST 5035] driver de red Ring 3 reiniciable (T-008 L1, e1000) con descarga en curso: el mismo hijo completa 262144 B integros mientras el supervisor mata al netdrv dos veces con kill -9 y lo relanza activo con pid nuevo cada vez");
    } else {
        println!("[TEST 5035] FAIL: f={:#x} (1 sin /proc/net/driver, 2 sin arranque ring3, 4 kill1, 8 sin relanzamiento activo tras kill1, 16 kill2, 32 tercero no vivo, 64 sin relanzamiento activo tras kill2, 128 fork/tubo de la descarga, 256 hijo sin descarga en curso, 512 descarga no integra en el mismo hijo, 2048 la descarga acabo antes de la 1.a reactivacion, 4096 lo mismo tras la 2.a)", f);
    }
}
