//! Montajes: orígenes, dispositivos, `/proc/mounts` y modo degradado.
//!
//! Separado de `drivers/storage/vfs.rs` sin cambios en el código (T-263).

use super::*;

/// [T-001] Modo degradado: el arranque no encontró raíz ext2 (o no tenía
/// /bin/init). No hay PID 1 ni rescate FAT; sólo la consola del núcleo.
/// Dispositivo de origen de cada montaje (`/dev/ram0`, `/dev/sda3`...), para
/// `/proc/mounts` y `df`. Lo fija quien monta; sin entrada se usa el tipo.
pub(super) static ORIGENES: Spinlock<Vec<(String, String)>> = Spinlock::new(Vec::new());

pub fn fijar_origen(punto: &str, origen: &str) {
    let mut g = ORIGENES.lock();
    g.retain(|(p, _)| p != punto);
    g.push((String::from(punto), String::from(origen)));
}

/// Dispositivo que sirve la raíz ext2: (id en el registro, LBA, sectores).
static RAIZ_DISPOSITIVO: Spinlock<Option<(usize, u64, u64)>> = Spinlock::new(None);

pub fn fijar_raiz_dispositivo(id: usize, lba: u64, sectores: u64) {
    *RAIZ_DISPOSITIVO.lock() = Some((id, lba, sectores));
}

pub fn raiz_dispositivo() -> Option<(usize, u64, u64)> {
    *RAIZ_DISPOSITIVO.lock()
}

pub fn origen_de(punto: &str) -> Option<String> {
    ORIGENES.lock().iter().find(|(p, _)| p == punto).map(|(_, o)| o.clone())
}

/// [T-090] Un montaje de `mount(2)` con dispositivo de bloques detrás.
#[derive(Clone)]
pub struct MontajeDispositivo {
    /// Id del montaje (0 hasta que entra en la tabla).
    pub id: u64,
    /// Nodo de origen (`/dev/sdc1`), lo que dicen `/proc/mounts` y `mountinfo`.
    pub origen: String,
    pub dispositivo: usize,
    pub lba: u64,
    pub sectores: u64,
    pub solo_lectura: bool,
    /// Si es de solo lectura sin pedirlo: por qué (sale en `mountinfo`).
    pub motivo_ro: Option<String>,
}

/// [T-090] Los montajes con dispositivo, por id. Cerrojo antes que el del
/// VFS, nunca al revés.
pub(super) static DISPOSITIVOS: Spinlock<Vec<MontajeDispositivo>> = Spinlock::new(Vec::new());

/// [T-090] Monta `fs`, que lee `info.dispositivo` desde `info.lba`, en
/// `punto`. Un volumen sólo se monta una vez: si sus sectores se solapan con
/// los de otro montaje (o con la raíz), EBUSY y el motivo. Dos instancias
/// del mismo ext2 tendrían cada una sus mapas de bits y su caché, y la
/// segunda pisaría lo que escribe la primera; Linux, en cambio, comparte el
/// superbloque y deja montar el mismo volumen en dos sitios.
/// [T-090] EBUSY y el motivo si los sectores de `info` se solapan con los de
/// otro montaje o con la raíz.
pub fn comprobar_libre(info: &MontajeDispositivo) -> Result<(), (i32, String)> {
    let puntos = montajes();
    comprobar_libre_en(&DISPOSITIVOS.lock(), &puntos, info)
}

fn comprobar_libre_en(d: &[MontajeDispositivo], puntos: &[Montaje], info: &MontajeDispositivo) -> Result<(), (i32, String)> {
    let fin = info.lba + info.sectores;
    let solapa = |dev: usize, lba: u64, n: u64| dev == info.dispositivo && lba < fin && info.lba < lba + n;
    if let Some((rd, rl, rn)) = raiz_dispositivo() {
        if solapa(rd, rl, rn) {
            return Err((16, alloc::format!("{} ya está montado: es el volumen de la raíz /", info.origen)));
        }
    }
    if let Some(m) = d.iter().find(|m| solapa(m.dispositivo, m.lba, m.sectores)) {
        let donde = puntos.iter().find(|p| p.id == m.id).map(|p| p.punto.clone()).unwrap_or_default();
        return Err((16, alloc::format!("{} ya está montado en {} (desde {}): un volumen se monta una sola vez",
            info.origen, donde, m.origen)));
    }
    Ok(())
}

