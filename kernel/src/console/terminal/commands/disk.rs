// console/terminal/commands/disk.rs — PORTIX Kernel v0.8.0
//
// CAMBIOS v0.8.0 — ÚNICO cambio funcional: eliminar AtaBus::scan() de los
// comandos del terminal. Todos los demás comportamientos son idénticos a v0.7.5.
//
// ANTES (v0.7.5) — mount_vol():
//   let bus  = AtaBus::scan();        ← reset_and_init() → mata el canal
//   let info = bus.info(Primary0)?;
//
// AHORA (v0.8.0) — mount_vol():
//   let info = get_cached_drive_info()?;  ← lee BSS, NO toca hardware
//   let drive = AtaDrive::from_info(info);
//
// COMANDO cmd_edit() — ANTES:
//   let bus  = AtaBus::scan();            ← segundo scan innecesario
//   let info = bus.info(DriveId::Primary0).map(|i| *i);
//
// COMANDO cmd_edit() — AHORA:
//   let drive_info = get_cached_drive_info();  ← del caché
//
// COMANDO cmd_diskpart() — SIN CAMBIOS:
//   Conserva su AtaBus::scan() propio porque es un comando de diagnóstico
//   que debe reflejar el estado REAL del bus (si el drive desapareciera del
//   hardware, diskpart debe informarlo). Es el único scan() permitido post-boot.
//
// COMANDOS cmd_diskread / cmd_diskedit:
//   Para Primary0 usan get_cached_drive_info().
//   Para otros drives (drv_idx > 0) hacen un scan puntual porque son
//   herramientas de diagnóstico (mismo razonamiento que diskpart).
//
// COMANDO cmd_diskwrite:
//   Usa get_cached_drive_info() — solo opera sobre Primary0.
//
// ─────────────────────────────────────────────────────────────────────────────
//
// Herramientas de disco y sistema de archivos para PORTIX.
//
// ┌─ Navegación ──────────────────────────────────────────────────────────────┐
// │  ls   [ruta]          Listar directorio (actual si se omite)              │
// │  cd   <ruta>          Cambiar directorio                                  │
// │  pwd                  Mostrar ruta actual                                 │
// │  tree [ruta]          Árbol de directorios recursivo                      │
// └───────────────────────────────────────────────────────────────────────────┘
// ┌─ Archivos ─────────────────────────────────────────────────────────────────┐
// │  cat  <archivo>       Ver contenido de un archivo de texto                │
// │  touch <archivo>      Crear archivo vacío                                 │
// │  write <arch> <texto> Crear/sobreescribir archivo con texto               │
// │  rm   <ruta>          Eliminar archivo o directorio vacío                 │
// │  mv   <src> <dst>     Renombrar archivo o directorio                      │
// │  stat <ruta>          Información detallada de entrada                    │
// │  edit <archivo>       Abrir editor de texto tipo nano                     │
// └───────────────────────────────────────────────────────────────────────────┘
// ┌─ Directorios ──────────────────────────────────────────────────────────────┐
// │  mkdir <ruta>         Crear directorio                                    │
// └───────────────────────────────────────────────────────────────────────────┘
// ┌─ Disco ────────────────────────────────────────────────────────────────────┐
// │  diskinfo             Drives ATA detectados                               │
// │  diskread [lba] [drv] Hexdump de sector (solo lectura)                    │
// │  diskedit [lba] [drv] Editor hexadecimal de sector raw                    │
// │  diskwrite <lba> <0x> Rellenar sector con patrón (solo debug)             │
// │  diskpart             Panel tipo diskpart con layout del disco             │
// └───────────────────────────────────────────────────────────────────────────┘

#![allow(dead_code)]

use crate::console::terminal::{Terminal, LineColor, TERM_COLS};
use crate::console::terminal::fmt::*;
use alloc::boxed::Box;
use crate::console::terminal::editor::EditorState;
use crate::drivers::storage::ata::{
    AtaBus, AtaError, DriveId, DriveType,
};
use crate::drivers::storage::fat32::{Fat32Volume, FatError};
use crate::drivers::storage::mkfs;
use crate::drivers::storage::registry;
use crate::drivers::storage::traits::BlockDevice;
use crate::arch::Spinlock;
use crate::drivers::storage::vfs::{VfsMount, path_split, path_join, basename, parent_copy};

// ── Caché global del volumen FAT32 ────────────────────────────────────────────
// mount_vol() monta una sola vez y cachea; comandos posteriores reutilizan.

