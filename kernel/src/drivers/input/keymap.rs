// kernel/src/drivers/input/keymap.rs
//
// [T-229] Distribuciones de teclado: estadounidense (`us`), española (`es`) y latinoamericana
// (`latam`), con teclas muertas (aguda, grave, diéresis y circunfleja).
//
// Cada tecla de carácter da un punto de código Latin-1 (0..=0xFF, que es también su punto de
// código Unicode); quien lo entrega a un programa lo codifica en UTF-8. El euro (AltGr+E en `es`)
// no cabe en Latin-1 y no se da.
//
// Solo usa `core`: `scripts/test_t229_keyboard_host.py` lo compila solo en el anfitrión.
#![allow(dead_code)]
// Sin `unsafe`: que clippy avise si alguna vez entra uno sin `// SAFETY:` (T-214).
#![deny(clippy::undocumented_unsafe_blocks)]

use core::sync::atomic::{AtomicU8, Ordering};

/// Distribución de teclado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Us = 0,
    Es = 1,
    Latam = 2,
}

impl Layout {
    pub const ALL: [Layout; 3] = [Layout::Us, Layout::Es, Layout::Latam];

    /// Nombre que se escribe en `/proc/sys/portix/keyboard` y en la orden `teclado`.
    pub fn name(self) -> &'static str {
        match self {
            Layout::Us => "us",
            Layout::Es => "es",
            Layout::Latam => "latam",
        }
    }

    pub fn from_name(name: &str) -> Option<Layout> {
        Layout::ALL.iter().copied().find(|l| l.name() == name)
    }

    fn from_u8(v: u8) -> Layout {
        match v {
            1 => Layout::Es,
            2 => Layout::Latam,
            _ => Layout::Us,
        }
    }
}

/// La distribución activa, la misma para la consola y para el anillo Ring 3.
static ACTIVE: AtomicU8 = AtomicU8::new(Layout::Us as u8);

pub fn active() -> Layout {
    Layout::from_u8(ACTIVE.load(Ordering::Relaxed))
}

pub fn set_active(layout: Layout) {
    ACTIVE.store(layout as u8, Ordering::Relaxed);
}

/// Contenido de `/proc/sys/portix/keyboard`.
pub fn proc_text() -> &'static str {
    match active() {
        Layout::Us => "us\n",
        Layout::Es => "es\n",
        Layout::Latam => "latam\n",
    }
}

/// Escritura en `/proc/sys/portix/keyboard`: `us`, `es` o `latam` (con o sin salto de línea).
/// Devuelve los bytes aceptados o -EINVAL.
pub fn proc_write(data: &[u8]) -> i64 {
    let name = match core::str::from_utf8(data) {
        Ok(s) => s.trim(),
        Err(_) => return -22,
    };
    match Layout::from_name(name) {
        Some(layout) => {
            set_active(layout);
            data.len() as i64
        }
        None => -22, // -EINVAL
    }
}

/// Tecla muerta: no escribe nada; modifica la letra que viene después.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeadKey {
    Acute,
    Grave,
    Diaeresis,
    Circumflex,
}

/// Lo que da una tecla de carácter con sus modificadores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbol {
    Char(u8),
    Dead(DeadKey),
    Nothing,
}

// En las tablas, 0 es «nada», 1..=0xFF un carácter Latin-1 y desde 0x100 una tecla muerta.
const NONE: u16 = 0;
const D_ACUTE: u16 = 0x101;
const D_GRAVE: u16 = 0x102;
const D_DIAERESIS: u16 = 0x103;
const D_CIRCUMFLEX: u16 = 0x104;

/// [normal, con Mayúsculas, con AltGr] de un scancode del conjunto 1 (sin prefijo E0).
type Entry = [u16; 3];

const fn ch(normal: u8, shifted: u8) -> Entry {
    [normal as u16, shifted as u16, NONE]
}

const fn ch3(normal: u8, shifted: u8, altgr: u8) -> Entry {
    [normal as u16, shifted as u16, altgr as u16]
}

