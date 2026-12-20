use core::fmt::Write;
use core::panic::PanicInfo;
use crate::syscall;

/// Búfer fijo para formatear el mensaje sin montículo (el pánico puede venir
/// de un fallo del asignador). Lo que no quepa se corta.
struct LineBuffer {
    buf: [u8; 256],
    len: usize,
}

impl Write for LineBuffer {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let b = s.as_bytes();
        let n = b.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&b[..n]);
        self.len += n;
        Ok(())
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // [2.2.0] Antes sólo salía «fatal error» si el mensaje llevaba formato
    // (índice fuera de rango, unwrap…): ahora el mensaje completo y el lugar.
    let mut l = LineBuffer { buf: [0; 256], len: 0 };
    let _ = write!(l, "[PANIC (Ring 3)] {}", info.message());
    if let Some(loc) = info.location() {
        let _ = write!(l, " en {}:{}:{}", loc.file(), loc.line(), loc.column());
    }
    let _ = l.write_str("\n");
    syscall::sys_write(2, l.buf.as_ptr(), l.len);
    syscall::sys_exit(1)
}
