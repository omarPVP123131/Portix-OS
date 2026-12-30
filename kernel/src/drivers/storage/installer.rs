// kernel/src/drivers/storage/installer.rs — Instala Portix en un disco
//
// Hasta 2.0.0 `install` escribía el diseño de la v0.8 (raíz FAT32, sin ext2):
// el disco instalado arrancaba en MODO DEGRADADO, sin bash. Ahora el disco
// queda igual que `portix.img` y arranca en BIOS y en UEFI:
//
//   1. Área de arranque: los sectores 0…(inicio de la ext2) de portix.img:
//      MBR con la tabla de particiones, stage2, núcleo y la FAT de arranque
//      (partición EFI con BOOTX64.EFI). Desde T-238 se compone con piezas de la
//      raíz que deja `build.py` (scripts/boot_zone.py): `arranque.img`, la zona
//      con ceros donde va el núcleo; el núcleo una vez, en
//      `/usr/lib/portix/kernel.bin`; y `arranque.piezas`, los bytes de la zona
//      donde se escribe (en bruto para stage2, `/kernel.bin` y
//      `\PORTIX\KERNEL.BIN` en la FAT). El build comprueba que zona + piezas
//      es, byte a byte, la de portix.img. Antes la raíz guardaba la zona entera,
//      con el núcleo tres veces. (El núcleo en memoria no sirve: su .data ya
//      cambió al ejecutarse.)
//   2. Raíz ext2: copia de la raíz que está en uso (la de RAM si se arrancó la
//      ISO, con lo que el usuario haya cambiado), sólo los bloques que el mapa
//      de bits de cada grupo marca como usados.
//
// El destino debe ser un disco ATA/SATA distinto de la raíz con al menos
// (inicio de la ext2 + tamaño de la ext2) sectores. Se destruye su contenido,
// SALVO el /home de una instalación anterior: antes de copiar se guarda en la
// raíz en uso (/.portix-home-stage) y al terminar se restaura en el disco
// nuevo, sin pisar lo que la raíz actual ya tenga en /home (T-294).
// `install N confirm fresco` no conserva nada.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
extern crate alloc;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use crate::drivers::serial;
use crate::drivers::storage::ata::DriveType;
use crate::drivers::storage::registry;
use crate::drivers::storage::vfs;

pub const BOOT_IMAGE_PATH: &str = "/usr/lib/portix/arranque.img";
/// [T-238] Qué fichero de la raíz va en qué byte de la zona de arranque.
pub const BOOT_PIECES_PATH: &str = "/usr/lib/portix/arranque.piezas";
const BOOT_PIECES_MAX_SIZE: usize = 4096;
const SECTOR: usize = 512;
const SPAN: usize = 64 * 1024;
/// [T-111 L3] Cada cuántos tramos (1 MiB) se llama a `ceder`: desde /dev/recovery suelta el
/// cerrojo grande un tick para que el escritorio siga pintando durante los ~9 s de la copia.
const SPANS_PER_YIELD: u32 = 16;
/// [T-294] Dónde se guarda el /home anterior mientras se copia la raíz, y dónde
/// se monta el destino para leerlo y restaurarlo. El stage vive en la raíz en
/// uso: si es la RAM de la ISO muere al apagar; si es un disco se borra al
/// terminar (y la copia de la raíz lo lleva al destino, de donde la
/// restauración también lo borra).
const STAGE_DIR: &str = "/.portix-home-stage";
const STAGE_MOUNT: &str = "/tmp/.portix-inst-destino";
/// Presupuesto de la conservación: la raíz en uso puede ser la RAM de la ISO.
/// Si el /home anterior no cabe, `install` aborta antes de tocar el disco
/// (y `fresco` permite instalar sin conservarlo).
const HOME_STAGE_MAX_BYTES: u64 = 256 * 1024 * 1024;
const HOME_STAGE_MAX_FILES: u64 = 8192;
const COPY_CHUNK: usize = 64 * 1024;

/// Llama a `ceder` cada `SPANS_PER_YIELD` tramos copiados.
struct Yielder<'a> { yield_now: &'a mut dyn FnMut(), spans: u32, times: u32 }

impl Yielder<'_> {
    fn span(&mut self) {
        self.spans += 1;
        if self.spans % SPANS_PER_YIELD == 0 {
            self.times += 1;
            (self.yield_now)();
        }
    }
}

fn read(dev: usize, lba: u64, buf: &mut [u8]) -> Result<(), String> {
    let n = buf.len() / SECTOR;
    let ok = registry::with_device(dev, |d| match d {
        Some(d) => d.read_sectors(lba, n, buf).is_ok(),
        None => false,
    });
    if ok { Ok(()) } else { Err(alloc::format!("error de lectura en el dispositivo {} (LBA {})", dev, lba)) }
}

