//! Órdenes que cambian o abren lo que ya existe: `rm`, `stat`, `mv` y `edit`.
//!
//! Separado de `console/terminal/commands/disk.rs` sin cambios en el código (T-266).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

pub fn cmd_rm(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    if args.is_empty() {
        t.write_line("  Uso: rm <archivo_o_directorio>", LineColor::Warning);
        return;
    }

    let mut abs = [0u8; 256];
    let abs_len = make_abs_path(&t.cwd, t.cwd_len, args, &mut abs);
    let abs_str = core::str::from_utf8(&abs[..abs_len]).unwrap_or("");

    // [b188] Raiz ext2 (o cualquier volumen del contrato FileSystem): `rm` del
    // shell del nucleo solo sabia de RamFS y FAT; sobre / decia "no encontrado".
    if crate::drivers::storage::vfs::is_fs_path(abs_str) && !crate::drivers::storage::vfs::is_ramfs_path(abs_str) {
        let es_dir = crate::drivers::storage::vfs::es_dir_fs(abs_str);
        // [T-170] ext2 reutiliza los números de inodo: los atributos extendidos
        // del borrado no pasan al siguiente fichero que reciba el suyo.
        let dying = crate::syscall::xattr::inode_dying_with(abs_str);
        let r = crate::drivers::storage::vfs::with_fs(abs_str, |fs| if es_dir { fs.rmdir(abs_str) } else { fs.unlink(abs_str) });
        match r {
            Some(Ok(())) => {
                crate::syscall::xattr::forget_removed_inode(dying);
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  [OK] Eliminado: ");
                let nl = args.len().min(TERM_COLS - pos);
                buf[pos..pos + nl].copy_from_slice(&args[..nl]); pos += nl;
                t.write_bytes(&buf[..pos], LineColor::Success);
            }
            Some(Err(_)) => t.write_line(if es_dir { "  rm: no se pudo eliminar el directorio (¿no vacio?)" } else { "  rm: archivo no encontrado" }, LineColor::Error),
            None => t.write_line("  rm: volumen no montado", LineColor::Error),
        }
        return;
    }
    if crate::drivers::storage::vfs::is_ramfs_path(abs_str) {
        let ok = crate::drivers::storage::vfs::with_ramfs(|ram| ram.unlink(abs_str));
        if ok {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [OK] Eliminado: ");
            let nl = args.len().min(TERM_COLS - pos);
            buf[pos..pos + nl].copy_from_slice(&args[..nl]); pos += nl;
            t.write_bytes(&buf[..pos], LineColor::Success);
        } else {
            t.write_line("  rm: archivo no encontrado en RamFS", LineColor::Error);
        }
        return;
    }

    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };
    let name = basename(core::str::from_utf8(args).unwrap_or(""));
    let cluster = mnt.resolve(core::str::from_utf8(&t.cwd[..t.cwd_len]).unwrap_or("/"))
                     .unwrap_or(mnt.root_cluster());

    let entry = match vol.find_entry(cluster, name) {
        Ok(e) => e,
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  rm: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            return;
        }
    };

    match vol.delete_entry(&entry) {
        Ok(()) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [OK] Eliminado: ");
            let nl = args.len().min(TERM_COLS - pos);
            buf[pos..pos + nl].copy_from_slice(&args[..nl]); pos += nl;
            t.write_bytes(&buf[..pos], LineColor::Success);
        }
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  rm: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
        }
    }
}

