// T-027 / Defecto 24: ¿`madvise(MADV_DONTNEED)` pisa la protección que acaba de
// conceder `mprotect`?
//
// La traza original: HotSpot aborta a ratos con SIGSEGV en `push rbp` —la
// PRIMERA escritura de una función— sobre la pila de un hilo. glibc recicla las
// pilas del caché con `madvise(MADV_DONTNEED)` y HotSpot pone/levanta la guarda
// con `mprotect`. Los dos caminos tocan la MISMA PTE.
//
// El agujero que se quiere medir: `mprotect_page` toma `cerrojo_pte`, pero
// `sys_madvise` hace leer-decidir-escribir SIN cerrojo (`translate` lee la
// protección, `unmap_page` retira la entrada y `mapear_perezosa` reinstala una
// reserva perezosa con ESA protección leída antes). Si el `madvise` leyó la
// entrada mientras estaba en PROT_NONE (protección 0) y su escritura cae
// DESPUÉS de que `mprotect(PROT_READ|PROT_WRITE)` devolviera el acceso, la
// página queda perezosa con protección 0: no escribible y sin recuperación
// hasta otro `mprotect`. Eso es exactamente «la pila del hilo no se puede
// escribir» y el `push rbp` que revienta.
//
// Diseño de la prueba:
//   * NADIE escribe en el rango mientras dura la carrera, así que un fallo
//     NUNCA puede ser legítimo (no hay ventana con PROT_NONE desde el punto de
//     vista del dueño: el hilo de mprotect termina siempre en RW).
//   * Tras la carrera NO se llama a `mprotect` "de reparación": una auditoría
//     monohilo escribe las 32 páginas y comprueba lo escrito. Si alguna falla o
//     se pierde, la entrada quedó corrupta.
//   * La auditoría es monohilo y secuencial: el resultado no depende de la
//     suerte del planificador.
//
// Casos:
//   A) monohilo: mprotect(NONE) -> madvise(DONTNEED) -> mprotect(RW) -> escribir.
//      Comprueba el camino protegida->perezosa->presente sin concurrencia.
//   B) dos hilos: uno hace pares mprotect(NONE);mprotect(RW) y el otro
//      madvise(DONTNEED), sobre el mismo rango. Después, auditoría monohilo.
//
// Compilar: rustc -O -C target-feature=+crt-static -C strip=symbols \
//           scripts/sondas/t027_madvise.rs -o build/packages/t11

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn mprotect(addr: *mut u8, len: usize, prot: i32) -> i32;
    fn madvise(addr: *mut u8, len: usize, advice: i32) -> i32;
    fn signal(sig: i32, h: usize) -> usize;
    fn write(fd: i32, buf: *const u8, n: usize) -> isize;
    fn _exit(code: i32) -> !;
}

const PAGINA: usize = 4096;
const PAGINAS: usize = 32;
const PROT_NONE: i32 = 0;
const PROT_RW: i32 = 3;
const MAP_PRIVATE_ANON: i32 = 0x02 | 0x20;
const MADV_DONTNEED: i32 = 4;
const MAP_FAILED: isize = -1;

/// Fase en la que se produjo el fallo: el manejador la publica para poder
/// atribuir el `[SIG]` del núcleo a un punto concreto del fixture.
static FASE: AtomicU32 = AtomicU32::new(0);
const FASE_A: u32 = 1;
const FASE_B_CARRERA: u32 = 2;
const FASE_B_AUDITORIA: u32 = 3;
const FASE_B_FIN: u32 = 4;

extern "C" fn manejador(_sig: i32, _info: usize, _uc: usize) {
    let msg: &[u8] = match FASE.load(Ordering::Relaxed) {
        FASE_A => b"[T11-FALLO] caso=A secuencial NONE->DONTNEED->RW: la pagina no quedo escribible\n",
        FASE_B_CARRERA => b"[T11-FALLO] caso=B durante la carrera (no deberia haber fallos)\n",
        FASE_B_AUDITORIA => b"[T11-FALLO] caso=B AUDITORIA: madvise piso el mprotect (defecto 24)\n",
        FASE_B_FIN => b"[T11-FALLO] caso=B despues de la auditoria\n",
        _ => b"[T11-FALLO] fase desconocida\n",
    };
    unsafe {
        let _ = write(2, msg.as_ptr(), msg.len());
        _exit(86);
    }
}

