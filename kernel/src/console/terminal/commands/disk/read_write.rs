//! Órdenes para leer y crear ficheros en el volumen FAT32: `cat`, `touch`, `write` y `mkdir`.
//!
//! Separado de `console/terminal/commands/disk.rs` sin cambios en el código (T-266).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

pub fn cmd_cat(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    if args.is_empty() {
        t.write_line("  Uso: cat <archivo>", LineColor::Warning);
        return;
    }

    let mut abs = [0u8; 256];
    let abs_len = make_abs_path(&t.cwd, t.cwd_len, args, &mut abs);
    let abs_str = core::str::from_utf8(&abs[..abs_len]).unwrap_or("");

    if crate::drivers::storage::procfs::is_procfs_path(abs_str) {
        if let Some((ft, is_dir)) = crate::drivers::storage::procfs::resolve_proc_path(abs_str) {
            if is_dir {
                t.write_line("  cat: es un directorio", LineColor::Warning);
                return;
            }
            let content = crate::drivers::storage::procfs::generate_content(ft);
            if let Ok(s) = core::str::from_utf8(&content) {
                for line in s.lines() {
                    t.write_line(line, LineColor::Normal);
                }
            }
            return;
        } else {
            t.write_line("  cat: entrada no encontrada en /proc", LineColor::Error);
            return;
        }
    }

    if crate::drivers::storage::vfs::is_fs_path(abs_str) {
        let mut content = [0u8; 8192];
        // [CICLO 51] por el contrato FileSystem (ramfs o ext2 raiz)
        let read_res = if crate::drivers::storage::vfs::es_dir_fs(abs_str) {
            Err("es un directorio. Usa 'ls' para listar su contenido.")
        } else {
            match crate::drivers::storage::vfs::read_fs(abs_str, 0, &mut content) {
                Ok(n) => Ok(n),
                Err(_) => Err("Entrada no encontrada"),
            }
        };

        match read_res {
            Ok(bytes) => {
                let mut hdr = [0u8; TERM_COLS]; let mut hp = 0;
                append_str(&mut hdr, &mut hp, b"  --- ");
                let nb = args.len().min(50);
                hdr[hp..hp + nb].copy_from_slice(&args[..nb]); hp += nb;
                append_str(&mut hdr, &mut hp, b" (");
                append_u32(&mut hdr, &mut hp, bytes as u32);
                append_str(&mut hdr, &mut hp, b" bytes) ---");
                t.write_bytes(&hdr[..hp], LineColor::Header);

                let mut start = 0usize;
                let mut line_n = 1u32;
                for i in 0..bytes {
                    let is_nl = content[i] == b'\n' || content[i] == b'\r';
                    let is_end = i + 1 == bytes;
                    if is_nl || is_end {
                        let end = if is_end && !is_nl { i + 1 } else { i };
                        if end > start {
                            let chunk = &content[start..end];
                            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                            append_str(&mut buf, &mut pos, b"  ");
                            append_u32(&mut buf, &mut pos, line_n);
                            append_str(&mut buf, &mut pos, b"  ");
                            if pos < 6 { buf[pos] = b' '; pos += 1; }
                            for &b in chunk {
                                if pos >= TERM_COLS - 1 { break; }
                                buf[pos] = if b >= 0x20 && b < 0x7F { b } else if b == b'\t' { b' ' } else { b'.' };
                                pos += 1;
                            }
                            t.write_bytes(&buf[..pos], LineColor::Normal);
                            line_n += 1;
                        }
                        if content[i] == b'\r' && i + 1 < bytes && content[i + 1] == b'\n' {
                            start = i + 2;
                        } else {
                            start = i + 1;
                        }
                    }
                }
                t.write_empty();
                return;
            }
            Err(e) => {
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  cat: ");
                append_str(&mut buf, &mut pos, e.as_bytes());
                t.write_bytes(&buf[..pos], LineColor::Error);
                return;
            }
        }
    }

    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };

    let name = basename(core::str::from_utf8(args).unwrap_or(""));
    let mut parent = [0u8; 256]; let parent_len;
    {
        parent_len = parent_copy(core::str::from_utf8(&abs[..abs_len]).unwrap_or("/"), &mut parent);
    }

    let dir_cluster = match resolve_path(vol, mnt, &parent, parent_len, b".") {
        Ok(c) => c,
        Err(_) => {
            mnt.resolve(core::str::from_utf8(&t.cwd[..t.cwd_len]).unwrap_or("/"))
               .unwrap_or(mnt.root_cluster())
        }
    };

    let entry = match vol.find_entry(dir_cluster, name) {
        Ok(e) => e,
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  cat: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            return;
        }
    };

    if entry.is_dir {
        t.write_line("  cat: es un directorio. Usa 'ls' para listar su contenido.", LineColor::Warning);
        return;
    }

    const MAX_READ: usize = 8192;
    let mut content = [0u8; MAX_READ];
    let bytes = match vol.read_file(&entry, &mut content) {
        Ok(n) => n,
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  cat: error leyendo: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            return;
        }
    };

    {
        let mut hdr = [0u8; TERM_COLS]; let mut hp = 0;
        append_str(&mut hdr, &mut hp, b"  --- ");
        let nb = args.len().min(50);
        hdr[hp..hp + nb].copy_from_slice(&args[..nb]); hp += nb;
        append_str(&mut hdr, &mut hp, b" (");
        append_u32(&mut hdr, &mut hp, bytes as u32);
        append_str(&mut hdr, &mut hp, b" bytes) ---");
        t.write_bytes(&hdr[..hp], LineColor::Header);
    }

    let mut start = 0usize;
    let mut line_n = 1u32;
    for i in 0..bytes {
        let is_nl = content[i] == b'\n' || content[i] == b'\r';
        let is_end = i + 1 == bytes;
        if is_nl || is_end {
            let end = if is_end && !is_nl { i + 1 } else { i };
            if end > start {
                let chunk = &content[start..end];
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  ");
                append_u32(&mut buf, &mut pos, line_n);
                append_str(&mut buf, &mut pos, b"  ");
                if pos < 6 { buf[pos] = b' '; pos += 1; }
                for &b in chunk {
                    if pos >= TERM_COLS - 1 { break; }
                    buf[pos] = if b >= 0x20 && b < 0x7F { b } else if b == b'\t' { b' ' } else { b'.' };
                    pos += 1;
                }
                t.write_bytes(&buf[..pos], LineColor::Normal);
                line_n += 1;
            }
            if content[i] == b'\r' && i + 1 < bytes && content[i + 1] == b'\n' {
                start = i + 2;
            } else {
                start = i + 1;
            }
        }
    }
    t.write_empty();
}

