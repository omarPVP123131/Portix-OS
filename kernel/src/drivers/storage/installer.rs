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
// (inicio de la ext2 + tamaño de la ext2) sectores. Se destruye su contenido.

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
/// [T-111 L3] Cada cuántos tramos (1 MiB) se llama a `ceder`: desde /dev/recuperacion suelta el
/// cerrojo grande un tick para que el escritorio siga pintando durante los ~9 s de la copia.
const SPANS_PER_YIELD: u32 = 16;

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

/// Instala en `destino`. `notify` recibe el progreso (una línea por paso); `ceder` se llama cada
/// MiB copiado (la consola del núcleo no cede; /dev/recuperacion suelta el cerrojo grande).
pub fn install(dest: usize, notify: &mut dyn FnMut(String), yield_now: &mut dyn FnMut()) -> Result<(), String> {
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
    serial::write_str("[INSTALAR] destino device=");
    serial::write_usize(dest);
    serial::write_str("\n");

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
    let (ext2_lba, _) = ext2_en_mbr(&mbr).ok_or_else(|| String::from("tabla de particiones invalida"))?;

    // 2. Raíz ext2: bloques usados según los mapas de bits.
    notify(alloc::format!("[2/3] Copiando la raiz ({})...", source));
    let copied = copy_ext2(root, root_lba, dest, ext2_lba, &mut yielder)?;
    notify(alloc::format!("      {} MiB copiados", copied / (1024 * 1024)));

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
    serial::write_str("[INSTALAR] completado; cesiones=");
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
/// progreso de la copia sale mientras dura) y `ceder` para `install`. Lo usa /dev/recuperacion.
pub fn cmd_install_with(args: &str, output: &mut dyn FnMut(String), yield_now: &mut dyn FnMut()) {
    let mut l = Vec::new();
    let parts: Vec<&str> = args.split_whitespace().collect();
    let Some(dest) = parts.first().and_then(|p| number(p)) else {
        l.push(String::from("Uso: install N [confirmar]"));
        l.push(String::from("Instala Portix (BIOS y UEFI, con la raiz actual) en el disco N."));
        match plan() {
            Ok((sec, source)) => l.push(alloc::format!("Necesita {} MiB. Origen: {}.", (sec + 2047) / 2048, source)),
            Err(e) => l.push(alloc::format!("No disponible: {}", e)),
        }
        l.push(String::from("Discos:"));
        list_disks(&mut l);
        l.into_iter().for_each(&mut *output);
        return;
    };
    if parts.get(1) != Some(&"confirmar") {
        match plan() {
            Ok((sec, source)) => {
                l.push(alloc::format!("Se BORRARA todo el disco {} y se instalara Portix ({} MiB, {}).",
                    dest, (sec + 2047) / 2048, source));
                l.push(alloc::format!("Para continuar: install {} confirmar", dest));
            }
            Err(e) => l.push(alloc::format!("install: {}", e)),
        }
        l.into_iter().for_each(&mut *output);
        return;
    }
    match install(dest, &mut *output, yield_now) {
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
        ["crear", n, "confirmar"] => match number(n) {
            Some(d) => match p::create(d) {
                Ok(m) => l.push(m),
                Err(e) => l.push(alloc::format!("persistencia: {}", e)),
            },
            None => l.push(String::from("persistencia: numero de disco invalido")),
        },
        ["crear", n] => {
            l.push(alloc::format!("Se BORRARA todo el disco {} para guardar en el los cambios", n));
            l.push(String::from("de la raiz en RAM de la ISO."));
            l.push(alloc::format!("Para continuar: persistencia crear {} confirmar", n));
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
                    l.push(String::from("Uso: persistencia crear N   (prepara el disco N)"));
                }
            }
            l.push(String::from("Discos:"));
            list_disks(&mut l);
        }
    }
    l
}
