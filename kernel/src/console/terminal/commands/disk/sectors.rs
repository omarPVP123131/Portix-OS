//! Órdenes de sectores y formato: `diskread`, `diskedit`, `diskwrite` y `mkfs`.
//!
//! Separado de `console/terminal/commands/disk.rs` sin cambios en el código (T-266).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

fn read_sector_raw(drv_idx: usize, lba: u64, sector: &mut [u8; 512]) -> Result<(), AtaError> {
    if drv_idx == 0 {
        registry::with_device(0, |d| {
            let drive = d.ok_or(AtaError::NoDrive)?;
            drive.read_sectors(lba, 1, sector)
        })
    } else {
        let bus = AtaBus::scan();
        let id = drive_id(drv_idx);
        let info = bus.info(id).ok_or(AtaError::NoDrive)?;
        let mut drive = crate::drivers::storage::ata::AtaDrive::from_info(*info);
        drive.read_sectors(lba, 1, sector)
    }
}

pub fn cmd_diskread(t: &mut Terminal, args: &[u8]) {
    let (lba, drv_idx) = parse_lba_drive(args);

    // Verificar límites
    if drv_idx == 0 {
        let out_of_range = registry::with_device(0, |d| {
            d.map(|d| lba >= d.total_sectors()).unwrap_or(false)
        });
        if out_of_range {
            t.write_line("  Error: LBA fuera de rango.", LineColor::Error); return;
        }
    } else {
        let bus = AtaBus::scan();
        let id = drive_id(drv_idx);
        if let Some(info) = bus.info(id) {
            if lba >= info.total_sectors {
                t.write_line("  Error: LBA fuera de rango.", LineColor::Error); return;
            }
        } else {
            t.write_line("  Error: drive no detectado.", LineColor::Error); return;
        }
    }

    let mut sector = [0u8; 512];
    if let Err(e) = read_sector_raw(drv_idx, lba, &mut sector) {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  Error leyendo LBA ");
        append_u32(&mut buf, &mut pos, lba as u32);
        append_str(&mut buf, &mut pos, b": ");
        let em = ata_err_msg(e);
        buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
        t.write_bytes(&buf[..pos], LineColor::Error);
        return;
    }

    // Hexdump
    {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  Sector LBA=");
        append_u32(&mut buf, &mut pos, lba as u32);
        append_str(&mut buf, &mut pos, b"  drive=");
        append_u32(&mut buf, &mut pos, drv_idx as u32);
        t.write_bytes(&buf[..pos], LineColor::Info);
    }
    t.write_line("  Offset   00 01 02 03 04 05 06 07  08 09 0A 0B 0C 0D 0E 0F  ASCII",
                 LineColor::Header);

    const H: &[u8] = b"0123456789ABCDEF";
    for row in 0..32usize {
        let base = row * 16;
        let mut line = [0u8; TERM_COLS]; let mut lp = 0;
        append_str(&mut line, &mut lp, b"  ");
        let off = base as u16;
        line[lp] = H[((off >> 12) & 0xF) as usize]; lp += 1;
        line[lp] = H[((off >>  8) & 0xF) as usize]; lp += 1;
        line[lp] = H[((off >>  4) & 0xF) as usize]; lp += 1;
        line[lp] = H[(off & 0xF)  as usize];         lp += 1;
        append_str(&mut line, &mut lp, b"   ");
        for col in 0..16usize {
            if col == 8 { append_str(&mut line, &mut lp, b" "); }
            let b = sector[base + col];
            line[lp] = H[(b >> 4) as usize]; lp += 1;
            line[lp] = H[(b & 0xF) as usize]; lp += 1;
            append_str(&mut line, &mut lp, b" ");
        }
        append_str(&mut line, &mut lp, b" ");
        for col in 0..16usize {
            let b = sector[base + col];
            line[lp] = if b >= 0x20 && b < 0x7F { b } else { b'.' };
            lp += 1;
        }
        t.write_bytes(&line[..lp], if row % 2 == 0 { LineColor::Normal } else { LineColor::Info });
    }

    if lba == 0 {
        if sector[510] == 0x55 && sector[511] == 0xAA {
            t.write_line("  [MBR] Firma 0x55AA valida.", LineColor::Success);
        } else {
            t.write_line("  [MBR] Sin firma 0x55AA.", LineColor::Warning);
        }
    }
    t.write_empty();
}