pub fn cmd_touch(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    if args.is_empty() {
        t.write_line("  Uso: touch <nombre_archivo>", LineColor::Warning);
        return;
    }

    let mut abs = [0u8; 256];
    let abs_len = make_abs_path(&t.cwd, t.cwd_len, args, &mut abs);
    let abs_str = core::str::from_utf8(&abs[..abs_len]).unwrap_or("");

    if crate::drivers::storage::vfs::is_ramfs_path(abs_str) {
        let ok = crate::drivers::storage::vfs::with_ramfs(|ram| {
            if ram.find(abs_str).is_some() {
                true
            } else {
                ram.create(abs_str)
            }
        });
        if ok {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [OK] Archivo creado: ");
            let nl = args.len().min(TERM_COLS - pos);
            buf[pos..pos + nl].copy_from_slice(&args[..nl]); pos += nl;
            t.write_bytes(&buf[..pos], LineColor::Success);
        } else {
            t.write_line("  touch: no se pudo crear archivo en RamFS", LineColor::Error);
        }
        return;
    }

    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };

    let cluster = mnt.resolve(core::str::from_utf8(&t.cwd[..t.cwd_len]).unwrap_or("/"))
                     .unwrap_or(mnt.root_cluster());
    let name = core::str::from_utf8(args).unwrap_or("archivo");

    match vol.create_file(cluster, name) {
        Ok(_) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [OK] Archivo creado: ");
            let nl = args.len().min(TERM_COLS - pos);
            buf[pos..pos + nl].copy_from_slice(&args[..nl]); pos += nl;
            t.write_bytes(&buf[..pos], LineColor::Success);
        }
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  touch: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
        }
    }
}

