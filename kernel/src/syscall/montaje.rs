// kernel/src/syscall/montaje.rs
//
// [T-090, RFC-0013] `mount(2)` y `umount2(2)` de verdad.
//
// Antes `mount` no miraba el dispositivo ni las opciones: con un tipo
// conocido añadía una entrada vacía a la tabla (un «ext2» en /mnt sin nada
// detrás). Ahora:
//
//   - el origen es un nodo de bloque de /dev (`/dev/sdc1`, `bloques.rs`) o
//     `UUID=…` / `LABEL=…`, que se resuelven aquí, en el núcleo, leyendo los
//     superbloques (en Linux lo hace mount(8) con libblkid);
//   - ENOENT si no existe, ENOTBLK si no es de bloques, EINVAL si no hay ext2
//     o tiene características que este ext2 no sabe mantener (ext4 con
//     extents), EBUSY si el volumen ya está montado;
//   - `MS_RDONLY` no escribe nada (tampoco el superbloque al montar) y lo que
//     cambia el volumen da EROFS; con características `ro_compat`
//     desconocidas se monta de solo lectura en vez de fallar, y `mountinfo`
//     dice por qué;
//   - `umount2` con ficheros abiertos o un directorio de trabajo dentro da
//     EBUSY y dice qué proceso lo retiene; si no, vuelca y suelta el volumen.
//
// Propio de Portix: el errno solo no explica nada (EINVAL vale para «no hay
// ext2» y para «es ext4»). Cada `mount`/`umount2` deja su resultado y su
// motivo en `/proc/self/motivo_montaje` del proceso que llama (y en la serie,
// `[MONTAJE]`), en vez de en dmesg para todos como Linux.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use alloc::string::String;
use alloc::vec::Vec;
use crate::arch::Spinlock;
use crate::drivers::serial;
use crate::drivers::storage::bloques;
use crate::drivers::storage::vfs;
use crate::mem::paging;
use crate::process;

const MS_RDONLY: u64 = 1;
const ENOENT: i32 = 2;
const EIO: i32 = 5;
const ENOTBLK: i32 = 15;
const EBUSY: i32 = 16;
const EINVAL: i32 = 22;

/// (pid, último resultado de mount/umount2). Pocos: sólo los procesos que
/// montan; el más antiguo sale primero.
static MOTIVOS: Spinlock<Vec<(u64, String)>> = Spinlock::new(Vec::new());
const MAX_MOTIVOS: usize = 32;

fn nombre_errno(e: i32) -> &'static str {
    match e {
        0 => "ok", 1 => "EPERM", 2 => "ENOENT", 5 => "EIO", 14 => "EFAULT", 15 => "ENOTBLK",
        16 => "EBUSY", 19 => "ENODEV", 22 => "EINVAL", 30 => "EROFS", _ => "error",
    }
}

/// Guarda el resultado de la operación del proceso actual y lo saca por la
/// serie. Devuelve `-e` para poder escribir `return anotar(...)`.
fn anotar(operacion: &str, e: i32, motivo: &str) -> i32 {
    let linea = alloc::format!("{}: {} ({}): {}\n", operacion, nombre_errno(e), -e, motivo);
    {
        let _l = serial::bloque();
        serial::write_str("[MONTAJE] ");
        serial::write_str(&linea);
    }
    let pid = process::current_pid();
    let mut m = MOTIVOS.lock();
    m.retain(|(p, _)| *p != pid);
    if m.len() >= MAX_MOTIVOS { m.remove(0); }
    m.push((pid, linea));
    -e
}

/// Contenido de `/proc/<pid>/motivo_montaje`: el último `mount`/`umount2` de
/// ese proceso, o nada si no ha montado.
pub fn motivo_de(pid: u64) -> String {
    MOTIVOS.lock().iter().find(|(p, _)| *p == pid).map(|(_, l)| l.clone()).unwrap_or_default()
}

fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// UUID del texto de siempre (con o sin guiones, en mayúscula o minúscula).
fn leer_uuid(s: &str) -> Option<[u8; 16]> {
    let cifras: Vec<u8> = s.bytes().filter(|&c| c != b'-').collect();
    if cifras.len() != 32 { return None; }
    let mut u = [0u8; 16];
    for i in 0..16 { u[i] = hex(cifras[2 * i])? << 4 | hex(cifras[2 * i + 1])?; }
    Some(u)
}

