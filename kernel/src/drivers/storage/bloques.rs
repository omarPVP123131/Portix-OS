// kernel/src/drivers/storage/bloques.rs
//
// [T-090, RFC-0013] Nodos de bloque de /dev: `sdX`, `sdXN`, `srN` y `ramN`;
// [T-209] y `nvme<c>n<n>`, `nvme<c>n<n>p<N>`.
//
// Antes /dev sólo tenía un `sda` fijo que siempre leía el dispositivo 0, y
// `mount(2)` no miraba el dispositivo. Ahora los nodos salen del registro de
// discos y de sus tablas de particiones (MBR primarias o GPT), con los nombres
// y números de Linux, los mismos que `/proc/diskstats`:
//   - discos `sdX`: mayor 8, menor 16·n; sus particiones `sdXN`, menor 16·n+N
//     (N = la ranura de la tabla, de 1 a 15);
//   - lectores ópticos `srN` (mayor 11) y discos en RAM `ramN` (mayor 1);
//   - [T-209] namespaces NVMe `nvme<c>n<n>` (c = controlador, n = NSID) y sus
//     particiones `nvme<c>n<n>p<N>`: mayor 259 como Linux, pero con menores
//     FIJOS, 16·i+N por orden de namespace (Linux los reparte según aparecen,
//     así que el mismo nodo cambia de número de un arranque a otro).
//
// Las tablas de un disco con bloque lógico de 4096 (MBR o GPT hechas en ese
// disco) cuentan en bloques de 4096; se pasan a sectores de 512, que es en lo
// que habla `BlockDevice` (ver `bloque_logico`).
//
// La tabla se explora una vez y se rehace cuando cambia el número de discos
// registrados (una tabla de particiones reescrita en marcha se ve al
// registrarse otro disco; Linux necesita para eso `BLKRRPART`).
//
// Además, `volumen_ext2` lee la etiqueta y el UUID del superbloque de un nodo:
// con ellos `mount(2)` resuelve `UUID=…` y `LABEL=…` en el propio núcleo
// (en Linux lo hace mount(8) en espacio de usuario con libblkid).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use alloc::string::String;
use alloc::vec::Vec;
use crate::arch::Spinlock;
use super::ata::DriveType;
use super::registry;

/// Un nodo de bloque: un disco entero o una de sus particiones.
#[derive(Clone)]
pub struct Nodo {
    pub nombre: String,
    /// Id del disco en el registro.
    pub dispositivo: usize,
    /// Primer sector del nodo en el disco (0 para el disco entero).
    pub lba: u64,
    pub sectores: u64,
    pub mayor: u32,
    pub menor: u32,
}

impl Nodo {
    /// `mayor·256 + menor`: lo que guarda un descriptor abierto del nodo
    /// ([T-209] u32: el mayor 259 de NVMe no cabe en un byte).
    pub fn codigo(&self) -> u32 { (self.mayor << 8) | (self.menor & 0xff) }
    pub fn bytes(&self) -> u64 { self.sectores * 512 }
    pub fn ruta(&self) -> String { alloc::format!("/dev/{}", self.nombre) }
}

/// (discos registrados cuando se exploró, nodos).
static TABLA: Spinlock<Option<(usize, Vec<Nodo>)>> = Spinlock::new(None);

const GUID_VACIO: [u8; 16] = [0; 16];

fn rd32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
fn rd64(b: &[u8], o: usize) -> u64 {
    let mut x = [0u8; 8];
    x.copy_from_slice(&b[o..o + 8]);
    u64::from_le_bytes(x)
}

/// Particiones de un disco: (número, lba, sectores). MBR: las cuatro
/// primarias por su ranura (las extendidas no se recorren todavía); GPT: las
/// entradas con tipo, numeradas por su posición (hasta 15, el máximo que cabe
/// en los menores de un disco `sdX`).
fn particiones(dev: usize) -> Vec<(u32, u64, u64)> {
    let mut v = Vec::new();
    registry::with_device(dev, |d| {
        let Some(d) = d else { return };
        let total = d.total_sectors();
        // [T-209] Sectores de 512 por bloque lógico de la tabla.
        let f = (d.bloque_logico() / 512).max(1) as u64;
        let mut mbr = [0u8; 512];
        if d.read_sectors(0, 1, &mut mbr).is_err() || mbr[510] != 0x55 || mbr[511] != 0xAA { return; }
        if super::gpt::is_gpt_disk(&mbr) {
            let mut cab = [0u8; 512];
            if d.read_sectors(f, 1, &mut cab).is_err() || &cab[0..8] != b"EFI PART" { return; }
            let lba_ent = rd64(&cab, 72) * f;
            let n = rd32(&cab, 80).min(128) as usize;
            let tam = rd32(&cab, 84) as usize;
            if tam < 128 || tam > 512 || 512 % tam != 0 { return; }
            let por_sector = 512 / tam;
            let mut buf = [0u8; 512];
            for i in 0..n.min(15) {
                let o = (i % por_sector) * tam;
                if o == 0 && d.read_sectors(lba_ent + (i / por_sector) as u64, 1, &mut buf).is_err() { return; }
                if buf[o..o + 16] == GUID_VACIO { continue; }
                let ini = rd64(&buf, o + 32) * f;
                let fin = (rd64(&buf, o + 40) + 1) * f - 1;
                if fin >= ini && fin < total { v.push((i as u32 + 1, ini, fin - ini + 1)); }
            }
            return;
        }
        for i in 0..4usize {
            let o = 0x1BE + i * 16;
            let tipo = mbr[o + 4];
            // 0: ranura libre; 0x05, 0x0F, 0x85: contenedor de lógicas.
            if matches!(tipo, 0x00 | 0x05 | 0x0F | 0x85) { continue; }
            let ini = rd32(&mbr, o + 8) as u64 * f;
            let n = rd32(&mbr, o + 12) as u64 * f;
            if ini > 0 && n > 0 && ini + n <= total { v.push((i as u32 + 1, ini, n)); }
        }
    });
    v
}

