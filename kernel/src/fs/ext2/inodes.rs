//! Descriptores de grupo, inodos, bloques y la traducción de bloques lógicos a físicos.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

impl Ext2 {
    // ─── Descriptores de grupo ─────────────────────────────────────────────

    pub(super) fn gd(&self, g: u32, field: usize) -> u32 {
        let o = (g * 32) as usize + field;
        if field >= 12 { rd16(&self.gdt, o) as u32 } else { rd32(&self.gdt, o) }
    }
    fn gd_set16(&mut self, g: u32, field: usize, v: u16) { let o = (g * 32) as usize + field; wr16(&mut self.gdt, o, v); self.dirty = true; }
    pub(super) fn sb_free_blocks(&self) -> u32 { rd32(&self.sb, 12) }
    pub(super) fn sb_free_inodes(&self) -> u32 { rd32(&self.sb, 16) }

    pub(super) fn blocks_per_group(&self, g: u32) -> u32 {
        let ini = self.first_data_block + g * self.bpg;
        (self.blocks_total - ini).min(self.bpg)
    }

    // ─── Inodos ────────────────────────────────────────────────────────────

    fn inode_pos(&self, num: u32) -> FsResult<(u32, usize)> {
        if num == 0 || num > self.inodes_total { return Err(errno::EIO); }
        let g = (num - 1) / self.ipg;
        let idx = ((num - 1) % self.ipg) as usize;
        let table = self.gd(g, 8);
        let off = idx * self.inode_size;
        Ok((table + (off / self.bs as usize) as u32, off % self.bs as usize))
    }

    pub(super) fn read_inode(&self, num: u32) -> FsResult<Inode> {
        let (b, o) = self.inode_pos(num)?;
        // [2.2.0] Los campos se leen en su sitio si el bloque está en memoria
        // (en el lote o en la caché): antes se reservaba, ponía a cero y copiaba
        // el bloque entero (4 KiB) para sacar 128-256 bytes, tres veces por
        // `stat`, y después, un búfer de 1 KiB puesto a cero en cada lectura.
        let n = self.inode_size;
        self.with_block_ro(b, |d| Inode::from_bytes(&d[o..o + n]))
    }

    pub(super) fn write_inode(&self, num: u32, ino: &Inode) -> FsResult<()> {
        let (b, o) = self.inode_pos(num)?;
        // [2.2.0] En sitio (ver `modify_block`): antes, reservar, leer y
        // volver a copiar al lote el bloque entero de la tabla de inodos.
        let size = self.inode_size.max(128);
        self.modify_block(b, |buf| {
            let n = size.min(buf.len() - o);
            if ino.fresh { buf[o..o + n].fill(0); }
            ino.write_fields(&mut buf[o..o + 128]);
        })
    }

    pub(super) fn alloc_inode(&mut self, g_pref: u32, is_dir: bool) -> FsResult<u32> {
        for k in 0..self.groups {
            let g = (g_pref + k) % self.groups;
            if self.gd(g, 14) == 0 { continue; }
            let block_bitmap = self.gd(g, 4);
            let n = self.ipg as usize;
            let (ipg, first) = (self.ipg, self.first_ino);
            // [2.2.0] Búsqueda en sitio (se saltan los bytes llenos) y marca
            // sobre el mapa del lote (ver `modify_block`).
            let found = self.with_block_ro(block_bitmap, |map| {
                let mut i = 0usize;
                while i < n {
                    if i % 8 == 0 && i + 8 <= n && map[i / 8] == 0xFF { i += 8; continue; }
                    if map[i / 8] & (1 << (i % 8)) == 0 && g * ipg + i as u32 + 1 >= first { return Some(i); }
                    i += 1;
                }
                None
            })?;
            if let Some(i) = found {
                {
                    let num = g * self.ipg + i as u32 + 1;
                    self.modify_block(block_bitmap, |map| map[i / 8] |= 1 << (i % 8))?;
                    let li = self.gd(g, 14) as u16 - 1;
                    self.gd_set16(g, 14, li);
                    if is_dir { let d = self.gd(g, 16) as u16 + 1; self.gd_set16(g, 16, d); }
                    let sl = self.sb_free_inodes().saturating_sub(1);
                    wr32(&mut self.sb, 16, sl);
                    self.dirty = true;
                    return Ok(num);
                }
            }
        }
        Err(errno::ENOSPC)
    }

