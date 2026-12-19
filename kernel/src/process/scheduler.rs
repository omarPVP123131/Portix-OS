// ── Scheduler and Context Switching Subsystem ─────────────────────────────

use crate::drivers::serial;

use crate::mem::paging;
use super::types::*;
use super::{PROCESS_TABLE, process_exit};

/// [2.1.1] Ticks de reloj atendidos por todas las CPU y, de ellos, los que
/// cayeron con un proceso en ejecución. El Monitor del escritorio calcula la
/// carga real con la diferencia entre dos lecturas (no hay otra fuente honesta:
/// `ticks_used` se reinicia en cada rodaja).
pub static TICKS_CPU_TOTALES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static TICKS_CPU_OCUPADOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub fn ticks_cpu() -> (u64, u64) {
    (TICKS_CPU_TOTALES.load(core::sync::atomic::Ordering::Relaxed),
     TICKS_CPU_OCUPADOS.load(core::sync::atomic::Ordering::Relaxed))
}

pub fn set_tss_rsp0(rsp0: u64) {
    unsafe {
        let tss = crate::arch::idt::get_tss_ptr();
        if !tss.is_null() {
            (*tss).rsp[0] = rsp0;
        }
        // [CICLO v6.x] La puerta `syscall` construye su frame en la pila de
        // kernel del proceso en ejecución; se publica en el mismo punto único
        // en el que se actualiza TSS.RSP0, de modo que ambas vistas de "la pila
        // del proceso actual" nunca se desincronizan.
        extern "C" {
            static mut current_kstack_top: u64;
        }
        current_kstack_top = rsp0;
        // [T-025 E3a] `syscall_entry` ya lee la pila por `gs:8` (por CPU).
        crate::arch::percpu::fijar_pila_nucleo(rsp0);
    }
}

pub fn get_affinity(pid: u64) -> Option<u64> {
    let guard = PROCESS_TABLE.lock();
    let target_pid = if pid == 0 {
        guard.current_process_ref().map(|p| p.pid)?
    } else {
        pid
    };
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *const Process;
            if (*proc).pid == target_pid && (*proc).state != ProcessState::Dead {
                return Some((*proc).affinity_mask);
            }
        }
    }
    None
}

/// [2.2.0] ¿La máscara de afinidad de `p` excluye a la CPU actual?
pub unsafe fn fuera_de_su_mascara(p: *const Process) -> bool {
    let aff = (*p).affinity_mask;
    aff != 0 && aff & (1u64 << (crate::arch::percpu::indice_actual() as u64 & 63)) == 0
}

/// [2.2.0] Procesos que sólo puede ejecutar el BSP (`pick_next_ready`): el de
/// primer plano de la consola, cuya vuelta vive en la pila del BSP, y los
/// procesos sin padre que no son hilos.
pub fn solo_bsp(p: &Process) -> bool {
    p.ring3_ret_addr != 0 || (p.ppid == 0 && !p.es_hilo && !init_para_ap(p))
}

/// [T-112 L2] `/bin/init` (pid 1, sin padre) no tiene continuación de consola: su primer frame es
/// el sintético de `setup_kernel_stack`, reanudable desde cualquier CPU. Con la consola del BSP
/// ociosa (no ejecuta procesos) es un AP quien lo arranca y quien lo despierta con SIGCHLD.
fn init_para_ap(p: &Process) -> bool {
    p.pid == crate::process::INIT_PID && crate::process::init_corre()
}

/// [2.2.0] La tarea en curso ya no puede correr en esta CPU y nadie más está
/// listo aquí: se aparca su contexto (`kernel_rsp` = el frame interrumpido o
/// el de la syscall, con el resultado ya escrito) y la CPU se va a su bucle
/// ocioso. Otra CPU de su máscara la toma con `pick_next_ready`.
unsafe fn dejar_cpu_por_afinidad(cur: *mut Process, current_rsp: u64) -> ! {
    MIGRACIONES_A_OCIOSO.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let low: u32;
    let high: u32;
    core::arch::asm!("rdmsr", in("ecx") 0xC0000100u32, out("eax") low, out("edx") high, options(nostack, preserves_flags));
    (*cur).fs_base = ((high as u64) << 32) | (low as u64);
    (*cur).ticks_used = 0;
    (*cur).kernel_rsp = current_rsp;
    (*cur).state = ProcessState::Ready;
    { let _linea = crate::drivers::serial::bloque(); // una sola linea en la serie
        serial::write_str("[AFINIDAD] pid=");
        serial::write_usize((*cur).pid as usize);
        serial::write_str(" deja la CPU ");
        serial::write_usize(crate::arch::percpu::indice_actual());
        serial::write_str(" (fuera de su mascara)\n");
    }
    // `ir_a_ocioso` difiere la liberación del contexto (FPU incluida) y suelta
    // el cerrojo grande antes de cambiar de pila.
    crate::arch::smp::ir_a_ocioso()
}
/// [2.2.0] Elecciones que encontraron la tabla ocupada y se reintentaron (tarea
/// fuera de su máscara o llamada voluntaria; ver `schedule_tick`).
pub static ELECCION_REINTENTOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [2.2.0] Veces que una CPU se fue a ociosa para dejar a una tarea fuera de su máscara.
pub static MIGRACIONES_A_OCIOSO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [2.2.0] Punto seguro al final de cada syscall: si la máscara de afinidad
/// excluye ya a esta CPU (la acaba de cambiar `sched_setaffinity`, propia o de
/// otro), la tarea cede la CPU antes de volver a usuario. `resultado` se deja
/// en el RAX del frame porque, si esta CPU se va a ociosa, no vuelve al stub.
pub fn migrar_si_fuera_de_mascara(current_rsp: u64, saved_cs: u64, resultado: u64) -> u64 {
    unsafe {
        let cur = current_estricto();
        if cur.is_null() || (*cur).state != ProcessState::Running || !fuera_de_su_mascara(cur) { return 0; }
        core::ptr::write_unaligned((current_rsp as usize + crate::process::signals::FRAME_RAX) as *mut u64, resultado);
    }
    schedule_desde_syscall(current_rsp, saved_cs)
}

pub fn set_affinity(pid: u64, mask: u64) -> Result<(), i32> {
    let guard = PROCESS_TABLE.lock();
    let target_pid = if pid == 0 {
        guard.current_process_ref().map(|p| p.pid).ok_or(-3)?
    } else {
        pid
    };
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *mut Process;
            if (*proc).pid == target_pid && (*proc).state != ProcessState::Dead {
                // [2.2.0] Sin la CPU 0 no podría correr en ningún sitio (como una
                // máscara fuera del cpuset en Linux): -EINVAL y no se toca.
                if solo_bsp(&*proc) && mask & 1 == 0 { return Err(-22); }
                (*proc).affinity_mask = mask;
                return Ok(());
            }
        }
    }
    Err(-3) // -ESRCH
}

pub fn getpriority(which: i32, who: u64) -> Result<i32, i32> {
    if which < 0 || which > 2 { return Err(-22); }
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    let target_pid = if who == 0 { cur.pid } else { who };
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *const Process;
            if (*proc).pid == target_pid && (*proc).state != ProcessState::Dead {
                return Ok((*proc).niceness);
            }
        }
    }
    Err(-3) // -ESRCH
}

pub fn setpriority(which: i32, who: u64, prio: i32) -> Result<(), i32> {
    if which < 0 || which > 2 { return Err(-22); }
    if prio < -20 || prio > 19 {
        return Err(-22); // -EINVAL
    }
    let guard = PROCESS_TABLE.lock();
    let cur_pid = guard.current_process_ref().map(|p| p.pid).ok_or(-3)?;
    let cur_euid = guard.current_process_ref().map(|p| p.euid).ok_or(-3)?;
    let target_pid = if who == 0 { cur_pid } else { who };

    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *mut Process;
            if (*proc).pid == target_pid && (*proc).state != ProcessState::Dead {
                // [T-163, RFC-0025] Como Linux (set_one_prio): root o el mismo
                // usuario (euid propio = uid o euid del objetivo); si no, EPERM.
                if cur_euid != 0 && cur_euid as u32 != (*proc).uid as u32 && cur_euid as u32 != (*proc).euid as u32 {
                    return Err(-1); // -EPERM
                }
                if cur_euid != 0 && prio < (*proc).niceness {
                    return Err(-1); // -EPERM
                }
                (*proc).niceness = prio;
                return Ok(());
            }
        }
    }
    Err(-3) // -ESRCH
}

