// kernel/src/drivers/storage/ab_slot.rs — Esquema A/B REAL, persistente en disco.
//
// Antes de este modulo, `installer.rs` mantenia el estado A/B en RAM: un
// struct que imprimia "Rollbacks automaticos: N" sin haber tocado un solo
// sector. Un `abstatus` que se autoasigna no es evidencia de nada.
//
// Aqui el registro vive en el DISCO, en los ultimos 4 sectores del primario:
//
//   LBA (cap - 4)  cabecera 1   ┐
//   LBA (cap - 3)  cabecera 2   ├─ dos copias: si una se corrompe, la otra vale
//   LBA (cap - 2)  datos        ┘
//   LBA (cap - 1)  reservado
//
// Formato (little endian, 512 B por sector):
//   0..8    magia "PORTIXAB"
//   8..12   version u32 (=1)
//   12..16  slot_activo u32 (0=A, 1=B)
//   16..20  intentos u32 (del slot activo)
//   20..24  max_intentos u32
//   24..28  rollbacks u32
//   28..32  actualizaciones u32
//   32..44  imagen_sha256_id [u8;12]  (identificador de la imagen instalada)
//   44..46  crc16 del resto del sector
//
// Regla de arranque (esto es lo que hace que el A/B sirva de algo):
//   1. Se lee el registro. Cabecera 1 y 2 deben coincidir y el CRC cuadrar.
//      Si ambas estan corruptas -> arranque en Slot A con [AB-REGISTRO-CORRUPTO].
//   2. Intentos = intentos + 1, se escribe ANTES de montar nada.
//   3. Si intentos > max_intentos -> rollback: se cambia de slot, se resetea
//      el contador y se marca [AB-ROLLBACK] con el motivo.
//   4. Cuando el arranque se considera bueno, `commit()` pone intentos a 0.
//
// Todo lo que este modulo afirma queda escrito en el disco y se puede leer
// despues con debugfs o volviendo a arrancar.
//
// [2.1.1] Este modulo escribe en CADA arranque. Hasta 2.1.0 lo hacia en los
// ultimos 4 sectores de cualquier disco ATA primario: en hardware real con
// SATA en modo IDE ese disco puede ser el del usuario (con GPT, ahi estan las
// entradas de respaldo), y en portix.img esos sectores eran los ultimos de la
// raiz ext2. Ahora solo se escribe si el disco tiene la distribucion de
// Portix (P1 0x83 en LBA 1, P2 0xEF, P3 0x83) y P3 termina antes del
// registro; build.py deja 1 MiB libre detras de P3 para eso. En otro disco el
// estado vive en memoria y se informa con [AB-DISCO-AJENO].

#![allow(dead_code)]

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::arch::Spinlock;
use crate::drivers::serial;

const MAGIC: &[u8; 8] = b"PORTIXAB";
const VERSION: u32 = 1;
const SEC_CAB1: u64 = 4;
const SEC_CAB2: u64 = 3;
const DATA_SEC: u64 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    A,
    B,
}

impl Slot {
    fn index(&self) -> u32 {
        match self { Slot::A => 0, Slot::B => 1 }
    }
    fn name(&self) -> &'static str {
        match self { Slot::A => "A", Slot::B => "B" }
    }
    fn other(&self) -> Slot {
        match self { Slot::A => Slot::B, Slot::B => Slot::A }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Record {
    pub valid: bool,
    pub active_slot: u32,
    pub attempts: u32,
    pub max_attempts: u32,
    pub rollbacks: u32,
    pub updates: u32,
    pub image_id: [u8; 12],
}

pub struct AbState {
    pub reg: Record,
    /// Qué ha pasado en ESTE arranque, para poder informarlo sin adornos.
    pub source: StateSource,
    pub rollback_this_boot: bool,
    pub rollback_reason: &'static str,
    pub lba_base: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StateSource {
    /// Registro leido del disco, CRC correcto.
    Disk,
    /// Nunca se escribio: primer arranque, se crea.
    FirstBoot,
    /// Las dos copias corruptas: se arranca en A y se dice.
    Corrupt,
    /// No hay disco accesible.
    NoDisk,
    /// [2.1.1] Hay disco, pero no es de Portix (o P3 llega al final): no se
    /// escribe nada en el.
    ForeignDisk,
}

impl AbState {
    pub const fn new() -> Self {
        AbState {
            reg: Record {
                valid: false, active_slot: 0, attempts: 0, max_attempts: 3,
                rollbacks: 0, updates: 0, image_id: [0; 12],
            },
            source: StateSource::NoDisk,
            rollback_this_boot: false,
            rollback_reason: "",
            lba_base: 0,
        }
    }
}

pub static AB: Spinlock<AbState> = Spinlock::new(AbState::new());

fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 {
            if crc & 1 != 0 { crc = (crc >> 1) ^ 0xA001; } else { crc >>= 1; }
        }
    }
    crc
}

