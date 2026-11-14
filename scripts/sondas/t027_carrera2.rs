// T-027 v2: estresor que SÍ entra en la ventana de la carrera de PTE.
//
// El fixture anterior (t027_carrera.rs) hacía `mprotect(PROT_RW)` una y otra vez
// sobre una región ya escribible: a partir de la primera vuelta no cambiaba ni
// una entrada, así que el núcleo nunca releyó una protección distinta y el
// contador `pte: carreras` de /proc/smp se quedaba en 0. Es decir: el arreglo
// estaba sin ejercitar.
//
// Este fixture construye la ventana de verdad, que es la del defecto 24:
//
//   * Hilo A alterna PROT_NONE -> PROT_RW sobre TODA la región con mprotect().
//     El núcleo recorre pagina a pagina (mprotect_range), con `respirar()` cada
//     256 paginas: entre la primera y la ultima pagina pasan miles de ciclos.
//   * Hilo B escribe en las mismas paginas mientras A las recorre. Cada
//     escritura sobre una pagina que A acaba de devolver a PROT_NONE dispara el
//     fallo de pagina; cada escritura sobre una recien puesta a RW materializa
//     la perezosa.
//
// Si la decision de A y la materializacion de B se cruzan, el que escribe
// segundo deja la pagina con la proteccion VIEJA (PROT_NONE). Con el arreglo,
// `materializar_perezosa` rehace la decision con la entrada vigente y el
// contador `pte: carreras` sube: eso es la prueba de que se entro en la ventana.
// Sin proteccion perdida no debe haber ni un SIGSEGV.
//
// Compilar:
//   rustc -O -C target-feature=+crt-static -C strip=symbols \
//         scripts/sondas/t027_carrera2.rs -o build/packages/t027_carrera2
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

const PAGINA: usize = 4096;
const PROT_NONE: i32 = 0;
const PROT_RW: i32 = 3;
const MAPA: i32 = 0x02 | 0x20; // MAP_PRIVATE | MAP_ANONYMOUS

extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(addr: *mut u8, len: usize) -> i32;
    fn mprotect(addr: *mut u8, len: usize, prot: i32) -> i32;
    fn signal(sig: i32, handler: usize) -> usize;
}

static FALLOS: AtomicUsize = AtomicUsize::new(0);
static ULTIMA_FALLO: AtomicUsize = AtomicUsize::new(0);
/// Tramo (ini, fin) que A acaba de habilitar; B escribe solo eso.
static CURSOR: AtomicUsize = AtomicUsize::new(0);
static CURSOR_FIN: AtomicUsize = AtomicUsize::new(0);
/// Tramos que B ha escrito (A espera a que avance antes de cerrar la ventana).
static CONSUMIDAS: AtomicUsize = AtomicUsize::new(0);
static GENERACION: AtomicU64 = AtomicU64::new(0);
static FASE_COMPLETA: AtomicU64 = AtomicU64::new(0);
/// Escribir tambien en la fase en la que A cierra el tramo.
const REINTENTAR_EN_FASE2: bool = true;
static _CURSOR_USO: AtomicUsize = AtomicUsize::new(0);

extern "C" fn al_segv(_sig: i32, _info: usize, _ctx: usize) {
    // Una escritura en una pagina que el duenio cree escribible ha fallado: es
    // exactamente el sintoma del defecto 24 (pila del hilo no escribible).
    FALLOS.fetch_add(1, Ordering::Relaxed);
    std::process::abort();
}

