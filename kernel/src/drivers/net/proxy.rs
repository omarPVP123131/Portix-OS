// kernel/src/drivers/net/proxy.rs — Proxy y supervisor del driver de red en Ring 3 (T-008).
//
// [T-008, RFC-0002/0021] Arquitectura híbrida: la pila de red (TCP/UDP/socket) y
// los anillos de descriptores + buffers se quedan en el kernel (así las
// conexiones sobreviven a la muerte del driver). El ACCESO AL HARDWARE (doorbell
// TX, y en L2 la IRQ) se delega a un proceso Ring 3 reiniciable (`/bin/netdrv`).
//
// CONTRATO DE SEGURIDAD: cuando no hay driver Ring 3 activo, el e1000 hace el
// doorbell por sí mismo, EXACTAMENTE como siempre (byte a byte). La CI con la
// imagen sin netdrv, o sin que el driver se active, sigue el mismo camino
// (3329/3329/0 sin cambiar). La delegación sólo se activa cuando el driver
// Ring 3 avisa `SYS_NET_DRIVER_UP` tras tomar el control del hardware.
//
// Todas las funciones de este módulo llevan `#[inline(never)]`: son ortogonales
// a la profundidad de las syscalls, y si se inlinaran en los caminos de dispatch
// perturbarían el presupuesto de pila que vigila `scripts/stack_frames.py`
// (T-244/T-251). Lo mismo para `sys_net_driver_up` en hardware.rs.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use crate::drivers::serial;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};

/// Tipos de mensaje IPC entre el kernel (proxy) y el driver Ring 3.
pub const MSG_DRIVER_UP: u64 = 1;   // driver -> kernel: tomé el control, activa la delegación.
pub const MSG_TX_DOORBELL: u64 = 2; // kernel -> driver: escribir REG_TDT = valor (enviar TX).
pub const MSG_RX_DOORBELL: u64 = 3; // kernel -> driver: escribir REG_RDT = valor (reclamar RX).
pub const MSG_HW_INFO: u64 = 4;     // kernel -> driver: mmio_base(8B) + irq(4B) + mac(6B).

/// Estado del proxy: el pid del driver Ring 3 activo (0 = ningún driver).
static DRIVER_PID: AtomicU64 = AtomicU64::new(0);
/// ¿El proxy está delegando al driver Ring 3? (se activa en SYS_NET_DRIVER_UP).
static ACTIVE: AtomicU8 = AtomicU8::new(0);
/// [T-008] Reinicios del driver fallidos en esta sesión. El supervisor relanza
/// un driver muerto, pero si NO PUEDE ARRANCAR (ej. mmap del MMIO falla: BAR0
/// inválido), cada tick lo relanza de nuevo y se queda en un bucle rápido
/// que agota todo el tiempo del tick (supervisor_recheck al 50 % CPU, perfiles
/// sin terminar, NUCLEO PARADO). Con tope, tras N intentos sin éxito el
/// supervisor desactiva la delegación y el kernel vuelve al polling/doorbell
/// directo (camino intacto de respaldo).
static RELAUNCH_ATTEMPTS: AtomicU8 = AtomicU8::new(0);
/// Reinicios máximos antes de rendirse y quedar en polling kernel.
const RELAUNCH_MAX: u8 = 3;
/// [T-008] Doorbells que no cupieron en el buzón IPC del driver (16 mensajes)
/// y se perdieron. Bajo KVM el kernel encola doorbells mucho más rápido de lo
/// que el driver los drena, así que en ráfagas se pierden los intermedios
/// (inofensivo: el tail es acumulativo y el siguiente doorbell ya lleva el
/// valor nuevo). Lo que no debe perderse es el despertar: `ipc::send` avisa
/// a la CPU del driver aunque el buzón esté lleno, y el driver drena al
/// despertarse. Escribir el doorbell desde el kernel en este caso se probó
/// y se retiró: el driver ejecutaba después valores viejos de la cola y el
/// tail retrocedía (reenvíos y ring desincronizado bajo KVM).
static DOORBELL_DROPPED: AtomicU64 = AtomicU64::new(0);
/// [T-008] Últimos tails pedidos por puerta y su secuencia de cambios. El
/// flush del supervisor (cada tick del BSP) escribe estos valores
/// directamente si cambiaron desde el último flush —y los re-asegura cada
/// 10 ticks—: garantía de latencia acotada aunque el proceso driver no
/// llegue a planificarse. En reposo el BSP está en la consola (pid 0, fuera
/// de `bsp_idle_loop`) y su tick no elige a nadie, y el AP excluye al
/// driver (`ppid==0`), así que un driver Ready sin CPU podía quedarse sin
/// atender doorbells para siempre (medido: tras un slow-reader, buzón lleno
/// y el ping pelado agotaba los 3 seqs sin respuesta). Al hacer flush se
/// purgan los doorbells ya encolados para el driver (el tail es acumulativo
/// y el kernel ya escribió el valor vigente; si el driver ejecutara después
/// un valor viejo, el registro retrocedería —eso rompió multi-NIC bajo KVM
/// cuando el respaldo era escribir directo al llenarse el buzón—). La
/// re-aseguración periódica cubre la ventana de un mensaje ya descolado por
/// el driver antes de la purga.
static PENDING_TDT: AtomicU32 = AtomicU32::new(0);
static PENDING_RDT: AtomicU32 = AtomicU32::new(0);
static TX_VALID: AtomicU8 = AtomicU8::new(0);
static RX_VALID: AtomicU8 = AtomicU8::new(0);
static DOORBELL_SEQ: AtomicU64 = AtomicU64::new(0);
static FLUSHED_SEQ: AtomicU64 = AtomicU64::new(0);
static LAST_FLUSH_TICK: AtomicU64 = AtomicU64::new(0);

