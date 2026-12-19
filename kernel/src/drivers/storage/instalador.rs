// kernel/src/drivers/storage/instalador.rs — Instala Portix en un disco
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

pub const RUTA_ARRANQUE: &str = "/usr/lib/portix/arranque.img";
/// [T-238] Qué fichero de la raíz va en qué byte de la zona de arranque.
pub const BOOT_PIECES_PATH: &str = "/usr/lib/portix/arranque.piezas";
const BOOT_PIECES_MAX_SIZE: usize = 4096;
const SECTOR: usize = 512;
const TRAMO: usize = 64 * 1024;
/// [T-111 L3] Cada cuántos tramos (1 MiB) se llama a `ceder`: desde /dev/recuperacion suelta el
/// cerrojo grande un tick para que el escritorio siga pintando durante los ~9 s de la copia.
const TRAMOS_POR_CESION: u32 = 16;

/// Llama a `ceder` cada `TRAMOS_POR_CESION` tramos copiados.
struct Cesion<'a> { ceder: &'a mut dyn FnMut(), tramos: u32, veces: u32 }

impl Cesion<'_> {
    fn tramo(&mut self) {
        self.tramos += 1;
        if self.tramos % TRAMOS_POR_CESION == 0 {
            self.veces += 1;
            (self.ceder)();
        }
    }
}

fn leer(dev: usize, lba: u64, buf: &mut [u8]) -> Result<(), String> {
    let n = buf.len() / SECTOR;
    let ok = registry::with_device(dev, |d| match d {
        Some(d) => d.read_sectors(lba, n, buf).is_ok(),
        None => false,
    });
    if ok { Ok(()) } else { Err(alloc::format!("error de lectura en el dispositivo {} (LBA {})", dev, lba)) }
}