static VOL_CACHE: Spinlock<Option<(Fat32Volume<'static>, VfsMount)>> = Spinlock::new(None);

pub fn invalidate_vol_cache() {
    *VOL_CACHE.lock() = None;
}

// ── Helpers privados ──────────────────────────────────────────────────────────

fn drive_id(idx: usize) -> DriveId {
    match idx {
        1 => DriveId::Primary1,
        2 => DriveId::Secondary0,
        3 => DriveId::Secondary1,
        _ => DriveId::Primary0,
    }
}

fn parse_lba_drive(args: &[u8]) -> (u64, usize) {
    let a  = trim(args);
    let sp = a.iter().position(|&b| b == b' ');
    let lba = if a.is_empty() { 0 } else {
        let part = if let Some(i) = sp { &a[..i] } else { a };
        parse_u64(part).unwrap_or(0)
    };
    let drv = if let Some(i) = sp {
        parse_u64(trim(&a[i + 1..])).unwrap_or(0) as usize
    } else { 0 };
    (lba, drv.min(3))
}

fn ata_err_msg(e: AtaError) -> &'static [u8] {
    match e {
        AtaError::Timeout         => "timeout del dispositivo".as_bytes(),
        AtaError::DriveFault      => "fallo de hardware del drive".as_bytes(),
        AtaError::OutOfRange      => "sector fuera de rango".as_bytes(),
        AtaError::DeviceError(_)  => "error del dispositivo ATA".as_bytes(),
        AtaError::BadBuffer       => "buffer de tamaño incorrecto".as_bytes(),
        AtaError::NoDrive         => "drive no detectado".as_bytes(),
    }
}

fn fat_err_msg(e: FatError) -> &'static [u8] {
    match e {
        FatError::NotFound    => b"ruta no encontrada",
        FatError::NoSpace     => b"sin espacio en disco",
        FatError::IsDir       => b"es un directorio, no un archivo",
        FatError::IsFile      => b"es un archivo, no un directorio",
        FatError::NameTooLong => b"nombre demasiado largo (max 255 chars)",
        FatError::InvalidPath => b"ruta no valida",
        FatError::Corrupt     => b"sistema de archivos corrupto",
        FatError::NotFat32    => b"volumen no FAT32 o no montado",
        FatError::Ata(e)      => ata_err_msg(e),
    }
}

fn mount_vol(t: &mut Terminal) -> Option<(&'static mut Fat32Volume<'static>, &'static mut VfsMount)> {
    // Fast path: check cache with brief lock
    if let Some(mut cache) = VOL_CACHE.try_lock() {
        if let Some((vol_ref, mnt_ref)) = cache.as_mut() {
            let vol = vol_ref as *mut _;
            let mnt = mnt_ref as *mut _;
            return Some((unsafe { &mut *vol }, unsafe { &mut *mnt }));
        }
    }

    let count = registry::device_count();
    if count == 0 {
        t.write_line(
            "  Error: no hay dispositivos de bloque disponibles.",
            LineColor::Error,
        );
        return None;
    }

    for i in 0..count {
        if let Some(drive) = registry::get_static_device(i) {
            if let Ok(mut vol) = Fat32Volume::mount(drive) {
                let mut mnt = VfsMount::new();
                let root = vol.root_cluster();
                mnt.register("/", root);
                let _ = resolve_and_register(&mut vol, root, &mut mnt);
                let mut cache = VOL_CACHE.lock();
                *cache = Some((vol, mnt));
                if let Some((vol_ref, mnt_ref)) = cache.as_mut() {
                    let vol = vol_ref as *mut _;
                    let mnt = mnt_ref as *mut _;
                    return Some((unsafe { &mut *vol }, unsafe { &mut *mnt }));
                }
                return None;
            }
        }
    }

    t.write_line(
        "  Error: no se pudo montar FAT32 en ningun dispositivo.",
        LineColor::Error,
    );
    t.write_line(
        "  Sugerencia: ejecuta 'diskpart' para verificar el estado del disco.",
        LineColor::Normal,
    );
    None
}

fn resolve_and_register(vol: &mut Fat32Volume, root: u32, mnt: &mut VfsMount) -> Result<(), FatError> {
    let first_level = ["bin", "etc", "home", "tmp", "usr", "var"];
    for name in first_level {
        if let Ok(e) = vol.find_entry(root, name) {
            let mut path = [0u8; 64]; let mut plen = 0;
            path[0] = b'/'; plen += 1;
            let nl = name.len().min(63 - plen);
            path[plen..plen + nl].copy_from_slice(&name.as_bytes()[..nl]); plen += nl;
            if let Ok(s) = core::str::from_utf8(&path[..plen]) {
                mnt.register(s, e.cluster);
            }
            if name == "home" {
                if let Ok(u) = vol.find_entry(e.cluster, "user") {
                    mnt.register("/home/user", u.cluster);
                }
            }
        }
    }
    Ok(())
}

