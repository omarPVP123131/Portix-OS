//! Regresión dirigida de reclamación: MADV_DONTNEED presente/protegida y MAP_FIXED+POPULATE.
use core::ffi::c_void;
use std::io::{self, Write};
use std::ptr;

const PAGE: usize = 4096;
const PROT_NONE: i32 = 0;
const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_PRIVATE: i32 = 0x02;
const MAP_FIXED: i32 = 0x10;
const MAP_ANONYMOUS: i32 = 0x20;
const MAP_POPULATE: i32 = 0x8000;
const MADV_DONTNEED: i32 = 4;
const MAP_FAILED: *mut c_void = usize::MAX as *mut c_void;

unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn madvise(addr: *mut c_void, len: usize, advice: i32) -> i32;
}

fn check_zero(label: &str, p: *mut u8) -> bool {
    let got = unsafe { ptr::read_volatile(p) };
    if got != 0 {
        println!("[T033-TLB-RECLAIM-FAIL] {label}: esperado=0 observado={got}");
        false
    } else {
        println!("[T033-TLB-RECLAIM] {label}: cero tras materializar");
        true
    }
}

fn map_populated() -> *mut u8 {
    let p = unsafe {
        mmap(ptr::null_mut(), PAGE, PROT_READ | PROT_WRITE,
             MAP_PRIVATE | MAP_ANONYMOUS | MAP_POPULATE, -1, 0) as *mut u8
    };
    if p as *mut c_void == MAP_FAILED { ptr::null_mut() } else { p }
}

fn main() {
    let mut ok = true;

    // Marco presente: el marco debe volver sólo después de retirar/invalidatear la PTE.
    let p1 = map_populated();
    if p1.is_null() { println!("[T033-TLB-RECLAIM-FAIL] mmap presente"); std::process::exit(1); }
    unsafe { ptr::write_volatile(p1, 0x5a); }
    if unsafe { madvise(p1.cast(), PAGE, MADV_DONTNEED) } != 0 {
        println!("[T033-TLB-RECLAIM-FAIL] madvise página presente"); std::process::exit(1);
    }
    ok &= check_zero("madvise presente", p1);
    unsafe { munmap(p1.cast(), PAGE); }

    // Marco protegido/no presente en la PTE: mismo orden de reclamación.
    let p2 = map_populated();
    if p2.is_null() { println!("[T033-TLB-RECLAIM-FAIL] mmap protegida"); std::process::exit(1); }
    unsafe { ptr::write_volatile(p2, 0x77); }
    if unsafe { mprotect(p2.cast(), PAGE, PROT_NONE) } != 0
        || unsafe { madvise(p2.cast(), PAGE, MADV_DONTNEED) } != 0
        || unsafe { mprotect(p2.cast(), PAGE, PROT_READ | PROT_WRITE) } != 0 {
        println!("[T033-TLB-RECLAIM-FAIL] mprotect/madvise protegido"); std::process::exit(1);
    }
    ok &= check_zero("madvise protegido", p2);
    unsafe { munmap(p2.cast(), PAGE); }

    // MAP_FIXED ansioso reemplaza una PTE protegida con marco y difiere su
    // liberación hasta que termina el lote con acuse de shootdown.
    let p3 = map_populated();
    if p3.is_null() { println!("[T033-TLB-RECLAIM-FAIL] mmap MAP_FIXED"); std::process::exit(1); }
    unsafe { ptr::write_volatile(p3, 0x6b); }
    if unsafe { mprotect(p3.cast(), PAGE, PROT_NONE) } != 0 {
        println!("[T033-TLB-RECLAIM-FAIL] mprotect antes de MAP_FIXED"); std::process::exit(1);
    }
    let p3b = unsafe {
        mmap(p3.cast(), PAGE, PROT_READ | PROT_WRITE,
             MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED | MAP_POPULATE, -1, 0) as *mut u8
    };
    if p3b as *mut c_void == MAP_FAILED || p3b != p3 {
        println!("[T033-TLB-RECLAIM-FAIL] MAP_FIXED no devolvió la dirección solicitada"); std::process::exit(1);
    }
    ok &= check_zero("MAP_FIXED protegido", p3b);
    unsafe { munmap(p3b.cast(), PAGE); }

    let _ = io::stdout().flush();
    if ok { println!("[T033-TLB-RECLAIM-PASS] MADV presente/protegido y MAP_FIXED: 3/3"); }
    else { std::process::exit(1); }
}