fn write(dev: usize, lba: u64, buf: &[u8]) -> Result<(), String> {
    let n = buf.len() / SECTOR;
    let ok = registry::with_device(dev, |d| match d {
        Some(d) => d.write_sectors(lba, n, buf).is_ok(),
        None => false,
    });
    if ok { Ok(()) } else { Err(alloc::format!("error de escritura en el dispositivo {} (LBA {})", dev, lba)) }
}

fn u32le(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

/// Partición ext2 (LBA, sectores) que declara la tabla MBR del área de arranque.
fn ext2_en_mbr(mbr: &[u8]) -> Option<(u64, u64)> {
    if mbr[510] != 0x55 || mbr[511] != 0xAA { return None; }
    // portix.img: P1 área de arranque (0x83, LBA 1), P2 FAT/EFI, P3 ext2 (0x83).
    let o = 0x1BE + 2 * 16;
    if mbr[o + 4] != 0x83 { return None; }
    let ini = u32le(mbr, o + 8) as u64;
    let n = u32le(mbr, o + 12) as u64;
    if ini == 0 || n == 0 { None } else { Some((ini, n)) }
}

/// [T-238] Un fichero de la raíz que se escribe en el byte `offset` de la zona de arranque.
struct BootPiece {
    offset: u64,
    source: String,
    size: usize,
}

/// Líneas «byte fichero» de `arranque.piezas` (vacías y con `#`, fuera); mismo
/// formato que `parse_manifest` de scripts/boot_zone.py.
fn parse_boot_pieces(text: &str) -> Result<Vec<(u64, String)>, String> {
    let mut pieces = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let mut fields = line.split_whitespace();
        let (Some(offset), Some(source), None) = (fields.next(), fields.next(), fields.next()) else {
            return Err(alloc::format!("linea {} de {} invalida", index + 1, BOOT_PIECES_PATH));
        };
        let Ok(offset) = offset.parse::<u64>() else {
            return Err(alloc::format!("linea {} de {}: byte invalido", index + 1, BOOT_PIECES_PATH));
        };
        if !source.starts_with('/') {
            return Err(alloc::format!("linea {} de {}: ruta no absoluta", index + 1, BOOT_PIECES_PATH));
        }
        pieces.push((offset, String::from(source)));
    }
    Ok(pieces)
}

/// Las piezas de la zona de arranque, comprobadas: alineadas a sector, después
/// del MBR, sin solaparse y dentro de una zona de `zone_size` bytes.
fn read_boot_pieces(zone_size: usize) -> Result<Vec<BootPiece>, String> {
    let size = vfs::tam_fs(BOOT_PIECES_PATH)
        .ok_or_else(|| alloc::format!("falta {} (imagen construida sin el instalador)", BOOT_PIECES_PATH))?;
    if size > BOOT_PIECES_MAX_SIZE {
        return Err(alloc::format!("{} mide {} bytes", BOOT_PIECES_PATH, size));
    }
    let mut text = vec![0u8; size];
    if vfs::read_fs(BOOT_PIECES_PATH, 0, &mut text) != Ok(size) {
        return Err(alloc::format!("no se pudo leer {}", BOOT_PIECES_PATH));
    }
    let text = core::str::from_utf8(&text).map_err(|_| alloc::format!("{} no es UTF-8", BOOT_PIECES_PATH))?;
    let mut pieces = Vec::new();
    for (offset, source) in parse_boot_pieces(text)? {
        let size = vfs::tam_fs(&source).ok_or_else(|| alloc::format!("falta {}", source))?;
        pieces.push(BootPiece { offset, source, size });
    }
    if pieces.is_empty() {
        return Err(alloc::format!("{} no lista ninguna pieza", BOOT_PIECES_PATH));
    }
    pieces.sort_by_key(|piece| piece.offset);
    let mut previous_end = SECTOR as u64;      // el MBR se escribe aparte, el último
    for piece in &pieces {
        let end = piece.offset + piece.size as u64;
        if piece.offset % SECTOR as u64 != 0 || piece.offset < previous_end || end > zone_size as u64 {
            return Err(alloc::format!("{} en el byte {}: desalineado, solapado o fuera de la zona",
                piece.source, piece.offset));
        }
        previous_end = end;
    }
    Ok(pieces)
}

