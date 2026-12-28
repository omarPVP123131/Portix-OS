//! Reloj de tiempo real CMOS (MC146818) — fecha/hora reales del hardware.
//!
//! [FRENTE B-2] Antes `gettimeofday` devolvía `1726000000 + uptime` (fecha
//! inventada). Ahora se lee el RTC por los puertos 0x70/0x71 al arrancar y el
//! tiempo de pared es `epoch_arranque + ticks/PIT_HZ`. Necesario para validar
//! la vigencia de certificados X.509 en el cliente TLS 1.3.

use core::sync::atomic::{AtomicBool, AtomicI64, Ordering};

/// [T-103] Tiempo de pared del instante cero del reloj monótono, en
/// nanosegundos Unix: CLOCK_REALTIME = `EPOCA_NS` + `pit::monotonic_ns()`.
/// Un solo atómico, así que `ajustar` (settimeofday/clock_settime) nunca deja
/// a un lector con segundos de un ajuste y nanosegundos de otro.
static EPOCH_NS: AtomicI64 = AtomicI64::new(0);
static EPOCH_READY: AtomicBool = AtomicBool::new(false);
const NS_PER_SEC: i64 = 1_000_000_000;

#[inline]
unsafe fn cmos_read(reg: u8) -> u8 {
    let v: u8;
    // Bit 7 = NMI deshabilitado durante la lectura.
    core::arch::asm!("out dx, al", in("dx") 0x70u16, in("al") (reg | 0x80), options(nomem, nostack));
    core::arch::asm!("in al, dx", in("dx") 0x71u16, out("al") v, options(nomem, nostack));
    v
}

fn bcd(v: u8) -> u8 { (v & 0x0F) + ((v >> 4) * 10) }

/// Días desde 1970-01-01 hasta la fecha dada (algoritmo civil de H. Hinnant).
pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let cycle400 = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - cycle400 * 400;
    let mp = (m + 9) % 12;
    let day_of_year = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + day_of_year;
    cycle400 * 146097 + doe - 719468
}

/// Lee una instantánea coherente del RTC (dos lecturas iguales, sin UIP).
fn read_raw() -> (u8, u8, u8, u8, u8, u16) {
    unsafe {
        loop {
            while cmos_read(0x0A) & 0x80 != 0 {}
            let a = (cmos_read(0x00), cmos_read(0x02), cmos_read(0x04), cmos_read(0x07), cmos_read(0x08), cmos_read(0x09), cmos_read(0x32));
            while cmos_read(0x0A) & 0x80 != 0 {}
            let b = (cmos_read(0x00), cmos_read(0x02), cmos_read(0x04), cmos_read(0x07), cmos_read(0x08), cmos_read(0x09), cmos_read(0x32));
            if a == b {
                let status_b = cmos_read(0x0B);
                let is_bcd = status_b & 0x04 == 0;
                let is_12h = status_b & 0x02 == 0;
                let conv = |v: u8| if is_bcd { bcd(v) } else { v };
                let (mut sec, mut min, hour_raw, mut day, mut mon, mut year, century) =
                    (conv(a.0), conv(a.1), a.2, conv(a.3), conv(a.4), conv(a.5) as u16, a.6);
                let pm = is_12h && (hour_raw & 0x80) != 0;
                let mut hour = conv(hour_raw & 0x7F);
                if is_12h { if pm { if hour != 12 { hour += 12; } } else if hour == 12 { hour = 0; } }
                let cent = if century != 0 { conv(century) as u16 } else { 20 };
                year += cent * 100;
                if sec > 59 { sec = 59; } if min > 59 { min = 59; }
                if day == 0 { day = 1; } if mon == 0 { mon = 1; }
                return (sec, min, hour, day, mon, year);
            }
        }
    }
}

/// Segundos Unix según el RTC (UTC asumido, como en QEMU `-rtc base=utc`).
pub fn read_epoch() -> i64 {
    let (s, mi, h, d, mo, y) = read_raw();
    days_from_civil(y as i64, mo as i64, d as i64) * 86400 + (h as i64) * 3600 + (mi as i64) * 60 + s as i64
}

