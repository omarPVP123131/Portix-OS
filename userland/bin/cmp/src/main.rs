#![no_std]
#![no_main]

extern crate alloc;

use portix_rt::println;

/// Lector con búfer: compara por bytes aunque cada `read` devuelva un tamaño
/// distinto (tuberías). Antes se comparaban lecturas de 512 bytes y, si una
/// tubería devolvía menos, `cmp` declaraba EOF en ficheros iguales.
struct Lector {
    fd: i32,
    buf: [u8; 4096],
    pos: usize,
    len: usize,
    eof: bool,
}

impl Lector {
    fn new(fd: i32) -> Self {
        Lector { fd, buf: [0; 4096], pos: 0, len: 0, eof: false }
    }

    fn siguiente(&mut self) -> Option<u8> {
        if self.pos == self.len {
            if self.eof { return None; }
            let n = portix_rt::syscall::sys_read(self.fd, self.buf.as_mut_ptr(), self.buf.len());
            if n <= 0 {
                self.eof = true;
                return None;
            }
            self.pos = 0;
            self.len = n as usize;
        }
        let b = self.buf[self.pos];
        self.pos += 1;
        Some(b)
    }
}

fn argumento(argv: *const *const u8, i: usize) -> Option<&'static str> {
    let p = unsafe { *argv.add(i) };
    if p.is_null() { return None; }
    let mut l = 0;
    while unsafe { *p.add(l) } != 0 { l += 1; }
    core::str::from_utf8(unsafe { core::slice::from_raw_parts(p, l) }).ok()
}

/// "-" es la entrada estándar (`ls | cmp - lista.txt`).
fn abrir(ruta: &str) -> Option<i32> {
    if ruta == "-" { return Some(0); }
    let mut c = alloc::string::String::from(ruta);
    c.push('\0');
    let fd = portix_rt::syscall::sys_open(c.as_ptr(), 0);
    if fd < 0 { None } else { Some(fd as i32) }
}

#[no_mangle]
pub fn main(argc: usize, argv: *const *const u8) -> i32 {
    if argv.is_null() || argc < 2 {
        println!("Uso: cmp <archivo1> [archivo2]   (\"-\" o sin archivo2: entrada estandar)");
        return 2;
    }
    let (Some(s1), s2) = (argumento(argv, 1), if argc >= 3 { argumento(argv, 2) } else { Some("-") }) else {
        return 2;
    };
    let Some(s2) = s2 else { return 2 };
    if s1 == "-" && s2 == "-" {
        println!("cmp: los dos argumentos son la entrada estandar");
        return 2;
    }
    let Some(fd1) = abrir(s1) else {
        println!("cmp: no se puede abrir '{}'", s1);
        return 2;
    };
    let Some(fd2) = abrir(s2) else {
        if fd1 != 0 { let _ = portix_rt::syscall::sys_close(fd1); }
        println!("cmp: no se puede abrir '{}'", s2);
        return 2;
    };

    let mut a = Lector::new(fd1);
    let mut b = Lector::new(fd2);
    let mut byte_idx = 1usize;
    let mut line_idx = 1usize;
    let resultado = loop {
        match (a.siguiente(), b.siguiente()) {
            (None, None) => break 0,
            (Some(x), Some(y)) => {
                if x != y {
                    println!("{} {} difieren: byte {}, linea {}", s1, s2, byte_idx, line_idx);
                    break 1;
                }
                if x == b'\n' { line_idx += 1; }
                byte_idx += 1;
            }
            (None, Some(_)) => {
                println!("cmp: EOF en {} tras el byte {}", s1, byte_idx - 1);
                break 1;
            }
            (Some(_), None) => {
                println!("cmp: EOF en {} tras el byte {}", s2, byte_idx - 1);
                break 1;
            }
        }
    };
    if fd1 != 0 { let _ = portix_rt::syscall::sys_close(fd1); }
    if fd2 != 0 { let _ = portix_rt::syscall::sys_close(fd2); }
    resultado
}