/// [T-008 cierre] Longitud de la concesión MMIO al driver: lo que mapea
/// (`netdrv` pide 128 KiB). Antes se concedían 16 MiB sin necesidad.
pub const MMIO_GRANT_LEN: u64 = 0x2_0000;

/// Directorio donde vive el driver Ring 3 en la raíz.
const DRIVER_PATH: &str = "/bin/netdrv";

/// ¿Hay un driver Ring 3 activo? El e1000 consulta esto para decidir si delega.
#[inline(never)]
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Acquire) != 0 && DRIVER_PID.load(Ordering::Acquire) != 0
}

/// Devuelve el pid del driver activo (0 si no hay).
#[inline(never)]
pub fn driver_pid() -> u64 {
    DRIVER_PID.load(Ordering::Acquire)
}

/// Hardware que el driver Ring 3 necesita tomar (lo pasa por cmdline al launch).
pub struct HwInfo {
    pub mmio_phys: usize,
    pub irq: u32,
}

/// Conceder el dispositivo (MMIO + IRQ) a un pid kernel-side. El supervisor es
/// root en el kernel: concede directamente, sin que el driver llame a
/// GRANT_DEVICE (no puede: no es root hasta que init lo eleve, y la concesión
/// debe existir antes de que el driver acceda al hardware).
#[inline(never)]
fn grant_to(pid: u64, kind: u8, base: u64, len: u64) {
    let _ = crate::process::with_process_mut(pid, |p| {
        for i in 0..p.dev_grant_n {
            let g = &p.dev_grants[i];
            if g.kind == kind && g.base == base && g.len == len { return; } // ya concedido
        }
        if p.dev_grant_n < crate::process::types::DEV_GRANT_MAX {
            p.dev_grants[p.dev_grant_n] = crate::process::types::DevGrant { kind, base, len };
            p.dev_grant_n += 1;
        }
    });
}

/// Escribe solo `<path>` en `buf` (sin `alloc::format!`), para minimizar la
/// huella de código. El mmio/irq se pasan por IPC (send_hw_info), no por cmdline.
#[inline(never)]
#[cold]
fn write_name_cmdline(buf: &mut [u8], path: &str) -> usize {
    let mut i = 0;
    for b in path.bytes() {
        if i < buf.len() { buf[i] = b; i += 1; }
    }
    i
}

