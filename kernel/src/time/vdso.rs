// kernel/src/time/vdso.rs — vDSO: clock_gettime/gettimeofday/time sin syscall
//
// [2.2.0] Un programa Linux (musl, glibc) busca `AT_SYSINFO_EHDR` en el auxv y,
// si existe, llama a `__vdso_clock_gettime` en vez de entrar al núcleo. Antes
// Portix no tenía vDSO y cada lectura del reloj era un syscall: la línea base
// KVM medía un paso mínimo de CLOCK_MONOTONIC de 130 ns frente a 20 ns en
// Alpine y Debian (×6,5).
//
// Dos páginas, compartidas por todos los procesos y fuera del alcance de
// mmap/munmap/mprotect (por encima de USER_STACK_TOP, que esas rutas rechazan):
//
//   VDSO_DATA_ADDR   datos (sólo lectura, NX): tick, TSC de ese tick, Hz del
//                    TSC y la época (CLOCK_REALTIME − monótono, en segundos y
//                    nanosegundos empaquetados; cambia con settimeofday y
//                    clock_settime, T-103), bajo un contador de secuencia.
//   VDSO_IMAGE_ADDR  un ELF ET_DYN mínimo (DT_HASH + dynsym + dynstr, que es lo
//                    que leen musl `__vdsosym` y glibc `setup_vdso`) con el
//                    código, escrito a mano más abajo.
//
// El cálculo es exactamente el de `pit::monotonic_ns`: tick × 10 ms más el TSC
// transcurrido desde ese tick, recortado a [0, 10 ms), con el mismo
// multiplicador 32.32 (`pit::fraccion_tick_ns`). Si el TSC aún no está
// calibrado (Hz = 0) o el epoch no se conoce, el código cae al syscall.
//
// Las tablas de páginas y los marcos están DENTRO de la imagen del núcleo (no
// son dinámicos): `free_address_space`, `free_user_pages_dispersos` y el
// deshacer de execve los saltan, y la entrada PML4 está en el espacio maestro,
// así que `new_address_space` la hereda en spawn, fork y execve sin más.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};

use crate::mem::paging;

/// Página de datos del vDSO (la imagen va en la página siguiente).
pub const VDSO_DATA_ADDR: usize = 0x7F00_0020_0000;
/// Dirección del ELF del vDSO: el valor de `AT_SYSINFO_EHDR`.
pub const VDSO_IMAGE_ADDR: usize = VDSO_DATA_ADDR + 0x1000;

/// Disposición fija que lee el código del vDSO:
///   0 seq · 8 ticks · 16 TSC del tick · 24 Hz del TSC · 32 época empaquetada
///   ([T-103] segundos << 30 | nanosegundos: un solo atómico, ver `set_epoca`)
///   · 40 multiplicador 32.32 (`pit::TSC_NS_MULT`) · 48 segundos del tick
///   · 56 nanosegundos del tick dentro de su segundo.
/// Los segundos y nanosegundos del tick los calcula `pit_tick`: así el vDSO no
/// divide (antes, una división de 128 bits y otra entre 10⁹ por lectura).
#[repr(C, align(4096))]
pub struct VdsoData {
    seq: AtomicU64,
    ticks: AtomicU64,
    tsc_base: AtomicU64,
    tsc_hz: AtomicU64,
    boot_epoch: AtomicI64,
    ns_mult: AtomicU64,
    tick_sec: AtomicU64,
    tick_nsec: AtomicU64,
    _pad: [u64; 504],
}

static VDSO_DATA: VdsoData = VdsoData {
    seq: AtomicU64::new(0),
    ticks: AtomicU64::new(0),
    tsc_base: AtomicU64::new(0),
    tsc_hz: AtomicU64::new(0),
    boot_epoch: AtomicI64::new(0),
    ns_mult: AtomicU64::new(0),
    tick_sec: AtomicU64::new(0),
    tick_nsec: AtomicU64::new(0),
    _pad: [0; 504],
};