/// Escribe cada pieza en su byte de la zona de arranque de `destino`. El último
/// sector de cada pieza se completa con lo que la zona tiene ahí.
fn write_boot_pieces(dest: usize, pieces: &[BootPiece], buf: &mut [u8]) -> Result<(), String> {
    for piece in pieces {
        let mut written = 0usize;
        while written < piece.size {
            let count = (piece.size - written).min(buf.len());
            if vfs::read_fs(&piece.source, written as u64, &mut buf[..count]) != Ok(count) {
                return Err(alloc::format!("error leyendo {}", piece.source));
            }
            let padded = count.div_ceil(SECTOR) * SECTOR;
            let zone_offset = piece.offset + (written + count) as u64;
            if padded > count && vfs::read_fs(BOOT_IMAGE_PATH, zone_offset, &mut buf[count..padded]) != Ok(padded - count) {
                return Err(String::from("error leyendo el area de arranque"));
            }
            write(dest, (piece.offset + written as u64) / SECTOR as u64, &buf[..padded])?;
            written += count;
        }
    }
    Ok(())
}

/// [T-294] (LBA, sectores) de la partición ext2 según el área de arranque.
fn ext2_layout() -> Result<(u64, u64), String> {
    let mut mbr = [0u8; SECTOR];
    vfs::read_fs(BOOT_IMAGE_PATH, 0, &mut mbr)
        .map_err(|_| String::from("no se pudo leer el area de arranque"))?;
    ext2_en_mbr(&mbr).ok_or_else(|| String::from("el area de arranque no tiene una tabla de particiones valida"))
}

/// [T-294] ¿El disco `dest` ya tiene una ext2 en la partición de la imagen?
fn destination_has_ext2(dest: usize, ext2_lba: u64) -> bool {
    let mut sb = [0u8; 1024];
    read(dest, ext2_lba + 2, &mut sb).is_ok() && sb[56] == 0x53 && sb[57] == 0xEF
}

/// [T-294] Monta la ext2 del destino en STAGE_MOUNT (sólo para leer su /home
/// antes de copiar, o para restaurar ahí después).
fn mount_destination(dest: usize, ext2_lba: u64, ext2_secs: u64, read_only: bool) -> Result<(), String> {
    if !vfs::create_directories(STAGE_MOUNT) {
        return Err(alloc::format!("no se pudo preparar {}", STAGE_MOUNT));
    }
    let name = crate::drivers::storage::blocks::name_of(dest, ext2_lba)
        .unwrap_or_else(|| alloc::format!("disco{}", dest));
    let info = vfs::DeviceMount {
        id: 0, source: alloc::format!("/dev/{}", name), device: dest, lba: ext2_lba,
        sectors: ext2_secs, read_only, ro_reason: None,
    };
    if let Err((_, m)) = vfs::check_free(&info) { return Err(m); }
    let (fs, _) = match crate::fs::ext2::Ext2::mount_with(dest, ext2_lba, ext2_secs, read_only, false) {
        Ok(x) => x,
        Err(r) => return Err(alloc::format!("no se pudo montar el disco {}: {}", dest, r.text())),
    };
    let boxed: alloc::boxed::Box<dyn crate::fs::FileSystem> = alloc::boxed::Box::new(fs);
    match vfs::mount_device(STAGE_MOUNT, vfs::FsType::Ext2, boxed, info) {
        Ok(_) => Ok(()),
        Err((_, m)) => Err(m),
    }
}

fn unmount_destination() {
    let _ = vfs::unmount(STAGE_MOUNT);
}

/// [T-294] Presupuesto acumulado de la conservación (sólo en la fase de stage).
struct StageBudget { bytes: u64, files: u64, enforce: bool }

fn set_owner(path: &str, uid: u32, gid: u32) {
    let _ = vfs::with_fs(path, |fs| fs.chown(path, uid, gid));
}

/// [T-294] Copia un fichero regular por trozos, creando el destino.
fn copy_file_into(src: &str, dst: &str, mode: u32, buf: &mut [u8]) -> Result<(), String> {
    match vfs::with_fs(dst, |fs| fs.create(dst, mode)) {
        Some(Ok(())) => {}
        _ => return Err(alloc::format!("no se pudo crear {}", dst)),
    }
    let mut off = 0u64;
    loop {
        let n = vfs::read_fs(src, off, buf).map_err(|_| alloc::format!("no se pudo leer {}", src))?;
        if n == 0 { break; }
        let w = vfs::write_fs(dst, off, &buf[..n])
            .map_err(|_| alloc::format!("no se pudo escribir {}", dst))?;
        if w != n { return Err(alloc::format!("escritura corta en {}", dst)); }
        off += n as u64;
    }
    Ok(())
}