/// Envía MSG_HW_INFO (mmio 8B LE + irq 4B LE + mac 6B) al driver Ring 3 por IPC.
/// Se llama justo al spawn (y al relaunch): el driver lo recibe como primer
/// mensaje y mapea el MMIO con los valores que le dio el kernel. Evita pasar
/// mmio/irq por cmdline (empalme de argv inestable) y reduce la huella de código.
#[inline(never)]
#[cold]
fn send_hw_info(pid: u64) {
    let hw = crate::drivers::net::e1000::hardware_info();
    let mac = crate::drivers::net::nic::get_mac();
    let mut payload = [0u8; 40];
    payload[0] = MSG_HW_INFO as u8;             // tipo (como doorbell_payload).
    payload[1..9].copy_from_slice(&(hw.mmio_phys as u64).to_le_bytes());
    payload[9..13].copy_from_slice(&hw.irq.to_le_bytes());
    payload[13..19].copy_from_slice(&mac);
    crate::ipc::send(0, pid, MSG_HW_INFO, &payload);
}

/// El supervisor lanza el driver Ring 3 si no está activo. Se llama desde
/// `net::init()`. Idempotente. Pasa el hardware (mmio, irq) por cmdline y
/// concede MMIO + IRQ al driver kernel-side.
// `#[cold]`: arranque de boot, no es un camino hot. Marcarlo cold evita que el
// compilador lo inline o desplace el layout de las rutas de syscall, que
// vigila scripts/stack_frames.py (T-244/T-251).
#[cold]
#[inline(never)]
pub fn supervisor_launch() {
    if ACTIVE.load(Ordering::Acquire) != 0 { return; }
    if DRIVER_PID.load(Ordering::Acquire) != 0 { return; }

    let hw = crate::drivers::net::e1000::hardware_info();
    if hw.mmio_phys == 0 {
        // Sin NIC: nada que delegar.
        serial::write_str("[NET-PROXY] sin NIC; polling kernel.\n");
        return;
    }
    serial::write_str("[NET-PROXY] supervisor: lanzando netdrv Ring 3 (mmio 0x");
    serial::write_hex(hw.mmio_phys);
    serial::write_str(" irq ");
    serial::write_usize(hw.irq as usize);
    serial::write_str(")...\n");
    // El mmio/irq se pasan por IPC (MSG_HW_INFO) al driver, NO por cmdline: el
    // empalme de argv era inestable (el driver recibía garbage). Esto también
    // reduce la huella de código (sin `alloc::format!` ni `write_cmdline`).
            let mut cmdbuf = [0u8; 96];
            let n = write_name_cmdline(&mut cmdbuf, DRIVER_PATH);
            let cmdline = core::str::from_utf8(&cmdbuf[..n]).unwrap_or("");
            match crate::elf::elf_load_from_path_and_create_args(DRIVER_PATH, "netdrv", cmdline) {
                Some(pid) => {
                    DRIVER_PID.store(pid, Ordering::Release);
                    grant_to(pid, crate::process::types::DEV_KIND_MMIO, hw.mmio_phys as u64, MMIO_GRANT_LEN);
                    if hw.irq != 0 {
                        grant_to(pid, crate::process::types::DEV_KIND_IRQ, hw.irq as u64, 1);
                    }
                    // Pasar el hardware por IPC (primer mensaje del driver). La
                    // delegación NO se activa al lanzar: se activa cuando el
                    // driver avisa por SYS_NET_DRIVER_UP tras mapear el MMIO
                    // (T-008 cierre). Hasta entonces el kernel atiende los
                    // doorbells directamente y el supervisor vigila al proceso
                    // pendiente de aviso igual que al activo.
                    send_hw_info(pid);
                    serial::write_str("[NET-PROXY] supervisor: netdrv lanzado, pid ");
                    serial::write_usize(pid as usize);
                    serial::write_str(" (esperando aviso).\n");
                }
        None => {
            serial::write_str("[NET-PROXY] supervisor: sin netdrv (no instalado); polling kernel.\n");
        }
    }
}