/// Pre-arma el kernel stack con un frame PUSH_REGS + IRET sintético,
/// para que el scheduler pueda saltar directamente al proceso vía
/// POP_REGS + IRETQ.
pub fn setup_kernel_stack(proc: &mut Process) {
    unsafe {
        let top = proc.kernel_stack_top as *mut u64;
        let mut sp = top;

        // IRET frame (pushed first = highest addresses, CPU pops in reverse)
        sp = sp.sub(1); *sp = 0x1Bu64;              // SS = USER_DS | 3
        sp = sp.sub(1); *sp = proc.user_rsp;         // RSP (user)
        sp = sp.sub(1); *sp = 0x202u64;              // RFLAGS (IF=1)
        sp = sp.sub(1); *sp = 0x23u64;               // CS = USER_CS | 3
        sp = sp.sub(1); *sp = proc.user_rip;         // RIP

        // PUSH_REGS (15 registers, r15 first = highest, rax last = lowest)
        sp = sp.sub(1); *sp = 0; // r15
        sp = sp.sub(1); *sp = 0; // r14
        sp = sp.sub(1); *sp = 0; // r13
        sp = sp.sub(1); *sp = 0; // r12
        sp = sp.sub(1); *sp = 0; // rbp
        sp = sp.sub(1); *sp = 0; // rbx
        sp = sp.sub(1); *sp = 0; // r11
        sp = sp.sub(1); *sp = 0; // r10
        sp = sp.sub(1); *sp = 0; // r9
        sp = sp.sub(1); *sp = 0; // r8
        sp = sp.sub(1); *sp = 0; // rdi
        sp = sp.sub(1); *sp = 0; // rsi
        sp = sp.sub(1); *sp = 0; // rdx
        sp = sp.sub(1); *sp = 0; // rcx
        sp = sp.sub(1); *sp = 0; // rax

        // Space for 16 XMM registers (256 bytes = 32 u64s)
        sp = sp.sub(32);
        for i in 0..32 {
            *sp.add(i) = 0;
        }

        proc.kernel_rsp = sp as u64;

        if serial::trace_enabled() {
            serial::write_str("SCHED: setup_kernel_stack PID=");
            serial::write_usize(proc.pid as usize);
            serial::write_str(" rsp=");
            serial::write_hex(sp as usize);
            serial::write_str("\n");
        }
    }
}

/// [2.2.0] Ranura del proceso `pid` (vivo) para esta CPU: primero la pista de
/// `PerCpu::proceso_cache`, con la misma condición que el recorrido (pid y no
/// `Dead`; los pid vivos son únicos), y si falla el recorrido, que la renueva.
/// Antes cada syscall recorría la tabla de 64 ranuras varias veces.
#[inline]
pub(crate) unsafe fn buscar_por_pid_actual(pid: u64) -> *mut Process {
    let pc = crate::arch::percpu::actual();
    let c = pc.proceso_cache.load(core::sync::atomic::Ordering::Relaxed) as *mut Process;
    if !c.is_null() && (*c).pid == pid && (*c).state != ProcessState::Dead {
        return c;
    }
    let tabla = &*PROCESS_TABLE.as_mut_ptr();
    for p in &tabla.processes {
        let ptr = p.as_ptr() as *mut Process;
        if (*ptr).pid == pid && (*ptr).state != ProcessState::Dead {
            pc.proceso_cache.store(ptr as u64, core::sync::atomic::Ordering::Relaxed);
            return ptr;
        }
    }
    core::ptr::null_mut()
}

pub unsafe fn current_raw() -> *mut Process {
    let pid = crate::arch::percpu::pid_actual();
    // [T-025 E3c] El PID de ESTA CPU se busca SIN el cerrojo: las ranuras son
    // estáticas y el proceso actual de un núcleo no lo mueve nadie más. Con
    // `try_lock` un AP cuyo proceso salía mientras el BSP tenía la tabla
    // (padre reintentando `waitpid`) obtenía null, no marcaba Zombie al que
    // moría y `pick_next_ready` lo "reanudaba" con un frame ya consumido (#GP
    // en Ring 3 con RIP en el retorno de `exit`, hijo con código -1).
    if pid != 0 {
        let ptr = buscar_por_pid_actual(pid);
        if !ptr.is_null() { return ptr; }
    }
    if let Some(guard) = PROCESS_TABLE.try_lock() {
        for p in &guard.processes {
            let ptr = p.as_ptr() as *mut Process;
            if (*ptr).state == ProcessState::Running {
                return ptr;
            }
        }
    }
    core::ptr::null_mut()
}

/// [T-015/28 huérfanos] Identidad actual ESTRICTA: sólo el lookup por `pid`,
/// sin el fallback "primer proceso Running" de `current_raw`. Ese fallback está
/// pensado para la ventana de publicación, pero en el planificador hace daño:
/// cuando el lookup falla (CPU ociosa con `pid==0`, o pid reciclado) devuelve
/// un proceso AJENO y `schedule_tick` le guarda un `kernel_rsp` foráneo (se vio
/// como texto de argv en la pila de ninja(92)), lo des-promueve a `Ready` sin
/// liberar su `en_cpu`, y `liberar_contexto_saliente` saltaba la liberación
/// (`p == current_raw()`): proceso `Ready` reclamado por una CPU que no lo
/// ejecuta — huérfano permanente. Sólo se usa en los puntos de daño
/// (`schedule_tick`, `switch_away`, `liberar_contexto_saliente`); el resto de
/// llamadores conservan `current_raw` con su fallback de publicación.
pub unsafe fn current_estricto() -> *mut Process {
    let pid = crate::arch::percpu::pid_actual();
    if pid != 0 {
        return buscar_por_pid_actual(pid);
    }
    core::ptr::null_mut()
}

pub unsafe fn pick_next_ready() -> *mut Process {
    let guard = match PROCESS_TABLE.try_lock() {
        Some(g) => g,
        None => { pick_sin_cerrojo().store(true, core::sync::atomic::Ordering::Relaxed); return core::ptr::null_mut(); }
    };
    let current_pid = crate::arch::percpu::pid_actual();
    let cpu_id = crate::arch::smp::current_cpu_id();
    // [2.2.0] Los bits de la máscara son CPUs lógicas (las de `getcpu` y
    // `sched_getaffinity`), no APIC ID.
    let cpu_mask = 1u64 << (crate::arch::percpu::indice_actual() as u64 & 63);

    let mut start = 0;
    for (i, p) in guard.processes.iter().enumerate() {
        if (*p.as_ptr()).pid == current_pid {
            start = (i + 1) % MAX_PROCS;
            break;
        }
    }
    // [T-025 E3c] En un AP sólo se toman procesos sin continuación de consola
    // (`ring3_ret_addr == 0`: hijos de fork/clone, no el proceso de primer plano
    // que lanzó `run`, cuya vuelta a la consola vive en la pila del BSP; y
    // además con padre o hilo: un proceso recién creado por `run` está `Ready`
    // ANTES de que `enter_ring3` le fije la continuación, y su primer frame no
    // es un contexto reanudable: se vio un #GP al tomarlo un AP), y en
    // ninguna CPU se toma un proceso que otra CPU siga teniendo como actual
    // (está a medio bloquear/expropiar allí: sería doble ejecución).
    let soy_bsp = crate::arch::smp::is_bsp();
    for _ in 0..MAX_PROCS {
        let ptr = guard.processes[start].as_ptr() as *mut Process;
        let aff = (*ptr).affinity_mask;
        let is_eligible = aff == 0 || (aff & cpu_mask) != 0;
        let mi_idx = crate::arch::percpu::indice_actual() as u8;
        if (*ptr).state == ProcessState::Ready && !(*ptr).retiro_reclamando && !(*ptr).exec_estacionado && !(*ptr).exec_retirando && (*ptr).pid != current_pid && is_eligible
            && (soy_bsp || ((*ptr).ring3_ret_addr == 0 && ((*ptr).ppid != 0 || (*ptr).es_hilo || init_para_ap(&*ptr))))
            && !crate::arch::percpu::pid_en_otra_cpu((*ptr).pid)
            && ((*ptr).en_cpu == crate::process::types::SIN_CPU || (*ptr).en_cpu == mi_idx) {
            (*ptr).last_cpu = cpu_id;
            (*ptr).en_cpu = mi_idx; // [E3d] esta CPU se sube a su contexto
            // [E3d] Reclamado AQUÍ, bajo el cerrojo de la tabla: hasta ahora el
            // estado pasaba a Running en `preparar_cpu_para`, fuera del cerrojo,
            // y dos CPUs que elegían a la vez (salida de un hijo en el AP y bucle
            // de espera del BSP) tomaban el MISMO proceso y reanudaban dos veces
            // el mismo frame (#GP de núcleo al terminar gcc → as).
            (*ptr).state = ProcessState::Running;
            (*ptr).espera_interrumpible = crate::process::ESPERA_NO; // [T-190] la espera terminó
            return ptr;
        }
        start = (start + 1) % MAX_PROCS;
    }
    // Fallback: return current process if still running
    for _ in 0..MAX_PROCS {
        let ptr = guard.processes[start].as_ptr() as *mut Process;
        let aff = (*ptr).affinity_mask;
        let is_eligible = aff == 0 || (aff & cpu_mask) != 0;
        if (*ptr).pid == current_pid && (*ptr).state == ProcessState::Running && !(*ptr).retiro_reclamando && is_eligible {
            (*ptr).last_cpu = cpu_id;
            return ptr;
        }
        start = (start + 1) % MAX_PROCS;
    }
    core::ptr::null_mut()
}