/// Fija el epoch de arranque (llamar una vez tras inicializar el PIT).
pub fn init() {
    let e = read_epoch();
    // La época es la del cero del monótono: si `init` corre algo después del
    // arranque del PIT, se descuenta lo ya transcurrido.
    let epoch = e.saturating_mul(NS_PER_SEC) - crate::time::pit::monotonic_ns() as i64;
    publish_epoch(epoch);
    let (s, mi, h, d, mo, y) = read_raw();
    crate::drivers::serial::write_str("[RTC] CMOS: ");
    crate::drivers::serial::write_usize(y as usize); crate::drivers::serial::write_str("-");
    crate::drivers::serial::write_usize(mo as usize); crate::drivers::serial::write_str("-");
    crate::drivers::serial::write_usize(d as usize); crate::drivers::serial::write_str(" ");
    crate::drivers::serial::write_usize(h as usize); crate::drivers::serial::write_str(":");
    crate::drivers::serial::write_usize(mi as usize); crate::drivers::serial::write_str(":");
    crate::drivers::serial::write_usize(s as usize); crate::drivers::serial::write_str(" UTC epoch=");
    crate::drivers::serial::write_usize(e as usize); crate::drivers::serial::write_str("\n");
}

fn publish_epoch(epoch_ns: i64) {
    EPOCH_NS.store(epoch_ns, Ordering::SeqCst);
    EPOCH_READY.store(true, Ordering::SeqCst);
    crate::time::vdso::set_epoch(epoch_ns);
}

/// Tiempo de pared actual en segundos, a la resolución del tick (como
/// `__vdso_time`): lo usan las marcas de tiempo de los ficheros.
pub fn now_epoch() -> i64 {
    if !EPOCH_READY.load(Ordering::Acquire) { return read_epoch(); }
    let ns = EPOCH_NS.load(Ordering::Acquire)
        + (crate::time::pit::ticks() * crate::time::pit::NS_PER_TICK) as i64;
    ns.div_euclid(NS_PER_SEC)
}

/// [T-156] La base de época (`EPOCH_NS`): el instante de pared del tick cero.
/// Solo cambia en `adjust` (a diferencia de `now_epoch`, que crece con el
/// uptime). Los plazos absolutos sobre CLOCK_REALTIME se marcan contra esta
/// base para poder seguir los saltos de la hora sin moverse con el paso
/// normal del tiempo. 0 antes de `init`.
pub fn epoch_base_ns() -> i64 {
    EPOCH_NS.load(Ordering::Acquire)
}

/// [2.2.0] CLOCK_REALTIME en (segundos, nanosegundos): la época más el reloj
/// monótono, que ya tiene resolución de nanosegundos.
pub fn realtime() -> (i64, i64) {
    if !EPOCH_READY.load(Ordering::Acquire) { return (read_epoch(), 0); }
    let ns = EPOCH_NS.load(Ordering::Acquire) + crate::time::pit::monotonic_ns() as i64;
    (ns.div_euclid(NS_PER_SEC), ns.rem_euclid(NS_PER_SEC))
}

/// Mayor segundo Unix que se puede fijar: la época viaja al vDSO con 34 bits
/// de segundos (año 2514). Linux pone su tope algo antes de 2262.
pub const MAX_ADJUST_SECS: i64 = (1i64 << 34) - 1;

/// [T-103] Fija CLOCK_REALTIME (settimeofday/clock_settime). La comprobación de
/// privilegio la hace quien llama. Como Linux, no toca el CMOS (eso es
/// `hwclock`), y rechaza con -EINVAL una hora anterior al reloj monótono (la
/// época quedaría negativa) o fuera de rango.
pub fn adjust(seg: i64, nseg: i64) -> Result<(), i32> {
    if seg < 0 || seg > MAX_ADJUST_SECS || !(0..NS_PER_SEC).contains(&nseg) {
        return Err(-22);
    }
    let target = seg * NS_PER_SEC + nseg;
    let mono = crate::time::pit::monotonic_ns() as i64;
    if target < mono {
        return Err(-22);
    }
    publish_epoch(target - mono);
    Ok(())
}

/// Descompone un epoch Unix en (año, mes, día, hora, min, seg) UTC.
pub fn civil_from_epoch(e: i64) -> (i64, i64, i64, i64, i64, i64) {
    let days = e.div_euclid(86400);
    let rem = e.rem_euclid(86400);
    let z = days + 719468;
    let cycle400 = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - cycle400 * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + cycle400 * 400;
    let day_of_year = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let d = day_of_year - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}