/// Escribe y relee las 32 páginas. Monohilo: si algo falla aquí, la entrada de
/// página quedó mal de verdad (no es una ventana de PROT_NONE).
fn auditar(base: *mut u8, etiqueta: u32) -> usize {
    let mut malas = 0usize;
    for i in 0..PAGINAS {
        let d = unsafe { base.add(i * PAGINA) };
        let v = (0x51 + i as u8) & 0xFF;
        unsafe {
            core::ptr::write_volatile(d, v);
            let leido = core::ptr::read_volatile(d);
            if leido != v {
                malas += 1;
            }
        }
    }
    let _ = etiqueta;
    malas
}

fn nuevo_rango() -> *mut u8 {
    let len = PAGINA * PAGINAS;
    let p = unsafe { mmap(core::ptr::null_mut(), len, PROT_RW, MAP_PRIVATE_ANON, -1, 0) };
    if p as isize == MAP_FAILED {
        println!("[T11-FAIL] mmap falló");
        std::process::exit(1);
    }
    p
}

fn main() {
    let rondas: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(15);
    let ciclos: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(20);
    unsafe {
        signal(11, manejador as usize);
    }
    println!("[T11] inicio rondas={} ciclos={} paginas={}", rondas, ciclos, PAGINAS);

    // ── Caso A: el ciclo completo, monohilo ────────────────────────────────
    FASE.store(FASE_A, Ordering::Relaxed);
    let base = nuevo_rango();
    let len = PAGINA * PAGINAS;
    for v in 0..rondas {
        unsafe {
            if mprotect(base, len, PROT_NONE) != 0 {
                println!("[T11-FAIL] caso=A mprotect(NONE) rc!=0 en v={}", v);
                std::process::exit(1);
            }
            let rc = madvise(base, len, MADV_DONTNEED);
            if rc != 0 {
                println!("[T11-FAIL] caso=A madvise rc={} en v={}", rc, v);
                std::process::exit(1);
            }
            if mprotect(base, len, PROT_RW) != 0 {
                println!("[T11-FAIL] caso=A mprotect(RW) rc!=0 en v={}", v);
                std::process::exit(1);
            }
        }
        let malas = auditar(base, FASE_A);
        if malas > 0 {
            println!("[T11-FALLO] caso=A: {} escrituras perdidas en v={}", malas, v);
            std::process::exit(1);
        }
        if v % 5 == 0 {
            println!("[T11] caso=A vuelta {}/{} ok", v, rondas);
        }
    }
    println!("[T11] caso=A ok: NONE->DONTNEED->RW deja la pagina escribible en {} vueltas", rondas);

    // ── Caso B: la carrera mprotect vs madvise, sin escritores ─────────────
    let base = nuevo_rango();
    let parar = Arc::new(AtomicBool::new(false));
    for ronda in 0..rondas {
        FASE.store(FASE_B_CARRERA, Ordering::Relaxed);
        // El rango empieza escribible y materializado.
        unsafe { mprotect(base, len, PROT_RW); }
        let _ = auditar(base, FASE_B_CARRERA);

        let p1 = parar.clone();
        let h_mprotect = {
            let base = base as usize;
            std::thread::spawn(move || {
                // Pares NONE;RW: la ÚLTIMA operación de este hilo deja RW.
                for _ in 0..ciclos {
                    if p1.load(Ordering::Relaxed) { break; }
                    unsafe {
                        let _ = mprotect(base as *mut u8, PAGINA * PAGINAS, PROT_NONE);
                        let _ = mprotect(base as *mut u8, PAGINA * PAGINAS, PROT_RW);
                    }
                }
            })
        };
        let p2 = parar.clone();
        let h_madvise = {
            let base = base as usize;
            std::thread::spawn(move || {
                for _ in 0..ciclos {
                    if p2.load(Ordering::Relaxed) { break; }
                    unsafe {
                        let _ = madvise(base as *mut u8, PAGINA * PAGINAS, MADV_DONTNEED);
                    }
                }
            })
        };
        let _ = h_mprotect.join();
        let _ = h_madvise.join();
        // Sin mprotect de reparación: si madvise pisó el RW, se ve aquí.
        FASE.store(FASE_B_AUDITORIA, Ordering::Relaxed);
        let malas = auditar(base, FASE_B_AUDITORIA);
        if malas > 0 {
            println!("[T11-FALLO] caso=B ronda {}: {} páginas no escribibles tras la carrera", ronda, malas);
            std::process::exit(1);
        }
        if ronda % 5 == 0 {
            println!("[T11] caso=B ronda {}/{} ok", ronda, rondas);
        }
    }
    FASE.store(FASE_B_FIN, Ordering::Relaxed);

    println!(
        "[T11-PASS] {} vueltas secuenciales + {} rondas de carrera mprotect/madvise sin un solo fallo ni escritura perdida",
        rondas, rondas
    );
}