pub fn cmd_write(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    if args.is_empty() {
        t.write_line("  Uso: write <archivo> <contenido>", LineColor::Warning);
        t.write_line("  Ejemplo: write saludo.txt Hola Mundo", LineColor::Normal);
        return;
    }

    let sp = match args.iter().position(|&b| b == b' ') {
        Some(i) => i,
        None => {
            t.write_line("  write: falta el contenido. Uso: write <archivo> <texto>", LineColor::Warning);
            return;
        }
    };

    let name_bytes = trim(&args[..sp]);
    let content    = trim(&args[sp + 1..]);

    let mut abs = [0u8; 256];
    let abs_len = make_abs_path(&t.cwd, t.cwd_len, name_bytes, &mut abs);
    let abs_str = core::str::from_utf8(&abs[..abs_len]).unwrap_or("");

    // [CICLO 51 / L3] ramfs o raiz ext2: por el contrato FileSystem
    if crate::drivers::storage::vfs::is_fs_path(abs_str) {
        let res = if crate::drivers::storage::vfs::write_file_fs(abs_str, content) { Ok(content.len()) } else { Err(()) };
        match res {
            Ok(bytes) => {
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  [OK] Escrito: ");
                let nl = name_bytes.len().min(40);
                buf[pos..pos + nl].copy_from_slice(&name_bytes[..nl]); pos += nl;
                append_str(&mut buf, &mut pos, b" (");
                append_u32(&mut buf, &mut pos, bytes as u32);
                append_str(&mut buf, &mut pos, b" bytes)");
                t.write_bytes(&buf[..pos], LineColor::Success);
            }
            Err(_) => {
                t.write_line("  write: error al escribir el fichero", LineColor::Error);
            }
        }
        return;
    }

    let name = core::str::from_utf8(name_bytes).unwrap_or("archivo");

    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };
    let cluster = mnt.resolve(core::str::from_utf8(&t.cwd[..t.cwd_len]).unwrap_or("/"))
                     .unwrap_or(mnt.root_cluster());

    let mut entry = match vol.find_entry(cluster, name) {
        Ok(e) => e,
        Err(FatError::NotFound) => {
            match vol.create_file(cluster, name) {
                Ok(e)  => e,
                Err(e) => {
                    let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                    append_str(&mut buf, &mut pos, b"  write: no se pudo crear el archivo: ");
                    let em = fat_err_msg(e);
                    buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
                    t.write_bytes(&buf[..pos], LineColor::Error);
                    return;
                }
            }
        }
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  write: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            return;
        }
    };

    match vol.write_file(&mut entry, content) {
        Ok(()) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [OK] Escrito: ");
            let nl = name_bytes.len().min(40);
            buf[pos..pos + nl].copy_from_slice(&name_bytes[..nl]); pos += nl;
            append_str(&mut buf, &mut pos, b" (");
            append_u32(&mut buf, &mut pos, content.len() as u32);
            append_str(&mut buf, &mut pos, b" bytes)");
            t.write_bytes(&buf[..pos], LineColor::Success);
        }
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  write: error al escribir: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
        }
    }
}

pub fn cmd_mkdir(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    if args.is_empty() {
        t.write_line("  Uso: mkdir <nombre>", LineColor::Warning);
        return;
    }

    let mut abs = [0u8; 256];
    let abs_len = make_abs_path(&t.cwd, t.cwd_len, args, &mut abs);
    let abs_str = core::str::from_utf8(&abs[..abs_len]).unwrap_or("");

    if crate::drivers::storage::vfs::is_ramfs_path(abs_str) {
        let ok = crate::drivers::storage::vfs::with_ramfs(|ram| ram.mkdir(abs_str));
        if ok {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [OK] Directorio creado: ");
            let nl = args.len().min(TERM_COLS - pos);
            buf[pos..pos + nl].copy_from_slice(&args[..nl]); pos += nl;
            t.write_bytes(&buf[..pos], LineColor::Success);
        } else {
            t.write_line("  mkdir: error al crear directorio en RamFS", LineColor::Error);
        }
        return;
    }

    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };
    let cluster = mnt.resolve(core::str::from_utf8(&t.cwd[..t.cwd_len]).unwrap_or("/"))
                     .unwrap_or(mnt.root_cluster());
    let name = core::str::from_utf8(args).unwrap_or("directorio");

    match vol.create_dir(cluster, name) {
        Ok(_) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [OK] Directorio creado: ");
            let nl = args.len().min(TERM_COLS - pos);
            buf[pos..pos + nl].copy_from_slice(&args[..nl]); pos += nl;
            t.write_bytes(&buf[..pos], LineColor::Success);
        }
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  mkdir: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
        }
    }
}
