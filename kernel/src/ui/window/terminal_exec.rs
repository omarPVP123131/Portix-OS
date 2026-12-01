use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::arch::hardware::HardwareInfo;
use crate::time::pit;
use super::types::*;

impl WindowManager {
    fn filter_pipeline_stage(&self, stage: &str, input: Vec<String>) -> Vec<String> {
        let trimmed = stage.trim();
        let (cmd, arg) = if let Some(sp) = trimmed.find(' ') {
            (&trimmed[..sp], trimmed[sp + 1..].trim())
        } else {
            (trimmed, "")
        };

        match cmd {
            "grep" => {
                if arg.is_empty() { return input; }
                input.into_iter().filter(|l| l.contains(arg)).collect()
            }
            "wc" => {
                let lines = input.len();
                let mut words = 0;
                let mut bytes = 0;
                for l in &input {
                    words += l.split_ascii_whitespace().count();
                    bytes += l.len() + 1;
                }
                alloc::vec![format!("      {}       {}      {}", lines, words, bytes)]
            }
            "head" => {
                let n = arg.parse::<usize>().unwrap_or(10);
                input.into_iter().take(n).collect()
            }
            "tail" => {
                let n = arg.parse::<usize>().unwrap_or(10);
                let start = input.len().saturating_sub(n);
                input.into_iter().skip(start).collect()
            }
            _ => input,
        }
    }

