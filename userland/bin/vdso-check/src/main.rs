// userland/bin/vdso-check — Verificador del vDSO de Portix
//
// [2.2.0] Hace lo mismo que musl `__vdsosym`: busca AT_SYSINFO_EHDR en el auxv,
// recorre PT_DYNAMIC/DT_HASH/DT_SYMTAB/DT_STRTAB del ELF que el núcleo mapea y
// llama a `__vdso_clock_gettime`, `__vdso_gettimeofday` y `__vdso_time`. Comprueba:
//   - que cada lectura del vDSO cae entre dos lecturas por syscall (mismo reloj);
//   - que el reloj no retrocede, tampoco al cambiar de CPU (sched_setaffinity);
//   - los relojes que el vDSO no calcula (CPU, ids inválidos, ts NULL) siguen
//     dando lo mismo que el syscall;
//   - que la página de datos es de sólo lectura (un hijo que escribe muere con
//     SIGSEGV);
// e informa del coste por llamada frente al syscall.
//
// [T-103] `vdso-check ajuste` (como root): mueve CLOCK_REALTIME con las
// llamadas de Linux 227 (clock_settime, +3600,75 s) y 164 (settimeofday, para
// volver), y comprueba que el vDSO sigue la hora nueva con la fracción de
// segundo (la época viaja empaquetada en segundos y nanosegundos).
//
// 100% Rust no_std, sin libc.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU64, Ordering};
use portix_rt::println;

const AT_NULL: u64 = 0;
const AT_SYSINFO_EHDR: u64 = 33;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const DT_NULL: u64 = 0;
const DT_HASH: u64 = 4;
const DT_STRTAB: u64 = 5;
const DT_SYMTAB: u64 = 6;

