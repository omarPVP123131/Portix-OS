//! Salida con formato sin montículo: cada `print!` se compone en un búfer de la pila y sale con
//! un solo `write` (lo que no quepa en 512 bytes sale antes, en otro `write`).

use core::fmt::{self, Write};

pub struct LineBuffer {
    buf: [u8; 512],
    len: usize,
    fd: u64,
}

impl LineBuffer {
    pub const fn new() -> Self {
        LineBuffer { buf: [0; 512], len: 0, fd: 1 }
    }

    pub fn flush(&mut self, fd: u64) {
        let mut done = 0;
        while done < self.len {
            let n = crate::sys::write(fd, &self.buf[done..self.len]);
            if n <= 0 {
                break;
            }
            done += n as usize;
        }
        self.len = 0;
    }
}

impl Write for LineBuffer {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &b in s.as_bytes() {
            if self.len == self.buf.len() {
                let fd = self.fd;
                self.flush(fd);
            }
            self.buf[self.len] = b;
            self.len += 1;
        }
        Ok(())
    }
}

#[doc(hidden)]
pub fn _print(args: fmt::Arguments) {
    let mut line = LineBuffer::new();
    let _ = line.write_fmt(args);
    line.flush(1);
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => ($crate::io::_print(core::format_args!($($arg)*)));
}

#[macro_export]
macro_rules! println {
    () => ($crate::print!("\n"));
    ($($arg:tt)*) => ($crate::print!("{}\n", core::format_args!($($arg)*)));
}

/// El argumento `i` de argv como bytes (vacío si no está).
pub fn arg(argc: i32, argv: *const *const u8, i: usize) -> &'static [u8] {
    if argv.is_null() || i >= argc.max(0) as usize {
        return &[];
    }
    // SAFETY: el núcleo deja en argv `argc` punteros a cadenas terminadas en 0 que viven todo
    // el proceso (están en su pila inicial).
    unsafe {
        let p = *argv.add(i);
        if p.is_null() {
            return &[];
        }
        let mut n = 0usize;
        while *p.add(n) != 0 {
            n += 1;
        }
        core::slice::from_raw_parts(p, n)
    }
}

/// Número decimal del argumento `i` (None si falta o no es un número sin signo).
pub fn arg_number(argc: i32, argv: *const *const u8, i: usize) -> Option<u64> {
    let a = arg(argc, argv, i);
    if a.is_empty() {
        return None;
    }
    let mut v = 0u64;
    for &c in a {
        if !c.is_ascii_digit() {
            return None;
        }
        v = v.checked_mul(10)?.checked_add((c - b'0') as u64)?;
    }
    Some(v)
}
