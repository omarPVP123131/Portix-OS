//! [T-005] Futex real: colas de espera por (espacio de direcciones, dirección).
//!
//! Antes `FUTEX_WAIT` cedía el procesador una vez y devolvía 0 (un despertar
//! espurio permanente) y `FUTEX_WAKE` devolvía 0 sin despertar a nadie. Con
//! hilos de verdad eso es un bucle de espera activa en el mejor caso y un
//! interbloqueo en el peor (`pthread_join` espera a que el núcleo despierte el
//! futex de `tid` al morir el hilo).
//!
//! Modelo: tabla fija de esperadores `(pid, cr3, uaddr, bitset, despertado,
//! plazo)`. `WAIT` compara el valor, se inscribe y se bloquea con reinicio
//! transparente de la syscall; al volver a entrar, si su entrada está marcada
//! `woken` devuelve 0; si no, decide entre `EINTR` (señal), `ETIMEDOUT`
//! (plazo) o volver a dormir. `WAKE` marca hasta `n` entradas de la misma
//! clave y las pone `Ready`. Clave = `(cr3, uaddr)`: los hilos de un proceso
//! comparten CR3, así que comparten futexes; procesos distintos con la misma
//! dirección virtual no se ven (futexes privados, que es lo que usan musl y
//! glibc para hilos).
//!
//! [2.2.0] Futex compartidos entre procesos, como `get_futex_key` de Linux:
//! sin FUTEX_PRIVATE_FLAG, una palabra en una página compartida (`MAP_SHARED`
//! anónimo o memfd) se identifica por su dirección FÍSICA, así que procesos
//! distintos (o la misma página mapeada en dos direcciones) esperan y
//! despiertan en el mismo futex. En memoria privada la clave sigue siendo
//! `(cr3, uaddr)`, también sin la marca, igual que en Linux.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
// Documentado en T-224.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::arch::Spinlock;
use crate::process::{self, ProcessState};

pub const MAX_ESPERADORES: usize = 128;

/// [2.2.0] Espacio de claves físicas. Ningún CR3 vale esto (está alineado a
/// página), así que una clave física nunca coincide con una privada.
pub const PHYSICAL_KEY: u64 = u64::MAX;

/// [2.2.0] Clave del futex en `uaddr` (como `get_futex_key`). Con `privado`
/// (FUTEX_PRIVATE_FLAG) o en memoria privada: `(cr3, uaddr)`. Sin la marca y
/// en una página compartida: `(PHYSICAL_KEY, dirección física)`.
pub fn key(cr3: u64, uaddr: usize, private: bool) -> (u64, usize) {
    if !private {
        if let Some((physical, flags)) = crate::mem::paging::translate(cr3, uaddr) {
            if flags & crate::mem::paging::SHARED_FLAG != 0
                || crate::mem::shared_pages::contains(physical & !0xFFF) {
                return (PHYSICAL_KEY, physical);
            }
        }
    }
    (cr3, uaddr)
}

#[derive(Clone, Copy)]
pub struct Esperador {
    pub pid: u64,
    pub cr3: u64,
    pub uaddr: usize,
    pub bitset: u32,
    pub woken: bool,
    /// tick absoluto del PIT en que vence, 0 = sin plazo
    pub deadline: u64,
    /// [MILESTONE2] tick en que se inscribió (vigilante de esperas sin plazo)
    pub since: u64,
    /// [2.2.0] posición en el vector de `futex_waitv` (0 en `FUTEX_WAIT`):
    /// un mismo proceso puede tener varias entradas, una por futex vigilado.
    pub index: u8,
}

const EMPTY: Esperador = Esperador { pid: 0, cr3: 0, uaddr: 0, bitset: 0, woken: false, deadline: 0, since: 0, index: 0 };

/// Vacía todas las entradas de `pid` (una en `FUTEX_WAIT`, varias en
/// `futex_waitv`) y devuelve si alguna había sido despertada.
fn clear_pid(table: &mut [Esperador; MAX_ESPERADORES], pid: u64) -> bool {
    let mut d = false;
    if pid == 0 { return false; }
    for e in table.iter_mut() {
        if e.pid == pid { d |= e.woken; *e = EMPTY; }
    }
    d
}

static TABLE: Spinlock<[Esperador; MAX_ESPERADORES]> = Spinlock::new([EMPTY; MAX_ESPERADORES]);

