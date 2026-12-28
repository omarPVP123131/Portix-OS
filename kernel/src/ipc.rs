use crate::arch::Spinlock;
use crate::drivers::serial;
use crate::process::{self, MAX_PROCS, ProcessState};
use core::sync::atomic::{AtomicU64, Ordering};

pub const IPC_DATA_SIZE: usize = 40;
pub const IPC_QUEUE_CAPACITY: usize = 16;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct IpcMessage {
    pub src_pid: u64,
    pub dst_pid: u64,
    pub msg_type: u64,
    pub data: [u8; IPC_DATA_SIZE],
}

/// Buzón de una ranura de la tabla de procesos. [T-175] `owner` es el pid al
/// que pertenece lo encolado: la ranura pasa de un proceso a otro y el buzón
/// no puede pasar con ella.
#[derive(Copy, Clone)]
struct PerProcQueue {
    msgs: [IpcMessage; IPC_QUEUE_CAPACITY],
    head: usize,
    tail: usize,
    count: usize,
    owner: u64,
}

const ZERO_MSG: IpcMessage = IpcMessage {
    src_pid: 0,
    dst_pid: 0,
    msg_type: 0,
    data: [0; IPC_DATA_SIZE],
};

const INIT_QUEUE: PerProcQueue = PerProcQueue {
    msgs: [ZERO_MSG; IPC_QUEUE_CAPACITY],
    head: 0,
    tail: 0,
    count: 0,
    owner: 0,
};

pub(crate) const MAX_IRQ: usize = 16;

struct IpcState {
    mailboxes: [PerProcQueue; MAX_PROCS],
}

/// [T-186, RFC-0025] Rutas de IRQ: pid destino por IRQ (0 = sin ruta, la lee el
/// driver del kernel). Se escriben con el cerrojo de la IPC (`register_irq`) y
/// se leen SIN él: antes vivían dentro de `IpcState` y `irq_routed` las leía
/// con `try_lock`; con el cerrojo ocupado (otra CPU en SYS_SEND) respondía
/// «sin ruta», el driver del kernel se quedaba el byte de la IRQ 1 o 12 y el
/// proceso de la ruta no recibía nada.
static IRQ_ROUTES: [AtomicU64; MAX_IRQ] = [const { AtomicU64::new(0) }; MAX_IRQ];
/// [T-186] Avisos aplazados: la interrupción sólo suma aquí (y marca su bit en
/// `PENDING_IRQS`); el aviso lo encola después `deliver_notifications`, desde el tick
/// (con `try_lock`, reintenta en el siguiente) o desde `recv` del proceso.
static NOTIFICATIONS_PENDING: [AtomicU64; MAX_IRQ] = [const { AtomicU64::new(0) }; MAX_IRQ];
static PENDING_IRQS: AtomicU64 = AtomicU64::new(0);

impl IpcState {
    const fn new() -> Self {
        IpcState {
            mailboxes: [INIT_QUEUE; MAX_PROCS],
        }
    }

    fn cleanup_process(&mut self, slot: usize) {
        if slot < MAX_PROCS {
            self.mailboxes[slot] = INIT_QUEUE;
        }
    }

    fn send(&mut self, src_pid: u64, dst_pid: u64, msg_type: u64, data: &[u8]) -> i64 {
        let dst_slot = match process::pid_to_slot(dst_pid) {
            Some(s) => s,
            None => {
                serial::write_str("[IPC] SEND: dst PID not found\n");
                return -3; // -ESRCH
            }
        };
        self.encolar(dst_slot, src_pid, dst_pid, msg_type, data)
    }

