// console/terminal/commands/mod.rs — PORTIX Kernel v0.7.5
// Tabla de dispatch central.

pub mod system;
pub mod debug;
pub mod convert;
pub mod fun;
pub mod disk;
pub mod install;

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
    let _cgn = crate::arch::bkl::Guard::tomar();
    // [2.2.0] Las órdenes de la consola no difieren sus escrituras de ext2:
    // lo pendiente (de un proceso anterior) se vuelca antes, para que las
    // órdenes que leen el disco crudo vean lo escrito, y lo suyo al acabar
    // (se suelta antes que el cerrojo grande). Como hasta ahora en la consola.
    struct VolcarAlSalir;
    impl Drop for VolcarAlSalir {
        fn drop(&mut self) { crate::drivers::storage::vfs::volcar_pendientes(); }
    }
    crate::drivers::storage::vfs::volcar_pendientes();
    let _volcar = VolcarAlSalir;
    match cmd {
        // ── Ayuda ────────────────────────────────────────────────────────────
        b"help" | b"ayuda" | b"?" | b"h"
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
            => t.write_line("  PORTIX 2.1.1 x86_64 bare-metal #1", LineColor::Normal),
        // [CICLO 51] verificador de invariantes de cada sistema de ficheros
        // montado bajo el contrato SistemaDeFicheros (ext2: mapas de bits,
        // contadores, arbol de directorios y enlaces). Imprime una linea por
        // montaje: LIMPIO o INCOHERENTE con el detalle.
        b"fsverify" | b"verificar-fs" => {
            let informes = crate::drivers::storage::vfs::verificar_todos();
            if informes.is_empty() {
                t.write_line("  [FSVERIFY] sin sistemas de ficheros bajo contrato", LineColor::Error);
            }
            for (ruta, tipo, inf) in informes.iter() {
                let linea = alloc::format!("  [FSVERIFY] {} ({}) -> {} inodos={} bloques={} incoherencias={}", ruta, tipo,
                    if inf.limpio() { "LIMPIO" } else { "INCOHERENTE" },
                    inf.inodos_revisados, inf.bloques_revisados, inf.incoherencias.len());
                t.write_line(&linea, if inf.limpio() { LineColor::Success } else { LineColor::Error });
                for inc in inf.incoherencias.iter().take(8) {
                    t.write_line(&alloc::format!("    - {}", inc), LineColor::Error);
                }
            }
        },
        b"asistente" | b"welcome" => {
            t.write_line("  [ASISTENTE] Asistente de Inicio y Centro de Bienvenida Activo", LineColor::Success);
            t.write_line("  - Todo el software integrado esta disponible desde el Segundo Uno", LineColor::Normal);
            t.write_line("  - Compatibilidad binaria Linux (ELF x86-64, musl; glibc en curso): ver `pkg`", LineColor::Normal);
            t.write_line("  - Suite de Benchmarks Bare-Metal: Listo en /bin/portix-bench", LineColor::Normal);
            t.write_line("  - Entorno de Escritorio Real: Ventanas, Dock y Accesos Directos OK", LineColor::Normal);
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
            let m = crate::system::bench::medir();
            for l in crate::system::bench::lineas(&m).iter() {
                t.write_line(&alloc::format!("  {}", l), LineColor::Normal);
            }
        },
        b"test_ui" | b"test_gui" => {
            // [T-106] Cada línea sale SÓLO si pasaron los pasos que describe
            // (`ok(n)`: pasaron los pasos 1..=n de `run_interactive_verification`).
            // Antes las doce líneas se imprimían juntas tras un único `bool` y el
            // runner sacaba doce resultados de él; una («escritorios virtuales
            // 1-4») ni siquiera tenía paso. `scripts/auditoria/banners.json`
            // fija la guarda de cada línea que lee el runner.
            let r = crate::ui::window::WindowManager::run_interactive_verification();
            let superados: u8 = match r { Ok(()) => u8::MAX, Err(p) => p.saturating_sub(1) };
            let ok = |n: u8| superados >= n;
            if r.is_ok() { t.write_line("  [OK] UI Window Compositor & User Interaction: 100% PASS", LineColor::Success); }
            if ok(12) { t.write_line("  - Menu Portix: se abre desde las dos barras y lanza Calculadora, Monitor y Consola de recuperacion OK", LineColor::Normal); }
            if ok(4) { t.write_line("  - Calculadora: Evaluacion aritmetica interactiva (7*6=42, +8=50, clics; division por 0 avisa) OK", LineColor::Normal); }
            if ok(5) { t.write_line("  - Monitor: Conmutacion de 4 pestanas (CPU, Memoria, Procesos, Red) por teclado y clic OK", LineColor::Normal); }
            if ok(12) { t.write_line("  - Consola de recuperacion: teclado, uptime, ps y free con datos reales OK", LineColor::Normal); }
            if ok(10) { t.write_line("  - Compositor: Arrastre de ventanas y orden Z, redimension, minimizar desde la barra y cerrar OK", LineColor::Normal); }
            if ok(8) { t.write_line("  - Archivos: carpeta personal, lugares, Subir y Atras OK", LineColor::Normal); }
            if ok(9) { t.write_line("  - Editor: escritura, salto de linea y borrado en memoria OK", LineColor::Normal); }
            if ok(6) { t.write_line("  - Datos reales: tabla de procesos, estado de red y reloj del RTC OK", LineColor::Normal); }
            if ok(11) { t.write_line("  - Apagar: pide confirmacion antes de apagar OK", LineColor::Normal); }
            if ok(14) { t.write_line("  - Pipelines: Tuberias y filtros interactivos (cat | grep) OK", LineColor::Normal); }
            if ok(13) { t.write_line("  - Redireccion: Escritura y persistencia VFS (>) OK", LineColor::Normal); }
            if ok(15) { t.write_line("  - VFS: Montaje de particiones Ext2 y Page Cache OK", LineColor::Normal); }
            if let Err(p) = r {
                let nombre = crate::ui::window::verification::PASOS_UI.get((p as usize).wrapping_sub(1)).copied().unwrap_or("?");
                t.write_line(&alloc::format!("  [FAIL] UI Window Compositor test failed: paso {} ({})", p, nombre), LineColor::Error);
            }
        },
        b"usb" | b"xhci" => {
            let rep = crate::drivers::bus::xhci::XHCI_DEV.lock().generate_telemetry();
            for l in rep.lines() {
                t.write_line(l, LineColor::Info);
            }
        },
        b"silicio" | b"silicon" | b"hwprobe" => {
            // `silicio` muestra el informe de los cuatro controladores;
            // `silicio test` vuelve a ejecutar el ensayo sobre el hardware vivo.
            let reensayar = core::str::from_utf8(args).unwrap_or("").trim() == "test";
            let res = if reensayar {
                let r = crate::drivers::silicon::ejecutar_ensayo();
                crate::drivers::silicon::registrar_resultado(r);
                r
            } else {
                crate::drivers::silicon::ultimo_resultado()
            };
            if !reensayar {
                let rep = crate::drivers::silicon::informe();
                for l in rep.lines() {
                    t.write_line(l, LineColor::Normal);
                }
            }
            let l1 = alloc::format!(
                "  [SILICIO] NVMe {} | SATA {} | USB {} | HDA {} | veredicto {}",
                if res.nvme_presente { if res.nvme_operativo && res.nvme_round_trip && res.nvme_firma_ok { "verificado" } else { "presente sin verificar" } } else { "ausente" },
                if res.sata_presente { if res.sata_round_trip && res.sata_firma_ok { "verificado" } else { "presente sin verificar" } } else { "ausente" },
                if res.usb_presente { if res.usb_descriptor { "descriptor leido" } else { "presente sin descriptor" } } else { "ausente" },
                if res.hda_presente { if res.hda_codec { "codec identificado" } else { "sin codec" } } else { "ausente" },
                res.veredicto());
            t.write_line(&l1, if res.todo_ok() { LineColor::Success } else { LineColor::Error });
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
            let mut recibidos = 0u32;
            for seq in 1..=3 {
                match crate::net::ipv6::ping6_rtt(&target, seq, 100) {
                    Ok((bytes, us)) => { recibidos += 1; t.write_line(&alloc::format!("{} bytes from {}: icmp6_seq={} time={}.{:03} ms", bytes, ip_str, seq, us / 1000, us % 1000), LineColor::Success); }
                    Err(e) => { t.write_line(&alloc::format!("icmp6_seq={}: {}", seq, e), LineColor::Error); }
                }
            }
            t.write_line(&alloc::format!("[PING6] {} paquetes transmitidos, {} recibidos, {}% perdidos", 3, recibidos, (3 - recibidos) * 100 / 3), if recibidos == 3 { LineColor::Success } else { LineColor::Warning });
        },
        b"abstatus" | b"ab" | b"abslot" | b"rollback" => {
            // [T-009] Estado A/B leido del DISCO, no de una variable en RAM.
            let texto = crate::drivers::storage::ab_slot::texto_estado();
            for linea in texto.lines() {
                t.write_line(linea, LineColor::Info);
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
        b"profiler" | b"perfil" | b"perf" => {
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
            let rep = crate::system::autocomprobacion::get_abi_report();
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Info);
            }
        },
        b"abicoverage" | b"cobertura" => {
            let rep = crate::system::devsuite::get_linux_coverage_report();
            for line in rep.split('\n') {
                t.write_line(line, LineColor::Info);
            }
        },
        b"certify" | b"autocomprobacion" => {
            let rep = crate::system::autocomprobacion::get_certification_report();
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
            for line in crate::mem::frames::informe().lines() {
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
        b"date" | b"fecha"
            => system::cmd_fecha(t),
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
                    mac[0], mac[1], mac[2], mac[3], mac[4], mac[5], crate::drivers::net::nic::nombre());
                t.write_line(&mac_str, LineColor::Normal);
                let stats_str = alloc::format!("        RX packets {} | TX packets {}", rx, tx);
                t.write_line(&stats_str, LineColor::Info);
            } else {
                t.write_line("  Sin red: no hay ninguna tarjeta de red compatible.", LineColor::Warning);
                let l = alloc::format!("  Portix reconoce: {}.", crate::drivers::net::nic::RECONOCIDAS);
                t.write_line(&l, LineColor::Warning);
                t.write_line("  En VirtualBox: Configuracion > Red > Avanzado > Tipo de adaptador.", LineColor::Warning);
            }
        }
        b"smp" => {
            // [T-025 E3c] `smp on|off|estado`: planificación de procesos en los AP.
            let a = args.trim_ascii();
            if a == b"on" { crate::arch::smp::fijar_planificacion_smp(true); }
            else if a == b"off" { crate::arch::smp::fijar_planificacion_smp(false); }
            let n = crate::arch::smp::nucleos_en_linea();
            let mut extra = alloc::string::String::new();
            for i in 1..crate::arch::smp::MAX_CORES {
                let nu = &crate::arch::smp::NUCLEOS[i];
                if !nu.en_linea.load(core::sync::atomic::Ordering::SeqCst) { continue; }
                extra.push_str(&alloc::format!(" nucleo{}: arrancados={} vueltas_ocioso={}", i,
                    nu.procesos_arrancados.load(core::sync::atomic::Ordering::SeqCst),
                    nu.vueltas_ocioso.load(core::sync::atomic::Ordering::SeqCst)));
            }
            let msg = alloc::format!("[SMP] planificacion_en_ap={} nucleos_en_linea={} nproc={}{}",
                if crate::arch::smp::planificacion_smp_activa() { "on" } else { "off" }, n, crate::arch::smp::cpu_count(), extra);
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
                    let edad = now.wrapping_sub(e.learned_ticks) / 100;
                    let ttl = (crate::net::ARP_TTL_TICKS / 100).saturating_sub(edad);
                    let l = alloc::format!("{:<16} {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}   {:>4}s  {:>4}s  {}",
                        alloc::format!("{}.{}.{}.{}", e.ip[0], e.ip[1], e.ip[2], e.ip[3]), e.mac[0], e.mac[1], e.mac[2], e.mac[3], e.mac[4], e.mac[5], edad, ttl, e.hits);
                    t.write_line(&l, LineColor::Normal);
                }
                let st = alloc::format!("[ARP] entradas={} peticiones={} respuestas={} expiradas={} fallos={} ttl={}s", n, req, rep, exp, fail, crate::net::ARP_TTL_TICKS / 100);
                t.write_line(&st, LineColor::Success);
            }
        }
        b"tcp" | b"conexiones" => {
            // [PRUEBA DE FALLOS] `tcp perder-rx N` / `tcp perder-tx N`
            let a = core::str::from_utf8(args).unwrap_or("").trim();
            if let Some(n) = a.strip_prefix("perder-rx ").and_then(|v| v.trim().parse::<u32>().ok()) {
                crate::net::tcp::DROP_RX.store(n, core::sync::atomic::Ordering::Relaxed);
                t.write_line(&alloc::format!("[TCP-PRUEBA] se descartara adrede el segmento de datos entrante numero {} de la proxima transferencia", n), LineColor::Info);
                return;
            }
            if let Some(n) = a.strip_prefix("perder-tx ").and_then(|v| v.trim().parse::<u32>().ok()) {
                crate::net::tcp::DROP_TX.store(n, core::sync::atomic::Ordering::Relaxed);
                t.write_line(&alloc::format!("[TCP-PRUEBA] no se enviara adrede el segmento de datos saliente numero {} de la proxima transferencia", n), LineColor::Info);
                return;
            }
            if let Some(n) = a.strip_prefix("ts-vieja ").and_then(|v| v.trim().parse::<u32>().ok()) {
                crate::net::tcp::STALE_TS.store(n, core::sync::atomic::Ordering::Relaxed);
                t.write_line(&alloc::format!("[TCP-PRUEBA] antes del segmento de datos saliente numero {} se emitira un duplicado con marca de tiempo antigua (PAWS)", n), LineColor::Info);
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
            let l = alloc::format!("[TCP-7323] escalado de ventana: factor local 2^{} (bufer {} KiB), conexiones con WS={} con marcas de tiempo={} muestras RTT por TSecr={} descartes PAWS={}", crate::net::tcp::RCV_WSCALE, crate::net::tcp::RX_BUF_LIMIT / 1024, r7[0], r7[1], r7[2], r7[3]);
            t.write_line(&l, LineColor::Success);
            let l = alloc::format!("[TCP-RWND] bufer de recepcion={} KiB por conexion; ventanas cero anunciadas={} actualizaciones de ventana={} bytes recortados={}", crate::net::tcp::RX_BUF_LIMIT / 1024, w0, wupd, wdrop);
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
                let mut recibidos = 0u32;
                for seq in 1..=3 {
                    match crate::net::ping_rtt(target_ip, seq, 100) {
                        Ok((bytes, us)) => {
                            recibidos += 1;
                            let msg = alloc::format!("{} bytes from {}: icmp_seq={} time={}.{:03} ms", bytes, ip_str, seq, us / 1000, us % 1000);
                            t.write_line(&msg, LineColor::Success);
                        }
                        Err(e) => {
                            let msg = alloc::format!("icmp_seq={}: {}", seq, e);
                            t.write_line(&msg, LineColor::Error);
                        }
                    }
                }
                let res = alloc::format!("[PING] {} paquetes transmitidos, {} recibidos, {}% perdidos", 3, recibidos, (3 - recibidos) * 100 / 3);
                t.write_line(&res, if recibidos == 3 { LineColor::Success } else { LineColor::Warning });
            } else {
                t.write_line("  ping: network device not available", LineColor::Error);
            }
        }

        // ── Terminal ─────────────────────────────────────────────────────────
        b"clear" | b"cls" | b"limpiar"
            => t.clear_history(),
        b"echo" | b"print"
            => t.write_bytes(args, LineColor::Normal),
        b"history" | b"historial"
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
        b"ls" | b"dir" | b"listar"
            => disk::cmd_ls(t, args),
        b"cd" | b"chdir"
            => disk::cmd_cd(t, args),
        b"pwd" | b"ruta"
            => disk::cmd_pwd(t),
        b"tree" | b"arbol"
            => disk::cmd_tree(t, args),

        // ── Archivos ─────────────────────────────────────────────────────────

        // ── Instalación (CD → HDD) ────────────────────────────────────────
        b"install" | b"instalar"
            => install::cmd_install(t, args),
        b"persistencia" | b"persistence"
            => install::cmd_persistencia(t, args),
        b"dmesg"
            => install::cmd_lineas(t, crate::system::dmesg::orden_dmesg(core::str::from_utf8(args).unwrap_or(""))),
        b"depuracion"
            => install::cmd_lineas(t, crate::system::dmesg::orden_depuracion(core::str::from_utf8(args).unwrap_or(""))),