/// [T-025 E3c] Deja ESTA CPU lista para reanudar `next` (común a IRQ0 del BSP,
/// tick LAPIC de un AP, salida de proceso y muerte por excepción): estado,
/// TSS.RSP0, PID por CPU, registros de depuración, CR3 y FS_BASE del entrante.
/// [E3d] Detector de doble ejecución: `pid` va a reanudarse en esta CPU; si otra
/// CPU lo tiene como actual, algo eligió mal. Se deja constancia en el serie.
pub fn avisar_si_doble(pid: u64, donde: &str) {
    if let Some(c) = crate::process::cpu_que_ejecuta(pid) {
        serial::write_str("[DOBLE] cpu ");
        serial::write_usize(crate::arch::percpu::indice_actual());
        serial::write_str(" reanuda PID ");
        serial::write_usize(pid as usize);
        serial::write_str(" que ejecuta la cpu ");
        serial::write_usize(c);
        serial::write_str(" en ");
        serial::write_str(donde);
        serial::write_str("\n");
    }
}

/// [2.2.0] Tick del temporizador que cayó con la CPU dentro del núcleo por
/// cuenta del proceso actual (syscall o excepción en curso, sin `preempt_ok`):
/// es tiempo de sistema y cuenta para la rodaja. Si la agota, se marca
/// `replanificar` para que el retorno de la syscall ceda la CPU. Sin cerrojos:
/// el tick puede haber interrumpido a quien tiene la tabla de procesos.
unsafe fn contar_tick_en_nucleo() {
    let cur = current_estricto();
    if cur.is_null() || (*cur).state != ProcessState::Running { return; }
    (*cur).ticks_used += 1;
    (*cur).stime += 1;
    super::carga::tick_sistema();
    TICKS_CPU_OCUPADOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    contar_itimer(&mut (*cur).itimer_prof, cur, 27); // SIGPROF
    if (*cur).ticks_used >= TIME_SLICE {
        crate::arch::percpu::actual().replanificar.store(true, core::sync::atomic::Ordering::SeqCst);
        TICKS_RODAJA_EN_NUCLEO.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }
}
/// Rodajas agotadas por ticks caídos dentro del núcleo (las cede el retorno de la syscall).
pub static TICKS_RODAJA_EN_NUCLEO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Veces que el retorno de una syscall cedió la CPU por `replanificar`.
pub static CESIONES_AL_VOLVER: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [2.2.0] Punto seguro al final de una syscall que vuelve a anillo 3 en el
/// mismo frame: si un tick dentro del núcleo agotó la rodaja, se cede la CPU
/// como haría `sched_yield`. Devuelve el RSP del entrante o 0.
pub fn ceder_si_rodaja_agotada(current_rsp: u64, saved_cs: u64) -> u64 {
    // [2.2.0] Primero una lectura: el `swap` (xchg, barrera completa) sólo
    // cuando de verdad está marcada; antes lo pagaba cada syscall.
    let pc = crate::arch::percpu::actual();
    if !pc.replanificar.load(core::sync::atomic::Ordering::Relaxed) { return 0; }
    if !pc.replanificar.swap(false, core::sync::atomic::Ordering::SeqCst) { return 0; }
    unsafe {
        let cur = current_estricto();
        if cur.is_null() || (*cur).state != ProcessState::Running || (*cur).ticks_used < TIME_SLICE { return 0; }
    }
    let r = schedule_desde_syscall(current_rsp, saved_cs);
    if r != 0 { CESIONES_AL_VOLVER.fetch_add(1, core::sync::atomic::Ordering::Relaxed); }
    r
}

/// [2.2.0] Un tick de CPU para ITIMER_VIRTUAL/ITIMER_PROF: al llegar a cero se
/// marca la señal (el proceso está corriendo; se entrega al volver a usuario)
/// y se rearma con el intervalo.
#[inline]
unsafe fn contar_itimer(t: *mut [u64; 2], p: *mut Process, sig: u32) {
    if (*t)[0] == 0 { return; }
    (*t)[0] -= 1;
    if (*t)[0] == 0 {
        (*t)[0] = (*t)[1];
        (*p).sig_pending |= 1u64 << sig;
    }
}

pub unsafe fn preparar_cpu_para(next: *mut Process) {
    avisar_si_doble((*next).pid, "preparar_cpu_para");
    (*next).state = ProcessState::Running;
    (*next).espera_interrumpible = crate::process::ESPERA_NO; // [T-190]
    (*next).en_cpu = crate::arch::percpu::indice_actual() as u8;
    (*next).ticks_used = 0;
    set_tss_rsp0((*next).kernel_stack_top as u64);
    crate::arch::percpu::fijar_pid_actual((*next).pid);
    crate::arch::debug_regs::apply_for(&*next);
    crate::arch::fpu::entrar(next);
    let current_cr3 = paging::read_cr3();
    if (*next).cr3 != current_cr3 {
        paging::write_cr3((*next).cr3);
    }
    let n_low = (*next).fs_base as u32;
    let n_high = ((*next).fs_base >> 32) as u32;
    core::arch::asm!("wrmsr", in("ecx") 0xC0000100u32, in("eax") n_low, in("edx") n_high, options(nostack, preserves_flags));
}

// [B / T-028] Contadores del despertador por tiempo. Si una espera con plazo
// no despierta, estos tres números dicen cuál de los modos de fallo fue: no se
// llamó (el tick vuelve antes de tiempo), el cerrojo estaba ocupado y se
// saltó el barrido, o el barrido corrió y despertó a alguien.
pub static WAKE_LLAMADAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static WAKE_SIN_CERROJO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [2.2.0] Fin de rodaja: veces que se agotó, veces que la tabla estaba ocupada
/// (`pick_next_ready` sin cerrojo) y veces que no había nadie más listo.
pub static RODAJA_FIN: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static RODAJA_SIN_CERROJO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static RODAJA_SIN_OTRO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Lo marca `pick_next_ready` (por CPU) cuando vuelve sin elegir porque la tabla estaba ocupada.
static PICK_SIN_CERROJO: [core::sync::atomic::AtomicBool; crate::arch::percpu::MAX_CPUS] =
    [const { core::sync::atomic::AtomicBool::new(false) }; crate::arch::percpu::MAX_CPUS];
fn pick_sin_cerrojo() -> &'static core::sync::atomic::AtomicBool {
    &PICK_SIN_CERROJO[crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1)]
}
pub static WAKE_DESPERTADOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Barridos en los que un plazo YA vencido seguía sin despertar (una vez por
/// episodio; mientras dure, cada barrido lo cuenta).
pub static ESPERA_ATASCADA: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Tick del último barrido COMPLETO del despertador (0 = ninguno todavía).
pub static WAKE_ULTIMO_OK: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Procesos vistos Blocked con plazo en ese último barrido.
pub static BLOQUEADOS_CON_PLAZO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Barridos seguidos sin poder tomar el cerrojo (el despertador está ciego).
pub static WAKE_SEGUIDOS_SIN_CERROJO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static AVISO_ESPERA: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0); // bandera 0/1
/// Peor racha de barridos seguidos sin cerrojo y peor hueco (en ticks) entre
/// dos barridos completos. Es el número que decide si un plazo puede quedarse
/// colgado: un barrido que se salta de vez en cuando no hace daño; uno que se
/// salta durante 100 ticks sí.
pub static WAKE_PEOR_SEGUIDOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static WAKE_PEOR_HUECO_TICKS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Contadores ADITIVOS de huecos largos entre barridos. El máximo acumulado no
/// sirve para juzgar una ventana concreta (arrastra lo peor de toda la sesión,
/// incluida la carga de la JVM); estos sí se pueden restar.
pub static WAKE_HUECOS_20: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static WAKE_HUECOS_100: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

