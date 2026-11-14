// T-027 / Defecto 24: ¿el fallo cae en la PILA del hilo que escribe?
//
// `t9` caso `none_rw` abortó dos hilos con
//   EC=0x6 (escritura a página NO presente, usuario)  PTE=...PROTEGIDA, prot=0
//   CR2=0x300010451000  — 260 MB por ENCIMA del rango de datos (0x300000003000).
// Eso no es la región que el fixture escribe: huele a PILA de hilo. Este fixture
// publica, por hilo, dónde están su RSP y sus datos, para poder atribuir el CR2
// del núcleo a una región concreta.
//
// Compilar: rustc -O -C target-feature=+crt-static -C strip=symbols \
//           scripts/sondas/t027_donde.rs -o build/packages/t12

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn mprotect(addr: *mut u8, len: usize, prot: i32) -> i32;
    fn write(fd: i32, buf: *const u8, n: usize) -> isize;
}

const PAGINA: usize = 4096;
const PAGINAS: usize = 32;
const MAP_PRIVATE_ANON: i32 = 0x02 | 0x20;

fn linea(pref: &str, a: u64, b: u64) {
    let mut s = String::new();
    s.push_str(pref);
    s.push_str(&format!(" a=0x{:x} b=0x{:x}\n", a, b));
    unsafe { write(1, s.as_ptr() as *const u8, s.len()); }
}

fn main() {
    let len = PAGINA * PAGINAS;
    let base = unsafe { mmap(core::ptr::null_mut(), len, 3, MAP_PRIVATE_ANON, -1, 0) };
    let dir = base as usize;
    linea("[T12] datos", dir as u64, (dir + len) as u64);

    let stack_principal: usize;
    unsafe { core::arch::asm!("mov {}, rsp", out(reg) stack_principal) };
    linea("[T12] pila_principal", stack_principal as u64, 0);

    let parar = Arc::new(AtomicBool::new(false));
    let n = Arc::new(AtomicU64::new(0));
    let mut h = Vec::new();
    for i in 0..2 {
        let p = parar.clone();
        let c = n.clone();
        h.push(std::thread::spawn(move || {
            let mut local = 0u8;
            let rsp: usize;
            unsafe { core::arch::asm!("mov {}, rsp", out(reg) rsp) };
            let mut s = String::new();
            s.push_str(&format!(
                "[T12] hilo{} rsp=0x{:x} local=0x{:x}\n",
                i, rsp, &mut local as *mut u8 as usize
            ));
            unsafe { write(1, s.as_ptr() as *const u8, s.len()); }
            let mut k = 0u64;
            while !p.load(Ordering::Relaxed) {
                for j in 0..PAGINAS {
                    unsafe { core::ptr::write_volatile((dir + j * PAGINA) as *mut u8, 0x5A) };
                }
                k += 1;
                c.store(k, Ordering::Relaxed);
            }
        }));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    for _ in 0..100 {
        unsafe {
            mprotect(base, len, 0);
            mprotect(base, len, 3);
        }
    }
    parar.store(true, Ordering::Relaxed);
    for x in h { let _ = x.join(); }
    linea("[T12-FIN] escrituras", n.load(Ordering::Relaxed), 0);
}
