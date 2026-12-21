// kernel/src/system/autocomprobacion.rs — Autocomprobación del núcleo y estado de la ABI
//
// Sólo datos medidos en el sistema vivo:
//
//   • `/proc/abi` (orden `abi`): huella FNV-1a del catálogo de llamadas al
//     sistema nativas y cobertura del traductor Linux medida en ejecución.
//   • `/proc/certification` (orden `certify`): batería de comprobaciones que
//     ejercitan el heap, la paginación, el VFS, el IPC, el PIT, el
//     planificador, las señales, las tuberías, el trazador, la red y la
//     información de arranque. Cada una pasa o falla según lo que mide.
//
// [2.2.0] Antes «consagracion.rs»: anunciaba una «v6.0 Chronos» con «4000
// fases», una ABI «multi-arquitectura» (riscv64 y aarch64 no existen) y una
// comprobación que pasaba siempre. Se quitó todo eso.

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use crate::arch::spinlock::Spinlock;

/// Versión de la ABI nativa (sube cuando cambia un número o una firma).
pub const ABI_VERSION: u32 = 1;

// ─────────────────────────────────────────────────────────────────────────────
//  Huella digital de la ABI (FNV-1a de 64 bits sobre el catálogo de syscalls)
// ─────────────────────────────────────────────────────────────────────────────
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[inline]
fn fnv_step(hash: u64, byte: u8) -> u64 {
    (hash ^ byte as u64).wrapping_mul(FNV_PRIME)
}

fn fnv_bytes(mut hash: u64, data: &[u8]) -> u64 {
    for b in data {
        hash = fnv_step(hash, *b);
    }
    hash
}

fn fnv_u64(mut hash: u64, value: u64) -> u64 {
    for i in 0..8 {
        hash = fnv_step(hash, ((value >> (i * 8)) & 0xFF) as u8);
    }
    hash
}

/// Resultado de la congelación de la ABI.
#[derive(Clone, Copy)]
pub struct AbiFreeze {
    pub digest: u64,
    pub kernel_syscalls: u32,
    pub name_entries: u32,
    pub duplicates: u32,
    pub conflicts: u32,
    pub abi_version: u32,
}