/// [T-294] Copia un enlace simbólico; si el destino ya existe, se respeta.
fn copy_symlink(src: &str, dst: &str) -> Result<(), String> {
    if vfs::exists_fs(dst) { return Ok(()); }
    let target = match vfs::with_fs(src, |fs| fs.readlink(src)) {
        Some(Ok(t)) => t,
        _ => return Err(alloc::format!("no se pudo leer el enlace {}", src)),
    };
    match vfs::with_fs(dst, |fs| fs.symlink(&target, dst)) {
        Some(Ok(())) => Ok(()),
        _ => Err(alloc::format!("no se pudo crear el enlace {}", dst)),
    }
}

/// [T-294] Copia el árbol `src_root` en `dst_root` (iterativo; los enlaces se
/// recrean, los permisos y dueños se copian en lo posible). Con
/// `skip_existing` no se pisa lo que ya haya en el destino (restaurar el
/// /home anterior dentro de la raíz recién instalada). Devuelve
/// (ficheros copiados, bytes).
fn copy_tree(src_root: &str, dst_root: &str, budget: &mut StageBudget,
             skip_existing: bool) -> Result<(u64, u64), String> {
    if !vfs::es_dir_fs(src_root) {
        return Err(alloc::format!("{} no es un directorio legible", src_root));
    }
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack: Vec<(String, String)> = vec![(String::from(src_root), String::from(dst_root))];
    let mut buf = vec![0u8; COPY_CHUNK];
    while let Some((src_dir, dst_dir)) = stack.pop() {
        for (name, _) in vfs::list_fs(&src_dir) {
            let src = alloc::format!("{}/{}", src_dir.trim_end_matches('/'), name);
            let dst = alloc::format!("{}/{}", dst_dir.trim_end_matches('/'), name);
            let Some((mode, uid, gid, size, is_dir, is_link)) = vfs::meta_fs(&src) else {
                return Err(alloc::format!("no se puede leer {}", src));
            };
            if is_dir {
                if !vfs::create_directories(&dst) {
                    return Err(alloc::format!("no se pudo crear {}", dst));
                }
                set_owner(&dst, uid, gid);
                let _ = vfs::chmod_fs(&dst, mode);
                stack.push((src, dst));
            } else if is_link {
                copy_symlink(&src, &dst)?;
            } else {
                if skip_existing && vfs::exists_fs(&dst) { continue; }
                if budget.enforce
                    && (budget.files + 1 > HOME_STAGE_MAX_FILES
                        || budget.bytes + size as u64 > HOME_STAGE_MAX_BYTES) {
                    return Err(String::from(
                        "el /home anterior es demasiado grande para conservarlo automaticamente"));
                }
                budget.files += 1;
                budget.bytes += size as u64;
                copy_file_into(&src, &dst, mode, &mut buf)?;
                set_owner(&dst, uid, gid);
                let _ = vfs::chmod_fs(&dst, mode);
                files += 1;
                bytes += size as u64;
            }
        }
    }
    Ok((files, bytes))
}

/// [T-294] Borra un árbol entero (lo mejor posible). Devuelve lo borrado.
fn delete_tree(root: &str) -> u64 {
    if !vfs::exists_fs(root) { return 0; }
    if !vfs::es_dir_fs(root) {
        return match vfs::with_fs(root, |fs| fs.unlink(root)) {
            Some(Ok(())) => 1,
            _ => 0,
        };
    }
    let mut removed = 0u64;
    let mut dirs: Vec<String> = Vec::new();
    let mut stack: Vec<String> = vec![String::from(root)];
    while let Some(dir) = stack.pop() {
        dirs.push(dir.clone());
        for (name, is_dir) in vfs::list_fs(&dir) {
            let p = alloc::format!("{}/{}", dir.trim_end_matches('/'), name);
            if is_dir {
                stack.push(p);
            } else if matches!(vfs::with_fs(&p, |fs| fs.unlink(&p)), Some(Ok(()))) {
                removed += 1;
            }
        }
    }
    // De dentro afuera: el hijo siempre mide más que su padre.
    dirs.sort_by_key(|d| core::cmp::Reverse(d.len()));
    for d in &dirs {
        if matches!(vfs::with_fs(d, |fs| fs.rmdir(d)), Some(Ok(()))) { removed += 1; }
    }
    removed
}

fn clean_stage() {
    let _ = delete_tree(STAGE_DIR);
}