    /// Encola en el buzón de la ranura `dst_slot` (ya resuelta por quien llama).
    fn encolar(&mut self, dst_slot: usize, src_pid: u64, dst_pid: u64, msg_type: u64, data: &[u8]) -> i64 {
        let msg = &mut self.mailboxes[dst_slot];
        // [T-175] Lo que haya de otro pid (el proceso anterior de la ranura)
        // no es de este destino: se descarta antes de encolar.
        if msg.owner != dst_pid {
            *msg = INIT_QUEUE;
            msg.owner = dst_pid;
        }
        if msg.count >= IPC_QUEUE_CAPACITY {
            if serial::trace_enabled() { serial::write_str("[IPC] SEND: queue full\n"); }
            return -11; // -EAGAIN
        }

        let mut payload = [0u8; IPC_DATA_SIZE];
        let copy_len = data.len().min(IPC_DATA_SIZE);
        payload[..copy_len].copy_from_slice(&data[..copy_len]);

        msg.msgs[msg.tail] = IpcMessage {
            src_pid, dst_pid, msg_type, data: payload,
        };
        msg.tail = (msg.tail + 1) % IPC_QUEUE_CAPACITY;
        msg.count += 1;

        // [T-186] Una línea por mensaje sólo con la traza activa: se escribía
        // siempre, con el cerrojo de la IPC tomado.
        if serial::trace_enabled() {
            serial::write_str("[IPC] PID ");
            serial::write_usize(src_pid as usize);
            serial::write_str(" -> PID ");
            serial::write_usize(dst_pid as usize);
            serial::write_str(": msg type=");
            serial::write_usize(msg_type as usize);
            serial::write_str(" size=");
            serial::write_usize(copy_len);
            serial::write_str("\n");
        }

        0
    }

    fn recv(&mut self, pid: u64, buf: &mut [u8]) -> i64 {
        let slot = match process::pid_to_slot(pid) {
            Some(s) => s,
            None => return -1,
        };

        let msg = &mut self.mailboxes[slot];
        // [T-175] Un buzón que no es de este pid es del proceso anterior de la
        // ranura: para este proceso está vacío (y se vacía de verdad).
        if msg.owner != pid {
            *msg = INIT_QUEUE;
            msg.owner = pid;
            return 1;
        }
        if msg.count == 0 {
            return 1;
        }

        let ipc_msg = &msg.msgs[msg.head];
        let total_size = 8u64 + 8 + 8 + IPC_DATA_SIZE as u64;
        let copy_len = buf.len().min(total_size as usize);
        buf[..8].copy_from_slice(&ipc_msg.src_pid.to_le_bytes());
        if copy_len > 8 {
            buf[8..16].copy_from_slice(&ipc_msg.dst_pid.to_le_bytes());
        }
        if copy_len > 16 {
            buf[16..24].copy_from_slice(&ipc_msg.msg_type.to_le_bytes());
        }
        if copy_len > 24 {
            let data_copy = (copy_len - 24).min(IPC_DATA_SIZE);
            buf[24..24 + data_copy].copy_from_slice(&ipc_msg.data[..data_copy]);
        }

        msg.head = (msg.head + 1) % IPC_QUEUE_CAPACITY;
        msg.count -= 1;

        if serial::trace_enabled() {
            serial::write_str("[IPC] PID ");
            serial::write_usize(pid as usize);
            serial::write_str(" recv from PID ");
            serial::write_usize(ipc_msg.src_pid as usize);
            serial::write_str(" type=");
            serial::write_usize(ipc_msg.msg_type as usize);
            serial::write_str(" remaining=");
            serial::write_usize(msg.count);
            serial::write_str("\n");
        }

        0
    }
}

static IPC: Spinlock<IpcState> = Spinlock::new(IpcState::new());

fn slot_of_pid(pid: u64) -> Option<usize> {
    process::pid_to_slot(pid)
}