/// El driver Ring 3 avisa (vía SYS_NET_DRIVER_UP) que tomó el control. El kernel
/// activa la delegación. Devuelve si el aviso se aceptó (pid registrado).
#[inline(never)]
pub fn driver_up(pid: u64) -> bool {
    if pid == 0 || pid != DRIVER_PID.load(Ordering::Acquire) {
        serial::write_str("[NET-PROXY] driver_up de pid distinto, ignorado\n");
        return false;
    }
    ACTIVE.store(1, Ordering::Release);
    // [T-008] El driver mapea el MMIO y avisa: tomó el control de verdad, así
    // que el presupuesto de reinicios (para drivers que mueren ANTES del
    // aviso) se renueva. Un kill externo posterior relanza sin contar contra
    // ese presupuesto: cada incidente se juzga tras un arranque sano.
    RELAUNCH_ATTEMPTS.store(0, Ordering::Release);
    serial::write_str("[NET-PROXY] driver Ring 3 activo (pid ");
    serial::write_usize(pid as usize);
    serial::write_str("). Hardware delegado a Ring 3.\n");
    true
}

/// El supervisor comprueba si el driver sigue vivo. Se llama en cada poll del
/// e1000 (cada vez que hay tráfico) y en el tick. Si el pid murió, relanza.
#[inline(never)]
pub fn supervisor_recheck() {
    // [T-008 cierre] Se vigila al driver tanto si ya avisó (activo) como si
    // aún no (pendiente): un driver que muere antes del aviso también hay
    // que relanzarlo. Antes se retornaba con ACTIVE==0 y, tras el primer
    // kill, el proceso relanzado quedaba huérfano sin supervisión.
    let pid = DRIVER_PID.load(Ordering::Acquire);
    if pid == 0 { return; }
    // `kill` del driver lo deja en Zombie (still in the process table) hasta que
    // alguien lo reap; un Zombie ya no ejecuta: se trata como muerto y se relanza.
    // [T-008 cierre] Sin esperar por la tabla: el tick corre en IRQ y puede
    // interrumpir a quien la tiene (un fork en marcha); un lock() bloqueante
    // ahí se auto-bloquea para siempre en esta CPU (visto en SMP=1 bajo TCG:
    // RIP clavado en supervisor_recheck). Ocupada → al siguiente tick.
    let alive = match crate::process::process_alive_try(pid) {
        Some(a) => a,
        None => return,
    };
    if !alive {
        if !crate::process::process_table_try_acquire() {
            return;
        }
        ACTIVE.store(0, Ordering::Release);
        serial::write_str("[NET-PROXY] supervisor: netdrv pid ");
        serial::write_usize(pid as usize);
        serial::write_str(" murió; relanzando...\n");
        // [T-008] Relanzar sólo un número limitado de veces. Si el driver
        // no puede arrancar (mmap del MMIO falla), cada tick lo relanza de
        // nuevo y el supervisor se queda girando sin dejar que el tick haga
        // nada más. Tras RELAUNCH_MAX intentos, se rinde y queda en polling
        // kernel (respaldo byte-a-byte, camino intacto).
        if RELAUNCH_ATTEMPTS.load(Ordering::Acquire) >= RELAUNCH_MAX {
            serial::write_str("[NET-PROXY] supervisor: reinicios agotados (\n");
            serial::write_usize(RELAUNCH_ATTEMPTS.load(Ordering::Acquire) as usize);
            serial::write_str("/");
            serial::write_usize(RELAUNCH_MAX as usize);
            serial::write_str("); polling kernel.\n");
            DRIVER_PID.store(0, Ordering::Release);
            return;
        }
        let attempt = RELAUNCH_ATTEMPTS.fetch_add(1, Ordering::AcqRel) + 1;
        serial::write_str("[NET-PROXY] supervisor: intento de reinicio ");
        serial::write_usize(attempt as usize);
        serial::write_str("/");
        serial::write_usize(RELAUNCH_MAX as usize);
        serial::write_str("\n");
        // Relanzar. La pila kernel sigue viva; el NIC queda donde lo dejó el
        // driver y el kernel hace polling hasta que el nuevo driver toma el control.
        let hw = crate::drivers::net::e1000::hardware_info();
        let mut cmdbuf = [0u8; 96];
        let n = write_name_cmdline(&mut cmdbuf, DRIVER_PATH);
        let cmdline = core::str::from_utf8(&cmdbuf[..n]).unwrap_or("");
        match crate::elf::elf_load_from_path_and_create_args(DRIVER_PATH, "netdrv", cmdline) {
            Some(new_pid) => {
                DRIVER_PID.store(new_pid, Ordering::Release);
                grant_to(new_pid, crate::process::types::DEV_KIND_MMIO, hw.mmio_phys as u64, MMIO_GRANT_LEN);
                if hw.irq != 0 {
                    grant_to(new_pid, crate::process::types::DEV_KIND_IRQ, hw.irq as u64, 1);
                }
                send_hw_info(new_pid);
                // Como en el lanzamiento inicial: ACTIVE se pone solo cuando
                // el nuevo driver avise tras mapear el MMIO (driver_up). Sin
                // aviso, el intento cuenta contra RELAUNCH_MAX y el kernel
                // atiende los doorbells (polling intacto).
                serial::write_str("[NET-PROXY] supervisor: netdrv relanzado, pid ");
                serial::write_usize(new_pid as usize);
                serial::write_str(" (esperando aviso).\n");
            }
            None => {
                DRIVER_PID.store(0, Ordering::Release);
                serial::write_str("[NET-PROXY] supervisor: no se pudo relanzar netdrv; polling kernel.\n");
            }
        }
    }
}

