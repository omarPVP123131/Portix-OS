//! [2.2.0] Reparto del tiempo de `execve` (ciclos TSC acumulados, sólo de las
//! llamadas que terminan bien) para /proc/perfil_exec. Fases en el orden de `PHASES`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use core::sync::atomic::{AtomicU64, Ordering};
pub const N: usize = 12;
pub const PHASES: [&str; N] = ["ruta", "abrir", "elf", "espacio", "segmentos", "interprete",
                              "argumentos", "pila", "publicar", "simbolos", "cr3", "liberar"];
#[allow(clippy::declare_interior_mutable_const)]
const ZERO: AtomicU64 = AtomicU64::new(0);
pub static CYCLES: [AtomicU64; N] = [ZERO; N];
pub static EXECS: AtomicU64 = AtomicU64::new(0);
pub static TOTAL_CYCLES: AtomicU64 = AtomicU64::new(0);
/// Bytes del ejecutable abiertos (tamaño del fichero).
pub static BYTES_READ: AtomicU64 = AtomicU64::new(0);
/// Salidas de proceso que liberaron su espacio de direcciones, y sus ciclos.
pub static EXITS: AtomicU64 = AtomicU64::new(0);
pub static EXIT_RELEASE_CYCLES: AtomicU64 = AtomicU64::new(0);
/// Forks completados y sus ciclos (copia del espacio incluida).
pub static FORKS: AtomicU64 = AtomicU64::new(0);
pub static FORK_CYCLES: AtomicU64 = AtomicU64::new(0);
/// Reparto interno de `segmentos` (todas las cargas de imagen, también la
/// del intérprete): páginas, y ciclos de traducir, asignar marco, mapear,
/// contar referencia, copiar del ELF y rellenar ceros.
pub const SEG: [&str; 7] = ["paginas", "traducir", "asignar", "mapear", "retener", "copiar", "ceros"];
pub static SEG_CYCLES: [AtomicU64; 7] = [ZERO; 7];
/// Ciclo de vida alrededor de `execve`, por ranura `pid % 64` (TSC de la
/// marca anterior; 0 = sin marca): fin de `fork` → inicio de `execve`
/// ("hijo"), fin de `execve` → salida ("vida": el programa, con sus
/// syscalls y fallos de página) y zombi publicado → recogido ("recoger").
pub static FORK_MARK: [AtomicU64; 64] = [ZERO; 64];
pub static EXEC_MARK: [AtomicU64; 64] = [ZERO; 64];
pub static ZOMBIE_MARK: [AtomicU64; 64] = [ZERO; 64];
pub const BUCKETS: [&str; 3] = ["hijo", "vida", "recoger"];
pub static BUCKET_N: [AtomicU64; 3] = [ZERO; 3];
pub static BUCKET_CYCLES: [AtomicU64; 3] = [ZERO; 3];
/// Reparto del tramo "vida": syscalls que hizo el programa (por número,
/// ciclos de la envoltura completa, espera del BKL incluida), la espera del
/// BKL aparte y lo que tarda la salida (entrada de exit_group → zombi). Se
/// acumula por ranura y sólo pasa al global cuando el tramo se cierra, así
/// un proceso largo (el shell, el propio banco) no ensucia la media.
pub const VS: usize = 16;
pub const SC_MAX: usize = 512;
pub static LIFE_NUM: [[AtomicU64; VS]; 64] = [const { [ZERO; VS] }; 64];
pub static LIFE_N: [[AtomicU64; VS]; 64] = [const { [ZERO; VS] }; 64];
pub static LIFE_CYC: [[AtomicU64; VS]; 64] = [const { [ZERO; VS] }; 64];
pub static LIFE_BKL: [AtomicU64; 64] = [ZERO; 64];
pub static EXIT_MARK: [AtomicU64; 64] = [ZERO; 64];
pub static SC_N: [AtomicU64; SC_MAX] = [ZERO; SC_MAX];
pub static SC_CYCLES: [AtomicU64; SC_MAX] = [ZERO; SC_MAX];
pub static LIFE_SYS_N: AtomicU64 = AtomicU64::new(0);
pub static LIFE_SYS_CYCLES: AtomicU64 = AtomicU64::new(0);
pub static LIFE_BKL_CYCLES: AtomicU64 = AtomicU64::new(0);
pub static LIFE_EXIT_N: AtomicU64 = AtomicU64::new(0);
pub static LIFE_EXIT_CYCLES: AtomicU64 = AtomicU64::new(0);
/// [2.2.0] /proc/sys/portix/perfil_vida. El reparto por syscall cuesta en
/// CADA syscall Linux tres `rdtsc` y tres sumas atómicas (con KVM en Intel,
/// buena parte de los ~300 ciclos de la envoltura de getppid): sólo lo
/// enciende quien lo va a leer (`portix-bench forkexec`).
pub static LIFE_ACTIVE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[inline] pub fn life_active() -> bool { LIFE_ACTIVE.load(Ordering::Relaxed) }
/// Una syscall de `pid` (ya terminada) durante su "vida".
pub fn syscall_in_life(pid: u64, num: u64, cycles: u64, bkl: u64) {
    let r = (pid % 64) as usize;
    if EXEC_MARK[r].load(Ordering::Relaxed) == 0 { return; }
    let key = num + 1;
    for j in 0..VS {
        let k = LIFE_NUM[r][j].load(Ordering::Relaxed);
        if k == key || k == 0 {
            if k == 0 { LIFE_NUM[r][j].store(key, Ordering::Relaxed); }
            add(&LIFE_N[r][j], 1);
            add(&LIFE_CYC[r][j], cycles);
            break;
        }
    }
    add(&LIFE_BKL[r], bkl);
}
/// Entrada en exit_group/exit: marca para el reparto de la salida.
pub fn enter_exit(pid: u64) {
    let r = (pid % 64) as usize;
    if EXEC_MARK[r].load(Ordering::Relaxed) != 0 { EXIT_MARK[r].store(tsc(), Ordering::Relaxed); }
}
/// Vacía la ranura `r`; con `publish`, la suma a los globales.
fn clear_life(r: usize, publish: bool, now: u64) {
    for j in 0..VS {
        let k = LIFE_NUM[r][j].swap(0, Ordering::Relaxed);
        let n = LIFE_N[r][j].swap(0, Ordering::Relaxed);
        let c = LIFE_CYC[r][j].swap(0, Ordering::Relaxed);
        if publish && k != 0 && ((k - 1) as usize) < SC_MAX {
            add(&SC_N[(k - 1) as usize], n);
            add(&SC_CYCLES[(k - 1) as usize], c);
            add(&LIFE_SYS_N, n);
            add(&LIFE_SYS_CYCLES, c);
        }
    }
    let b = LIFE_BKL[r].swap(0, Ordering::Relaxed);
    let t = EXIT_MARK[r].swap(0, Ordering::Relaxed);
    if publish {
        add(&LIFE_BKL_CYCLES, b);
        if t != 0 && now > t { add(&LIFE_EXIT_N, 1); add(&LIFE_EXIT_CYCLES, now - t); }
    }
}
/// Fallos de página (todos) y sus ciclos dentro del manejador.
/// [2.2.0] Por CPU: se suman en cada fallo y la línea global rebotaba.
pub static PAGE_FAULTS: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static PAGE_FAULT_CYCLES: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
/// Pone la marca de `pid` en `marks` y, si había una en `previous_ones`,
/// acumula el tramo `i` desde ella.
pub fn bucket(previous_ones: Option<(&[AtomicU64; 64], usize)>, pid: u64, marks: Option<&[AtomicU64; 64]>) {
    let now = tsc();
    let r = (pid % 64) as usize;
    if let Some((prev, i)) = previous_ones {
        let t = prev[r].swap(0, Ordering::Relaxed);
        if t != 0 && now > t {
            add(&BUCKET_N[i], 1);
            add(&BUCKET_CYCLES[i], now - t);
        }
        if i == 1 { clear_life(r, t != 0 && now > t, now); }
    }
    if let Some(m) = marks { m[r].store(now, Ordering::Relaxed); }
}
#[inline] pub fn tsc() -> u64 { crate::time::pit::read_tsc_now() }
#[inline] pub fn add(c: &AtomicU64, v: u64) { c.fetch_add(v, Ordering::Relaxed); }
/// Marcas de una llamada: `mark(i)` cierra la fase `i` desde la marca anterior.
pub struct Marks { t0: u64, last: u64, phases: [u64; N] }
impl Marks {
    pub fn new() -> Marks { let t = tsc(); Marks { t0: t, last: t, phases: [0; N] } }
    #[inline] pub fn mark(&mut self, i: usize) { let t = tsc(); self.phases[i] += t.wrapping_sub(self.last); self.last = t; }
    pub fn publish(&self, pid: u64) {
        // Tramo "hijo": del fin del fork al principio de este execve.
        let r = (pid % 64) as usize;
        let t = FORK_MARK[r].swap(0, Ordering::Relaxed);
        if t != 0 && self.t0 > t { add(&BUCKET_N[0], 1); add(&BUCKET_CYCLES[0], self.t0 - t); }
        clear_life(r, false, 0);
        EXEC_MARK[r].store(tsc(), Ordering::Relaxed);
        for (i, c) in CYCLES.iter().enumerate() { add(c, self.phases[i]); }
        add(&EXECS, 1);
        add(&TOTAL_CYCLES, tsc().wrapping_sub(self.t0));
    }
}
