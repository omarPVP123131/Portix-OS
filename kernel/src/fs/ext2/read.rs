//! Lectura de ficheros de ext2 con la caché de indirectos y el reparto de `/proc/perfil_disco`.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

/// [2.2.0] Bloques enteros que `leer` traduce y copia de la caché de una vez.
const LOTE_COPIA: usize = 16;

/// [2.2.0] Lo que `mapear_cacheado` recuerda durante una lectura: el último
/// bloque indirecto hoja (entero) y, de los saltos intermedios (indirecto
/// doble y triple), el último puntero leído en cada nivel (bloque, índice, valor).
#[derive(Default)]
pub(super) struct CacheInd {
    pub(super) hoja: u32,
    pub(super) datos: Vec<u8>,
    pub(super) medio: [(u32, u32, u32); 2],
}

// [2.2.0] Cuerpo de `leer`, con el reparto de /proc/perfil_disco.
impl Ext2 {
    /// Copia a `dst` los bloques físicos `fis` (enteros y seguidos en `dst`)
    /// que estén en la caché, hasta el primero que falte o que esté sucio en el
    /// lote (ese se lee por `leer_bloque`). Devuelve cuántos copió. Un cerrojo
    /// del lote y uno de la caché para todos, no dos por bloque.
    fn copiar_de_cache(&self, fis: &[u32], dst: &mut [u8]) -> usize {
        let bs = self.bs as usize;
        let mut lim = fis.len();
        if let Some(m) = self.lote.lock().as_ref() {
            if !m.is_empty() {
                if let Some(i) = fis.iter().position(|b| m.contains_key(b)) { lim = i; }
            }
        }
        let mut c = self.cache.lock();
        let mut i = 0usize;
        while i < lim {
            let b = fis[i];
            if b >= self.bloques_total { break; }
            let Some(r) = c.hallar(b) else { break };
            dst[i * bs..(i + 1) * bs].copy_from_slice(c.ranura(r, bs));
            c.tocar(r);
            c.aciertos += 1;
            i += 1;
        }
        i
    }

    pub(super) fn leer_medido(&self, ruta: &str, desplazamiento: u64, buf: &mut [u8]) -> Resultado<usize> {
        let tr = p_tsc();
        let (_num, ino) = self.resolver_lectura(ruta)?;
        p_sumar(&perfil::CICLOS_LEER_RESOLVER, p_tsc().wrapping_sub(tr));
        if ino.es_dir() { return Err(errno::EISDIR); }
        let tam = ino.tamano();
        if desplazamiento >= tam { return Ok(0); }
        let total = ((tam - desplazamiento) as usize).min(buf.len());
        let mut hecho = 0usize;
        let mut bloque: Vec<u8> = Vec::new();
        let mut tramo: Vec<u8> = Vec::new();
        let mut cache_ind = CacheInd::default();
        let ult_lb = ((tam - 1) / self.bs as u64).min(u32::MAX as u64) as u32;
        while hecho < total {
            let pos = desplazamiento + hecho as u64;
            let lb = (pos / self.bs as u64) as u32;
            let o = (pos % self.bs as u64) as usize;
            let n = (self.bs as usize - o).min(total - hecho);
            // [2.2.0] Bloques enteros: se traducen hasta LOTE_COPIA seguidos y se
            // copian de la caché al destino con un solo paso por sus cerrojos.
            // El primero que falte (o un agujero) sigue por el camino de siempre,
            // que lo lee del disco con su lectura adelantada.
            if o == 0 && n == self.bs as usize {
                let bs = self.bs as usize;
                let mut fis = [0u32; LOTE_COPIA];
                let mut k = 0usize;
                let tm = p_tsc();
                while k < LOTE_COPIA && hecho + (k + 1) * bs <= total {
                    match self.mapear_cacheado(&ino, lb + k as u32, &mut cache_ind) {
                        Ok(b) if b != 0 => { fis[k] = b; k += 1; }
                        Ok(_) => break,
                        Err(e) => { if k == 0 { return Err(e); } break; }
                    }
                }
                p_sumar(&perfil::CICLOS_LEER_MAPEAR, p_tsc().wrapping_sub(tm));
                if k > 0 {
                    let tb = p_tsc();
                    let copiados = self.copiar_de_cache(&fis[..k], &mut buf[hecho..hecho + k * bs]);
                    p_sumar(&perfil::CICLOS_LEER_BLOQUES, p_tsc().wrapping_sub(tb));
                    if copiados > 0 {
                        p_sumar(&perfil::LECT_BLOQUES_DIRECTOS, copiados as u64);
                        hecho += copiados * bs;
                        continue;
                    }
                }
            }
            let tm = p_tsc();
            let b = self.mapear_cacheado(&ino, lb, &mut cache_ind)?;
            p_sumar(&perfil::CICLOS_LEER_MAPEAR, p_tsc().wrapping_sub(tm));
            if b == 0 {
                for x in buf[hecho..hecho + n].iter_mut() { *x = 0; }
                hecho += n;
                continue;
            }
            let tt = p_tsc();
            self.leer_tramo(&ino, lb, b, ult_lb, &mut cache_ind, &mut tramo);
            let tb = p_tsc();
            p_sumar(&perfil::CICLOS_LEER_TRAMO, tb.wrapping_sub(tt));
            if o == 0 && n == self.bs as usize {
                // bloque completo: directamente al destino, sin copia intermedia
                self.leer_bloque(b, &mut buf[hecho..hecho + n])?;
            } else {
                if bloque.is_empty() { bloque = alloc::vec![0u8; self.bs as usize]; }
                self.leer_bloque(b, &mut bloque)?;
                buf[hecho..hecho + n].copy_from_slice(&bloque[o..o + n]);
            }
            p_sumar(&perfil::CICLOS_LEER_BLOQUES, p_tsc().wrapping_sub(tb));
            hecho += n;
        }
        Ok(hecho)
    }
}