    pub(super) fn free_inode(&mut self, num: u32, is_dir: bool) -> FsResult<()> {
        if num < self.first_ino && num != ROOT_INO { return Err(errno::EIO); }
        let g = (num - 1) / self.ipg;
        let i = ((num - 1) % self.ipg) as usize;
        let block_bitmap = self.gd(g, 4);
        // [2.2.0] En sitio. Doble liberación: incoherencia real (EIO, sin tocar el mapa).
        let was_set = self.with_block_ro(block_bitmap, |map| map[i / 8] & (1 << (i % 8)) != 0)?;
        if !was_set { return Err(errno::EIO); }
        self.modify_block(block_bitmap, |map| map[i / 8] &= !(1 << (i % 8)))?;
        let li = self.gd(g, 14) as u16 + 1;
        self.gd_set16(g, 14, li);
        if is_dir { let d = (self.gd(g, 16) as u16).saturating_sub(1); self.gd_set16(g, 16, d); }
        let sl = self.sb_free_inodes() + 1;
        wr32(&mut self.sb, 16, sl);
        self.dirty = true;
        Ok(())
    }

    // ─── Bloques ───────────────────────────────────────────────────────────

    fn alloc_block(&mut self, g_pref: u32, zero_fill: bool) -> FsResult<u32> {
        for k in 0..self.groups {
            let g = (g_pref + k) % self.groups;
            if self.gd(g, 12) == 0 { continue; }
            let block_bitmap = self.gd(g, 0);
            let n = self.blocks_per_group(g) as usize;
            // [2.1.1] Se busca desde la pista del grupo (el siguiente al último
            // asignado; liberar la baja) y se saltan bytes llenos: antes cada
            // asignación recorría el mapa desde el bit 0 (hasta 32768 bits).
            let hint = (self.hint.get(g as usize).copied().unwrap_or(0) as usize).min(n);
            // [2.2.0] Búsqueda y marca en sitio, sobre el mapa del lote.
            let found = self.modify_block(block_bitmap, |map| {
                let mut found: Option<usize> = None;
                for (from, until) in [(hint, n), (0, hint)] {
                    let mut i = from;
                    while i < until {
                        if i % 8 == 0 && i + 8 <= until && map[i / 8] == 0xFF { i += 8; continue; }
                        if map[i / 8] & (1 << (i % 8)) == 0 { found = Some(i); break; }
                        i += 1;
                    }
                    if found.is_some() { break; }
                }
                if let Some(i) = found { map[i / 8] |= 1 << (i % 8); }
                found
            })?;
            if let Some(i) = found {
                {
                    if let Some(p) = self.hint.get_mut(g as usize) { *p = (i + 1) as u32; }
                    let lb = self.gd(g, 12) as u16 - 1;
                    self.gd_set16(g, 12, lb);
                    let sl = self.sb_free_blocks().saturating_sub(1);
                    wr32(&mut self.sb, 12, sl);
                    self.dirty = true;
                    let b = self.first_data_block + g * self.bpg + i as u32;
                    if zero_fill {
                        let zeros = alloc::vec![0u8; self.bs as usize];
                        self.write_block(b, &zeros)?;
                    }
                    return Ok(b);
                }
            }
        }
        Err(errno::ENOSPC)
    }

    fn free_block(&mut self, b: u32) -> FsResult<()> {
        if b < self.first_data_block || b >= self.blocks_total { return Err(errno::EIO); }
        let g = (b - self.first_data_block) / self.bpg;
        let i = ((b - self.first_data_block) % self.bpg) as usize;
        let block_bitmap = self.gd(g, 0);
        // [2.2.0] En sitio (ver `modify_block`). Liberar un bit ya libre es
        // una incoherencia real: EIO, y el mapa queda como estaba.
        let was_set = self.modify_block(block_bitmap, |map| {
            let was_set = map[i / 8] & (1 << (i % 8)) != 0;
            map[i / 8] &= !(1 << (i % 8));
            was_set
        })?;
        if !was_set { return Err(errno::EIO); }
        if let Some(p) = self.hint.get_mut(g as usize) { if (i as u32) < *p { *p = i as u32; } }
        let lb = self.gd(g, 12) as u16 + 1;
        self.gd_set16(g, 12, lb);
        let sl = self.sb_free_blocks() + 1;
        wr32(&mut self.sb, 12, sl);
        self.dirty = true;
        Ok(())
    }