/// Estadísticas verificables desde fuera (`[FUTEX] ...` en la serie).
static WAKEUPS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
static BLOCKS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

// [T-287] Telemetría del despertar: qué camino tomó cada WAKE. Se publica en
// /proc/smp (`futex_wakes:`) y la sonda del hilo lee los deltas. Sin trazas de
// serie: no cambia el camino que se mide.
/// `set_ready` pasó un esperador de Blocked (o Ready) a Ready.
pub static WAKES_FLIPPED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// El objetivo del WAKE seguía `Running` (espera dentro del núcleo en su bucle
/// `hlt`): nadie lo marca Ready y sólo una IPI o el próximo tick lo saca.
pub static WAKES_RUNNING: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
// [T-287] Sonda del pick de salida y del volteo: quien eligio el primer pick
// del exit, a quien salto y por que; y el pid del ultimo proceso volteado por
// un WAKE (para cruzar: pick_pid == flip_pid => el pick SI tomo al despertado).
pub static EXIT_PICK_LAST_PID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static EXIT_SKIP_PID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static EXIT_SKIP_WHY: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static EXIT_SKIP_N: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static PICK_RECORD_SKIP: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub static LAST_FLIP_PID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static FUTEX_PARKS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [T-287] Campana al BSP: intentos, volteos a procesos que sólo el BSP puede
/// tomar, y recepción/ramas de la IPI en el destino (lo publica /proc/smp).
pub static BELL_TRY: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static BSP_ONLY_FLIPS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [T-287] Entrega directa: el pick de salida pone aquí el pid del último
/// volteo (el hijo que sale despertó a su joined) y `pick_next_ready` lo
/// intenta primero, antes del orden de ranura; un durmiente periódico de
/// ranura baja le ganaba la carrera y el despertado esperaba un tick entero.
pub static PICK_PREFER_PID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Veces que la entrega directa tomó al preferido.
pub static HANDOFF_TAKEN: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// IPIs de replanificar enviados desde `set_ready` a otra CPU.
pub static WAKES_NOTIFIED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// Esperas de futex que no encontraron a nadie a quien conmutar y entraron al
/// bucle `hlt` del núcleo (el que sólo se revisa en cada IRQ0 o IPI).
pub static KERNEL_LOOP_WAITS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// Salidas de proceso cuyo primer `pick_next_ready` no encontró a nadie listo.
pub static EXIT_PICK_NULL: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

pub fn stats() -> (usize, usize) {
    (BLOCKS.load(core::sync::atomic::Ordering::Relaxed), WAKEUPS.load(core::sync::atomic::Ordering::Relaxed))
}

/// [T-287] WAKEs y bloqueos totales, para `/proc/smp` (`futex_wakes:`).
pub fn wakeups() -> usize { WAKEUPS.load(core::sync::atomic::Ordering::Relaxed) }
pub fn blocks() -> usize { BLOCKS.load(core::sync::atomic::Ordering::Relaxed) }

fn find(table: &[Esperador; MAX_ESPERADORES], pid: u64) -> Option<usize> {
    table.iter().position(|e| e.pid == pid && pid != 0)
}

/// Resultado de un intento de espera.
pub enum Wait {
    /// Devolver este valor al usuario sin bloquear.
    Immediate(i64),
    /// Bloquear al proceso actual (ya inscrito) hasta `plazo` (0 = sin plazo).
    Block { deadline: u64 },
}

/// [MILESTONE2] Relee la palabra del futex con la tabla ya bloqueada. Sólo se toca
/// memoria de usuario si el espacio de direcciones de `cr3` es el que está
/// activo en esta CPU (que es el caso normal: la syscall corre en el contexto
/// del proceso que llama). Si no lo es, no se inventa un veredicto: se devuelve
/// `None` y vale la lectura previa del llamador.
fn reread_word(cr3: u64, uaddr: usize) -> Option<u32> {
    if crate::mem::paging::read_cr3() != cr3 { return None; }
    let mut v = [0u8; 4];
    crate::mem::paging::copy_from_user(&mut v, uaddr, 4).ok().map(|_| u32::from_ne_bytes(v))
}