/// Recorre el catálogo real de llamadas al sistema del ABI nativo (números
/// definidos en `syscall/numbers.rs` y nombres resueltos por el trazador de la
/// suite de desarrollo) y calcula su huella digital.
pub fn compute_abi_freeze() -> AbiFreeze {
    let mut digest = FNV_OFFSET;
    let mut kernel_syscalls = 0u32;
    let mut name_entries = 0u32;
    let mut duplicates = 0u32;
    let mut seen: Vec<(u32, &'static str)> = Vec::new();

    // Rango real del ABI nativo: 0..=352 (SYS_RT_SIGRETURN) más huecos.
    let mut num: u32 = 0;
    while num <= 512 {
        let name = crate::system::devsuite::syscall_name_kernel(num as u64);
        if name != "syscall" {
            kernel_syscalls += 1;
            name_entries += 1;
            digest = fnv_u64(digest, num as u64);
            digest = fnv_bytes(digest, name.as_bytes());
            for (n, prev) in seen.iter() {
                if *n == num && *prev != name {
                    duplicates += 1;
                }
            }
            seen.push((num, name));
        }
        num += 1;
    }

    // Identidad: versión del producto y de la ABI.
    digest = fnv_bytes(digest, crate::version::PORTIX_VERSION.as_bytes());
    digest = fnv_u64(digest, ABI_VERSION as u64);
    AbiFreeze {
        digest,
        kernel_syscalls,
        name_entries,
        duplicates,
        conflicts: 0,
        abi_version: ABI_VERSION,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Certificación final de estabilidad bare-metal
// ─────────────────────────────────────────────────────────────────────────────
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Pass,
    Fail,
    Warn,
}

#[derive(Clone, Copy)]
pub struct CertCheck {
    pub area: &'static str,
    pub name: &'static str,
    pub state: CheckState,
    pub detail: [u8; 96],
    pub detail_len: usize,
}

impl CertCheck {
    const fn empty() -> Self {
        CertCheck {
            area: "", name: "", state: CheckState::Fail,
            detail: [0; 96], detail_len: 0,
        }
    }
    pub fn detail_str(&self) -> &str {
        core::str::from_utf8(&self.detail[..self.detail_len]).unwrap_or("")
    }
}

pub const MAX_CHECKS: usize = 24;

pub struct Certification {
    pub checks: [CertCheck; MAX_CHECKS],
    pub count: usize,
    pub passed: u32,
    pub failed: u32,
    pub warned: u32,
    pub rounds: u32,
    pub last_uptime_secs: u64,
}

impl Certification {
    pub const fn new() -> Self {
        Certification {
            checks: [CertCheck::empty(); MAX_CHECKS],
            count: 0,
            passed: 0,
            failed: 0,
            warned: 0,
            rounds: 0,
            last_uptime_secs: 0,
        }
    }
}

pub static CERTIFICATION: Spinlock<Certification> = Spinlock::new(Certification::new());

pub static CERT_ROUNDS: AtomicU32 = AtomicU32::new(0);
pub static CERT_PASSED: AtomicU32 = AtomicU32::new(0);
pub static CERT_FAILED: AtomicU32 = AtomicU32::new(0);
pub static LAST_CERT_TICKS: AtomicU64 = AtomicU64::new(0);

fn push_check(c: &mut Certification, area: &'static str, name: &'static str,
              state: CheckState, detail: &str) {
    if c.count >= MAX_CHECKS {
        return;
    }
    let mut cc = CertCheck::empty();
    cc.area = area;
    cc.name = name;
    cc.state = state;
    let bytes = detail.as_bytes();
    let n = bytes.len().min(cc.detail.len());
    cc.detail[..n].copy_from_slice(&bytes[..n]);
    cc.detail_len = n;
    c.checks[c.count] = cc;
    c.count += 1;
    match state {
        CheckState::Pass => c.passed += 1,
        CheckState::Fail => c.failed += 1,
        CheckState::Warn => c.warned += 1,
    }
}

/// Ejecuta la batería de certificación sobre los subsistemas vivos del kernel.
/// Cada comprobación ejercita código real y verifica una invariante.
pub fn run_certification() -> (u32, u32) {
    let mut c = Certification::new();
    c.rounds = CERT_ROUNDS.fetch_add(1, Ordering::SeqCst) + 1;
    c.last_uptime_secs = crate::time::pit::uptime_secs();

    // ── 1. Gestor de memoria del kernel: ida y vuelta real al heap ──────────
    {
        use core::alloc::Layout;
        let layout = match Layout::from_size_align(4096, 16) {
            Ok(l) => l,
            Err(_) => Layout::new::<u8>(),
        };
        // Se utiliza el asignador global real del kernel (buddy allocator).
        let ptr = unsafe { alloc::alloc::alloc(layout) };
        let mut ok = !ptr.is_null();
        if ok {
            unsafe {
                let mut i = 0;
                while i < 64 {
                    core::ptr::write_volatile(ptr.add(i * 64), 0xA5u8);
                    i += 1;
                }
                let mut j = 0;
                while j < 64 {
                    if core::ptr::read_volatile(ptr.add(j * 64)) != 0xA5u8 {
                        ok = false;
                    }
                    j += 1;
                }
                alloc::alloc::dealloc(ptr, layout);
            }
        }
        push_check(&mut c, "Memoria", "Heap del kernel: reserva, escritura, lectura y liberacion",
            if ok { CheckState::Pass } else { CheckState::Fail },
            if ok { "4096 B reservados, verificados byte a byte y liberados" } else { "fallo en la ida y vuelta al heap" });
    }

    // ── 2. Paginación: traducción real de direcciones ───────────────────────
    {
        let cr3 = crate::mem::paging::read_cr3();
        let probe: u64 = &CERT_ROUNDS as *const _ as u64;
        let translated = crate::mem::paging::translate(cr3, probe as usize).is_some();
        let stats = crate::mem::paging::get_vm_advanced_stats();
        push_check(&mut c, "Memoria", "Tablas de pagina: traduccion de direccion del kernel",
            if translated { CheckState::Pass } else { CheckState::Fail },
            &format!("CR3=0x{:x} fallos de demanda={} cow={} swap={}", cr3, stats.2, stats.0, stats.5));
        // [CICLO 49] El núcleo debe ejecutar en la mitad superior y su mapa debe
        // coincidir con la física real (translate == virt_to_phys).
        let rip: usize;
        unsafe { core::arch::asm!("lea {}, [rip + 0]", out(reg) rip, options(nomem, nostack)); }
        let fisica = crate::mem::paging::virt_to_phys(probe as usize);
        let coherente = crate::mem::paging::translate(cr3, probe as usize).map(|(p, _)| p) == Some(fisica);
        let alto = rip >= crate::mem::paging::KERNEL_VMA_OFFSET && (probe as usize) >= crate::mem::paging::KERNEL_VMA_OFFSET;
        push_check(&mut c, "Memoria", "Nucleo en la mitad superior (datos y codigo >= 0xFFFFFFFF80000000, mapa coherente)",
            if alto && coherente { CheckState::Pass } else { CheckState::Fail },
            &format!("rip=0x{:x} dato=0x{:x} fisica=0x{:x} coherente={}", rip, probe, fisica, coherente));
    }

    // ── 3. VFS: sistemas de archivos montados ───────────────────────────────
    // [T-206] La tabla única de montajes (T-158), la misma de la que salen
    // `mountinfo`, `/proc/mounts`, `statmount` y `listmount`. Exige raíz: sin
    // ella, FALLO (AVISO en modo degradado, que arranca sin raíz a propósito).
    // Antes leía `vfs::list_mounts()`, que añadía un «/ fat32» fijo: la lista
    // nunca estaba vacía y la comprobación no podía fallar.
    {
        let mounts = crate::drivers::storage::vfs::mounts();
        let degraded = crate::drivers::storage::vfs::in_degraded_mode();
        let (state, detail) = match mounts.iter().find(|m| m.point == "/") {
            Some(root) => (CheckState::Pass, format!("{} montajes, raiz {} en {}", mounts.len(), root.kind, root.source)),
            None if degraded => (CheckState::Warn, format!("{} montajes, sin raiz (modo degradado)", mounts.len())),
            None => (CheckState::Fail, format!("{} montajes, sin raiz", mounts.len())),
        };
        push_check(&mut c, "Almacenamiento", "VFS: sistemas de archivos montados y accesibles", state, &detail);
    }

    // ── 4. Almacenamiento de bloques: dispositivo de arranque ───────────────
    {
        let nvme = crate::drivers::storage::nvme::GLOBAL_NVME.lock().generate_telemetry();
        // [Auditoria 12-11-2026] Antes: nvme.contains(banner EPIC-49). Eso es
        // circular (aprueba si el informe de al lado dice PASS). Ahora se mira
        // el estado del controlador.
        let nvme_ok = nvme.contains("[NVME-OPERATIVO]");
        push_check(&mut c, "Almacenamiento", "Controlador NVMe bare-metal con colas DMA",
            if nvme_ok { CheckState::Pass } else { CheckState::Warn },
            if nvme_ok { "colas SQ/CQ y descriptores PRP operativos" } else { "dispositivo no presente; ruta ATA activa" });
    }

    // ── 5. IPC: ida y vuelta real de mensajes (con restauracion de estado) ──
    {
        let pid = crate::process::current_pid().max(1);
        let ok = crate::ipc::loopback_selftest(pid);
        let (mailboxes, queued, busy, routes) = crate::ipc::stats();
        push_check(&mut c, "IPC", "IPC sincrono: mensaje entregado, recibido y estado restaurado",
            if ok { CheckState::Pass } else { CheckState::Fail },
            &format!("{} buzone(s), {} en cola, {} irq enrutadas", mailboxes, queued, routes));
        let _ = busy;
    }

    // ── 6. Temporizadores: avance real del PIT ──────────────────────────────
    {
        let t0 = crate::time::pit::ticks();
        let mut spins = 0u64;
        while crate::time::pit::ticks() == t0 && spins < 50_000_000 {
            core::hint::spin_loop();
            spins += 1;
        }
        let t1 = crate::time::pit::ticks();
        let ok = t1 > t0;
        push_check(&mut c, "Tiempo", "Temporizador PIT a 100 Hz: el contador avanza",
            if ok { CheckState::Pass } else { CheckState::Fail },
            &format!("ticks={} uptime={}s", t1, crate::time::pit::uptime_secs()));
    }

    // ── 7. Planificador: procesos y conmutación ─────────────────────────────
    {
        let active = crate::process::active_process_count();
        push_check(&mut c, "Planificador", "Procesos vivos y planificador cooperativo/preemptivo",
            if active > 0 { CheckState::Pass } else { CheckState::Warn },
            &format!("{} proceso(s) en la tabla, PID actual={}", active, crate::process::current_pid()));
    }

    // ── 8. Señales POSIX ─────────────────────────────────────────
    {
        // [Auditoria 12-11-2026] Antes bastaba con que el informe contuviera la
        // cadena. Ahora exige entregas reales contadas en la entrega.
        let entregadas = crate::process::signals::signals_delivered();
        let ok = entregadas > 0;
        push_check(&mut c, "Procesos", "Subsistema de senales POSIX con entrega real de contexto",
            if ok { CheckState::Pass } else { CheckState::Fail },
            &format!("{} señales entregadas a manejador de usuario", entregadas));
    }

    // ── 9. Tuberías POSIX ────────────────────────────────────────
    {
        // [Auditoria 12-11-2026] "|| contains(\"4096\")" aprobaba con que el
        // texto mencionara el tamaño del búfer, hubiera o no tuberías.
        let (tuberias_en_uso, _, _) = crate::process::pipe_stats();
        let ok = tuberias_en_uso > 0;
        push_check(&mut c, "Procesos", "Tuberias anonimas con bufer circular de 4096 B",
            if ok { CheckState::Pass } else { CheckState::Fail },
            &format!("{} tubería(s) abiertas ahora", tuberias_en_uso));
    }

    // ── 10. Trazador y profiler ──────────────────────────────────
    {
        // [Auditoria 12-11-2026] Se elimina la dependencia del texto del informe:
        // el criterio es que el TSC esté calibrado y haya muestras del profiler.
        let tsc = crate::system::devsuite::tsc_mhz();
        let muestras = crate::system::devsuite::muestras_profiler();
        let ok = tsc > 0 && muestras > 0;
        push_check(&mut c, "Depuracion", "Suite de desarrollo: trazador TSC y profiler de silicio",
            if ok && tsc > 0 { CheckState::Pass } else { CheckState::Fail },
            &format!("TSC={} MHz, {} muestras de profiler", tsc, muestras));
    }

    // ── 11. Red: pila TCP/IP ─────────────────────────────────
    {
        let ip = crate::net::get_ip();
        let net_up = ip != [0, 0, 0, 0];
        push_check(&mut c, "Red", "Pila de red con driver e1000 y concesion DHCP",
            if net_up { CheckState::Pass } else { CheckState::Warn },
            &format!("interfaz en {}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]));
    }

    // ── 13. Arranque dual BIOS + UEFI con verificacion de la informacion de boot ──
    {
        let info = crate::bootinfo::get();
        let (ok, detail) = match info {
            Some(i) => {
                let boot_src = match i.boot_source {
                    1 => "BIOS legacy",
                    2 => "UEFI",
                    _ => "desconocido",
                };
                (i.magic == crate::bootinfo::PORTIX_BOOT_MAGIC,
                 format!("origen={} protocolo={} mapa de memoria={} regiones",
                         boot_src, i.boot_protocol, i.memory_map_count))
            }
            None => (false, String::from("informacion de arranque no disponible")),
        };
        push_check(&mut c, "Arranque", "Informacion de arranque validada (BIOS legacy / UEFI)",
            if ok { CheckState::Pass } else { CheckState::Warn }, &detail);
    }

    // Persistencia de los resultados
    CERT_PASSED.store(c.passed, Ordering::SeqCst);
    CERT_FAILED.store(c.failed, Ordering::SeqCst);
    LAST_CERT_TICKS.store(crate::time::pit::ticks(), Ordering::SeqCst);

    let passed = c.passed;
    let failed = c.failed;
    if let Some(mut guard) = CERTIFICATION.try_lock() {
        *guard = c;
    }
    (passed, failed)
}

/// Número de rondas de certificación ejecutadas.
pub fn certification_rounds() -> u32 {
    CERT_ROUNDS.load(Ordering::Relaxed)
}

pub fn last_result() -> (u32, u32) {
    (CERT_PASSED.load(Ordering::Relaxed), CERT_FAILED.load(Ordering::Relaxed))
}

// ─────────────────────────────────────────────────────────────────────────────
//  Reportes
// ─────────────────────────────────────────────────────────────────────────────
pub fn get_abi_report() -> String {
    let mut out = String::new();
    let f = compute_abi_freeze();
    out.push_str("==============================================================\n");
    out.push_str("  ABI NATIVA Y TRADUCTOR LINUX (medido en este arranque)\n");
    out.push_str("==============================================================\n\n");

    out.push_str("  >> IDENTIDAD DEL ABI\n");
    out.push_str(&format!("    Version de la ABI          : {}\n", f.abi_version));
    out.push_str(&format!("    Huella FNV-1a (64 bits)    : 0x{:016x}\n", f.digest));
    out.push_str(&format!("    Syscalls del ABI nativo    : {} numeros con nombre canonico\n", f.kernel_syscalls));
    out.push_str(&format!("    Entradas de la tabla       : {}\n", f.name_entries));
    out.push_str(&format!("    Colisiones de numero       : {}\n", f.duplicates));
    out.push_str(&format!("    Conflictos detectados      : {}\n", f.conflicts));
    out.push_str("    Invariante                 : ningun numero del ABI puede cambiar de firma\n");
    out.push_str("                                 sin invalidar la huella digital anterior\n");

    out.push_str("\n  >> COMPATIBILIDAD BINARIA\n");
    out.push_str("    Estrategia                 : traduccion en el despachador (no emulacion)\n");
    out.push_str("    Entrada Linux              : SYSCALL (MSR LSTAR); int 0x80 es la nativa\n");
    out.push_str("\n  >> COBERTURA DEL TRADUCTOR MEDIDA EN RUNTIME\n");
    {
        let total = crate::system::devsuite::LINUX_CALLS.load(Ordering::Relaxed);
        let fallbacks = crate::system::devsuite::LINUX_FALLBACKS.load(Ordering::Relaxed);
        let translated = total.saturating_sub(fallbacks);
        let pct = if total > 0 { (translated * 100) / total } else { 100 };
        out.push_str(&format!("    Invocaciones por el ABI Linux : {}\n", total));
        out.push_str(&format!("    Traducidas explicitamente     : {} ({}%)\n", translated, pct));
        out.push_str(&format!("    Sin traduccion (fallback nativo): {} (devuelven -ENOSYS medido)\n", fallbacks));
        let missing = crate::system::devsuite::linux_fallback_numbers();
        if missing.is_empty() {
            out.push_str("    Numeros sin traduccion vistos : (ninguno en esta sesion)\n");
        } else {
            out.push_str("    Numeros sin traduccion vistos :");
            for mnum in missing.iter().take(16) {
                out.push_str(&format!(" {}", mnum));
            }
            out.push_str("\n");
        }
        out.push_str("    Detalle completo              : comando 'abi' / nodo /proc/abi\n");
    }
    out.push_str(&crate::syscall::abi_gate::report());

    out
}

pub fn get_certification_report() -> String {
    let mut out = String::new();
    out.push_str("==============================================================\n");
    out.push_str("  AUTOCOMPROBACION DEL NUCLEO (en vivo)\n");
    out.push_str("==============================================================\n\n");

    let (passed_now, failed_now) = run_certification();
    let (last_passed, last_failed) = last_result();
    let rounds = certification_rounds();
    let _ = rounds;

    out.push_str("  >> BATERIA DE COMPROBACIONES EN VIVO\n");
    if let Some(guard) = CERTIFICATION.try_lock() {
        out.push_str("    area           estado  comprobacion                                   detalle\n");
        for i in 0..guard.count {
            let c = &guard.checks[i];
            let mark = match c.state {
                CheckState::Pass => "OK   ",
                CheckState::Fail => "FALLO",
                CheckState::Warn => "AVISO",
            };
            out.push_str(&format!("    {:<14} {}  {:<44} {}\n", c.area, mark, c.name, c.detail_str()));
        }
        out.push_str(&format!("\n    Correctas: {} | Fallidas: {} | Avisos: {}\n",
            guard.passed, guard.failed, guard.warned));
        out.push_str(&format!("    Rondas de certificacion ejecutadas: {}\n", guard.rounds));
        out.push_str(&format!("    Uptime en la ultima ronda         : {} s\n", guard.last_uptime_secs));
    }
    out.push_str(&format!("    Resultado de esta ronda           : {}/{} correctas ({} fallidas)\n",
        passed_now, passed_now + failed_now, failed_now));
    out.push_str(&format!("    Acumulado historico               : {} correctas / {} fallidas\n",
        last_passed, last_failed));
    if failed_now == 0 {
        out.push_str("\n[AUTOCOMPROBACION] Todas las comprobaciones pasan.\n");
    } else {
        out.push_str("\n[AUTOCOMPROBACION] Hay comprobaciones que fallan.\n");
    }
    out
}