fn resolve_path(
    vol:  &mut Fat32Volume,
    mnt:  &VfsMount,
    cwd:  &[u8],
    cwd_len: usize,
    path: &[u8],
) -> Result<u32, FatError> {
    let path = trim(path);
    if path.is_empty() || path == b"/" {
        return Ok(mnt.root_cluster());
    }

    let mut abs = [0u8; 512];
    let abs_len;
    if path[0] == b'/' {
        let l = path.len().min(512);
        abs[..l].copy_from_slice(&path[..l]);
        abs_len = l;
    } else {
        abs_len = path_join(
            core::str::from_utf8(&cwd[..cwd_len]).unwrap_or("/"),
            core::str::from_utf8(path).unwrap_or(""),
            &mut abs,
        ).unwrap_or(0);
    }

    if let Some(c) = mnt.resolve(core::str::from_utf8(&abs[..abs_len]).unwrap_or("")) {
        return Ok(c);
    }

    let mut bufs = [[0u8; 64]; 16];
    let mut lens = [0usize; 16];
    let n = path_split(
        core::str::from_utf8(&abs[..abs_len]).unwrap_or("/"),
        &mut bufs,
        &mut lens,
    );

    let mut cur = mnt.root_cluster();
    for i in 0..n {
        let comp = core::str::from_utf8(&bufs[i][..lens[i]]).unwrap_or("");
        if comp == "." || comp.is_empty() { continue; }
        if comp == ".." {
            cur = mnt.root_cluster();
            for j in 0..i.saturating_sub(1) {
                let c2 = core::str::from_utf8(&bufs[j][..lens[j]]).unwrap_or("");
                if c2.is_empty() || c2 == "." { continue; }
                match vol.find_entry(cur, c2) {
                    Ok(e) => cur = e.cluster,
                    Err(e) => return Err(e),
                }
            }
            continue;
        }
        match vol.find_entry(cur, comp) {
            Ok(e) => cur = e.cluster,
            Err(e) => return Err(e),
        }
    }
    Ok(cur)
}

fn make_abs_path(cwd: &[u8], cwd_len: usize, input: &[u8], out: &mut [u8]) -> usize {
    let input = trim(input);
    if input.is_empty() {
        let l = cwd_len.min(out.len());
        out[..l].copy_from_slice(&cwd[..l]);
        return l;
    }
    if input[0] == b'/' {
        let l = input.len().min(out.len());
        out[..l].copy_from_slice(&input[..l]);
        return l;
    }
    path_join(
        core::str::from_utf8(&cwd[..cwd_len]).unwrap_or("/"),
        core::str::from_utf8(input).unwrap_or(""),
        out,
    ).unwrap_or(0)
}

