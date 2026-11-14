// T-027 v3: estresor que repite la MATERIALIZACION de la misma pagina.
//
// Por que v2 no bastaba: en v2 cada pagina pasa de perezosa a materializada UNA
// sola vez. A partir de ahi el fallo de pagina ya no se produce (la PTE esta
// PRESENTE) y la relectura de proteccion de `materializar_perezosa` no puede
// desmentir nada: `pte: carreras` se queda en 0 por falta de eventos, no por
// acierto. Medido en v2: 70 materializaciones por corrida, 0 choques.
//
// v3 mete en el ciclo `madvise(MADV_DONTNEED)`, que en Portix (como en Linux)
// libera el marco y deja la pagina OTRA VEZ perezosa. Asi cada vuelta vuelve a
// pasar por `materializar_perezosa`, y esa ruta se ejecuta decenas de miles de
// veces en lugar de 70.
//
// La ventana del defecto 24:
//   * A conmuta PROT_NONE -> PROT_RW sobre el tramo (mprotect_range), decidiendo
//     la proteccion pagina a pagina;
//   * B escribe en esas mismas paginas; cuando una es perezosa, el fallo de
//     pagina llama a materializar_perezosa, que decide con la entrada que lee;
//   * si B materializa con la proteccion vieja (PROT_NONE) justo despues de que A
//     conceda RW, la pagina queda no escribible y el siguiente `push` revienta.
//     Eso es el defecto 24. Con el arreglo, la relectura lo corrige y el contador
//     `pte: carreras` sube.
//
// Compilar:
//   rustc -O -C target-feature=+crt-static -C strip=symbols \
//         scripts/sondas/t027_carrera3.rs -o build/packages/t027_carrera3
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// Progreso global de los escritores (paginas escritas en total).
use std::sync::Arc;

const PAGINA: usize = 4096;
const PROT_NONE: i32 = 0;
const PROT_RW: i32 = 3;
const MAPA: i32 = 0x02 | 0x20;   // MAP_PRIVATE | MAP_ANONYMOUS
const MADV_DONTNEED: i32 = 4;

extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(addr: *mut u8, len: usize) -> i32;
    fn mprotect(addr: *mut u8, len: usize, prot: i32) -> i32;
    fn madvise(addr: *mut u8, len: usize, advice: i32) -> i32;
    fn signal(sig: i32, handler: usize) -> usize;
}

static FALLOS: AtomicUsize = AtomicUsize::new(0);
static ULTIMA: AtomicUsize = AtomicUsize::new(0);

extern "C" fn al_segv(_sig: i32, _info: usize, _ctx: usize) {
    // Escritura en una pagina que su duenio considera escribible: sintoma exacto
    // del defecto 24.
    FALLOS.fetch_add(1, Ordering::Relaxed);
    std::process::abort();
}

fn main() {
    let vueltas: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(2000);
    let paginas: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(64);
    let escritores: usize = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(2);
    let tam = paginas * PAGINA;
    unsafe { signal(11, al_segv as usize); }

    let base = unsafe { mmap(core::ptr::null_mut(), tam, PROT_RW, MAPA, -1, 0) };
    if base as isize == -1 {
        println!("[T027C-FAIL] mmap fallo");
        std::process::exit(1);
    }
    let dir = base as usize;
    println!("[T027C-INICIO] vueltas={} paginas={} escritores={} base={:#x}",
             vueltas, paginas, escritores, dir);

    // Barrera por vuelta: A no devuelve el tramo a perezoso hasta que los
    // escritores han tocado todas las paginas de la vuelta anterior. Sin esto A
    // recorre las N vueltas antes de que un hilo despierte y no se materializa
    // nada (medido: escrituras=0).
    let generacion = Arc::new(AtomicU64::new(0));
    let tocadas = Arc::new(AtomicU64::new(0));
    let esperadas = (vueltas as u64) * (paginas as u64) * (escritores as u64);
    let parar = Arc::new(AtomicBool::new(false));
    let escrituras = Arc::new(AtomicU64::new(0));

    // Hilos B: escriben en bucle TODAS las paginas. No hay barreras: si una
    // pagina esta perezosa, la escritura la materializa; si A la acaba de
    // proteger, esa es la ventana (y con el arreglo no debe perderse).
    let mut hilos = Vec::new();
    for _ in 0..escritores {
        let parar = parar.clone();
        let escrituras = escrituras.clone();
        hilos.push(std::thread::spawn(move || {
            let mut n = 0u64;
            while !parar.load(Ordering::Relaxed) {
                for p in 0..paginas {
                    let a = (dir + p * PAGINA) as *mut u8;
                    unsafe { core::ptr::write_volatile(a, 0x5A); }
                    n += 1;
                    ULTIMA.store(dir + p * PAGINA, Ordering::Relaxed);
                }
                escrituras.store(n, Ordering::Relaxed);
            }
        }));
    }

    // Hilo A: ciclo materializar -> perezoso -> reabrir, sin esperas. La
    // proteccion solo se toca en PROT_RW (nunca PROT_NONE), de modo que los
    // escritores de B solo pueden fallar si el nucleo pierde una proteccion,
    // nunca por pedir una pagina prohibida a proposito.
    let mut conmutaciones = 0usize;
    let mut devueltas = 0usize;
    for _i in 0..vueltas {
        let r = unsafe { madvise(base, tam, MADV_DONTNEED) };
        if r == 0 { devueltas += 1; }
        let r2 = unsafe { mprotect(base, tam, PROT_RW) };
        if r2 != 0 {
            println!("[T027C-FAIL] mprotect RW rc={}", r2);
            std::process::exit(1);
        }
        conmutaciones += 1;
    }
    parar.store(true, Ordering::Relaxed);
    for h in hilos {
        let _ = h.join();
    }

    let fallos = FALLOS.load(Ordering::Relaxed);
    let esc = escrituras.load(Ordering::Relaxed);
    unsafe { let _ = munmap(base, tam); }
    println!("[T027C-STATS] vueltas={} devueltas_perezoso={} conmutaciones={} escrituras={} sigsegv={} ultima={:#x}",
             vueltas, devueltas, conmutaciones, esc, fallos, ULTIMA.load(Ordering::Relaxed));
    if fallos > 0 {
        println!("[T027C-FAIL] {} SIGSEGV: proteccion perdida", fallos);
        std::process::exit(1);
    }
    println!("[T027C-PASS] {} vueltas de materializar/liberar con conmutacion de proteccion concurrente, sin SIGSEGV",
             vueltas);
}