const CLOCK_REALTIME: i32 = 0;
const CLOCK_MONOTONIC: i32 = 1;
const CLOCK_PROCESS_CPUTIME_ID: i32 = 2;
const CLOCK_BOOTTIME: i32 = 7;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Timespec { sec: i64, nsec: i64 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Timeval { sec: i64, usec: i64 }

type ClockGettime = extern "C" fn(i32, *mut Timespec) -> i32;
type Gettimeofday = extern "C" fn(*mut Timeval, *mut u64) -> i32;
type Time = extern "C" fn(*mut i64) -> i64;

#[inline]
unsafe fn linux_syscall(n: u64, a1: u64, a2: u64, a3: u64) -> i64 {
    let ret: i64;
    core::arch::asm!(
        "syscall",
        inlateout("rax") n as i64 => ret,
        in("rdi") a1,
        in("rsi") a2,
        in("rdx") a3,
        lateout("rcx") _,
        lateout("r11") _,
        options(nostack)
    );
    ret
}

fn sys_clock(clk: i32, ts: &mut Timespec) -> i64 {
    unsafe { linux_syscall(228, clk as u64, ts as *mut Timespec as u64, 0) }
}

fn ns(ts: &Timespec) -> u64 { ts.sec as u64 * 1_000_000_000 + ts.nsec as u64 }

fn rdtsc() -> u64 { unsafe { core::arch::x86_64::_rdtsc() } }

/// auxv: tras el NULL que cierra envp.
unsafe fn auxv_lookup(envp: *const *const u8, tag: u64) -> u64 {
    let mut p = envp;
    while !(*p).is_null() { p = p.add(1); }
    let mut a = p.add(1) as *const u64;
    loop {
        let t = *a;
        if t == AT_NULL { return 0; }
        if t == tag { return *a.add(1); }
        a = a.add(2);
    }
}

/// Búsqueda de símbolo idéntica a musl `__vdsosym` (sin versiones).
unsafe fn vdso_sym(eh: usize, name: &[u8]) -> usize {
    if core::slice::from_raw_parts(eh as *const u8, 4) != b"\x7fELF" { return 0; }
    let phoff = *((eh + 32) as *const u64) as usize;
    let phentsize = *((eh + 54) as *const u16) as usize;
    let phnum = *((eh + 56) as *const u16) as usize;
    let mut base = usize::MAX;
    let mut dynv: *const u64 = core::ptr::null();
    for i in 0..phnum {
        let ph = eh + phoff + i * phentsize;
        let ptype = *(ph as *const u32);
        let off = *((ph + 8) as *const u64) as usize;
        let vaddr = *((ph + 16) as *const u64) as usize;
        if ptype == PT_LOAD { base = eh + off - vaddr; }
        else if ptype == PT_DYNAMIC { dynv = (eh + off) as *const u64; }
    }
    if base == usize::MAX || dynv.is_null() { return 0; }
    let (mut strings, mut syms, mut hash) = (0usize, 0usize, 0usize);
    let mut i = 0;
    loop {
        let tag = *dynv.add(i);
        if tag == DT_NULL { break; }
        let p = base + *dynv.add(i + 1) as usize;
        match tag { DT_STRTAB => strings = p, DT_SYMTAB => syms = p, DT_HASH => hash = p, _ => {} }
        i += 2;
    }
    if strings == 0 || syms == 0 || hash == 0 { return 0; }
    let nsym = *((hash + 4) as *const u32) as usize;
    for k in 0..nsym {
        let s = syms + k * 24;
        let st_name = *(s as *const u32) as usize;
        let st_info = *((s + 4) as *const u8);
        let st_shndx = *((s + 6) as *const u16);
        let st_value = *((s + 8) as *const u64) as usize;
        if st_shndx == 0 { continue; }
        if (1u32 << (st_info & 0xf)) & 0b111 == 0 { continue; }        // NOTYPE/OBJECT/FUNC
        if (1u32 << (st_info >> 4)) & ((1 << 1) | (1 << 2)) == 0 { continue; } // GLOBAL/WEAK
        let nm = (strings + st_name) as *const u8;
        let mut j = 0;
        while j < name.len() && *nm.add(j) == name[j] { j += 1; }
        if j == name.len() && *nm.add(j) == 0 { return base + st_value; }
    }
    0
}

static FALLOS: AtomicU64 = AtomicU64::new(0);

fn check(ok: bool, what: &str) {
    if ok { println!("  [OK] {}", what); } else { FALLOS.fetch_add(1, Ordering::Relaxed); println!("  [FALLO] {}", what); }
}

extern "C" fn segv_handler(sig: u64) {
    portix_rt::exit(if sig == 11 { 99 } else { 98 });
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, envp: *const *const u8) -> i32 {
    // SAFETY: el núcleo deja en argv `argc` punteros a cadenas terminadas en 0.
    let modo_ajuste = argc >= 2 && unsafe {
        let p = *argv.add(1);
        let mut n = 0usize;
        while !p.is_null() && *p.add(n) != 0 { n += 1; }
        !p.is_null() && core::slice::from_raw_parts(p, n) == b"ajuste"
    };
    println!("=== Verificador del vDSO (clock_gettime sin syscall) ===");
    let eh = unsafe { auxv_lookup(envp, AT_SYSINFO_EHDR) } as usize;
    if eh == 0 {
        println!("[VDSO-FAIL] el auxv no trae AT_SYSINFO_EHDR");
        return 1;
    }
    println!("  AT_SYSINFO_EHDR = {:#x}", eh);
    let cgt = unsafe { vdso_sym(eh, b"__vdso_clock_gettime") };
    let gtod = unsafe { vdso_sym(eh, b"__vdso_gettimeofday") };
    let tim = unsafe { vdso_sym(eh, b"__vdso_time") };
    let alias = unsafe { vdso_sym(eh, b"clock_gettime") };
    check(cgt != 0 && gtod != 0 && tim != 0 && alias == cgt,
          "simbolos __vdso_clock_gettime/gettimeofday/time (y alias clock_gettime) por DT_HASH");
    if cgt == 0 || gtod == 0 || tim == 0 {
        println!("[VDSO-FAIL] faltan simbolos");
        return 1;
    }
    let cgt: ClockGettime = unsafe { core::mem::transmute(cgt) };
    let gtod: Gettimeofday = unsafe { core::mem::transmute(gtod) };
    let tim: Time = unsafe { core::mem::transmute(tim) };
    if modo_ajuste { return ajuste(cgt, gtod, tim); }

    // 1) Cada lectura del vDSO entre dos del syscall (MONOTONIC, BOOTTIME, REALTIME).
    for &(clk, nombre) in &[(CLOCK_MONOTONIC, "MONOTONIC"), (CLOCK_BOOTTIME, "BOOTTIME"), (CLOCK_REALTIME, "REALTIME")] {
        let mut malos = 0u32;
        let mut peor = 0u64;
        for _ in 0..2000 {
            let (mut a, mut v, mut b) = (Timespec::default(), Timespec::default(), Timespec::default());
            sys_clock(clk, &mut a);
            let r = cgt(clk, &mut v);
            sys_clock(clk, &mut b);
            let (na, nv, nb) = (ns(&a), ns(&v), ns(&b));
            if r != 0 || v.nsec < 0 || v.nsec >= 1_000_000_000 || nv < na || nv > nb {
                malos += 1;
                let d = if nv < na { na - nv } else { nv.saturating_sub(nb) };
                if d > peor { peor = d; }
            }
        }
        check(malos == 0, fmt_line(format_args!("CLOCK_{}: 2000 lecturas del vDSO entre dos del syscall (malas={} peor={} ns)", nombre, malos, peor)));
    }

    // 2) Monótono y con resolución fina: 200 000 lecturas seguidas.
    let mut prev = Timespec::default();
    cgt(CLOCK_MONOTONIC, &mut prev);
    let (mut atras, mut pasos, mut paso_min) = (0u32, 0u32, u64::MAX);
    for _ in 0..200_000 {
        let mut t = Timespec::default();
        cgt(CLOCK_MONOTONIC, &mut t);
        let (np, nt) = (ns(&prev), ns(&t));
        if nt < np { atras += 1; }
        else if nt > np { pasos += 1; if nt - np < paso_min { paso_min = nt - np; } }
        prev = t;
    }
    check(atras == 0 && pasos > 0,
          fmt_line(format_args!("200000 lecturas: 0 retrocesos (retrocesos={} pasos={} paso_min={} ns)", atras, pasos, paso_min)));

    // 3) Cambios de CPU (ABI Linux: sched_getaffinity 204, sched_setaffinity
    //    203, sched_yield 24, getcpu 309): el reloj sigue sin retroceder.
    let mut mascara = 0u64;
    let r = unsafe { linux_syscall(204, 0, 8, &mut mascara as *mut u64 as u64) };
    let mut cpus = [0u32; 64];
    let mut ncpu = 0usize;
    if r > 0 {
        for c in 0..64u32 { if mascara & (1 << c) != 0 { cpus[ncpu] = c; ncpu += 1; } }
    }
    // El proceso de primer plano de la consola sólo corre en el BSP: la prueba
    // la hace un hijo, que sí puede migrar.
    let hijo = if ncpu > 1 { portix_rt::fork() } else { -1 };
    if hijo == 0 {
        let mut cpus_vistas = 0u64;
        let (mut atras_mig, mut migraciones, mut rechazos) = (0u32, 0u32, 0u32);
        let mut prev = Timespec::default();
        cgt(CLOCK_MONOTONIC, &mut prev);
        for vuelta in 0..120usize {
            let m = 1u64 << cpus[vuelta % ncpu];
            if unsafe { linux_syscall(203, 0, 8, &m as *const u64 as u64) } != 0 { rechazos += 1; continue; }
            unsafe { linux_syscall(24, 0, 0, 0); }
            let mut c = u32::MAX;
            if unsafe { linux_syscall(309, &mut c as *mut u32 as u64, 0, 0) } == 0 && c < 64 {
                cpus_vistas |= 1 << c;
            }
            migraciones += 1;
            for _ in 0..200 {
                let mut t = Timespec::default();
                cgt(CLOCK_MONOTONIC, &mut t);
                if ns(&t) < ns(&prev) { atras_mig += 1; }
                prev = t;
            }
        }
        let ok = atras_mig == 0 && rechazos == 0 && cpus_vistas.count_ones() > 1;
        println!("  [{}] hijo: {} cambios de CPU ({} CPUs vistas por getcpu, {} rechazos): 0 retrocesos (retrocesos={})",
                 if ok { "OK" } else { "FALLO" }, migraciones, cpus_vistas.count_ones(), rechazos, atras_mig);
        portix_rt::exit(if ok { 0 } else { 1 });
    } else if hijo > 0 {
        let mut st = -1i32;
        portix_rt::waitpid(hijo as i32, &mut st, 0);
        let ok = portix_rt::wifexited(st) && portix_rt::wexitstatus(st) == 0;
        check(ok, fmt_line(format_args!("migracion entre las CPUs {:#x} sin retroceso (estado del hijo={:#x})", mascara, st)));
    } else if ncpu > 1 {
        check(false, "fork para la prueba de migracion");
    } else {
        println!("  [--] una sola CPU ({:#x}, r={}): sin prueba de migracion", mascara, r);
    }

    // 4) gettimeofday y time frente al syscall.
    let mut a = Timespec::default();
    let mut tv = Timeval::default();
    let mut tz = [0xFFu8; 8];
    sys_clock(CLOCK_REALTIME, &mut a);
    let r = gtod(&mut tv, tz.as_mut_ptr() as *mut u64);
    let mut b = Timespec::default();
    sys_clock(CLOCK_REALTIME, &mut b);
    let us = tv.sec as u64 * 1_000_000 + tv.usec as u64;
    check(r == 0 && us >= ns(&a) / 1000 && us <= ns(&b) / 1000 && tz == [0u8; 8] && tv.usec < 1_000_000,
          "gettimeofday: entre dos CLOCK_REALTIME del syscall y tz a cero");
    let mut t1 = 0i64;
    let s0 = unsafe { linux_syscall(201, 0, 0, 0) };
    let tv1 = tim(&mut t1);
    let s1 = unsafe { linux_syscall(201, 0, 0, 0) };
    check(tv1 == t1 && tv1 >= s0 && tv1 <= s1 && tim(core::ptr::null_mut()) >= tv1,
          fmt_line(format_args!("time: {} entre {} y {} del syscall", tv1, s0, s1)));

    // 5) Lo que el vDSO no calcula pasa al syscall con el mismo resultado.
    let mut c = Timespec::default();
    let r_cpu = cgt(CLOCK_PROCESS_CPUTIME_ID, &mut c);
    let r_inv = cgt(99, &mut c);
    let r_null = cgt(CLOCK_MONOTONIC, core::ptr::null_mut());
    check(r_cpu == 0 && r_inv == -22 && r_null == -14,
          fmt_line(format_args!("respaldo por syscall: CPUTIME={} id 99={} (EINVAL) ts NULL={} (EFAULT)", r_cpu, r_inv, r_null)));

    // 6) La página de datos (la anterior al ELF) no se puede escribir.
    let pid = portix_rt::fork();
    if pid == 0 {
        let _ = portix_rt::install_handler(portix_rt::syscall::SIGSEGV, segv_handler);
        unsafe { core::ptr::write_volatile((eh - 4096) as *mut u64, 1); }
        portix_rt::exit(0);
    }
    let mut st = 0i32;
    if pid > 0 { portix_rt::waitpid(pid as i32, &mut st, 0); }
    let codigo = if portix_rt::wifexited(st) { portix_rt::wexitstatus(st) } else { -1 };
    check(pid > 0 && codigo == 99,
          fmt_line(format_args!("escribir en la pagina de datos del vDSO da SIGSEGV (codigo hijo={})", codigo)));
    if pid > 0 && codigo == 99 { println!("[VDSO-RO-PASS] pagina de datos de solo lectura"); }

    // 7) Coste por llamada (informativo).
    let n = 20_000u64;
    let mut t = Timespec::default();
    let c0 = rdtsc();
    for _ in 0..n { cgt(CLOCK_MONOTONIC, &mut t); }
    let c1 = rdtsc();
    for _ in 0..n { sys_clock(CLOCK_MONOTONIC, &mut t); }
    let c2 = rdtsc();
    println!("  coste: vDSO {} ciclos/llamada, syscall {} ciclos/llamada", (c1 - c0) / n, (c2 - c1) / n);

    let f = FALLOS.load(Ordering::Relaxed);
    if f == 0 {
        println!("[VDSO-PASS] clock_gettime/gettimeofday/time del vDSO coherentes con el nucleo");
        0
    } else {
        println!("[VDSO-FAIL] {} comprobaciones fallidas", f);
        1
    }
}

// Formateo sin asignador: un búfer fijo en la pila.
struct Buf { b: [u8; 256], n: usize }
impl core::fmt::Write for Buf {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let k = s.len().min(self.b.len() - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
        Ok(())
    }
}

/// Lecturas del vDSO entre dos del syscall (REALTIME), gettimeofday y time:
/// las tres rutas del vDSO que suman la época.
fn coherencia_realtime(cgt: ClockGettime, gtod: Gettimeofday, tim: Time) -> bool {
    let mut malos = 0u32;
    for _ in 0..2000 {
        let (mut a, mut v, mut b) = (Timespec::default(), Timespec::default(), Timespec::default());
        sys_clock(CLOCK_REALTIME, &mut a);
        let r = cgt(CLOCK_REALTIME, &mut v);
        sys_clock(CLOCK_REALTIME, &mut b);
        if r != 0 || v.nsec < 0 || v.nsec >= 1_000_000_000 || ns(&v) < ns(&a) || ns(&v) > ns(&b) { malos += 1; }
    }
    let mut a = Timespec::default();
    let mut tv = Timeval::default();
    sys_clock(CLOCK_REALTIME, &mut a);
    let r = gtod(&mut tv, core::ptr::null_mut());
    let mut b = Timespec::default();
    sys_clock(CLOCK_REALTIME, &mut b);
    let us = tv.sec as u64 * 1_000_000 + tv.usec as u64;
    let gtod_ok = r == 0 && us >= ns(&a) / 1000 && us <= ns(&b) / 1000 && tv.usec < 1_000_000;
    let s0 = unsafe { linux_syscall(201, 0, 0, 0) };
    let t1 = tim(core::ptr::null_mut());
    let s1 = unsafe { linux_syscall(201, 0, 0, 0) };
    let time_ok = t1 >= s0 && t1 <= s1;
    println!("  vDSO tras el ajuste: {} lecturas fuera de rango, gettimeofday={} time={} ({}..{})", malos, gtod_ok, t1, s0, s1);
    malos == 0 && gtod_ok && time_ok
}

/// [T-103] Modo `ajuste`: CLOCK_REALTIME se mueve por la ABI de Linux y el vDSO
/// lo sigue; después se deshace. Errores: reloj no ajustable, zona horaria y
/// hora anterior al monótono dan EINVAL.
fn ajuste(cgt: ClockGettime, gtod: Gettimeofday, tim: Time) -> i32 {
    println!("=== vDSO tras ajustar la hora (clock_settime 227 / settimeofday 164) ===");
    const DELTA: u64 = 3_600_750_000_000; // 3600,75 s: la fracción fuerza el acarreo
    let mut t0 = Timespec::default();
    sys_clock(CLOCK_REALTIME, &mut t0);
    let obj = ns(&t0) + DELTA;
    let ts = Timespec { sec: (obj / 1_000_000_000) as i64, nsec: (obj % 1_000_000_000) as i64 };
    let r1 = unsafe { linux_syscall(227, CLOCK_REALTIME as u64, &ts as *const Timespec as u64, 0) };
    let mut t1 = Timespec::default();
    sys_clock(CLOCK_REALTIME, &mut t1);
    let movido = ns(&t1).wrapping_sub(ns(&t0));
    check(r1 == 0 && movido >= DELTA && movido < DELTA + 2_000_000_000,
          fmt_line(format_args!("clock_settime(227) +3600,75 s: r={} movido={} ns", r1, movido)));
    check(coherencia_realtime(cgt, gtod, tim), "vDSO coherente con la hora nueva (clock_gettime, gettimeofday, time)");
    let mut ahora = Timespec::default();
    sys_clock(CLOCK_REALTIME, &mut ahora);
    let atras = ns(&ahora) - DELTA;
    let tv = Timeval { sec: (atras / 1_000_000_000) as i64, usec: ((atras % 1_000_000_000) / 1000) as i64 };
    let r2 = unsafe { linux_syscall(164, &tv as *const Timeval as u64, 0, 0) };
    let mut t2 = Timespec::default();
    sys_clock(CLOCK_REALTIME, &mut t2);
    // settimeofday trunca a µs: se pierden hasta 999 ns (atras % 1000), más que
    // lo que tardan dos llamadas con KVM.
    let perdido = (atras % 1000) as i128;
    let resto = ns(&t2) as i128 - ns(&t0) as i128;
    check(r2 == 0 && resto + perdido >= 0 && resto < 3_000_000_000,
          fmt_line(format_args!("settimeofday(164) deshace el ajuste: r={} diferencia con el inicio={} ns", r2, resto)));
    check(coherencia_realtime(cgt, gtod, tim), "vDSO coherente tras deshacer");
    let mono = Timespec { sec: 1, nsec: 0 };
    let r_mono = unsafe { linux_syscall(227, CLOCK_MONOTONIC as u64, &mono as *const Timespec as u64, 0) };
    let r_cero = unsafe { linux_syscall(227, CLOCK_REALTIME as u64, &Timespec::default() as *const Timespec as u64, 0) };
    let tz: [i32; 2] = [60, 0];
    let r_tz = unsafe { linux_syscall(164, 0, tz.as_ptr() as u64, 0) };
    check(r_mono == -22 && r_cero == -22 && r_tz == -22,
          fmt_line(format_args!("EINVAL: CLOCK_MONOTONIC={} hora 0 (antes del monotono)={} zona horaria={}", r_mono, r_cero, r_tz)));
    let f = FALLOS.load(Ordering::Relaxed);
    if f == 0 {
        println!("[VDSO-AJUSTE-PASS] la hora se ajusta por la ABI de Linux y el vDSO la sigue con la fraccion de segundo");
        0
    } else {
        println!("[VDSO-AJUSTE-FAIL] {} comprobaciones fallidas", f);
        1
    }
}

fn fmt_line(args: core::fmt::Arguments) -> &'static str {
    static mut BUF: Buf = Buf { b: [0; 256], n: 0 };
    unsafe {
        let b = &mut *core::ptr::addr_of_mut!(BUF);
        b.n = 0;
        let _ = core::fmt::write(b, args);
        core::str::from_utf8_unchecked(&b.b[..b.n])
    }
}