b"cat" | b"type"
    => disk::cmd_cat(t, args),
        b"touch" | b"nuevo"
            => disk::cmd_touch(t, args),
        b"write" | b"escribir"
            => disk::cmd_write(t, args),
        b"mkdir" | b"md"
            => disk::cmd_mkdir(t, args),
        b"rm" | b"del" | b"eliminar"
            => disk::cmd_rm(t, args),
        b"mv" | b"ren" | b"renombrar"
            => disk::cmd_mv(t, args),
        b"stat" | b"info_archivo"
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
        b"colors" | b"palette" | b"colores"
            => fun::cmd_colors(t),
        b"ascii" | b"art"
            => fun::cmd_ascii_art(t),
        b"banner"  => fun::cmd_banner(t, args),
        b"progress"=> fun::cmd_progress(t),
        b"matrix"  => fun::cmd_matrix(t),
        b"scrolltest" | b"scroll"
            => fun::cmd_scrolltest(t),

        // ── Energía ──────────────────────────────────────────────────────────
        b"poweroff" | b"shutdown" | b"apagar" => {
            t.write_line("  Apagando el sistema...", LineColor::Warning);
            crate::drivers::bus::acpi::poweroff();
        }
        b"reboot" | b"restart" | b"reiniciar" => {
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
                t.write_line("  Uso: insmod <ruta_al_modulo.ko>", LineColor::Warning);
            } else {
                cmd_insmod(t, arg_str);
            }
        }
        b"rmmod" => {
            let arg_str = core::str::from_utf8(args).unwrap_or("").trim();
            if arg_str.is_empty() {
                t.write_line("  Uso: rmmod <nombre_del_modulo>", LineColor::Warning);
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

    // [CICLO 51 / L3] el modulo se lee por el contrato SistemaDeFicheros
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
        });
        t.write_line(&alloc::format!("  [RUN] Ejecutando PID {} en Ring 3...", pid), LineColor::Success);
        crate::process::set_current(pid);
        // [CONTROL DE TRABAJOS] el proceso lanzado es el grupo de primer plano
        // de la consola: ^C/^Z por la serie le llegan como SIGINT/SIGTSTP.
        crate::process::set_fg_pgid(pid);
        let d_cgn = crate::arch::bkl::soltar_todo(); // [E3d] el proceso corre sin el cerrojo
        unsafe {
            crate::arch::ring3::enter_ring3_asm();
        }
        crate::arch::bkl::retomar(d_cgn);
        crate::process::set_fg_pgid(0);
        t.write_line(&alloc::format!("  [OK] Proceso PID {} finalizado", pid), LineColor::Info);
        // [T-042] Trazas del regreso a la consola: si el `run` muere después del
        // [OK], con estas dos líneas se sabe si se quedó en el volcado del ext2.
        crate::drivers::serial::write_str("[RUN] de vuelta en la consola: sincronizando ext2\n");
        // [T-012] Al volver a la consola se vuelca lo diferido del ext2 (superbloque/GDT
        // + FLUSH CACHE): la imagen en el anfitrión queda coherente al terminar cada `run`.
        let _ = crate::drivers::storage::vfs::sincronizar_todos();
        crate::drivers::serial::write_str("[RUN] ext2 sincronizado: prompt en camino\n");
        return true;
    }

    false
}