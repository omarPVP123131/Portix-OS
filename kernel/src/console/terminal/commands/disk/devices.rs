//! Órdenes de dispositivos: `diskpart` y `diskinfo`, con FAT32 y particiones GPT.
//!
//! Separado de `console/terminal/commands/disk.rs` sin cambios en el código (T-266).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

// ═══════════════════════════════════════════════════════════════════════════════
fn show_device_fat32(t: &mut Terminal, drive: &mut dyn BlockDevice, idx: usize) {
    let mut hdr = [0u8; TERM_COLS]; let mut hp = 0;
    append_str(&mut hdr, &mut hp, b"  VOLUMEN FAT32 (device ");
    append_u32(&mut hdr, &mut hp, idx as u32);
    append_str(&mut hdr, &mut hp, b"):");
    t.write_bytes(&hdr[..hp], LineColor::Header);

    let info = drive.device_info();

    if info.kind == DriveType::Atapi {
        t.write_line("  Tipo: CD-ROM (ATAPI) — sin MBR ni FAT32", LineColor::Info);
        t.write_empty();
        return;
    }

    let mut mbr = [0u8; 512];
    match drive.read_sectors(0, 1, &mut mbr) {
        Ok(()) => {
            let sig_ok = mbr[510] == 0x55 && mbr[511] == 0xAA;
            {
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  Firma MBR (0x55AA): ");
                if sig_ok {
                    append_str(&mut buf, &mut pos, b"VALIDA");
                    t.write_bytes(&buf[..pos], LineColor::Success);
                } else {
                    append_str(&mut buf, &mut pos, b"NO ENCONTRADA");
                    t.write_bytes(&buf[..pos], LineColor::Warning);
                }
            }

            // Check for GPT protective MBR
            let is_gpt = crate::drivers::storage::gpt::is_gpt_disk(&mbr);
            if is_gpt {
                t.write_line("  GPT protective MBR detectado (tipo 0xEE)", LineColor::Info);
                show_gpt_partitions(t, drive);
            } else {
                t.write_line("  Tabla de particiones MBR:", LineColor::Info);
                t.write_line("  #  Estado   Tipo    LBA inicio   Tamaño (sectores)", LineColor::Normal);
                for i in 0..4usize {
                    let off    = 0x1BE + i * 16;
                    let status = mbr[off];
                    let ptype  = mbr[off + 4];
                    let lba    = u32::from_le_bytes([mbr[off+8], mbr[off+9], mbr[off+10], mbr[off+11]]);
                    let size   = u32::from_le_bytes([mbr[off+12], mbr[off+13], mbr[off+14], mbr[off+15]]);
                    if ptype == 0 { continue; }

                    let kind_s: &[u8] = match ptype {
                        0x0B | 0x0C => b"FAT32   ",
                        0x0E        => b"FAT16   ",
                        0x83        => b"Linux   ",
                        0x07        => b"NTFS    ",
                        _           => b"Otro    ",
                    };

                    let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                    append_str(&mut buf, &mut pos, b"  ");
                    append_u32(&mut buf, &mut pos, (i + 1) as u32);
                    append_str(&mut buf, &mut pos, b"  ");
                    if status == 0x80 {
                        append_str(&mut buf, &mut pos, b"Activa   ");
                    } else {
                        append_str(&mut buf, &mut pos, b"Inactiva ");
                    }
                    buf[pos..pos + kind_s.len()].copy_from_slice(kind_s); pos += kind_s.len();
                    append_str(&mut buf, &mut pos, b"  ");
                    append_u32(&mut buf, &mut pos, lba);
                    append_str(&mut buf, &mut pos, b"          ");
                    append_u32(&mut buf, &mut pos, size);
                    t.write_bytes(&buf[..pos], LineColor::Normal);
                }
            }
        }
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  Error leyendo MBR: ");
            let em = ata_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            t.write_empty();
            return;
        }
    }

    t.write_empty();
    match Fat32Volume::mount(drive) {
        Ok(mut vol) => {
            let root = vol.root_cluster();
            t.write_line("  Estado FAT32: MONTADO", LineColor::Success);
            {
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  Cluster ra\xEDz : ");
                append_u32(&mut buf, &mut pos, root);
                t.write_bytes(&buf[..pos], LineColor::Normal);
            }
            let mut file_count = 0u32; let mut dir_count = 0u32;
            let _ = vol.list_dir(root, |e| {
                if e.is_dir { dir_count += 1; } else { file_count += 1; }
            });
            {
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  Entradas ra\xEDz: ");
                append_u32(&mut buf, &mut pos, dir_count);
                append_str(&mut buf, &mut pos, b" directorios, ");
                append_u32(&mut buf, &mut pos, file_count);
                append_str(&mut buf, &mut pos, b" archivos");
                t.write_bytes(&buf[..pos], LineColor::Normal);
            }
        }
        Err(_) => {
            t.write_line("  Estado FAT32: NO MONTADO — ejecuta 'mkfs' para formatear", LineColor::Warning);
        }
    }
    t.write_empty();
}

