//! [T-145, RFC-0023 nivel 1] TEST 5036: reemplazo en caliente del driver
//! de red Ring 3 con traspaso de estado versionado y copias A/B.
//!
//! Con una descarga TCP real en curso en un hijo (el mismo patrón que el
//! TEST 5035, pero leyendo aún más despacio para que la transferencia
//! atraviese las tres fases sin reiniciar al hijo), la prueba ejerce la
//! syscall 361 (`sys_net_driver_replace`):
//!
//! - **Fase A (relevo feliz):** se sustituye `/bin/netdrv` por `/bin/netdrv`.
//!   El candidato arranca en sombra, recibe el estado vigente por
//!   `MSG_STATE` (canal versionado, tails TDT/RDT), avisa, y el kernel hace
//!   el flip atómico del pid activo sin ventana sin driver; tras la gracia
//!   el relevo se consume y el viejo sale (MSG_RETIRE). Se exige pid nuevo
//!   activo con `replacing 0`, `driver_path /bin/netdrv`, el pid viejo
//!   muerto, y la descarga aún viva en el mismo hijo.
//! - **Fase B (candidato que nunca pasa la salud):** se intenta relevar con
//!   `/bin/true`, que arranca y muere sin avisar jamás. El aborto debe dejar
//!   al driver vivo intacto: mismo pid activo, `ring3`, sin tocar la
//!   descarga.
//! - **Fase C (rollback A/B):** se releva otra vez con `/bin/netdrv` y, en
//!   cuanto el flip se publica (`replacing 2`, pid del candidato activo),
//!   se mata al driver nuevo **dentro de la gracia**. La máquina del relevo
//!   debe volver sola a la versión anterior (la ruta previa guardada en el
//!   flip): `ring3` con pid nuevo, `driver_path /bin/netdrv`, `replacing 0`.
//!
//! Al final, el mismo hijo de la descarga tiene que completar los 262144
//! bytes íntegros con la suma del patrón del servidor: ninguna fase puede
//! cortar las conexiones (pila y anillos viven en el kernel; lo que se
//! traspasa es solo quién escribe los doorbells).
//!
//! Sin e1000 el supervisor no lanza driver (`kernel-polling`, pid 0) y la
//! prueba se omite sin fallar, igual que el TEST 5035.

use crate::*;