/// Primera fase de `FUTEX_WAIT`: inscribe (o resuelve) al proceso actual.
/// `current_value` es lo que hay en `*uaddr` ahora mismo (lo lee el llamador
/// con `copy_from_user`). `(cr3, uaddr)` sirve para releer la palabra; la
/// entrada se inscribe con `clave` (ver [`clave`]).
pub fn prepare_wait(pid: u64, cr3: u64, uaddr: usize, key: (u64, usize), val: u32, current_value: u32, bitset: u32,
                       deadline: u64, has_signal: bool, now: u64) -> Wait {
    let mut table = TABLE.lock_irqsave();
    if let Some(i) = find(&table, pid) {
        // Reentrada tras un despertar: ¿fue un WAKE de verdad?
        let e = table[i];
        if e.woken {
            table[i] = EMPTY;
            return Wait::Immediate(0);
        }
        if has_signal {
            table[i] = EMPTY;
            return Wait::Immediate(-4); // -EINTR
        }
        if e.deadline != 0 && now >= e.deadline {
            table[i] = EMPTY;
            return Wait::Immediate(-110); // -ETIMEDOUT
        }
        // Despertar espurio (tick del temporizador): si el valor cambió ya no
        // tiene sentido seguir durmiendo (EAGAIN hace que la libc lo relea).
        if current_value != val {
            table[i] = EMPTY;
            return Wait::Immediate(-11); // -EAGAIN
        }
        return Wait::Block { deadline: e.deadline };
    }
    // [MILESTONE2] Relectura BAJO EL CERROJO. La primera lectura la hizo el llamador
    // con `copy_from_user` antes de entrar aquí, y entre esa lectura y el
    // registro en la tabla cabía un `FUTEX_WAKE`: quien despertaba no veía
    // ninguna entrada, devolvía 0 (nadie a quien despertar) y el que iba a
    // dormir se inscribía justo después y dormía para siempre. Es el despertar
    // perdido clásico, y aquí se cierra igual que en el núcleo de Linux: el
    // valor se comprueba de nuevo con el cerrojo de la tabla tomado.
    if let Some(actual2) = reread_word(cr3, uaddr) {
        if actual2 != val {
            return Wait::Immediate(-11); // -EAGAIN
        }
    }
    if deadline != 0 && now >= deadline {
        return Wait::Immediate(-110);
    }
    // [T-190] Con una señal que interrumpe no se duerme (como Linux, que mira
    // `signal_pending` antes de dormir): es el caso del esperador al que una señal
    // despertó y vació su entrada, que repite la llamada antes de que se le
    // entregue la señal; sin esto se reinscribía y volvía a dormir con SIGKILL
    // pendiente.
    if has_signal {
        return Wait::Immediate(-4); // -EINTR
    }
    match table.iter().position(|e| e.pid == 0) {
        Some(i) => {
            table[i] = Esperador { pid, cr3: key.0, uaddr: key.1, bitset, woken: false, deadline, since: now, index: 0 };
            BLOCKS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            Wait::Block { deadline }
        }
        None => Wait::Immediate(-11), // tabla llena: que la libc reintente
    }
}

/// `true` si la entrada del proceso ya fue despertada por un WAKE (se usa
/// en el bucle de espera en núcleo cuando no hay otro proceso listo).
pub fn was_woken(pid: u64) -> bool {
    let table = TABLE.lock_irqsave();
    match find(&table, pid) {
        Some(i) => table[i].woken,
        None => true,
    }
}

/// [T-018] ¿Tiene `pid` una inscripción viva (reentrada tras dormir)?
pub fn is_enrolled(pid: u64) -> bool {
    let table = TABLE.lock_irqsave();
    find(&table, pid).is_some()
}

/// Retira la inscripción del proceso (salida, señal fatal) devolviendo si
/// había sido despertado.
pub fn withdraw(pid: u64) -> bool {
    let mut table = TABLE.lock_irqsave();
    clear_pid(&mut table, pid)
}

