//! [T-002] Lector de archivos tar (POSIX ustar + extensiones PAX/GNU que usa
//! `abuild`): devuelve las entradas en orden con su contenido. Las cabeceras
//! PAX (`x`, `g`) sólo se leen para obtener `path`/`linkpath` largos; el resto
//! de sus claves (p. ej. `APK-TOOLS.checksum.SHA1`) se ignoran.

use alloc::string::String;
use alloc::vec::Vec;

/// Entrada completa en memoria (resultado de `entries()`). Los consumidores
/// actuales (`apk.rs`, `deb.rs`) sólo usan `name` y `data`; tipo/modo/enlace
/// se conservan porque forman parte del formato y los usan los controles.
#[allow(dead_code)]
pub struct Entry<'a> {
    pub name: String,
    pub kind: u8,      // b'0'/0 regular, b'5' dir, b'2' symlink, b'1' hardlink
    pub mode: u32,
    pub link: String,
    pub data: &'a [u8],
}

fn octal(field: &[u8]) -> u64 {
    let mut v = 0u64;
    for &c in field { if c >= b'0' && c <= b'7' { v = v * 8 + (c - b'0') as u64; } else if c == 0 || c == b' ' { if v != 0 { break; } } else { break; } }
    v
}

fn text(field: &[u8]) -> String {
    let end = field.iter().position(|&c| c == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// Claves `path`/`linkpath` de un registro PAX.
fn pax(data: &[u8]) -> (Option<String>, Option<String>) {
    let mut path = None; let mut link = None;
    let mut p = 0;
    while p < data.len() {
        let mut q = p; let mut len = 0usize;
        while q < data.len() && data[q] != b' ' { if data[q] < b'0' || data[q] > b'9' { return (path, link); } len = len * 10 + (data[q] - b'0') as usize; q += 1; }
        if len == 0 || p + len > data.len() { break; }
        let reg = &data[q + 1..p + len];
        let end = if reg.last() == Some(&b'\n') { reg.len() - 1 } else { reg.len() };
        if let Some(eq) = reg[..end].iter().position(|&c| c == b'=') {
            let (k, v) = (&reg[..eq], &reg[eq + 1..end]);
            if k == b"path" { path = Some(String::from_utf8_lossy(v).into_owned()); }
            if k == b"linkpath" { link = Some(String::from_utf8_lossy(v).into_owned()); }
        }
        p += len;
    }
    (path, link)
}

pub fn entries(d: &[u8]) -> Result<Vec<Entry<'_>>, &'static str> {
    let mut out = Vec::new();
    let mut p = 0usize;
    let mut pax_path: Option<String> = None;
    let mut pax_link: Option<String> = None;
    let mut gnu_long: Option<String> = None;
    while p + 512 <= d.len() {
        let h = &d[p..p + 512];
        if h.iter().all(|&c| c == 0) { break; } // bloque de fin
        let stated_sum = octal(&h[148..156]);
        let mut sum = 0u64;
        for (i, &c) in h.iter().enumerate() { sum += if (148..156).contains(&i) { 32 } else { c as u64 }; }
        if sum != stated_sum { return Err("suma de control de cabecera tar invalida"); }
        let tam = octal(&h[124..136]) as usize;
        let kind = h[156];
        let blocks = (tam + 511) / 512;
        if p + 512 + tam > d.len() { return Err("entrada tar truncada"); }
        let data = &d[p + 512..p + 512 + tam];
        match kind {
            b'x' => { let (a, b) = pax(data); pax_path = a; pax_link = b; }
            b'g' => {}
            b'L' => { gnu_long = Some(text(data)); }
            b'K' => { pax_link = Some(text(data)); }
            _ => {
                let mut name = text(&h[0..100]);
                if &h[257..262] == b"ustar" { let pre = text(&h[345..500]); if !pre.is_empty() { name = alloc::format!("{}/{}", pre, name); } }
                if let Some(n) = pax_path.take() { name = n; }
                if let Some(n) = gnu_long.take() { name = n; }
                let mut link = text(&h[157..257]);
                if let Some(l) = pax_link.take() { link = l; }
                out.push(Entry { name, kind, mode: octal(&h[100..108]) as u32, link, data });
            }
        }
        p += 512 + blocks * 512;
    }
    Ok(out)
}

// ─────────────────────────────────────────────────────────────────────────────
// [T-003] Lector tar EN FLUJO: se le entregan trozos arbitrarios (los que
// produce el inflador) y va llamando al manejador por entrada, sin tener el
// tar entero en memoria. Los registros PAX/GNU largos (pequeños) se retienen.
// ─────────────────────────────────────────────────────────────────────────────

/// Cabecera de una entrada en flujo (`TarStream`). `tam` no lo usa ningún
/// manejador actual (el tamaño se gestiona internamente), pero se mantiene
/// como parte del contrato y para las pruebas.
#[allow(dead_code)]
pub struct Header { pub name: String, pub kind: u8, pub mode: u32, pub link: String, pub tam: u64 }

pub trait Handler {
    /// Nueva entrada. Devuelve `true` si quiere recibir sus datos.
    fn entry(&mut self, c: &Header) -> Result<bool, &'static str>;
    fn data(&mut self, d: &[u8]) -> Result<(), &'static str>;
    fn end_entry(&mut self, c: &Header) -> Result<(), &'static str>;
}

pub struct TarStream<'m> {
    m: &'m mut dyn Handler,
    cab: Vec<u8>,            // cabecera parcial (hasta 512)
    actual: Option<(Header, bool)>,
    remaining: u64,           // bytes de datos pendientes de la entrada actual
    padding: usize,          // bytes de relleno a 512 pendientes
    meta: Vec<u8>,           // acumulador de PAX 'x' / GNU 'L' / 'K'
    meta_kind: u8,
    pax_path: Option<String>, pax_link: Option<String>, gnu_long: Option<String>,
    zeros: u32,
    pub entries: usize,
}

impl<'m> TarStream<'m> {
    pub fn new(m: &'m mut dyn Handler) -> Self {
        TarStream { m, cab: Vec::with_capacity(512), actual: None, remaining: 0, padding: 0, meta: Vec::new(), meta_kind: 0,
                   pax_path: None, pax_link: None, gnu_long: None, zeros: 0, entries: 0 }
    }

    fn open(&mut self) -> Result<(), &'static str> {
        let h: Vec<u8> = core::mem::take(&mut self.cab);
        if h.iter().all(|&c| c == 0) { self.zeros += 1; return Ok(()); }
        let stated_sum = octal(&h[148..156]);
        let mut sum = 0u64;
        for (i, &c) in h.iter().enumerate() { sum += if (148..156).contains(&i) { 32 } else { c as u64 }; }
        if sum != stated_sum { return Err("suma de control de cabecera tar invalida"); }
        let tam = octal(&h[124..136]);
        let kind = h[156];
        self.remaining = tam;
        self.padding = ((512 - (tam % 512)) % 512) as usize;
        match kind {
            b'x' | b'g' | b'L' | b'K' => { self.meta.clear(); self.meta_kind = kind; self.actual = None; }
            _ => {
                let mut name = text(&h[0..100]);
                if &h[257..262] == b"ustar" { let pre = text(&h[345..500]); if !pre.is_empty() { name = alloc::format!("{}/{}", pre, name); } }
                if let Some(n) = self.pax_path.take() { name = n; }
                if let Some(n) = self.gnu_long.take() { name = n; }
                let mut link = text(&h[157..257]);
                if let Some(l) = self.pax_link.take() { link = l; }
                let c = Header { name, kind, mode: octal(&h[100..108]) as u32, link, tam };
                let wants = self.m.entry(&c)?;
                self.entries += 1;
                if tam == 0 { self.m.end_entry(&c)?; self.actual = None; } else { self.actual = Some((c, wants)); }
            }
        }
        Ok(())
    }

    fn close_meta(&mut self) {
        match self.meta_kind {
            b'x' => { let (a, b) = pax(&self.meta); if a.is_some() { self.pax_path = a; } if b.is_some() { self.pax_link = b; } }
            b'L' => { self.gnu_long = Some(text(&self.meta)); }
            b'K' => { self.pax_link = Some(text(&self.meta)); }
            _ => {}
        }
        self.meta_kind = 0; self.meta.clear();
    }

    pub fn feed(&mut self, mut d: &[u8]) -> Result<(), &'static str> {
        while !d.is_empty() {
            if self.remaining > 0 {
                let n = (self.remaining as usize).min(d.len());
                if self.meta_kind != 0 { if self.meta.len() + n <= 1 << 20 { self.meta.extend_from_slice(&d[..n]); } }
                else if let Some((_, true)) = &self.actual { self.m.data(&d[..n])?; }
                self.remaining -= n as u64; d = &d[n..];
                if self.remaining == 0 {
                    if self.meta_kind != 0 { self.close_meta(); }
                    else if let Some((c, _)) = self.actual.take() { self.m.end_entry(&c)?; }
                }
                continue;
            }
            if self.padding > 0 { let n = self.padding.min(d.len()); self.padding -= n; d = &d[n..]; continue; }
            let missing = 512 - self.cab.len();
            let n = missing.min(d.len());
            self.cab.extend_from_slice(&d[..n]); d = &d[n..];
            if self.cab.len() == 512 { self.open()?; }
        }
        Ok(())
    }

    pub fn finish(&mut self) -> Result<(), &'static str> {
        if self.remaining > 0 || self.actual.is_some() { return Err("tar truncado a mitad de una entrada"); }
        if !self.cab.is_empty() && !self.cab.iter().all(|&c| c == 0) { return Err("tar truncado en una cabecera"); }
        Ok(())
    }
}