/// Autocomprobación de ida y vuelta del IPC **sin efectos secundarios**:
/// aparta el buzón del proceso indicado, envía un mensaje de prueba por el
/// camino real (`send` + `recv`), comprueba que vuelve el mismo y repone el
/// buzón apartado tal cual (mensajes incluidos).
///
/// [T-186, RFC-0025] Antes guardaba sólo cabeza, cola y contador y probaba
/// sobre el buzón en uso: con mensajes en cola `recv` devolvía el más antiguo
/// (no el de prueba) y la comprobación fallaba; con el buzón lleno `send` daba
/// -EAGAIN. Ahora la prueba corre sobre un buzón vacío del mismo dueño.
pub fn loopback_selftest(pid: u64) -> bool {
    let payload = [0x50u8, 0x49, 0x50, 0x43]; // "PIPC"
    let mut ok = false;
    {
        let mut ipc = IPC.lock();
        let slot = match process::pid_to_slot(pid) {
            Some(s) => s,
            None => return false,
        };
        let set_aside = ipc.mailboxes[slot];
        ipc.mailboxes[slot] = INIT_QUEUE;
        ipc.mailboxes[slot].owner = pid;

        let sent = ipc.send(pid, pid, 0xC0DE, &payload);
        if sent == 0 {
            let mut buf = [0u8; 64];
            let received = ipc.recv(pid, &mut buf);
            let kind = u64::from_le_bytes([buf[16], buf[17], buf[18], buf[19], buf[20], buf[21], buf[22], buf[23]]);
            ok = received == 0 && kind == 0xC0DE && buf[24..28] == payload
                && ipc.mailboxes[slot].count == 0;
        }

        // El buzón vuelve exactamente como estaba.
        ipc.mailboxes[slot] = set_aside;
    }
    ok
}

/// Estadísticas del subsistema de IPC (consultas sin efectos secundarios).
pub fn stats() -> (usize, usize, usize, u64) {
    let ipc = IPC.lock();
    let mut queued = 0usize;
    let mut busy = 0usize;
    for m in ipc.mailboxes.iter() {
        queued += m.count as usize;
        if m.count > 0 {
            busy += 1;
        }
    }
    let routes = IRQ_ROUTES.iter().filter(|r| r.load(Ordering::Acquire) != 0).count();
    (ipc.mailboxes.len(), queued, busy, routes as u64)
}

pub fn init() {
    serial::write_str("[IPC] system initialized (max ");
    serial::write_usize(MAX_PROCS);
    serial::write_str(" mailboxes, ");
    serial::write_usize(IPC_QUEUE_CAPACITY);
    serial::write_str(" msgs/queue)\n");
}

/// Vacía el buzón de la ranura de un proceso que acaba de morir.
///
/// [T-175, RFC-0025] Espera el cerrojo con `lock()`. Antes usaba `try_lock` y,
/// si estaba ocupado, se saltaba el vaciado («lock busy, skipping»): el buzón,
/// indexado por ranura, pasaba entero al proceso siguiente, también de otro
/// uid. Esperar es seguro: las syscalls (`send`, `recv`, `register_irq`)
/// corren con el cerrojo grande, igual que `process_exit` (nunca a la vez que
/// esto); la autocomprobación lo tiene lo que dura un mensaje de ida y vuelta;
/// y quien llama aquí ya soltó la tabla de procesos (el orden es IPC -> tabla,
/// así que no hay ciclo). [T-186] Las IRQ ya no lo toman nunca (rutas
/// atómicas y aviso aplazado); el tick que entrega los avisos usa `try_lock`.
/// Además el buzón lleva su dueño (`send` y `recv` descartan lo de otro pid),
/// así que ningún proceso lee lo del anterior de su ranura.
pub fn cleanup_process(slot: usize) {
    IPC.lock().cleanup_process(slot);
}


/// [T-008] Descarta los mensajes encolados para `pid` cuyo `msg_type` esté
/// en `type_mask` (bit t = tipo t), conservando el resto y su orden. La usa
/// el flush de doorbells del proxy: el kernel ya escribió el tail vigente,
/// así que los doorbells encolados al driver son valores viejos que, al
/// ejecutarlos, harían retroceder el registro. `try_lock`: desde el tick no
/// se puede esperar (si la IPC está ocupada —también por el código
/// interrumpido en esta CPU— se omite; la re-aseguración periódica del
/// flush cubre ese caso). Compactación en el sitio (`w <= i` siempre), sin
/// array grande en pila: corre en contexto de tick.
#[inline(never)]
pub fn purge_types(pid: u64, type_mask: u64) {
    // Sin `pid_to_slot`: aquello toma PROCESS_TABLE.lock() bloqueante y
    // esto corre en el tick IRQ — si el contexto interrumpido en esta CPU
    // tiene la tabla, giraríamos para siempre dentro de la IRQ (visto en
    // QEMU: BSP clavado en purge_types, AP girando en el BKL). El buzón ya
    // lleva su dueño: basta escanear por `owner` bajo el try_lock de la IPC.
    let Some(mut g) = IPC.try_lock() else { return; };
    let Some(q) = g.mailboxes.iter_mut().find(|q| q.owner == pid) else { return; };
    let mut w = 0usize;
    for i in 0..q.count {
        let m = q.msgs[(q.head + i) % IPC_QUEUE_CAPACITY];
        if m.msg_type < 64 && (type_mask >> m.msg_type) & 1 == 1 { continue; }
        q.msgs[w] = m;
        w += 1;
    }
    q.head = 0;
    q.tail = w;
    q.count = w;
}

