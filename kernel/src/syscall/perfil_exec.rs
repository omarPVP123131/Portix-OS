//! [2.2.0] Reparto del tiempo de `execve` (ciclos TSC acumulados, sólo de las
//! llamadas que terminan bien) para /proc/perfil_exec. Fases en el orden de `FASES`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use core::sync::atomic::{AtomicU64, Ordering};
pub const N: usize = 12;
pub const FASES: [&str; N] = ["ruta", "abrir", "elf", "espacio", "segmentos", "interprete",
                              "argumentos", "pila", "publicar", "simbolos", "cr3", "liberar"];
#[allow(clippy::declare_interior_mutable_const)]
const CERO: AtomicU64 = AtomicU64::new(0);
pub static CICLOS: [AtomicU64; N] = [CERO; N];
pub static EXECS: AtomicU64 = AtomicU64::new(0);
pub static CICLOS_TOTAL: AtomicU64 = AtomicU64::new(0);
/// Bytes del ejecutable abiertos (tamaño del fichero).
pub static BYTES_LEIDOS: AtomicU64 = AtomicU64::new(0);
/// Salidas de proceso que liberaron su espacio de direcciones, y sus ciclos.
pub static SALIDAS: AtomicU64 = AtomicU64::new(0);
pub static CICLOS_SALIDA_LIBERAR: AtomicU64 = AtomicU64::new(0);
/// Forks completados y sus ciclos (copia del espacio incluida).
pub static FORKS: AtomicU64 = AtomicU64::new(0);
pub static CICLOS_FORK: AtomicU64 = AtomicU64::new(0);
/// Reparto interno de `segmentos` (todas las cargas de imagen, también la
/// del intérprete): páginas, y ciclos de traducir, asignar marco, mapear,
/// contar referencia, copiar del ELF y rellenar ceros.
pub const SEG: [&str; 7] = ["paginas", "traducir", "asignar", "mapear", "retener", "copiar", "ceros"];
pub static SEG_CICLOS: [AtomicU64; 7] = [CERO; 7];
/// Ciclo de vida alrededor de `execve`, por ranura `pid % 64` (TSC de la
/// marca anterior; 0 = sin marca): fin de `fork` → inicio de `execve`
/// ("hijo"), fin de `execve` → salida ("vida": el programa, con sus
/// syscalls y fallos de página) y zombi publicado → recogido ("recoger").
pub static MARCA_FORK: [AtomicU64; 64] = [CERO; 64];
pub static MARCA_EXEC: [AtomicU64; 64] = [CERO; 64];
pub static MARCA_ZOMBI: [AtomicU64; 64] = [CERO; 64];
pub const TRAMOS: [&str; 3] = ["hijo", "vida", "recoger"];
pub static TRAMO_N: [AtomicU64; 3] = [CERO; 3];
pub static TRAMO_CICLOS: [AtomicU64; 3] = [CERO; 3];
/// Reparto del tramo "vida": syscalls que hizo el programa (por número,
/// ciclos de la envoltura completa, espera del BKL incluida), la espera del
/// BKL aparte y lo que tarda la salida (entrada de exit_group → zombi). Se
/// acumula por ranura y sólo pasa al global cuando el tramo se cierra, así
/// un proceso largo (el shell, el propio banco) no ensucia la media.
pub const VS: usize = 16;
pub const SC_MAX: usize = 512;
pub static VIDA_NUM: [[AtomicU64; VS]; 64] = [const { [CERO; VS] }; 64];
pub static VIDA_N: [[AtomicU64; VS]; 64] = [const { [CERO; VS] }; 64];
pub static VIDA_CIC: [[AtomicU64; VS]; 64] = [const { [CERO; VS] }; 64];
pub static VIDA_BKL: [AtomicU64; 64] = [CERO; 64];
pub static MARCA_SALIDA: [AtomicU64; 64] = [CERO; 64];
pub static SC_N: [AtomicU64; SC_MAX] = [CERO; SC_MAX];
pub static SC_CICLOS: [AtomicU64; SC_MAX] = [CERO; SC_MAX];
pub static VIDA_SYS_N: AtomicU64 = AtomicU64::new(0);
pub static VIDA_SYS_CICLOS: AtomicU64 = AtomicU64::new(0);
pub static VIDA_BKL_CICLOS: AtomicU64 = AtomicU64::new(0);
pub static VIDA_SALIDA_N: AtomicU64 = AtomicU64::new(0);
pub static VIDA_SALIDA_CICLOS: AtomicU64 = AtomicU64::new(0);
/// [2.2.0] /proc/sys/portix/perfil_vida. El reparto por syscall cuesta en
/// CADA syscall Linux tres `rdtsc` y tres sumas atómicas (con KVM en Intel,
/// buena parte de los ~300 ciclos de la envoltura de getppid): sólo lo
/// enciende quien lo va a leer (`portix-bench forkexec`).
pub static VIDA_ACTIVA: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[inline] pub fn vida_activa() -> bool { VIDA_ACTIVA.load(Ordering::Relaxed) }
/// Una syscall de `pid` (ya terminada) durante su "vida".
pub fn syscall_en_vida(pid: u64, num: u64, ciclos: u64, bkl: u64) {
    let r = (pid % 64) as usize;
    if MARCA_EXEC[r].load(Ordering::Relaxed) == 0 { return; }
    let clave = num + 1;
    for j in 0..VS {
        let k = VIDA_NUM[r][j].load(Ordering::Relaxed);
        if k == clave || k == 0 {
            if k == 0 { VIDA_NUM[r][j].store(clave, Ordering::Relaxed); }
            sumar(&VIDA_N[r][j], 1);
            sumar(&VIDA_CIC[r][j], ciclos);
            break;
        }
    }
    sumar(&VIDA_BKL[r], bkl);
}
/// Entrada en exit_group/exit: marca para el reparto de la salida.
pub fn entrar_salida(pid: u64) {
    let r = (pid % 64) as usize;
    if MARCA_EXEC[r].load(Ordering::Relaxed) != 0 { MARCA_SALIDA[r].store(tsc(), Ordering::Relaxed); }
}
/// Vacía la ranura `r`; con `publicar`, la suma a los globales.
fn vaciar_vida(r: usize, publicar: bool, ahora: u64) {
    for j in 0..VS {
        let k = VIDA_NUM[r][j].swap(0, Ordering::Relaxed);
        let n = VIDA_N[r][j].swap(0, Ordering::Relaxed);
        let c = VIDA_CIC[r][j].swap(0, Ordering::Relaxed);
        if publicar && k != 0 && ((k - 1) as usize) < SC_MAX {
            sumar(&SC_N[(k - 1) as usize], n);
            sumar(&SC_CICLOS[(k - 1) as usize], c);
            sumar(&VIDA_SYS_N, n);
            sumar(&VIDA_SYS_CICLOS, c);
        }
    }
    let b = VIDA_BKL[r].swap(0, Ordering::Relaxed);
    let t = MARCA_SALIDA[r].swap(0, Ordering::Relaxed);
    if publicar {
        sumar(&VIDA_BKL_CICLOS, b);
        if t != 0 && ahora > t { sumar(&VIDA_SALIDA_N, 1); sumar(&VIDA_SALIDA_CICLOS, ahora - t); }
    }
}
/// Fallos de página (todos) y sus ciclos dentro del manejador.
/// [2.2.0] Por CPU: se suman en cada fallo y la línea global rebotaba.
pub static FALLOS_PAGINA: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static CICLOS_FALLOS_PAGINA: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
/// Pone la marca de `pid` en `marcas` y, si había una en `previas`,
/// acumula el tramo `i` desde ella.
pub fn tramo(previas: Option<(&[AtomicU64; 64], usize)>, pid: u64, marcas: Option<&[AtomicU64; 64]>) {
    let ahora = tsc();
    let r = (pid % 64) as usize;
    if let Some((prev, i)) = previas {
        let t = prev[r].swap(0, Ordering::Relaxed);
        if t != 0 && ahora > t {
            sumar(&TRAMO_N[i], 1);
            sumar(&TRAMO_CICLOS[i], ahora - t);
        }
        if i == 1 { vaciar_vida(r, t != 0 && ahora > t, ahora); }
    }
    if let Some(m) = marcas { m[r].store(ahora, Ordering::Relaxed); }
}
#[inline] pub fn tsc() -> u64 { crate::time::pit::read_tsc_now() }
#[inline] pub fn sumar(c: &AtomicU64, v: u64) { c.fetch_add(v, Ordering::Relaxed); }
/// Marcas de una llamada: `marcar(i)` cierra la fase `i` desde la marca anterior.
pub struct Marcas { t0: u64, ultima: u64, fases: [u64; N] }
impl Marcas {
    pub fn nueva() -> Marcas { let t = tsc(); Marcas { t0: t, ultima: t, fases: [0; N] } }
    #[inline] pub fn marcar(&mut self, i: usize) { let t = tsc(); self.fases[i] += t.wrapping_sub(self.ultima); self.ultima = t; }
    pub fn publicar(&self, pid: u64) {
        // Tramo "hijo": del fin del fork al principio de este execve.
        let r = (pid % 64) as usize;
        let t = MARCA_FORK[r].swap(0, Ordering::Relaxed);
        if t != 0 && self.t0 > t { sumar(&TRAMO_N[0], 1); sumar(&TRAMO_CICLOS[0], self.t0 - t); }
        vaciar_vida(r, false, 0);
        MARCA_EXEC[r].store(tsc(), Ordering::Relaxed);
        for (i, c) in CICLOS.iter().enumerate() { sumar(c, self.fases[i]); }
        sumar(&EXECS, 1);
        sumar(&CICLOS_TOTAL, tsc().wrapping_sub(self.t0));
    }
}