pub fn cmd_stat(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    if args.is_empty() {
        t.write_line("  Uso: stat <archivo_o_directorio>", LineColor::Warning);
        return;
    }

    let mut abs = [0u8; 256];
    let abs_len = make_abs_path(&t.cwd, t.cwd_len, args, &mut abs);
    let abs_str = core::str::from_utf8(&abs[..abs_len]).unwrap_or("");

    if crate::drivers::storage::vfs::is_ramfs_path(abs_str) {
        let stat_res = crate::drivers::storage::vfs::with_ramfs(|ram| {
            ram.find(abs_str).map(|idx| (ram.files[idx].is_dir, ram.files[idx].data.len()))
        });

        match stat_res {
            Some((is_dir, size)) => {
                t.separador("INFORMACIÓN DE ENTRADA (RamFS)");
                {
                    let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                    append_str(&mut buf, &mut pos, b"  Ruta     : ");
                    let nl = abs_len.min(TERM_COLS - pos);
                    buf[pos..pos + nl].copy_from_slice(&abs[..nl]); pos += nl;
                    t.write_bytes(&buf[..pos], LineColor::Normal);
                }
                {
                    let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                    append_str(&mut buf, &mut pos, b"  Tipo     : ");
                    if is_dir { append_str(&mut buf, &mut pos, b"Directorio en memoria"); }
                    else      { append_str(&mut buf, &mut pos, b"Archivo en memoria (RamFS)"); }
                    t.write_bytes(&buf[..pos], LineColor::Normal);
                }
                {
                    let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                    append_str(&mut buf, &mut pos, b"  Tama\xF1o     : ");
                    append_u32(&mut buf, &mut pos, size as u32);
                    append_str(&mut buf, &mut pos, b" bytes");
                    t.write_bytes(&buf[..pos], LineColor::Normal);
                }
                return;
            }
            None => {
                t.write_line("  stat: entrada no encontrada en RamFS", LineColor::Error);
                return;
            }
        }
    }

    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };
    let name = basename(core::str::from_utf8(args).unwrap_or(""));
    let cluster = mnt.resolve(core::str::from_utf8(&t.cwd[..t.cwd_len]).unwrap_or("/"))
                     .unwrap_or(mnt.root_cluster());

    let entry = match vol.find_entry(cluster, name) {
        Ok(e) => e,
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  stat: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            return;
        }
    };

    t.separador("INFORMACIÓN DE ENTRADA");
    {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  Nombre   : ");
        let nb = entry.name_str().as_bytes();
        let nl = nb.len().min(TERM_COLS - pos);
        buf[pos..pos + nl].copy_from_slice(&nb[..nl]); pos += nl;
        t.write_bytes(&buf[..pos], LineColor::Normal);
    }
    {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  Tipo     : ");
        if entry.is_dir { append_str(&mut buf, &mut pos, b"Directorio"); }
        else            { append_str(&mut buf, &mut pos, b"Archivo"); }
        t.write_bytes(&buf[..pos], LineColor::Normal);
    }
    {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  Tama\xF1o     : ");
        append_u32(&mut buf, &mut pos, entry.size);
        append_str(&mut buf, &mut pos, b" bytes  (");
        append_u32(&mut buf, &mut pos, entry.size / 1024 + 1);
        append_str(&mut buf, &mut pos, b" KiB aprox)");
        t.write_bytes(&buf[..pos], LineColor::Normal);
    }
    {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  Cluster  : ");
        append_u32(&mut buf, &mut pos, entry.cluster);
        t.write_bytes(&buf[..pos], LineColor::Normal);
    }
    {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  Sector   : LBA ");
        append_u32(&mut buf, &mut pos, entry.dir_sector as u32);
        append_str(&mut buf, &mut pos, b"  offset ");
        append_u32(&mut buf, &mut pos, entry.dir_offset as u32);
        t.write_bytes(&buf[..pos], LineColor::Normal);
    }
    t.write_empty();
}

pub fn cmd_mv(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    let sp = match args.iter().position(|&b| b == b' ') {
        Some(i) => i,
        None => {
            t.write_line("  Uso: mv <origen> <destino>", LineColor::Warning);
            return;
        }
    };

    let src_bytes = trim(&args[..sp]);
    let dst_bytes = trim(&args[sp + 1..]);
    let src_name = core::str::from_utf8(src_bytes).unwrap_or("");
    let dst_name = core::str::from_utf8(dst_bytes).unwrap_or("");

    if src_name.is_empty() || dst_name.is_empty() {
        t.write_line("  mv: origen o destino vacío.", LineColor::Warning);
        return;
    }

    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };
    let cluster = mnt.resolve(core::str::from_utf8(&t.cwd[..t.cwd_len]).unwrap_or("/"))
                     .unwrap_or(mnt.root_cluster());

    let src_entry = match vol.find_entry(cluster, src_name) {
        Ok(e) => e,
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  mv: origen no encontrado: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            return;
        }
    };

    let new_entry_result = if src_entry.is_dir {
        vol.create_dir(cluster, dst_name)
    } else {
        vol.create_file(cluster, dst_name)
    };

    let mut new_entry = match new_entry_result {
        Ok(e) => e,
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  mv: no se pudo crear destino: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            return;
        }
    };

    if !src_entry.is_dir && src_entry.size > 0 {
        const MAX: usize = 65536;
        let mut buf_data = [0u8; MAX];
        let read_len = src_entry.size.min(MAX as u32) as usize;
        let real = match vol.read_file(&src_entry, &mut buf_data[..read_len]) {
            Ok(n) => n,
            Err(_) => 0,
        };
        if real > 0 {
            let _ = vol.write_file(&mut new_entry, &buf_data[..real]);
        }
    }

    match vol.delete_entry(&src_entry) {
        Ok(()) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [OK] ");
            let sl = src_bytes.len().min(30);
            buf[pos..pos + sl].copy_from_slice(&src_bytes[..sl]); pos += sl;
            append_str(&mut buf, &mut pos, b" -> ");
            let dl = dst_bytes.len().min(30);
            buf[pos..pos + dl].copy_from_slice(&dst_bytes[..dl]); pos += dl;
            t.write_bytes(&buf[..pos], LineColor::Success);
        }
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  mv: no se pudo eliminar origen: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
        }
    }
}