/// [T-294] Guarda el /home que ya tenga el disco `dest` en la raíz en uso
/// (STAGE_DIR/home), montándolo en sólo lectura. Devuelve (ficheros, bytes).
/// Si el disco no tiene /home, (0, 0) sin crear nada.
fn stage_destination_home(dest: usize, ext2_lba: u64, ext2_secs: u64) -> Result<(u64, u64), String> {
    mount_destination(dest, ext2_lba, ext2_secs, true)?;
    let src_home = alloc::format!("{}/home", STAGE_MOUNT);
    let dst_home = alloc::format!("{}/home", STAGE_DIR);
    let mut budget = StageBudget { bytes: 0, files: 0, enforce: true };
    let result = if vfs::es_dir_fs(&src_home) {
        if !vfs::create_directories(&dst_home) {
            Err(alloc::format!("no se pudo crear {}", dst_home))
        } else {
            copy_tree(&src_home, &dst_home, &mut budget, false)
        }
    } else {
        Ok((0, 0))
    };
    unmount_destination();
    result
}

/// [T-294] Restaura el /home guardado en el destino recién copiado (sin pisar
/// lo que la raíz instalada ya tenga), borra la copia del stage que la copia
/// de bloques arrastró al disco y devuelve cuántos ficheros se restauraron.
fn restore_staged_home(dest: usize, ext2_lba: u64, ext2_secs: u64) -> Result<u64, String> {
    mount_destination(dest, ext2_lba, ext2_secs, false)?;
    let staged_home = alloc::format!("{}/home", STAGE_DIR);
    let target_home = alloc::format!("{}/home", STAGE_MOUNT);
    let mut budget = StageBudget { bytes: 0, files: 0, enforce: false };
    let result = if vfs::es_dir_fs(&staged_home) {
        if !vfs::create_directories(&target_home) {
            Err(alloc::format!("no se pudo crear {}", target_home))
        } else {
            copy_tree(&staged_home, &target_home, &mut budget, true).map(|(n, _)| n)
        }
    } else {
        Ok(0)
    };
    let _ = delete_tree(&alloc::format!("{}{}", STAGE_MOUNT, STAGE_DIR));
    let _ = vfs::with_fs(STAGE_MOUNT, |fs| fs.sync());
    unmount_destination();
    result
}

/// Lo que haría `install`, sin escribir nada: (sectores necesarios, origen).
pub fn plan() -> Result<(u64, String), String> {
    let (root, _, root_secs) = vfs::root_device()
        .ok_or_else(|| String::from("no hay raiz ext2 montada"))?;
    let tam = vfs::tam_fs(BOOT_IMAGE_PATH)
        .ok_or_else(|| alloc::format!("falta {} (imagen construida sin el instalador)", BOOT_IMAGE_PATH))?;
    let mut mbr = [0u8; SECTOR];
    vfs::read_fs(BOOT_IMAGE_PATH, 0, &mut mbr).map_err(|_| String::from("no se pudo leer el area de arranque"))?;
    let (ext2_lba, ext2_secs) = ext2_en_mbr(&mbr)
        .ok_or_else(|| String::from("el area de arranque no tiene una tabla de particiones valida"))?;
    if ext2_lba * SECTOR as u64 != tam as u64 {
        return Err(String::from("el area de arranque no termina donde empieza la ext2"));
    }
    if ext2_secs < root_secs {
        return Err(String::from("la raiz actual no cabe en la particion ext2 del area de arranque"));
    }
    read_boot_pieces(tam)?;
    let source = if registry::with_device(root, |d| d.map(|d| d.device_info().kind == DriveType::RamDisk).unwrap_or(false)) {
        String::from("raiz en RAM de la ISO")
    } else {
        alloc::format!("raiz del dispositivo {}", root)
    };
    Ok((ext2_lba + ext2_secs, source))
}