pub fn cmd_diskedit(t: &mut Terminal, args: &[u8]) {
    let (lba, drv_idx) = parse_lba_drive(args);

    if drv_idx == 0 {
        let (info, sector) = match registry::with_device(0, |d| {
            let drive = match d {
                Some(d) => d,
                None => { return None; }
            };
            if lba >= drive.total_sectors() {
                return None;
            }
            let info = drive.device_info();
            let mut sector = [0u8; 512];
            drive.read_sectors(lba, 1, &mut sector).ok()?;
            Some((info, sector))
        }) {
            Some(v) => v,
            None => { t.write_line("  Error: dispositivo 0 no disponible o fuera de rango.", LineColor::Error); return; }
        };
        {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  Abriendo editor hex: LBA=");
            append_u32(&mut buf, &mut pos, lba as u32);
            append_str(&mut buf, &mut pos, b" drive=");
            append_u32(&mut buf, &mut pos, drv_idx as u32);
            t.write_bytes(&buf[..pos], LineColor::Info);
        }
        t.editor = Some(EditorState::new_hex(sector, lba, info, drv_idx));
    } else {
        let bus = AtaBus::scan();
        let id = drive_id(drv_idx);
        let info = match bus.info(id) {
            Some(i) => *i,
            None => {
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  Error: drive ");
                append_u32(&mut buf, &mut pos, drv_idx as u32);
                append_str(&mut buf, &mut pos, b" no detectado.");
                t.write_bytes(&buf[..pos], LineColor::Error);
                return;
            }
        };
        if lba >= info.total_sectors {
            t.write_line("  Error: LBA fuera de rango.", LineColor::Error); return;
        }
        let mut drive = crate::drivers::storage::ata::AtaDrive::from_info(info);
        let mut sector = [0u8; 512];
        if let Err(e) = drive.read_sectors(lba, 1, &mut sector) {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  Error leyendo sector: ");
            let em = ata_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            return;
        }
        {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  Abriendo editor hex: LBA=");
            append_u32(&mut buf, &mut pos, lba as u32);
            append_str(&mut buf, &mut pos, b" drive=");
            append_u32(&mut buf, &mut pos, drv_idx as u32);
            t.write_bytes(&buf[..pos], LineColor::Info);
        }
        t.editor = Some(EditorState::new_hex(sector, lba, info, drv_idx));
    }
}

pub fn cmd_diskwrite(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    let sp = match args.iter().position(|&b| b == b' ') {
        Some(i) => i,
        None => {
            t.write_line("  Uso: diskwrite <lba> <0xPATRON>", LineColor::Warning);
            return;
        }
    };

    let lba = match parse_u64(&args[..sp]) {
        Some(n) => n,
        None => { t.write_line("  Error: LBA inválido.", LineColor::Error); return; }
    };
    let pat = match parse_hex(trim(&args[sp + 1..])) {
        Some(n) => (n & 0xFF) as u8,
        None => { t.write_line("  Error: patrón inválido (usa 0xNN).", LineColor::Error); return; }
    };

    if lba < 68 {
        t.write_line("  [ADVERTENCIA] LBA en area de boot (0-67). El sistema puede volverse inarrancable.", LineColor::Error);
    }

    let buf = [pat; 512];
    let result = registry::with_device(0, |d| {
        let drive = match d {
            Some(d) => d,
            None => { return None; }
        };
        if lba >= drive.total_sectors() {
            return None;
        }
        drive.write_sectors(lba, 1, &buf).ok()
    });
    match result {
        Some(()) => {
            let mut line = [0u8; TERM_COLS]; let mut lp = 0;
            append_str(&mut line, &mut lp, b"  [OK] Sector LBA=");
            append_u32(&mut line, &mut lp, lba as u32);
            append_str(&mut line, &mut lp, b" rellenado con 0x");
            const H: &[u8] = b"0123456789ABCDEF";
            line[lp] = H[(pat >> 4) as usize]; lp += 1;
            line[lp] = H[(pat & 0xF) as usize]; lp += 1;
            t.write_bytes(&line[..lp], LineColor::Success);
        }
        None => { t.write_line("  Error: fallo al escribir sector.", LineColor::Error); }
    }
}