pub unsafe fn wake_blocked() {
    use core::sync::atomic::Ordering as O;
    WAKE_LLAMADAS.fetch_add(1, O::Relaxed);
    let Some(guard) = PROCESS_TABLE.try_lock() else {
        // Antes esto era un `if let` que no dejaba rastro: el barrido se
        // saltaba en silencio y nadie sabía que el despertador había quedado
        // ciego justo cuando el cerrojo estaba ocupado.
        let seguidos = WAKE_SEGUIDOS_SIN_CERROJO.fetch_add(1, O::Relaxed) + 1;
        WAKE_SIN_CERROJO.fetch_add(1, O::Relaxed);
        if seguidos > WAKE_PEOR_SEGUIDOS.load(O::Relaxed) { WAKE_PEOR_SEGUIDOS.store(seguidos, O::Relaxed); }
        // [T-028] Si el barrido lleva 50 ticks seguidos sin poder tomar el
        // cerrojo, alguien lo retiene mientras espera: las esperas con plazo
        // se quedan colgadas y hay que decirlo, no dejarlo en silencio.
        if seguidos == 50 {
            serial::write_str("[ESPERA-ATASCADA] 50 barridos sin cerrojo de procesos (el despertador por tiempo esta ciego)\n");
            ESPERA_ATASCADA.fetch_add(1, O::Relaxed);
        }
        return;
    };
    // La hora debe tomarse con la tabla ya adquirida. Si se lee antes, otra
    // CPU puede completar un barrido más reciente y este hilo calcularía
    // `now - WAKE_ULTIMO_OK` con un `now` antiguo: wrapping_sub convertía ese
    // -1 en u64::MAX y el máximo quedaba contaminado para toda la sesión.
    let now = crate::time::pit::ticks();
    let mut con_plazo = 0u64;
    // [2.2.0] Señales de temporizadores POSIX dirigidas a otro hilo (segunda pasada).
    let mut tmr_fuera = [(0u64, 0u8, super::types::SigOrigen::default()); super::temporizadores::MAX_ENTREGAS];
    let mut tmr_n = 0usize;
    {
        for p in &guard.processes {
            let ptr = p.as_ptr() as *mut Process;
            if (*ptr).state != ProcessState::Dead {
                super::temporizadores::vencer(ptr, now, &mut tmr_fuera, &mut tmr_n);
            }
            if (*ptr).state == ProcessState::Blocked && (*ptr).sleep_until > 0 { con_plazo += 1; }
            if (*ptr).state != ProcessState::Dead {
                if (*ptr).state == ProcessState::Blocked && (*ptr).sleep_until > 0 {
                    // [E3d] Vencimiento con aritmética circular: antes "objetivo a más de
                    // 10 s" se trataba como desbordado y se despertaba al instante, así
                    // que `nanosleep(100 s)` volvía 0 enseguida (el `infinite_sleep` de la
                    // JVM tras un error fatal giraba a 29 MB de serie por minuto).
                    if (now.wrapping_sub((*ptr).sleep_until) as i64) >= 0 {
                        (*ptr).state = ProcessState::Ready;
                        (*ptr).sleep_until = 0;
                        WAKE_DESPERTADOS.fetch_add(1, O::Relaxed);
                        if serial::trace_enabled() {
                            serial::write_str("SCHED: wake PID ");
                            serial::write_usize((*ptr).pid as usize);
                            serial::write_str("\n");
                        }
                    }
                }
                if (*ptr).alarm_ticks > 0 && now >= (*ptr).alarm_ticks {
                    // [2.2.0] setitimer con intervalo: se rearma al siguiente
                    // múltiplo futuro (los periodos perdidos no se acumulan, Linux).
                    let iv = (*ptr).itimer_real_intervalo;
                    (*ptr).alarm_ticks = if iv > 0 {
                        (*ptr).alarm_ticks + ((now - (*ptr).alarm_ticks) / iv + 1) * iv
                    } else { 0 };
                    (*ptr).sig_pending |= 1 << 14; // SIGALRM (14)
                    // [T-001/FIFO] una señal despierta a quien espera en pause/sigsuspend/wait
                    if (*ptr).state == ProcessState::Blocked && (*ptr).sig_blocked & (1 << 14) == 0 {
                        (*ptr).state = ProcessState::Ready;
                    }
                }
            }
        }
    }
    // [HITO2] Antes de seguir se resuelven las esperas de futex SIN plazo: si el
    // que debía despertarlas murió, nadie lo va a hacer y el sistema entero se
    // queda en `hlt` (AUTOMOC de CMake). Se llama fuera del cerrojo de procesos
    // porque el vigilante toma el de la tabla de futex y, al despertar a alguien,
    // vuelve a entrar aquí.
    for &(destino, sig, origen) in tmr_fuera.iter().take(tmr_n) {
        for p in &guard.processes {
            let ptr = p.as_ptr() as *mut Process;
            if (*ptr).pid == destino && (*ptr).state != ProcessState::Dead {
                super::temporizadores::entregar(ptr, sig as u32, origen);
                break;
            }
        }
    }
    core::mem::drop(guard);
    crate::syscall::futex::destrabar_sin_plazo(now);
    let previo = WAKE_ULTIMO_OK.load(O::Relaxed);
    if previo != 0 {
        // No convertir una anomalía de orden en un hueco gigante: las
        // métricas deben descartarla, no afirmar una espera de 2^64 ticks.
        if let Some(hueco) = now.checked_sub(previo) {
            if hueco > WAKE_PEOR_HUECO_TICKS.load(O::Relaxed) { WAKE_PEOR_HUECO_TICKS.store(hueco, O::Relaxed); }
            if hueco > 20 { WAKE_HUECOS_20.fetch_add(1, O::Relaxed); }
            if hueco > 100 { WAKE_HUECOS_100.fetch_add(1, O::Relaxed); }
        }
    }
    WAKE_ULTIMO_OK.fetch_max(now, O::Relaxed);
    BLOQUEADOS_CON_PLAZO.store(con_plazo, O::Relaxed);
    WAKE_SEGUIDOS_SIN_CERROJO.store(0, O::Relaxed);
    AVISO_ESPERA.store(0, O::Relaxed);
}

/// [T-028] Vigilante del reloj de las esperas. En T-028 el `curl` quedó
/// `Blocked cpu 0 sleep_until 1799` más de 144 s y, a la vez, `tcp_wait_accept`
/// (tope de 1000 ticks) tampoco volvió: dos relojes distintos que no vencen es
/// la firma de que NO CORREN LOS TICKS o de que el barrido de vencimientos no
/// se ejecuta. Esto último puede pasar sin que nada avise: `schedule_tick`
/// vuelve antes de `wake_blocked` cuando la CPU no venía de modo usuario.
/// Se llama en cada tick ANTES de ese retorno, así que también vigila el ocio.
pub fn vigilar_reloj_de_esperas() {
    let now = crate::time::pit::ticks();
    if now < 300 { return; }
    let ultimo = WAKE_ULTIMO_OK.load(core::sync::atomic::Ordering::Relaxed);
    let rancio = if ultimo == 0 { now } else { now.wrapping_sub(ultimo) };
    if rancio < 300 { return; }
    if BLOQUEADOS_CON_PLAZO.load(core::sync::atomic::Ordering::Relaxed) == 0 { return; }
    // Un aviso por episodio: se vuelve a armar cuando el barrido vuelve a correr.
    if AVISO_ESPERA.swap(1, core::sync::atomic::Ordering::Relaxed) != 0 { return; }
    ESPERA_ATASCADA.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let (l, sc, d) = (WAKE_LLAMADAS.load(core::sync::atomic::Ordering::Relaxed),
                      WAKE_SIN_CERROJO.load(core::sync::atomic::Ordering::Relaxed),
                      WAKE_DESPERTADOS.load(core::sync::atomic::Ordering::Relaxed));
    serial::write_str("[ESPERA-ATASCADA] el barrido no corre: ticks=");
    serial::write_usize(now as usize);
    serial::write_str(" ultimo_barrido=");
    serial::write_usize(ultimo as usize);
    serial::write_str(" bloqueados_con_plazo=");
    serial::write_usize(con_plazo_ultimo() as usize);
    serial::write_str(" llamadas=");
    serial::write_usize(l as usize);
    serial::write_str(" sin_cerrojo=");
    serial::write_usize(sc as usize);
    serial::write_str(" despertados=");
    serial::write_usize(d as usize);
    serial::write_str("\n");
}