/// Instala en `destino`. Con `preserve_home`, el /home que ya tenga el disco
/// se guarda antes de copiar y se restaura al terminar (T-294); si no se
/// puede guardar, no se escribe nada en el disco. `notify` recibe el progreso
/// (una línea por paso); `ceder` se llama cada MiB copiado (la consola del
/// núcleo no cede; /dev/recovery suelta el cerrojo grande).
pub fn install(dest: usize, preserve_home: bool, notify: &mut dyn FnMut(String), yield_now: &mut dyn FnMut()) -> Result<(), String> {
    let mut yielder = Yielder { yield_now, spans: 0, times: 0 };
    let (needed, source) = plan()?;
    let (root, root_lba, _) = vfs::root_device().ok_or_else(|| String::from("no hay raiz ext2 montada"))?;
    let info = registry::with_device(dest, |d| d.map(|d| (d.device_info().kind, d.total_sectors())));
    let Some((kind, total)) = info else {
        return Err(alloc::format!("no existe el dispositivo {}", dest));
    };
    if !kind.is_disk() {
        return Err(alloc::format!("el dispositivo {} no es un disco ATA/SATA/NVMe", dest));
    }
    if dest == root {
        return Err(String::from("ese dispositivo es la raiz del sistema"));
    }
    if crate::drivers::storage::persistence::state().map(|e| e.0) == Some(dest) {
        return Err(String::from("ese dispositivo es el disco de persistencia"));
    }
    if total < needed {
        return Err(alloc::format!("el disco tiene {} MiB; hacen falta {} MiB",
            total / 2048, (needed + 2047) / 2048));
    }
    serial::write_str("[INSTALL] destino device=");
    serial::write_usize(dest);
    serial::write_str("\n");

    // 0. [T-294] Si el disco ya tiene una instalación, su /home se guarda en la
    //    raíz en uso antes de tocar el disco; al final se restaura. Si algo
    //    falla aquí, el disco queda intacto.
    let mut staged: Option<(u64, u64)> = None;
    if preserve_home {
        let (layout_lba, layout_secs) = ext2_layout()?;
        if destination_has_ext2(dest, layout_lba) {
            if vfs::exists_fs(STAGE_DIR) {
                return Err(alloc::format!("ya existe {} en la raiz actual; borralo antes de instalar", STAGE_DIR));
            }
            notify(String::from("      El disco ya tiene una instalacion: se conservara su /home..."));
            match stage_destination_home(dest, layout_lba, layout_secs) {
                Ok(stats) => staged = Some(stats),
                Err(e) => {
                    clean_stage();
                    return Err(alloc::format!(
                        "no se pudo preservar el /home actual del disco ({}); no se ha escrito nada. Libera espacio en la raiz actual o instala sin conservarlo: install {} confirm fresco",
                        e, dest));
                }
            }
            if let Some((n, b)) = staged {
                if n > 0 {
                    notify(alloc::format!("      /home anterior: {} ficheros, {} KiB", n, b / 1024));
                }
            }
        }
    }

    // 1. Área de arranque (MBR + stage2 + FAT/EFI) y, encima, el núcleo en sus
    //    posiciones (T-238).
    let tam = vfs::tam_fs(BOOT_IMAGE_PATH).unwrap_or(0);
    let pieces = read_boot_pieces(tam)?;
    notify(alloc::format!("[1/3] Area de arranque ({} MiB) y {} piezas...", tam / (1024 * 1024), pieces.len()));
    let mut buf = vec![0u8; SPAN];
    let mut off = 0usize;
    // El MBR se escribe el último: un disco a medias no parece arrancable.
    let mut mbr = [0u8; SECTOR];
    while off < tam {
        let n = (tam - off).min(SPAN);
        let got = vfs::read_fs(BOOT_IMAGE_PATH, off as u64, &mut buf[..n])
            .map_err(|_| String::from("error leyendo el area de arranque"))?;
        if got != n { return Err(String::from("area de arranque truncada")); }
        if off == 0 {
            mbr.copy_from_slice(&buf[..SECTOR]);
            buf[..SECTOR].fill(0);
        }
        write(dest, (off / SECTOR) as u64, &buf[..n])?;
        off += n;
        yielder.span();
    }
    write_boot_pieces(dest, &pieces, &mut buf)?;
    let (ext2_lba, ext2_secs) = ext2_en_mbr(&mbr).ok_or_else(|| String::from("tabla de particiones invalida"))?;

    // 2. Raíz ext2: bloques usados según los mapas de bits.
    notify(alloc::format!("[2/3] Copiando la raiz ({})...", source));
    let copied = copy_ext2(root, root_lba, dest, ext2_lba, &mut yielder)?;
    notify(alloc::format!("      {} MiB copiados", copied / (1024 * 1024)));

    // 2b. [T-294] Restaurar el /home anterior dentro de la copia recién hecha.
    //     La copia de bloques arrastró el stage al disco: la restauración lo
    //     borra de ahí (y aquí se borra de la raíz en uso).
    if let Some((n, _b)) = staged {
        if n > 0 {
            notify(alloc::format!("      Restaurando el /home del disco ({} ficheros)...", n));
        }
        match restore_staged_home(dest, ext2_lba, ext2_secs) {
            Ok(restored) => {
                if restored > 0 {
                    notify(alloc::format!("      /home restaurado: {} ficheros", restored));
                    serial::write_str("[INSTALL] home restaurado=");
                    serial::write_usize(restored as usize);
                    serial::write_str("\n");
                }
            }
            Err(e) => {
                clean_stage();
                return Err(alloc::format!("la copia termino pero el /home no se pudo restaurar ({})", e));
            }
        }
        clean_stage();
    }

    // 3. MBR y comprobación.
    notify(String::from("[3/3] Tabla de particiones y comprobacion..."));
    write(dest, 0, &mbr)?;
    let _ = registry::with_device(dest, |d| d.map(|d| d.flush_cache()));
    let mut s = [0u8; SECTOR];
    read(dest, 0, &mut s)?;
    if s != mbr { return Err(String::from("el MBR leido no coincide con el escrito")); }
    let mut sb = [0u8; 1024];
    read(dest, ext2_lba + 2, &mut sb)?;
    if sb[56] != 0x53 || sb[57] != 0xEF { return Err(String::from("la ext2 copiada no tiene la firma 0xEF53")); }
    serial::write_str("[INSTALL] completado; cesiones=");
    serial::write_usize(yielder.times as usize);
    serial::write_str("\n");
    Ok(())
}