    pub fn run_command_capture(&mut self, cmd: &str, hw: &HardwareInfo) -> Vec<String> {
        let trimmed = cmd.trim();
        if trimmed.is_empty() { return Vec::new(); }
        let (first, rest) = if let Some(sp) = trimmed.find(' ') {
            (&trimmed[..sp], trimmed[sp + 1..].trim())
        } else {
            (trimmed, "")
        };

        let mut lines = Vec::new();
        match first {
            "uname" => {
                lines.push(format!("PORTIX {} x86_64 bare-metal (100% Rust)", crate::version::PORTIX_VERSION));
            }
            "uptime" => {
                let secs = pit::ticks() / 100;
                let mins = secs / 60;
                let hrs = mins / 60;
                lines.push(format!("Portix OS v{} up {}h {}m {}s (PIT ticks: {})", crate::version::PORTIX_VERSION, hrs, mins % 60, secs % 60, pit::ticks()));
            }
            "free" | "mem" => {
                // [2.1.1] Marcos reales de 4 KB (antes, cifras fijas).
                let (total, libres, _, _) = crate::mem::marcos::estadisticas();
                let kb = |m: usize| m * 4;
                lines.push(format!("Memoria: Total {} KB, Usada {} KB, Libre {} KB",
                    kb(total), kb(total.saturating_sub(libres)), kb(libres)));
            }
            "ps" => {
                // [2.1.1] Tabla real de procesos (antes, cinco filas fijas).
                lines.push(String::from("  PID  PPID USER   STATE   TIME COMMAND"));
                let mut pids = crate::process::get_all_active_pids();
                pids.sort_unstable();
                for pid in pids {
                    if let Some(p) = crate::process::get_process_snapshot(pid) {
                        use crate::process::ProcessState as E;
                        let st = match p.state { E::Running => "RUN", E::Ready => "READY", E::Blocked => "SLEEP",
                            E::Zombie => "ZOMB", E::Stopped => "STOP", E::Dead => "-" };
                        let user = if p.uid == 0 { String::from("root") } else { format!("{}", p.uid) };
                        let s = p.cpu_ticks / 100;
                        let nombre = core::str::from_utf8(&p.name[..p.name_len.min(32)]).unwrap_or("?");
                        lines.push(format!("{:>5} {:>5} {:<6} {:<5} {:02}:{:02} {}", p.pid, p.ppid, user, st, s / 60, s % 60, nombre));
                    }
                }
            }
            "pwd" => {
                lines.push(self.term_cwd.clone());
            }
            "cd" => {
                if rest.is_empty() || rest == "~" {
                    self.term_cwd = String::from("/home/user");
                } else if rest == ".." {
                    if self.term_cwd != "/" {
                        if let Some(pos) = self.term_cwd.rfind('/') {
                            self.term_cwd = if pos == 0 { String::from("/") } else { String::from(&self.term_cwd[..pos]) };
                        }
                    }
                } else if rest.starts_with('/') {
                    self.term_cwd = String::from(rest);
                } else {
                    if self.term_cwd == "/" {
                        self.term_cwd = format!("/{}", rest);
                    } else {
                        self.term_cwd = format!("{}/{}", self.term_cwd, rest);
                    }
                }
            }
            "ls" | "dir" => {
                let target = if rest.is_empty() {
                    self.term_cwd.clone()
                } else if rest.starts_with('/') {
                    String::from(rest)
                } else {
                    if self.term_cwd == "/" { format!("/{}", rest) } else { format!("{}/{}", self.term_cwd, rest) }
                };
                let items = list_vfs_dir(&target);
                if items.is_empty() {
                    lines.push(format!("ls: no se pudo leer '{}'", target));
                } else {
                    let mut l = String::new();
                    for (i, it) in items.iter().enumerate() {
                        let name_fmt = if it.is_dir { format!("{}/ ", it.name) } else { format!("{} ", it.name) };
                        l.push_str(&name_fmt);
                        if l.len() > 60 || i + 1 == items.len() {
                            lines.push(l.clone());
                            l.clear();
                        }
                    }
                }
            }
            "cat" => {
                if rest.is_empty() {
                    lines.push(String::from("Uso: cat <archivo>"));
                } else {
                    let path = if rest.starts_with('/') {
                        String::from(rest)
                    } else {
                        if self.term_cwd == "/" { format!("/{}", rest) } else { format!("{}/{}", self.term_cwd, rest) }
                    };
                    if let Some(content) = read_vfs_file(&path) {
                        for l in content.lines() {
                            lines.push(String::from(l));
                        }
                    } else {
                        lines.push(format!("cat: {}: No such file or directory", path));
                    }
                }
            }
            "echo" => {
                lines.push(String::from(rest));
            }
            "clear" => {
                self.term_lines.clear();
            }
            "help" => {
                lines.push(String::from("Comandos: uname, uptime, free, ps, ls, cd, pwd, cat, echo, clear, edit, calc, files, monitor, help, mount, date, cache"));
                lines.push(String::from("Sistema: install N, persistencia, dmesg [N|-g TEXTO], depuracion on|off"));
                lines.push(String::from("Terminal real: bash, nano <fichero>, exec <programa> (cualquier ELF de /bin o /usr/bin). Ctrl+Alt+T abre bash."));
            }
            "cpu" => {
                lines.push(format!("CPU: {}", hw.cpu.brand_str()));
            }
            "date" => {
                // [2.1.0] RTC CMOS real (antes una fecha fija de 2026-09-25).
                let (y, mo, d, h, mi, se) = crate::time::rtc::civil_from_epoch(crate::time::rtc::now_epoch());
                lines.push(format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC", y, mo, d, h, mi, se));
            }
            "whoami" => {
                lines.push(String::from("root"));
            }
            "ping" => {
                // [2.2.0] Antes inventaba dos respuestas («time=0.8 ms») sin
                // enviar nada. Ahora, como la consola del núcleo: ICMP Echo
                // real con el RTT medido y sin respuesta se dice.
                if !crate::drivers::net::nic::is_active() {
                    lines.push(String::from("ping: no hay tarjeta de red activa"));
                } else {
                    let ip = if rest.is_empty() {
                        Some(crate::net::get_gateway())
                    } else {
                        crate::net::dns::resolve(rest)
                    };
                    match ip {
                        None => lines.push(format!("ping: no se pudo resolver el host '{}'", rest)),
                        Some(ip) => {
                            let ip_str = format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]);
                            lines.push(format!("PING {} ({}): 28 data bytes", if rest.is_empty() { &ip_str } else { rest }, ip_str));
                            let mut recibidos = 0u32;
                            for seq in 1..=3 {
                                match crate::net::ping_rtt(ip, seq, 100) {
                                    Ok((bytes, us)) => {
                                        recibidos += 1;
                                        lines.push(format!("{} bytes from {}: icmp_seq={} time={}.{:03} ms", bytes, ip_str, seq, us / 1000, us % 1000));
                                    }
                                    Err(e) => lines.push(format!("icmp_seq={}: {}", seq, e)),
                                }
                            }
                            lines.push(format!("[PING] 3 paquetes transmitidos, {} recibidos, {}% perdidos", recibidos, (3 - recibidos) * 100 / 3));
                        }
                    }
                }
            }
            "mount" => {
                // [2.1.0] la tabla real (la misma de /proc/mounts); antes era
                // un texto fijo que decía que la raíz era FAT32.
                for l in crate::drivers::storage::vfs::proc_mounts().lines() {
                    let c: Vec<&str> = l.split(' ').collect();
                    if c.len() >= 4 {
                        lines.push(format!("{} on {} type {} ({})", c[0], c[1], c[2], c[3]));
                    }
                }
            }
            "cache" => {
                let (hits, misses, ratio) = crate::drivers::storage::cache::cache_get_stats();
                lines.push(format!("Page Cache: {} aciertos, {} fallos, {}% tasa de exito", hits, misses, ratio));
            }
            "cow" | "vm" => {
                let (cow_f, cow_c, dem_f, sw_in, sw_out, sw_used) = crate::mem::paging::get_vm_advanced_stats();
                lines.push(format!("[COW] Fallos resueltos: {} | Paginas clonadas: {} | Demanda: {}", cow_f, cow_c, dem_f));
                lines.push(format!("[SWAP] Slots: {}/1024 usados | Swap-In: {} | Swap-Out: {}", sw_used, sw_in, sw_out));
            }
            "usb" | "xhci" => {
                for l in crate::drivers::bus::xhci::XHCI_DEV.lock().generate_telemetry().lines() {
                    lines.push(String::from(l));
                }
            }
            "silicio" | "silicon" | "hwprobe" => {
                for l in crate::drivers::silicon::informe().lines() {
                    lines.push(String::from(l));
                }
                let res = crate::drivers::silicon::ultimo_resultado();
                lines.push(format!("[SILICIO] NVMe {} | SATA {} | USB {} | HDA {} | {}",
                    if res.nvme_round_trip { "verificado" } else if res.nvme_presente { "presente" } else { "ausente" },
                    if res.sata_round_trip { "verificado" } else if res.sata_presente { "presente" } else { "ausente" },
                    if res.usb_descriptor { "descriptor leido" } else if res.usb_presente { "presente" } else { "ausente" },
                    if res.hda_codec { "codec identificado" } else if res.hda_presente { "presente" } else { "ausente" },
                    res.veredicto()));
            }
            "ip6" | "ipv6" => {
                let s = crate::net::ipv6::IPV6_STATE.lock();
                let global = s.global_addr.as_ref().map_or(String::from("ninguna"), |a| a.to_string());
                lines.push(format!("[IPV6] Link-Local: {} | Global: {}", s.link_local.to_string(), global));
                lines.push(format!("[NDP] Vecinos en cache: {} entradas | Rutas: {}", s.ndp_cache.len(), s.routing_table.len()));
            }
            "abslot" | "rollback" | "abstatus" | "ab" => {
                // [T-009] Estado leido del DISCO (ab_slot), no de una variable
                // en RAM. El AB_UPDATE de installer.rs se conserva para no
                // romper otras rutas, pero ya no es la fuente de verdad.
                for linea in crate::drivers::storage::ab_slot::texto_estado().lines() {
                    lines.push(format!("{}", linea));
                }
            }
            "edit" => {
                if !rest.is_empty() {
                    let path = if rest.starts_with('/') {
                        String::from(rest)
                    } else {
                        if self.term_cwd == "/" { format!("/{}", rest) } else { format!("{}/{}", self.term_cwd, rest) }
                    };
                    self.editor_load_file(&path);
                }
                self.restore_window(4);
            }
            "calc" | "calculadora" => {
                self.restore_window(2);
            }
            "asistente" | "welcome" | "panel" | "ayuda-escritorio" => {
                // [2.1.1] El asistente se retiró: la Ayuda del escritorio lo sustituye.
                self.restore_window(V_AYUDA);
                lines.push(String::from("[AYUDA] Abriendo la Ayuda del escritorio."));
            }
            "win32" | "portix-win32" | "/bin/portix-win32" => {
                lines.push(String::from("win32: retirado. Portix no ejecuta PE de Windows (camino previsto: Wine sobre la ABI Linux)."));
            }
            "bench" | "benchmarks" | "portix-bench" | "/bin/portix-bench" => {
                // [T-011] medidas reales, las mismas que el mando `bench` del nucleo
                let m = crate::system::bench::medir();
                for l in crate::system::bench::lineas(&m).iter() { lines.push(l.clone()); }
            }
            "explorer" | "files" | "archivos" => {
                self.restore_window(V_ARCHIVOS);
            }
            "editor" | "notepad" => {
                self.restore_window(V_EDITOR);
            }
            "monitor" => {
                self.restore_window(V_MONITOR);
            }
            // [2.1.1] Ventanas retiradas del escritorio (docs/ESCRITORIO.md, sección 3).
            "pkg" | "store" => {
                lines.push(String::from("pkg se usa desde la terminal (icono Terminal): pkg deb-update, pkg deb-add <paquete>."));
            }
            "nvme" => {
                crate::drivers::storage::nvme::nvme_init();
                let rep = crate::drivers::storage::nvme::GLOBAL_NVME.lock().generate_telemetry();
                for l in rep.split('\n') {
                    lines.push(String::from(l));
                }
            }
            "pipes" | "pipe" => {
                let rep = crate::process::get_pipes_report();
                for l in rep.split('\n') {
                    lines.push(String::from(l));
                }
            }
            "trace" | "syscalls" | "tracer" => {
                let rep = crate::system::devsuite::get_tracer_report();
                for l in rep.split('\n') {
                    lines.push(String::from(l));
                }
            }
            "profiler" | "perfil" | "perf" => {
                let rep = crate::system::devsuite::get_profiler_report();
                for l in rep.split('\n') {
                    lines.push(String::from(l));
                }
            }
            "dbginfo" | "devchannel" => {
                let rep = crate::system::devsuite::get_dbg_report();
                for l in rep.split('\n') {
                    lines.push(String::from(l));
                }
            }
            "abi" | "abifreeze" => {
                let rep = crate::system::autocomprobacion::get_abi_report();
                for l in rep.split('\n') {
                    lines.push(String::from(l));
                }
            }
            "abicoverage" | "cobertura" => {
                let rep = crate::system::devsuite::get_linux_coverage_report();
                for l in rep.split('\n') {
                    lines.push(String::from(l));
                }
            }
            "certify" | "autocomprobacion" => {
                let rep = crate::system::autocomprobacion::get_certification_report();
                for l in rep.split('\n') {
                    lines.push(String::from(l));
                }
            }
            "devreport" => {
                let rep = crate::system::devsuite::get_devsuite_report();
                for l in rep.split('\n') {
                    lines.push(String::from(l));
                }
            }
            "signals" | "signal" => {
                let rep = crate::process::signals::get_signals_report();
                for l in rep.split('\n') {
                    lines.push(String::from(l));
                }
            }
            // [TERM-R3] Programas REALES: se ejecutan en Ring 3 con la pantalla
            // como terminal (ui::terminal_r3) al volver al bucle del escritorio.
            "dmesg" => {
                lines.extend(crate::system::dmesg::orden_dmesg(rest));
            }
            "depuracion" | "debug" => {
                lines.extend(crate::system::dmesg::orden_depuracion(rest));
            }
            "install" | "instalar" => {
                lines.extend(crate::drivers::storage::instalador::orden_install(rest));
            }
            "persistencia" | "persistence" => {
                lines.extend(crate::drivers::storage::instalador::orden_persistencia(rest));
            }
            "exec" | "run" if !rest.is_empty() => {
                self.solicitar_ejecucion(rest, &mut lines);
            }
            _ => {
                if ruta_ejecutable(first).is_some() {
                    self.solicitar_ejecucion(trimmed, &mut lines);
                } else if first == "bash" || first == "nano" {
                    lines.extend(diagnostico_falta_programa(first));
                } else {
                    lines.push(format!("sh: {}: command not found", first));
                }
            }
        }
        lines
    }

    pub fn execute_term_command(&mut self, cmd: &str, hw: &HardwareInfo) {
        let trimmed = cmd.trim();
        if trimmed.is_empty() { return; }
        self.term_lines.push(format!("root@portix:{}$ {}", self.term_cwd, trimmed));

        // Redirección con '>' o '>>'
        if let Some(pos) = trimmed.find('>') {
            let append = trimmed[pos..].starts_with(">>");
            let cmd_part = trimmed[..pos].trim();
            let file_part = if append { trimmed[pos + 2..].trim() } else { trimmed[pos + 1..].trim() };
            let path = if file_part.starts_with('/') {
                String::from(file_part)
            } else {
                if self.term_cwd == "/" { format!("/{}", file_part) } else { format!("{}/{}", self.term_cwd, file_part) }
            };

            let out_lines = self.run_command_capture(cmd_part, hw);
            let mut data = Vec::new();
            if append {
                if let Some(prev) = read_vfs_file(&path) {
                    data.extend_from_slice(prev.as_bytes());
                    if !prev.ends_with('\n') { data.push(b'\n'); }
                }
            }
            for l in &out_lines {
                data.extend_from_slice(l.as_bytes());
                data.push(b'\n');
            }
            if write_vfs_file(&path, &data) {
                self.term_lines.push(format!("[VFS] Redireccion escrita en {} ({} bytes)", path, data.len()));
            } else {
                self.term_lines.push(format!("sh: error al escribir en {}", path));
            }
            return;
        }

        // Tubería con '|'
        if trimmed.contains('|') {
            let stages: Vec<&str> = trimmed.split('|').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
            if stages.len() >= 2 {
                let mut current_lines = self.run_command_capture(stages[0], hw);
                for stage in &stages[1..] {
                    current_lines = self.filter_pipeline_stage(stage, current_lines);
                }
                for l in current_lines {
                    self.term_lines.push(l);
                }
                return;
            }
        }

        // Comandos regulares
        let lines = self.run_command_capture(trimmed, hw);
        for l in lines {
            self.term_lines.push(l);
        }

        if self.term_lines.len() > 100 {
            let overflow = self.term_lines.len() - 100;
            self.term_lines.drain(0..overflow);
        }
    }

    // ── Renderizado Principal del Escritorio Adwaita Shell / GNOME 45 ─────────


}