fn fmt_size(buf: &mut [u8], pos: &mut usize, bytes: u32) {
    if bytes >= 1024 * 1024 {
        append_u32(buf, pos, bytes / (1024 * 1024));
        append_str(buf, pos, b" MiB");
    } else if bytes >= 1024 {
        append_u32(buf, pos, bytes / 1024);
        append_str(buf, pos, b" KiB");
    } else {
        append_u32(buf, pos, bytes);
        append_str(buf, pos, b" B  ");
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// ═══════════════════════════════════════════════════════════════════════════════
// COMANDOS DE NAVEGACIÓN — soporta VFS híbrido (FAT32 + RamFS)
// ═══════════════════════════════════════════════════════════════════════════════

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
        for &nombre in crate::drivers::storage::vfs::DEVFS_ENTRIES.iter().chain(["dri", "pts", "shm"].iter()) {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            let es_dir = matches!(nombre, "dri" | "pts" | "shm");
            append_str(&mut buf, &mut pos, if es_dir { b"  [DIR]  " } else { b"  [DEV]  " });
            append_str(&mut buf, &mut pos, nombre.as_bytes());
            t.write_bytes(&buf[..pos], if es_dir { LineColor::Info } else { LineColor::Normal });
            n += 1;
        }
        // [T-090] Nodos de bloque reales (discos y particiones).
        for nodo in crate::drivers::storage::bloques::nodos() {
            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  [BLK]  ");
            append_str(&mut buf, &mut pos, nodo.nombre.as_bytes());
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

    if crate::drivers::storage::vfs::es_ruta_fs(abs_str) {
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

        // [CICLO 51] por el contrato SistemaDeFicheros (ramfs o ext2 raiz)
        let result = crate::drivers::storage::vfs::listar_fs_tam(abs_str).map(|lista| {
            for (name, is_dir, size) in lista.iter() {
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

    if crate::drivers::storage::vfs::es_ruta_fs(abs_str) {
        let mut content = [0u8; 8192];
        // [CICLO 51] por el contrato SistemaDeFicheros (ramfs o ext2 raiz)
        let read_res = if crate::drivers::storage::vfs::es_dir_fs(abs_str) {
            Err("es un directorio. Usa 'ls' para listar su contenido.")
        } else {
            match crate::drivers::storage::vfs::leer_fs(abs_str, 0, &mut content) {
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
    let mut par = [0u8; 256]; let par_len;
    {
        par_len = parent_copy(core::str::from_utf8(&abs[..abs_len]).unwrap_or("/"), &mut par);
    }

    let dir_cluster = match resolve_path(vol, mnt, &par, par_len, b".") {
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

    // [CICLO 51 / L3] ramfs o raiz ext2: por el contrato SistemaDeFicheros
    if crate::drivers::storage::vfs::es_ruta_fs(abs_str) {
        let res = if crate::drivers::storage::vfs::escribir_fichero_fs(abs_str, content) { Ok(content.len()) } else { Err(()) };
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

pub fn cmd_rm(t: &mut Terminal, args: &[u8]) {
    let args = trim(args);
    if args.is_empty() {
        t.write_line("  Uso: rm <archivo_o_directorio>", LineColor::Warning);
        return;
    }

    let mut abs = [0u8; 256];
    let abs_len = make_abs_path(&t.cwd, t.cwd_len, args, &mut abs);
    let abs_str = core::str::from_utf8(&abs[..abs_len]).unwrap_or("");

    // [b188] Raiz ext2 (o cualquier volumen del contrato SistemaDeFicheros): `rm` del
    // shell del nucleo solo sabia de RamFS y FAT; sobre / decia "no encontrado".
    if crate::drivers::storage::vfs::es_ruta_fs(abs_str) && !crate::drivers::storage::vfs::is_ramfs_path(abs_str) {
        let es_dir = crate::drivers::storage::vfs::es_dir_fs(abs_str);
        // [T-170] ext2 reutiliza los números de inodo: los atributos extendidos
        // del borrado no pasan al siguiente fichero que reciba el suyo.
        let dying = crate::syscall::xattr::inode_dying_with(abs_str);
        let r = crate::drivers::storage::vfs::con_fs(abs_str, |fs| if es_dir { fs.eliminar_directorio(abs_str) } else { fs.eliminar(abs_str) });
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

    // [CICLO 51 / L3] edicion por el contrato SistemaDeFicheros (raiz ext2,
    // ramfs): el editor guarda con `escribir_fichero_fs`; la FAT solo si la
    // raiz no esta montada.
    {
        let mut abs = [0u8; 256];
        let abs_len = make_abs_path(&t.cwd, t.cwd_len, args, &mut abs);
        let abs_str = core::str::from_utf8(&abs[..abs_len]).unwrap_or("");
        if crate::drivers::storage::vfs::es_ruta_fs(abs_str) {
            if crate::drivers::storage::vfs::es_dir_fs(abs_str) {
                t.write_line("  edit: es un directorio.", LineColor::Error);
                return;
            }
            let existe = crate::drivers::storage::vfs::tam_fs(abs_str).is_some();
            if !existe {
                if !crate::drivers::storage::vfs::escribir_fichero_fs(abs_str, &[]) {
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
            let content_len = crate::drivers::storage::vfs::leer_fs(abs_str, 0, &mut *content).unwrap_or(0);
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

                    let tipo_s: &[u8] = match ptype {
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
                    buf[pos..pos + tipo_s.len()].copy_from_slice(tipo_s); pos += tipo_s.len();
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
        let tipo_str: &[u8] = if is_fat32 { b"FAT32   " } else { b"Otro    " };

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
        buf[pos..pos + tipo_str.len()].copy_from_slice(tipo_str); pos += tipo_str.len();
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
    t.separador("DISKPART — GESTIÓN DE DISCO");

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
            let tipo: &[u8]  = match info.kind { DriveType::Atapi => b"ATAPI", DriveType::RamDisk => b"RAM  ", DriveType::Ata => b"ATA  ", DriveType::Nvme { .. } => b"NVMe " };
            let modo: &[u8]  = if info.lba48 { b"LBA48" } else { b"LBA28" };

            let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
            append_str(&mut buf, &mut pos, b"  ");
            append_u32(&mut buf, &mut pos, idx as u32);
            append_str(&mut buf, &mut pos, b"   ");
            buf[pos..pos + canal.len()].copy_from_slice(canal); pos += canal.len();
            append_str(&mut buf, &mut pos, b"  ");
            buf[pos..pos + tipo.len()].copy_from_slice(tipo); pos += tipo.len();
            append_str(&mut buf, &mut pos, b"  ");
            buf[pos..pos + modo.len()].copy_from_slice(modo); pos += modo.len();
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