/// Copia los bloques en uso de la ext2 en (`origen`, `lba_o`) a (`destino`, `lba_d`).
fn copy_ext2(source: usize, lba_o: u64, dest: usize, lba_d: u64, yielder: &mut Yielder) -> Result<u64, String> {
    let mut sb = [0u8; 1024];
    read(source, lba_o + 2, &mut sb)?;
    if sb[56] != 0x53 || sb[57] != 0xEF { return Err(String::from("la raiz no es ext2")); }
    let blocks = u32le(&sb, 4) as u64;
    let first = u32le(&sb, 20) as u64;
    let bs = 1024u64 << u32le(&sb, 24);
    let per_group = u32le(&sb, 32) as u64;
    if bs < 1024 || bs > 65536 || per_group == 0 { return Err(String::from("superbloque ext2 invalido")); }
    let spb = bs / SECTOR as u64;
    let groups = (blocks - first + per_group - 1) / per_group;
    // Descriptores de grupo: bloque siguiente al superbloque, 32 bytes cada uno.
    let tam_gdt = ((groups * 32 + bs - 1) / bs * bs) as usize;
    let mut gdt = vec![0u8; tam_gdt];
    read(source, lba_o + (first + 1) * spb, &mut gdt)?;
    let mut map = vec![0u8; bs as usize];
    let max_span = (SPAN as u64 / bs).max(1);
    let mut buf = vec![0u8; (max_span * bs) as usize];
    let mut copied = 0u64;
    for g in 0..groups {
        let bmp = u32le(&gdt, (g * 32) as usize) as u64;
        if bmp == 0 || bmp >= blocks { return Err(alloc::format!("mapa de bits invalido en el grupo {}", g)); }
        read(source, lba_o + bmp * spb, &mut map)?;
        let base = first + g * per_group;
        let end = (base + per_group).min(blocks);
        let mut b = base;
        while b < end {
            let i = (b - base) as usize;
            if map[i / 8] & (1 << (i % 8)) == 0 { b += 1; continue; }
            // Tramo de bloques usados consecutivos.
            let mut n = 1u64;
            while b + n < end && n < max_span {
                let j = (b + n - base) as usize;
                if map[j / 8] & (1 << (j % 8)) == 0 { break; }
                n += 1;
            }
            let bytes = (n * bs) as usize;
            read(source, lba_o + b * spb, &mut buf[..bytes])?;
            write(dest, lba_d + b * spb, &buf[..bytes])?;
            copied += bytes as u64;
            b += n;
            yielder.span();
        }
    }
    // Con bloques de 4 KiB el bloque 0 (arranque + superbloque) está marcado en el
    // mapa; con 1 KiB, el superbloque vive en el bloque 1 y el 0 queda fuera.
    if first == 1 {
        read(source, lba_o, &mut buf[..2 * SECTOR])?;
        write(dest, lba_d, &buf[..2 * SECTOR])?;
    }
    Ok(copied)
}

// ── Órdenes `install` y `persistencia` (consola y terminal del escritorio) ──

fn list_disks(l: &mut Vec<String>) {
    let root = vfs::root_device().map(|r| r.0);
    let pers = crate::drivers::storage::persistence::state().map(|e| e.0);
    let disks = crate::drivers::storage::persistence::disks();
    if disks.is_empty() {
        l.push(String::from("  (no hay discos ATA/SATA; anade uno a la VM)"));
    }
    for (id, sec, model) in disks {
        let note = if Some(id) == root { "  [raiz]" } else if Some(id) == pers { "  [persistencia]" } else { "" };
        l.push(alloc::format!("  {}  {:>7} MiB  {}{}", id, sec / 2048, model, note));
    }
}