/// `edit <archivo>` — Abre el editor de texto tipo nano.
///
/// CAMBIO v0.8.0: eliminado AtaBus::scan() para obtener el DriveInfo.
/// En su lugar se usa get_cached_drive_info() del caché global.
pub fn cmd_edit(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    if args.is_empty() {
        t.write_line("  Uso: edit <archivo>", LineColor::Warning);
        return;
    }

    // [CICLO 51 / L3] edicion por el contrato FileSystem (raiz ext2,
    // ramfs): el editor guarda con `write_file_fs`; la FAT solo si la
    // raiz no esta montada.
    {
        let mut abs = [0u8; 256];
        let abs_len = make_abs_path(&t.cwd, t.cwd_len, args, &mut abs);
        let abs_str = core::str::from_utf8(&abs[..abs_len]).unwrap_or("");
        if crate::drivers::storage::vfs::is_fs_path(abs_str) {
            if crate::drivers::storage::vfs::es_dir_fs(abs_str) {
                t.write_line("  edit: es un directorio.", LineColor::Error);
                return;
            }
            let existe = crate::drivers::storage::vfs::tam_fs(abs_str).is_some();
            if !existe {
                if !crate::drivers::storage::vfs::write_file_fs(abs_str, &[]) {
                    t.write_line("  edit: no se pudo crear el archivo.", LineColor::Error);
                    return;
                }
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  Archivo nuevo: ");
                let nl = args.len().min(40);
                buf[pos..pos + nl].copy_from_slice(&args[..nl]); pos += nl;
                t.write_bytes(&buf[..pos], LineColor::Info);
            }
            let mut content: Box<[u8; crate::console::terminal::editor::EDITOR_MAX_BYTES]> = {
                use alloc::vec;
                vec![0u8; crate::console::terminal::editor::EDITOR_MAX_BYTES].try_into().unwrap_or_else(|_| alloc::boxed::Box::new([0u8; crate::console::terminal::editor::EDITOR_MAX_BYTES]))
            };
            let content_len = crate::drivers::storage::vfs::read_fs(abs_str, 0, &mut *content).unwrap_or(0);
            let drive_info = registry::with_device(0, |d| d.map(|d| d.device_info()));
            if let Some(drive_info) = drive_info {
                t.editor = Some(EditorState::new_text_contrato(content, content_len, drive_info, &abs[..abs_len]));
                let mut msg = [0u8; TERM_COLS]; let mut mp = 0;
                append_str(&mut msg, &mut mp, b"  Abriendo editor de texto: ");
                let nl = args.len().min(40);
                msg[mp..mp + nl].copy_from_slice(&args[..nl]); mp += nl;
                t.write_bytes(&msg[..mp], LineColor::Info);
            } else {
                t.write_line("  edit: drive no disponible.", LineColor::Error);
            }
            return;
        }
    }

    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };
    let name = core::str::from_utf8(args).unwrap_or("archivo");
    let cluster = mnt.resolve(core::str::from_utf8(&t.cwd[..t.cwd_len]).unwrap_or("/"))
                     .unwrap_or(mnt.root_cluster());

    let entry = match vol.find_entry(cluster, name) {
        Ok(e) => {
            if e.is_dir {
                t.write_line("  edit: es un directorio.", LineColor::Error);
                return;
            }
            e
        }
        Err(FatError::NotFound) => {
            match vol.create_file(cluster, name) {
                Ok(e) => {
                    let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                    append_str(&mut buf, &mut pos, b"  Archivo nuevo: ");
                    let nl = args.len().min(40);
                    buf[pos..pos + nl].copy_from_slice(&args[..nl]); pos += nl;
                    t.write_bytes(&buf[..pos], LineColor::Info);
                    e
                }
                Err(e) => {
                    let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                    append_str(&mut buf, &mut pos, b"  edit: no se pudo crear: ");
                    let em = fat_err_msg(e);
                    buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
                    t.write_bytes(&buf[..pos], LineColor::Error);
                    return;
                }
            }
        }
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  edit: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            return;
        }
    };

    let mut content: Box<[u8; crate::console::terminal::editor::EDITOR_MAX_BYTES]> = {
        use alloc::vec;
                vec![0u8; crate::console::terminal::editor::EDITOR_MAX_BYTES].try_into().unwrap_or_else(|_| alloc::boxed::Box::new([0u8; crate::console::terminal::editor::EDITOR_MAX_BYTES]))
    };
    let content_len = if entry.size > 0 {
        vol.read_file(&entry, &mut *content).unwrap_or(0)
    } else {
        0
    };

    let mut full_path = [0u8; 256];
    let fpl = make_abs_path(&t.cwd, t.cwd_len, args, &mut full_path);

    let drive_info = registry::with_device(0, |d| d.map(|d| d.device_info()));
    if let Some(drive_info) = drive_info {
        t.editor = Some(EditorState::new_text(
            content, content_len,
            entry, drive_info, 0usize,
            &full_path[..fpl],
        ));
        let mut msg = [0u8; TERM_COLS]; let mut mp = 0;
        append_str(&mut msg, &mut mp, b"  Abriendo editor de texto: ");
        let nl = args.len().min(40);
        msg[mp..mp + nl].copy_from_slice(&args[..nl]); mp += nl;
        t.write_bytes(&msg[..mp], LineColor::Info);
    } else {
        t.write_line("  edit: drive no disponible.", LineColor::Error);
    }
}