/// [2.2.0] Primera fase de `futex_waitv`: con la tabla bloqueada, resuelve la
/// reentrada (tras dormir) o inscribe una entrada por cada `(uaddr, val)` de
/// `watched`. Igual que en Linux: si alguna palabra ya no vale lo esperado,
/// -EAGAIN sin dormir; si una entrada fue despertada, se devuelve su índice.
pub fn prepare_wait_v(pid: u64, cr3: u64, watched: &[(usize, u32, (u64, usize))], deadline: u64,
                         has_signal: bool, now: u64) -> Wait {
    let mut table = TABLE.lock_irqsave();
    if let Some(i) = find(&table, pid) {
        // Reentrada (SYSCALL_RESTART tras conmutar): ¿qué la sacó?
        if let Some(e) = table.iter().find(|e| e.pid == pid && e.woken) {
            let idx = e.index as i64;
            clear_pid(&mut table, pid);
            return Wait::Immediate(idx);
        }
        let deadline_e = table[i].deadline;
        if has_signal { clear_pid(&mut table, pid); return Wait::Immediate(-4); }
        if deadline_e != 0 && now >= deadline_e { clear_pid(&mut table, pid); return Wait::Immediate(-110); }
        for &(uaddr, val, _) in watched {
            if reread_word(cr3, uaddr).map_or(false, |v| v != val) {
                clear_pid(&mut table, pid);
                return Wait::Immediate(-11);
            }
        }
        return Wait::Block { deadline: deadline_e };
    }
    for &(uaddr, val, _) in watched {
        if reread_word(cr3, uaddr).map_or(false, |v| v != val) {
            return Wait::Immediate(-11); // -EAGAIN
        }
    }
    if deadline != 0 && now >= deadline {
        return Wait::Immediate(-110); // -ETIMEDOUT
    }
    if has_signal {
        return Wait::Immediate(-4); // [T-190] -EINTR, como en `prepare_wait`
    }
    if table.iter().filter(|e| e.pid == 0).count() < watched.len() {
        return Wait::Immediate(-11); // tabla llena: que se reintente
    }
    for (k, &(_, _, (kc, ku))) in watched.iter().enumerate() {
        if let Some(i) = table.iter().position(|e| e.pid == 0) {
            table[i] = Esperador { pid, cr3: kc, uaddr: ku, bitset: !0, woken: false, deadline, since: now, index: k as u8 };
        }
    }
    BLOCKS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    Wait::Block { deadline }
}

/// [2.2.0] `futex_waitv`: índice de la entrada de `pid` despertada por un
/// WAKE, si la hay; `Some(0)` si ya no queda ninguna (la retiró otro camino,
/// como hace `was_woken`).
pub fn woken_v(pid: u64) -> Option<i64> {
    let table = TABLE.lock_irqsave();
    if find(&table, pid).is_none() { return Some(0); }
    table.iter().find(|e| e.pid == pid && e.woken).map(|e| e.index as i64)
}

/// `FUTEX_WAKE`/`FUTEX_WAKE_BITSET`: despierta hasta `n` esperadores de la
/// clave `(cr3, uaddr)` (la de [`clave`]) cuyo bitset intersecte con `mascara`. Devuelve cuántos.
pub fn wake(cr3: u64, uaddr: usize, n: u32, mascara: u32) -> i64 {
    if n == 0 { return 0; }
    let mut pids = [0u64; MAX_ESPERADORES];
    let mut k = 0usize;
    {
        let mut table = TABLE.lock_irqsave();
        for e in table.iter_mut() {
            if k as u32 >= n { break; }
            if e.pid != 0 && e.cr3 == cr3 && e.uaddr == uaddr && !e.woken && (e.bitset & mascara) != 0 {
                if pids[..k].contains(&e.pid) { continue; }
                e.woken = true;
                pids[k] = e.pid;
                k += 1;
            }
        }
    }
    for &pid in pids.iter().take(k) {
        set_ready(pid, false);
    }
    WAKEUPS.fetch_add(k, core::sync::atomic::Ordering::Relaxed);
    k as i64
}

/// `FUTEX_REQUEUE`/`FUTEX_CMP_REQUEUE`: despierta hasta `n` de `uaddr` y
/// traslada hasta `n2` esperadores restantes a `uaddr2`. Devuelve los
/// despertados (semántica de `futex(2)` para REQUEUE sin flag de valor).
pub fn reencolar(cr3: u64, uaddr: usize, n: u32, cr3_2: u64, uaddr2: usize, n2: u32) -> i64 {
    let woken_count = wake(cr3, uaddr, n, !0);
    let mut moved = 0u32;
    let mut table = TABLE.lock_irqsave();
    for e in table.iter_mut() {
        if moved >= n2 { break; }
        if e.pid != 0 && e.cr3 == cr3 && e.uaddr == uaddr && !e.woken {
            e.cr3 = cr3_2;
            e.uaddr = uaddr2;
            moved += 1;
        }
    }
    woken_count + moved as i64
}

