//! Órdenes para recorrer el volumen FAT32: `ls`, `pwd`, `cd` y `tree`.
//!
//! Separado de `console/terminal/commands/disk.rs` sin cambios en el código (T-266).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

pub fn cmd_ls(t: &mut Terminal, args: &[u8]) {
    let mut abs = [0u8; 256];
    let abs_len = if trim(args).is_empty() {
        let l = t.cwd_len.min(256);
        abs[..l].copy_from_slice(&t.cwd[..l]);
        l
    } else {
        make_abs_path(&t.cwd, t.cwd_len, trim(args), &mut abs)
    };
    let abs_str = core::str::from_utf8(&abs[..abs_len]).unwrap_or("/");

    // [2.1.1] /dev: los dispositivos que el núcleo publica (antes «ls /dev»
    // caía en la FAT y decía que no existía).
    if abs_str == "/dev" || abs_str == "/dev/" {
        t.write_line("  Directorio: /dev", LineColor::Info);
        let mut n = 0u32;
        for &entry_name in crate::drivers::storage::vfs::DEVFS_ENTRIES.iter().chain(["dri", "pts", "shm"].iter()) {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            let es_dir = matches!(entry_name, "dri" | "pts" | "shm");
            append_str(&mut buf, &mut pos, if es_dir { b"  [DIR]  " } else { b"  [DEV]  " });
            append_str(&mut buf, &mut pos, entry_name.as_bytes());
            t.write_bytes(&buf[..pos], if es_dir { LineColor::Info } else { LineColor::Normal });
            n += 1;
        }
        // [T-090] Nodos de bloque reales (discos y particiones).
        for node in crate::drivers::storage::blocks::nodes() {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [BLK]  ");
            append_str(&mut buf, &mut pos, node.name.as_bytes());
            t.write_bytes(&buf[..pos], LineColor::Normal);
            n += 1;
        }
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  ");
        append_u32(&mut buf, &mut pos, n);
        append_str(&mut buf, &mut pos, b" entradas en /dev");
        t.write_bytes(&buf[..pos], LineColor::Success);
        t.write_empty();
        return;
    }

    if crate::drivers::storage::vfs::is_fs_path(abs_str) {
        {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  Directorio: ");
            let l = abs_len.min(TERM_COLS - pos);
            buf[pos..pos + l].copy_from_slice(&abs[..l]); pos += l;
            t.write_bytes(&buf[..pos], LineColor::Info);
        }
        t.write_line("  Tipo  Tamaño      Nombre", LineColor::Header);
        t.write_line("  ----  ----------  ------", LineColor::Normal);

        let mut count_files = 0u32;
        let mut count_dirs  = 0u32;
        let mut total_bytes = 0u64;

        // [CICLO 51] por el contrato FileSystem (ramfs o ext2 raiz)
        let result = crate::drivers::storage::vfs::list_fs_sized(abs_str).map(|list| {
            for (name, is_dir, size) in list.iter() {
                let (name, is_dir, size) = (name.as_str(), *is_dir, *size);
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  ");

                if is_dir {
                    append_str(&mut buf, &mut pos, b"[DIR]  ");
                    append_str(&mut buf, &mut pos, b"           ");
                    count_dirs += 1;
                } else {
                    append_str(&mut buf, &mut pos, b"[ARC]  ");
                    fmt_size(&mut buf, &mut pos, size as u32);
                    while pos < 20 { buf[pos] = b' '; pos += 1; }
                    count_files += 1;
                    total_bytes += size as u64;
                }

                let nb = name.as_bytes();
                let nl = nb.len().min(TERM_COLS - pos);
                buf[pos..pos + nl].copy_from_slice(&nb[..nl]); pos += nl;

                let color = if is_dir { LineColor::Info } else { LineColor::Normal };
                t.write_bytes(&buf[..pos], color);
            }
        });

        if result.is_err() {
            t.write_line("  ls: error al listar el directorio", LineColor::Error);
            return;
        }

        t.write_line("  ----  ----------  ------", LineColor::Normal);
        {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  ");
            append_u32(&mut buf, &mut pos, count_dirs);
            append_str(&mut buf, &mut pos, b" directorio(s)   ");
            append_u32(&mut buf, &mut pos, count_files);
            append_str(&mut buf, &mut pos, b" archivo(s)   total: ");
            if total_bytes >= 1024 {
                append_u32(&mut buf, &mut pos, (total_bytes / 1024) as u32);
                append_str(&mut buf, &mut pos, b" KiB");
            } else {
                append_u32(&mut buf, &mut pos, total_bytes as u32);
                append_str(&mut buf, &mut pos, b" bytes");
            }
            t.write_bytes(&buf[..pos], LineColor::Success);
        }
        t.write_empty();
        return;
    }

    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };
    let cwd     = t.cwd;
    let cwd_len = t.cwd_len;

    let cluster = if trim(args).is_empty() {
        mnt.resolve(core::str::from_utf8(&cwd[..cwd_len]).unwrap_or("/"))
           .unwrap_or(mnt.root_cluster())
    } else {
        match resolve_path(vol, mnt, &cwd, cwd_len, trim(args)) {
            Ok(c) => c,
            Err(e) => {
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  ls: ");
                let em = fat_err_msg(e);
                buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
                t.write_bytes(&buf[..pos], LineColor::Error);
                return;
            }
        }
    };

    {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  Directorio: ");
        if trim(args).is_empty() {
            let l = cwd_len.min(TERM_COLS - pos);
            buf[pos..pos + l].copy_from_slice(&cwd[..l]); pos += l;
        } else {
            let a = trim(args);
            let l = a.len().min(TERM_COLS - pos);
            buf[pos..pos + l].copy_from_slice(&a[..l]); pos += l;
        }
        t.write_bytes(&buf[..pos], LineColor::Info);
    }
    t.write_line("  Tipo  Tamaño      Nombre", LineColor::Header);
    t.write_line("  ----  ----------  ------", LineColor::Normal);

    let mut count_files = 0u32;
    let mut count_dirs  = 0u32;
    let mut total_bytes = 0u64;

    let result = vol.list_dir(cluster, |e| {
        let name = e.name_str();
        if name == "." || name == ".." { return; }

        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  ");

        if e.is_dir {
            append_str(&mut buf, &mut pos, b"[DIR]  ");
            append_str(&mut buf, &mut pos, b"           ");
            count_dirs += 1;
        } else {
            append_str(&mut buf, &mut pos, b"[ARC]  ");
            fmt_size(&mut buf, &mut pos, e.size);
            while pos < 20 { buf[pos] = b' '; pos += 1; }
            count_files += 1;
            total_bytes += e.size as u64;
        }

        let nb = name.as_bytes();
        let nl = nb.len().min(TERM_COLS - pos);
        buf[pos..pos + nl].copy_from_slice(&nb[..nl]); pos += nl;

        let color = if e.is_dir { LineColor::Info } else { LineColor::Normal };
        t.write_bytes(&buf[..pos], color);
    });

    if let Err(e) = result {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  Error al leer directorio: ");
        let em = fat_err_msg(e);
        buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
        t.write_bytes(&buf[..pos], LineColor::Error);
        return;
    }

    t.write_line("  ----  ----------  ------", LineColor::Normal);
    {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  ");
        append_u32(&mut buf, &mut pos, count_dirs);
        append_str(&mut buf, &mut pos, b" directorio(s)   ");
        append_u32(&mut buf, &mut pos, count_files);
        append_str(&mut buf, &mut pos, b" archivo(s)   total: ");
        if total_bytes >= 1024 {
            append_u32(&mut buf, &mut pos, (total_bytes / 1024) as u32);
            append_str(&mut buf, &mut pos, b" KiB");
        } else {
            append_u32(&mut buf, &mut pos, total_bytes as u32);
            append_str(&mut buf, &mut pos, b" bytes");
        }
        t.write_bytes(&buf[..pos], LineColor::Success);
    }
    t.write_empty();
}