/// Distribución estadounidense; las otras dos solo cambian unas teclas.
fn us_entry(sc: u8) -> Entry {
    match sc {
        0x02 => ch(b'1', b'!'), 0x03 => ch(b'2', b'@'), 0x04 => ch(b'3', b'#'),
        0x05 => ch(b'4', b'$'), 0x06 => ch(b'5', b'%'), 0x07 => ch(b'6', b'^'),
        0x08 => ch(b'7', b'&'), 0x09 => ch(b'8', b'*'), 0x0A => ch(b'9', b'('),
        0x0B => ch(b'0', b')'), 0x0C => ch(b'-', b'_'), 0x0D => ch(b'=', b'+'),
        0x10 => ch(b'q', b'Q'), 0x11 => ch(b'w', b'W'), 0x12 => ch(b'e', b'E'),
        0x13 => ch(b'r', b'R'), 0x14 => ch(b't', b'T'), 0x15 => ch(b'y', b'Y'),
        0x16 => ch(b'u', b'U'), 0x17 => ch(b'i', b'I'), 0x18 => ch(b'o', b'O'),
        0x19 => ch(b'p', b'P'), 0x1A => ch(b'[', b'{'), 0x1B => ch(b']', b'}'),
        0x1E => ch(b'a', b'A'), 0x1F => ch(b's', b'S'), 0x20 => ch(b'd', b'D'),
        0x21 => ch(b'f', b'F'), 0x22 => ch(b'g', b'G'), 0x23 => ch(b'h', b'H'),
        0x24 => ch(b'j', b'J'), 0x25 => ch(b'k', b'K'), 0x26 => ch(b'l', b'L'),
        0x27 => ch(b';', b':'), 0x28 => ch(b'\'', b'"'), 0x29 => ch(b'`', b'~'),
        0x2B => ch(b'\\', b'|'),
        0x2C => ch(b'z', b'Z'), 0x2D => ch(b'x', b'X'), 0x2E => ch(b'c', b'C'),
        0x2F => ch(b'v', b'V'), 0x30 => ch(b'b', b'B'), 0x31 => ch(b'n', b'N'),
        0x32 => ch(b'm', b'M'), 0x33 => ch(b',', b'<'), 0x34 => ch(b'.', b'>'),
        0x35 => ch(b'/', b'?'), 0x39 => ch(b' ', b' '),
        // La tecla de más de los teclados ISO (entre Mayúsculas y la Z).
        0x56 => ch(b'<', b'>'),
        _ => [NONE; 3],
    }
}

/// Española (ISO, como `es` de Linux).
fn es_entry(sc: u8) -> Entry {
    match sc {
        0x29 => ch3(0xBA, 0xAA, b'\\'),           // º ª
        0x02 => ch3(b'1', b'!', b'|'),
        0x03 => ch3(b'2', b'"', b'@'),
        0x04 => ch3(b'3', 0xB7, b'#'),            // ·
        0x05 => ch3(b'4', b'$', b'~'),
        0x07 => ch3(b'6', b'&', 0xAC),            // ¬
        0x08 => ch(b'7', b'/'),
        0x09 => ch(b'8', b'('),
        0x0A => ch(b'9', b')'),
        0x0B => ch(b'0', b'='),
        0x0C => ch(b'\'', b'?'),
        0x0D => ch(0xA1, 0xBF),                   // ¡ ¿
        0x1A => [D_GRAVE, D_CIRCUMFLEX, b'[' as u16],
        0x1B => ch3(b'+', b'*', b']'),
        0x27 => ch(0xF1, 0xD1),                   // ñ Ñ
        0x28 => [D_ACUTE, D_DIAERESIS, b'{' as u16],
        0x2B => ch3(0xE7, 0xC7, b'}'),            // ç Ç
        0x33 => ch(b',', b';'),
        0x34 => ch(b'.', b':'),
        0x35 => ch(b'-', b'_'),
        _ => us_entry(sc),
    }
}

/// Latinoamericana (ISO, como `latam` de Linux).
fn latam_entry(sc: u8) -> Entry {
    match sc {
        0x29 => ch3(b'|', 0xB0, 0xAC),            // ° ¬
        0x03 => ch(b'2', b'"'),
        0x07 => ch(b'6', b'&'),
        0x08 => ch(b'7', b'/'),
        0x09 => ch(b'8', b'('),
        0x0A => ch(b'9', b')'),
        0x0B => ch(b'0', b'='),
        0x0C => ch3(b'\'', b'?', b'\\'),
        0x0D => ch(0xBF, 0xA1),                   // ¿ ¡
        0x10 => ch3(b'q', b'Q', b'@'),
        0x1A => [D_ACUTE, D_DIAERESIS, NONE],
        0x1B => ch3(b'+', b'*', b'~'),
        0x27 => ch(0xF1, 0xD1),                   // ñ Ñ
        0x28 => [b'{' as u16, b'[' as u16, D_CIRCUMFLEX],
        0x2B => [b'}' as u16, b']' as u16, D_GRAVE],
        0x33 => ch(b',', b';'),
        0x34 => ch(b'.', b':'),
        0x35 => ch(b'-', b'_'),
        _ => us_entry(sc),
    }
}