/// El nodo de bloque que nombra `origen`, o (errno, motivo).
fn resolver_origen(origen: &str) -> Result<bloques::Nodo, (i32, String)> {
    let por_volumen = |cumple: &dyn Fn(&[u8; 16], &str) -> bool, que: &str| {
        let hallados: Vec<bloques::Nodo> = bloques::nodos().into_iter()
            .filter(|n| n.mayor == 8 || n.mayor == 1 || n.mayor == 259) // [T-209] NVMe
            .filter(|n| bloques::volumen_ext2(n).map_or(false, |(u, l)| cumple(&u, &l)))
            .collect();
        match hallados.len() {
            0 => Err((ENOENT, alloc::format!("ningún volumen ext2 tiene {}", que))),
            1 => Ok(hallados[0].clone()),
            _ => {
                let nombres: Vec<String> = hallados.iter().map(|n| n.ruta()).collect();
                Err((EINVAL, alloc::format!("{} es ambiguo: lo tienen {}; se monta por nodo", que, nombres.join(" y "))))
            }
        }
    };
    if let Some(v) = origen.strip_prefix("UUID=") {
        let Some(u) = leer_uuid(v) else {
            return Err((EINVAL, alloc::format!("UUID mal escrito: {} (son 32 cifras hexadecimales)", v)));
        };
        return por_volumen(&|x, _| *x == u, origen);
    }
    if let Some(v) = origen.strip_prefix("LABEL=") {
        return por_volumen(&|_, l| l == v, origen);
    }
    if let Some(nombre) = origen.strip_prefix("/dev/") {
        if let Some(n) = bloques::buscar(nombre) { return Ok(n); }
        if vfs::resolve_devfs(origen).is_some() {
            return Err((ENOTBLK, alloc::format!("{} es un dispositivo de caracteres, no de bloques", origen)));
        }
        return Err((ENOENT, alloc::format!("{} no existe: los nodos de bloque son {}", origen,
            bloques::nodos().iter().map(|n| n.nombre.clone()).collect::<Vec<_>>().join(" "))));
    }
    match super::stat_path_internal(origen) {
        Ok(st) => {
            let clase = match st.st_mode & 0o170000 { 0o040000 => "un directorio", 0o100000 => "un fichero regular", _ => "otra cosa" };
            Err((ENOTBLK, alloc::format!("{} es {}, no un dispositivo de bloques (los ficheros de imagen aún no se montan sin loop)", origen, clase)))
        }
        Err(_) => Err((ENOENT, alloc::format!("{} no existe", origen))),
    }
}

fn leer_cadena(ptr: usize, buf: &mut [u8]) -> Result<usize, ()> {
    paging::copy_cstr_from_user(buf, ptr)
}

pub(super) fn sys_mount(dev_ptr: usize, dir_ptr: usize, type_ptr: usize, flags: u64, _data_ptr: usize) -> i32 {
    let mut dir_buf = [0u8; 128];
    let mut type_buf = [0u8; 64];
    if dir_ptr == 0 || paging::copy_from_user(&mut dir_buf, dir_ptr, 128).is_err() {
        return -14;
    }
    // La cadena del tipo se copia hasta su NUL: una copia fija de 64 bytes
    // fallaria con un nombre corto al final de una pagina.
    let type_len = if type_ptr != 0 {
        match leer_cadena(type_ptr, &mut type_buf) {
            Ok(n) => n,
            Err(()) => return -14, // -EFAULT
        }
    } else { 0 };
    let dir_len = dir_buf.iter().position(|&b| b == 0).unwrap_or(128);
    let dir = core::str::from_utf8(&dir_buf[..dir_len]).unwrap_or("");

    if dir.is_empty() { return -2; /* -ENOENT */ }
    // [T-161, RFC-0025] Sin root, EPERM sin tocar nada (`may_mount`).
    if !super::llamador_es_root() { return -1; }
    if type_ptr == 0 { return -22; } // -EINVAL: un montaje nuevo necesita tipo

    let tipo = core::str::from_utf8(&type_buf[..type_len]).unwrap_or("");
    let mut dev_buf = [0u8; 128];
    let origen: &str = if dev_ptr == 0 { "" } else {
        match leer_cadena(dev_ptr, &mut dev_buf) {
            Ok(n) => core::str::from_utf8(&dev_buf[..n]).unwrap_or(""),
            Err(()) => return -14,
        }
    };
    let op = alloc::format!("mount {} en {} ({})", if origen.is_empty() { "(sin origen)" } else { origen }, dir, tipo);

    match tipo {
        // ramfs y tmpfs no tienen dispositivo: el origen se ignora, como Linux.
        "ramfs" | "tmpfs" => {
            if vfs::mount(dir, vfs::FsType::RamFs) {
                anotar(&op, 0, "montado en memoria");
                0
            } else {
                anotar(&op, EBUSY, "la tabla de montajes está llena")
            }
        }
        "fat32" | "vfat" | "msdos" => anotar(&op, EINVAL,
            "vfat sobre un dispositivo aún no se monta (T-212); la FAT de arranque está en /boot"),
        "ext2" | "ext3" | "ext4" => montar_ext2(&op, origen, dir, flags),
        _ => -19, // -ENODEV: tipo de sistema de ficheros desconocido
    }
}