fn explorar(cuenta: usize) -> Vec<Nodo> {
    let mut v = Vec::new();
    let (mut discos, mut opticos, mut ram, mut nvme) = (0u32, 0u32, 0u32, 0u32);
    for id in 0..cuenta {
        let Some((kind, total)) = registry::with_device(id, |d| d.map(|d| (d.device_info().kind, d.total_sectors()))) else { continue };
        match kind {
            DriveType::Atapi => {
                v.push(Nodo { nombre: alloc::format!("sr{}", opticos), dispositivo: id, lba: 0, sectores: total, mayor: 11, menor: opticos });
                opticos += 1;
            }
            DriveType::RamDisk => {
                v.push(Nodo { nombre: alloc::format!("ram{}", ram), dispositivo: id, lba: 0, sectores: total, mayor: 1, menor: ram });
                ram += 1;
            }
            DriveType::Ata => {
                if discos >= 16 { continue; } // sda…sdp: los menores de 8 llegan a 255
                let letra = (b'a' + discos as u8) as char;
                let base = discos * 16;
                v.push(Nodo { nombre: alloc::format!("sd{}", letra), dispositivo: id, lba: 0, sectores: total, mayor: 8, menor: base });
                for (n, lba, sectores) in particiones(id) {
                    v.push(Nodo { nombre: alloc::format!("sd{}{}", letra, n), dispositivo: id, lba, sectores, mayor: 8, menor: base + n });
                }
                discos += 1;
            }
            DriveType::Nvme { controlador, espacio } => {
                if nvme >= 16 { continue; } // 16 namespaces de 16 menores: 0…255
                let nombre = alloc::format!("nvme{}n{}", controlador, espacio);
                let base = nvme * 16;
                v.push(Nodo { nombre: nombre.clone(), dispositivo: id, lba: 0, sectores: total, mayor: 259, menor: base });
                for (n, lba, sectores) in particiones(id) {
                    v.push(Nodo { nombre: alloc::format!("{}p{}", nombre, n), dispositivo: id, lba, sectores, mayor: 259, menor: base + n });
                }
                nvme += 1;
            }
        }
    }
    v
}

/// Todos los nodos de bloque, en el orden del registro.
///
/// Si hay que explorar los discos y se está en un intento sin el cerrojo
/// grande, no se va al disco: se aborta el intento (se repite con él).
pub fn nodos() -> Vec<Nodo> {
    let cuenta = registry::device_count();
    if let Some((c, v)) = TABLA.lock().as_ref() {
        if *c == cuenta { return v.clone(); }
    }
    if crate::arch::bkl::intento_activo() {
        crate::arch::bkl::abortar_intento();
        return Vec::new();
    }
    let v = explorar(cuenta);
    *TABLA.lock() = Some((cuenta, v.clone()));
    v
}

/// Nodo por su nombre en /dev (`sdc1`).
pub fn buscar(nombre: &str) -> Option<Nodo> {
    let n = nombre.trim_end_matches('/');
    if !(n.starts_with("sd") || n.starts_with("sr") || n.starts_with("ram") || n.starts_with("nvme")) { return None; }
    nodos().into_iter().find(|x| x.nombre == n)
}

/// Nodo por el código que guarda un descriptor abierto (`Nodo::codigo`).
pub fn por_codigo(codigo: u32) -> Option<Nodo> {
    nodos().into_iter().find(|x| x.codigo() == codigo)
}

/// Nombre del nodo que empieza en `lba` del disco `dispositivo`, si existe.
pub fn nombre_de(dispositivo: usize, lba: u64) -> Option<String> {
    nodos().into_iter().find(|x| x.dispositivo == dispositivo && x.lba == lba).map(|x| x.nombre)
}

/// Etiqueta y UUID de la ext2/3/4 de un nodo (superbloque a 1024 bytes:
/// UUID en el byte 104, etiqueta en el 120), o `None` sin la firma 0xEF53.
pub fn volumen_ext2(n: &Nodo) -> Option<([u8; 16], String)> {
    if n.sectores < 4 { return None; }
    let mut sb = [0u8; 1024];
    let ok = registry::with_device(n.dispositivo, |d| d.map_or(false, |d| d.read_sectors(n.lba + 2, 2, &mut sb).is_ok()));
    if !ok || u16::from_le_bytes([sb[56], sb[57]]) != 0xEF53 { return None; }
    let mut uuid = [0u8; 16];
    uuid.copy_from_slice(&sb[104..120]);
    let fin = sb[120..136].iter().position(|&b| b == 0).unwrap_or(16);
    let etiqueta = String::from(core::str::from_utf8(&sb[120..120 + fin]).unwrap_or(""));
    Some((uuid, etiqueta))
}

/// UUID en el texto de siempre: 8-4-4-4-12 cifras hexadecimales en minúscula.
pub fn uuid_texto(u: &[u8; 16]) -> String {
    let mut s = String::new();
    for (i, b) in u.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) { s.push('-'); }
        let _ = core::fmt::Write::write_fmt(&mut s, format_args!("{:02x}", b));
    }
    s
}
