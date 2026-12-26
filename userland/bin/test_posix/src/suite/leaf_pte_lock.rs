//! [T-074, RFC-0008] TEST 5034: cerrojo de PTE por tabla de hojas.
//!
//! El cerrojo de actualización de PTE ya no es uno por espacio de direcciones
//! sino uno por TABLA DE HOJAS (por región de 2 MiB, RFC-0008 prop. 3): los
//! hilos de un proceso que materializan páginas de regiones distintas trabajan
//! en paralelo, y los de la misma tabla hoja se turnan sobre la misma página
//! de 4 KiB. La prueba REAL de la concurrencia: dos hilos CLONE_THREAD del
//! mismo proceso materializan a la vez (a) dos regiones alineadas a 2 MiB
//! distintas (hojas distintas, en paralelo) y (b) las dos mitades de UNA
//! región (la misma hoja, en serie), y las 512 páginas de cada tramo salen
//! con su patrón exacto: ni una página pisada, perdida o duplicada por la
//! carrera de escritura que el cerrojo ordena.

use crate::*;

pub(crate) fn run() {
    {
        use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
        use portix_rt::syscall as sc;

        const REGION_PAGES: usize = 512; // 2 MiB: UNA tabla de hojas completa
        const TWO_MIB: usize = 0x20_0000;
        #[repr(C, align(16))]
        struct ThreadStack([u8; 65536]);
        static mut STACK_A: ThreadStack = ThreadStack([0; 65536]);
        static mut STACK_B: ThreadStack = ThreadStack([0; 65536]);
        // Centinela 1: el núcleo no pone el ctid al crear (no hay
        // CLONE_PARENT_SETTID), sólo lo LIMPIA a 0 al salir del hilo
        // (CLONE_CHILD_CLEARTID). Con 0 inicial el "join" no esperaría nada.
        static TID_A: AtomicU32 = AtomicU32::new(1);
        static TID_B: AtomicU32 = AtomicU32::new(1);
        // El trabajo de cada hilo: base y páginas por separado. OJO: NO se
        // empaquetan en un u64 con `base << 32`: el mmap anónimo vive sobre
        // MMAP_BASE = 0x3000_0000_0000 y los bits >= 32 de la base se perderían
        // (el hilo escribiría en una dirección baja ajena). 0 = sin trabajo.
        static BASE_A: AtomicU64 = AtomicU64::new(0);
        static PAGES_A: AtomicU32 = AtomicU32::new(0);
        static BASE_B: AtomicU64 = AtomicU64::new(0);
        static PAGES_B: AtomicU32 = AtomicU32::new(0);
        const PAT_A: u8 = 0xA5;
        const PAT_B: u8 = 0x5A;

        const THREAD_FLAGS: u64 = 0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000 | 0x200000;
        // SAFETY: cada pila es sólo de su hilo; los ctid los pone a cero el
        // núcleo al salir (CLONE_CHILD_CLEARTID) y los cuerpos no vuelven.
        fn spawn(stack_top: u64, tid: &'static AtomicU32, body: extern "C" fn() -> !) -> i64 {
            unsafe { sc::clone_thread(THREAD_FLAGS, stack_top, tid.as_ptr() as *mut i32, 0, body) }
        }
        // Materializa las `pages` páginas de `base` escribiendo el patrón de la
        // primera palabra de cada página: un fallo de página por página, por la
        // vía anónima sin el cerrojo grande.
        fn touch(base: usize, pages: usize, pat: u8) {
            for i in 0..pages {
                let p = (base + i * 4096) as *mut u32;
                // SAFETY: `base` es el inicio de un mapeo anónimo que el
                // principal creó para este hilo (fase de hojas distintas) o le
                // toca la mitad contraria (misma hoja); la página `i` es suya.
                unsafe { p.write_volatile(u32::from(pat) ^ (i as u32).rotate_left(16)) };
            }
        }
        extern "C" fn body_a() -> ! {
            let base = BASE_A.load(Ordering::SeqCst) as usize;
            let pages = PAGES_A.load(Ordering::SeqCst) as usize;
            if base != 0 && pages != 0 { touch(base, pages, PAT_A); }
            sc::sys_exit_thread(0)
        }
        extern "C" fn body_b() -> ! {
            let base = BASE_B.load(Ordering::SeqCst) as usize;
            let pages = PAGES_B.load(Ordering::SeqCst) as usize;
            if base != 0 && pages != 0 { touch(base, pages, PAT_B); }
            sc::sys_exit_thread(0)
        }
        // Un mapeo anónimo de REGION_PAGES páginas alineado a 2 MiB (empieza en
        // el borde de una tabla de hojas: cada fase cubre hojas exactas) sobre
        // 2 MiB pedidos de más. Devuelve (puntero sin alinear, base alineada).
        fn mmap_aligned() -> (usize, usize) {
            let total = (REGION_PAGES + 512) * 4096;
            let p = sc::sys_mmap(0, total, 3, 0x22) as isize;
            if p <= 0 { return (0, 0); }
            let p = p as usize;
            let base = (p + TWO_MIB - 1) & !(TWO_MIB - 1);
            (p, base)
        }
        fn verify(base: usize, pages: usize, pat: u8) -> u32 {
            let mut bad = 0u32;
            for i in 0..pages {
                let p = (base + i * 4096) as *const u32;
                // SAFETY: la página quedó materializada por el hilo de su tramo
                // y el principal la comprueba tras la salida de los dos.
                let v = unsafe { p.read_volatile() };
                if v != u32::from(pat) ^ (i as u32).rotate_left(16) { bad += 1; }
            }
            bad
        }
        fn join_both() -> bool {
            let mut waits = 0;
            while (TID_A.load(Ordering::SeqCst) != 0 || TID_B.load(Ordering::SeqCst) != 0) && waits < 1500 {
                let ts = sc::Timespec { tv_sec: 0, tv_nsec: 5_000_000 };
                let _ = sc::sys_nanosleep(&ts, core::ptr::null_mut());
                waits += 1;
            }
            if TID_A.load(Ordering::SeqCst) != 0 || TID_B.load(Ordering::SeqCst) != 0 { return false; }
            // Margen para que el núcleo retire la ranura del hilo (modelo 4933):
            // las pilas y los ctid se reutilizan en la fase siguiente.
            let fifty = sc::Timespec { tv_sec: 0, tv_nsec: 50_000_000 };
            let _ = sc::sys_nanosleep(&fifty, core::ptr::null_mut());
            true
        }

        let mut f = 0u32;
        // ── Fase 1: dos regiones distintas (dos tablas de hoja) a la vez ──
        let (p1, a) = mmap_aligned();
        let (p2, b) = mmap_aligned();
        if a == 0 || b == 0 {
            if a == 0 { f |= 1; }
            if b == 0 { f |= 2; }
        } else {
            if (a >> 21) == (b >> 21) { f |= 4; } // la misma hoja: no ejercita el paralelo
            BASE_A.store(a as u64, Ordering::SeqCst);
            PAGES_A.store(REGION_PAGES as u32, Ordering::SeqCst);
            BASE_B.store(b as u64, Ordering::SeqCst);
            PAGES_B.store(REGION_PAGES as u32, Ordering::SeqCst);
            TID_A.store(1, Ordering::SeqCst);
            TID_B.store(1, Ordering::SeqCst);
            let ta = spawn(unsafe { core::ptr::addr_of_mut!(STACK_A) as u64 + 65536 }, &TID_A, body_a);
            let tb = spawn(unsafe { core::ptr::addr_of_mut!(STACK_B) as u64 + 65536 }, &TID_B, body_b);
            if ta <= 0 || tb <= 0 { f |= 8; }
            if !join_both() { f |= 16; }
            if f & 16 == 0 {
                if verify(a, REGION_PAGES, PAT_A) != 0 { f |= 32; }
                if verify(b, REGION_PAGES, PAT_B) != 0 { f |= 64; }
            }
            let _ = sc::sys_munmap(p1, (REGION_PAGES + 512) * 4096);
            let _ = sc::sys_munmap(p2, (REGION_PAGES + 512) * 4096);
        }
        // ── Fase 2: UNA región, los dos hilos por mitades (la misma hoja) ──
        let (p3, c) = mmap_aligned();
        if c == 0 {
            f |= 128;
        } else {
            BASE_A.store(c as u64, Ordering::SeqCst);
            PAGES_A.store((REGION_PAGES / 2) as u32, Ordering::SeqCst);
            BASE_B.store((c + (REGION_PAGES / 2) * 4096) as u64, Ordering::SeqCst);
            PAGES_B.store((REGION_PAGES / 2) as u32, Ordering::SeqCst);
            TID_A.store(1, Ordering::SeqCst);
            TID_B.store(1, Ordering::SeqCst);
            let ta = spawn(unsafe { core::ptr::addr_of_mut!(STACK_A) as u64 + 65536 }, &TID_A, body_a);
            let tb = spawn(unsafe { core::ptr::addr_of_mut!(STACK_B) as u64 + 65536 }, &TID_B, body_b);
            if ta <= 0 || tb <= 0 { f |= 256; }
            if !join_both() { f |= 512; }
            if f & 512 == 0 {
                if verify(c, REGION_PAGES / 2, PAT_A) != 0 { f |= 1024; }
                if verify(c + (REGION_PAGES / 2) * 4096, REGION_PAGES / 2, PAT_B) != 0 { f |= 2048; }
            }
            let _ = sc::sys_munmap(p3, (REGION_PAGES + 512) * 4096);
        }
        if f == 0 {
            println!("[TEST 5034] cerrojo de PTE por tabla de hojas (RFC-0008 prop. 3): dos hilos del mismo proceso materializan a la vez dos regiones de 2 MiB (hojas distintas) y las dos mitades de una region (la misma hoja) y las 512 paginas de cada tramo salen con su patron exacto: ni una pagina pisada, perdida o duplicada");
        } else {
            println!("[TEST 5034] FAIL: f={:#x} (1/2/4 mapeos de fase 1, 8/16 hilos fase 1, 32/64 contenido fase 1, 128 mapeo fase 2, 256/512 hilos fase 2, 1024/2048 contenido fase 2)", f);
        }
    }
}