fn serializar(reg: &Record) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[0..8].copy_from_slice(MAGIC);
    s[8..12].copy_from_slice(&VERSION.to_le_bytes());
    s[12..16].copy_from_slice(&reg.active_slot.to_le_bytes());
    s[16..20].copy_from_slice(&reg.attempts.to_le_bytes());
    s[20..24].copy_from_slice(&reg.max_attempts.to_le_bytes());
    s[24..28].copy_from_slice(&reg.rollbacks.to_le_bytes());
    s[28..32].copy_from_slice(&reg.updates.to_le_bytes());
    s[32..44].copy_from_slice(&reg.image_id);
    let crc = crc16(&s[0..44]);
    s[44..46].copy_from_slice(&crc.to_le_bytes());
    s
}

fn deserializar(s: &[u8; 512]) -> Option<Record> {
    if &s[0..8] != MAGIC { return None; }
    let ver = u32::from_le_bytes([s[8], s[9], s[10], s[11]]);
    if ver != VERSION { return None; }
    let crc_read = u16::from_le_bytes([s[44], s[45]]);
    if crc16(&s[0..44]) != crc_read { return None; }
    let mut image_id = [0u8; 12];
    image_id.copy_from_slice(&s[32..44]);
    Some(Record {
        valid: true,
        active_slot: u32::from_le_bytes([s[12], s[13], s[14], s[15]]),
        attempts: u32::from_le_bytes([s[16], s[17], s[18], s[19]]),
        max_attempts: u32::from_le_bytes([s[20], s[21], s[22], s[23]]),
        rollbacks: u32::from_le_bytes([s[24], s[25], s[26], s[27]]),
        updates: u32::from_le_bytes([s[28], s[29], s[30], s[31]]),
        image_id,
    })
}

/// Abre el disco primario sin re-escanear el bus (el scan mata el canal).
fn disk() -> Option<crate::drivers::storage::ata::AtaDrive> {
    let info = crate::drivers::storage::ata::get_cached_drive_info()?;
    Some(crate::drivers::storage::ata::AtaDrive::from_info(info))
}

fn read_sector(d: &mut crate::drivers::storage::ata::AtaDrive, lba: u64) -> Option<[u8; 512]> {
    let mut buf = [0u8; 512];
    d.read_sectors(lba, 1, &mut buf).ok()?;
    Some(buf)
}

fn write_sector(d: &mut crate::drivers::storage::ata::AtaDrive, lba: u64, data: &[u8; 512]) -> bool {
    d.write_sectors(lba, 1, data).is_ok() && d.flush().is_ok()
}

/// [2.1.1] True si el disco tiene la distribucion de portix.img y la zona del
/// registro (los ultimos SEC_CAB1 sectores) queda fuera de toda particion.
fn disk_is_portix(d: &mut crate::drivers::storage::ata::AtaDrive, cap: u64) -> bool {
    let Some(mbr) = read_sector(d, 0) else { return false; };
    if mbr[510] != 0x55 || mbr[511] != 0xAA { return false; }
    let ent = |i: usize| {
        let o = 0x1BE + i * 16;
        let ini = u32::from_le_bytes([mbr[o + 8], mbr[o + 9], mbr[o + 10], mbr[o + 11]]) as u64;
        let n = u32::from_le_bytes([mbr[o + 12], mbr[o + 13], mbr[o + 14], mbr[o + 15]]) as u64;
        (mbr[o + 4], ini, n)
    };
    let (t1, i1, _) = ent(0);
    let (t2, _, _) = ent(1);
    let (t3, _, n3) = ent(2);
    let (t4, _, _) = ent(3);
    if t1 != 0x83 || i1 != 1 || t2 != 0xEF || t3 != 0x83 || t4 != 0 || n3 == 0 {
        return false;
    }
    // Ninguna particion puede llegar a la zona del registro.
    (0..3).all(|i| { let (_, ini, n) = ent(i); ini + n <= cap - SEC_CAB1 })
}