pub fn cmd_pwd(t: &mut Terminal) {
    let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
    append_str(&mut buf, &mut pos, b"  ");
    let l = t.cwd_len.min(TERM_COLS - 2);
    buf[pos..pos + l].copy_from_slice(&t.cwd[..l]); pos += l;
    t.write_bytes(&buf[..pos], LineColor::Normal);
}

pub fn cmd_cd(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    if args.is_empty() {
        t.cwd[0] = b'/'; t.cwd[1] = b'h'; t.cwd[2] = b'o';
        t.cwd[3] = b'm'; t.cwd[4] = b'e'; t.cwd[5] = b'/';
        t.cwd[6] = b'u'; t.cwd[7] = b's'; t.cwd[8] = b'e';
        t.cwd[9] = b'r'; t.cwd_len = 10;
        return;
    }

    let mut new_path = [0u8; 256];
    let new_len = make_abs_path(&t.cwd, t.cwd_len, args, &mut new_path);
    let new_str = core::str::from_utf8(&new_path[..new_len]).unwrap_or("/");

    if crate::drivers::storage::vfs::is_ramfs_path(new_str) {
        let is_dir = crate::drivers::storage::vfs::with_ramfs(|ram| ram.is_dir(new_str));
        if is_dir || new_str == "/tmp" {
            let l = new_len.min(255);
            t.cwd[..l].copy_from_slice(&new_path[..l]);
            t.cwd_len = l;
            return;
        } else {
            t.write_line("  cd: no es un directorio", LineColor::Error);
            return;
        }
    }

    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };

    let _cluster = match resolve_path(vol, mnt, &t.cwd, t.cwd_len, args) {
        Ok(c) => c,
        Err(e) => {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  cd: ");
            let em = fat_err_msg(e);
            buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
            t.write_bytes(&buf[..pos], LineColor::Error);
            return;
        }
    };

    let l = new_len.min(255);
    t.cwd[..l].copy_from_slice(&new_path[..l]);
    t.cwd_len = l;
}

