//! Lectura de ficheros de ext2 con la caché de indirectos y el reparto de `/proc/disk_profile`.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

/// [2.2.0] Bloques enteros que `leer` traduce y copia de la caché de una vez.
const COPY_BATCH: usize = 16;

/// [2.2.0] Lo que `map_block_cached` recuerda durante una lectura: el último
/// bloque indirecto hoja (entero) y, de los saltos intermedios (indirecto
/// doble y triple), el último puntero leído en cada nivel (bloque, índice, valor).
#[derive(Default)]
pub(super) struct CacheInd {
    pub(super) leaf: u32,
    pub(super) data: Vec<u8>,
    pub(super) mid: [(u32, u32, u32); 2],
}

// [2.2.0] Cuerpo de `leer`, con el reparto de /proc/disk_profile.
impl Ext2 {
    /// Copia a `dst` los bloques físicos `phys` (enteros y seguidos en `dst`)
    /// que estén en la caché, hasta el primero que falte o que esté sucio en el
    /// lote (ese se lee por `read_block`). Devuelve cuántos copió. Un cerrojo
    /// del lote y uno de la caché para todos, no dos por bloque.
    fn copy_from_cache(&self, phys: &[u32], dst: &mut [u8]) -> usize {
        let bs = self.bs as usize;
        let mut lim = phys.len();
        if let Some(m) = self.batch.lock().as_ref() {
            if !m.is_empty() {
                if let Some(i) = phys.iter().position(|b| m.contains_key(b)) { lim = i; }
            }
        }
        let mut c = self.cache.lock();
        let mut i = 0usize;
        while i < lim {
            let b = phys[i];
            if b >= self.blocks_total { break; }
            let Some(r) = c.find(b) else { break };
            dst[i * bs..(i + 1) * bs].copy_from_slice(c.slot(r, bs));
            c.touch(r);
            c.hits += 1;
            i += 1;
        }
        i
    }

    pub(super) fn read_timed(&self, path: &str, offset: u64, buf: &mut [u8]) -> FsResult<usize> {
        let tr = p_tsc();
        let (_num, ino) = self.resolve_read(path)?;
        p_add(&profile::READ_RESOLVE_CYCLES, p_tsc().wrapping_sub(tr));
        self.read_ino_timed(offset, buf, ino)
    }

    /// [T-073, RFC-0008] El cuerpo de la lectura con el inodo YA resuelto: lo
    /// comparten la vía por ruta (`read_timed`) y `read_ino` (descriptores con
    /// la identidad guardada al abrir, que no vuelven a resolver nada).
    pub(super) fn read_ino_timed(&self, offset: u64, buf: &mut [u8], ino: Inode) -> FsResult<usize> {
        if ino.is_dir() { return Err(errno::EISDIR); }
        let size = ino.size();
        if offset >= size { return Ok(0); }
        let total = ((size - offset) as usize).min(buf.len());
        let mut done = 0usize;
        let mut block: Vec<u8> = Vec::new();
        let mut span: Vec<u8> = Vec::new();
        let mut cache_ind = CacheInd::default();
        let ult_lb = ((size - 1) / self.bs as u64).min(u32::MAX as u64) as u32;
        while done < total {
            let pos = offset + done as u64;
            let lb = (pos / self.bs as u64) as u32;
            let o = (pos % self.bs as u64) as usize;
            let n = (self.bs as usize - o).min(total - done);
            // [2.2.0] Bloques enteros: se traducen hasta LOTE_COPIA seguidos y se
            // copian de la caché al destino con un solo paso por sus cerrojos.
            // El primero que falte (o un agujero) sigue por el camino de siempre,
            // que lo lee del disco con su lectura adelantada.
            if o == 0 && n == self.bs as usize {
                let bs = self.bs as usize;
                let mut phys = [0u32; COPY_BATCH];
                let mut k = 0usize;
                let tm = p_tsc();
                while k < COPY_BATCH && done + (k + 1) * bs <= total {
                    match self.map_block_cached(&ino, lb + k as u32, &mut cache_ind) {
                        Ok(b) if b != 0 => { phys[k] = b; k += 1; }
                        Ok(_) => break,
                        Err(e) => { if k == 0 { return Err(e); } break; }
                    }
                }
                p_add(&profile::READ_MAP_CYCLES, p_tsc().wrapping_sub(tm));
                if k > 0 {
                    let tb = p_tsc();
                    let copied = self.copy_from_cache(&phys[..k], &mut buf[done..done + k * bs]);
                    p_add(&profile::READ_BLOCKS_CYCLES, p_tsc().wrapping_sub(tb));
                    if copied > 0 {
                        p_add(&profile::READ_DIRECT_BLOCKS, copied as u64);
                        done += copied * bs;
                        continue;
                    }
                }
            }
            let tm = p_tsc();
            let b = self.map_block_cached(&ino, lb, &mut cache_ind)?;
            p_add(&profile::READ_MAP_CYCLES, p_tsc().wrapping_sub(tm));
            if b == 0 {
                for x in buf[done..done + n].iter_mut() { *x = 0; }
                done += n;
                continue;
            }
            let tt = p_tsc();
            self.read_span(&ino, lb, b, ult_lb, &mut cache_ind, &mut span);
            let tb = p_tsc();
            p_add(&profile::READ_SPAN_CYCLES, tb.wrapping_sub(tt));
            if o == 0 && n == self.bs as usize {
                // bloque completo: directamente al destino, sin copia intermedia
                self.read_block(b, &mut buf[done..done + n])?;
            } else {
                if block.is_empty() { block = alloc::vec![0u8; self.bs as usize]; }
                self.read_block(b, &mut block)?;
                buf[done..done + n].copy_from_slice(&block[o..o + n]);
            }
            p_add(&profile::READ_BLOCKS_CYCLES, p_tsc().wrapping_sub(tb));
            done += n;
        }
        Ok(done)
    }

    /// [T-073] Lectura por número de inodo, sin resolver ninguna ruta: la
    /// identidad la guardó el descriptor al abrir. `None`: el número no cabe
    /// en ext2 (el llamante cae al camino por ruta). Un inodo liberado
    /// (borrado mientras estaba abierto) da `ENOENT`, la misma defensa de
    /// `resolve` (enlaces 0 / modo 0 no se sirven).
    pub fn read_ino(&self, ino_num: u64, offset: u64, buf: &mut [u8]) -> Option<FsResult<usize>> {
        if ino_num == 0 || ino_num > u32::MAX as u64 { return None; }
        match self.read_inode(ino_num as u32) {
            Ok(ino) if ino.links_count > 0 && ino.mode != 0 => Some(self.read_ino_timed(offset, buf, ino)),
            Ok(_) => Some(Err(errno::ENOENT)),
            Err(e) => Some(Err(e)),
        }
    }
}
