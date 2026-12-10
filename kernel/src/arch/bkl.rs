//! [T-025 E3d] Cerrojo grande del núcleo (CGN).
//!
//! El núcleo se escribió para una sola CPU: el VFS, ext2, el cargador ELF, la
//! red y la TTY usan estado global sin cerrojo. Con procesos corriendo en los
//! AP (E3c), dos `execve` simultáneos se pisaban los búferes del cargador
//! (`#PF` de instrucción en una página presente del hijo). Hasta que cada
//! subsistema tenga su cerrojo fino, TODA entrada al núcleo desde Ring 3
//! (syscall, fallo de página, salida de proceso) se ejecuta bajo este cerrojo,
//! que se SUELTA en los puntos de espera (`wait_hlt_preemptible`,
//! `schedule_desde_syscall`, bucles `hlt`) para que otra CPU pueda entrar.
//! El código de usuario (cómputo puro) sigue corriendo en paralelo: es el
//! modelo del Linux 2.0 (BKL), honesto y verificable; la suite mide la
//! aceleración y comprueba que nada se rompe.
//!
//! Reentrante por CPU: el dueño es un índice de CPU (+1) y cada CPU lleva su
//! profundidad, así una IRQ o una llamada anidada del mismo núcleo no se
//! bloquea a sí misma.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

const LIBRE: u32 = 0;
static DUENO: AtomicU32 = AtomicU32::new(LIBRE);
const MAX: usize = crate::arch::percpu::MAX_CPUS;
/// [2.2.0] Profundidad por CPU, cada una en su línea de caché (se escribe al
/// tomar y al soltar; en un array plano las CPU se invalidaban la línea).
#[repr(align(64))]
struct Profundidad(AtomicU32);
impl core::ops::Deref for Profundidad {
    type Target = AtomicU32;
    fn deref(&self) -> &AtomicU32 { &self.0 }
}
#[allow(clippy::declare_interior_mutable_const)]
const CERO: Profundidad = Profundidad(AtomicU32::new(0));
static PROFUNDIDAD: [Profundidad; MAX] = [CERO; MAX];
/// Diagnóstico (/proc/smp): veces que una CPU tuvo que esperar a otra.
pub static ESPERAS: AtomicU64 = AtomicU64::new(0);
pub static TOMAS: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();

#[inline]
fn yo() -> u32 { (crate::arch::percpu::indice_actual().min(MAX - 1) as u32) + 1 }

/// Toma el cerrojo (reentrante en la misma CPU).
pub fn tomar() {
    let y = yo();
    if DUENO.load(Ordering::SeqCst) == y {
        let p = &PROFUNDIDAD[(y - 1) as usize];
        p.store(p.load(Ordering::Relaxed) + 1, Ordering::Relaxed);
        return;
    }
    let mut espero = false;
    let mut if_cerrado = false;
    // Mientras se espera, las interrupciones deben estar ABIERTAS: la CPU
    // dueña puede estar aguardando el acuse de un TLB shootdown (IPI) de ESTA
    // CPU. Un #PF entra por puerta de interrupción (IF=0) y se bloqueaba
    // aquí con la dueña esperándolo: ambas quietas (gcc → as, b198 en pruebas).
    // Se restaura IF al salir, tal como estaba. [2.2.0] RFLAGS se lee sólo si
    // hay que esperar: `pushfq` es microcódigo y el cerrojo libre es lo normal
    // (se toma en cada syscall).
    while DUENO.compare_exchange_weak(LIBRE, y, Ordering::Acquire, Ordering::Relaxed).is_err() {
        if !espero {
            espero = true;
            let rflags: u64;
            unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rflags, options(nomem, preserves_flags)); }
            if_cerrado = rflags & 0x200 == 0;
            if if_cerrado { unsafe { core::arch::asm!("sti", options(nomem, nostack)); } }
        }
        core::hint::spin_loop();
    }
    if espero {
        ESPERAS.fetch_add(1, Ordering::Relaxed);
        if if_cerrado { unsafe { core::arch::asm!("cli", options(nomem, nostack)); } }
    }
    TOMAS.sumar();
    // [2.2.0] La profundidad sólo la toca la CPU dueña: basta Relaxed (el
    // orden frente a las demás CPU lo dan el Acquire/Release de DUENO).
    PROFUNDIDAD[(y - 1) as usize].store(1, Ordering::Relaxed);
}

