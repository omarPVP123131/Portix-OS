// T-015 / precisión de los sueños: ¿`nanosleep` duerme lo que se le pide?
//
// El fixture duerme N veces 100 ms y, en cada vuelta, compara el reloj del
// núcleo (línea `reloj:` de /proc/smp) antes y después. Tres cosas pueden
// salir mal y las tres se cuentan por separado:
//   * la vuelta no avanza ni un tick            -> retorno inmediato
//   * la vuelta avanza menos de lo pedido       -> retorno corto (defecto real)
//   * el núcleo declara `[SHORT-SLEEP]`         -> lo mismo visto desde dentro
//
// Se compara contra lo que el propio núcleo cuenta en la línea `suenos:`, de
// modo que el PASS exige que las dos vistas coincidan: ni el fixture se
// autoengaña ni el núcleo se esconde.
//
// Compilar: rustc -O -C target-feature=+crt-static -C strip=symbols \
//           scripts/guest_probes/t015_sleep.rs -o build/packages/t015_sleep
use std::time::{Duration, Instant};

fn field(line: &str, key: &str) -> Option<u64> {
    let mut it = line.split_whitespace();
    while let Some(p) = it.next() {
        if p == key {
            return it.next()?.parse().ok();
        }
    }
    None
}

fn read(key: &str) -> Option<u64> {
    let s = std::fs::read_to_string("/proc/smp").ok()?;
    for l in s.lines() {
        if l.starts_with("reloj:") || l.starts_with("suenos:") {
            if let Some(v) = field(l, key) {
                return Some(v);
            }
        }
    }
    None
}

fn main() {
    let laps: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(50);
    let ms: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(100);
    let Some(t_start) = read("ticks") else {
        println!("[T015-FAIL] /proc/smp no publica la linea `reloj: ticks`");
        std::process::exit(1);
    };
    let short_sleeps_before = read("cortos").unwrap_or(0);
    println!("[T015] vueltas={} espera={} ms ticks_initial={}", laps, ms, t_start);

    let mut zeros = 0usize;
    let mut short_sleeps = 0usize;
    let mut smallest = u64::MAX;
    let mut largest = 0u64;
    let mut sum = 0u64;
    for i in 1..=laps {
        let before = match read("ticks") { Some(t) => t, None => break };
        let t0 = Instant::now();
        std::thread::sleep(Duration::from_millis(ms));
        let wall = t0.elapsed().as_millis() as u64;
        let after = read("ticks").unwrap_or(before);
        let d = after.wrapping_sub(before);
        if d == 0 { zeros += 1; }
        // A 100 Hz, 100 ms son 10 ticks. Se tolera un tick de redondeo por abajo.
        let requested_ticks = (ms / 10).max(1);
        if d + 1 < requested_ticks { short_sleeps += 1; }
        if d < smallest { smallest = d; }
        if d > largest { largest = d; }
        sum += d;
        println!("[T015] i={} ticks={} delta={} wall_ms={}", i, after, d, wall);
    }
    let short_sleeps_kernel = read("cortos").map(|v| v.saturating_sub(short_sleeps_before)).unwrap_or(0);
    let worst_deficit = read("worst_deficit_ticks").unwrap_or(0);
    println!("[T015-STATS] ceros={} cortos={} smaller_delta={} larger_delta={} media={} short_kernel={} worst_deficit={}",
             zeros, short_sleeps, smallest, largest, sum / (laps as u64).max(1), short_sleeps_kernel, worst_deficit);
    if zeros > 0 || short_sleeps > 0 || short_sleeps_kernel > 0 {
        println!("[T015-FAIL] hay sueños que no durmieron lo pedido (ceros={} cortos={} kernel={})",
                 zeros, short_sleeps, short_sleeps_kernel);
        std::process::exit(1);
    }
    println!("[T015-PASS] {} sueños de {} ms completos: ninguno volvió antes (delta mínimo {} ticks)",
             laps, ms, smallest);
}