pub fn send(src_pid: u64, dst_pid: u64, msg_type: u64, data: &[u8]) -> i64 {
    let res = IPC.lock().send(src_pid, dst_pid, msg_type, data);
    // Wake destination outside IPC lock to avoid deadlock with process lock.
    // Se despierta/toca aunque el encolado haya fallado (buzón lleno): el
    // destino debe drenar la cola; si no se le avisa, el último mensaje
    // antes de un idle puede quedarse sin atender para siempre (con el
    // buzón lleno ni siquiera había flip a Ready).
    let mut nudge_cpu = process::types::NO_CPU;
    if let Some(proc) = process::process_by_pid(dst_pid) {
        if proc.state == ProcessState::Blocked {
            proc.state = ProcessState::Ready;
            proc.sleep_until = 0;
            nudge_cpu = proc.en_cpu;
            if res == 0 && serial::trace_enabled() {
                serial::write_str("[IPC] wake PID ");
                serial::write_usize(dst_pid as usize);
                serial::write_str("\n");
            }
        }
    }
    // [T-008] El proceso despertado puede tener asignado un AP dormido en
    // `wait_hlt_preemptible`: no tiene tick propio que lo barra y el pick
    // del BSP lo salta por `en_cpu` ajeno, así que sin esta IPI quedaba
    // Ready sin ejecutarse hasta que el AP despertara por otra cosa (así
    // se quedaba el netdrv tras una transferencia: doorbells encolados y
    // nadie atendiendo; el ping pelado agotaba los 3 seqs). Con en_cpu
    // válido se le toca el timbre a esa CPU, como en set_ready/delivery.
    if nudge_cpu != process::types::NO_CPU {
        let _ = crate::arch::smp::notify_reschedule(nudge_cpu);
    }
    res
}

/// [T-186] Antes de mirar el buzón se encolan los avisos de IRQ pendientes:
/// un `recv` sin espera ve el aviso aunque el tick aún no lo haya entregado.
pub fn recv(pid: u64, buf: &mut [u8]) -> i64 {
    deliver_notifications(true);
    IPC.lock().recv(pid, buf)
}

