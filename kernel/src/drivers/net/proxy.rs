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
// [T-145, RFC-0023 nivel 1] Reemplazo en caliente A/B: el vivo no se para
// mientras un candidato se prepara en sombra (mapea, recibe el estado por
// MSG_STATE y avisa); el flip cambia el pid activo de golpe y retira al
// viejo, y si el nuevo muere en la gracia se vuelve a la ruta anterior. La
// pila TCP y los anillos viven en el kernel, así que ni el flip ni el
// rollback cortan las conexiones.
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
pub const MSG_STATE: u64 = 5;       // kernel -> driver (candidato): versión del canal (u32) + tails vigentes TDT/RDT (u32 c/u).
pub const MSG_RETIRE: u64 = 6;      // kernel -> driver (viejo): relevo consumado, salida limpia.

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

/// [T-145] Estado del reemplazo en caliente: 0 = nada, 1 = candidato en
/// preparación (el vivo sigue atendiendo), 2 = gracia tras el flip (el nuevo
/// ya manda; si muere aquí, rollback a la ruta anterior).
static REPLACE_STATE: AtomicU8 = AtomicU8::new(0);
static STAGED_PID: AtomicU64 = AtomicU64::new(0);
static OLD_PID: AtomicU64 = AtomicU64::new(0);
/// Tick absoluto (con plazo de `REPLACE_STAGE_TICKS`/`REPLACE_GRACE_TICKS`).
static REPLACE_DEADLINE: AtomicU64 = AtomicU64::new(0);
/// Plazo para que el candidato avise (3 s) y gracia tras el flip (2 s).
const REPLACE_STAGE_TICKS: u64 = 300;
const REPLACE_GRACE_TICKS: u64 = 200;
/// Versión del canal `MSG_STATE`: sube si cambia el formato del traspaso.
const STATE_VERSION: u32 = 1;
/// Rutas de las versiones A/B. Por bytes atómicos: se escriben desde syscalls
/// y se leen desde el tick IRQ sin partirse a la mitad.
const DRIVER_PATH_MAX: usize = 64;
static CUR_PATH: [AtomicU8; DRIVER_PATH_MAX] = [const { AtomicU8::new(0) }; DRIVER_PATH_MAX];
static CUR_PATH_LEN: AtomicU8 = AtomicU8::new(0);
static PREV_PATH: [AtomicU8; DRIVER_PATH_MAX] = [const { AtomicU8::new(0) }; DRIVER_PATH_MAX];
static PREV_PATH_LEN: AtomicU8 = AtomicU8::new(0);
static STAGED_PATH: [AtomicU8; DRIVER_PATH_MAX] = [const { AtomicU8::new(0) }; DRIVER_PATH_MAX];
static STAGED_PATH_LEN: AtomicU8 = AtomicU8::new(0);

#[inline(never)]
fn store_path(buf: &[AtomicU8; DRIVER_PATH_MAX], len: &AtomicU8, s: &str) {
    let b = s.as_bytes();
    let n = b.len().min(DRIVER_PATH_MAX - 1);
    for i in 0..n { buf[i].store(b[i], Ordering::Relaxed); }
    len.store(n as u8, Ordering::Release);
}

#[inline(never)]
fn load_path(buf: &[AtomicU8; DRIVER_PATH_MAX], len: &AtomicU8, out: &mut [u8; DRIVER_PATH_MAX]) -> usize {
    let n = (len.load(Ordering::Acquire) as usize).min(DRIVER_PATH_MAX - 1);
    for i in 0..n { out[i] = buf[i].load(Ordering::Relaxed); }
    n
}

/// ¿Ya venció el plazo (con aritmética envolvente de ticks)?
#[inline(never)]
fn past_tick(now: u64, deadline: u64) -> bool {
    now.wrapping_sub(deadline) as i64 >= 0
}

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