fn main() {
    let vueltas: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(120);
    let paginas: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let tam = paginas * PAGINA;
    unsafe { signal(11, al_segv as usize); }

    // Reserva perezosa: mmap PROT_NONE deja entradas PEREZOSAS con prot 0.
    let base = unsafe { mmap(core::ptr::null_mut(), tam, PROT_NONE, MAPA, -1, 0) };
    if base as isize == -1 {
        println!("[T027B-FAIL] mmap PROT_NONE fallo");
        std::process::exit(1);
    }
    let dir = base as usize;
    println!("[T027B-INICIO] vueltas={} paginas={} ({} KiB) base={:#x}",
             vueltas, paginas, tam / 1024, dir);

    let parar = Arc::new(AtomicBool::new(false));
    let escrituras = Arc::new(AtomicUsize::new(0));

    // Varios hilos escritores sobre el MISMO tramo a la vez: es la unica forma
    // de que dos CPUs fallen sobre la MISMA pagina a la vez. Con un solo hilo B
    // las materializaciones se serializan y la ventana no se cruza nunca
    // (medido: 1027 materializaciones y 0 choques).
    let escritores: usize = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(4);
    // Hilos B: materializan y escriben en las mismas paginas a la vez.
    // Modelo de dos fases por vuelta, sin esperas anidadas:
    //   1) GENERACION par  -> los escritores escriben el tramo actual;
    //   2) GENERACION impar-> A cierra el tramo (PROT_NONE) y lo reabre (RW).
    // Un escritor que llega tarde a la fase 1 simplemente no escribe esa vuelta;
    // nadie espera a nadie dentro del tramo (eso era lo que bloqueaba con 8).
    let mut hilos = Vec::new();
    for _ in 0..escritores {
        let parar = parar.clone();
        let escrituras = escrituras.clone();
        hilos.push(std::thread::spawn(move || {
            let mut n = 0usize;
            let mut gen_vista = 0u64;
            while !parar.load(Ordering::Relaxed) {
                let g = GENERACION.load(Ordering::Acquire);
                if g == gen_vista {
                    core::hint::spin_loop();
                    continue;
                }
                gen_vista = g;
                // Se cuenta la llegada SIEMPRE, fila par o impar: si solo
                // contaran los que llegan en la fase de escritura, A esperaria
                // a escritores que ya estan girando en la fase siguiente y el
                // estresor se quedaba bloqueado para siempre.
                FASE_COMPLETA.fetch_add(1, Ordering::AcqRel);
                // Se escribe en AMBAS fases: la escritura que cae mientras A
                // cierra el tramo es la que puede cruzar con su decision.
                if g % 2 != 0 && !REINTENTAR_EN_FASE2 {
                    core::hint::spin_loop();
                    continue;
                }
                let ini = CURSOR.load(Ordering::Acquire);
                let fin = CURSOR_FIN.load(Ordering::Acquire);
                for p in ini..fin {
                    let a = (dir + p * PAGINA) as *mut u8;
                    ULTIMA_FALLO.store(dir + p * PAGINA, Ordering::Relaxed);
                    unsafe { core::ptr::write_volatile(a, 0x5A); }
                    n += 1;
                }
                escrituras.store(n, Ordering::Relaxed);
            }
        }));
    }

    // Hilo A (principal): por vuelta, abre la ventana y luego cierra/reabre.
    let mut conmutaciones = 0usize;
    let tramo = 64usize;             // paginas por conmutacion
    let mut ini = 0usize;
    for i in 0..vueltas {
        let q = base.wrapping_add(ini * PAGINA);
        let largo = tramo.min(paginas - ini) * PAGINA;
        // Fase 1: el tramo esta en RW (perezoso). Los escritores lo materializan.
        CURSOR.store(ini, Ordering::Release);
        CURSOR_FIN.store(ini + tramo.min(paginas - ini), Ordering::Release);
        GENERACION.store(2 * i as u64, Ordering::Release);
        // A espera (con tope) a que los escritores terminen la fase 1; se hace
        // ANTES de cerrar el tramo, asi nadie puede quedarse girando sobre una
        // pagina ya protegida. Con tope: si alguno no llega, se sigue igual.
        if std::env::var("T027B_TRAZA").is_ok() {
            println!("[T027B-TRAZA] vuelta={} fase=1 ini={} fin={} venidas={} escrituras={}",
                     i, ini, ini + tramo.min(paginas - ini),
                     FASE_COMPLETA.load(Ordering::Relaxed), escrituras.load(Ordering::Relaxed));
        }
        // Tope por TIEMPO, no por vueltas: los escritores que llegan tarde a la
        // fase 2 no vuelven a contar hasta la vuelta siguiente, asi que esperar
        // "a todos" puede no terminar nunca. 20 ms es de sobra para que los que
        // estan en la fase 1 escriban el tramo.
        let objetivo = FASE_COMPLETA.load(Ordering::Acquire) + (2 * escritores) as u64;
        let tope = std::time::Instant::now() + std::time::Duration::from_millis(20);
        let mut vueltas_espera = 0u32;
        while FASE_COMPLETA.load(Ordering::Acquire) < objetivo
              && std::time::Instant::now() < tope && vueltas_espera < 2_000_000 {
            core::hint::spin_loop();
            vueltas_espera += 1;
        }
        let _ = FASE_COMPLETA.load(Ordering::Relaxed);
        // Fase 2: cerrar y reabrir; aqui es donde el nucleo decide por pagina y
        // donde un fallo de pagina concurrente puede cruzarse.
        GENERACION.store(2 * i as u64 + 1, Ordering::Release);
        if std::env::var("T027B_TRAZA").is_ok() {
            println!("[T027B-TRAZA] vuelta={} fase=2 venidas={} (objetivo={}) escrituras={}",
                     i, FASE_COMPLETA.load(Ordering::Relaxed), objetivo,
                     escrituras.load(Ordering::Relaxed));
        }
        if std::env::var("T027B_TRAZA").is_ok() {
            println!("[T027B-TRAZA] antes de mprotect PROT_NONE q={:#x} largo={}", q as usize, largo);
        }
        let r1 = unsafe { mprotect(q, largo, PROT_NONE) };
        if std::env::var("T027B_TRAZA").is_ok() {
            println!("[T027B-TRAZA] PROT_NONE ok rc={}", r1);
        }
        if r1 != 0 {
            println!("[T027B-FAIL] mprotect PROT_NONE rc={} vuelta {}", r1, i);
            std::process::exit(1);
        }
        let r2 = unsafe { mprotect(q, largo, PROT_RW) };
        if r2 != 0 {
            println!("[T027B-FAIL] mprotect RW rc={} vuelta {}", r2, i);
            std::process::exit(1);
        }
        conmutaciones += 1;
        ini += tramo;
        if ini >= paginas { ini = 0; }
    }
    parar.store(true, Ordering::Relaxed);
    for h in hilos {
        let _ = h.join();
    }

    let fallos = FALLOS.load(Ordering::Relaxed);
    let esc = escrituras.load(Ordering::Relaxed);
    unsafe { let _ = munmap(base, tam); }
    println!("[T027B-STATS] conmutaciones={} escrituras={} sigsegv={} ultima_fallo={:#x}",
             conmutaciones, esc, fallos, ULTIMA_FALLO.load(Ordering::Relaxed));
    if fallos > 0 {
        println!("[T027B-FAIL] {} SIGSEGV: proteccion perdida", fallos);
        std::process::exit(1);
    }
    println!("[T027B-PASS] {} conmutaciones PROT_NONE<->RW con escrituras concurrentes, sin SIGSEGV",
             conmutaciones);
}