/// [T-018] `FUTEX_UNLOCK_PI`: elige al primer esperador de `(cr3, uaddr)` y lo
/// marca despertado SIN ponerlo listo todavía (el que desbloquea debe escribir
/// antes su tid en la palabra del futex, o el elegido podría correr en otra
/// CPU, ver que no es dueño y fallar). Devuelve `(pid, quedan_mas_esperando)`.
pub fn pick_pi(cr3: u64, uaddr: usize) -> Option<(u64, bool)> {
    let mut table = TABLE.lock_irqsave();
    let mut chosen = 0u64;
    let mut remaining_count = false;
    for e in table.iter_mut() {
        if e.pid != 0 && e.cr3 == cr3 && e.uaddr == uaddr && !e.woken {
            if chosen == 0 { e.woken = true; chosen = e.pid; } else { remaining_count = true; break; }
        }
    }
    if chosen == 0 { None } else { Some((chosen, remaining_count)) }
}

/// [T-018] Segunda mitad de `pick_pi`: el elegido pasa a `Ready`.
pub fn pi_ready(pid: u64) {
    set_ready(pid, false);
    WAKEUPS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

/// [MILESTONE2] Vigilante de esperas SIN plazo. Un `FUTEX_WAIT` sin plazo sólo
/// despierta si otro hilo ejecuta `FUTEX_WAKE`, y eso no siempre pasa: si el que
/// debía despertar murió, si se quedó esperando él también, o si nunca reconoció
/// el estado, el esperador queda inscrito para siempre. Con dos CPUs y un `hlt`
/// en cada una, el sistema se para entero sin un solo mensaje: es el cuelgue
/// observado en AUTOMOC de CMake. Linux no necesita este vigilante porque el
/// plazo lo pone glibc, pero un binario que no lo ponga no puede quedarse
/// colgado: pasado un margen amplio se devuelve al esperador a `Ready` y su
/// libc reevalúa la condición (si de verdad debía dormir, vuelve a entrar y se
/// reinscribe: se pierde un poco de CPU, no la corrección).
pub fn unstick_without_deadline(now: u64) -> u64 {
    const MARGIN_TICKS: u64 = 400; // 4 s con PIT a 100 Hz
    let mut woken_count: [(u64, usize, u64); 8] = [(0, 0, 0); 8];
    let mut k = 0usize;
    {
        let mut table = TABLE.lock_irqsave();
        for e in table.iter_mut() {
            if e.pid == 0 || e.woken || e.deadline != 0 || e.since == 0 { continue; }
            let waiting = now.wrapping_sub(e.since);
            if waiting < MARGIN_TICKS { continue; }
            // Los campos se copian ANTES de vaciar la entrada: si se vacía
            // primero se despierta al pid 0 y el hilo se reinscribe sin que
            // nadie lo despierte.
            let (pid, uaddr) = (e.pid, e.uaddr);
            *e = EMPTY;
            if k < woken_count.len() { woken_count[k] = (pid, uaddr, waiting); k += 1; }
        }
        // [2.2.0] Un `futex_waitv` tiene varias entradas: se retiran todas, o
        // al volver encontraría las hermanas y se dormiría otra vez.
        for &(pid, _, _) in woken_count.iter().take(k) { clear_pid(&mut table, pid); }
    }
    for &(pid, _, _) in woken_count.iter().take(k) {
        // `force`: no basta con `Blocked -> Ready`, porque el esperador puede
        // estar en el bucle de `hlt` del núcleo con estado `Running`.
        set_ready(pid, true);
    }
    k as u64
}

/// [T-190, RFC-0025] Vacía las entradas de `pid` (todas, por `futex_waitv`) sin
/// esperar nunca: la llama `raise_for_pid_res` con la tabla de procesos tomada,
/// justo ANTES de pasar a `Ready` al esperador que una señal despierta. Antes y
/// no después: si fuera después, el proceso podría haber vuelto a esperar y se le
/// quitaría la entrada nueva (dormiría sin que nadie pudiera despertarlo).
/// `try_lock` con IF=0 porque el orden habitual es tabla de futex -> tabla de
/// procesos (`unstick_without_deadline`, `despertar`): si el cerrojo está ocupado no
/// se toca y la entrada queda; el esperador la resuelve al repetir la llamada
/// (`prepare_wait` con la señal pendiente: EINTR), como antes de T-190.
pub fn clear_if_free(pid: u64) -> bool {
    let rflags: u64;
    // SAFETY: lee RFLAGS por la pila (push y pop equilibrados) y cierra IF en ring 0; abajo
    // se restaura IF a su valor de `rflags`.
    unsafe { core::arch::asm!("pushfq; pop {}; cli", out(reg) rflags, options(nomem)); }
    let done = match TABLE.try_lock() {
        Some(mut table) => { clear_pid(&mut table, pid); true }
        None => false,
    };
    // SAFETY: IF estaba a 1 al entrar (`rflags`): se restaura tal cual.
    if rflags & 0x200 != 0 { unsafe { core::arch::asm!("sti", options(nomem, nostack)); } }
    done
}

/// [T-112] Un proceso fijado a unas CPU (`sched_setaffinity`) que pasa a `Ready` solo
/// puede correr en ellas. Si una está ocupada por otro proceso que espera en su bucle de
/// `hlt` del núcleo (init en `rt_sigsuspend`, que desde T-112 también corre en los AP), nadie
/// lo elegía hasta el siguiente tick: la IPI de replanificar corta ese `hlt`
/// (TEST 4937: 100 idas y vueltas entre la CPU 0 y la 1 en 981 ms en vez de 15).
fn notify_pinned_cpus(mask: u64) {
    if mask == 0 || mask == u64::MAX { return; }
    let me = crate::arch::percpu::current_index();
    let mut m = mask;
    while m != 0 {
        let cpu = m.trailing_zeros() as usize;
        m &= m - 1;
        if cpu != me { let _ = crate::arch::smp::notify_reschedule(cpu as u8); }
    }
}

pub(crate) fn set_ready(pid: u64, force: bool) {
    let mut pinned_mask = 0u64;
    // [T-287] Telemetría del camino que toma cada WAKE (se publica en /proc/smp).
    let mut flipped = false;
    let mut running_hit = false;
    // [T-287] El volteado sólo puede tomarlo el BSP (continuación de consola
    // en la pila del BSP): desde un AP, ningún pick lo elige jamás.
    let mut bsp_only = false;
    // [T-008] CPU asignada del proceso volteado (para tocarle el timbre tras
    // soltar la tabla: ver la cola de cada rama).
    let mut flip_cpu = process::types::NO_CPU;
    if let Some(mut guard) = process::PROCESS_TABLE.try_lock() {
        for p in guard.processes.iter_mut() {
            let ptr = p.as_mut_ptr();
            // SAFETY: con el cerrojo de la tabla tomado (`guard`, acceso exclusivo); toda
            // ranura es un `Process` válido: a cero (`Dead`) desde `ProcessTable::new` o
            // escrita entera al crear el proceso.
            unsafe {
                // Never touch a Running process (T-015/28 orphan factory): a
                // force-wake used to flip a process that was still executing to
                // Ready, carrying the last tick's kernel_rsp snapshot. Once the
                // stack region of that snapshot was reused (argv staging of a
                // later syscall), the next claim "resumed" it into unrelated
                // data and the CPU lost the process (Running + claimed, no CPU
                // executing it). `force` bypasses the Blocked check for
                // stopped/waiters, never the Running one.
                if (*ptr).pid == pid
                    && (*ptr).state != ProcessState::Dead
                    && (*ptr).state != ProcessState::Running
                    && (force || (*ptr).state == ProcessState::Blocked)
                {
                    (*ptr).state = ProcessState::Ready;
                    (*ptr).sleep_until = 0;
                    flipped = true;
                    pinned_mask = (*ptr).affinity_mask;
                    flip_cpu = (*ptr).en_cpu;
                    bsp_only = crate::process::scheduler::only_bsp_can_run(&*ptr);
                    LAST_FLIP_PID.store((*ptr).pid, core::sync::atomic::Ordering::Relaxed);
                }
                // [T-287] El objetivo seguía `Running`: esperador DENTRO del núcleo
                // (su bucle `hlt` consulta `was_woken`); nadie lo marca Ready.
                if (*ptr).pid == pid && (*ptr).state == ProcessState::Running {
                    running_hit = true;
                }
            }
        }
        drop(guard);
        if flipped { WAKES_FLIPPED.fetch_add(1, core::sync::atomic::Ordering::Relaxed); }
        if running_hit { WAKES_RUNNING.fetch_add(1, core::sync::atomic::Ordering::Relaxed); }
        notify_pinned_cpus(pinned_mask);
        // [T-287] Timbre al BSP: el despertado con continuación de consola no
        // es elegible para ningún AP, así que un WAKE desde un AP se lo perdía
        // y el proceso esperaba al próximo tick del BSP (10 ms por despertar).
        // La IPI de replanificar, con el BSP ocioso, ahora lo elige ya (ver
        // `ipi_reschedule_rust`). Con afinidad fija a un AP no aplica: la
        // máscara ya lo cubre arriba.
        if flipped && bsp_only {
            BSP_ONLY_FLIPS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            if !crate::arch::smp::is_bsp() {
                BELL_TRY.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                if crate::arch::smp::notify_reschedule(0) {
                    WAKES_NOTIFIED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        // [T-008] Timbre a la CPU asignada: si el despertado tiene asignado un
        // AP dormido en `wait_hlt_preemptible` (sin tick propio que lo barra),
        // el pick del BSP lo salta por `en_cpu` ajeno y quedaba Ready sin
        // ejecutarse hasta que el AP despertara por otra cosa (el netdrv tras
        // una transferencia; también lectores de tubería en el AP).
        if flipped && flip_cpu != process::types::NO_CPU {
            let _ = crate::arch::smp::notify_reschedule(flip_cpu);
        }
    } else {
        // Reentrada con el cerrojo tomado: se accede igual, sólo se toca `state`.
        // SAFETY: ranuras válidas como arriba (la tabla es estática). Sin el cerrojo: quien lo
        // tiene es esta CPU más arriba en la pila (reentrada) u otra. Es la excepción al
        // contrato de lectura de `as_mut_ptr` (T-005): solo se escriben `state` y
        // `sleep_until`, palabras alineadas que x86-64 escribe de una vez, de una ranura
        // Blocked; el planificador relee el estado con el cerrojo antes de usarla.
        unsafe {
            let table = &*process::PROCESS_TABLE.as_mut_ptr();
            for p in &table.processes {
                let ptr = p.as_ptr() as *mut process::Process;
                if (*ptr).pid == pid && (*ptr).state == ProcessState::Blocked {
                    (*ptr).state = ProcessState::Ready;
                    (*ptr).sleep_until = 0;
                    flipped = true;
                    pinned_mask = (*ptr).affinity_mask;
                    flip_cpu = (*ptr).en_cpu;
                    bsp_only = crate::process::scheduler::only_bsp_can_run(&*ptr);
                    LAST_FLIP_PID.store((*ptr).pid, core::sync::atomic::Ordering::Relaxed);
                }
                if (*ptr).pid == pid && (*ptr).state == ProcessState::Running {
                    running_hit = true;
                }
            }
        }
        if flipped { WAKES_FLIPPED.fetch_add(1, core::sync::atomic::Ordering::Relaxed); }
        if running_hit { WAKES_RUNNING.fetch_add(1, core::sync::atomic::Ordering::Relaxed); }
        notify_pinned_cpus(pinned_mask);
        // [T-287] Timbre al BSP: el despertado con continuación de consola no
        // es elegible para ningún AP, así que un WAKE desde un AP se lo perdía
        // y el proceso esperaba al próximo tick del BSP (10 ms por despertar).
        // La IPI de replanificar, con el BSP ocioso, ahora lo elige ya (ver
        // `ipi_reschedule_rust`). Con afinidad fija a un AP no aplica: la
        // máscara ya lo cubre arriba.
        if flipped && bsp_only {
            BSP_ONLY_FLIPS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            if !crate::arch::smp::is_bsp() {
                BELL_TRY.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                if crate::arch::smp::notify_reschedule(0) {
                    WAKES_NOTIFIED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        // [T-008] Timbre a la CPU asignada, igual que en la rama con cerrojo:
        // sin él, un Ready con en_cpu=<AP dormido> no se ejecuta.
        if flipped && flip_cpu != process::types::NO_CPU {
            let _ = crate::arch::smp::notify_reschedule(flip_cpu);
        }
    }
}