const _: () = assert!(core::mem::size_of::<VdsoData>() == 4096);

#[repr(C, align(4096))]
struct PageTable(UnsafeCell<[u64; 512]>);
// Sólo se escriben una vez, en `install`, antes de que exista ningún proceso.
unsafe impl Sync for PageTable {}

static TABLES: [PageTable; 3] = [
    PageTable(UnsafeCell::new([0; 512])),
    PageTable(UnsafeCell::new([0; 512])),
    PageTable(UnsafeCell::new([0; 512])),
];

static ACTIVE: AtomicBool = AtomicBool::new(false);

extern "C" {
    static vdso_image_start: u8;
    static vdso_image_end: u8;
}

/// Publica el tick recién contado y el TSC en que llegó. Lo llama `pit_tick`
/// (sólo para ticks que cuentan, no para los reinyectados). Mientras `seq` es
/// impar el vDSO reintenta.
/// Los Hz y el multiplicador sólo cambian una vez (de 0 a su valor, al
/// calibrar) y el vDSO los lee fuera de la secuencia: los Hz se guardan antes
/// que el multiplicador, y un multiplicador != 0 garantiza Hz ya visibles.
#[inline]
pub fn publish(ticks: u64, tsc_base: u64, tsc_hz: u64, ns_mult: u64) {
    let d = &VDSO_DATA;
    let per_sec = crate::time::pit::PIT_HZ as u64;
    d.seq.fetch_add(1, Ordering::AcqRel);
    d.ticks.store(ticks, Ordering::Relaxed);
    d.tsc_base.store(tsc_base, Ordering::Relaxed);
    d.tick_sec.store(ticks / per_sec, Ordering::Relaxed);
    d.tick_nsec.store((ticks % per_sec) * crate::time::pit::NS_POR_TICK, Ordering::Relaxed);
    d.tsc_hz.store(tsc_hz, Ordering::Relaxed);
    d.ns_mult.store(ns_mult, Ordering::Release);
    d.seq.fetch_add(1, Ordering::Release);
}

/// [T-103] Época del reloj monótono (CLOCK_REALTIME = época + monótono), en ns
/// Unix. Cambia en `rtc::init` y en cada settimeofday/clock_settime. Se guarda
/// empaquetada, segundos << 30 | nanosegundos (34 + 30 bits, hasta el año
/// 2514, ver `rtc::SEG_MAX_AJUSTE`), para que el vDSO la lea de una sola carga
/// y sin dividir. 0 = desconocida (el vDSO cae al syscall). Nunca es negativa:
/// `rtc::ajustar` rechaza una hora anterior al monótono.
pub fn set_epoca(epoca_ns: i64) {
    let e = epoca_ns.max(0) as u64;
    let empaquetada = ((e / 1_000_000_000) << 30) | (e % 1_000_000_000);
    VDSO_DATA.boot_epoch.store(empaquetada as i64, Ordering::Release);
}

/// ¿Está mapeado el vDSO en el espacio maestro?
#[inline]
pub fn active() -> bool { ACTIVE.load(Ordering::Relaxed) }

/// Valor de `AT_SYSINFO_EHDR` para el auxv (0 = sin vDSO).
#[inline]
pub fn auxv_value() -> u64 { if active() { VDSO_IMAGE_ADDR as u64 } else { 0 } }

/// Tamaño del ELF del vDSO en bytes.
pub fn image_len() -> usize {
    (&raw const vdso_image_end as usize) - (&raw const vdso_image_start as usize)
}