/// [T-186, RFC-0025] Encola los avisos de IRQ aplazados en el buzón de su
/// ruta y despierta al receptor si estaba bloqueado. `wait` = contexto de
/// proceso (`recv`): toma los cerrojos con `lock()` en el orden IPC -> tabla.
/// Desde el tick (`wait` = false) sólo con `try_lock`: si la IPC o la tabla
/// están ocupadas —también por el código interrumpido en esta CPU— no se toca
/// nada y el siguiente tick reintenta (como los despertares de T-049).
/// Un aviso cuyo destino ya no existe, o que no cabe en el buzón (16
/// mensajes), se pierde y se cuenta en `notices_lost` de /proc/ipc.
fn deliver_notifications(wait: bool) {
    if PENDING_IRQS.load(Ordering::Acquire) == 0 { return; }
    let mut ipc = if wait { IPC.lock() } else {
        match IPC.try_lock() { Some(g) => g, None => { NOTIFICATION_RETRIES.fetch_add(1, Ordering::Relaxed); return; } }
    };
    let table = if wait { process::PROCESS_TABLE.lock() } else {
        match process::PROCESS_TABLE.try_lock() { Some(g) => g, None => { NOTIFICATION_RETRIES.fetch_add(1, Ordering::Relaxed); return; } }
    };
    let mascara = PENDING_IRQS.swap(0, Ordering::AcqRel);
    for irq in 0..MAX_IRQ {
        if mascara & (1 << irq) == 0 { continue; }
        let n = NOTIFICATIONS_PENDING[irq].swap(0, Ordering::AcqRel);
        if n == 0 { continue; }
        let dst = IRQ_ROUTES[irq].load(Ordering::Acquire);
        let mut dest = None;
        if dst != 0 {
            for (i, p) in table.processes.iter().enumerate() {
                let pp = p.as_ptr() as *mut process::Process;
                unsafe {
                    if (*pp).pid == dst && (*pp).state != ProcessState::Dead { dest = Some((i, pp)); break; }
                }
            }
        }
        let Some((slot, pp)) = dest else {
            NOTIFICATIONS_LOST.fetch_add(n, Ordering::Relaxed);
            continue;
        };
        let data = [irq as u8; IPC_DATA_SIZE];
        let mut posted = 0u64;
        while posted < n && ipc.encolar(slot, 0, dst, 0xFF, &data) == 0 { posted += 1; }
        NOTIFICATIONS_DELIVERED.fetch_add(posted, Ordering::Relaxed);
        if posted < n { NOTIFICATIONS_LOST.fetch_add(n - posted, Ordering::Relaxed); }
        if posted > 0 {
            unsafe {
                if (*pp).state == ProcessState::Blocked {
                    (*pp).state = ProcessState::Ready;
                    (*pp).sleep_until = 0;
                }
            }
        }
    }
}

/// [T-186] Lo llama el tick del planificador en cada CPU.
pub fn deliver_notifications_from_tick() { deliver_notifications(false); }

pub fn register_irq(irq: usize, pid: u64) -> i64 {
    if irq >= MAX_IRQ {
        serial::write_str("[IPC] REG_IRQ: invalid IRQ ");
        serial::write_usize(irq);
        serial::write_str("\n");
        return -22; // -EINVAL
    }
    // [T-175] pid 0 quita la ruta: el driver del kernel vuelve a leer el
    // dispositivo. Antes quedaba `Some(0)` y la IRQ seguia desviada (a nadie)
    // sin forma de devolverla. [T-186] Los avisos aún sin entregar eran de la
    // ruta anterior: se descartan (y se cuentan como perdidos).
    {
        let _g = IPC.lock();
        IRQ_ROUTES[irq].store(pid, Ordering::Release);
        let old = NOTIFICATIONS_PENDING[irq].swap(0, Ordering::AcqRel);
        NOTIFICATIONS_LOST.fetch_add(old, Ordering::Relaxed);
    }
    serial::write_str("[IPC] IRQ");
    serial::write_usize(irq);
    if pid == 0 {
        serial::write_str(" -> kernel (ruta quitada)\n");
    } else {
        serial::write_str(" -> PID ");
        serial::write_usize(pid as usize);
        serial::write_str("\n");
    }
    0
}

/// Aviso de una IRQ con ruta, desde la interrupción. [T-186, RFC-0025] No
/// toma ningún cerrojo ni escribe en la serie: suma el aviso a los pendientes
/// de esa IRQ y lo encola después `deliver_notifications` (tick o `recv`). Antes
/// tomaba el cerrojo de la IPC y, vía `pid_to_slot`, la tabla de procesos con
/// `lock()`: si la CPU interrumpida tenía cualquiera de los dos, giraba para
/// siempre con IF=0. Tampoco despertaba a un receptor bloqueado en SYS_RECV.
pub fn notify_irq(irq: usize) {
    if irq >= MAX_IRQ { return; }
    let _mark = crate::arch::spinlock::enter_irq_notification();
    if IRQ_ROUTES[irq].load(Ordering::Acquire) == 0 { return; }
    IRQ_NOTIFICATIONS.fetch_add(1, Ordering::Relaxed);
    NOTIFICATIONS_PENDING[irq].fetch_add(1, Ordering::AcqRel);
    PENDING_IRQS.fetch_or(1 << irq, Ordering::AcqRel);
}

