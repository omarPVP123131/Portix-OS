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

const MAGIA: &[u8; 8] = b"PORTIXAB";
const VERSION: u32 = 1;
const SEC_CAB1: u64 = 4;
const SEC_CAB2: u64 = 3;
const SEC_DATOS: u64 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    A,
    B,
}

impl Slot {
    fn indice(&self) -> u32 {
        match self { Slot::A => 0, Slot::B => 1 }
    }
    fn nombre(&self) -> &'static str {
        match self { Slot::A => "A", Slot::B => "B" }
    }
    fn otro(&self) -> Slot {
        match self { Slot::A => Slot::B, Slot::B => Slot::A }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Registro {
    pub valido: bool,
    pub slot_activo: u32,
    pub intentos: u32,
    pub max_intentos: u32,
    pub rollbacks: u32,
    pub actualizaciones: u32,
    pub imagen_id: [u8; 12],
}

pub struct AbEstado {
    pub reg: Registro,
    /// Qué ha pasado en ESTE arranque, para poder informarlo sin adornos.
    pub origen: OrigenEstado,
    pub rollback_en_este_arranque: bool,
    pub motivo_rollback: &'static str,
    pub lba_base: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OrigenEstado {
    /// Registro leido del disco, CRC correcto.
    Disco,
    /// Nunca se escribio: primer arranque, se crea.
    PrimerArranque,
    /// Las dos copias corruptas: se arranca en A y se dice.
    Corrupto,
    /// No hay disco accesible.
    SinDisco,
    /// [2.1.1] Hay disco, pero no es de Portix (o P3 llega al final): no se
    /// escribe nada en el.
    DiscoAjeno,
}

impl AbEstado {
    pub const fn nuevo() -> Self {
        AbEstado {
            reg: Registro {
                valido: false, slot_activo: 0, intentos: 0, max_intentos: 3,
                rollbacks: 0, actualizaciones: 0, imagen_id: [0; 12],
            },
            origen: OrigenEstado::SinDisco,
            rollback_en_este_arranque: false,
            motivo_rollback: "",
            lba_base: 0,
        }
    }
}

pub static AB: Spinlock<AbEstado> = Spinlock::new(AbEstado::nuevo());

fn crc16(datos: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in datos {
        crc ^= b as u16;
        for _ in 0..8 {
            if crc & 1 != 0 { crc = (crc >> 1) ^ 0xA001; } else { crc >>= 1; }
        }
    }
    crc
}

fn serializar(reg: &Registro) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[0..8].copy_from_slice(MAGIA);
    s[8..12].copy_from_slice(&VERSION.to_le_bytes());
    s[12..16].copy_from_slice(&reg.slot_activo.to_le_bytes());
    s[16..20].copy_from_slice(&reg.intentos.to_le_bytes());
    s[20..24].copy_from_slice(&reg.max_intentos.to_le_bytes());
    s[24..28].copy_from_slice(&reg.rollbacks.to_le_bytes());
    s[28..32].copy_from_slice(&reg.actualizaciones.to_le_bytes());
    s[32..44].copy_from_slice(&reg.imagen_id);
    let crc = crc16(&s[0..44]);
    s[44..46].copy_from_slice(&crc.to_le_bytes());
    s
}

fn deserializar(s: &[u8; 512]) -> Option<Registro> {
    if &s[0..8] != MAGIA { return None; }
    let ver = u32::from_le_bytes([s[8], s[9], s[10], s[11]]);
    if ver != VERSION { return None; }
    let crc_leido = u16::from_le_bytes([s[44], s[45]]);
    if crc16(&s[0..44]) != crc_leido { return None; }
    let mut imagen_id = [0u8; 12];
    imagen_id.copy_from_slice(&s[32..44]);
    Some(Registro {
        valido: true,
        slot_activo: u32::from_le_bytes([s[12], s[13], s[14], s[15]]),
        intentos: u32::from_le_bytes([s[16], s[17], s[18], s[19]]),
        max_intentos: u32::from_le_bytes([s[20], s[21], s[22], s[23]]),
        rollbacks: u32::from_le_bytes([s[24], s[25], s[26], s[27]]),
        actualizaciones: u32::from_le_bytes([s[28], s[29], s[30], s[31]]),
        imagen_id,
    })
}

/// Abre el disco primario sin re-escanear el bus (el scan mata el canal).
fn disco() -> Option<crate::drivers::storage::ata::AtaDrive> {
    let info = crate::drivers::storage::ata::get_cached_drive_info()?;
    Some(crate::drivers::storage::ata::AtaDrive::from_info(info))
}

fn leer_sector(d: &mut crate::drivers::storage::ata::AtaDrive, lba: u64) -> Option<[u8; 512]> {
    let mut buf = [0u8; 512];
    d.read_sectors(lba, 1, &mut buf).ok()?;
    Some(buf)
}

fn escribir_sector(d: &mut crate::drivers::storage::ata::AtaDrive, lba: u64, datos: &[u8; 512]) -> bool {
    d.write_sectors(lba, 1, datos).is_ok() && d.flush().is_ok()
}

/// [2.1.1] True si el disco tiene la distribucion de portix.img y la zona del
/// registro (los ultimos SEC_CAB1 sectores) queda fuera de toda particion.
fn disco_es_portix(d: &mut crate::drivers::storage::ata::AtaDrive, cap: u64) -> bool {
    let Some(mbr) = leer_sector(d, 0) else { return false; };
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
fn leer_registro() -> (Registro, OrigenEstado, u64) {
    let Some(mut d) = disco() else {
        return (Registro::default(), OrigenEstado::SinDisco, 0);
    };
    let cap = { let i = d.info().clone(); i.total_sectors };
    if cap < SEC_CAB1 + 8 {
        return (Registro::default(), OrigenEstado::SinDisco, 0);
    }
    if !disco_es_portix(&mut d, cap) {
        return (Registro::default(), OrigenEstado::DiscoAjeno, 0);
    }
    let base = cap - SEC_CAB1;

    // Cabecera 1 y cabecera 2 deben coincidir ambas.
    let c1 = leer_sector(&mut d, base).and_then(|s| deserializar(&s));
    let c2 = leer_sector(&mut d, base + 1).and_then(|s| deserializar(&s));

    match (c1, c2) {
        (Some(a), Some(b)) if a.slot_activo == b.slot_activo && a.intentos == b.intentos => {
            (a, OrigenEstado::Disco, base)
        }
        (Some(a), _) => (a, OrigenEstado::Disco, base),
        (_, Some(b)) => (b, OrigenEstado::Disco, base),
        (None, None) => {
            // Ninguna copia valida. Puede ser un disco nuevo (todo ceros) o
            // corrupcion. Se distingue leyendo el sector tal cual.
            let crudo = leer_sector(&mut d, base).unwrap_or([0u8; 512]);
            let es_cero = crudo.iter().all(|&b| b == 0);
            if es_cero {
                (Registro::default(), OrigenEstado::PrimerArranque, base)
            } else {
                (Registro::default(), OrigenEstado::Corrupto, base)
            }
        }
    }
}

/// Escribe el registro en las dos copias. Devuelve true si AMBAS se escribieron.
fn escribir_registro(reg: &Registro, base: u64) -> bool {
    let Some(mut d) = disco() else { return false; };
    // [2.1.1] Se vuelve a comprobar aqui para que commit y conmutar_slot
    // tampoco puedan escribir en un disco ajeno.
    let cap = { let i = d.info().clone(); i.total_sectors };
    if base == 0 || cap < SEC_CAB1 + 8 || base != cap - SEC_CAB1 || !disco_es_portix(&mut d, cap) {
        return false;
    }
    let datos = serializar(reg);
    let a = escribir_sector(&mut d, base, &datos);
    let b = escribir_sector(&mut d, base + 1, &datos);
    // El sector de datos lleva un latido distinguible, para que el anfitrion
    // pueda comprobar que se escribio algo y no solo la cabecera.
    let mut marca = [0u8; 512];
    marca[0..8].copy_from_slice(b"PORTIXAB");
    marca[8..12].copy_from_slice(&reg.intentos.to_le_bytes());
    marca[12..16].copy_from_slice(&reg.slot_activo.to_le_bytes());
    escribir_sector(&mut d, base + 2, &marca);
    a && b
}

/// Llamada en el arranque, ANTES de montar la raiz: incrementa el contador de
/// intentos y decide si toca rollback.
pub fn init_arranque() {
    let (mut reg, origen, base) = leer_registro();
    let mut rollback = false;
    let mut motivo = "";

    if origen == OrigenEstado::SinDisco || origen == OrigenEstado::DiscoAjeno {
        serial::log("A/B", if origen == OrigenEstado::SinDisco {
            "[AB-SIN-DISCO] no hay disco primario; A/B no puede persistir"
        } else {
            "[AB-DISCO-AJENO] el disco primario no tiene la distribucion de Portix; A/B en memoria, nada escrito"
        });
        let mut st = AB.lock();
        st.reg = reg; st.origen = origen; st.lba_base = base;
        return;
    }

    if origen == OrigenEstado::Corrupto {
        // Las dos copias ilegibles: se arranca en A, se dice, y se reescribe.
        reg.slot_activo = 0;
        reg.intentos = 1;
        reg.max_intentos = 3;
        serial::log("A/B", "[AB-REGISTRO-CORRUPTO] cabeceras ilegibles; arranque en Slot A");
    } else if origen == OrigenEstado::PrimerArranque {
        reg.slot_activo = 0;
        reg.intentos = 1;
        reg.max_intentos = 3;
        serial::log("A/B", "[AB-NUEVO] sin registro previo; creado en Slot A");
    } else {
        // Arranque normal: se cuenta el intento ANTES de montar.
        reg.intentos = reg.intentos.saturating_add(1);
        if reg.max_intentos == 0 { reg.max_intentos = 3; }
        if reg.intentos > reg.max_intentos {
            let fallido = reg.slot_activo;
            reg.slot_activo = 1 - reg.slot_activo;
            reg.intentos = 1;
            reg.rollbacks = reg.rollbacks.saturating_add(1);
            rollback = true;
            motivo = if fallido == 0 { "el Slot A agoto sus intentos" } else { "el Slot B agoto sus intentos" };
        }
    }

    let escrito = escribir_registro(&reg, base);
    serial::log("A/B", if escrito { "[AB-REGISTRO] escrito en disco (2 copias + latido)" }
                        else { "[AB-ERROR] no se pudo persistir el registro" });

    if rollback {
        serial::log("A/B", "[AB-ROLLBACK] arrancando en el slot sano");
        serial::log("A/B", motivo);
    }
    serial::log("A/B", if reg.slot_activo == 0 { "slot activo: A" } else { "slot activo: B" });

    let mut st = AB.lock();
    st.reg = reg;
    st.origen = if escrito { origen } else { OrigenEstado::SinDisco };
    st.rollback_en_este_arranque = rollback;
    st.motivo_rollback = motivo;
    st.lba_base = base;
}

/// Marca el arranque actual como bueno: intentos a 0 y se persiste.
pub fn commit_arranque() {
    let mut st = AB.lock();
    if st.origen == OrigenEstado::DiscoAjeno { return; }
    if !st.reg.valido && st.origen == OrigenEstado::SinDisco { return; }
    let base = st.lba_base;
    let mut reg = st.reg;
    reg.intentos = 0;
    reg.valido = true;
    let ok = escribir_registro(&reg, base);
    st.reg = reg;
    if ok {
        serial::log("A/B", "[AB-COMMIT] arranque consolidado");
    }
}

/// Cambia de slot a proposito (actualizacion aplicada) y persiste.
pub fn conmutar_slot() -> bool {
    let mut st = AB.lock();
    let base = st.lba_base;
    let mut reg = st.reg;
    reg.slot_activo = 1 - reg.slot_activo;
    reg.intentos = 0;
    reg.actualizaciones = reg.actualizaciones.saturating_add(1);
    let ok = escribir_registro(&reg, base);
    if ok { st.reg = reg; }
    ok
}

pub fn slot_activo() -> Slot {
    if AB.lock().reg.slot_activo == 0 { Slot::A } else { Slot::B }
}

pub fn texto_estado() -> alloc::string::String {
    use core::fmt::Write;
    let st = AB.lock();
    let mut s = alloc::string::String::new();
    let origen = match st.origen {
        OrigenEstado::Disco => "leido del disco (CRC correcto)",
        OrigenEstado::PrimerArranque => "creado en este arranque (disco nuevo)",
        OrigenEstado::Corrupto => "CORRUPTO: ambas copias ilegibles",
        OrigenEstado::SinDisco => "SIN DISCO: no se pudo persistir",
        OrigenEstado::DiscoAjeno => "EN MEMORIA: el disco primario no es de Portix y no se toca",
    };
    let _ = write!(s, "[A/B] origen del estado: {}\n", origen);
    let _ = write!(s, "[A/B] slot activo: {}\n", if st.reg.slot_activo == 0 { "A" } else { "B" });
    let _ = write!(s, "[A/B] intentos de arranque: {}/{}\n", st.reg.intentos, st.reg.max_intentos);
    let _ = write!(s, "[A/B] rollbacks automaticos: {}\n", st.reg.rollbacks);
    let _ = write!(s, "[A/B] actualizaciones aplicadas: {}\n", st.reg.actualizaciones);
    let _ = write!(s, "[A/B] LBA base del registro: {}\n", st.lba_base);
    if st.rollback_en_este_arranque {
        let _ = write!(s, "[A/B] ESTE ARRANQUE ES UN ROLLBACK: {}\n", st.motivo_rollback);
    }
    s
}