fn entry(layout: Layout, sc: u8) -> Entry {
    match layout {
        Layout::Us => us_entry(sc),
        Layout::Es => es_entry(sc),
        Layout::Latam => latam_entry(sc),
    }
}

/// Letra Latin-1 con mayúscula y minúscula (las de Bloq Mayús).
fn is_letter(c: u8) -> bool {
    c.is_ascii_alphabetic() || (c >= 0xC0 && c != 0xD7 && c != 0xF7 && c != 0xDF)
}

fn decode(v: u16) -> Symbol {
    match v {
        NONE => Symbol::Nothing,
        D_ACUTE => Symbol::Dead(DeadKey::Acute),
        D_GRAVE => Symbol::Dead(DeadKey::Grave),
        D_DIAERESIS => Symbol::Dead(DeadKey::Diaeresis),
        D_CIRCUMFLEX => Symbol::Dead(DeadKey::Circumflex),
        c => Symbol::Char(c as u8),
    }
}

/// Carácter de la tecla sin modificadores (`Nothing` si no es una tecla de carácter).
pub fn base_symbol(layout: Layout, sc: u8) -> Symbol {
    decode(entry(layout, sc)[0])
}

/// Lo que da el scancode `sc` (conjunto 1, sin E0). Bloq Mayús solo afecta a las letras; AltGr
/// sin nada propio en esa tecla da lo mismo que sin AltGr.
pub fn symbol(layout: Layout, sc: u8, shift: bool, caps: bool, altgr: bool) -> Symbol {
    let e = entry(layout, sc);
    if e[0] == NONE {
        return Symbol::Nothing;
    }
    if altgr && e[2] != NONE {
        return decode(e[2]);
    }
    let letter = e[0] < 0x100 && is_letter(e[0] as u8);
    let upper = if letter { shift ^ caps } else { shift };
    decode(if upper { e[1] } else { e[0] })
}

/// El acento solo: tecla muerta seguida de espacio o de otra que no se compone.
pub fn dead_alone(dead: DeadKey) -> u8 {
    match dead {
        DeadKey::Acute => 0xB4,      // ´
        DeadKey::Grave => b'`',
        DeadKey::Diaeresis => 0xA8,  // ¨
        DeadKey::Circumflex => b'^',
    }
}

/// Letra acentuada de Latin-1, o `None` si esa combinación no existe.
pub fn compose(dead: DeadKey, c: u8) -> Option<u8> {
    // Vocales base y, por columna, aguda, grave, diéresis y circunfleja.
    const TABLE: [(u8, [u8; 4]); 12] = [
        (b'a', [0xE1, 0xE0, 0xE4, 0xE2]),
        (b'e', [0xE9, 0xE8, 0xEB, 0xEA]),
        (b'i', [0xED, 0xEC, 0xEF, 0xEE]),
        (b'o', [0xF3, 0xF2, 0xF6, 0xF4]),
        (b'u', [0xFA, 0xF9, 0xFC, 0xFB]),
        (b'y', [0xFD, 0, 0xFF, 0]),
        (b'A', [0xC1, 0xC0, 0xC4, 0xC2]),
        (b'E', [0xC9, 0xC8, 0xCB, 0xCA]),
        (b'I', [0xCD, 0xCC, 0xCF, 0xCE]),
        (b'O', [0xD3, 0xD2, 0xD6, 0xD4]),
        (b'U', [0xDA, 0xD9, 0xDC, 0xDB]),
        (b'Y', [0xDD, 0, 0, 0]),
    ];
    let column = match dead {
        DeadKey::Acute => 0,
        DeadKey::Grave => 1,
        DeadKey::Diaeresis => 2,
        DeadKey::Circumflex => 3,
    };
    TABLE.iter().find(|(base, _)| *base == c).map(|(_, out)| out[column]).filter(|&x| x != 0)
}

/// Bytes UTF-8 de un punto de código Latin-1: 1 o 2.
pub fn utf8(c: u8) -> ([u8; 2], usize) {
    if c < 0x80 {
        ([c, 0], 1)
    } else {
        ([0xC0 | (c >> 6), 0x80 | (c & 0x3F)], 2)
    }
}
