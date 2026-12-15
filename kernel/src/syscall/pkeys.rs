// kernel/src/syscall/pkeys.rs
//
// [2.2.0] Claves de protección de memoria (`pkey_alloc`, `pkey_free`,
// `pkey_mprotect`) con la semántica exacta de Linux x86-64 en una CPU SIN PKU
// (o con PKU sin activar, CR4.PKE = 0), que es el caso de Portix: el núcleo no
// programa PKRU ni pone claves en las PTE. Antes fingían éxito; desde la
// limpieza 2c devolvían -ENOSYS (Linux sin CONFIG_ARCH_HAS_PKEYS). Esto es lo
// que ve cualquier programa en un x86 anterior a Skylake-SP con un núcleo de
// distro, y glibc/musl lo tratan como «la CPU no tiene claves».
//
// Linux (mm/mprotect.c, arch/x86/include/asm/pkeys.h, mmu_context.h) sin OSPKE:
//   - `mm_pkey_alloc` devuelve -1 en cuanto `!arch_pkeys_enabled()`;
//   - `init_new_context_pkeys` no marca la clave 0 (el mapa queda a 0 y
//     `execute_only_pkey` a 0), así que `mm_pkey_is_allocated` es falso para
//     TODAS las claves, también la 0.
// De ahí, sin estado por proceso:
//   pkey_alloc(flags, rights)  flags != 0 o rights fuera de DISABLE_ACCESS|
//                              DISABLE_WRITE -> -EINVAL; si no -> -ENOSPC.
//   pkey_free(k)               siempre -EINVAL (ninguna clave está asignada).
//   pkey_mprotect(a, l, p, k)  las comprobaciones de `do_mprotect_pkey` en su
//                              orden: PROT_GROWSDOWN|PROT_GROWSUP juntos y
//                              dirección sin alinear -> -EINVAL, l == 0 -> 0,
//                              desbordamiento -> -ENOMEM, prot fuera de
//                              RWX|SEM -> -EINVAL; luego k != -1 -> -EINVAL, y
//                              con k == -1 es exactamente `mprotect`.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
const EINVAL: i64 = -22;
const ENOSPC: i64 = -28;
const ENOMEM: i64 = -12;

const PKEY_ACCESS_MASK: u64 = 0x1 | 0x2; // PKEY_DISABLE_ACCESS | PKEY_DISABLE_WRITE
const PROT_SEM: i32 = 0x8;
const PROT_GROWSDOWN: i32 = 0x0100_0000;
const PROT_GROWSUP: i32 = 0x0200_0000;

pub fn sys_pkey_alloc(flags: u64, derechos: u64) -> i64 {
    if flags != 0 { return EINVAL; }
    if derechos & !PKEY_ACCESS_MASK != 0 { return EINVAL; }
    ENOSPC
}

pub fn sys_pkey_free(_k: i32) -> i64 {
    EINVAL
}

pub fn sys_pkey_mprotect(dir: usize, len: usize, prot: i32, k: i32) -> i64 {
    let crece = prot & (PROT_GROWSDOWN | PROT_GROWSUP);
    let prot = prot & !(PROT_GROWSDOWN | PROT_GROWSUP);
    if crece == (PROT_GROWSDOWN | PROT_GROWSUP) { return EINVAL; }
    if dir & 0xFFF != 0 { return EINVAL; }
    if len == 0 { return 0; }
    let alineada = match len.checked_add(0xFFF) { Some(v) => v & !0xFFF, None => return ENOMEM };
    match dir.checked_add(alineada) { Some(fin) if fin > dir => {}, _ => return ENOMEM }
    if prot & !(0x7 | PROT_SEM) != 0 { return EINVAL; }
    if k != -1 { return EINVAL; }
    super::sys_mprotect(dir, len, prot & 0x7)
}