pub fn cmd_tree(t: &mut Terminal, args: &[u8]) {
    let (vol, mnt) = match mount_vol(t) { Some(x) => x, None => return };

    let cluster = if trim(args).is_empty() {
        mnt.resolve(core::str::from_utf8(&t.cwd[..t.cwd_len]).unwrap_or("/"))
           .unwrap_or(mnt.root_cluster())
    } else {
        match resolve_path(vol, mnt, &t.cwd, t.cwd_len, trim(args)) {
            Ok(c) => c,
            Err(e) => {
                let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
                append_str(&mut buf, &mut pos, b"  tree: ");
                let em = fat_err_msg(e);
                buf[pos..pos + em.len()].copy_from_slice(em); pos += em.len();
                t.write_bytes(&buf[..pos], LineColor::Error);
                return;
            }
        }
    };

    {
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  ");
        let l = t.cwd_len.min(TERM_COLS - 2);
        buf[pos..pos + l].copy_from_slice(&t.cwd[..l]); pos += l;
        t.write_bytes(&buf[..pos], LineColor::Info);
    }

    draw_tree(t, vol, cluster, 0, 4);
    t.write_empty();
}

fn draw_tree(t: &mut Terminal, vol: &mut Fat32Volume, cluster: u32, depth: usize, max_depth: usize) {
    if depth >= max_depth { return; }
    let _ = vol.list_dir(cluster, |e| {
        let name = e.name_str();
        if name == "." || name == ".." { return; }

        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        append_str(&mut buf, &mut pos, b"  ");
        for _ in 0..depth { append_str(&mut buf, &mut pos, b"   "); }
        if e.is_dir {
            append_str(&mut buf, &mut pos, b"+-[");
        } else {
            append_str(&mut buf, &mut pos, b"+-[F] ");
        }
        let nb = name.as_bytes();
        let nl = nb.len().min(TERM_COLS - pos - 10);
        buf[pos..pos + nl].copy_from_slice(&nb[..nl]); pos += nl;
        if e.is_dir { buf[pos] = b']'; pos += 1; }
        let color = if e.is_dir { LineColor::Info } else { LineColor::Normal };
        t.write_bytes(&buf[..pos], color);
    });
}

// ═══════════════════════════════════════════════════════════════════════════════
// COMANDOS DE ARCHIVOS — idénticos a v0.7.5
// ═══════════════════════════════════════════════════════════════════════════════