/// [T-090] Monta `fs`, que lee `info.dispositivo` desde `info.lba`, en
/// `punto`. Un volumen sólo se monta una vez: si sus sectores se solapan con
/// los de otro montaje (o con la raíz), EBUSY y el motivo. Dos instancias
/// del mismo ext2 tendrían cada una sus mapas de bits y su caché, y la
/// segunda pisaría lo que escribe la primera; Linux, en cambio, comparte el
/// superbloque y deja montar el mismo volumen en dos sitios.
pub fn montar_dispositivo(punto: &str, fs_type: FsType, fs: alloc::boxed::Box<dyn crate::fs::SistemaDeFicheros>,
                          mut info: MontajeDispositivo) -> Result<u64, (i32, String)> {
    // La tabla antes del cerrojo: `montajes()` también lo toma.
    let puntos = montajes();
    let mut d = DISPOSITIVOS.lock();
    comprobar_libre_en(&d, &puntos, &info)?;
    let id = {
        let mut g = VFS.lock();
        if g.count >= MAX_MOUNTS { None } else {
            let mut fs = fs;
            fs.fijar_montaje(punto);
            let idx = g.count;
            let id = g.mount_id(punto, fs_type);
            if id.is_some() { g.genericos[idx] = Some(fs); }
            id
        }
    };
    let Some(id) = id else {
        return Err((16, alloc::format!("la tabla de montajes está llena ({} montajes)", MAX_MOUNTS)));
    };
    info.id = id;
    d.push(info);
    Ok(id)
}

/// [T-090] El montaje con dispositivo de id `id`, si lo es.
pub fn dispositivo_de_montaje(id: u64) -> Option<MontajeDispositivo> {
    DISPOSITIVOS.lock().iter().find(|m| m.id == id).cloned()
}

/// [2.1.0] `st_dev` del sistema de ficheros que sirve `path`: makedev(0, 16+i),
/// con i el índice del montaje. Hasta 2.1.0 todos los ficheros tenían st_dev 0:
/// GNU df/find/cp no distinguían /boot ni /tmp de la raíz (y dos ficheros de
/// sistemas distintos con el mismo inodo parecían el mismo). Coincide con el
/// MAJ:MIN de `/proc/self/mountinfo`.
pub fn st_dev_de(path: &str) -> u64 {
    let Some(g) = tomar_vfs_lectura() else { return 0 };
    let (_, i) = g.resolve_fs(path);
    drop(g);
    if i == usize::MAX { 0 } else { 16 + i as u64 }
}

/// [T-158] Montajes que no viven en la tabla de rutas del VFS (los sirve el
/// propio núcleo por prefijo) pero son montajes como los demás: tienen id del
/// mismo contador, padre, tipo y origen, y salen en `mountinfo`, `/proc/mounts`,
/// `statmount` y `listmount`. (punto, tipo, origen, opciones, MAJ:MIN).
const MONTAJES_DEL_NUCLEO: [(&str, &str, &str, &str, u32); 2] = [
    ("/proc", "proc", "proc", "rw,nosuid,nodev,noexec,relatime", 0),
    ("/dev", "devtmpfs", "devfs", "rw,nosuid,relatime", 5),
];
/// Ids de `MONTAJES_DEL_NUCLEO`, tomados de `SIGUIENTE_ID_MONTAJE` una sola vez
/// (0 = sin registrar todavía).
static IDS_DEL_NUCLEO: [core::sync::atomic::AtomicU64; 2] =
    [core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0)];

/// [T-158] Da id a `/proc` y `/dev`. `kmain` lo llama antes del primer montaje;
/// si nadie lo ha llamado, lo hace la primera lectura de la tabla. Un id que
/// pierde la carrera se queda sin usar: nunca se reutiliza.
pub fn registrar_montajes_del_nucleo() {
    use core::sync::atomic::Ordering;
    for celda in IDS_DEL_NUCLEO.iter() {
        if celda.load(Ordering::Acquire) == 0 {
            let id = SIGUIENTE_ID_MONTAJE.fetch_add(1, Ordering::Relaxed);
            let _ = celda.compare_exchange(0, id, Ordering::AcqRel, Ordering::Acquire);
        }
    }
}

/// [T-158] Un montaje tal como lo cuentan `/proc/self/mountinfo`, `/proc/mounts`,
/// `statmount` y `listmount`, que salen todos de `montajes()`.
pub struct Montaje {
    /// Id estable: el de la tabla (`SIGUIENTE_ID_MONTAJE`), nunca reutilizado.
    pub id: u64,
    /// Montaje que contiene su punto (prefijo más largo); la raíz es su propio padre.
    pub padre: u64,
    pub punto: String,
    pub tipo: &'static str,
    pub origen: String,
    pub opciones: String,
    /// Opciones del superbloque (última columna de `mountinfo`).
    pub opciones_sb: String,
    pub dev_menor: u32,
}