    pub(super) fn inode_group(&self, num: u32) -> u32 { (num.saturating_sub(1)) / self.ipg }
    pub(super) fn pointers_per_block(&self) -> u32 { self.bs / 4 }

    /// [T-001] Geometría del bloque lógico `n`: (nivel, índices por nivel).
    /// nivel 0 = directo (índice en i_block), 1..3 = indirecto simple/doble/
    /// triple con los índices de cada salto. `EFBIG` si excede el triple.
    fn geometry(&self, n: u32) -> FsResult<(usize, [u32; 3])> {
        // [2.2.0] Con desplazamientos: los punteros por bloque (bs/4) son
        // siempre potencia de dos, y esto corre una vez por bloque leído (antes
        // dos o tres divisiones de 64 bits por cada uno).
        let ppb = self.pointers_per_block() as u64;
        let sh = ppb.trailing_zeros();
        let m = ppb - 1;
        let n = n as u64;
        if n < 12 { return Ok((0, [n as u32, 0, 0])); }
        let n1 = n - 12;
        if n1 < ppb { return Ok((1, [n1 as u32, 0, 0])); }
        let n2 = n1 - ppb;
        if n2 < ppb << sh { return Ok((2, [(n2 >> sh) as u32, (n2 & m) as u32, 0])); }
        let n3 = n2 - (ppb << sh);
        if n3 < ppb << (2 * sh) {
            return Ok((3, [(n3 >> (2 * sh)) as u32, ((n3 >> sh) & m) as u32, (n3 & m) as u32]));
        }
        Err(errno::EFBIG)
    }

    /// [L3] Como `map_block`, pero reutiliza el último bloque indirecto leído
    /// (`cache` = (número de bloque, contenido)): en una lectura secuencial de
    /// un ELF de varios MiB evita releer el mismo indirecto por cada bloque.
    pub(super) fn map_block_cached(&self, ino: &Inode, n: u32, cache: &mut CacheInd) -> FsResult<u32> {
        let (level, idx) = self.geometry(n)?;
        if level == 0 { return Ok(ino.block[idx[0] as usize]); }
        let mut b = ino.block[11 + level];
        for step in 0..level {
            if b == 0 { return Ok(0); }
            if step + 1 == level {
                // último salto: es el que se repite en lecturas secuenciales
                if cache.leaf != b {
                    if cache.data.len() != self.bs as usize { cache.data = alloc::vec![0u8; self.bs as usize]; }
                    self.read_block(b, &mut cache.data)?;
                    cache.leaf = b;
                }
                return Ok(rd32(&cache.data, (idx[step] * 4) as usize));
            }
            // [2.2.0] Saltos intermedios (indirecto doble y triple): sólo el
            // puntero, sin copiar el bloque. Antes, por CADA bloque de datos
            // más allá de 4 MiB, se reservaba y ponía a cero un bloque y se
            // copiaba entero el indirecto: 11 de los 21 ms de `leer` al releer
            // 16 MiB con TCG.
            // [2.2.0] Y el puntero se recuerda: en una lectura secuencial el
            // mismo salto vale para 1024 bloques de datos (antes, dos cerrojos y
            // una búsqueda en la caché por cada bloque más allá de 4 MiB).
            let (mb, mi, mv) = cache.mid[step];
            b = if mb == b && mi == idx[step] {
                mv
            } else {
                let v = self.read_u32(b, (idx[step] * 4) as usize)?;
                cache.mid[step] = (b, idx[step], v);
                v
            };
        }
        Ok(b)
    }