fn parse_device_arg(args: &[u8]) -> Option<usize> {
    let a = trim(args);
    if a.is_empty() { return None; }
    parse_u64(a).map(|n| n as usize)
}

pub fn cmd_mkfs(t: &mut Terminal, args: &[u8]) {
    let dev_idx = match parse_device_arg(args) {
        Some(n) => n,
        None => {
            let mut found: Option<usize> = None;
            for i in 0..registry::device_count() {
                let valid = registry::with_device(i, |d| {
                    d.map(|d| d.device_info().kind != DriveType::Atapi && d.total_sectors() > 0)
                     .unwrap_or(false)
                });
                if valid {
                    found = Some(i);
                    break;
                }
            }
            match found {
                Some(i) => i,
                None => {
                    t.write_line("  Uso: mkfs [device]", LineColor::Info);
                    t.write_line("    mkfs 1        Formatear device 1", LineColor::Normal);
                    t.write_line("    mkfs          Formatear primer device ATA no-ATAPI", LineColor::Normal);
                    t.write_empty();
                    return;
                }
            }
        }
    };

    registry::with_device(dev_idx, |d| {
        let drive = match d {
            Some(d) => d,
            None => {
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  Error: device ");
                append_u32(&mut buf, &mut pos, dev_idx as u32);
                append_str(&mut buf, &mut pos, b" no disponible.");
                t.write_bytes(&buf[..pos], LineColor::Error);
                return;
            }
        };

        let info = drive.device_info();
        if info.kind == DriveType::Atapi {
            t.write_line("  Error: no se puede formatear un CD-ROM (ATAPI).", LineColor::Error);
            t.write_line("  Especifica un device ATA valido (ej: 'mkfs 1').", LineColor::Normal);
            return;
        }
        if info.kind == DriveType::RamDisk {
            t.write_line("  Error: ese device es la raiz en RAM de la ISO (sistema en uso).", LineColor::Error);
            t.write_line("  Especifica un device ATA valido (ej: 'mkfs 1').", LineColor::Normal);
            return;
        }

        let total_secs = drive.total_sectors();
        if total_secs == 0 {
            t.write_line("  Error: el dispositivo tiene 0 sectores.", LineColor::Error);
            return;
        }

        let mut mb = [0u8; 32]; let mut mp = 0;
        append_u32(&mut mb, &mut mp, (total_secs / 2048) as u32);
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  Formateando device ");
        append_u32(&mut buf, &mut pos, dev_idx as u32);
        append_str(&mut buf, &mut pos, b" (");
        append_u32(&mut buf, &mut pos, total_secs as u32);
        append_str(&mut buf, &mut pos, b" sectores = ");
        t.write_bytes(&buf[..pos], LineColor::Info);
        t.write_bytes(&mb[..mp], LineColor::Info);
        t.write_line(" MiB)...", LineColor::Info);

        match mkfs::auto_format(drive, total_secs) {
        Some(root_clus) => {
            invalidate_vol_cache();
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [OK] Formato completado. Cluster raiz: ");
            append_u32(&mut buf, &mut pos, root_clus);
            t.write_bytes(&buf[..pos], LineColor::Success);

            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  Dispositivo ");
            append_u32(&mut buf, &mut pos, dev_idx as u32);
            append_str(&mut buf, &mut pos, b" listo para usar.");
            t.write_bytes(&buf[..pos], LineColor::Normal);
            t.write_line("  Ejecuta 'diskpart' para verificar el estado.", LineColor::Normal);
        }
            None => {
                invalidate_vol_cache();
                t.write_line("  [ERROR] Fallo al formatear el dispositivo.", LineColor::Error);
                t.write_line("  Verifica que no este en uso y tenga al menos 8 MB.", LineColor::Warning);
            }
        }
    });
}