/// [T-158] La tabla de montajes entera, la única fuente de las cuatro vistas:
/// la raíz primero, luego los de la tabla del VFS en su orden y al final los
/// del núcleo. Antes `mountinfo` se inventaba los ids (20, 21…) y no casaban
/// con los de `statmount`/`listmount`.
pub fn montajes() -> Vec<Montaje> {
    use core::sync::atomic::Ordering;
    if IDS_DEL_NUCLEO.iter().any(|c| c.load(Ordering::Acquire) == 0) {
        registrar_montajes_del_nucleo();
    }
    let guard = VFS.lock();
    let mut tabla: Vec<(usize, u64, String, &'static str)> = Vec::new();
    for i in 0..guard.count {
        let plen = guard.table[i].path_len;
        if let Ok(p) = core::str::from_utf8(&guard.table[i].path[..plen]) {
            let t = match guard.table[i].fs_type {
                FsType::Fat32 => "vfat",
                FsType::RamFs => "ramfs",
                FsType::Ext2  => "ext2",
            };
            tabla.push((i, guard.table[i].id, String::from(p), t));
        }
    }
    drop(guard);
    // La raíz primero, como en Linux; los demás conservan su orden. [T-206]
    // Sin `sort_by_key`: su ordenación estable reserva 4 KiB de pila y la
    // autocomprobación del VFS llega aquí desde el cierre de un fd al salir
    // (stat de /proc/certification), en la pila de la syscall.
    let (mut raices, resto): (Vec<_>, Vec<_>) = tabla.into_iter().partition(|(_, _, p, _)| p == "/");
    raices.extend(resto);
    let tabla = raices;
    let mut v: Vec<Montaje> = Vec::new();
    let disp = DISPOSITIVOS.lock().clone();
    for (i, id, p, t) in tabla {
        // [T-090] Los de `mount(2)` con dispositivo llevan su nodo y sus
        // opciones; el motivo de un solo lectura automático va en las del
        // superbloque, sin espacios (mountinfo separa por ellos).
        let (origen, sb, opciones_sb) = match disp.iter().find(|m| m.id == id) {
            Some(m) => {
                let ro = if m.solo_lectura { "ro" } else { "rw" };
                let osb = match &m.motivo_ro {
                    Some(mo) => alloc::format!("ro,portix_ro_auto={}",
                        mo.replace(": ", ":").replace(", ", "+").replace(" (", "(").replace(' ', "_").replace(',', "+")),
                    None => String::from(ro),
                };
                (m.origen.clone(), ro, osb)
            }
            None => {
                let sb = if p == "/boot" { "ro" } else { "rw" };
                (origen_de(&p).unwrap_or_else(|| String::from(t)), sb, String::from(sb))
            }
        };
        v.push(Montaje {
            id, padre: id, opciones: alloc::format!("{},relatime", sb), opciones_sb,
            punto: p, tipo: t, origen, dev_menor: 16 + i as u32,
        });
    }
    for (k, (punto, tipo, origen, opciones, menor)) in MONTAJES_DEL_NUCLEO.iter().enumerate() {
        let id = IDS_DEL_NUCLEO[k].load(Ordering::Acquire);
        if id == 0 { continue; }
        v.push(Montaje {
            id, padre: id, punto: String::from(*punto), tipo: *tipo, origen: String::from(*origen),
            opciones: String::from(*opciones), opciones_sb: String::from("rw"), dev_menor: *menor,
        });
    }
    let contiene = |padre: &str, hijo: &str| -> bool {
        if padre == hijo { return false; }
        if padre == "/" { return hijo.starts_with('/'); }
        hijo.len() > padre.len() && hijo.starts_with(padre) && hijo.as_bytes()[padre.len()] == b'/'
    };
    let padres: Vec<u64> = v.iter().map(|m| {
        v.iter().filter(|q| contiene(&q.punto, &m.punto))
            .max_by_key(|q| q.punto.len()).map(|q| q.id).unwrap_or(m.id)
    }).collect();
    for (m, pd) in v.iter_mut().zip(padres) { m.padre = pd; }
    v
}

/// [T-103] (id, padre, punto, tipo) de cada montaje, ordenados por id. Lo leen
/// `statmount` y `listmount`; desde T-158 sale de `montajes()`, como
/// `mountinfo`, e incluye `/proc` y `/dev`.
pub fn montajes_con_id() -> Vec<(u64, u64, String, &'static str)> {
    let mut out: Vec<(u64, u64, String, &'static str)> =
        montajes().into_iter().map(|m| (m.id, m.padre, m.punto, m.tipo)).collect();
    out.sort_by_key(|(id, _, _, _)| *id);
    out
}

/// Contenido real de `/proc/mounts` (formato de Linux: origen, punto, tipo,
/// opciones, 0 0). Hasta 2.0.0 era un texto fijo que decía `/` en FAT32.
pub fn proc_mounts() -> String {
    let mut out = String::new();
    for m in montajes() {
        out.push_str(&alloc::format!("{} {} {} {} 0 0\n", m.origen, m.punto, m.tipo, m.opciones));
    }
    out
}

/// `/proc/self/mountinfo` (formato de Linux): lo que leen GNU df y findmnt.
/// `ID PADRE MAJ:MIN RAIZ PUNTO OPCIONES - TIPO ORIGEN OPCIONES_SB`, con los
/// mismos ids y padres que `statmount`/`listmount` (T-158).
pub fn proc_mountinfo() -> String {
    let mut out = String::new();
    for m in montajes() {
        out.push_str(&alloc::format!("{} {} 0:{} / {} {} - {} {} {}\n",
            m.id, m.padre, m.dev_menor, m.punto, m.opciones, m.tipo, m.origen, m.opciones_sb));
    }
    out
}

static MODO_DEGRADADO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn marcar_modo_degradado() { MODO_DEGRADADO.store(true, core::sync::atomic::Ordering::Relaxed); }
pub fn en_modo_degradado() -> bool { MODO_DEGRADADO.load(core::sync::atomic::Ordering::Relaxed) }
