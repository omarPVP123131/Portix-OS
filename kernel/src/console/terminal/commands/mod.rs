// console/terminal/commands/mod.rs — PORTIX Kernel v0.7.5
// Tabla de dispatch central.

pub mod system;
pub mod debug;
pub mod convert;
pub mod fun;
pub mod disk;
pub mod install;
pub mod console_test;

use crate::console::terminal::{Terminal, LineColor};

/// Enruta `cmd` al handler correspondiente.
pub fn dispatch(
    t:   &mut Terminal,
    cmd: &[u8],
    args: &[u8],
    hw:  &crate::arch::hardware::HardwareInfo,
    pci: &crate::drivers::bus::pci::PciBus,
) {
    // [T-025 E3d] Los mandatos de la consola tocan VFS/red/cargador desde el
    // BSP mientras un proceso huérfano puede estar en un AP: bajo el cerrojo
    // grande (se suelta mientras el proceso de primer plano corre en Ring 3).
    let _cgn = crate::arch::bkl::Guard::acquire();
    // [2.2.0] Las órdenes de la consola no difieren sus escrituras de ext2:
    // lo pendiente (de un proceso anterior) se vuelca antes, para que las
    // órdenes que leen el disco crudo vean lo escrito, y lo suyo al acabar
    // (se suelta antes que el cerrojo grande). Como hasta ahora en la consola.
    struct FlushOnExit;
    impl Drop for FlushOnExit {
        fn drop(&mut self) { crate::drivers::storage::vfs::flush_pending_now(); }
    }
    crate::drivers::storage::vfs::flush_pending_now();
    let _flush = FlushOnExit;
    match cmd {
        // ── Ayuda ────────────────────────────────────────────────────────────
        b"help" | b"?" | b"h"
            => system::cmd_help(t),

        // ── Información del sistema ──────────────────────────────────────────
        b"info"
            => system::cmd_info(t, hw),
        b"cpu" | b"lscpu"
            => system::cmd_cpu(t, hw),
        b"mem" | b"memory" | b"lsmem"
            => system::cmd_mem(t, hw),
        b"disks" | b"storage" | b"lsblk"
            => system::cmd_disks(t, hw),
        b"pci" | b"lspci"
            => system::cmd_pci(t, pci),
        b"neofetch" | b"fetch"
            => system::cmd_neofetch(t, hw, pci),
        b"uname"
            => t.write_line("  PORTIX 2.2.0-alpha.19 x86_64 bare-metal #1", LineColor::Normal),
        // [CICLO 51] verificador de invariantes de cada sistema de ficheros
        // montado bajo el contrato FileSystem (ext2: mapas de bits,
        // contadores, arbol de directorios y enlaces). Imprime una linea por
        // montaje: LIMPIO o INCOHERENTE con el detalle.
        b"fsverify" => {
            let reports = crate::drivers::storage::vfs::verify_all();
            if reports.is_empty() {
                t.write_line("  [FSVERIFY] sin sistemas de ficheros bajo contrato", LineColor::Error);
            }
            for (path, kind, inf) in reports.iter() {
                let text_line = alloc::format!("  [FSVERIFY] {} ({}) -> {} inodos={} bloques={} incoherencias={}", path, kind,
                    if inf.is_clean() { "LIMPIO" } else { "INCOHERENTE" },
                    inf.inodes_checked, inf.blocks_checked, inf.inconsistencies.len());
                t.write_line(&text_line, if inf.is_clean() { LineColor::Success } else { LineColor::Error });
                for inc in inf.inconsistencies.iter().take(8) {
                    t.write_line(&alloc::format!("    - {}", inc), LineColor::Error);
                }
            }
        },
        b"welcome" => {
            t.write_line("  [WIZARD] Asistente de Inicio y Centro de Bienvenida Activo", LineColor::Success);
            t.write_line("  - Todo el software integrado esta disponible desde el Segundo Uno", LineColor::Normal);
            t.write_line("  - Compatibilidad binaria Linux (ELF x86-64, musl; glibc en curso): ver `pkg`", LineColor::Normal);
            t.write_line("  - Suite de Benchmarks Bare-Metal: Listo en /bin/portix-bench", LineColor::Normal);
            t.write_line("  - Escritorio: lo abre init al arrancar; Ctrl+Alt+F1 escritorio, Ctrl+Alt+F2 esta consola", LineColor::Normal);
        },
        // [CICLO 51] La "compatibilidad Windows PE" se retiro por decision del
        // proyecto: era una demostracion HLE de 4 funciones, no compatibilidad.
        // El camino real para .exe sera Wine sin modificar sobre la ABI Linux.
        b"win32" => {
            t.write_line("  win32: retirado. Portix no ejecuta PE de Windows; el camino previsto es Wine sobre la ABI Linux.", LineColor::Warning);
        },
        // [T-011] Mediciones reales de ESTA maquina y ESTE arranque; sin
        // comparativas con otros sistemas (no se pueden medir aqui en igualdad).
        b"bench" | b"benchmarks" => {
            t.write_line("  [BENCH] Mediciones reales (TSC calibrado contra el PIT, asignador de marcos, VFS->ext2->ATA)", LineColor::Info);
            let m = crate::system::bench::measure();
            for l in crate::system::bench::lines(&m).iter() {
                t.write_line(&alloc::format!("  {}", l), LineColor::Normal);
            }
        },
        // [T-112] La consola de texto del núcleo (sustituye a `test_ui`, que recorría el
        // escritorio del núcleo, borrado: el escritorio es portix-wm).
        b"test_console" => console_test::cmd_test_console(t),
        // [T-112 L2] Volver al escritorio que lanza init, o pedirle que lo abra otra vez.
        b"desktop" => console_test::cmd_desktop(t),
        b"usb" | b"xhci" => {
            let rep = crate::drivers::bus::xhci::XHCI_DEV.lock().generate_telemetry();
            for l in rep.lines() {
                t.write_line(l, LineColor::Info);
            }
        },
        b"silicon" | b"hwprobe" => {
            // `silicio` muestra el informe de los cuatro controladores;
            // `silicio test` vuelve a ejecutar el ensayo sobre el hardware vivo.
            let reensayar = core::str::from_utf8(args).unwrap_or("").trim() == "test";
            let res = if reensayar {
                let r = crate::drivers::silicon::run_test();
                crate::drivers::silicon::record_result(r);
                r
            } else {
                crate::drivers::silicon::last_result()
            };
            if !reensayar {
                let rep = crate::drivers::silicon::report();
                for l in rep.lines() {
                    t.write_line(l, LineColor::Normal);
                }
            }
            let l1 = alloc::format!(
                "  [SILICON] NVMe {} | SATA {} | USB {} | HDA {} | veredicto {}",
                if res.nvme_present { if res.nvme_operational && res.nvme_round_trip && res.nvme_signature_ok { "verificado" } else { "presente sin verificar" } } else { "ausente" },
                if res.sata_present { if res.sata_round_trip && res.sata_signature_ok { "verificado" } else { "presente sin verificar" } } else { "ausente" },
                if res.usb_present { if res.usb_descriptor { "descriptor leido" } else { "presente sin descriptor" } } else { "ausente" },
                if res.hda_present { if res.hda_codec { "codec identificado" } else { "sin codec" } } else { "ausente" },
                res.verdict());
            t.write_line(&l1, if res.all_ok() { LineColor::Success } else { LineColor::Error });
        },
        b"ip6" | b"ipv6" => {
            // [IPv6 REAL] todo lo mostrado procede de la MAC del e1000 y del
            // Router Advertisement recibido; si no hubo RA, se dice "ninguna".
            if !crate::drivers::net::nic::is_active() { t.write_line("  ip6: dispositivo de red no disponible", LineColor::Error); return; }
            // DAD de la de enlace en curso: esperar antes de solicitar el encaminador
            let t0 = crate::time::pit::ticks();
            while crate::net::ipv6::link_local_tentative() && crate::time::pit::ticks().wrapping_sub(t0) < crate::net::ipv6::DAD_TICKS + 10 { crate::net::poll(); unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); } }
            if crate::net::ipv6::IPV6_STATE.lock().router.is_none() {
                let _ = crate::net::ipv6::send_router_solicitation();
                let t0 = crate::time::pit::ticks();
                while crate::time::pit::ticks().wrapping_sub(t0) < 100 { crate::net::poll(); if crate::net::ipv6::IPV6_STATE.lock().router.is_some() { break; } unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); } }
            }
            // DAD en curso: esperar a que la tentativa se verifique (≤ 1,1 s)
            let t0 = crate::time::pit::ticks();
            while crate::net::ipv6::dad_in_progress() && crate::time::pit::ticks().wrapping_sub(t0) < crate::net::ipv6::DAD_TICKS + 10 { crate::net::poll(); unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); } }
            let s = crate::net::ipv6::IPV6_STATE.lock();
            let none = || alloc::string::String::from("ninguna");
            let global = s.global_addr.as_ref().map_or(none(), |a| alloc::format!("{}/{}", a.to_string(), s.prefix_len));
            let router = s.router.as_ref().map_or(none(), |a| a.to_string());
            let dns = s.dns.as_ref().map_or(none(), |a| a.to_string());
            t.write_line(&alloc::format!("  [IPV6] enlace: {}/64 | global (SLAAC): {}", s.link_local.to_string(), global), LineColor::Info);
            t.write_line(&alloc::format!("  [IPV6] encaminador: {} | dns: {} | RS enviadas={} RA recibidos={}", router, dns, s.rs_sent, s.ra_rx), LineColor::Info);
            let dad = match s.dad_status { 1 => alloc::string::String::from("en curso (tentativa)"), 2 => alloc::format!("verificada: NS sin respuesta en {} ms", s.dad_elapsed_ms), 3 => alloc::format!("DUPLICADA (descartada tras {} ms)", s.dad_elapsed_ms), _ => alloc::string::String::from("no realizada") };
            let lld = match s.ll_dad_status { 1 => alloc::string::String::from("en curso (tentativa)"), 2 => alloc::format!("verificada: NS sin respuesta en {} ms", s.ll_dad_elapsed_ms), 3 => alloc::format!("DUPLICADA: IPv6 deshabilitado tras {} ms", s.ll_dad_elapsed_ms), _ => alloc::string::String::from("no realizada") };
            t.write_line(&alloc::format!("  [IPV6-DAD] enlace fe80: {} | global SLAAC: {} | NS de DAD enviados={} duplicados={}", lld, dad, s.dad_ns_tx, s.dad_dup), LineColor::Info);
            t.write_line(&alloc::format!("  [NDP] vecinos: {} | rutas: {} | tx={} rx={} ns_rx={} na_tx={} echo_rx={}", s.ndp_cache.len(), s.routing_table.len(), s.packets_tx, s.packets_rx, s.ns_rx, s.na_tx, s.echo_rx), LineColor::Success);
            for e in s.ndp_cache.iter() {
                let m = e.mac;
                t.write_line(&alloc::format!("    vecino {} -> {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", e.ip.to_string(), m[0], m[1], m[2], m[3], m[4], m[5]), LineColor::Normal);
            }
            for r in s.routing_table.iter() {
                let via = r.gateway.as_ref().map_or(alloc::string::String::from("enlace"), |g| alloc::format!("via {}", g.to_string()));
                t.write_line(&alloc::format!("    ruta {}/{} {} metrica {}{}", r.prefix.to_string(), r.prefix_len, via, r.metric, if r.is_dynamic { " (RA)" } else { "" }), LineColor::Normal);
            }
        },
        b"ping6" => {
            if !crate::drivers::net::nic::is_active() { t.write_line("  ping6: dispositivo de red no disponible", LineColor::Error); return; }
            let host_str = core::str::from_utf8(args).unwrap_or("").trim();
            let target = if host_str.is_empty() { crate::net::ipv6::IPV6_STATE.lock().router } else { crate::net::ipv6::parse_ipv6(host_str) };
            let target = match target { Some(a) => a, None => { t.write_line(&alloc::format!("ping6: direccion IPv6 invalida o sin encaminador: '{}'", host_str), LineColor::Error); return; } };
            let ip_str = target.to_string();
            t.write_line(&alloc::format!("PING6 {} ({}): 22 data bytes", ip_str, ip_str), LineColor::Normal);
            let mut received = 0u32;
            for seq in 1..=3 {
                match crate::net::ipv6::ping6_rtt(&target, seq, 100) {
                    Ok((bytes, us)) => { received += 1; t.write_line(&alloc::format!("{} bytes from {}: icmp6_seq={} time={}.{:03} ms", bytes, ip_str, seq, us / 1000, us % 1000), LineColor::Success); }
                    Err(e) => { t.write_line(&alloc::format!("icmp6_seq={}: {}", seq, e), LineColor::Error); }
                }
            }
            t.write_line(&alloc::format!("[PING6] {} paquetes transmitidos, {} recibidos, {}% perdidos", 3, received, (3 - received) * 100 / 3), if received == 3 { LineColor::Success } else { LineColor::Warning });
        },
        b"abstatus" | b"ab" | b"abslot" | b"rollback" => {
            // [T-009] Estado A/B leido del DISCO, no de una variable en RAM.
            let text = crate::drivers::storage::ab_slot::status_text();
            for text_line in text.lines() {
                t.write_line(text_line, LineColor::Info);
            }
        },
        b"nvme" => {
            crate::drivers::storage::nvme::nvme_init();
            let rep = crate::drivers::storage::nvme::GLOBAL_NVME.lock().generate_telemetry();
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Info);
            }
        },
        b"pipes" | b"pipe" => {
            let rep = crate::process::get_pipes_report();
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Success);
            }
        },
        b"trace" | b"syscalls" | b"tracer" => {
            // Control del trazador de llamadas al sistema.
            let arg = core::str::from_utf8(args).unwrap_or("").trim();
            if arg.is_empty() {
                let rep = crate::system::devsuite::get_tracer_report();
                for line in rep.split('\n') {
                    t.write_line(line, LineColor::Info);
                }
            } else {
                let res = crate::system::devsuite::control_write("syscalls", arg.as_bytes());
                if res >= 0 {
                    let l = alloc::format!("  [TRACE] Comando '{}' aplicado ({} bytes)", arg, res);
                    t.write_line(&l, LineColor::Success);
                } else {
                    let l = alloc::format!("  [TRACE] Comando invalido: '{}' (use on|off|clear)", arg);
                    t.write_line(&l, LineColor::Warning);
                }
            }
        },
        b"profiler" | b"perf" => {
            let arg = core::str::from_utf8(args).unwrap_or("").trim();
            if arg.is_empty() {
                let rep = crate::system::devsuite::get_profiler_report();
                for line in rep.split('\n') {
                    t.write_line(line, LineColor::Info);
                }
            } else {
                let res = crate::system::devsuite::control_write("profiler", arg.as_bytes());
                if res >= 0 {
                    let l = alloc::format!("  [PROFILER] Comando '{}' aplicado ({} bytes)", arg, res);
                    t.write_line(&l, LineColor::Success);
                } else {
                    let l = alloc::format!("  [PROFILER] Comando invalido: '{}' (use on|off|clear)", arg);
                    t.write_line(&l, LineColor::Warning);
                }
            }
        },
        b"dbginfo" | b"devchannel" => {
            let rep = crate::system::devsuite::get_dbg_report();
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Info);
            }
        },
        b"maps" | b"vmmap" => {
            let pid = core::str::from_utf8(args).ok()
                .and_then(|a| a.trim().parse::<u64>().ok())
                .unwrap_or_else(crate::process::current_pid);
            let rep = crate::system::devsuite::get_maps_report(pid);
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Info);
            }
        },
        b"abi" | b"abifreeze" => {
            let rep = crate::system::self_check::get_abi_report();
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Info);
            }
        },
        b"abicoverage" => {
            let rep = crate::system::devsuite::get_linux_coverage_report();
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Info);
            }
        },
        b"certify" => {
            let rep = crate::system::self_check::get_certification_report();
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Success);
            }
        },
        b"devreport" => {
            let rep = crate::system::devsuite::get_devsuite_report();
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Info);
            }
        },
        b"signals" | b"signal" => {
            let rep = crate::process::signals::get_signals_report();
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Info);
            }
        },
        b"cow" | b"vm" => {
            let (cow_f, cow_c, dem_f, sw_in, sw_out, sw_used) = crate::mem::paging::get_vm_advanced_stats();
            let l1 = alloc::format!("  [COW] Fallos resueltos: {} | Paginas clonadas: {} | Demanda: {}", cow_f, cow_c, dem_f);
            let l2 = alloc::format!("  [SWAP] Slots: {}/1024 usados | Swap-In: {} | Swap-Out: {}", sw_used, sw_in, sw_out);
            t.write_line(&l1, LineColor::Info);
            t.write_line(&l2, LineColor::Normal);
            for line in crate::mem::frames::report().lines() {
                t.write_line(&alloc::format!("  {}", line), LineColor::Success);
            }
        },
        b"whoami"
            => t.write_line("  root", LineColor::Success),
        b"hostname"
            => t.write_line("  portix-kernel", LineColor::Normal),
        b"motd"
            => system::cmd_motd(t),
        b"ver" | b"version"
            => system::cmd_ver(t),
        b"uptime" | b"time"
            => system::cmd_uptime(t),
        b"date"
            => system::cmd_date(t),
        b"ticks"
            => system::cmd_ticks(t),
        b"ifconfig" | b"ip" => {
            if crate::drivers::net::nic::is_active() {
                let mac = crate::drivers::net::nic::get_mac();
                let (rx, tx) = crate::drivers::net::nic::get_stats();
                t.write_line("eth0: flags=4163<UP,BROADCAST,RUNNING,MULTICAST>  mtu 1500", LineColor::Success);
                let (ip, nm, gw) = (crate::net::get_ip(), crate::net::get_netmask(), crate::net::get_gateway());
                let l = alloc::format!("        inet {}.{}.{}.{}  netmask {}.{}.{}.{}  gateway {}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3], nm[0], nm[1], nm[2], nm[3], gw[0], gw[1], gw[2], gw[3]);
                t.write_line(&l, LineColor::Normal);
                let mac_str = alloc::format!("        ether {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}  ({})",
                    mac[0], mac[1], mac[2], mac[3], mac[4], mac[5], crate::drivers::net::nic::name());
                t.write_line(&mac_str, LineColor::Normal);
                let stats_str = alloc::format!("        RX packets {} | TX packets {}", rx, tx);
                t.write_line(&stats_str, LineColor::Info);
            } else {
                t.write_line("  Sin red: no hay ninguna tarjeta de red compatible.", LineColor::Warning);
                let l = alloc::format!("  Portix reconoce: {}.", crate::drivers::net::nic::SUPPORTED);
                t.write_line(&l, LineColor::Warning);
                t.write_line("  En VirtualBox: Configuracion > Red > Avanzado > Tipo de adaptador.", LineColor::Warning);
            }
        }
        b"smp" => {
            // [T-025 E3c] `smp on|off` (sin argumento, el estado): planificación de procesos en los AP.
            let a = args.trim_ascii();
            if a == b"on" { crate::arch::smp::set_smp_scheduling(true); }
            else if a == b"off" { crate::arch::smp::set_smp_scheduling(false); }
            let n = crate::arch::smp::cores_online();
            let mut extra = alloc::string::String::new();
            for i in 1..crate::arch::smp::MAX_CORES {
                let nu = &crate::arch::smp::CORES[i];
                if !nu.online.load(core::sync::atomic::Ordering::SeqCst) { continue; }
                extra.push_str(&alloc::format!(" core{}: started={} laps_idle={}", i,
                    nu.processes_started.load(core::sync::atomic::Ordering::SeqCst),
                    nu.idle_iterations.load(core::sync::atomic::Ordering::SeqCst)));
            }
            let msg = alloc::format!("[SMP] scheduling_in_ap={} cores_online={} nproc={}{}",
                if crate::arch::smp::smp_scheduling_active() { "on" } else { "off" }, n, crate::arch::smp::cpu_count(), extra);
            t.write_line(&msg, LineColor::Info);
        }
        b"arp" => {
            // [CIERRE RED] Caché ARP real: `arp` lista, `arp flush` vacía.
            if args.trim_ascii() == b"flush" {
                crate::net::arp_flush();
                t.write_line("[ARP] cache vaciada", LineColor::Warning);
            } else {
                let (cache, (req, rep, exp, fail), now) = crate::net::arp_snapshot();
                t.write_line("Direccion IP     MAC                 edad   ttl    usos", LineColor::Info);
                let mut n = 0;
                for e in cache.iter() {
                    if !e.valid { continue; }
                    n += 1;
                    let age = now.wrapping_sub(e.learned_ticks) / 100;
                    let ttl = (crate::net::ARP_TTL_TICKS / 100).saturating_sub(age);
                    let l = alloc::format!("{:<16} {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}   {:>4}s  {:>4}s  {}",
                        alloc::format!("{}.{}.{}.{}", e.ip[0], e.ip[1], e.ip[2], e.ip[3]), e.mac[0], e.mac[1], e.mac[2], e.mac[3], e.mac[4], e.mac[5], age, ttl, e.hits);
                    t.write_line(&l, LineColor::Normal);
                }
                let st = alloc::format!("[ARP] entradas={} peticiones={} respuestas={} expiradas={} fallos={} ttl={}s", n, req, rep, exp, fail, crate::net::ARP_TTL_TICKS / 100);
                t.write_line(&st, LineColor::Success);
            }
        }
        b"tcp" => {
            // [PRUEBA DE FALLOS] `tcp drop-rx N` / `tcp drop-tx N` / `tcp stale-ts N`
            let a = core::str::from_utf8(args).unwrap_or("").trim();
            if let Some(n) = a.strip_prefix("drop-rx ").and_then(|v| v.trim().parse::<u32>().ok()) {
                crate::net::tcp::DROP_RX.store(n, core::sync::atomic::Ordering::Relaxed);
                t.write_line(&alloc::format!("[TCP-TEST] se descartara adrede el segmento de datos entrante numero {} de la proxima transferencia", n), LineColor::Info);
                return;
            }
            if let Some(n) = a.strip_prefix("drop-tx ").and_then(|v| v.trim().parse::<u32>().ok()) {
                crate::net::tcp::DROP_TX.store(n, core::sync::atomic::Ordering::Relaxed);
                t.write_line(&alloc::format!("[TCP-TEST] no se enviara adrede el segmento de datos saliente numero {} de la proxima transferencia", n), LineColor::Info);
                return;
            }
            if let Some(n) = a.strip_prefix("stale-ts ").and_then(|v| v.trim().parse::<u32>().ok()) {
                crate::net::tcp::STALE_TS.store(n, core::sync::atomic::Ordering::Relaxed);
                t.write_line(&alloc::format!("[TCP-TEST] antes del segmento de datos saliente numero {} se emitira un duplicado con marca de tiempo antigua (PAWS)", n), LineColor::Info);
                return;
            }
            let v = crate::net::tcp::tcp_snapshot();
            t.write_line("id  estado        local                 remoto                rx    vuelo  cwnd   ssthresh  rto    srtt   retx(rto/rapida) rwnd   adv", LineColor::Info);
            for c in v.iter() {
                let l = alloc::format!("{:<3} {:<13} {:<21} {:<21} {:<5} {:<6} {:<6} {:<9} {:<6} {:<6} {:<16} {:<6} {}", c.id, alloc::format!("{:?}", c.state),
                    alloc::format!("{}:{}", c.local_ip.to_string(), c.local_port), alloc::format!("{}:{}", c.remote_ip.to_string(), c.remote_port),
                    c.rx, c.in_flight, c.cwnd, if c.ssthresh == u32::MAX { alloc::string::String::from("inf") } else { alloc::format!("{}", c.ssthresh) }, alloc::format!("{}ms", c.rto_ms), alloc::format!("{}ms", c.srtt_ms), alloc::format!("{}/{}", c.retx_rto, c.retx_fast), c.rwnd, c.adv_wnd);
                t.write_line(&l, LineColor::Normal);
            }
            let (g_rto, g_fast) = crate::net::tcp::tcp_global_stats();
            let (w0, wupd, wdrop) = crate::net::tcp::tcp_window_stats();
            let l = alloc::format!("[TCP] {} conexiones en uso; MSS={} IW={} retransmisiones acumuladas: rto={} rapidas={}", v.len(), crate::net::tcp::TCP_MSS, 10 * crate::net::tcp::TCP_MSS, g_rto, g_fast);
            t.write_line(&l, LineColor::Success);
            if w0 > 0 && wdrop == 0 { t.write_line("[TCP-RWND] control de flujo verificado: ventana cero anunciada, el emisor se detuvo y se reabrio al leer sin perder bytes", LineColor::Success); }
            else if wupd > 0 && wdrop == 0 { t.write_line("[TCP-RWND] control de flujo activo: la ventana bajo de 1 MSS y se reabrio al leer sin perder bytes", LineColor::Success); }
            let sk = crate::net::tcp::tcp_sack_stats();
            let l = alloc::format!("[TCP-SACK] fuera de orden guardados={} huecos cerrados={} ACK con SACK enviados={} recibidos={} retransmisiones selectivas={} segmentos confirmados por SACK={}", sk[0], sk[1], sk[2], sk[3], sk[4], sk[5]);
            t.write_line(&l, LineColor::Success);
            let r7 = crate::net::tcp::tcp_rfc7323_stats();
            let l = alloc::format!("[TCP-7323] escalado de ventana: factor local 2^{} (bufer {} KiB), conexiones con WS={} con marcas de tiempo={} muestras RTT por TSecr={} PAWS drops={}", crate::net::tcp::RCV_WSCALE, crate::net::tcp::RX_BUF_LIMIT / 1024, r7[0], r7[1], r7[2], r7[3]);
            t.write_line(&l, LineColor::Success);
            let l = alloc::format!("[TCP-RWND] bufer de recepcion={} KiB por conexion; ventanas cero anunciadas={} actualizaciones de ventana={} bytes trimmed={}", crate::net::tcp::RX_BUF_LIMIT / 1024, w0, wupd, wdrop);
            t.write_line(&l, LineColor::Success);
        }
        b"ping" => {
            if crate::drivers::net::nic::is_active() {
                let host_str = core::str::from_utf8(args).unwrap_or("").trim();
                let target_ip = if host_str.is_empty() {
                    crate::net::get_gateway()
                } else {
                    match crate::net::dns::resolve(host_str) {
                        Some(ip) => ip,
                        None => {
                            let msg = alloc::format!("ping: no se pudo resolver el host '{}'", host_str);
                            t.write_line(&msg, LineColor::Error);
                            return;
                        }
                    }
                };
                let ip_str = alloc::format!("{}.{}.{}.{}", target_ip[0], target_ip[1], target_ip[2], target_ip[3]);
                let hdr = alloc::format!("PING {} ({}): 28 data bytes", if host_str.is_empty() { &ip_str } else { host_str }, ip_str);
                t.write_line(&hdr, LineColor::Normal);
                // [CIERRE RED] Cada respuesta se ESPERA de verdad y el RTT se
                // mide con el TSC; sin respuesta se informa (antes se imprimía
                // "time=0.8 ms" sin haber recibido nada).
                let mut received = 0u32;
                for seq in 1..=3 {
                    match crate::net::ping_rtt(target_ip, seq, 100) {
                        Ok((bytes, us)) => {
                            received += 1;
                            let msg = alloc::format!("{} bytes from {}: icmp_seq={} time={}.{:03} ms", bytes, ip_str, seq, us / 1000, us % 1000);
                            t.write_line(&msg, LineColor::Success);
                        }
                        Err(e) => {
                            let msg = alloc::format!("icmp_seq={}: {}", seq, e);
                            t.write_line(&msg, LineColor::Error);
                        }
                    }
                }
                let res = alloc::format!("[PING] {} paquetes transmitidos, {} recibidos, {}% perdidos", 3, received, (3 - received) * 100 / 3);
                t.write_line(&res, if received == 3 { LineColor::Success } else { LineColor::Warning });
            } else {
                t.write_line("  ping: network device not available", LineColor::Error);
            }
        }

        // ── Terminal ─────────────────────────────────────────────────────────
        b"clear" | b"cls"
            => t.clear_history(),
        b"echo" | b"print"
            => t.write_bytes(args, LineColor::Normal),
        b"history"
            => system::cmd_history(t),

        // ── Cálculo y conversión ─────────────────────────────────────────────
        b"calc" | b"math" | b"="
            => convert::cmd_calc(t, args),
        b"hex"  => convert::cmd_hex(t, args),
        b"dec"  => convert::cmd_dec(t, args),
        b"bin"  => convert::cmd_bin(t, args),
        b"rgb"  => convert::cmd_rgb(t, args),

        // ── Hardware / depuración ────────────────────────────────────────────
        b"hexdump" | b"dump" | b"hd"
            => debug::cmd_hexdump(t, args),
        b"peek"    => debug::cmd_peek(t, args),
        b"poke"    => debug::cmd_poke(t, args),
        b"cpuid"   => debug::cmd_cpuid(t, args),
        b"pic" | b"lsirq"
            => debug::cmd_pic(t),
        b"gdt"     => debug::cmd_gdt(t),
        b"memtest" => debug::cmd_memtest(t, args),
        b"inb"     => debug::cmd_inb(t, args),
        b"outb"    => debug::cmd_outb(t, args),

        // ── Navegación del sistema de archivos (estilo Unix) ─────────────────
        b"ls" | b"dir"
            => disk::cmd_ls(t, args),
        b"cd" | b"chdir"
            => disk::cmd_cd(t, args),
        b"pwd"
            => disk::cmd_pwd(t),
        b"tree"
            => disk::cmd_tree(t, args),

        // ── Archivos ─────────────────────────────────────────────────────────

        // ── Instalación (CD → HDD) ────────────────────────────────────────
        b"install"
            => install::cmd_install(t, args),
        b"persistence"
            => install::cmd_persistence(t, args),
        b"dmesg"
            => install::cmd_lines(t, crate::system::dmesg::dmesg_command(core::str::from_utf8(args).unwrap_or(""))),
        b"debug"
            => install::cmd_lines(t, crate::system::dmesg::debug_command(core::str::from_utf8(args).unwrap_or(""))),

b"cat" | b"type"
    => disk::cmd_cat(t, args),
        b"touch"
            => disk::cmd_touch(t, args),
        b"write"
            => disk::cmd_write(t, args),
        b"mkdir" | b"md"
            => disk::cmd_mkdir(t, args),
        b"rm" | b"del"
            => disk::cmd_rm(t, args),
        b"mv" | b"ren"
            => disk::cmd_mv(t, args),
        b"stat"
            => disk::cmd_stat(t, args),
        b"edit" | b"nano" | b"editor"
            => disk::cmd_edit(t, args),

        // ── Formateo ─────────────────────────────────────────────────────────
        b"mkfs" | b"format"
            => disk::cmd_mkfs(t, args),

        // ── Disco ATA / DiskPart ─────────────────────────────────────────────
        b"diskpart" | b"diskinfo" | b"drives"
            => disk::cmd_diskpart(t),
        b"diskread" | b"sectors"
            => disk::cmd_diskread(t, args),
        b"diskedit" | b"hexedit"
            => disk::cmd_diskedit(t, args),
        b"diskwrite"
            => disk::cmd_diskwrite(t, args),

        // ── Entretenimiento ──────────────────────────────────────────────────
        b"beep"    => fun::cmd_beep(t, args),
        b"colors" | b"palette"
            => fun::cmd_colors(t),
        b"ascii" | b"art"
            => fun::cmd_ascii_art(t),
        b"banner"  => fun::cmd_banner(t, args),
        b"progress"=> fun::cmd_progress(t),
        b"matrix"  => fun::cmd_matrix(t),
        b"scrolltest" | b"scroll"
            => fun::cmd_scrolltest(t),

        // ── Energía ──────────────────────────────────────────────────────────
        b"poweroff" | b"shutdown" => {
            t.write_line("  Apagando el sistema...", LineColor::Warning);
            crate::drivers::bus::acpi::poweroff();
        }
        b"reboot" | b"restart" => {
            t.write_line("  Reiniciando...", LineColor::Warning);
            crate::drivers::bus::acpi::reboot();
        }

        b"exec" | b"run" => {
            if !try_run_binary(t, args, b"") {
                t.write_line("  Error: ejecutable no encontrado", LineColor::Error);
            }
        }

        // ── Módulos del Kernel en Tiempo de Ejecución (LKM) ───────────────────
        b"lsmod" => {
            let list = crate::lkm::list_modules_text();
            for line in list.lines() {
                t.write_line(line, LineColor::Normal);
            }
        }
        b"insmod" => {
            let arg_str = core::str::from_utf8(args).unwrap_or("").trim();
            if arg_str.is_empty() {
                t.write_line("  Uso: insmod <path_al_module.ko>", LineColor::Warning);
            } else {
                cmd_insmod(t, arg_str);
            }
        }
        b"rmmod" => {
            let arg_str = core::str::from_utf8(args).unwrap_or("").trim();
            if arg_str.is_empty() {
                t.write_line("  Uso: rmmod <name_of_module>", LineColor::Warning);
            } else {
                match crate::lkm::unload_module(arg_str) {
                    Ok(_) => t.write_line(&alloc::format!("  [OK] Modulo '{}' descargado.", arg_str), LineColor::Success),
                    Err(e) => t.write_line(&alloc::format!("  rmmod: error: {}", e), LineColor::Error),
                }
            }
        }

        // ── Ejecutar como comando dinámico de LKM, binario ELF o desconocido ──
        _ => {
            if let Ok(cmd_str) = core::str::from_utf8(cmd) {
                let args_str = core::str::from_utf8(args).unwrap_or("");
                if crate::lkm::ksyms::dispatch_dynamic_cmd(cmd_str, args_str) {
                    return;
                }
            }
            if !try_run_binary(t, cmd, args) {
                let mut buf = alloc::vec::Vec::with_capacity(cmd.len().min(40) + 25);
                buf.extend_from_slice(b"  Comando no encontrado: ");
                buf.extend_from_slice(&cmd[..cmd.len().min(40)]);
                t.write_bytes(&buf, LineColor::Error);
                t.write_line("  Escribe 'help' para ver los comandos disponibles.", LineColor::Normal);
            }
        }
    }
}

