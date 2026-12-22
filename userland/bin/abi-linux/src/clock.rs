// userland/bin/abi-linux/src/clock.rs — `abi-linux clock` (T-103).
//
// Un binario de Linux sin privilegios no cambia la hora: settimeofday (164) y clock_settime
// (227) se traducen desde T-103 y dan EPERM sin root; la hora no se mueve.

use linux_rt::println;
use linux_rt::sys::{self, call};

const SETTIMEOFDAY: u64 = 164;
const CLOCK_SETTIME: u64 = 227;

pub fn check() -> i32 {
    // SAFETY: setresuid y geteuid no tocan memoria; `ts` y `tv` son un `struct timespec` y
    // un `struct timeval` del proceso que el núcleo sólo lee.
    let (su, euid, cs, st, a, b) = unsafe {
        let su = call(sys::SETRESUID, 1001, 1001, 1001);
        let euid = sys::call0(sys::GETEUID);
        let a = sys::clock_gettime(0).map_or(0, |t| t.0);
        let ts = [a + 86_400, 0i64];
        let cs = call(CLOCK_SETTIME, 0, ts.as_ptr() as u64, 0);
        let tv = [a + 86_400, 0i64];
        let st = call(SETTIMEOFDAY, tv.as_ptr() as u64, 0, 0);
        let b = sys::clock_gettime(0).map_or(0, |t| t.0);
        (su, euid, cs, st, a, b)
    };
    println!("[ABI-LINUX] setresuid(1001)={} euid={}: clock_settime={} settimeofday={} hora antes={} despues={}",
        su, euid, cs, st, a, b);
    if su == 0 && euid == 1001 && cs == -1 && st == -1 && b - a <= 2 {
        println!("[LINUX-ABI-CLOCK-PASS] binario de Linux sin privilegios: EPERM en settimeofday y clock_settime, la hora no se mueve");
        0
    } else {
        println!("[LINUX-ABI-CLOCK-FAIL] un binario de Linux sin privilegios cambia la hora o la llamada no responde como Linux");
        1
    }
}
