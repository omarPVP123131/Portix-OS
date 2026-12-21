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

// Submódulos separados de este fichero (T-266); se reexportan enteros.
mod browse;
mod read_write;
mod modify;
mod devices;
mod sectors;
pub use browse::*;
pub use read_write::*;
pub use modify::*;
pub use devices::*;
pub use sectors::*;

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