/// ¿Tiene ruta la IRQ? Lectura atómica, sin el cerrojo de la IPC (T-186).
pub fn irq_routed(irq: u64) -> u8 {
    let _mark = crate::arch::spinlock::enter_irq_notification();
    if (irq as usize) < MAX_IRQ && IRQ_ROUTES[irq as usize].load(Ordering::Acquire) != 0 { 1 } else { 0 }
}

/// [T-186] Avisos de IRQ con ruta: vistos en la interrupción, entregados a un
/// buzón y perdidos (buzón lleno, destino muerto o ruta quitada).
static IRQ_NOTIFICATIONS: AtomicU64 = AtomicU64::new(0);
static NOTIFICATIONS_DELIVERED: AtomicU64 = AtomicU64::new(0);
static NOTIFICATIONS_LOST: AtomicU64 = AtomicU64::new(0);
/// Entregas que el tick aplazó porque la IPC o la tabla estaban ocupadas.
static NOTIFICATION_RETRIES: AtomicU64 = AtomicU64::new(0);

/// [T-186] Gancho de prueba (root escribe «irq1_with_lock» en /proc/ipc,
/// TEST 4983): con el cerrojo de la IPC tomado en ESTA CPU, mete un byte en el
/// i8042 (0xD2 + 0xAA) y no suelta el cerrojo hasta que otra CPU ha atendido la
/// IRQ 1 (su contador sube) o pasan 20 ticks. Debe llamarse fuera de la CPU 0,
/// que es la que recibe la IRQ 1 del 8259: si no, -EAGAIN. La syscall corre con
/// IF=0, así que ninguna IRQ entra en esta CPU mientras tanto. Devuelve 0 si la
/// IRQ llegó con el cerrojo ocupado y -ETIME (-62) si no llegó.
pub fn irq1_test_with_lock() -> i64 {
    if crate::arch::percpu::current_index() == 0 || crate::arch::smp::smp_online_count() < 2 {
        return -11; // -EAGAIN
    }
    let _g = IPC.lock();
    let before = crate::process::cpu_stats::irq_counter(1);
    unsafe {
        for _ in 0..100_000 { // el i8042 acepta la orden con el buffer de entrada vacío
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack, nomem));
            if st & 2 == 0 { break; }
        }
        core::arch::asm!("out dx, al", in("dx") 0x64u16, in("al") 0xD2u8, options(nostack, nomem));
        for _ in 0..100_000 {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack, nomem));
            if st & 2 == 0 { break; }
        }
        core::arch::asm!("out dx, al", in("dx") 0x60u16, in("al") 0xAAu8, options(nostack, nomem));
    }
    let t0 = crate::time::pit::ticks();
    let mut rounds = 0u64;
    while crate::process::cpu_stats::irq_counter(1) == before {
        core::hint::spin_loop();
        rounds += 1;
        if crate::time::pit::ticks().wrapping_sub(t0) > 20 || rounds > 400_000_000 { return -62; }
    }
    // Un margen para que el manejador de la otra CPU termine con el cerrojo aún tomado.
    let t1 = crate::time::pit::ticks();
    while crate::time::pit::ticks().wrapping_sub(t1) < 1 && rounds < 400_000_000 { core::hint::spin_loop(); rounds += 1; }
    0
}