fn con_plazo_ultimo() -> u64 {
    BLOQUEADOS_CON_PLAZO.load(core::sync::atomic::Ordering::Relaxed)
}

/// [PREEMPCIÓN EN KERNEL] Indica que el proceso actual está parado en un
/// punto de espera del kernel sin cerrojos tomados (`wait_hlt_preemptible`),
/// de modo que IRQ0 puede cambiar de proceso aunque CS sea de Ring 0. Se
/// limpia en cada cambio de contexto para que nunca "herede" otro proceso.
// [T-025 E3a] por CPU: `percpu::actual().preempt_ok`.

/// Espera un tick cediendo la CPU a otros procesos listos. Es la alternativa
/// a `sti; hlt; cli` en los bucles de espera de red/poll: antes, un `accept()`
/// o `recv()` bloqueante monopolizaba la CPU (el planificador sólo
/// expropiaba frames de Ring 3) y dos procesos no podían hablar entre sí por
/// el bucle local. Debe llamarse SIN cerrojos tomados.
pub fn wait_hlt_preemptible() {
    // SAFETY: `current_raw()` es el proceso de esta CPU (o nulo, que se comprueba) y no se libera
    // mientras corre; `sti; hlt; cli` sólo espera una interrupción, sin cerrojos tomados (lo exige
    // el contrato de arriba); el cerrojo grande se suelta y se retoma alrededor.
    unsafe {
        let cur = current_raw();
        if !cur.is_null() { (*cur).ticks_used = TIME_SLICE; }
        // [T-025 E3d] Punto de espera: se suelta el cerrojo grande para que
        // otra CPU pueda entrar al núcleo (el escritor de la tubería que este
        // lector espera, por ejemplo) y se retoma al despertar.
        let d_cgn = crate::arch::bkl::soltar_todo();
        crate::arch::percpu::actual().preempt_ok.store(true, core::sync::atomic::Ordering::SeqCst);
        // [T-112] Una IPI de replanificar que llegó entre dos `hlt` se atiende ahora.
        crate::arch::smp::resend_pending_reschedule();
        core::arch::asm!("sti; hlt; cli", options(nomem, nostack));
        crate::arch::percpu::actual().preempt_ok.store(false, core::sync::atomic::Ordering::SeqCst);
        crate::arch::bkl::retomar(d_cgn);
        // [T-112] Lo que el proceso escribió antes de esperar se ve ya en la consola.
        crate::ui::terminal_r3::pintar_pendiente();
        // [2.2.0] Volcado diferido de ext2 vencido: con todo el sistema esperando
        // (un shell en `read`) no hay finales de syscall que lo hagan. Sólo si
        // esta espera tenía el cerrojo grande y nadie tiene el VFS.
        crate::drivers::storage::vfs::volcar_si_vencido();
        // [T-026/b203] Cierre diferido del líder de consola. Cuando un hilo del
        // grupo muere en un AP, `cerrar_lider_dormido` deja al líder con
        // `salir_solo` + SIGKILL interno y estado Ready para que lo termine el
        // BSP. Si el líder está durmiendo en un bucle de espera que NO mira
        // señales (futex, nanosleep, poll, tcp…), ese aviso se perdía: el líder
        // volvía a dormirse y su `run` de consola esperaba para siempre (la
        // consola quedó sorda tras la JVM en la suite de T-042). Éste es el
        // punto único por el que pasa toda espera del núcleo, así que aquí se
        // completa el cierre, venga del bucle que venga; el RIP dice cuál era.
        let cur = crate::process::current_raw();
        if !cur.is_null() && (*cur).lider_salio && (*cur).salir_solo
            && !(*cur).es_hilo && (*cur).ppid == 0
            && ((*cur).sig_pending & (1u64 << crate::process::signals::SIGKILL as u64)) != 0 {
            { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                crate::drivers::serial::write_str("[T-005] cierre diferido del lider completado en su espera: pid=");
                crate::drivers::serial::write_usize((*cur).pid as usize);
                crate::drivers::serial::write_str(" rip=");
                crate::drivers::serial::write_hex(crate::time::pit::rip_actual() as usize);
                crate::drivers::serial::write_str("\n");
            }
            let pid = (*cur).pid;
            crate::process::signals::preparar_terminacion_por_senal(crate::process::signals::SIGKILL, pid);
            process_exit_trampoline();
        }
    }
}

/// Called from IRQ0 handler assembly.
/// [E3d] Anota que esta CPU abandona el contexto de `cur`; `en_cpu` se limpia
/// en `liberar_contexto_saliente`, una vez sobre la pila del entrante.
pub fn diferir_liberacion(cur: *mut Process) {
    unsafe { crate::arch::fpu::salir(cur); }
    crate::arch::percpu::actual().saliente.store(cur as u64, core::sync::atomic::Ordering::SeqCst);
}

/// [E3d] Llamado por los stubs de `isr.asm` justo después de `mov rsp, <entrante>`
/// (y por el bucle ocioso del AP ya en su pila propia): el contexto saliente
/// deja de estar en uso por esta CPU y otra puede reclamarlo.
#[no_mangle]
pub extern "C" fn liberar_contexto_saliente() {
    let pc = crate::arch::percpu::actual();
    let p = pc.saliente.swap(0, core::sync::atomic::Ordering::SeqCst) as *mut Process;
    if p.is_null() { return; }
    unsafe {
        // [T-015/28 huérfanos] "¿Sigo siendo el proceso de esta CPU?" por el
        // REGISTRO de pid, no por `current_raw()`: con el fallback de éste, una
        // CPU ociosa (`pid==0`) creía estar ejecutando a `p` (el primer
        // `Running` de la tabla) y saltaba la liberación: `p` quedaba reclamado
        // (`en_cpu`) sin CPU que lo ejecutara. Sólo se salta la liberación si el
        // pid de esta CPU sigue nombrando a `p` (conmutación abortada, caso
        // legítimo).
        if (*p).en_cpu == crate::arch::percpu::indice_actual() as u8
            && crate::arch::percpu::pid_actual() != (*p).pid
        {
            (*p).en_cpu = crate::process::types::SIN_CPU;
        }
    }
}

