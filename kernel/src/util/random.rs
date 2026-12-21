// kernel/src/util/random.rs — CSPRNG del núcleo: `getrandom`, `/dev/urandom`, `/dev/random` y `AT_RANDOM`.
//
// [T-059, RFC-0007 etapa A] Antes `getrandom` era un xorshift sembrado con `rdtsc` y
// `AT_RANDOM` salía del contador del PIT (en `execve`) o del pid (en el primer proceso): un
// atacante adivinaba el canario de pila y el *pointer guard* de glibc.
//
// - Semilla: 256 bits de RDSEED; si la CPU no lo tiene o no entrega, de RDRAND; siempre con
//   el jitter del TSC encima. Sin ninguna de las dos instrucciones queda sólo el jitter, y la
//   línea de la serie lo dice.
// - Expansión: ChaCha20 con borrado de clave en cada petición (`chacha20::KeyErasingGenerator`).
// - Resiembra con entropía nueva de la CPU cada `RESEED_REQUESTS` peticiones.
// - Un solo estado con cerrojo (`lock_irqsave`); cada petición tiene un tope de
//   `MAX_REQUEST` bytes, y quien quiere más repite.

use super::chacha20::KeyErasingGenerator;
use crate::arch::Spinlock;
use core::sync::atomic::{AtomicU8, Ordering};

/// Bytes por petición con el cerrojo tomado (cuatro bloques de ChaCha20).
pub const MAX_REQUEST: usize = 256;
/// Peticiones entre resiembras.
const RESEED_REQUESTS: u64 = 4096;

/// De dónde salió la semilla.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Source {
    Unseeded = 0,
    Rdseed = 1,
    Rdrand = 2,
    Jitter = 3,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Unseeded => "sin sembrar",
            Source::Rdseed => "RDSEED",
            Source::Rdrand => "RDRAND",
            Source::Jitter => "solo jitter del TSC (la CPU no tiene RDSEED ni RDRAND)",
        }
    }
}

struct State {
    generator: KeyErasingGenerator,
    seeded: bool,
}

static STATE: Spinlock<State> = Spinlock::new(State { generator: KeyErasingGenerator::empty(), seeded: false });
static SOURCE: AtomicU8 = AtomicU8::new(Source::Unseeded as u8);

/// La fuente de la última siembra.
pub fn source() -> Source {
    match SOURCE.load(Ordering::Relaxed) {
        1 => Source::Rdseed,
        2 => Source::Rdrand,
        3 => Source::Jitter,
        _ => Source::Unseeded,
    }
}

/// Llena `out` con bytes del CSPRNG. Siembra en la primera llamada.
pub fn fill(out: &mut [u8]) {
    let mut first_seed = None;
    for chunk in out.chunks_mut(MAX_REQUEST) {
        let mut st = STATE.lock_irqsave();
        if !st.seeded {
            let (material, salt, src) = gather();
            st.generator.seed(&material, &salt);
            st.seeded = true;
            SOURCE.store(src as u8, Ordering::Relaxed);
            first_seed = Some(src);
        } else if st.generator.requests() >= RESEED_REQUESTS {
            let (material, salt, _) = gather();
            st.generator.reseed(&material, &salt);
        }
        st.generator.fill(chunk, crate::time::pit::read_tsc_now() as u32);
    }
    // La línea va fuera del cerrojo: la serie es lenta. La busca la suite (scripts/random_check.py).
    if let Some(src) = first_seed {
        crate::drivers::serial::write_str("[T-059] CSPRNG sembrado con ");
        crate::drivers::serial::write_str(src.name());
        if src != Source::Jitter {
            crate::drivers::serial::write_str(" + jitter del TSC");
        }
        crate::drivers::serial::write_str("; ChaCha20 con borrado de clave\n");
    }
}

/// 16 bytes para `AT_RANDOM` (canario de pila y *pointer guard* de la libc).
pub fn at_random() -> [u8; 16] {
    let mut b = [0u8; 16];
    fill(&mut b);
    b
}