fn escribir(dev: usize, lba: u64, buf: &[u8]) -> Result<(), String> {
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
    if vfs::leer_fs(BOOT_PIECES_PATH, 0, &mut text) != Ok(size) {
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
fn write_boot_pieces(destino: usize, pieces: &[BootPiece], buf: &mut [u8]) -> Result<(), String> {
    for piece in pieces {
        let mut written = 0usize;
        while written < piece.size {
            let count = (piece.size - written).min(buf.len());
            if vfs::leer_fs(&piece.source, written as u64, &mut buf[..count]) != Ok(count) {
                return Err(alloc::format!("error leyendo {}", piece.source));
            }
            let padded = count.div_ceil(SECTOR) * SECTOR;
            let zone_offset = piece.offset + (written + count) as u64;
            if padded > count && vfs::leer_fs(RUTA_ARRANQUE, zone_offset, &mut buf[count..padded]) != Ok(padded - count) {
                return Err(String::from("error leyendo el area de arranque"));
            }
            escribir(destino, (piece.offset + written as u64) / SECTOR as u64, &buf[..padded])?;
            written += count;
        }
    }
    Ok(())
}

/// Lo que haría `instalar`, sin escribir nada: (sectores necesarios, origen).
pub fn plan() -> Result<(u64, String), String> {
    let (raiz, _, raiz_secs) = vfs::raiz_dispositivo()
        .ok_or_else(|| String::from("no hay raiz ext2 montada"))?;
    let tam = vfs::tam_fs(RUTA_ARRANQUE)
        .ok_or_else(|| alloc::format!("falta {} (imagen construida sin el instalador)", RUTA_ARRANQUE))?;
    let mut mbr = [0u8; SECTOR];
    vfs::leer_fs(RUTA_ARRANQUE, 0, &mut mbr).map_err(|_| String::from("no se pudo leer el area de arranque"))?;
    let (ext2_lba, ext2_secs) = ext2_en_mbr(&mbr)
        .ok_or_else(|| String::from("el area de arranque no tiene una tabla de particiones valida"))?;
    if ext2_lba * SECTOR as u64 != tam as u64 {
        return Err(String::from("el area de arranque no termina donde empieza la ext2"));
    }
    if ext2_secs < raiz_secs {
        return Err(String::from("la raiz actual no cabe en la particion ext2 del area de arranque"));
    }
    read_boot_pieces(tam)?;
    let origen = if registry::with_device(raiz, |d| d.map(|d| d.device_info().kind == DriveType::RamDisk).unwrap_or(false)) {
        String::from("raiz en RAM de la ISO")
    } else {
        alloc::format!("raiz del dispositivo {}", raiz)
    };
    Ok((ext2_lba + ext2_secs, origen))
}

/// Instala en `destino`. `avisar` recibe el progreso (una línea por paso); `ceder` se llama cada
/// MiB copiado (la consola del núcleo no cede; /dev/recuperacion suelta el cerrojo grande).
pub fn instalar(destino: usize, avisar: &mut dyn FnMut(String), ceder: &mut dyn FnMut()) -> Result<(), String> {
    let mut cesion = Cesion { ceder, tramos: 0, veces: 0 };
    let (necesarios, origen) = plan()?;
    let (raiz, raiz_lba, _) = vfs::raiz_dispositivo().ok_or_else(|| String::from("no hay raiz ext2 montada"))?;
    let info = registry::with_device(destino, |d| d.map(|d| (d.device_info().kind, d.total_sectors())));
    let Some((tipo, total)) = info else {
        return Err(alloc::format!("no existe el dispositivo {}", destino));
    };
    if !tipo.es_disco() {
        return Err(alloc::format!("el dispositivo {} no es un disco ATA/SATA/NVMe", destino));
    }
    if destino == raiz {
        return Err(String::from("ese dispositivo es la raiz del sistema"));
    }
    if crate::drivers::storage::persistencia::estado().map(|e| e.0) == Some(destino) {
        return Err(String::from("ese dispositivo es el disco de persistencia"));
    }
    if total < necesarios {
        return Err(alloc::format!("el disco tiene {} MiB; hacen falta {} MiB",
            total / 2048, (necesarios + 2047) / 2048));
    }
    serial::write_str("[INSTALAR] destino device=");
    serial::write_usize(destino);
    serial::write_str("\n");

    // 1. Área de arranque (MBR + stage2 + FAT/EFI) y, encima, el núcleo en sus
    //    posiciones (T-238).
    let tam = vfs::tam_fs(RUTA_ARRANQUE).unwrap_or(0);
    let pieces = read_boot_pieces(tam)?;
    avisar(alloc::format!("[1/3] Area de arranque ({} MiB) y {} piezas...", tam / (1024 * 1024), pieces.len()));
    let mut buf = vec![0u8; TRAMO];
    let mut off = 0usize;
    // El MBR se escribe el último: un disco a medias no parece arrancable.
    let mut mbr = [0u8; SECTOR];
    while off < tam {
        let n = (tam - off).min(TRAMO);
        let leido = vfs::leer_fs(RUTA_ARRANQUE, off as u64, &mut buf[..n])
            .map_err(|_| String::from("error leyendo el area de arranque"))?;
        if leido != n { return Err(String::from("area de arranque truncada")); }
        if off == 0 {
            mbr.copy_from_slice(&buf[..SECTOR]);
            buf[..SECTOR].fill(0);
        }
        escribir(destino, (off / SECTOR) as u64, &buf[..n])?;
        off += n;
        cesion.tramo();
    }
    write_boot_pieces(destino, &pieces, &mut buf)?;
    let (ext2_lba, _) = ext2_en_mbr(&mbr).ok_or_else(|| String::from("tabla de particiones invalida"))?;

    // 2. Raíz ext2: bloques usados según los mapas de bits.
    avisar(alloc::format!("[2/3] Copiando la raiz ({})...", origen));
    let copiados = copiar_ext2(raiz, raiz_lba, destino, ext2_lba, &mut cesion)?;
    avisar(alloc::format!("      {} MiB copiados", copiados / (1024 * 1024)));

    // 3. MBR y comprobación.
    avisar(String::from("[3/3] Tabla de particiones y comprobacion..."));
    escribir(destino, 0, &mbr)?;
    let _ = registry::with_device(destino, |d| d.map(|d| d.flush_cache()));
    let mut s = [0u8; SECTOR];
    leer(destino, 0, &mut s)?;
    if s != mbr { return Err(String::from("el MBR leido no coincide con el escrito")); }
    let mut sb = [0u8; 1024];
    leer(destino, ext2_lba + 2, &mut sb)?;
    if sb[56] != 0x53 || sb[57] != 0xEF { return Err(String::from("la ext2 copiada no tiene la firma 0xEF53")); }
    serial::write_str("[INSTALAR] completado; cesiones=");
    serial::write_usize(cesion.veces as usize);
    serial::write_str("\n");
    Ok(())
}

/// Copia los bloques en uso de la ext2 en (`origen`, `lba_o`) a (`destino`, `lba_d`).
fn copiar_ext2(origen: usize, lba_o: u64, destino: usize, lba_d: u64, cesion: &mut Cesion) -> Result<u64, String> {
    let mut sb = [0u8; 1024];
    leer(origen, lba_o + 2, &mut sb)?;
    if sb[56] != 0x53 || sb[57] != 0xEF { return Err(String::from("la raiz no es ext2")); }
    let bloques = u32le(&sb, 4) as u64;
    let primero = u32le(&sb, 20) as u64;
    let bs = 1024u64 << u32le(&sb, 24);
    let por_grupo = u32le(&sb, 32) as u64;
    if bs < 1024 || bs > 65536 || por_grupo == 0 { return Err(String::from("superbloque ext2 invalido")); }
    let spb = bs / SECTOR as u64;
    let grupos = (bloques - primero + por_grupo - 1) / por_grupo;
    // Descriptores de grupo: bloque siguiente al superbloque, 32 bytes cada uno.
    let tam_gdt = ((grupos * 32 + bs - 1) / bs * bs) as usize;
    let mut gdt = vec![0u8; tam_gdt];
    leer(origen, lba_o + (primero + 1) * spb, &mut gdt)?;
    let mut mapa = vec![0u8; bs as usize];
    let max_tramo = (TRAMO as u64 / bs).max(1);
    let mut buf = vec![0u8; (max_tramo * bs) as usize];
    let mut copiados = 0u64;
    for g in 0..grupos {
        let bmp = u32le(&gdt, (g * 32) as usize) as u64;
        if bmp == 0 || bmp >= bloques { return Err(alloc::format!("mapa de bits invalido en el grupo {}", g)); }
        leer(origen, lba_o + bmp * spb, &mut mapa)?;
        let base = primero + g * por_grupo;
        let fin = (base + por_grupo).min(bloques);
        let mut b = base;
        while b < fin {
            let i = (b - base) as usize;
            if mapa[i / 8] & (1 << (i % 8)) == 0 { b += 1; continue; }
            // Tramo de bloques usados consecutivos.
            let mut n = 1u64;
            while b + n < fin && n < max_tramo {
                let j = (b + n - base) as usize;
                if mapa[j / 8] & (1 << (j % 8)) == 0 { break; }
                n += 1;
            }
            let bytes = (n * bs) as usize;
            leer(origen, lba_o + b * spb, &mut buf[..bytes])?;
            escribir(destino, lba_d + b * spb, &buf[..bytes])?;
            copiados += bytes as u64;
            b += n;
            cesion.tramo();
        }
    }
    // Con bloques de 4 KiB el bloque 0 (arranque + superbloque) está marcado en el
    // mapa; con 1 KiB, el superbloque vive en el bloque 1 y el 0 queda fuera.
    if primero == 1 {
        leer(origen, lba_o, &mut buf[..2 * SECTOR])?;
        escribir(destino, lba_d, &buf[..2 * SECTOR])?;
    }
    Ok(copiados)
}

// ── Órdenes `install` y `persistencia` (consola y terminal del escritorio) ──

fn lista_discos(l: &mut Vec<String>) {
    let raiz = vfs::raiz_dispositivo().map(|r| r.0);
    let pers = crate::drivers::storage::persistencia::estado().map(|e| e.0);
    let discos = crate::drivers::storage::persistencia::discos();
    if discos.is_empty() {
        l.push(String::from("  (no hay discos ATA/SATA; anade uno a la VM)"));
    }
    for (id, sec, modelo) in discos {
        let nota = if Some(id) == raiz { "  [raiz]" } else if Some(id) == pers { "  [persistencia]" } else { "" };
        l.push(alloc::format!("  {}  {:>7} MiB  {}{}", id, sec / 2048, modelo, nota));
    }
}

fn numero(s: &str) -> Option<usize> { s.trim().parse::<usize>().ok() }

pub fn orden_install(args: &str) -> Vec<String> {
    let mut l = Vec::new();
    orden_install_con(args, &mut |s| l.push(s), &mut || {});
    l
}

/// [T-111 L3] `orden_install` con la salida línea a línea (`salida`, según se produce: el
/// progreso de la copia sale mientras dura) y `ceder` para `instalar`. Lo usa /dev/recuperacion.
pub fn orden_install_con(args: &str, salida: &mut dyn FnMut(String), ceder: &mut dyn FnMut()) {
    let mut l = Vec::new();
    let partes: Vec<&str> = args.split_whitespace().collect();
    let Some(destino) = partes.first().and_then(|p| numero(p)) else {
        l.push(String::from("Uso: install N [confirmar]"));
        l.push(String::from("Instala Portix (BIOS y UEFI, con la raiz actual) en el disco N."));
        match plan() {
            Ok((sec, origen)) => l.push(alloc::format!("Necesita {} MiB. Origen: {}.", (sec + 2047) / 2048, origen)),
            Err(e) => l.push(alloc::format!("No disponible: {}", e)),
        }
        l.push(String::from("Discos:"));
        lista_discos(&mut l);
        l.into_iter().for_each(&mut *salida);
        return;
    };
    if partes.get(1) != Some(&"confirmar") {
        match plan() {
            Ok((sec, origen)) => {
                l.push(alloc::format!("Se BORRARA todo el disco {} y se instalara Portix ({} MiB, {}).",
                    destino, (sec + 2047) / 2048, origen));
                l.push(alloc::format!("Para continuar: install {} confirmar", destino));
            }
            Err(e) => l.push(alloc::format!("install: {}", e)),
        }
        l.into_iter().for_each(&mut *salida);
        return;
    }
    match instalar(destino, &mut *salida, ceder) {
        Ok(()) => {
            salida(String::from("Instalacion completada. Quita la ISO y arranca desde ese disco"));
            salida(String::from("(BIOS o UEFI)."));
        }
        Err(e) => salida(alloc::format!("install: {}", e)),
    }
}

pub fn orden_persistencia(args: &str) -> Vec<String> {
    use crate::drivers::storage::persistencia as p;
    let mut l = Vec::new();
    let partes: Vec<&str> = args.split_whitespace().collect();
    match partes.as_slice() {
        ["crear", n, "confirmar"] => match numero(n) {
            Some(d) => match p::crear(d) {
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
            match p::estado() {
                Some((d, b, e)) => {
                    l.push(alloc::format!("Persistencia ACTIVA en el disco {}: {} bloques guardados.", d, b));
                    if e > 0 { l.push(alloc::format!("AVISO: {} escrituras fallidas.", e)); }
                }
                None if p::raiz_ram_id().is_none() =>
                    l.push(String::from("La raiz es un disco: los cambios ya persisten.")),
                None => {
                    l.push(String::from("Sin persistencia: los cambios se pierden al apagar."));
                    if let Some(a) = p::aviso() { l.push(alloc::format!("Motivo: {}.", a)); }
                    l.push(String::from("Uso: persistencia crear N   (prepara el disco N)"));
                }
            }
            l.push(String::from("Discos:"));
            lista_discos(&mut l);
        }
    }
    l
}
