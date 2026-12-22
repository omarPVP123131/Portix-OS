//! Lectura de números de `/proc/smp` (contadores del núcleo).

use linux_rt::sys;

/// Búfer de la lectura. Un solo hilo por proceso lee /proc/smp (los procesos de `scale` son
/// fork y el hilo de `failures_threads` no lo lee).
static mut BUF: [u8; 16384] = [0; 16384];

/// El número que sigue a `key` después de la primera aparición de `from` en /proc/smp
/// (0 si no se puede leer o no está).
pub(crate) fn smp_number(from: &str, key: &str) -> u64 {
    let fd = sys::open(b"/proc/smp\0", 0);
    if fd < 0 {
        return 0;
    }
    // SAFETY: un solo hilo por proceso usa el búfer (ver arriba).
    let buf = unsafe { &mut *core::ptr::addr_of_mut!(BUF) };
    let mut n = 0usize;
    while n < buf.len() {
        let r = sys::read(fd as u64, &mut buf[n..]);
        if r <= 0 {
            break;
        }
        n += r as usize;
    }
    sys::close(fd as u64);
    let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
    let text = match text.find(from) {
        Some(i) => &text[i..],
        None => return 0,
    };
    text.find(key)
        .and_then(|i| text[i + key.len()..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
        .unwrap_or(0)
}