fn show_gpt_partitions(t: &mut Terminal, drive: &mut dyn BlockDevice) {
    let mut sector = [0u8; 512];
    if drive.read_sectors(1, 1, &mut sector).is_err() {
        t.write_line("  Error leyendo cabecera GPT", LineColor::Error);
        return;
    }

    if &sector[0..8] != b"EFI PART" {
        t.write_line("  Cabecera GPT invalida", LineColor::Error);
        return;
    }

    let partition_entry_lba = u64::from_le_bytes(match sector[72..80].try_into() { Ok(b) => b, Err(_) => return });
    let num_partition_entries = u32::from_le_bytes(match sector[80..84].try_into() { Ok(b) => b, Err(_) => return });
    let size_of_partition_entry = u32::from_le_bytes(match sector[84..88].try_into() { Ok(b) => b, Err(_) => return });

    if size_of_partition_entry < 128 {
        t.write_line("  Tamaño entrada GPT invalido", LineColor::Error);
        return;
    }

    let entry_size = size_of_partition_entry as usize;
    let _num_entries = num_partition_entries.min(128) as usize;
    let entries_per_sector = 512 / entry_size;
    if entries_per_sector == 0 {
        return;
    }

    let esp_guid: [u8; 16] = [
        0x28, 0x73, 0x2A, 0xC1, 0x1F, 0xF8, 0xD2, 0x11,
        0xBA, 0x4B, 0x00, 0xA0, 0xC9, 0x3E, 0xC9, 0x3B,
    ];
    let basic_data_guid: [u8; 16] = [
        0xA2, 0xA0, 0xD0, 0xEB, 0xE5, 0xB9, 0x33, 0x44,
        0x87, 0xC0, 0x68, 0xB6, 0xB7, 0x26, 0x99, 0xC7,
    ];

    let mut entry_buf = [0u8; 512];
    let mut shown = 0usize;
    let max_entries = num_partition_entries.min(128) as usize;

    t.write_line("  Tabla de particiones GPT:", LineColor::Info);
    t.write_line("  #  GUID                                    LBA inicio   Tamaño (sectores)  Tipo", LineColor::Normal);

    for i in 0..max_entries {
        let sector_idx = i / (512 / entry_size);
        let off_in_sector = (i % (512 / entry_size)) * entry_size;

        if off_in_sector == 0 {
            if drive.read_sectors(partition_entry_lba + sector_idx as u64, 1, &mut entry_buf).is_err() {
                return;
            }
        }

        if off_in_sector + 16 > 512 { continue; }

        let type_guid: &[u8; 16] = match entry_buf[off_in_sector..off_in_sector + 16].try_into() {
            Ok(g) => g,
            Err(_) => continue,
        };

        let is_fat32 = type_guid == &esp_guid || type_guid == &basic_data_guid;
        let kind_str: &[u8] = if is_fat32 { b"FAT32   " } else { b"Otro    " };

        if off_in_sector + 48 > 512 { continue; }
        let starting_lba = match entry_buf[off_in_sector + 32..off_in_sector + 40].try_into() {
            Ok(b) => u64::from_le_bytes(b),
            Err(_) => continue,
        };
        let ending_lba = match entry_buf[off_in_sector + 40..off_in_sector + 48].try_into() {
            Ok(b) => u64::from_le_bytes(b),
            Err(_) => continue,
        };
        if starting_lba == 0 { continue; }
        let size = ending_lba.saturating_sub(starting_lba) + 1;

        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  ");
        append_u32(&mut buf, &mut pos, (shown + 1) as u32);
        append_str(&mut buf, &mut pos, b"  ");
        append_u64(&mut buf, &mut pos, starting_lba);
        append_str(&mut buf, &mut pos, b"          ");
        append_u64(&mut buf, &mut pos, size);
        append_str(&mut buf, &mut pos, b"  ");
        buf[pos..pos + kind_str.len()].copy_from_slice(kind_str); pos += kind_str.len();
        t.write_bytes(&buf[..pos], LineColor::Normal);
        shown += 1;
    }
    if shown == 0 {
        t.write_line("  (sin particiones FAT32 detectadas en GPT)", LineColor::Warning);
    }
}

// DISKPART — Panel de información del disco
// Conserva AtaBus::scan() propio: es un comando de diagnóstico.
// ═══════════════════════════════════════════════════════════════════════════════