/// [T-191] Gancho de prueba (root escribe «irq1_with_table» en /proc/ipc,
/// TEST 4986): como `irq1_test_with_lock`, pero con la TABLA DE PROCESOS
/// tomada en esta CPU y una tecla Intro (0x1C) en el i8042, sin ruta: no la
/// suelta hasta que el manejador de la IRQ 1 de la otra CPU ha TERMINADO
/// (`IRQ1_COMPLETED` sube) o pasan ~200 ms de TSC (si la CPU 0 gira dentro
/// de la IRQ, el tick no avanza). Fuera de la CPU 0 (si no, -EAGAIN). 0 si la
/// IRQ terminó con la tabla ocupada; -ETIME (-62) si no.
pub fn irq1_test_with_table() -> i64 {
    use crate::arch::isr_handlers::IRQ1_COMPLETED;
    if crate::arch::percpu::current_index() == 0 || crate::arch::smp::smp_online_count() < 2 {
        return -11; // -EAGAIN
    }
    let _table = process::PROCESS_TABLE.lock();
    let before = IRQ1_COMPLETED.load(Ordering::Acquire);
    unsafe {
        for _ in 0..100_000 {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack, nomem));
            if st & 2 == 0 { break; }
        }
        core::arch::asm!("out dx, al", in("dx") 0x64u16, in("al") 0xD2u8, options(nostack, nomem));
        for _ in 0..100_000 {
            let st: u8;
            core::arch::asm!("in al, dx", out("al") st, in("dx") 0x64u16, options(nostack, nomem));
            if st & 2 == 0 { break; }
        }
        core::arch::asm!("out dx, al", in("dx") 0x60u16, in("al") 0x1Cu8, options(nostack, nomem));
    }
    let hz = crate::time::pit::tsc_hz_cacheado();
    let limit = if hz != 0 { hz / 5 } else { u64::MAX };
    let t0 = unsafe { core::arch::x86_64::_rdtsc() };
    let k0 = crate::time::pit::ticks();
    let mut rounds = 0u64;
    while IRQ1_COMPLETED.load(Ordering::Acquire) == before {
        core::hint::spin_loop();
        rounds += 1;
        let dt = unsafe { core::arch::x86_64::_rdtsc() }.wrapping_sub(t0);
        if dt > limit || crate::time::pit::ticks().wrapping_sub(k0) > 20 || rounds > 400_000_000 {
            return -62;
        }
    }
    0
}

/// `/proc/ipc`: estado del IPC nativo y de los avisos de IRQ.
pub fn report() -> alloc::string::String {
    use core::fmt::Write;
    let mut out = alloc::string::String::new();
    let (mailboxes, queued, used_slots, routes) = stats();
    let _ = writeln!(out, "buzones {}", mailboxes);
    let _ = writeln!(out, "messages_en_queue {}", queued);
    let _ = writeln!(out, "mailboxes_with_messages {}", used_slots);
    let _ = writeln!(out, "paths_irq {}", routes);
    for (n, r) in IRQ_ROUTES.iter().enumerate() {
        let pid = r.load(Ordering::Acquire);
        if pid != 0 { let _ = writeln!(out, "path_irq {} pid {}", n, pid); }
    }
    let _ = writeln!(out, "notices_irq {}", IRQ_NOTIFICATIONS.load(Ordering::Relaxed));
    let _ = writeln!(out, "notices_delivered {}", NOTIFICATIONS_DELIVERED.load(Ordering::Relaxed));
    let _ = writeln!(out, "notices_lost {}", NOTIFICATIONS_LOST.load(Ordering::Relaxed));
    let pending: u64 = NOTIFICATIONS_PENDING.iter().map(|a| a.load(Ordering::Relaxed)).sum();
    let _ = writeln!(out, "notices_pending {}", pending);
    let _ = writeln!(out, "notices_reintentos_of_tick {}", NOTIFICATION_RETRIES.load(Ordering::Relaxed));
    let _ = writeln!(out, "locks_with_wait_notice_irq {}",
        crate::arch::spinlock::ACQUIRES_WAITING_IN_IRQ_NOTIFICATION.load(Ordering::Relaxed));
    let _ = writeln!(out, "wakeups_keyboard_deferred {}",
        crate::arch::isr_handlers::DEFERRED_STDIN_WAKEUPS.load(Ordering::Relaxed));
    out
}

#[no_mangle]
pub extern "C" fn ipc_notify_irq_handler(irq: u64) {
    // [2.2.0] Las IRQ 1 y 12 ya se contaron en `is_irq_routed`, que su stub
    // llama antes; la 14 y la 15 sólo pasan por aquí.
    if irq == 14 || irq == 15 { crate::process::cpu_stats::irq(irq); }
    notify_irq(irq as usize);
}

#[no_mangle]
pub extern "C" fn is_irq_routed(irq: u64) -> u8 {
    crate::process::cpu_stats::irq(irq); // [2.2.0] lo llaman los stubs de las IRQ 1 y 12
    irq_routed(irq)
}