/// Formato del mensaje doorbell: data[0] = tipo (MSG_TX/RX), data[1..5] = valor u32 LE.
/// El driver Ring 3 lee data[0] para saber qué registro (REG_TDT o REG_RDT) y
/// data[1..5] para el valor a escribir.
#[inline(never)]
fn doorbell_payload(typ: u64, val: u32) -> [u8; 40] {
    let mut data = [0u8; 40];
    data[0] = typ as u8;
    data[1] = val as u8;
    data[2] = (val >> 8) as u8;
    data[3] = (val >> 16) as u8;
    data[4] = (val >> 24) as u8;
    data
}

/// El kernel pide al driver Ring 3 que escriba el doorbell TX (REG_TDT).
/// **Sólo se llama cuando `is_active()`**: el e1000 hace el doorbell directo
/// cuando no hay driver (respaldo polling, camino inalterado). Si el buzón
/// está lleno el mensaje se pierde (el tail es acumulativo: el siguiente
/// doorbell lleva el valor nuevo) pero `ipc::send` aun así despierta/avisa
/// al driver para que drene la cola.
#[inline(never)]
pub fn tx_doorbell(tdt: u32) {
    if !is_active() { return; }
    PENDING_TDT.store(tdt, Ordering::Relaxed);
    TX_VALID.store(1, Ordering::Relaxed);
    DOORBELL_SEQ.fetch_add(1, Ordering::AcqRel);
    let pid = DRIVER_PID.load(Ordering::Acquire);
    if crate::ipc::send(0, pid, MSG_TX_DOORBELL, &doorbell_payload(MSG_TX_DOORBELL, tdt)) != 0 {
        DOORBELL_DROPPED.fetch_add(1, Ordering::Relaxed);
    }
}