/// Mapea las dos páginas en el espacio de direcciones MAESTRO. Debe correr
/// antes de crear el primer proceso: `new_address_space` copia las entradas
/// PML4 del maestro, y una entrada añadida después no llegaría a los ya creados.
pub fn install() {
    let s = crate::drivers::serial::write_str;
    let image = &raw const vdso_image_start as usize;
    if image & 0xFFF != 0 || image_len() > 4096 {
        s("[VDSO] imagen mal alineada o mayor de una pagina: sin vDSO\n");
        return;
    }
    let pml4 = paging::master_pml4();
    let i4 = (VDSO_DATA_ADDR >> 39) & 511;
    unsafe {
        if paging::read_entry(pml4, i4) & paging::PRESENT != 0 {
            s("[VDSO] la entrada PML4 ya esta en uso: sin vDSO\n");
            return;
        }
        let pdpt = TABLES[0].0.get() as *mut u64;
        let pd = TABLES[1].0.get() as *mut u64;
        let pt = TABLES[2].0.get() as *mut u64;
        let phys = |v: usize| paging::virt_to_phys(v) as u64;
        // Intermedias sin WRITABLE: nada en este rango es escribible desde
        // Ring 3. El núcleo escribe los datos por su propia dirección.
        let inter = paging::PRESENT | paging::USER;
        pt.add((VDSO_DATA_ADDR >> 12) & 511)
            .write_volatile(phys(&VDSO_DATA as *const VdsoData as usize) | inter | paging::nx_bit());
        pt.add((VDSO_IMAGE_ADDR >> 12) & 511).write_volatile(phys(image) | inter);
        pd.add((VDSO_DATA_ADDR >> 21) & 511).write_volatile(phys(pt as usize) | inter);
        pdpt.add((VDSO_DATA_ADDR >> 30) & 511).write_volatile(phys(pd as usize) | inter);
        paging::write_entry(pml4, i4, phys(pdpt as usize) | inter);
    }
    ACTIVE.store(true, Ordering::Release);
    s("[VDSO] clock_gettime/gettimeofday/time en ");
    crate::drivers::serial::write_hex(VDSO_IMAGE_ADDR);
    s(" (");
    crate::drivers::serial::write_usize(image_len());
    s(" B)\n");
}