/// Suelta un nivel. Si esta CPU no es la dueña, no hace nada (el nivel ya se
/// soltó en un punto de espera con `soltar_todo`).
pub fn soltar() {
    let y = yo();
    if DUENO.load(Ordering::SeqCst) != y { return; }
    let p = &PROFUNDIDAD[(y - 1) as usize];
    let d = p.load(Ordering::Relaxed);
    if d <= 1 {
        p.store(0, Ordering::Relaxed);
        DUENO.store(LIBRE, Ordering::Release);
    } else {
        p.store(d - 1, Ordering::Relaxed);
    }
}

/// Suelta todos los niveles de esta CPU y devuelve cuántos había (0 si no era
/// dueña). Para los puntos de espera: `let d = soltar_todo(); … ; retomar(d);`.
pub fn soltar_todo() -> u32 {
    let y = yo();
    if DUENO.load(Ordering::SeqCst) != y { return 0; }
    let p = &PROFUNDIDAD[(y - 1) as usize];
    let d = p.swap(0, Ordering::SeqCst);
    DUENO.store(LIBRE, Ordering::Release);
    d
}

/// Vuelve a tomar el cerrojo con la profundidad que devolvió `soltar_todo`.
pub fn retomar(d: u32) {
    if d == 0 { return; }
    tomar();
    PROFUNDIDAD[(yo() - 1) as usize].store(d, Ordering::SeqCst);
}

/// Índice de CPU dueña + 1 (0 = libre). Diagnóstico.
pub fn dueno() -> u32 { DUENO.load(Ordering::Relaxed) }

/// ¿Esta CPU es la dueña ahora mismo?
pub fn soy_dueno() -> bool { DUENO.load(Ordering::SeqCst) == yo() }

/// Guard RAII: toma al crearse y suelta un nivel al caer.
pub struct Guard(());
impl Guard {
    pub fn tomar() -> Guard { tomar(); Guard(()) }
}
impl Drop for Guard {
    fn drop(&mut self) { soltar(); }
}

// ── [2.2.0] Intentos de syscall sin el cerrojo grande ──────────────────────
// `stat`, `lstat`, `newfstatat` y `statx` de un proceso sin hilos se intentan
// primero SIN el cerrojo grande (con IF=0, como toda syscall). Lo que en ese
// camino tendría que esperar —el cerrojo del VFS ocupado, un bloque de ext2
// que no está en caché (disco), una ruta de procfs/devfs— no espera: marca el
// intento como abortado y devuelve un error cualquiera. Quien lanzó el intento
// descarta ese resultado y repite la syscall entera por el camino normal, con
// el cerrojo (las cuatro son idempotentes). Así nunca se gira con IF=0 sobre un
// cerrojo cuyo dueño pueda estar esperando un acuse de TLB de esta CPU.

/// 0 = sin intento, 1 = intento en curso, 2 = intento abortado (por CPU).
#[repr(align(64))]
struct Intento(core::sync::atomic::AtomicU8);
#[allow(clippy::declare_interior_mutable_const)]
const SIN_INTENTO: Intento = Intento(core::sync::atomic::AtomicU8::new(0));
static INTENTO: [Intento; MAX] = [SIN_INTENTO; MAX];
/// Intentos que acabaron en el camino normal (/proc/smp).
pub static INTENTOS_ABORTADOS: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
/// Intentos resueltos sin el cerrojo (/proc/smp).
pub static INTENTOS_RESUELTOS: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();

#[inline]
fn intento() -> &'static core::sync::atomic::AtomicU8 { &INTENTO[(yo() - 1) as usize].0 }