/// El kernel pide al driver Ring 3 que escriba el doorbell RX (REG_RDT).
/// **Sólo se llama cuando `is_active()`**. Mismo trato que `tx_doorbell`.
#[inline(never)]
pub fn rx_doorbell(rdt: u32) {
    if !is_active() { return; }
    PENDING_RDT.store(rdt, Ordering::Relaxed);
    RX_VALID.store(1, Ordering::Relaxed);
    DOORBELL_SEQ.fetch_add(1, Ordering::AcqRel);
    let pid = DRIVER_PID.load(Ordering::Acquire);
    if crate::ipc::send(0, pid, MSG_RX_DOORBELL, &doorbell_payload(MSG_RX_DOORBELL, rdt)) != 0 {
        DOORBELL_DROPPED.fetch_add(1, Ordering::Relaxed);
    }
}

/// [T-008] Flush de doorbells desde el tick: si los tails pendientes cambiaron
/// desde el último flush, se escriben directamente (con `try_lock`: si el
/// e1000 está ocupado se reintenta al tick siguiente). Acota la latencia del
/// doorbell a ~1 tick aunque el driver no se planifique.
#[inline(never)]
fn flush_doorbells() {
    if !is_active() { return; }
    let tx_valid = TX_VALID.load(Ordering::Relaxed) != 0;
    let rx_valid = RX_VALID.load(Ordering::Relaxed) != 0;
    if !tx_valid && !rx_valid { return; }
    let seen = DOORBELL_SEQ.load(Ordering::Acquire);
    let now = crate::time::pit::ticks();
    // Inmediato tras un cambio; si nada cambió, re-asegura cada 10 ticks por
    // si el driver escribió después un valor viejo ya descolado de la cola.
    if seen == FLUSHED_SEQ.load(Ordering::Relaxed)
        && now.wrapping_sub(LAST_FLUSH_TICK.load(Ordering::Relaxed)) < 10 { return; }
    let tdt = if tx_valid { Some(PENDING_TDT.load(Ordering::Relaxed)) } else { None };
    let rdt = if rx_valid { Some(PENDING_RDT.load(Ordering::Relaxed)) } else { None };
    if crate::drivers::net::e1000::write_doorbells_direct(tdt, rdt) {
        FLUSHED_SEQ.store(seen, Ordering::Relaxed);
        LAST_FLUSH_TICK.store(now, Ordering::Relaxed);
        // El kernel ya escribió los tails vigentes: los doorbells encolados
        // para el driver son viejos por definición. Fuera (try_lock: si la
        // IPC está ocupada se omite y cubre la re-aseguración periódica).
        let pid = DRIVER_PID.load(Ordering::Acquire);
        if pid != 0 {
            crate::ipc::purge_types(pid, (1u64 << MSG_TX_DOORBELL) | (1u64 << MSG_RX_DOORBELL));
        }
    }
}

/// [T-008 cierre] Estado para `/proc/net/driver` (claves en inglés, como
/// todo lo que lee una máquina desde T-289): quién atiende los doorbells
/// ahora mismo. `TEST 5035` lo lee tras cada kill: relanzado solo cuenta
/// si vuelve como `ring3` con un pid nuevo, no si el kernel está haciendo
/// el trabajo por el respaldo.
#[inline(never)]
pub fn status_text() -> alloc::string::String {
    let pid = DRIVER_PID.load(Ordering::Relaxed);
    let state = if is_active() {
        "ring3"
    } else if pid != 0 {
        "pending"
    } else {
        "kernel-polling"
    };
    alloc::format!(
        "state {}\npid {}\nrelaunch_attempts {}\ndoorbell_dropped {}\n",
        state,
        pid,
        RELAUNCH_ATTEMPTS.load(Ordering::Relaxed),
        DOORBELL_DROPPED.load(Ordering::Relaxed)
    )
}

/// Comprueba en el tick que el driver siguió vivo (supervisor leve).
#[inline(never)]
pub fn supervisor_tick() {
    // El flush va primero: acota la latencia del doorbell a ~1 tick aunque
    // el proceso driver no llegue a planificarse (ver flush_doorbells). El
    // recheck sigue después por si murió y hay que relanzarlo.
    flush_doorbells();
    supervisor_recheck();
}