/// [T-145] Único punto de spawn del driver: arranque inicial, reinicio tras
/// muerte, candidato de reemplazo y rollback A/B pasan todos por aquí
/// (concesiones + `MSG_HW_INFO` incluidos). `#[cold]`: caminos de arranque y
/// de supervisor, nunca del hot path de syscalls (presupuesto de pila T-244).
#[cold]
#[inline(never)]
fn spawn_driver(path: &str) -> Option<u64> {
    let hw = crate::drivers::net::e1000::hardware_info();
    if hw.mmio_phys == 0 { return None; }
    let mut cmdbuf = [0u8; 96];
    let n = write_name_cmdline(&mut cmdbuf, path);
    let cmdline = core::str::from_utf8(&cmdbuf[..n]).unwrap_or("");
    let pid = crate::elf::elf_load_from_path_and_create_args(path, "netdrv", cmdline)?;
    grant_to(pid, crate::process::types::DEV_KIND_MMIO, hw.mmio_phys as u64, MMIO_GRANT_LEN);
    if hw.irq != 0 {
        grant_to(pid, crate::process::types::DEV_KIND_IRQ, hw.irq as u64, 1);
    }
    send_hw_info(pid);
    Some(pid)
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
            // La delegación NO se activa al lanzar: se activa cuando el
            // driver avisa por SYS_NET_DRIVER_UP tras mapear el MMIO
            // (T-008 cierre). Hasta entonces el kernel atiende los doorbells
            // directamente y el supervisor vigila al proceso pendiente de
            // aviso igual que al activo.
            match spawn_driver(DRIVER_PATH) {
                Some(pid) => {
                    DRIVER_PID.store(pid, Ordering::Release);
                    store_path(&CUR_PATH, &CUR_PATH_LEN, DRIVER_PATH);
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
    // [T-145] Flip del reemplazo: el candidato avisó. Intercambio atómico del
    // pid activo (sin ventana sin driver), el viejo se retira y el nuevo
    // entra en gracia: si muere en ella, `replace_tick` vuelve a la ruta
    // anterior. Los doorbells que aún iban al viejo se purgan: el tail es
    // acumulativo y el flush del tick ya escribe los valores vigentes.
    if pid != 0 && REPLACE_STATE.load(Ordering::Acquire) == 1
        && pid == STAGED_PID.load(Ordering::Acquire) && STAGED_PID.load(Ordering::Acquire) != 0
    {
        let old = DRIVER_PID.load(Ordering::Acquire);
        OLD_PID.store(old, Ordering::Release);
        let mut pbuf = [0u8; DRIVER_PATH_MAX];
        let pn = load_path(&CUR_PATH, &CUR_PATH_LEN, &mut pbuf);
        if let Ok(cur) = core::str::from_utf8(&pbuf[..pn]) {
            let cur = alloc::string::String::from(cur);
            store_path(&PREV_PATH, &PREV_PATH_LEN, &cur);
        }
        let mut sbuf = [0u8; DRIVER_PATH_MAX];
        let sn = load_path(&STAGED_PATH, &STAGED_PATH_LEN, &mut sbuf);
        if let Ok(staged) = core::str::from_utf8(&sbuf[..sn]) {
            let staged = alloc::string::String::from(staged);
            store_path(&CUR_PATH, &CUR_PATH_LEN, &staged);
        }
        DRIVER_PID.store(pid, Ordering::Release);
        STAGED_PID.store(0, Ordering::Release);
        REPLACE_STATE.store(2, Ordering::Release);
        REPLACE_DEADLINE.store(crate::time::pit::ticks().wrapping_add(REPLACE_GRACE_TICKS), Ordering::Release);
        ACTIVE.store(1, Ordering::Release);
        RELAUNCH_ATTEMPTS.store(0, Ordering::Release);
        if old != 0 {
            crate::ipc::purge_types(old, (1u64 << MSG_TX_DOORBELL) | (1u64 << MSG_RX_DOORBELL));
            send_retire(old);
        }
        serial::write_str("[NET-PROXY] reemplazo: flip a pid ");
        serial::write_usize(pid as usize);
        serial::write_str(" (antes ");
        serial::write_usize(old as usize);
        serial::write_str("); viejo retirado, en gracia\n");
        return true;
    }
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
        // Relanzar la versión vigente (CUR_PATH: tras un reemplazo A/B es la
        // ruta nueva, no la de arranque). La pila kernel sigue viva; el NIC
        // queda donde lo dejó el driver y el kernel hace polling hasta que
        // el nuevo driver toma el control.
        let mut pbuf = [0u8; DRIVER_PATH_MAX];
        let pn = load_path(&CUR_PATH, &CUR_PATH_LEN, &mut pbuf);
        let cur_path = if pn > 0 {
            match core::str::from_utf8(&pbuf[..pn]) { Ok(t) => t, Err(_) => DRIVER_PATH }
        } else { DRIVER_PATH };
        match spawn_driver(cur_path) {
            Some(new_pid) => {
                DRIVER_PID.store(new_pid, Ordering::Release);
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

/// [T-145] Traspaso de estado al candidato: canal versionado con los tails
/// vigentes (lo demás —pila, anillos, conexiones— ya vive en el kernel). Se
/// envía justo tras `MSG_HW_INFO`; el candidato lo aplica antes de avisar y
/// así la prueba de salud incluye «tomó el estado» además de «mapeó».
#[inline(never)]
#[cold]
fn send_state(pid: u64) {
    let mut payload = [0u8; 40];
    payload[0] = MSG_STATE as u8;
    payload[1..5].copy_from_slice(&STATE_VERSION.to_le_bytes());
    payload[5..9].copy_from_slice(&PENDING_TDT.load(Ordering::Relaxed).to_le_bytes());
    payload[9..13].copy_from_slice(&PENDING_RDT.load(Ordering::Relaxed).to_le_bytes());
    crate::ipc::send(0, pid, MSG_STATE, &payload);
}

/// [T-145] Aviso de salida limpia al driver relevado.
#[inline(never)]
#[cold]
fn send_retire(pid: u64) {
    let mut payload = [0u8; 40];
    payload[0] = MSG_RETIRE as u8;
    crate::ipc::send(0, pid, MSG_RETIRE, &payload);
}

/// [T-145] SIGKILL kernel-side para un candidato abortado o un viejo que no
/// salió. `kill_matching` toma el cerrojo de la tabla y el tick corre en IRQ
/// (puede interrumpir a quien lo tiene): solo se dispara si está libre ahora
/// mismo; si no, el llamador lo reintenta al siguiente tick.
#[inline(never)]
fn kill_driver_pid(pid: u64) {
    if pid == 0 || !crate::process::process_table_try_acquire() { return; }
    let _ = crate::process::signals::kill_matching(
        pid as i64, crate::process::signals::SIGKILL as i32, 0);
}

/// [T-145] Arranca el reemplazo en caliente A/B: spawnea el candidato en
/// sombra, le concede el hardware y le entrega el estado; el vivo sigue
/// atendiendo hasta que el candidato avise (`driver_up` hace el flip). Sin
/// driver vivo que sustituir no hay reemplazo (el arranque ya lo cubre el
/// supervisor). Devuelve un errno negativo o 0 si el relevo arrancó.
#[inline(never)]
pub fn replace_driver(path: &str) -> i32 {
    if path.is_empty() || path.len() >= DRIVER_PATH_MAX || !path.starts_with('/') {
        return -22; // -EINVAL
    }
    if !is_active() { return -19; } // -ENODEV: nada que relevar
    // El plazo se guarda ANTES de publicar el estado 1: entre el CAS y el
    // guardado del pid candidato hay un spawn entero, y un tick que caiga
    // ahí vería estado 1 con staged 0; con el plazo ya fresco sabe que es
    // un arranque en curso y no un huérfano (visto en el TEST 5036: el
    // candidato /bin/true quedaba con replacing 0 pero staged colgado).
    REPLACE_DEADLINE.store(
        crate::time::pit::ticks().wrapping_add(REPLACE_STAGE_TICKS), Ordering::Release);
    if REPLACE_STATE.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return -16; // -EBUSY: ya hay un relevo en curso
    }
    match spawn_driver(path) {
        Some(pid) => {
            STAGED_PID.store(pid, Ordering::Release);
            store_path(&STAGED_PATH, &STAGED_PATH_LEN, path);
            send_state(pid);
            send_state(pid);
            serial::write_str("[NET-PROXY] reemplazo: candidato pid ");
            serial::write_usize(pid as usize);
            serial::write_str(" en preparación (el vivo sigue atendiendo)\n");
            0
        }
        None => {
            REPLACE_STATE.store(0, Ordering::Release);
            serial::write_str("[NET-PROXY] reemplazo: no se pudo cargar el candidato; el vivo sigue\n");
            -2 // -ENOENT
        }
    }
}

/// [T-145] Máquina del relevo en el tick del BSP: aborta candidatos que no
/// avisan (el vivo ni se entera), consuma el relevo tras la gracia retirando
/// al viejo, y si el nuevo muere en la gracia vuelve a la ruta anterior
/// (rollback A/B). Devuelve true si trató una muerte con rollback (el
/// `supervisor_recheck` no debe relanzar además este tick).
#[inline(never)]
fn replace_tick() -> bool {
    let state = REPLACE_STATE.load(Ordering::Acquire);
    if state == 0 { return false; }
    let now = crate::time::pit::ticks();
    if state == 1 {
        let staged = STAGED_PID.load(Ordering::Acquire);
        if staged == 0 {
            // Arranque en curso (el syscall aun no guardo el pid; el plazo
            // va fresco desde antes del CAS) o huerfano genuino: solo se
            // limpia con el plazo vencido. Sin esto, un tick en la ventana
            // del spawn reseteaba el estado y dejaba al candidato colgado.
            if past_tick(now, REPLACE_DEADLINE.load(Ordering::Relaxed)) {
                REPLACE_STATE.store(0, Ordering::Release);
            }
            return false;
        }
        let alive = match crate::process::process_alive_try(staged) {
            Some(a) => a,
            None => return false, // tabla ocupada: al siguiente tick
        };
        if !alive || past_tick(now, REPLACE_DEADLINE.load(Ordering::Relaxed)) {
            serial::write_str("[NET-PROXY] reemplazo abortado: el candidato pid ");
            serial::write_usize(staged as usize);
            serial::write_str(alive.then_some(" no avisó a tiempo\n").unwrap_or(" murió antes de avisar\n"));
            if alive { kill_driver_pid(staged); }
            STAGED_PID.store(0, Ordering::Release);
            REPLACE_STATE.store(0, Ordering::Release);
        }
        return false;
    }
    // state == 2 (gracia tras el flip)
    let pid = DRIVER_PID.load(Ordering::Acquire);
    let alive = match crate::process::process_alive_try(pid) {
        Some(a) => a,
        None => return false,
    };
    if !alive {
        // Rollback A/B: el nuevo falló en la gracia; vuelve la ruta anterior.
        // Las conexiones no se cortan: pila y anillos son del kernel.
        if !crate::process::process_table_try_acquire() { return false; }
        REPLACE_STATE.store(0, Ordering::Release);
        OLD_PID.store(0, Ordering::Release);
        ACTIVE.store(0, Ordering::Release);
        serial::write_str("[NET-PROXY] reemplazo falló en la gracia (pid ");
        serial::write_usize(pid as usize);
        serial::write_str("); rollback a la versión anterior...\n");
        let mut pbuf = [0u8; DRIVER_PATH_MAX];
        let pn = load_path(&PREV_PATH, &PREV_PATH_LEN, &mut pbuf);
        let prev_path = if pn > 0 {
            match core::str::from_utf8(&pbuf[..pn]) { Ok(t) => t, Err(_) => DRIVER_PATH }
        } else { DRIVER_PATH };
        let prev_owned = alloc::string::String::from(prev_path);
        match spawn_driver(&prev_owned) {
            Some(new_pid) => {
                DRIVER_PID.store(new_pid, Ordering::Release);
                store_path(&CUR_PATH, &CUR_PATH_LEN, &prev_owned);
                serial::write_str("[NET-PROXY] rollback: versión anterior lanzada, pid ");
                serial::write_usize(new_pid as usize);
                serial::write_str(" (esperando aviso)\n");
            }
            None => {
                DRIVER_PID.store(0, Ordering::Release);
                serial::write_str("[NET-PROXY] rollback: sin versión anterior cargable; polling kernel\n");
            }
        }
        return true;
    }
    if past_tick(now, REPLACE_DEADLINE.load(Ordering::Relaxed)) {
        // Gracia superada con el nuevo vivo: relevo consumado. El viejo ya
        // recibió MSG_RETIRE al flip; si sigue vivo, fuera.
        let old = OLD_PID.load(Ordering::Acquire);
        REPLACE_STATE.store(0, Ordering::Release);
        OLD_PID.store(0, Ordering::Release);
        if old != 0 && crate::process::process_alive_try(old) == Some(true) {
            kill_driver_pid(old);
        }
        serial::write_str("[NET-PROXY] reemplazo consumado: pid ");
        serial::write_usize(pid as usize);
        serial::write_str(" es el driver vigente\n");
    }
    false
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
    let mut pbuf = [0u8; DRIVER_PATH_MAX];
    let pn = load_path(&CUR_PATH, &CUR_PATH_LEN, &mut pbuf);
    let dpath = core::str::from_utf8(&pbuf[..pn]).unwrap_or("");
    alloc::format!(
        "state {}\npid {}\nrelaunch_attempts {}\ndoorbell_dropped {}\nreplacing {}\nstaged_pid {}\ndriver_path {}\n",
        state,
        pid,
        RELAUNCH_ATTEMPTS.load(Ordering::Relaxed),
        DOORBELL_DROPPED.load(Ordering::Relaxed),
        REPLACE_STATE.load(Ordering::Relaxed),
        STAGED_PID.load(Ordering::Relaxed),
        dpath
    )
}

/// Comprueba en el tick que el driver siguió vivo (supervisor leve).
#[inline(never)]
pub fn supervisor_tick() {
    // El flush va primero: acota la latencia del doorbell a ~1 tick aunque
    // el proceso driver no llegue a planificarse (ver flush_doorbells). La
    // máquina del reemplazo (T-145) va antes del recheck: si trató un
    // rollback, el recheck no debe relanzar además este tick.
    flush_doorbells();
    if !replace_tick() {
        supervisor_recheck();
    }
}