/// ¿Corre esta CPU un intento sin el cerrojo grande? Con el cerrojo en la mano
/// no (p. ej. un fallo de página dentro del intento, que lo toma): ahí se
/// espera como siempre.
#[inline]
pub fn intento_activo() -> bool {
    intento().load(Ordering::Relaxed) == 1 && !soy_dueno()
}

/// Lo que haya que esperar no se espera: el intento se repetirá con el cerrojo.
#[inline]
pub fn abortar_intento() {
    let i = intento();
    if i.load(Ordering::Relaxed) == 1 { i.store(2, Ordering::Relaxed); }
}

/// [T-179] ¿Corre esta CPU dentro de un intento, vivo o ya abortado, sin el
/// cerrojo grande? (`intento_activo` sólo ve los vivos: quien llega después
/// de que ext2 abortara también debe saber que su resultado no vale.)
#[inline]
pub fn en_intento() -> bool {
    intento().load(Ordering::Relaxed) != 0 && !soy_dueno()
}

/// ¿Se abortó ya el intento en curso?
#[inline]
pub fn intento_abortado() -> bool { intento().load(Ordering::Relaxed) == 2 }

pub fn iniciar_intento() { intento().store(1, Ordering::Relaxed); }

/// Cierra el intento; true si se resolvió sin abortar.
pub fn terminar_intento() -> bool {
    let ok = intento().swap(0, Ordering::Relaxed) == 1;
    if ok { INTENTOS_RESUELTOS.sumar(); } else { INTENTOS_ABORTADOS.sumar(); }
    ok
}

// ── [2.2.0] Tabla de descriptores tocada en un intento ─────────────────────
// `open` y `close` sin el cerrojo grande cambian la tabla de fds del propio
// proceso (sin hilos). Quien lee la tabla de OTRO proceso (`contar_ofd` del
// flock, `pidfd_getfd`) lo hace con el cerrojo grande y debe ver entradas
// enteras: anuncia a quién lee (`LECTOR_FDS`) y espera a que ningún intento
// tenga marcada esa tabla; un intento que se marca y ve a un lector se aborta.
// Con orden SeqCst en ambos lados, al menos uno de los dos ve al otro.

#[repr(align(64))]
struct MarcaFds(AtomicU64);
#[allow(clippy::declare_interior_mutable_const)]
const SIN_MARCA: MarcaFds = MarcaFds(AtomicU64::new(0));
static MARCA_FDS: [MarcaFds; MAX] = [SIN_MARCA; MAX];
/// 0 = nadie; `u64::MAX` = todas las tablas; si no, el pid del líder.
static LECTOR_FDS: AtomicU64 = AtomicU64::new(0);

/// Antes de cambiar la tabla de fds de `pid` en un intento. false: hay un
/// lector; el intento queda abortado y no debe tocar la tabla.
pub fn marcar_fds(pid: u64) -> bool {
    let m = &MARCA_FDS[(yo() - 1) as usize].0;
    m.store(pid, Ordering::SeqCst);
    let l = LECTOR_FDS.load(Ordering::SeqCst);
    if l != 0 && (l == u64::MAX || l == pid) {
        m.store(0, Ordering::SeqCst);
        abortar_intento();
        return false;
    }
    true
}

pub fn desmarcar_fds() { MARCA_FDS[(yo() - 1) as usize].0.store(0, Ordering::Release); }

/// Lee tablas de fds ajenas (`pid`, o todas con `u64::MAX`) sin cruzarse con
/// un intento. Con el cerrojo grande (un solo lector a la vez). La espera es
/// corta: un intento marcado sólo copia o vacía una entrada, sin cerrojos.
pub fn leer_fds_ajenas<R>(pid: u64, f: impl FnOnce() -> R) -> R {
    LECTOR_FDS.store(pid, Ordering::SeqCst);
    for m in MARCA_FDS.iter() {
        loop {
            let v = m.0.load(Ordering::SeqCst);
            if v == 0 || (pid != u64::MAX && v != pid) { break; }
            core::hint::spin_loop();
        }
    }
    let r = f();
    LECTOR_FDS.store(0, Ordering::SeqCst);
    r
}