fn cmd_insmod(t: &mut Terminal, path: &str) {
    let mut file_path = alloc::string::String::new();
    if !path.starts_with('/') {
        file_path.push_str("/lib/modules/");
        file_path.push_str(path);
    } else {
        file_path.push_str(path);
    }

    t.write_line(&alloc::format!("  [LKM] Cargando modulo: {}", file_path), LineColor::Info);

    // [CICLO 51 / L3] el modulo se lee por el contrato FileSystem
    // (raiz ext2); `read_binary_file` conserva el respaldo FAT solo si la
    // raiz no esta montada.
    let file_data = match crate::elf::read_binary_file(&file_path)
        .or_else(|| crate::elf::read_binary_file(path)) {
        Some(d) if !d.is_empty() => d,
        _ => {
            t.write_line("  insmod: no se pudo leer el archivo del modulo", LineColor::Error);
            return;
        }
    };

    let mod_name = path.rsplit('/').next().unwrap_or(path);
    match crate::lkm::load_module(&file_data, Some(mod_name)) {
        Ok(base) => {
            t.write_line(&alloc::format!("  [OK] Modulo '{}' cargado @ 0x{:016X}", mod_name, base), LineColor::Success);
        }
        Err(e) => {
            t.write_line(&alloc::format!("  insmod: fallo al cargar: {}", e), LineColor::Error);
        }
    }
}

