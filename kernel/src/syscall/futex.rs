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
//! `despertado` devuelve 0; si no, decide entre `EINTR` (señal), `ETIMEDOUT`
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
pub const CLAVE_FISICA: u64 = u64::MAX;

/// [2.2.0] Clave del futex en `uaddr` (como `get_futex_key`). Con `privado`
/// (FUTEX_PRIVATE_FLAG) o en memoria privada: `(cr3, uaddr)`. Sin la marca y
/// en una página compartida: `(CLAVE_FISICA, dirección física)`.
pub fn clave(cr3: u64, uaddr: usize, privado: bool) -> (u64, usize) {
    if !privado {
        if let Some((fisica, flags)) = crate::mem::paging::translate(cr3, uaddr) {
            if flags & crate::mem::paging::COMPARTIDA_FLAG != 0
                || crate::mem::shared_pages::contiene(fisica & !0xFFF) {
                return (CLAVE_FISICA, fisica);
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
    pub despertado: bool,
    /// tick absoluto del PIT en que vence, 0 = sin plazo
    pub plazo: u64,
    /// [HITO2] tick en que se inscribió (vigilante de esperas sin plazo)
    pub desde: u64,
    /// [2.2.0] posición en el vector de `futex_waitv` (0 en `FUTEX_WAIT`):
    /// un mismo proceso puede tener varias entradas, una por futex vigilado.
    pub indice: u8,
}

const VACIO: Esperador = Esperador { pid: 0, cr3: 0, uaddr: 0, bitset: 0, despertado: false, plazo: 0, desde: 0, indice: 0 };

/// Vacía todas las entradas de `pid` (una en `FUTEX_WAIT`, varias en
/// `futex_waitv`) y devuelve si alguna había sido despertada.
fn vaciar_pid(tabla: &mut [Esperador; MAX_ESPERADORES], pid: u64) -> bool {
    let mut d = false;
    if pid == 0 { return false; }
    for e in tabla.iter_mut() {
        if e.pid == pid { d |= e.despertado; *e = VACIO; }
    }
    d
}

static TABLA: Spinlock<[Esperador; MAX_ESPERADORES]> = Spinlock::new([VACIO; MAX_ESPERADORES]);

/// Estadísticas verificables desde fuera (`[FUTEX] ...` en la serie).
static DESPERTARES: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
static BLOQUEOS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

pub fn estadisticas() -> (usize, usize) {
    (BLOQUEOS.load(core::sync::atomic::Ordering::Relaxed), DESPERTARES.load(core::sync::atomic::Ordering::Relaxed))
}

fn buscar(tabla: &[Esperador; MAX_ESPERADORES], pid: u64) -> Option<usize> {
    tabla.iter().position(|e| e.pid == pid && pid != 0)
}

/// Resultado de un intento de espera.
pub enum Espera {
    /// Devolver este valor al usuario sin bloquear.
    Inmediato(i64),
    /// Bloquear al proceso actual (ya inscrito) hasta `plazo` (0 = sin plazo).
    Bloquear { plazo: u64 },
}

/// [HITO2] Relee la palabra del futex con la tabla ya bloqueada. Sólo se toca
/// memoria de usuario si el espacio de direcciones de `cr3` es el que está
/// activo en esta CPU (que es el caso normal: la syscall corre en el contexto
/// del proceso que llama). Si no lo es, no se inventa un veredicto: se devuelve
/// `None` y vale la lectura previa del llamador.
fn releer_palabra(cr3: u64, uaddr: usize) -> Option<u32> {
    if crate::mem::paging::read_cr3() != cr3 { return None; }
    let mut v = [0u8; 4];
    crate::mem::paging::copy_from_user(&mut v, uaddr, 4).ok().map(|_| u32::from_ne_bytes(v))
}

/// Primera fase de `FUTEX_WAIT`: inscribe (o resuelve) al proceso actual.
/// `valor_actual` es lo que hay en `*uaddr` ahora mismo (lo lee el llamador
/// con `copy_from_user`). `(cr3, uaddr)` sirve para releer la palabra; la
/// entrada se inscribe con `clave` (ver [`clave`]).
pub fn preparar_espera(pid: u64, cr3: u64, uaddr: usize, clave: (u64, usize), val: u32, valor_actual: u32, bitset: u32,
                       plazo: u64, hay_senal: bool, ahora: u64) -> Espera {
    let mut tabla = TABLA.lock_irqsave();
    if let Some(i) = buscar(&tabla, pid) {
        // Reentrada tras un despertar: ¿fue un WAKE de verdad?
        let e = tabla[i];
        if e.despertado {
            tabla[i] = VACIO;
            return Espera::Inmediato(0);
        }
        if hay_senal {
            tabla[i] = VACIO;
            return Espera::Inmediato(-4); // -EINTR
        }
        if e.plazo != 0 && ahora >= e.plazo {
            tabla[i] = VACIO;
            return Espera::Inmediato(-110); // -ETIMEDOUT
        }
        // Despertar espurio (tick del temporizador): si el valor cambió ya no
        // tiene sentido seguir durmiendo (EAGAIN hace que la libc lo relea).
        if valor_actual != val {
            tabla[i] = VACIO;
            return Espera::Inmediato(-11); // -EAGAIN
        }
        return Espera::Bloquear { plazo: e.plazo };
    }
    // [HITO2] Relectura BAJO EL CERROJO. La primera lectura la hizo el llamador
    // con `copy_from_user` antes de entrar aquí, y entre esa lectura y el
    // registro en la tabla cabía un `FUTEX_WAKE`: quien despertaba no veía
    // ninguna entrada, devolvía 0 (nadie a quien despertar) y el que iba a
    // dormir se inscribía justo después y dormía para siempre. Es el despertar
    // perdido clásico, y aquí se cierra igual que en el núcleo de Linux: el
    // valor se comprueba de nuevo con el cerrojo de la tabla tomado.
    if let Some(actual2) = releer_palabra(cr3, uaddr) {
        if actual2 != val {
            return Espera::Inmediato(-11); // -EAGAIN
        }
    }
    if plazo != 0 && ahora >= plazo {
        return Espera::Inmediato(-110);
    }
    // [T-190] Con una señal que interrumpe no se duerme (como Linux, que mira
    // `signal_pending` antes de dormir): es el caso del esperador al que una señal
    // despertó y vació su entrada, que repite la llamada antes de que se le
    // entregue la señal; sin esto se reinscribía y volvía a dormir con SIGKILL
    // pendiente.
    if hay_senal {
        return Espera::Inmediato(-4); // -EINTR
    }
    match tabla.iter().position(|e| e.pid == 0) {
        Some(i) => {
            tabla[i] = Esperador { pid, cr3: clave.0, uaddr: clave.1, bitset, despertado: false, plazo, desde: ahora, indice: 0 };
            BLOQUEOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            Espera::Bloquear { plazo }
        }
        None => Espera::Inmediato(-11), // tabla llena: que la libc reintente
    }
}

/// `true` si la entrada del proceso ya fue despertada por un WAKE (se usa
/// en el bucle de espera en núcleo cuando no hay otro proceso listo).
pub fn fue_despertado(pid: u64) -> bool {
    let tabla = TABLA.lock_irqsave();
    match buscar(&tabla, pid) {
        Some(i) => tabla[i].despertado,
        None => true,
    }
}

/// [T-018] ¿Tiene `pid` una inscripción viva (reentrada tras dormir)?
pub fn inscrito(pid: u64) -> bool {
    let tabla = TABLA.lock_irqsave();
    buscar(&tabla, pid).is_some()
}

/// Retira la inscripción del proceso (salida, señal fatal) devolviendo si
/// había sido despertado.
pub fn retirar(pid: u64) -> bool {
    let mut tabla = TABLA.lock_irqsave();
    vaciar_pid(&mut tabla, pid)
}

/// [2.2.0] Primera fase de `futex_waitv`: con la tabla bloqueada, resuelve la
/// reentrada (tras dormir) o inscribe una entrada por cada `(uaddr, val)` de
/// `vigilados`. Igual que en Linux: si alguna palabra ya no vale lo esperado,
/// -EAGAIN sin dormir; si una entrada fue despertada, se devuelve su índice.
pub fn preparar_espera_v(pid: u64, cr3: u64, vigilados: &[(usize, u32, (u64, usize))], plazo: u64,
                         hay_senal: bool, ahora: u64) -> Espera {
    let mut tabla = TABLA.lock_irqsave();
    if let Some(i) = buscar(&tabla, pid) {
        // Reentrada (SYSCALL_RESTART tras conmutar): ¿qué la sacó?
        if let Some(e) = tabla.iter().find(|e| e.pid == pid && e.despertado) {
            let idx = e.indice as i64;
            vaciar_pid(&mut tabla, pid);
            return Espera::Inmediato(idx);
        }
        let plazo_e = tabla[i].plazo;
        if hay_senal { vaciar_pid(&mut tabla, pid); return Espera::Inmediato(-4); }
        if plazo_e != 0 && ahora >= plazo_e { vaciar_pid(&mut tabla, pid); return Espera::Inmediato(-110); }
        for &(uaddr, val, _) in vigilados {
            if releer_palabra(cr3, uaddr).map_or(false, |v| v != val) {
                vaciar_pid(&mut tabla, pid);
                return Espera::Inmediato(-11);
            }
        }
        return Espera::Bloquear { plazo: plazo_e };
    }
    for &(uaddr, val, _) in vigilados {
        if releer_palabra(cr3, uaddr).map_or(false, |v| v != val) {
            return Espera::Inmediato(-11); // -EAGAIN
        }
    }
    if plazo != 0 && ahora >= plazo {
        return Espera::Inmediato(-110); // -ETIMEDOUT
    }
    if hay_senal {
        return Espera::Inmediato(-4); // [T-190] -EINTR, como en `preparar_espera`
    }
    if tabla.iter().filter(|e| e.pid == 0).count() < vigilados.len() {
        return Espera::Inmediato(-11); // tabla llena: que se reintente
    }
    for (k, &(_, _, (kc, ku))) in vigilados.iter().enumerate() {
        if let Some(i) = tabla.iter().position(|e| e.pid == 0) {
            tabla[i] = Esperador { pid, cr3: kc, uaddr: ku, bitset: !0, despertado: false, plazo, desde: ahora, indice: k as u8 };
        }
    }
    BLOQUEOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    Espera::Bloquear { plazo }
}

/// [2.2.0] `futex_waitv`: índice de la entrada de `pid` despertada por un
/// WAKE, si la hay; `Some(0)` si ya no queda ninguna (la retiró otro camino,
/// como hace `fue_despertado`).
pub fn despertado_v(pid: u64) -> Option<i64> {
    let tabla = TABLA.lock_irqsave();
    if buscar(&tabla, pid).is_none() { return Some(0); }
    tabla.iter().find(|e| e.pid == pid && e.despertado).map(|e| e.indice as i64)
}

/// `FUTEX_WAKE`/`FUTEX_WAKE_BITSET`: despierta hasta `n` esperadores de la
/// clave `(cr3, uaddr)` (la de [`clave`]) cuyo bitset intersecte con `mascara`. Devuelve cuántos.
pub fn despertar(cr3: u64, uaddr: usize, n: u32, mascara: u32) -> i64 {
    if n == 0 { return 0; }
    let mut pids = [0u64; MAX_ESPERADORES];
    let mut k = 0usize;
    {
        let mut tabla = TABLA.lock_irqsave();
        for e in tabla.iter_mut() {
            if k as u32 >= n { break; }
            if e.pid != 0 && e.cr3 == cr3 && e.uaddr == uaddr && !e.despertado && (e.bitset & mascara) != 0 {
                if pids[..k].contains(&e.pid) { continue; }
                e.despertado = true;
                pids[k] = e.pid;
                k += 1;
            }
        }
    }
    for &pid in pids.iter().take(k) {
        poner_listo(pid, false);
    }
    DESPERTARES.fetch_add(k, core::sync::atomic::Ordering::Relaxed);
    k as i64
}

/// `FUTEX_REQUEUE`/`FUTEX_CMP_REQUEUE`: despierta hasta `n` de `uaddr` y
/// traslada hasta `n2` esperadores restantes a `uaddr2`. Devuelve los
/// despertados (semántica de `futex(2)` para REQUEUE sin flag de valor).
pub fn reencolar(cr3: u64, uaddr: usize, n: u32, cr3_2: u64, uaddr2: usize, n2: u32) -> i64 {
    let despiertos = despertar(cr3, uaddr, n, !0);
    let mut movidos = 0u32;
    let mut tabla = TABLA.lock_irqsave();
    for e in tabla.iter_mut() {
        if movidos >= n2 { break; }
        if e.pid != 0 && e.cr3 == cr3 && e.uaddr == uaddr && !e.despertado {
            e.cr3 = cr3_2;
            e.uaddr = uaddr2;
            movidos += 1;
        }
    }
    despiertos + movidos as i64
}

/// [T-018] `FUTEX_UNLOCK_PI`: elige al primer esperador de `(cr3, uaddr)` y lo
/// marca despertado SIN ponerlo listo todavía (el que desbloquea debe escribir
/// antes su tid en la palabra del futex, o el elegido podría correr en otra
/// CPU, ver que no es dueño y fallar). Devuelve `(pid, quedan_mas_esperando)`.
pub fn elegir_pi(cr3: u64, uaddr: usize) -> Option<(u64, bool)> {
    let mut tabla = TABLA.lock_irqsave();
    let mut elegido = 0u64;
    let mut quedan = false;
    for e in tabla.iter_mut() {
        if e.pid != 0 && e.cr3 == cr3 && e.uaddr == uaddr && !e.despertado {
            if elegido == 0 { e.despertado = true; elegido = e.pid; } else { quedan = true; break; }
        }
    }
    if elegido == 0 { None } else { Some((elegido, quedan)) }
}

/// [T-018] Segunda mitad de `elegir_pi`: el elegido pasa a `Ready`.
pub fn listo_pi(pid: u64) {
    poner_listo(pid, false);
    DESPERTARES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

/// [HITO2] Vigilante de esperas SIN plazo. Un `FUTEX_WAIT` sin plazo sólo
/// despierta si otro hilo ejecuta `FUTEX_WAKE`, y eso no siempre pasa: si el que
/// debía despertar murió, si se quedó esperando él también, o si nunca reconoció
/// el estado, el esperador queda inscrito para siempre. Con dos CPUs y un `hlt`
/// en cada una, el sistema se para entero sin un solo mensaje: es el cuelgue
/// observado en AUTOMOC de CMake. Linux no necesita este vigilante porque el
/// plazo lo pone glibc, pero un binario que no lo ponga no puede quedarse
/// colgado: pasado un margen amplio se devuelve al esperador a `Ready` y su
/// libc reevalúa la condición (si de verdad debía dormir, vuelve a entrar y se
/// reinscribe: se pierde un poco de CPU, no la corrección).
pub fn destrabar_sin_plazo(ahora: u64) -> u64 {
    const MARGEN_TICKS: u64 = 400; // 4 s con PIT a 100 Hz
    let mut despiertos: [(u64, usize, u64); 8] = [(0, 0, 0); 8];
    let mut k = 0usize;
    {
        let mut tabla = TABLA.lock_irqsave();
        for e in tabla.iter_mut() {
            if e.pid == 0 || e.despertado || e.plazo != 0 || e.desde == 0 { continue; }
            let esperando = ahora.wrapping_sub(e.desde);
            if esperando < MARGEN_TICKS { continue; }
            // Los campos se copian ANTES de vaciar la entrada: si se vacía
            // primero se despierta al pid 0 y el hilo se reinscribe sin que
            // nadie lo despierte.
            let (pid, uaddr) = (e.pid, e.uaddr);
            *e = VACIO;
            if k < despiertos.len() { despiertos[k] = (pid, uaddr, esperando); k += 1; }
        }
        // [2.2.0] Un `futex_waitv` tiene varias entradas: se retiran todas, o
        // al volver encontraría las hermanas y se dormiría otra vez.
        for &(pid, _, _) in despiertos.iter().take(k) { vaciar_pid(&mut tabla, pid); }
    }
    for &(pid, _, _) in despiertos.iter().take(k) {
        // `forzar`: no basta con `Blocked -> Ready`, porque el esperador puede
        // estar en el bucle de `hlt` del núcleo con estado `Running`.
        poner_listo(pid, true);
    }
    k as u64
}

/// [T-190, RFC-0025] Vacía las entradas de `pid` (todas, por `futex_waitv`) sin
/// esperar nunca: la llama `raise_for_pid_res` con la tabla de procesos tomada,
/// justo ANTES de pasar a `Ready` al esperador que una señal despierta. Antes y
/// no después: si fuera después, el proceso podría haber vuelto a esperar y se le
/// quitaría la entrada nueva (dormiría sin que nadie pudiera despertarlo).
/// `try_lock` con IF=0 porque el orden habitual es tabla de futex -> tabla de
/// procesos (`destrabar_sin_plazo`, `despertar`): si el cerrojo está ocupado no
/// se toca y la entrada queda; el esperador la resuelve al repetir la llamada
/// (`preparar_espera` con la señal pendiente: EINTR), como antes de T-190.
pub fn vaciar_si_libre(pid: u64) -> bool {
    let rflags: u64;
    // SAFETY: lee RFLAGS por la pila (push y pop equilibrados) y cierra IF en ring 0; abajo
    // se restaura IF a su valor de `rflags`.
    unsafe { core::arch::asm!("pushfq; pop {}; cli", out(reg) rflags, options(nomem)); }
    let hecho = match TABLA.try_lock() {
        Some(mut tabla) => { vaciar_pid(&mut tabla, pid); true }
        None => false,
    };
    // SAFETY: IF estaba a 1 al entrar (`rflags`): se restaura tal cual.
    if rflags & 0x200 != 0 { unsafe { core::arch::asm!("sti", options(nomem, nostack)); } }
    hecho
}

/// [T-112] Un proceso fijado a unas CPU (`sched_setaffinity`) que pasa a `Ready` solo
/// puede correr en ellas. Si una está ocupada por otro proceso que espera en su bucle de
/// `hlt` del núcleo (init en `rt_sigsuspend`, que desde T-112 también corre en los AP), nadie
/// lo elegía hasta el siguiente tick: la IPI de replanificar corta ese `hlt`
/// (TEST 4937: 100 idas y vueltas entre la CPU 0 y la 1 en 981 ms en vez de 15).
fn notify_pinned_cpus(mask: u64) {
    if mask == 0 || mask == u64::MAX { return; }
    let me = crate::arch::percpu::indice_actual();
    let mut m = mask;
    while m != 0 {
        let cpu = m.trailing_zeros() as usize;
        m &= m - 1;
        if cpu != me { let _ = crate::arch::smp::notify_reschedule(cpu as u8); }
    }
}

pub(crate) fn poner_listo(pid: u64, forzar: bool) {
    let mut pinned_mask = 0u64;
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
                // executing it). `forzar` bypasses the Blocked check for
                // stopped/waiters, never the Running one.
                if (*ptr).pid == pid
                    && (*ptr).state != ProcessState::Dead
                    && (*ptr).state != ProcessState::Running
                    && (forzar || (*ptr).state == ProcessState::Blocked)
                {
                    (*ptr).state = ProcessState::Ready;
                    (*ptr).sleep_until = 0;
                    pinned_mask = (*ptr).affinity_mask;
                }
            }
        }
        drop(guard);
        notify_pinned_cpus(pinned_mask);
    } else {
        // Reentrada con el cerrojo tomado: se accede igual, sólo se toca `state`.
        // SAFETY: ranuras válidas como arriba (la tabla es estática). Sin el cerrojo: quien lo
        // tiene es esta CPU más arriba en la pila (reentrada) u otra. Es la excepción al
        // contrato de lectura de `as_mut_ptr` (T-005): solo se escriben `state` y
        // `sleep_until`, palabras alineadas que x86-64 escribe de una vez, de una ranura
        // Blocked; el planificador relee el estado con el cerrojo antes de usarla.
        unsafe {
            let tabla = &*process::PROCESS_TABLE.as_mut_ptr();
            for p in &tabla.processes {
                let ptr = p.as_ptr() as *mut process::Process;
                if (*ptr).pid == pid && (*ptr).state == ProcessState::Blocked {
                    (*ptr).state = ProcessState::Ready;
                    (*ptr).sleep_until = 0;
                    pinned_mask = (*ptr).affinity_mask;
                }
            }
        }
        notify_pinned_cpus(pinned_mask);
    }
}