fn montar_ext2(op: &str, origen: &str, dir: &str, flags: u64) -> i32 {
    if origen.is_empty() {
        return anotar(op, EINVAL, "ext2 necesita un dispositivo de origen (/dev/sdXN, UUID=… o LABEL=…)");
    }
    let nodo = match resolver_origen(origen) {
        Ok(n) => n,
        Err((e, m)) => return anotar(op, e, &m),
    };
    let solo_lectura = flags & MS_RDONLY != 0;
    let mut info = vfs::MontajeDispositivo {
        id: 0, origen: nodo.ruta(), dispositivo: nodo.dispositivo, lba: nodo.lba,
        sectores: nodo.sectores, solo_lectura, motivo_ro: None,
    };
    // Antes de leer el volumen: montarlo otra vez lo corrompería.
    if let Err((e, m)) = vfs::comprobar_libre(&info) { return anotar(op, e, &m); }
    let (fs, motivo_ro) = match crate::fs::ext2::Ext2::montar_con(nodo.dispositivo, nodo.lba, nodo.sectores, solo_lectura, true) {
        Ok(x) => x,
        Err(r) => {
            let texto = alloc::format!("{}: {}", nodo.ruta(), r.texto());
            let e = if texto.contains("no se pudo leer") { EIO } else { EINVAL };
            return anotar(op, e, &texto);
        }
    };
    info.solo_lectura = solo_lectura || motivo_ro.is_some();
    info.motivo_ro = motivo_ro.clone();
    let caja: alloc::boxed::Box<dyn crate::fs::SistemaDeFicheros> = alloc::boxed::Box::new(fs);
    match vfs::montar_dispositivo(dir, vfs::FsType::Ext2, caja, info.clone()) {
        Ok(id) => {
            let vol = bloques::volumen_ext2(&nodo)
                .map(|(u, l)| alloc::format!(" (LABEL={} UUID={})", l, bloques::uuid_texto(&u)))
                .unwrap_or_default();
            let modo = match (&motivo_ro, solo_lectura) {
                (Some(m), _) => alloc::format!("solo lectura automático: {}", m),
                (None, true) => String::from("solo lectura (MS_RDONLY)"),
                (None, false) => String::from("lectura y escritura"),
            };
            anotar(op, 0, &alloc::format!("{}{} montado en {}, {}, montaje {}", nodo.ruta(), vol, dir, modo, id));
            0
        }
        Err((e, m)) => anotar(op, e, &m),
    }
}

pub(super) fn sys_umount2(target_ptr: usize, _flags: i32) -> i32 {
    if target_ptr == 0 { return -14; }
    let mut tgt_buf = [0u8; 128];
    if paging::copy_from_user(&mut tgt_buf, target_ptr, 128).is_err() {
        return -14;
    }
    let tgt_len = tgt_buf.iter().position(|&b| b == 0).unwrap_or(128);
    let target = core::str::from_utf8(&tgt_buf[..tgt_len]).unwrap_or("");
    if target.is_empty() { return -2; } // -ENOENT, como Linux con ""
    // [T-161, RFC-0025] Sin root, EPERM antes de mirar la tabla (tambien con
    // "/"), como `can_umount` en Linux.
    if !super::llamador_es_root() { return -1; } // -EPERM
    let op = alloc::format!("umount2 {}", target);
    if target == "/" {
        return anotar(&op, EBUSY, "la raíz no se desmonta");
    }
    let tabla = vfs::montajes();
    if !tabla.iter().any(|m| m.punto == target) {
        return anotar(&op, EINVAL, "no es un punto de montaje");
    }
    // [T-090] Ocupado: un montaje dentro, o un proceso con algo abierto o su
    // directorio de trabajo en el árbol. Linux da el mismo EBUSY; aquí además
    // se dice quién.
    if let Some(h) = tabla.iter().find(|m| m.punto.len() > target.len() && m.punto.starts_with(target)
        && m.punto.as_bytes()[target.len()] == b'/') {
        return anotar(&op, EBUSY, &alloc::format!("dentro está montado {}", h.punto));
    }
    if let Some((pid, que)) = process::quien_usa_ruta(target) {
        return anotar(&op, EBUSY, &alloc::format!("lo usa el PID {}: {}", pid, que));
    }
    let origen = tabla.iter().rev().find(|m| m.punto == target).map(|m| m.origen.clone()).unwrap_or_default();
    if vfs::unmount(target) {
        anotar(&op, 0, &alloc::format!("{} desmontado; lo pendiente se volcó antes de soltarlo", origen));
        0
    } else {
        anotar(&op, EINVAL, "no es un punto de montaje")
    }
}