fn try_run_binary(t: &mut Terminal, cmd: &[u8], _args: &[u8]) -> bool {
    let raw_cmd = match core::str::from_utf8(cmd) {
        Ok(s) => s.trim(),
        Err(_) => return false,
    };
    if raw_cmd.is_empty() { return false; }

    let cmd_str = if let Some(sp) = raw_cmd.find(' ') {
        &raw_cmd[..sp]
    } else {
        raw_cmd
    };

    let mut path_buf = alloc::string::String::new();
    if cmd_str.starts_with('/') {
        path_buf.push_str(cmd_str);
    } else {
        path_buf.push_str("/bin/");
        path_buf.push_str(cmd_str);
    }

    t.write_line(&alloc::format!("  [EXEC] Cargando: {}", path_buf), LineColor::Info);

    let pid_opt = crate::elf::elf_load_from_path_and_create_args(&path_buf, cmd_str, raw_cmd)
        .or_else(|| {
            // PATH del sistema: los paquetes (pkg) instalan en /usr/bin.
            if cmd_str.starts_with('/') { return None; }
            let alt_path = alloc::format!("/usr/bin/{}", cmd_str);
            crate::elf::elf_load_from_path_and_create_args(&alt_path, cmd_str, raw_cmd)
        })
        .or_else(|| {
            let alt_path = alloc::format!("/PORTIX/{}", cmd_str);
            crate::elf::elf_load_from_path_and_create_args(&alt_path, cmd_str, raw_cmd)
        })
        .or_else(|| {
            if cmd_str == "hello" || cmd_str == "sh" {
                // El hello del userland se reemplaza durante la build; este
                // fallback mínimo tiene una entrada estable propia.
                let hello_elf = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../build/hello-kernel-fallback.elf"));
                crate::elf::elf_load_and_create_process_args(hello_elf, cmd_str, raw_cmd)
            } else {
                None
            }
        });

    if let Some(pid) = pid_opt {
        // [Defecto 8] El proceso hereda el CWD del terminal: el terminal mantiene
        // su propio cwd (estado de la consola) y sin este traspaso el proceso
        // arranca con "/", getcwd devuelve "/" y las rutas relativas de las
        // herramientas (cmake/moc: "SRC:/build/...") se resuelven contra la raíz.
        crate::process::with_process_mut(pid, |p| {
            let l = t.cwd_len.min(p.cwd.len());
            p.cwd[..l].copy_from_slice(&t.cwd[..l]);
            p.cwd_len = l;
            // [T-139, RFC-0004] La consola es el supervisor interactivo: concede
            // a lo que lanza lo que su función necesita. Al escritorio que ella
            // misma abre por consola (la orden `desktop` y la sección Store) le
            // concede la pantalla (MMIO del framebuffer) y la entrada; a sus dos
            // herramientas interactivas (portix-bench y test_posix) el
            // dispositivo de entrada. El resto corre sin concesión: la TEST 4966
            // exige que un hijo a uid 1001 siga sin entrada, y root administra
            // el resto del hardware con GRANT_DEVICE.
            if p.dev_grant_n + 2 <= crate::process::types::DEV_GRANT_MAX {
                if cmd_str == "portix-wm" {
                    let m = *crate::graphics::driver::framebuffer::FB_MODE.lock();
                    if m.width > 0 {
                        let fb_len = ((m.pitch as u64) * (m.height as u64) + 0xFFF) & !0xFFF;
                        let len = if fb_len < 0x40_0000 { 0x40_0000 } else { fb_len };
                        p.dev_grants[p.dev_grant_n] = crate::process::types::DevGrant {
                            kind: crate::process::types::DEV_KIND_MMIO,
                            base: m.phys,
                            len,
                        };
                        p.dev_grant_n += 1;
                    }
                }
                if cmd_str == "portix-wm"
                    || cmd_str == "portix-bench"
                    || cmd_str == "test_posix"
                {
                    p.dev_grants[p.dev_grant_n] = crate::process::types::DevGrant {
                        kind: crate::process::types::DEV_KIND_INPUT,
                        base: 0,
                        len: 0,
                    };
                    p.dev_grant_n += 1;
                }
            }
        });
        t.write_line(&alloc::format!("  [RUN] Ejecutando PID {} en Ring 3...", pid), LineColor::Success);
        crate::process::set_current(pid);
        // [CONTROL DE TRABAJOS] el proceso lanzado es el grupo de primer plano
        // de la consola: ^C/^Z por la serie le llegan como SIGINT/SIGTSTP.
        crate::process::set_fg_pgid(pid);
        let d_cgn = crate::arch::bkl::release_all(); // [E3d] el proceso corre sin el cerrojo
        unsafe {
            crate::arch::ring3::enter_ring3_asm();
        }
        crate::arch::bkl::reacquire(d_cgn);
        crate::process::set_fg_pgid(0);
        // [T-112] Lo tecleado para el programa no es de la consola.
        crate::arch::isr_handlers::drain_console_scancodes();
        t.write_line(&alloc::format!("  [OK] Proceso PID {} finalizado", pid), LineColor::Info);
        // [T-042] Trazas del regreso a la consola: si el `run` muere después del
        // [OK], con estas dos líneas se sabe si se quedó en el volcado del ext2.
        crate::drivers::serial::write_str("[RUN] de vuelta en la consola: sincronizando ext2\n");
        // [T-012] Al volver a la consola se vuelca lo diferido del ext2 (superbloque/GDT
        // + FLUSH CACHE): la imagen en el anfitrión queda coherente al terminar cada `run`.
        let _ = crate::drivers::storage::vfs::sync_all();
        crate::drivers::serial::write_str("[RUN] ext2 sincronizado: prompt en camino\n");
        return true;
    }

    false
}