/// Semilla: ocho palabras de la CPU (o del jitter) y tres de sal con el jitter del TSC.
fn gather() -> ([u32; 8], [u32; 3], Source) {
    let (has_rdrand, has_rdseed) = cpu_features();
    let mut words = [0u64; 4];
    let mut src = Source::Jitter;
    if has_rdseed && words.iter_mut().all(|w| rdseed64().map(|v| *w = v).is_some()) {
        src = Source::Rdseed;
    } else if has_rdrand && words.iter_mut().all(|w| rdrand64().map(|v| *w = v).is_some()) {
        src = Source::Rdrand;
    } else {
        words = [0; 4];
    }
    let mut material = [0u32; 8];
    for (i, w) in words.iter().enumerate() {
        let j = tsc_jitter();
        material[i * 2] = (*w as u32) ^ (j as u32);
        material[i * 2 + 1] = ((*w >> 32) as u32) ^ ((j >> 32) as u32);
    }
    let a = tsc_jitter();
    let salt = [a as u32, (a >> 32) as u32, tsc_jitter() as u32];
    (material, salt, src)
}

/// CPUID: RDRAND es la hoja 1, ECX bit 30; RDSEED, la hoja 7, EBX bit 18.
fn cpu_features() -> (bool, bool) {
    // `__cpuid` es segura en este nightly: toda CPU x86_64 tiene la instrucción.
    let max = core::arch::x86_64::__cpuid(0).eax;
    let rdrand = core::arch::x86_64::__cpuid(1).ecx & (1 << 30) != 0;
    // La hoja 7 sólo se pide si la CPU la anuncia.
    let rdseed = max >= 7 && core::arch::x86_64::__cpuid_count(7, 0).ebx & (1 << 18) != 0;
    (rdrand, rdseed)
}

/// Algunas CPU con RDRAND defectuoso (AMD tras suspender) devuelven todo unos con CF=1.
fn plausible(v: u64) -> bool {
    v != 0 && v != u64::MAX
}

/// Un valor de RDSEED; reintenta (la fuente se agota con lecturas seguidas) y desiste a las 128.
fn rdseed64() -> Option<u64> {
    for _ in 0..128 {
        let v: u64;
        let ok: u8;
        // SAFETY: sólo se llama si CPUID anuncia RDSEED; escribe dos registros y las banderas.
        unsafe { core::arch::asm!("rdseed {v}", "setc {ok}", v = out(reg) v, ok = out(reg_byte) ok, options(nomem, nostack)) };
        if ok == 1 && plausible(v) {
            return Some(v);
        }
        core::hint::spin_loop();
    }
    None
}

/// Un valor de RDRAND; Intel recomienda 10 reintentos antes de dar la unidad por rota.
fn rdrand64() -> Option<u64> {
    for _ in 0..10 {
        let v: u64;
        let ok: u8;
        // SAFETY: sólo se llama si CPUID anuncia RDRAND; escribe dos registros y las banderas.
        unsafe { core::arch::asm!("rdrand {v}", "setc {ok}", v = out(reg) v, ok = out(reg_byte) ok, options(nomem, nostack)) };
        if ok == 1 && plausible(v) {
            return Some(v);
        }
    }
    None
}

/// 64 bits de jitter: lo que tarda en ciclos un trabajo corto varía con cachés, TLB,
/// interrupciones y el otro hilo del núcleo. Cada medida se pliega con una rotación.
fn tsc_jitter() -> u64 {
    let mut acc = crate::time::pit::read_tsc_now();
    let mut work = acc | 1;
    for i in 0..64u32 {
        let t0 = crate::time::pit::read_tsc_now();
        for _ in 0..(8 + (work & 7)) {
            work = core::hint::black_box(work.rotate_left(5) ^ work.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        }
        let t1 = crate::time::pit::read_tsc_now();
        acc = acc.rotate_left(7 + i % 5) ^ t1.wrapping_sub(t0) ^ work;
    }
    acc
}