pub fn cmd_diskpart(t: &mut Terminal) {
    t.separator("DISKPART — GESTIÓN DE DISCO");

    let bus = AtaBus::scan();
    if bus.count() == 0 {
        t.write_line("  No se detectaron unidades ATA en el bus legacy.", LineColor::Warning);
    } else {
        t.write_line("  UNIDADES ATA (bus legacy):", LineColor::Header);
        t.write_line("  #   Canal         Tipo   Modo   Capacidad      Modelo", LineColor::Info);
        t.write_line("  --- -----------   -----  -----  -------------  -----", LineColor::Normal);

        for info in bus.iter() {
            let idx: usize = info.id as usize;
            let canal: &[u8] = match info.id {
                DriveId::Primary0   => b"ATA0-Master ",
                DriveId::Primary1   => b"ATA0-Slave  ",
                DriveId::Secondary0 => b"ATA1-Master ",
                DriveId::Secondary1 => b"ATA1-Slave  ",
            };
            let kind: &[u8]  = match info.kind { DriveType::Atapi => b"ATAPI", DriveType::RamDisk => b"RAM  ", DriveType::Ata => b"ATA  ", DriveType::Nvme { .. } => b"NVMe " };
            let mode: &[u8]  = if info.lba48 { b"LBA48" } else { b"LBA28" };

            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  ");
            append_u32(&mut buf, &mut pos, idx as u32);
            append_str(&mut buf, &mut pos, b"   ");
            buf[pos..pos + canal.len()].copy_from_slice(canal); pos += canal.len();
            append_str(&mut buf, &mut pos, b"  ");
            buf[pos..pos + kind.len()].copy_from_slice(kind); pos += kind.len();
            append_str(&mut buf, &mut pos, b"  ");
            buf[pos..pos + mode.len()].copy_from_slice(mode); pos += mode.len();
            append_str(&mut buf, &mut pos, b"  ");
            append_mib(&mut buf, &mut pos, info.capacity_mib);
            append_str(&mut buf, &mut pos, b"       ");
            let m  = info.model_str().as_bytes();
            let ml = m.len().min(TERM_COLS - pos);
            buf[pos..pos + ml].copy_from_slice(&m[..ml]); pos += ml;
            t.write_bytes(&buf[..pos], LineColor::Normal);
        }
        t.write_empty();
    }

    let reg_count = registry::device_count();
    if reg_count > 0 {
        t.write_line("  DISPOSITIVOS REGISTRADOS:", LineColor::Header);
        t.write_line("  #   Tipo   Capacidad      Modelo", LineColor::Info);
        t.write_line("  --- -----  -------------  -----", LineColor::Normal);
        for i in 0..reg_count {
            let info = registry::with_device(i, |d| d.map(|d| d.device_info()));
            if let Some(info) = info {
                let kind_s: &[u8] = match info.kind { DriveType::Atapi => b"ATAPI", DriveType::RamDisk => b"RAM  ", DriveType::Ata => b"ATA  ", DriveType::Nvme { .. } => b"NVMe " };
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  ");
                append_u32(&mut buf, &mut pos, i as u32);
                append_str(&mut buf, &mut pos, b"   ");
                buf[pos..pos + kind_s.len()].copy_from_slice(kind_s); pos += kind_s.len();
                append_str(&mut buf, &mut pos, b"  ");
                append_mib(&mut buf, &mut pos, info.capacity_mib);
                append_str(&mut buf, &mut pos, b"       ");
                let m  = info.model_str().as_bytes();
                let ml = m.len().min(TERM_COLS - pos);
                buf[pos..pos + ml].copy_from_slice(&m[..ml]); pos += ml;
                t.write_bytes(&buf[..pos], LineColor::Normal);
            }
        }
        t.write_empty();

        for i in 0..reg_count {
            registry::with_device(i, |d| {
                if let Some(drive) = d {
                    show_device_fat32(t, drive, i);
                }
            });
        }
    } else {
        t.write_line("  No hay dispositivos de bloque registrados.", LineColor::Warning);
    }

    t.write_empty();
    t.write_line("  COMANDOS DISPONIBLES:", LineColor::Header);
    t.write_line("    ls   [ruta]          Listar directorio", LineColor::Normal);
    t.write_line("    cd   <ruta>          Cambiar directorio", LineColor::Normal);
    t.write_line("    pwd                  Directorio actual", LineColor::Normal);
    t.write_line("    cat  <archivo>       Ver contenido", LineColor::Normal);
    t.write_line("    edit <archivo>       Editar texto (tipo nano)", LineColor::Normal);
    t.write_line("    touch <archivo>      Crear archivo vacío", LineColor::Normal);
    t.write_line("    write <arch> <texto> Escribir en archivo", LineColor::Normal);
    t.write_line("    mkdir <nombre>       Crear directorio", LineColor::Normal);
    t.write_line("    rm    <ruta>         Eliminar", LineColor::Normal);
    t.write_line("    mv    <src> <dst>    Renombrar", LineColor::Normal);
    t.write_line("    stat  <ruta>         Información detallada", LineColor::Normal);
    t.write_line("    tree  [ruta]         Árbol de directorios", LineColor::Normal);
    t.write_empty();
}

pub fn cmd_diskinfo(t: &mut Terminal) {
    cmd_diskpart(t);
}

// ═══════════════════════════════════════════════════════════════════════════════
// COMANDOS ATA RAW — v0.8.0: Primary0 usa caché, otros drives scan puntual
// ═══════════════════════════════════════════════════════════════════════════════