    /// Bloque físico del bloque lógico `n` (0 = agujero).
    pub(super) fn map_block(&self, ino: &Inode, n: u32) -> FsResult<u32> {
        let (level, idx) = self.geometry(n)?;
        if level == 0 { return Ok(ino.block[idx[0] as usize]); }
        let mut b = ino.block[11 + level];
        for step in 0..level {
            if b == 0 { return Ok(0); }
            b = self.read_u32(b, (idx[step] * 4) as usize)?; // [2.2.0] sin copiar el indirecto
        }
        Ok(b)
    }

    /// Como `map_block`, pero asigna el bloque (y los indirectos) si no existe.
    pub(super) fn map_or_alloc(&mut self, num: u32, ino: &mut Inode, n: u32) -> FsResult<u32> {
        let existing = self.map_block(ino, n)?;
        if existing != 0 { return Ok(existing); }
        let g = self.inode_group(num);
        let spb = self.bs / 512;
        let (level, idx) = self.geometry(n)?;
        if level == 0 {
            let b = self.alloc_block(g, false)?;
            ino.block[idx[0] as usize] = b; ino.blocks512 += spb;
            return Ok(b);
        }
        if ino.block[11 + level] == 0 {
            ino.block[11 + level] = self.alloc_block(g, true)?; ino.blocks512 += spb;
        }
        let mut cur = ino.block[11 + level];
        for step in 0..level {
            let o = (idx[step] * 4) as usize;
            let mut child = self.read_u32(cur, o)?;
            if child == 0 {
                let is_data = step + 1 == level;
                child = self.alloc_block(g, !is_data)?; ino.blocks512 += spb;
                // [2.2.0] El puntero se escribe en sitio (ver `modify_block`).
                self.modify_block(cur, |buf| wr32(buf, o, child))?;
            }
            cur = child;
        }
        Ok(cur)
    }

    /// [T-001] Libera, dentro del subárbol indirecto `b` de `level` saltos, los
    /// bloques lógicos con índice relativo >= `ini`. Devuelve si quedan
    /// bloques vivos (si no, el llamador libera `b` también).
    fn free_subtree(&mut self, b: u32, level: usize, ini: u64, ino: &mut Inode) -> FsResult<bool> {
        let ppb = self.pointers_per_block() as u64;
        let spb = self.bs / 512;
        let span: u64 = if level == 1 { 1 } else if level == 2 { ppb } else { ppb * ppb };
        let mut buf = alloc::vec![0u8; self.bs as usize];
        self.read_block(b, &mut buf)?;
        let mut remaining = false;
        let mut changed = false;
        for j in 0..ppb {
            let o = (j * 4) as usize;
            let child = rd32(&buf, o);
            if child == 0 { continue; }
            let from_child = ini.saturating_sub(j * span);
            if from_child >= span { remaining = true; continue; }   // intacto
            let alive = if level == 1 {
                false
            } else {
                self.free_subtree(child, level - 1, from_child, ino)?
            };
            if alive { remaining = true; }
            else {
                self.free_block(child)?;
                wr32(&mut buf, o, 0); changed = true;
                ino.blocks512 = ino.blocks512.saturating_sub(spb);
            }
        }
        if remaining && changed { self.write_block(b, &buf)?; }
        Ok(remaining)
    }

    /// Libera todos los bloques lógicos >= `from` (y los indirectos que queden vacíos).
    pub(super) fn free_from(&mut self, ino: &mut Inode, from: u32) -> FsResult<()> {
        let ppb = self.pointers_per_block() as u64;
        let spb = self.bs / 512;
        for i in (from.min(12) as usize)..12 {
            if ino.block[i] != 0 { self.free_block(ino.block[i])?; ino.block[i] = 0; ino.blocks512 = ino.blocks512.saturating_sub(spb); }
        }
        let bases = [12u64, 12 + ppb, 12 + ppb + ppb * ppb];
        for level in 1..=3usize {
            let root = ino.block[11 + level];
            if root == 0 { continue; }
            let ini = (from as u64).saturating_sub(bases[level - 1]);
            let remaining = self.free_subtree(root, level, ini, ino)?;
            if !remaining {
                self.free_block(root)?; ino.block[11 + level] = 0;
                ino.blocks512 = ino.blocks512.saturating_sub(spb);
            }
        }
        Ok(())
    }
}
