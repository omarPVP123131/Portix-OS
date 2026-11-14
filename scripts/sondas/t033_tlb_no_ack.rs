//! Fault injection for TLB reclamation. Compile ONLY into a disposable image with
//! `--cfg portix_tlb_fault_test`; syscall 499 does not exist in production images.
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
    fn syscall(number: isize, ...) -> isize;
}

fn map_page() -> *mut u8 {
    let p = unsafe {
        mmap(ptr::null_mut(), PAGE, PROT_READ | PROT_WRITE,
             MAP_PRIVATE | MAP_ANONYMOUS | MAP_POPULATE, -1, 0) as *mut u8
    };
    if p as *mut c_void == MAP_FAILED { ptr::null_mut() } else { p }
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let p = map_page();
    if p.is_null() { println!("[T033-NOACK-FAIL] mmap"); std::process::exit(2); }
    unsafe { ptr::write_volatile(p, 0x5a); }

    if mode == "immediate" {
        println!("[T033-NOACK-TRIGGER] immediate/madvise");
        let _ = io::stdout().flush();
        if unsafe { syscall(499) } != 0 {
            println!("[T033-NOACK-FAIL] test syscall 499 no devolvió 0");
            std::process::exit(3);
        }
        let _ = unsafe { madvise(p.cast(), PAGE, MADV_DONTNEED) };
        println!("[T033-NOACK-RETURNED] madvise continuó tras shootdown sin acuse");
    } else if mode == "batch" {
        if unsafe { mprotect(p.cast(), PAGE, PROT_NONE) } != 0 {
            println!("[T033-NOACK-FAIL] mprotect"); std::process::exit(4);
        }
        println!("[T033-NOACK-TRIGGER] batch/MAP_FIXED");
        let _ = io::stdout().flush();
        if unsafe { syscall(499) } != 0 {
            println!("[T033-NOACK-FAIL] test syscall 499 no devolvió 0");
            std::process::exit(5);
        }
        let _ = unsafe {
            mmap(p.cast(), PAGE, PROT_READ | PROT_WRITE,
                 MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED | MAP_POPULATE, -1, 0)
        };
        println!("[T033-NOACK-RETURNED] MAP_FIXED liberó o continuó sin acuse");
    } else {
        println!("[T033-NOACK-FAIL] uso: immediate|batch");
        std::process::exit(6);
    }
    unsafe { munmap(p.cast(), PAGE); }
}
