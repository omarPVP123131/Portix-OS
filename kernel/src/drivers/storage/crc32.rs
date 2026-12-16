// kernel/src/drivers/storage/crc32.rs — CRC-32 (IEEE 802.3, la de zlib) para la raíz de la ISO
//
// [T-239] Cada trozo comprimido de la raíz en RAM lleva la CRC-32 del frame
// (se comprueban todas al arrancar: un CD dañado rechaza la raíz con un motivo)
// y la de lo que descomprime (se comprueba al descomprimirlo). Es la misma que `zlib.crc32` de
// Python (scripts/rootfs_pack.py). Sin dependencias del núcleo: la prueba del
// anfitrión (scripts/test_t239_zstd.py) compila este fichero tal cual.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

const POLYNOMIAL: u32 = 0xEDB8_8320;

const fn make_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 { (value >> 1) ^ POLYNOMIAL } else { value >> 1 };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

static TABLE: [u32; 256] = make_table();

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc = TABLE[((crc ^ byte as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}