/// Lee el registro del disco. Devuelve el registro y de donde salio.
fn read_record() -> (Record, StateSource, u64) {
    let Some(mut d) = disk() else {
        return (Record::default(), StateSource::NoDisk, 0);
    };
    let cap = { let i = d.info().clone(); i.total_sectors };
    if cap < SEC_CAB1 + 8 {
        return (Record::default(), StateSource::NoDisk, 0);
    }
    if !disk_is_portix(&mut d, cap) {
        return (Record::default(), StateSource::ForeignDisk, 0);
    }
    let base = cap - SEC_CAB1;

    // Cabecera 1 y cabecera 2 deben coincidir ambas.
    let c1 = read_sector(&mut d, base).and_then(|s| deserializar(&s));
    let c2 = read_sector(&mut d, base + 1).and_then(|s| deserializar(&s));

    match (c1, c2) {
        (Some(a), Some(b)) if a.active_slot == b.active_slot && a.attempts == b.attempts => {
            (a, StateSource::Disk, base)
        }
        (Some(a), _) => (a, StateSource::Disk, base),
        (_, Some(b)) => (b, StateSource::Disk, base),
        (None, None) => {
            // Ninguna copia valida. Puede ser un disco nuevo (todo ceros) o
            // corrupcion. Se distingue leyendo el sector tal cual.
            let raw = read_sector(&mut d, base).unwrap_or([0u8; 512]);
            let is_zero = raw.iter().all(|&b| b == 0);
            if is_zero {
                (Record::default(), StateSource::FirstBoot, base)
            } else {
                (Record::default(), StateSource::Corrupt, base)
            }
        }
    }
}

/// Escribe el registro en las dos copias. Devuelve true si AMBAS se escribieron.
fn write_record(reg: &Record, base: u64) -> bool {
    let Some(mut d) = disk() else { return false; };
    // [2.1.1] Se vuelve a comprobar aqui para que commit y conmutar_slot
    // tampoco puedan escribir en un disco ajeno.
    let cap = { let i = d.info().clone(); i.total_sectors };
    if base == 0 || cap < SEC_CAB1 + 8 || base != cap - SEC_CAB1 || !disk_is_portix(&mut d, cap) {
        return false;
    }
    let data = serializar(reg);
    let a = write_sector(&mut d, base, &data);
    let b = write_sector(&mut d, base + 1, &data);
    // El sector de datos lleva un latido distinguible, para que el anfitrion
    // pueda comprobar que se escribio algo y no solo la cabecera.
    let mut mark = [0u8; 512];
    mark[0..8].copy_from_slice(b"PORTIXAB");
    mark[8..12].copy_from_slice(&reg.attempts.to_le_bytes());
    mark[12..16].copy_from_slice(&reg.active_slot.to_le_bytes());
    write_sector(&mut d, base + 2, &mark);
    a && b
}