/// Fichero (no carpeta) que existe. Antes se usaba `es_ruta_fs`, que sólo dice
/// qué sistema de ficheros atendería la ruta: «sh: x: command not found» no
/// salía nunca y la orden se mandaba a la terminal real igualmente.
fn es_programa(ruta: &str) -> bool {
    matches!(crate::drivers::storage::vfs::meta_fs(ruta), Some((_, _, _, _, false, _)))
}

/// [TERM-R3] Ruta del ELF que ejecutaría `nombre` (PATH del sistema: /bin,
/// /usr/bin y /usr/local/bin; o una ruta absoluta).
pub fn ruta_ejecutable(nombre: &str) -> Option<String> {
    if nombre.is_empty() { return None; }
    if nombre.starts_with('/') {
        return if es_programa(nombre) { Some(String::from(nombre)) } else { None };
    }
    if nombre.contains('/') { return None; }
    for dir in ["/bin/", "/usr/bin/", "/usr/local/bin/"] {
        let ruta = format!("{}{}", dir, nombre);
        if es_programa(&ruta) { return Some(ruta); }
    }
    None
}

/// Por qué no está `programa` (bash/nano) y qué puede hacer el usuario. Antes
/// se afirmaba siempre «construida con --sin-base» y se aconsejaba
/// `run pkg deb-add`, que sin raíz ext2 tampoco existe («pkg: command not
/// found»): el caso real era arrancar sin raíz (la ISO, hasta 2.0.0).
fn diagnostico_falta_programa(programa: &str) -> Vec<String> {
    // Líneas de <= 54 columnas: lo que cabe en la Consola de recuperación.
    let mut l = Vec::new();
    if crate::drivers::storage::vfs::en_modo_degradado() || !crate::drivers::storage::vfs::es_dir_fs("/bin") {
        l.push(format!("sh: {}: sin raiz ext2 (MODO DEGRADADO).", programa));
        l.push(String::from("  Sin raiz no hay bash, nano ni pkg."));
        if let Some(m) = crate::drivers::storage::ramdisk::motivo_rechazo() {
            l.push(String::from("  La ISO trae la raiz, pero no se pudo cargar:"));
            l.push(format!("  {}.", m));
            l.push(String::from("  Dale a la VM 512 MB de RAM o mas y reinicia."));
        } else {
            l.push(String::from("  Arranca portix.img / .vdi / .vmdk o la ISO;"));
            l.push(String::from("  el log serie ([EXT2]/[RAMDISK]) da el motivo."));
        }
    } else if ruta_ejecutable("pkg").is_none() {
        l.push(format!("sh: {}: no esta instalado y no hay /bin/pkg.", programa));
    } else {
        l.push(format!("sh: {}: no esta instalado (build --sin-base?).", programa));
        l.push(String::from("  Instalalo (con red): run pkg deb-add bash nano"));
    }
    l
}

impl WindowManager {
    /// Encola `comando` para el terminal real; el bucle principal lo lanza.
    pub fn solicitar_ejecucion(&mut self, comando: &str, lines: &mut Vec<String>) {
        let primero = comando.split_whitespace().next().unwrap_or("");
        if ruta_ejecutable(primero).is_none() {
            lines.push(format!("sh: {}: command not found", primero));
            return;
        }
        lines.push(format!("[EXEC] {} -> terminal real a pantalla completa ('exit' o Ctrl+D para volver)", comando));
        self.pending_exec = Some(String::from(comando));
    }

    /// [TERM-R3] Icono y menú «Terminal» y Ctrl+Alt+T: GNU bash real.
    pub fn abrir_bash(&mut self) {
        let mut lineas = Vec::new();
        if ruta_ejecutable("bash").is_some() {
            self.solicitar_ejecucion("bash", &mut lineas);
        } else {
            lineas.extend(diagnostico_falta_programa("bash"));
            self.restore_window(V_CONSOLA);
        }
        self.term_lines.extend(lineas);
    }

    /// [TERM-R3] El bucle principal recoge aquí el programa a ejecutar.
    pub fn tomar_ejecucion(&mut self) -> Option<String> { self.pending_exec.take() }
}