#[no_mangle]
pub extern "C" fn schedule_tick(current_rsp: u64, saved_cs: u64) -> u64 {
    // [T-049] Despertares diferidos: un padre al que no se pudo despertar al
    // publicar el Zombie de su hijo (tabla ocupada) se atiende aqui, donde el
    // cerrojo se toma con `lock()` y no puede perderse.
    crate::process::consumir_despertar_pendiente();
    // [T-186] Avisos de IRQ con ruta aplazados por la interrupción (try_lock).
    crate::ipc::entregar_avisos_desde_tick();
    // [T-191] Despertar del lector del teclado que la IRQ 1 no pudo hacer.
    crate::arch::isr_handlers::despertar_stdin_desde_tick();

    let user_cs = (crate::arch::idt::USER_CS as u64) | 3;
    let in_user = saved_cs == user_cs;
    let kernel_preempt = !in_user && crate::arch::percpu::actual().preempt_ok.swap(false, core::sync::atomic::Ordering::SeqCst);

    // [Trazador] Muestreo del contador de programa para el profiler de silicio.
    // El frame capturado por isr_timer tiene el RIP en +376 y el RSP
    // interrumpido en +400, sea cual sea el anillo en el que se tomó la muestra.
    if current_rsp >= 0x1000 {
        let sample_rip = unsafe { core::ptr::read_volatile((current_rsp + 376) as *const u64) };
        let sample_rsp = unsafe { core::ptr::read_volatile((current_rsp + 400) as *const u64) };
        let pid = crate::arch::percpu::pid_actual();
        // [85ª, defecto 20] RIP interrumpido en el peor hueco del PIT (quién tenía IF=0).
        if crate::time::pit::IRQ0_HUECO_NUEVO.swap(0, core::sync::atomic::Ordering::Relaxed) != 0 {
            crate::time::pit::IRQ0_SITIO_RIP.store(sample_rip, core::sync::atomic::Ordering::Relaxed);
        }
        // [T-256] Cada CPU muestrea a su proceso actual. Antes sólo el BSP: un
        // proceso que corría entero en un AP no dejaba ni una muestra (la CI vio
        // `n=0/0` con el TSC midiendo 78 % para quemar_fnv). `sample` y la
        // atribución de símbolos sólo usan `try_lock`: desde el tick de un AP
        // pierden la muestra si el cerrojo está ocupado, nunca esperan.
        if pid != 0 && (in_user || sample_rip >= 0x1000) {
            crate::system::devsuite::sample(pid, sample_rip, sample_rsp, in_user);
        }
    }

    // [CONTROL DE TRABAJOS] ^C/^Z por la serie se atienden en cada tick,
    // lea o no stdin el proceso de primer plano. [E3c] Sólo el BSP (dueño de
    // la serie y de la consola); el tick de un AP no toca la TTY.
    if crate::arch::smp::is_bsp() { crate::process::tty_pump_from_irq(); }

    // [T-028] EL BARRIDO DE VENCIMIENTOS CORRE EN CADA TICK, venga la CPU de
    // modo usuario o esté ociosa en el núcleo. Antes vivía detrás del retorno
    // «si no vengo de modo usuario, no planifico», así que mientras todas las
    // CPUs estaban en el núcleo sin `preempt_ok` —justo el estado de un sistema
    // ocioso— NADIE despertaba a los que dormían con plazo. Medido con
    // la sonda de T-028 (borrada en T-222; la suite usa `sondas/t028_reloj.rs`)
    // sobre la imagen anterior: rachas de hasta
    // **150 ticks (1,5 s) sin un solo barrido**, con procesos `Blocked` con
    // plazo esperando. Es el mecanismo de T-028: dos plazos independientes que
    // no vencen a la vez. Despertar es barato (try_lock + recorrido) y no
    // cambia de contexto: sólo marca `Ready`.
    TICKS_CPU_TOTALES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    unsafe { wake_blocked(); }
    // [2.2.0] BSP en su bucle ocioso (se fue allí por afinidad): como el tick de
    // un AP ocioso, toma el siguiente proceso listo.
    if crate::arch::smp::is_bsp() && crate::arch::percpu::pid_actual() == 0
        && crate::arch::smp::BSP_OCIOSO.load(core::sync::atomic::Ordering::SeqCst)
    {
        unsafe {
            let next = pick_next_ready();
            if next.is_null() { return 0; }
            crate::arch::smp::BSP_OCIOSO.store(false, core::sync::atomic::Ordering::SeqCst);
            preparar_cpu_para(next);
            { let _linea = crate::drivers::serial::process_line_block(); // una sola linea; process_traces
                serial::write_str("SCHED[0]: ocioso -> PID ");
                serial::write_usize((*next).pid as usize);
                serial::write_str("\n");
            }
            return (*next).kernel_rsp;
        }
    }
    if !in_user && !kernel_preempt {
        // [2.2.0] Tick dentro del núcleo (una syscall en curso). Antes se volvía
        // sin contarlo, así que un proceso que vive en syscalls (un bucle de
        // `clock_gettime`, `read` de /dev/zero) casi nunca agotaba su rodaja y
        // dejaba sin CPU a los demás de la misma CPU: medido con
        // `portix-bench desalojo` y TEST 4932, el otro proceso no corría hasta
        // que el bucle terminaba (2 s de espera). Ahora cuenta (tiempo de sistema) y, agotada la rodaja,
        // se marca `replanificar`: aquí no se puede cambiar de proceso, pero el
        // retorno de la syscall cede la CPU.
        unsafe { contar_tick_en_nucleo(); }
        vigilar_reloj_de_esperas();
        return 0;
    }
    unsafe {
        // [T-015/28 huérfanos] Identidad estricta: con el fallback de
        // `current_raw`, una CPU sin proceso (pid==0) atribuía este tick al
        // primer `Running` de la tabla: le guardaba un `kernel_rsp` foráneo y lo
        // des-promovía sin liberar su `en_cpu` (huérfano Ready+reclamado).
        let cur = current_estricto();
        if cur.is_null() {
            return 0;
        }
        // NOTE: cur.kernel_rsp is saved further below, only on the switching
        // path. Saving it on every tick left a stale frame pointer whenever
        // the process continued running (that stack region is then reused by
        // later syscalls) and a later claim could "resume" into unrelated
        // data (T-015/28 orphan factory).
        // [2.2.0] Sólo un tick DE VERDAD consume CPU. Una llamada voluntaria
        // (`schedule_desde_syscall`: dormir, futex, waitpid, sched_yield…) no
        // es un tick: antes sumaba 10 ms de `utime` en cada sueño (100 sueños
        // = 1 s de CPU inventado en `times()`), y `sched_yield` sólo cedía una
        // de cada diez llamadas, cuando ese «tick» de más agotaba la rodaja.
        // Tampoco es CPU un tick que interrumpe el `hlt` de una espera del núcleo
        // (`preempt_ok`, `wait_hlt_preemptible`): la CPU estaba parada por un
        // proceso dormido y antes se le apuntaba como tiempo de sistema.
        let voluntario = crate::arch::percpu::actual().en_syscall.load(core::sync::atomic::Ordering::SeqCst);
        if !voluntario {
            (*cur).ticks_used += 1;
            if !kernel_preempt {
                TICKS_CPU_OCUPADOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                if saved_cs == user_cs {
                    (*cur).utime += 1;
                    super::carga::tick_usuario();
                    contar_itimer(&mut (*cur).itimer_virt, cur, 26); // SIGVTALRM
                } else {
                    (*cur).stime += 1;
                    super::carga::tick_sistema();
                }
                contar_itimer(&mut (*cur).itimer_prof, cur, 27); // SIGPROF
            }
        }

        // (el barrido de vencimientos ya se hizo al entrar al tick)

        // [Señales] Entrega de señales pendientes antes de decidir el cambio
        // de contexto: el frame de Ring 3 ya está en el stack del kernel.
        // [T-025 E3a] Sólo desde IRQ0: si `schedule_tick` lo llamó una syscall
        // (sleep, yield, futex, waitpid…) el frame es el de la syscall y su RAX
        // es el NÚMERO de syscall; entregar aquí guardaba ese número como RAX
        // del usuario y, tras `sigreturn`, glibc veía p. ej. 230
        // (clock_nanosleep) como resultado. Antes lo tapaba `current_process_ref`
        // (devolvía None con el proceso en `Blocked`); con el PID por CPU se
        // destapó: "[Errno -230]" en `time.sleep` interrumpido por SIGALRM.
        let desde_syscall = crate::arch::percpu::actual().en_syscall.load(core::sync::atomic::Ordering::SeqCst);
        if in_user && !desde_syscall { let _ = crate::process::signals::deliver_pending(current_rsp, None); }

        // [2.2.0] Fuera de su máscara de afinidad (`sched_setaffinity` la cambió
        // mientras corría): cede la CPU aunque le quede rodaja.
        let fuera = fuera_de_su_mascara(cur);
        if (*cur).state == ProcessState::Running && (*cur).ticks_used < TIME_SLICE && !fuera {
            return 0;
        }

        let es_fin_rodaja = (*cur).state == ProcessState::Running;
        pick_sin_cerrojo().store(false, core::sync::atomic::Ordering::Relaxed);
        let mut next = pick_next_ready();
        // [2.2.0] La tabla estaba ocupada (otra CPU barre o elige) y esta
        // elección no puede esperar al próximo tick: se reintenta un momento.
        // - Fuera de su máscara (hasta 10 ms): antes volvía a usuario en la CPU
        //   que acababa de prohibirse y sólo se iba al final de su siguiente
        //   syscall; TEST 4936 vio `getcpu` = 1 tras fijarse a la CPU 0 (run
        //   47254694579).
        // - Llamada voluntaria desde una syscall (hasta 1 ms): `sched_yield`
        //   volvía sin ceder y el proceso lo repetía en vano mientras durara la
        //   contención; TEST 4932 vio 243 cesiones en 60 turnos (límite 240).
        // El cerrojo grande ya está suelto aquí (`schedule_desde_syscall`).
        if (fuera || voluntario) && next.is_null() && pick_sin_cerrojo().load(core::sync::atomic::Ordering::Relaxed) {
            ELECCION_REINTENTOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            let plazo = crate::time::pit::tsc_deadline_after_ms(if fuera { 10 } else { 1 });
            while crate::time::pit::read_tsc_now() <= plazo {
                core::hint::spin_loop();
                pick_sin_cerrojo().store(false, core::sync::atomic::Ordering::Relaxed);
                next = pick_next_ready();
                if !next.is_null() || !pick_sin_cerrojo().load(core::sync::atomic::Ordering::Relaxed) { break; }
            }
        }
        crate::arch::percpu::actual().replanificar.store(false, core::sync::atomic::Ordering::SeqCst);
        if next.is_null() || next == cur {
            if fuera && (*cur).state == ProcessState::Running && next.is_null()
                && !pick_sin_cerrojo().load(core::sync::atomic::Ordering::Relaxed)
            {
                dejar_cpu_por_afinidad(cur, current_rsp);
            }
            if es_fin_rodaja {
                RODAJA_FIN.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                if pick_sin_cerrojo().load(core::sync::atomic::Ordering::Relaxed) {
                    // [2.2.0] La tabla estaba ocupada (otra CPU barría o elegía):
                    // la rodaja SIGUE agotada y el próximo tick lo reintenta.
                    // Antes se ponía a cero ANTES de elegir y el proceso se
                    // llevaba otra rodaja entera: 4 a 8 de cada ~20 fines de
                    // rodaja, y huecos de 400 a 770 ms para el otro proceso.
                    RODAJA_SIN_CERROJO.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    return 0;
                }
                RODAJA_SIN_OTRO.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
            (*cur).ticks_used = 0; // nadie más listo: rodaja nueva
            return 0;
        }
        if es_fin_rodaja { RODAJA_FIN.fetch_add(1, core::sync::atomic::Ordering::Relaxed); }
        (*cur).ticks_used = 0;

        // Check if current was blocked by SYS_SLEEP
        if (*cur).state == ProcessState::Running {
            (*cur).state = ProcessState::Ready;
        }
        // Save the outgoing context NOW that this CPU really abandons it (the
        // remaining epilogue plus the stub's `mov rsp`): a fresh live frame,
        // deep or at the syscall entry, never a stale snapshot.
        (*cur).kernel_rsp = current_rsp;
        // [E3d] Esta CPU abandona el contexto de `cur` (quedan sólo el epílogo
        // de esta función y el `mov rsp` del stub): otra CPU ya puede tomarlo.
        diferir_liberacion(cur);
        avisar_si_doble((*next).pid, "schedule_tick");
        // [2.2.0] Expropiado en un punto de espera del núcleo: estaba esperando,
        // así que el cambio es voluntario (`ru_nvcsw`) aunque siga `Running`.
        if kernel_preempt { crate::arch::percpu::actual().salida_en_espera.store(true, core::sync::atomic::Ordering::SeqCst); }

        (*next).state = ProcessState::Running;
        (*next).espera_interrumpible = crate::process::ESPERA_NO; // [T-190]
        (*next).en_cpu = crate::arch::percpu::indice_actual() as u8;
        (*next).ticks_used = 0;
        set_tss_rsp0((*next).kernel_stack_top as u64);
        crate::arch::percpu::fijar_pid_actual((*next).pid);

        // [CICLO v6.x] Los registros de depuración son por CPU: se cargan los
        // del proceso entrante (o se desactivan si no tiene watchpoints).
        crate::arch::debug_regs::apply_for(&*next);
        crate::arch::fpu::entrar(next);


        let current_cr3 = paging::read_cr3();
        if (*next).cr3 != current_cr3 {
            paging::write_cr3((*next).cr3);
        }

        // Preserve and restore FS_BASE (MSR 0xC0000100) across processes for thread-local storage (TLS)
        let low: u32;
        let high: u32;
        core::arch::asm!("rdmsr", in("ecx") 0xC0000100u32, out("eax") low, out("edx") high, options(nostack, preserves_flags));
        (*cur).fs_base = ((high as u64) << 32) | (low as u64);

        if (*cur).fs_base != (*next).fs_base {
            let n_low = (*next).fs_base as u32;
            let n_high = ((*next).fs_base >> 32) as u32;
            core::arch::asm!("wrmsr", in("ecx") 0xC0000100u32, in("eax") n_low, in("edx") n_high, options(nostack, preserves_flags));
        }

        { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("SCHED[");
            serial::write_usize(crate::arch::percpu::indice_actual());
            serial::write_str("]: PID ");
            serial::write_usize((*cur).pid as usize);
            serial::write_str(" → ");
            serial::write_usize((*next).pid as usize);
            serial::write_str("\n");
        }

        (*next).kernel_rsp
    }
}

/// Called from `enter_ring3_asm` to save the return address for ring-3 exit.
#[no_mangle]
pub extern "C" fn process_save_ring3_ret_addr(ret_addr: u64) {
    unsafe {
        let cur = current_raw();
        if !cur.is_null() {
            (*cur).ring3_ret_addr = ret_addr;
        }
    }
}

/// Called from `ring3_exit_trampoline`.
#[no_mangle]
pub extern "C" fn process_get_ring3_ret_addr() -> u64 {
    unsafe {
        let cur = current_raw();
        if cur.is_null() { 0 } else { (*cur).ring3_ret_addr }
    }
}

extern "C" {
    fn switch_to_process_asm(rsp: u64) -> !;
}

/// Trampoline for ring-3 process exit.
#[no_mangle]
pub extern "C" fn process_exit_trampoline() -> ! {
    // SAFETY: solo se llega desde `ring3_exit_trampoline` (arch/isr.asm), en la pila de núcleo
    // del proceso que sale. `current_raw` da null (comprobado) o su ranura, que nadie más mueve
    // mientras corre aquí; el cerrojo grande, tomado lo primero, serializa la limpieza con las
    // demás CPU, y cada llamada `unsafe` de dentro cumple el contrato que documenta.
    unsafe {
        // [T-025 E3d] La limpieza (fds, tuberías, espacio de direcciones) toca
        // estado global: bajo el cerrojo grande. Se suelta del todo antes de
        // abandonar este contexto (salto a la consola, conmutación o bucle ocioso).
        crate::arch::bkl::tomar();
        if serial::trace_enabled() { serial::write_str("[EXIT-TR] bkl tomado\n"); }
        let mut ret_addr = process_get_ring3_ret_addr();

        // Clean up current process or transition to Zombie
        let cur = current_raw();
        if !cur.is_null() {
            let pid = (*cur).pid;
            let ppid = (*cur).ppid;
            let code = (*cur).exit_code;
            // [2.2.0] Lista robusta de futex (`exit_robust_list` de Linux) con el
            // espacio de direcciones del que muere todavía cargado. Ya vacía si
            // pasó por `limpiar_tid_y_despertar` o `execve`.
            crate::syscall::robusta::al_morir(&mut *cur);
            // [T-025 E3d] Antes de que nadie (el padre, desde otra CPU, en cuanto
            // vea Zombie) pueda desmontar este proceso: (1) esta CPU deja sus
            // tablas (el padre las libera al recoger) y (2) se queda con la
            // propiedad de este kernel stack, sobre el que aún ejecuta.
            {
                let kcr3 = paging::cr3_consola();
                if kcr3 != 0 && paging::read_cr3() != kcr3 { paging::write_cr3(kcr3); }
            }
            crate::process::diferir_pila_propia(pid);
            {
                let _table = PROCESS_TABLE.lock();
                (*cur).en_cpu = crate::process::types::SIN_CPU;
            }
            // Fatal signals and remote group closure now converge here.
            // Only the leader owns fds; cooperative exec must retain them.
            if !(*cur).exec_retirando && !(*cur).es_hilo {
                for fd in 0..MAX_FDS { super::fd_close(&mut *cur, fd); }
                crate::syscall::cerrojos::soltar_dueno((*cur).pid);
            }
            // [T-190, T-166] Sus hijos se quedan sin padre: pasan al pid 1, que los
            // recoge con `waitpid` (sin init, a ppid 0 y se recogen solos).
            if !(*cur).exec_retirando { crate::process::recoger_huerfanos(pid); }
            if (*cur).exec_retirando {
                let _table = PROCESS_TABLE.lock();
                // Secondary exec keeps the leader's identity, fds and mm.
                // Its kernel stack was deferred on THIS CPU above, so the
                // caller can later reap the slot without freeing our stack.
                (*cur).exec_estacionado = true;
                (*cur).espera_interrumpible = crate::process::ESPERA_NO; // [T-190] espera interna
                (*cur).state = ProcessState::Blocked;
                (*cur).sleep_until = 0;
                (*cur).sig_pending = 0;
                ret_addr = 0; // console continuation transfers to exec caller
                crate::arch::percpu::fijar_pid_actual(0);
                serial::write_str("[T033-EXEC] leader quiesced; ownership retained\n");
            } else if ppid != 0 {
                // [T-207] Su espacio (páginas, tablas, pila de usuario) se libera
                // YA, no cuando el padre lo recoja: un padre que no recoge no
                // retiene los marcos de sus hijos muertos. Esta CPU ya dejó el
                // CR3 (arriba); si otra lo tiene o queda un hilo vivo, a la cola.
                crate::process::liberar_mm_al_salir(pid);
                // If it has a parent, mark it as Zombie so parent can reap via waitpid()
                (*cur).state = ProcessState::Zombie;
                // [2.2.0] /proc/perfil_exec: fin del programa (tramo "vida") y
                // marca para el tramo "recoger".
                crate::syscall::perfil_exec::tramo(Some((&crate::syscall::perfil_exec::MARCA_EXEC, 1)), pid,
                                                   Some(&crate::syscall::perfil_exec::MARCA_ZOMBI));
                // Wake up parent if blocked
                let _guard_padre = PROCESS_TABLE.try_lock();
                if _guard_padre.is_none() {
                    serial::write_str("[T-049] tabla ocupada al publicar Zombie: despertar diferido al tick\n");
                    crate::process::apuntar_despertar(ppid);
                }
                if let Some(guard) = _guard_padre {
                    for p in &guard.processes {
                        let pp = p.as_ptr() as *mut Process;
                        if (*pp).pid == ppid {
                            // [T-001/FIFO] POSIX: SIGCHLD se genera al TERMINAR el hijo,
                            // no al recogerlo. `busybox sh` espera en `rt_sigsuspend`
                            // a que su manejador de SIGCHLD corra; con la señal sólo
                            // al reap (process_exit) el `wait` del shell no volvía.
                            (*pp).sig_pending |= 1u64 << 17;
                            crate::process::signals::note_sigchld();
                            // [FIX EXIT-DEADLOCK-3] Además de `Blocked`, se
                            // rescata al padre huérfano (`Running` sin CPU: un
                            // switch que no llegó a completarse lo dejó sin
                            // ejecutar y ningún wake lo tocaba).
                            if (*pp).state == ProcessState::Blocked
                                || ((*pp).state == ProcessState::Running
                                    && (*pp).en_cpu == crate::process::types::SIN_CPU) {
                                (*pp).state = ProcessState::Ready;
                            }
                        }
                    }
                }
            } else {
                process_exit(pid, code);
            }
        }

        // [FRENTE C] El proceso que termina deja los registros DR0-DR3/DR7
        // cargados en el CPU: hay que apagarlos aquí mismo o la siguiente
        // conmutación por `ret_addr` (vuelta al llamador del kernel) o la de
        // abajo heredan ranuras fantasma de un proceso muerto. Se vio en
        // `dbg --watch self 32`: "sólo quedan 2 libres" tras un objetivo que
        // salió con dos ranuras armadas.
        if serial::trace_enabled() { serial::write_str("[EXIT-TR] zombie publicado\n"); }
        crate::arch::debug_regs::disable_all();
        crate::arch::bkl::soltar_todo();
        if serial::trace_enabled() { serial::write_str("[EXIT-TR] bkl liberado\n"); }
        // [T-025 E3d] Esta CPU deja de pertenecer al proceso que sale: vuelve al
        // CR3 del núcleo. Con una sola CPU daba igual seguir sobre las tablas del
        // muerto (nadie reutilizaba sus marcos hasta el siguiente `run`); con dos,
        // el BSP esperaba aquí sobre el CR3 de `as` mientras gcc, en el AP, lo
        // recogía (`waitpid` libera sus tablas) y hacía `fork` (reutiliza esos
        // marcos como tablas nuevas): el PML4 del BSP pasaba a ser basura y la
        // siguiente traducción era un triple fallo (reinicio tras "FORK … 151").
        // No se usa el maestro en sí (ver `paging::cr3_consola`).
        {
            let kcr3 = paging::cr3_consola();
            if kcr3 != 0 && paging::read_cr3() != kcr3 { paging::write_cr3(kcr3); }
        }
        if serial::trace_enabled() { serial::write_str("[EXIT-TR] cr3 consola\n"); }
        if ret_addr != 0 {
            let r3 = crate::arch::percpu::ring3_ret_rsp_actual();
            let saved_rsp = if r3 != 0 { r3 } else { core::ptr::addr_of!(crate::__stack_top) as u64 };
            if serial::trace_enabled() { serial::write_str("[EXIT-TR] salto a la consola\n"); }
            core::arch::asm!("
                mov rsp, {0}
                jmp {1}
            ", in(reg) saved_rsp, in(reg) ret_addr, options(noreturn));
        } else {
            // [CONTROL DE TRABAJOS] Si nadie está listo pero quedan procesos
            // bloqueados (durmiendo, esperando a un hijo) o detenidos, el sistema
            // NO ha terminado: se espera en `hlt` con interrupciones hasta que el
            // temporizador despierte a alguno. Antes se "apagaba" para siempre,
            // p. ej. al morir el último proceso activo mientras un `sleep` dormía
            // y su shell esperaba en `waitpid`.
            let mut next = pick_next_ready();
            if next.is_null() {
                let quedan = || {
                    let Some(guard) = PROCESS_TABLE.try_lock() else { return true };
                    guard.processes.iter().any(|p| {
                        let q = p.as_ptr() as *const Process;
                        (*q).pid != 0 && matches!((*q).state, ProcessState::Blocked | ProcessState::Stopped | ProcessState::Ready)
                    })
                };
                // [T-025 E3c] Un AP no espera aquí: devuelve el núcleo a su bucle
                // ocioso (el BSP es quien vela por los bloqueados y la red).
                if !crate::arch::smp::is_bsp() { crate::arch::smp::ap_ir_a_ocioso(); }
                if quedan() {
                    if serial::trace_enabled() {
                        serial::write_str("SCHED: sin procesos listos; esperando a los bloqueados/detenidos\n");
                    }
                    while next.is_null() {
                        core::arch::asm!("sti; hlt; cli", options(nomem, nostack));
                        { let _g = crate::arch::bkl::Guard::tomar(); crate::net::poll(); }
                        wake_blocked();
                        next = pick_next_ready();
                        if next.is_null() && !quedan() { break; }
                    }
                }
            }
            if !next.is_null() {
                preparar_cpu_para(next);
                // [CICLO 50 / T1b] La conmutación por salida de proceso no
                // restauraba FS_BASE (TLS): el siguiente proceso heredaba el
                // puntero de hilo del que acababa de morir. Con dos binarios de
                // la misma imagen no se notaba (misma disposición virtual); con
                // `ld-musl` ejecutado como programa junto a `busybox-dyn`, el
                // hermano superviviente escribía por un puntero TLS ajeno (#PF
                // con CR2 basura). Aquí el proceso que sale ya no existe: sólo
                // se carga el FS_BASE del entrante.
                { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
                    serial::write_str("SCHED[");
                    serial::write_usize(crate::arch::percpu::indice_actual());
                    serial::write_str("]: exit switch to PID ");
                    serial::write_usize((*next).pid as usize);
                    serial::write_str("\n");
                }
                switch_to_process_asm((*next).kernel_rsp);
            }
            if !crate::arch::smp::is_bsp() { crate::arch::smp::ap_ir_a_ocioso(); }
            if serial::trace_enabled() {
                serial::write_str("SCHED: all processes exited, halting\n");
            }
            loop { core::arch::asm!("hlt"); }
        }
    }
}

/// [T-025 E3a] `schedule_tick` invocado desde una syscall: mismo planificador,
/// pero sin entrega de señales sobre el frame de la syscall (ver comentario en
/// `schedule_tick`); las entrega el retorno de la syscall con `Some(resultado)`.
pub fn schedule_desde_syscall(current_rsp: u64, saved_cs: u64) -> u64 {
    let pc = crate::arch::percpu::actual();
    pc.en_syscall.store(true, core::sync::atomic::Ordering::SeqCst);
    // [T-025 E3d] Si se conmuta a otro proceso, este contexto de syscall se
    // abandona (el frame se reanuda por `iretq` directo a Ring 3): no puede
    // llevarse el cerrojo grande. Si no hay a quién conmutar, se retoma.
    let d_cgn = crate::arch::bkl::soltar_todo();
    let r = schedule_tick(current_rsp, saved_cs);
    if r == 0 { crate::arch::bkl::retomar(d_cgn); }
    // Si no hubo cambio de contexto seguimos en esta CPU y esta syscall; si lo
    // hubo, el frame entrante es otro: en ambos casos el indicador se apaga
    // (el planificador lo consulta sólo dentro de `schedule_tick`).
    crate::arch::percpu::actual().en_syscall.store(false, core::sync::atomic::Ordering::SeqCst);
    r
}

/// SYS_YIELD: give up the remainder of the current quantum.
pub fn yield_cpu() {
    unsafe {
        let cur = current_raw();
        if !cur.is_null() {
            (*cur).ticks_used = TIME_SLICE; // Force reschedule on next IRQ0
        }
    }
    unsafe { core::arch::asm!("sti"); }
}