// ── Imagen ELF del vDSO ─────────────────────────────────────────────────────
// Enlazada en la dirección 0 (como la de Linux): la página de datos queda en
// `.Limg - 4096` y el código la alcanza con direccionamiento relativo a RIP,
// así que funciona en cualquier dirección. Sin reubicaciones.
//
// Símbolos: __vdso_clock_gettime, __vdso_gettimeofday, __vdso_time y sus alias
// débiles sin prefijo. DT_HASH con un solo cubo (musl sólo entiende DT_HASH
// y toma el número de símbolos de nchain). Sin versiones: musl y glibc aceptan
// el símbolo cuando el objeto no trae DT_VERSYM.
core::arch::global_asm!(
    ".pushsection .rodata.vdso_image,\"a\"",
    ".balign 4096",
    ".globl vdso_image_start",
    "vdso_image_start:",
    ".Limg:",
    // Cabecera ELF64
    ".byte 0x7f, 0x45, 0x4c, 0x46, 2, 1, 1, 0",
    ".quad 0",
    ".short 3",                            // ET_DYN
    ".short 62",                           // EM_X86_64
    ".long 1",
    ".quad 0",                             // e_entry
    ".quad .Lphdr - .Limg",
    ".quad .Lshdr - .Limg",
    ".long 0",
    ".short 64, 56, 2, 64, 7, 6",          // ehsize, phentsize, phnum, shentsize, shnum, shstrndx
    // Cabeceras de programa
    ".Lphdr:",
    ".long 1, 5",                          // PT_LOAD, R+X
    ".quad 0, 0, 0",
    ".quad .Lend - .Limg, .Lend - .Limg, 4096",
    ".long 2, 4",                          // PT_DYNAMIC, R
    ".quad .Ldynamic - .Limg, .Ldynamic - .Limg, .Ldynamic - .Limg",
    ".quad .Ldynamic_end - .Ldynamic, .Ldynamic_end - .Ldynamic, 8",
    // .hash: nbucket=1, nchain=7, bucket[0]=1, cadena 1→2→…→6
    ".balign 8",
    ".Lhash:",
    ".long 1, 7, 1",
    ".long 0, 2, 3, 4, 5, 6, 0",
    ".Lhash_end:",
    // .dynsym (24 B por símbolo); shndx 5 = .text
    ".balign 8",
    ".Ldynsym:",
    ".zero 24",
    ".long .Ls_cgt - .Ldynstr", ".byte 0x12, 0", ".short 5", ".quad .Lclock_gettime - .Limg, .Lclock_gettime_end - .Lclock_gettime",
    ".long .Ls_gtod - .Ldynstr", ".byte 0x12, 0", ".short 5", ".quad .Lgettimeofday - .Limg, .Lgettimeofday_end - .Lgettimeofday",
    ".long .Ls_time - .Ldynstr", ".byte 0x12, 0", ".short 5", ".quad .Ltime - .Limg, .Ltime_end - .Ltime",
    ".long .Ls_cgt + 7 - .Ldynstr", ".byte 0x22, 0", ".short 5", ".quad .Lclock_gettime - .Limg, .Lclock_gettime_end - .Lclock_gettime",
    ".long .Ls_gtod + 7 - .Ldynstr", ".byte 0x22, 0", ".short 5", ".quad .Lgettimeofday - .Limg, .Lgettimeofday_end - .Lgettimeofday",
    ".long .Ls_time + 7 - .Ldynstr", ".byte 0x22, 0", ".short 5", ".quad .Ltime - .Limg, .Ltime_end - .Ltime",
    ".Ldynsym_end:",
    // .dynstr ("__vdso_" mide 7: el alias sin prefijo es la misma cadena + 7)
    ".Ldynstr:",
    ".byte 0",
    ".Ls_soname: .asciz \"linux-vdso.so.1\"",
    ".Ls_cgt: .asciz \"__vdso_clock_gettime\"",
    ".Ls_gtod: .asciz \"__vdso_gettimeofday\"",
    ".Ls_time: .asciz \"__vdso_time\"",
    ".Ldynstr_end:",
    // .dynamic
    ".balign 8",
    ".Ldynamic:",
    ".quad 4, .Lhash - .Limg",             // DT_HASH
    ".quad 5, .Ldynstr - .Limg",           // DT_STRTAB
    ".quad 6, .Ldynsym - .Limg",           // DT_SYMTAB
    ".quad 10, .Ldynstr_end - .Ldynstr",   // DT_STRSZ
    ".quad 11, 24",                        // DT_SYMENT
    ".quad 14, .Ls_soname - .Ldynstr",     // DT_SONAME
    ".quad 0, 0",
    ".Ldynamic_end:",
    // .text
    ".balign 16",
    ".Ltext:",
    // Tiempo monótono: RAX = segundos, RDX = nanosegundos (< 10⁹), o RAX = -1
    // si hay que usar el syscall. Destruye RCX, R8–R11; conserva RDI/RSI.
    ".Lnow:",
    "lea r8, [rip + .Limg - 4096]",
    ".Lnow_retry:",
    "mov r9, qword ptr [r8]",
    "test r9d, 1",
    "jnz .Lnow_spin",
    "mov r10, qword ptr [r8 + 48]",        // segundos del tick
    "mov r11, qword ptr [r8 + 56]",        // nanosegundos del tick
    "mov rcx, qword ptr [r8 + 16]",        // TSC del tick
    // lfence: el TSC no se lee antes que las cargas previas (orden con otra
    // CPU que ya publicó una lectura posterior).
    "lfence",
    "rdtsc",
    "shl rdx, 32",
    "or rax, rdx",
    "cmp r9, qword ptr [r8]",
    "jne .Lnow_retry",
    // Multiplicador y Hz: constantes una vez calibrado el TSC (0 = sin calibrar).
    "mov rdx, qword ptr [r8 + 40]",
    "test rdx, rdx",
    "jz .Lnow_none",
    "test rcx, rcx",
    "jz .Lnow_zero",
    "sub rax, rcx",
    "test rax, rax",
    "jle .Lnow_zero",
    // d = min(d, hz): d × mult ≤ 10⁹·2³², cabe en 64 bits.
    "mov r9, qword ptr [r8 + 24]",
    "cmp rax, r9",
    "cmova rax, r9",
    "imul rax, rdx",
    "shr rax, 32",
    "mov edx, 9999999",
    "cmp rax, rdx",
    "cmova rax, rdx",
    "lea rdx, [rax + r11]",
    "mov rax, r10",
    "ret",
    ".Lnow_zero:",
    "mov rdx, r11",
    "mov rax, r10",
    "ret",
    ".Lnow_spin:",
    "pause",
    "jmp .Lnow_retry",
    ".Lnow_none:",
    "mov rax, -1",
    "ret",
    // int __vdso_clock_gettime(clockid_t clk, struct timespec *ts)
    ".Lclock_gettime:",
    "test rsi, rsi",
    "jz .Lcgt_sys",
    "cmp edi, 1",                          // CLOCK_MONOTONIC
    "je .Lcgt_mono",
    "cmp edi, 4",                          // CLOCK_MONOTONIC_RAW
    "je .Lcgt_mono",
    "cmp edi, 7",                          // CLOCK_BOOTTIME
    "je .Lcgt_mono",
    "test edi, edi",                       // CLOCK_REALTIME
    "jnz .Lcgt_sys",
    "call .Lnow",
    "cmp rax, -1",
    "je .Lcgt_sys",
    "mov rcx, qword ptr [rip + .Limg - 4096 + 32]",
    "test rcx, rcx",
    "jz .Lcgt_sys",
    "mov r9d, ecx",
    "and r9d, 0x3FFFFFFF",
    "shr rcx, 30",
    "add rax, rcx",
    "add rdx, r9",
    "cmp rdx, 999999999",
    "jbe .Lcgt_rt_ok",
    "sub rdx, 1000000000",
    "inc rax",
    ".Lcgt_rt_ok:",
    "mov qword ptr [rsi], rax",
    "mov qword ptr [rsi + 8], rdx",
    "xor eax, eax",
    "ret",
    ".Lcgt_mono:",
    "call .Lnow",
    "cmp rax, -1",
    "je .Lcgt_sys",
    "mov qword ptr [rsi], rax",
    "mov qword ptr [rsi + 8], rdx",
    "xor eax, eax",
    "ret",
    ".Lcgt_sys:",
    "mov eax, 228",
    "syscall",
    "ret",
    ".Lclock_gettime_end:",
    // int __vdso_gettimeofday(struct timeval *tv, struct timezone *tz)
    ".Lgettimeofday:",
    "test rdi, rdi",
    "jz .Lgtod_tz",
    "call .Lnow",
    "cmp rax, -1",
    "je .Lgtod_sys",
    "mov rcx, qword ptr [rip + .Limg - 4096 + 32]",
    "test rcx, rcx",
    "jz .Lgtod_sys",
    "mov r9d, ecx",
    "and r9d, 0x3FFFFFFF",
    "shr rcx, 30",
    "add rax, rcx",
    "add rdx, r9",
    "cmp rdx, 999999999",
    "jbe .Lgtod_rt_ok",
    "sub rdx, 1000000000",
    "inc rax",
    ".Lgtod_rt_ok:",
    "mov qword ptr [rdi], rax",
    // µs = ns / 1000 = (ns × 274877907) >> 38, exacto para ns < 2³².
    "imul rdx, rdx, 274877907",
    "shr rdx, 38",
    "mov qword ptr [rdi + 8], rdx",
    ".Lgtod_tz:",
    "test rsi, rsi",
    "jz .Lgtod_ok",
    "mov qword ptr [rsi], 0",              // tz_minuteswest = tz_dsttime = 0
    ".Lgtod_ok:",
    "xor eax, eax",
    "ret",
    ".Lgtod_sys:",
    "mov eax, 96",
    "syscall",
    "ret",
    ".Lgettimeofday_end:",
    // time_t __vdso_time(time_t *t): época + tick, a la resolución del tick,
    // como `sys_time` (`rtc::now_epoch`).
    ".Ltime:",
    "mov rcx, qword ptr [rip + .Limg - 4096 + 32]",
    "test rcx, rcx",
    "jz .Ltime_sys",
    "mov rax, qword ptr [rip + .Limg - 4096 + 48]",
    "mov rdx, qword ptr [rip + .Limg - 4096 + 56]",
    "mov r9d, ecx",
    "and r9d, 0x3FFFFFFF",
    "shr rcx, 30",
    "add rax, rcx",
    "add rdx, r9",
    "cmp rdx, 999999999",
    "jbe .Ltime_rt_ok",
    "sub rdx, 1000000000",
    "inc rax",
    ".Ltime_rt_ok:",

    "test rdi, rdi",
    "jz .Ltime_ret",
    "mov qword ptr [rdi], rax",
    ".Ltime_ret:",
    "ret",
    ".Ltime_sys:",
    "mov eax, 201",
    "syscall",
    "ret",
    ".Ltime_end:",
    ".Ltext_end:",
    // .shstrtab
    ".Lshstrtab:",
    ".byte 0",
    ".Ln_hash: .asciz \".hash\"",
    ".Ln_dynsym: .asciz \".dynsym\"",
    ".Ln_dynstr: .asciz \".dynstr\"",
    ".Ln_dynamic: .asciz \".dynamic\"",
    ".Ln_text: .asciz \".text\"",
    ".Ln_shstrtab: .asciz \".shstrtab\"",
    ".Lshstrtab_end:",
    // Cabeceras de sección (sólo para readelf/gdb; musl y glibc no las leen)
    ".balign 8",
    ".Lshdr:",
    ".zero 64",
    ".long .Ln_hash - .Lshstrtab, 5",      // SHT_HASH
    ".quad 2, .Lhash - .Limg, .Lhash - .Limg, .Lhash_end - .Lhash",
    ".long 2, 0",
    ".quad 8, 4",
    ".long .Ln_dynsym - .Lshstrtab, 11",   // SHT_DYNSYM
    ".quad 2, .Ldynsym - .Limg, .Ldynsym - .Limg, .Ldynsym_end - .Ldynsym",
    ".long 3, 1",
    ".quad 8, 24",
    ".long .Ln_dynstr - .Lshstrtab, 3",    // SHT_STRTAB
    ".quad 2, .Ldynstr - .Limg, .Ldynstr - .Limg, .Ldynstr_end - .Ldynstr",
    ".long 0, 0",
    ".quad 1, 0",
    ".long .Ln_dynamic - .Lshstrtab, 6",   // SHT_DYNAMIC
    ".quad 2, .Ldynamic - .Limg, .Ldynamic - .Limg, .Ldynamic_end - .Ldynamic",
    ".long 3, 0",
    ".quad 8, 16",
    ".long .Ln_text - .Lshstrtab, 1",      // SHT_PROGBITS
    ".quad 6, .Ltext - .Limg, .Ltext - .Limg, .Ltext_end - .Ltext",
    ".long 0, 0",
    ".quad 16, 0",
    ".long .Ln_shstrtab - .Lshstrtab, 3",  // SHT_STRTAB
    ".quad 0, 0, .Lshstrtab - .Limg, .Lshstrtab_end - .Lshstrtab",
    ".long 0, 0",
    ".quad 1, 0",
    ".Lend:",
    ".globl vdso_image_end",
    "vdso_image_end:",
    // El resto de la página, a cero: nada más del núcleo queda visible.
    ".balign 4096",
    ".popsection",
);
