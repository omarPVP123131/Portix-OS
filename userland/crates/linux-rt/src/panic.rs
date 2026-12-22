//! Pánico: el mensaje y el lugar al fd 2 y `exit_group(101)`, todo por la puerta `syscall`.

use core::fmt::Write;
use core::panic::PanicInfo;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let mut line = crate::io::LineBuffer::new();
    let _ = write!(line, "[PANIC (linux-rt)] {}", info.message());
    if let Some(loc) = info.location() {
        let _ = write!(line, " en {}:{}:{}", loc.file(), loc.line(), loc.column());
    }
    let _ = line.write_str("\n");
    line.flush(2);
    crate::sys::exit_group(101)
}