fn number(s: &str) -> Option<usize> { s.trim().parse::<usize>().ok() }

pub fn cmd_install(args: &str) -> Vec<String> {
    let mut l = Vec::new();
    cmd_install_with(args, &mut |s| l.push(s), &mut || {});
    l
}

/// [T-111 L3] `cmd_install` con la salida línea a línea (`salida`, según se produce: el
/// progreso de la copia sale mientras dura) y `ceder` para `install`. Lo usa /dev/recovery.
pub fn cmd_install_with(args: &str, output: &mut dyn FnMut(String), yield_now: &mut dyn FnMut()) {
    let mut l = Vec::new();
    let parts: Vec<&str> = args.split_whitespace().collect();
    let Some(dest) = parts.first().and_then(|p| number(p)) else {
        l.push(String::from("Uso: install N [confirm] [fresco]"));
        l.push(String::from("Instala Portix (BIOS y UEFI, con la raiz actual) en el disco N."));
        l.push(String::from("Si el disco ya tiene una instalacion, su /home se conserva;"));
        l.push(String::from("`install N confirm fresco` lo borra tambien."));
        match plan() {
            Ok((sec, source)) => l.push(alloc::format!("Necesita {} MiB. Origen: {}.", (sec + 2047) / 2048, source)),
            Err(e) => l.push(alloc::format!("No disponible: {}", e)),
        }
        l.push(String::from("Discos:"));
        list_disks(&mut l);
        l.into_iter().for_each(&mut *output);
        return;
    };
    if parts.get(1) != Some(&"confirm") {
        match plan() {
            Ok((sec, source)) => {
                l.push(alloc::format!("Se BORRARA todo el disco {} y se instalara Portix ({} MiB, {}).",
                    dest, (sec + 2047) / 2048, source));
                if ext2_layout().map(|(lba, _)| destination_has_ext2(dest, lba)).unwrap_or(false) {
                    l.push(String::from("El disco ya tiene una instalacion de Portix: su /home se conservara"));
                    l.push(alloc::format!("(`install {} confirm fresco` lo borra tambien).", dest));
                }
                l.push(alloc::format!("Para continuar: install {} confirm", dest));
            }
            Err(e) => l.push(alloc::format!("install: {}", e)),
        }
        l.into_iter().for_each(&mut *output);
        return;
    }
    let preserve_home = match parts.get(2) {
        None => true,
        Some(&"fresco") => false,
        Some(other) => {
            output(alloc::format!("install: opcion desconocida '{}' (usa `fresco` para no conservar el /home anterior)", other));
            return;
        }
    };
    match install(dest, preserve_home, &mut *output, yield_now) {
        Ok(()) => {
            output(String::from("Instalacion completada. Quita la ISO y arranca desde ese disco"));
            output(String::from("(BIOS o UEFI)."));
        }
        Err(e) => output(alloc::format!("install: {}", e)),
    }
}

pub fn cmd_persistence(args: &str) -> Vec<String> {
    use crate::drivers::storage::persistence as p;
    let mut l = Vec::new();
    let parts: Vec<&str> = args.split_whitespace().collect();
    match parts.as_slice() {
        ["create", n, "confirm"] => match number(n) {
            Some(d) => match p::create(d) {
                Ok(m) => l.push(m),
                Err(e) => l.push(alloc::format!("persistence: {}", e)),
            },
            None => l.push(String::from("persistence: numero de disco invalido")),
        },
        ["create", n] => {
            l.push(alloc::format!("Se BORRARA todo el disco {} para guardar en el los cambios", n));
            l.push(String::from("de la raiz en RAM de la ISO."));
            l.push(alloc::format!("Para continuar: persistence create {} confirm", n));
        }
        _ => {
            match p::state() {
                Some((d, b, e)) => {
                    l.push(alloc::format!("Persistencia ACTIVA en el disco {}: {} bloques guardados.", d, b));
                    if e > 0 { l.push(alloc::format!("AVISO: {} escrituras fallidas.", e)); }
                }
                None if p::root_ram_id().is_none() =>
                    l.push(String::from("La raiz es un disco: los cambios ya persisten.")),
                None => {
                    l.push(String::from("Sin persistencia: los cambios se pierden al apagar."));
                    if let Some(a) = p::notice() { l.push(alloc::format!("Motivo: {}.", a)); }
                    l.push(String::from("Uso: persistence create N   (prepara el disco N)"));
                }
            }
            l.push(String::from("Discos:"));
            list_disks(&mut l);
        }
    }
    l
}
