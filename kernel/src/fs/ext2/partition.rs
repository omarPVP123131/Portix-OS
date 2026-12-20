//! Descubrimiento de la partición ext2 en los discos (GPT y MBR).
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

// ─── Descubrimiento de la partición ────────────────────────────────────────

/// GUID "Linux filesystem data" (0FC63DAF-8483-4772-8E79-3D69D8477DE4) en el
/// orden mixto con que GPT lo serializa.
const GUID_LINUX_FS: [u8; 16] = [
    0xAF, 0x3D, 0xC6, 0x0F, 0x83, 0x84, 0x72, 0x47,
    0x8E, 0x79, 0x3D, 0x69, 0xD8, 0x47, 0x7D, 0xE4,
];

fn tiene_magia_ext2(d: &mut dyn crate::drivers::storage::traits::BlockDevice, lba: u64) -> bool {
    let mut sec = [0u8; 1024];
    if d.read_sectors(lba + 2, 2, &mut sec).is_err() { return false; }
    rd16(&sec, 56) == MAGIA
}

/// Busca la partición ext2 del disco 0: MBR tipo 0x83 con magia válida, o
/// entrada GPT "Linux filesystem". Devuelve (lba_inicio, sectores).
pub fn hallar_particion() -> Option<(u64, u64)> {
    hallar_particion_en(0)
}

/// Busca una partición ext2 en el dispositivo registrado indicado.
pub fn hallar_particion_en(device_id: usize) -> Option<(u64, u64)> {
    registry::with_device(device_id, |d| {
        let d = d?;
        // [T-209] Las tablas de un disco de 4 KiB cuentan en bloques de 4096.
        let f = (d.logical_block() / 512).max(1) as u64;
        let mut mbr = [0u8; 512];
        d.read_sectors(0, 1, &mut mbr).ok()?;
        if crate::drivers::storage::gpt::is_gpt_disk(&mbr) {
            let mut cab = [0u8; 512];
            d.read_sectors(f, 1, &mut cab).ok()?;
            if &cab[0..8] != b"EFI PART" { return None; }
            let lba_ent = u64::from_le_bytes(cab[72..80].try_into().ok()?) * f;
            let n = rd32(&cab, 80).min(128) as usize;
            let tam = rd32(&cab, 84) as usize;
            if tam < 128 { return None; }
            let por_sector = 512 / tam;
            if por_sector == 0 { return None; }
            let mut buf = [0u8; 512];
            for i in 0..n {
                let s = i / por_sector;
                let o = (i % por_sector) * tam;
                if o == 0 && d.read_sectors(lba_ent + s as u64, 1, &mut buf).is_err() { return None; }
                if buf[o..o + 16] == GUID_LINUX_FS {
                    let ini = u64::from_le_bytes(buf[o + 32..o + 40].try_into().ok()?) * f;
                    let fin = (u64::from_le_bytes(buf[o + 40..o + 48].try_into().ok()?) + 1) * f - 1;
                    if fin >= ini && tiene_magia_ext2(d, ini) { return Some((ini, fin - ini + 1)); }
                }
            }
            return None;
        }
        for i in 0..4usize {
            let o = 0x1BE + i * 16;
            if mbr[o + 4] != 0x83 { continue; }
            let ini = rd32(&mbr, o + 8) as u64 * f;
            let n = rd32(&mbr, o + 12) as u64 * f;
            if ini > 0 && n > 4 && tiene_magia_ext2(d, ini) { return Some((ini, n)); }
        }
        None
    })
}