/// Llamada en el arranque, ANTES de montar la raiz: incrementa el contador de
/// intentos y decide si toca rollback.
pub fn init_boot() {
    let (mut reg, source, base) = read_record();
    let mut rollback = false;
    let mut reason = "";

    if source == StateSource::NoDisk || source == StateSource::ForeignDisk {
        serial::log("A/B", if source == StateSource::NoDisk {
            "[AB-SIN-DISCO] no hay disco primario; A/B no puede persistir"
        } else {
            "[AB-DISCO-AJENO] el disco primario no tiene la distribucion de Portix; A/B en memoria, nada escrito"
        });
        let mut st = AB.lock();
        st.reg = reg; st.source = source; st.lba_base = base;
        return;
    }

    if source == StateSource::Corrupt {
        // Las dos copias ilegibles: se arranca en A, se dice, y se reescribe.
        reg.active_slot = 0;
        reg.attempts = 1;
        reg.max_attempts = 3;
        serial::log("A/B", "[AB-REGISTRO-CORRUPTO] cabeceras ilegibles; arranque en Slot A");
    } else if source == StateSource::FirstBoot {
        reg.active_slot = 0;
        reg.attempts = 1;
        reg.max_attempts = 3;
        serial::log("A/B", "[AB-NUEVO] sin registro previo; creado en Slot A");
    } else {
        // Arranque normal: se cuenta el intento ANTES de montar.
        reg.attempts = reg.attempts.saturating_add(1);
        if reg.max_attempts == 0 { reg.max_attempts = 3; }
        if reg.attempts > reg.max_attempts {
            let failed = reg.active_slot;
            reg.active_slot = 1 - reg.active_slot;
            reg.attempts = 1;
            reg.rollbacks = reg.rollbacks.saturating_add(1);
            rollback = true;
            reason = if failed == 0 { "el Slot A agoto sus intentos" } else { "el Slot B agoto sus intentos" };
        }
    }

    let written = write_record(&reg, base);
    serial::log("A/B", if written { "[AB-REGISTRO] escrito en disco (2 copias + latido)" }
                        else { "[AB-ERROR] no se pudo persistir el registro" });

    if rollback {
        serial::log("A/B", "[AB-ROLLBACK] arrancando en el slot sano");
        serial::log("A/B", reason);
    }
    serial::log("A/B", if reg.active_slot == 0 { "slot activo: A" } else { "slot activo: B" });

    let mut st = AB.lock();
    st.reg = reg;
    st.source = if written { source } else { StateSource::NoDisk };
    st.rollback_this_boot = rollback;
    st.rollback_reason = reason;
    st.lba_base = base;
}

/// Marca el arranque actual como bueno: intentos a 0 y se persiste.
pub fn commit_boot() {
    let mut st = AB.lock();
    if st.source == StateSource::ForeignDisk { return; }
    if !st.reg.valid && st.source == StateSource::NoDisk { return; }
    let base = st.lba_base;
    let mut reg = st.reg;
    reg.attempts = 0;
    reg.valid = true;
    let ok = write_record(&reg, base);
    st.reg = reg;
    if ok {
        serial::log("A/B", "[AB-COMMIT] arranque consolidado");
    }
}

/// Cambia de slot a proposito (actualizacion aplicada) y persiste.
pub fn switch_slot() -> bool {
    let mut st = AB.lock();
    let base = st.lba_base;
    let mut reg = st.reg;
    reg.active_slot = 1 - reg.active_slot;
    reg.attempts = 0;
    reg.updates = reg.updates.saturating_add(1);
    let ok = write_record(&reg, base);
    if ok { st.reg = reg; }
    ok
}

pub fn active_slot() -> Slot {
    if AB.lock().reg.active_slot == 0 { Slot::A } else { Slot::B }
}

pub fn status_text() -> alloc::string::String {
    use core::fmt::Write;
    let st = AB.lock();
    let mut s = alloc::string::String::new();
    let source = match st.source {
        StateSource::Disk => "leido del disco (CRC correcto)",
        StateSource::FirstBoot => "creado en este arranque (disco nuevo)",
        StateSource::Corrupt => "CORRUPTO: ambas copias ilegibles",
        StateSource::NoDisk => "SIN DISCO: no se pudo persistir",
        StateSource::ForeignDisk => "EN MEMORIA: el disco primario no es de Portix y no se toca",
    };
    let _ = write!(s, "[A/B] origen del estado: {}\n", source);
    let _ = write!(s, "[A/B] slot activo: {}\n", if st.reg.active_slot == 0 { "A" } else { "B" });
    let _ = write!(s, "[A/B] intentos de arranque: {}/{}\n", st.reg.attempts, st.reg.max_attempts);
    let _ = write!(s, "[A/B] rollbacks automaticos: {}\n", st.reg.rollbacks);
    let _ = write!(s, "[A/B] actualizaciones aplicadas: {}\n", st.reg.updates);
    let _ = write!(s, "[A/B] LBA base del registro: {}\n", st.lba_base);
    if st.rollback_this_boot {
        let _ = write!(s, "[A/B] ESTE ARRANQUE ES UN ROLLBACK: {}\n", st.rollback_reason);
    }
    s
}