pub(crate) fn run() {
    use portix_rt::syscall as sc;

    // (state, pid, replacing, staged_pid, driver_path) de /proc/net/driver.
    fn driver_info() -> Option<(alloc::string::String, u64, u64, u64, alloc::string::String)> {
        let s = portix_rt::fs::read_to_string("/proc/net/driver").ok()?;
        let mut state: Option<alloc::string::String> = None;
        let mut pid: Option<u64> = None;
        let mut replacing: Option<u64> = None;
        let mut staged: Option<u64> = None;
        let mut path: Option<alloc::string::String> = None;
        for line in s.lines() {
            if let Some(v) = line.strip_prefix("state ") {
                state = Some(alloc::string::String::from(v.trim()));
            } else if let Some(v) = line.strip_prefix("pid ") {
                pid = v.trim().parse().ok();
            } else if let Some(v) = line.strip_prefix("replacing ") {
                replacing = v.trim().parse().ok();
            } else if let Some(v) = line.strip_prefix("staged_pid ") {
                staged = v.trim().parse().ok();
            } else if let Some(v) = line.strip_prefix("driver_path ") {
                path = Some(alloc::string::String::from(v.trim()));
            }
        }
        match (state, pid, replacing, staged, path) {
            (Some(st), Some(p), Some(r), Some(sp), Some(pa)) => Some((st, p, r, sp, pa)),
            _ => None,
        }
    }

    // (state, pid) como en el TEST 5035, para la espera inicial al aviso.
    fn driver_state() -> Option<(alloc::string::String, u64)> {
        driver_info().map(|(st, p, _, _, _)| (st, p))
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

    // Hijo de la descarga: igual que en el TEST 5035 pero leyendo a 400 ms
    // por tanda: las tres fases (arranque de candidatos, gracia de 200
    // ticks, rollback) tienen que caber CON la transferencia abierta.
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
                t181_sleep_ms(400); // lector muy lento: la descarga dura >20 s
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
        for (i, b) in body.iter().enumerate() {
            let expected = ((i as u64).wrapping_mul(7).wrapping_add((i as u64) >> 8) & 0xFF) as u8;
            if *b != expected {
                fail(18);
            }
        }
        sc::sys_exit(0)
    }

    let mut f = 0u32;
    match driver_state() {
        None => f |= 1, // /proc/net/driver ilegible o sin los campos
        Some((st, pid)) if st == "kernel-polling" && pid == 0 => {
            println!("[TEST 5036] sin driver Ring 3 en esta tarjeta (state kernel-polling, pid 0): omitido sin fallo, L1 solo cubre e1000");
            return;
        }
        Some((st, pid)) => {
            // Arranque: puede llegar `pending` si la suite corre justo tras
            // el lanzamiento; se espera al aviso como en el TEST 5035.
            let p0 = if st == "ring3" && pid != 0 {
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
            if p0 != 0 {
                // Descarga en curso en un hijo (tubo de «listo» tras la
                // primera tanda). Ninguna fase toca al hijo.
                let mut ready = [0i32; 2];
                let mut child: i64 = -1;
                if sc::sys_pipe2(ready.as_mut_ptr(), 0x800) != 0 {
                    f |= 256;
                } else {
                    child = fork();
                    if child == 0 {
                        let _ = sc::sys_close(ready[0]);
                        download_child(ready[1]);
                    }
                    let _ = sc::sys_close(ready[1]);
                    if child < 0 {
                        f |= 256;
                        let _ = sc::sys_close(ready[0]);
                    } else {
                        let mut one = [0u8; 1];
                        let mut got = false;
                        for _ in 0..3000 {
                            let r = sc::sys_read(ready[0], one.as_mut_ptr(), 1);
                            if r == 1 && one[0] == b'R' {
                                got = true;
                                break;
                            }
                            if r == 0 {
                                break; // el hijo murió sin avisar: EOF
                            }
                            t181_sleep_ms(10);
                        }
                        if !got {
                            f |= 512; // el hijo no llegó a leer: sin descarga en curso
                        }
                        let _ = sc::sys_close(ready[0]);
                    }
                }

                // ¿Sigue vivo el hijo de la descarga? (sin recogerlo).
                let mut child_status = 0i32;
                let mut child_reaped = false;
                let mut alive = |bit: u32, f: &mut u32| {
                    if child > 0 && !child_reaped {
                        let r = sc::sys_waitpid(child as i32, &mut child_status, WNOHANG);
                        if r == child {
                            child_reaped = true;
                            *f |= bit; // terminó antes de tiempo
                        } else if r < 0 {
                            *f |= bit;
                        }
                    }
                };

                // ── Fase A: relevo feliz (/bin/netdrv → /bin/netdrv) ──
                t181_sleep_ms(150);
                if sc::sys_net_driver_replace("/bin/netdrv") != 0 {
                    f |= 4;
                }
                // Esperar a que el relevo se consuma: pid nuevo activo con
                // replacing 0 (tras la gracia). El candidato puede tardar
                // en arrancar bajo TCG; plazo amplio.
                let mut p1: u64 = 0;
                for _ in 0..1200 {
                    if let Some((st2, pid2, repl, _, _)) = driver_info() {
                        if st2 == "ring3" && pid2 != 0 && pid2 != p0 && repl == 0 {
                            p1 = pid2;
                            break;
                        }
                    }
                    t181_sleep_ms(25);
                }
                if p1 == 0 {
                    f |= 8;
                } else {
                    if let Some((_, _, _, _, path)) = driver_info() {
                        if path != "/bin/netdrv" {
                            f |= 16;
                        }
                    } else {
                        f |= 16;
                    }
                    // El viejo tiene que haber salido (MSG_RETIRE al flip,
                    // SIGKILL del kernel si no): dos drivers no pueden
                    // atender el MMIO a la vez.
                    let mut old_dead = false;
                    for _ in 0..600 {
                        if sc::sys_kill(p0 as i32, 0) != 0 {
                            old_dead = true;
                            break;
                        }
                        t181_sleep_ms(25);
                    }
                    if !old_dead {
                        f |= 32;
                    }
                }
                alive(32768, &mut f);

                // ── Fase B: candidato que muere sin avisar (/bin/true) ──
                // El aborto no debe tocar al driver vivo: mismo pid activo.
                if p1 != 0 {
                    if sc::sys_net_driver_replace("/bin/true") != 0 {
                        f |= 64;
                    }
                    // /bin/true sale al instante; el tick aborta al verlo
                    // muerto (o al vencer el plazo de preparación).
                    t181_sleep_ms(200);
                    let mut intact = false;
                    for _ in 0..600 {
                        if let Some((st3, pid3, repl, staged, _)) = driver_info() {
                            if pid3 != p1 {
                                f |= 128; // activo perturbado
                                break;
                            }
                            if st3 == "ring3" && repl == 0 && staged == 0 {
                                intact = true;
                                break;
                            }
                        }
                        t181_sleep_ms(25);
                    }
                    if !intact && f & 128 == 0 {
                        f |= 128; // el aborto no se consumó en plazo
                    }
                }
                alive(65536, &mut f);

                // ── Fase C: matar al nuevo en la gracia → rollback ──
                if p1 != 0 {
                    if sc::sys_net_driver_replace("/bin/netdrv") != 0 {
                        f |= 1024;
                    }
                    // Sondear rápido hasta ver el flip publicado: pid del
                    // candidato activo. La gracia dura 200 ticks (2 s): con
                    // sondeos de 5 ms el kill cae dentro con margen.
                    let mut p2: u64 = 0;
                    let mut saw_grace = false;
                    for _ in 0..2400 {
                        if let Some((st4, pid4, repl, _, _)) = driver_info() {
                            if st4 == "ring3" && pid4 != 0 && pid4 != p1 {
                                p2 = pid4;
                                saw_grace = repl == 2;
                                break;
                            }
                        }
                        t181_sleep_ms(5);
                    }
                    if p2 == 0 {
                        f |= 2048;
                    } else {
                        if sc::sys_kill(p2 as i32, sc::SIGKILL) != 0 {
                            f |= 4096;
                        }
                        if !saw_grace {
                            // El flip ya se había consumado: matar ahora
                            // ejercitaría el relanzamiento normal (TEST
                            // 5035), no el rollback A/B de esta fase.
                            f |= 8192;
                        }
                        // Rollback: la versión anterior vuelve sola, con
                        // pid nuevo y la ruta previa como vigente.
                        let mut p3: u64 = 0;
                        for _ in 0..1200 {
                            if let Some((st5, pid5, repl, _, path)) = driver_info() {
                                if st5 == "ring3" && pid5 != 0 && pid5 != p2 && repl == 0 {
                                    p3 = pid5;
                                    if path != "/bin/netdrv" {
                                        f |= 16384;
                                    }
                                    break;
                                }
                            }
                            t181_sleep_ms(25);
                        }
                        if p3 == 0 {
                            f |= 16384;
                        }
                    }
                }
                alive(131072, &mut f);

                // El mismo hijo de la descarga tiene que completarla íntegra.
                if child > 0 {
                    if !child_reaped {
                        let r = sc::sys_waitpid(child as i32, &mut child_status, 0);
                        if r != child {
                            f |= 262144;
                        } else {
                            child_reaped = true;
                        }
                    }
                    if child_reaped && (child_status >> 8) & 0xff != 0 {
                        f |= 262144;
                    }
                }
            }
        }
    }
    if f == 0 {
        println!("[TEST 5036] reemplazo en caliente del driver Ring 3 (T-145, RFC-0023): con descarga en curso, el relevo a /bin/netdrv se consume con pid nuevo y el viejo retirado, el candidato /bin/true que muere sin avisar no perturba al vivo, y matar al nuevo en la gracia dispara el rollback A/B a la version anterior; el mismo hijo completa 262144 B integros");
    } else {
        println!("[TEST 5036] FAIL: f={:#x} (1 sin /proc/net/driver, 2 sin arranque ring3, 4 replace A rc!=0, 8 A sin consumar en plazo, 16 A driver_path incorrecta, 32 viejo no retirado, 64 replace B rc!=0, 128 B perturbo al activo o no aborto en plazo, 256 fork/tubo de la descarga, 512 hijo sin descarga en curso, 1024 replace C rc!=0, 2048 C sin flip en plazo, 4096 kill al nuevo en la gracia fallo, 8192 kill fuera de la gracia (rollback no ejercitado), 16384 C sin rollback a ring3 con la ruta anterior, 32768 la descarga acabo antes de la fase A, 65536 lo mismo tras la fase B, 131072 lo mismo tras la fase C, 262144 descarga no integra en el mismo hijo)", f);
    }
}
