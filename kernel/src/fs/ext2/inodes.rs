//! Descriptores de grupo, inodos, bloques y la traducción de bloques lógicos a físicos.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

impl Ext2 {
    // ─── Descriptores de grupo ─────────────────────────────────────────────

    pub(super) fn gd(&self, g: u32, campo: usize) -> u32 {
        let o = (g * 32) as usize + campo;
        if campo >= 12 { rd16(&self.gdt, o) as u32 } else { rd32(&self.gdt, o) }
    }
    fn gd_set16(&mut self, g: u32, campo: usize, v: u16) { let o = (g * 32) as usize + campo; wr16(&mut self.gdt, o, v); self.sucio = true; }
    pub(super) fn sb_libres_bloques(&self) -> u32 { rd32(&self.sb, 12) }
    pub(super) fn sb_libres_inodos(&self) -> u32 { rd32(&self.sb, 16) }

    pub(super) fn bloques_en_grupo(&self, g: u32) -> u32 {
        let ini = self.primer_dato + g * self.bpg;
        (self.bloques_total - ini).min(self.bpg)
    }

    // ─── Inodos ────────────────────────────────────────────────────────────

    fn pos_inodo(&self, num: u32) -> Resultado<(u32, usize)> {
        if num == 0 || num > self.inodos_total { return Err(errno::EIO); }
        let g = (num - 1) / self.ipg;
        let idx = ((num - 1) % self.ipg) as usize;
        let tabla = self.gd(g, 8);
        let off = idx * self.tam_inodo;
        Ok((tabla + (off / self.bs as usize) as u32, off % self.bs as usize))
    }

    pub(super) fn leer_inodo(&self, num: u32) -> Resultado<Inodo> {
        let (b, o) = self.pos_inodo(num)?;
        // [2.2.0] Los campos se leen en su sitio si el bloque está en memoria
        // (en el lote o en la caché): antes se reservaba, ponía a cero y copiaba
        // el bloque entero (4 KiB) para sacar 128-256 bytes, tres veces por
        // `stat`, y después, un búfer de 1 KiB puesto a cero en cada lectura.
        let n = self.tam_inodo;
        self.with_block_ro(b, |d| Inodo::de_bytes(&d[o..o + n]))
    }

    pub(super) fn escribir_inodo(&self, num: u32, ino: &Inodo) -> Resultado<()> {
        let (b, o) = self.pos_inodo(num)?;
        // [2.2.0] En sitio (ver `modificar_bloque`): antes, reservar, leer y
        // volver a copiar al lote el bloque entero de la tabla de inodos.
        let tam = self.tam_inodo.max(128);
        self.modificar_bloque(b, |buf| {
            let n = tam.min(buf.len() - o);
            if ino.fresh { buf[o..o + n].fill(0); }
            ino.write_fields(&mut buf[o..o + 128]);
        })
    }

    pub(super) fn asignar_inodo(&mut self, g_pref: u32, es_dir: bool) -> Resultado<u32> {
        for k in 0..self.grupos {
            let g = (g_pref + k) % self.grupos;
            if self.gd(g, 14) == 0 { continue; }
            let mapa_b = self.gd(g, 4);
            let n = self.ipg as usize;
            let (ipg, primer) = (self.ipg, self.primer_inodo);
            // [2.2.0] Búsqueda en sitio (se saltan los bytes llenos) y marca
            // sobre el mapa del lote (ver `modificar_bloque`).
            let hallado = self.with_block_ro(mapa_b, |mapa| {
                let mut i = 0usize;
                while i < n {
                    if i % 8 == 0 && i + 8 <= n && mapa[i / 8] == 0xFF { i += 8; continue; }
                    if mapa[i / 8] & (1 << (i % 8)) == 0 && g * ipg + i as u32 + 1 >= primer { return Some(i); }
                    i += 1;
                }
                None
            })?;
            if let Some(i) = hallado {
                {
                    let num = g * self.ipg + i as u32 + 1;
                    self.modificar_bloque(mapa_b, |mapa| mapa[i / 8] |= 1 << (i % 8))?;
                    let li = self.gd(g, 14) as u16 - 1;
                    self.gd_set16(g, 14, li);
                    if es_dir { let d = self.gd(g, 16) as u16 + 1; self.gd_set16(g, 16, d); }
                    let sl = self.sb_libres_inodos().saturating_sub(1);
                    wr32(&mut self.sb, 16, sl);
                    self.sucio = true;
                    return Ok(num);
                }
            }
        }
        Err(errno::ENOSPC)
    }

    pub(super) fn liberar_inodo(&mut self, num: u32, es_dir: bool) -> Resultado<()> {
        if num < self.primer_inodo && num != RAIZ { return Err(errno::EIO); }
        let g = (num - 1) / self.ipg;
        let i = ((num - 1) % self.ipg) as usize;
        let mapa_b = self.gd(g, 4);
        // [2.2.0] En sitio. Doble liberación: incoherencia real (EIO, sin tocar el mapa).
        let estaba = self.with_block_ro(mapa_b, |mapa| mapa[i / 8] & (1 << (i % 8)) != 0)?;
        if !estaba { return Err(errno::EIO); }
        self.modificar_bloque(mapa_b, |mapa| mapa[i / 8] &= !(1 << (i % 8)))?;
        let li = self.gd(g, 14) as u16 + 1;
        self.gd_set16(g, 14, li);
        if es_dir { let d = (self.gd(g, 16) as u16).saturating_sub(1); self.gd_set16(g, 16, d); }
        let sl = self.sb_libres_inodos() + 1;
        wr32(&mut self.sb, 16, sl);
        self.sucio = true;
        Ok(())
    }

    // ─── Bloques ───────────────────────────────────────────────────────────

    fn asignar_bloque(&mut self, g_pref: u32, poner_a_cero: bool) -> Resultado<u32> {
        for k in 0..self.grupos {
            let g = (g_pref + k) % self.grupos;
            if self.gd(g, 12) == 0 { continue; }
            let mapa_b = self.gd(g, 0);
            let n = self.bloques_en_grupo(g) as usize;
            // [2.1.1] Se busca desde la pista del grupo (el siguiente al último
            // asignado; liberar la baja) y se saltan bytes llenos: antes cada
            // asignación recorría el mapa desde el bit 0 (hasta 32768 bits).
            let pista = (self.pista.get(g as usize).copied().unwrap_or(0) as usize).min(n);
            // [2.2.0] Búsqueda y marca en sitio, sobre el mapa del lote.
            let hallado = self.modificar_bloque(mapa_b, |mapa| {
                let mut hallado: Option<usize> = None;
                for (desde, hasta) in [(pista, n), (0, pista)] {
                    let mut i = desde;
                    while i < hasta {
                        if i % 8 == 0 && i + 8 <= hasta && mapa[i / 8] == 0xFF { i += 8; continue; }
                        if mapa[i / 8] & (1 << (i % 8)) == 0 { hallado = Some(i); break; }
                        i += 1;
                    }
                    if hallado.is_some() { break; }
                }
                if let Some(i) = hallado { mapa[i / 8] |= 1 << (i % 8); }
                hallado
            })?;
            if let Some(i) = hallado {
                {
                    if let Some(p) = self.pista.get_mut(g as usize) { *p = (i + 1) as u32; }
                    let lb = self.gd(g, 12) as u16 - 1;
                    self.gd_set16(g, 12, lb);
                    let sl = self.sb_libres_bloques().saturating_sub(1);
                    wr32(&mut self.sb, 12, sl);
                    self.sucio = true;
                    let b = self.primer_dato + g * self.bpg + i as u32;
                    if poner_a_cero {
                        let ceros = alloc::vec![0u8; self.bs as usize];
                        self.escribir_bloque(b, &ceros)?;
                    }
                    return Ok(b);
                }
            }
        }
        Err(errno::ENOSPC)
    }

    fn liberar_bloque(&mut self, b: u32) -> Resultado<()> {
        if b < self.primer_dato || b >= self.bloques_total { return Err(errno::EIO); }
        let g = (b - self.primer_dato) / self.bpg;
        let i = ((b - self.primer_dato) % self.bpg) as usize;
        let mapa_b = self.gd(g, 0);
        // [2.2.0] En sitio (ver `modificar_bloque`). Liberar un bit ya libre es
        // una incoherencia real: EIO, y el mapa queda como estaba.
        let estaba = self.modificar_bloque(mapa_b, |mapa| {
            let estaba = mapa[i / 8] & (1 << (i % 8)) != 0;
            mapa[i / 8] &= !(1 << (i % 8));
            estaba
        })?;
        if !estaba { return Err(errno::EIO); }
        if let Some(p) = self.pista.get_mut(g as usize) { if (i as u32) < *p { *p = i as u32; } }
        let lb = self.gd(g, 12) as u16 + 1;
        self.gd_set16(g, 12, lb);
        let sl = self.sb_libres_bloques() + 1;
        wr32(&mut self.sb, 12, sl);
        self.sucio = true;
        Ok(())
    }

    pub(super) fn grupo_de_inodo(&self, num: u32) -> u32 { (num.saturating_sub(1)) / self.ipg }
    pub(super) fn punteros_por_bloque(&self) -> u32 { self.bs / 4 }

    /// [T-001] Geometría del bloque lógico `n`: (nivel, índices por nivel).
    /// nivel 0 = directo (índice en i_block), 1..3 = indirecto simple/doble/
    /// triple con los índices de cada salto. `EFBIG` si excede el triple.
    fn geometria(&self, n: u32) -> Resultado<(usize, [u32; 3])> {
        // [2.2.0] Con desplazamientos: los punteros por bloque (bs/4) son
        // siempre potencia de dos, y esto corre una vez por bloque leído (antes
        // dos o tres divisiones de 64 bits por cada uno).
        let ppb = self.punteros_por_bloque() as u64;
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

    /// [L3] Como `mapear`, pero reutiliza el último bloque indirecto leído
    /// (`cache` = (número de bloque, contenido)): en una lectura secuencial de
    /// un ELF de varios MiB evita releer el mismo indirecto por cada bloque.
    pub(super) fn mapear_cacheado(&self, ino: &Inodo, n: u32, cache: &mut CacheInd) -> Resultado<u32> {
        let (nivel, idx) = self.geometria(n)?;
        if nivel == 0 { return Ok(ino.bloque[idx[0] as usize]); }
        let mut b = ino.bloque[11 + nivel];
        for paso in 0..nivel {
            if b == 0 { return Ok(0); }
            if paso + 1 == nivel {
                // último salto: es el que se repite en lecturas secuenciales
                if cache.hoja != b {
                    if cache.datos.len() != self.bs as usize { cache.datos = alloc::vec![0u8; self.bs as usize]; }
                    self.leer_bloque(b, &mut cache.datos)?;
                    cache.hoja = b;
                }
                return Ok(rd32(&cache.datos, (idx[paso] * 4) as usize));
            }
            // [2.2.0] Saltos intermedios (indirecto doble y triple): sólo el
            // puntero, sin copiar el bloque. Antes, por CADA bloque de datos
            // más allá de 4 MiB, se reservaba y ponía a cero un bloque y se
            // copiaba entero el indirecto: 11 de los 21 ms de `leer` al releer
            // 16 MiB con TCG.
            // [2.2.0] Y el puntero se recuerda: en una lectura secuencial el
            // mismo salto vale para 1024 bloques de datos (antes, dos cerrojos y
            // una búsqueda en la caché por cada bloque más allá de 4 MiB).
            let (mb, mi, mv) = cache.medio[paso];
            b = if mb == b && mi == idx[paso] {
                mv
            } else {
                let v = self.leer_u32(b, (idx[paso] * 4) as usize)?;
                cache.medio[paso] = (b, idx[paso], v);
                v
            };
        }
        Ok(b)
    }

    /// Bloque físico del bloque lógico `n` (0 = agujero).
    pub(super) fn mapear(&self, ino: &Inodo, n: u32) -> Resultado<u32> {
        let (nivel, idx) = self.geometria(n)?;
        if nivel == 0 { return Ok(ino.bloque[idx[0] as usize]); }
        let mut b = ino.bloque[11 + nivel];
        for paso in 0..nivel {
            if b == 0 { return Ok(0); }
            b = self.leer_u32(b, (idx[paso] * 4) as usize)?; // [2.2.0] sin copiar el indirecto
        }
        Ok(b)
    }

    /// Como `mapear`, pero asigna el bloque (y los indirectos) si no existe.
    pub(super) fn mapear_o_asignar(&mut self, num: u32, ino: &mut Inodo, n: u32) -> Resultado<u32> {
        let existente = self.mapear(ino, n)?;
        if existente != 0 { return Ok(existente); }
        let g = self.grupo_de_inodo(num);
        let spb = self.bs / 512;
        let (nivel, idx) = self.geometria(n)?;
        if nivel == 0 {
            let b = self.asignar_bloque(g, false)?;
            ino.bloque[idx[0] as usize] = b; ino.bloques512 += spb;
            return Ok(b);
        }
        if ino.bloque[11 + nivel] == 0 {
            ino.bloque[11 + nivel] = self.asignar_bloque(g, true)?; ino.bloques512 += spb;
        }
        let mut cur = ino.bloque[11 + nivel];
        for paso in 0..nivel {
            let o = (idx[paso] * 4) as usize;
            let mut hijo = self.leer_u32(cur, o)?;
            if hijo == 0 {
                let es_dato = paso + 1 == nivel;
                hijo = self.asignar_bloque(g, !es_dato)?; ino.bloques512 += spb;
                // [2.2.0] El puntero se escribe en sitio (ver `modificar_bloque`).
                self.modificar_bloque(cur, |buf| wr32(buf, o, hijo))?;
            }
            cur = hijo;
        }
        Ok(cur)
    }

    /// [T-001] Libera, dentro del subárbol indirecto `b` de `nivel` saltos, los
    /// bloques lógicos con índice relativo >= `ini`. Devuelve si quedan
    /// bloques vivos (si no, el llamador libera `b` también).
    fn liberar_subarbol(&mut self, b: u32, nivel: usize, ini: u64, ino: &mut Inodo) -> Resultado<bool> {
        let ppb = self.punteros_por_bloque() as u64;
        let spb = self.bs / 512;
        let span: u64 = if nivel == 1 { 1 } else if nivel == 2 { ppb } else { ppb * ppb };
        let mut buf = alloc::vec![0u8; self.bs as usize];
        self.leer_bloque(b, &mut buf)?;
        let mut quedan = false;
        let mut cambiado = false;
        for j in 0..ppb {
            let o = (j * 4) as usize;
            let hijo = rd32(&buf, o);
            if hijo == 0 { continue; }
            let desde_hijo = ini.saturating_sub(j * span);
            if desde_hijo >= span { quedan = true; continue; }   // intacto
            let vivo = if nivel == 1 {
                false
            } else {
                self.liberar_subarbol(hijo, nivel - 1, desde_hijo, ino)?
            };
            if vivo { quedan = true; }
            else {
                self.liberar_bloque(hijo)?;
                wr32(&mut buf, o, 0); cambiado = true;
                ino.bloques512 = ino.bloques512.saturating_sub(spb);
            }
        }
        if quedan && cambiado { self.escribir_bloque(b, &buf)?; }
        Ok(quedan)
    }

    /// Libera todos los bloques lógicos >= `desde` (y los indirectos que queden vacíos).
    pub(super) fn liberar_desde(&mut self, ino: &mut Inodo, desde: u32) -> Resultado<()> {
        let ppb = self.punteros_por_bloque() as u64;
        let spb = self.bs / 512;
        for i in (desde.min(12) as usize)..12 {
            if ino.bloque[i] != 0 { self.liberar_bloque(ino.bloque[i])?; ino.bloque[i] = 0; ino.bloques512 = ino.bloques512.saturating_sub(spb); }
        }
        let bases = [12u64, 12 + ppb, 12 + ppb + ppb * ppb];
        for nivel in 1..=3usize {
            let raiz = ino.bloque[11 + nivel];
            if raiz == 0 { continue; }
            let ini = (desde as u64).saturating_sub(bases[nivel - 1]);
            let quedan = self.liberar_subarbol(raiz, nivel, ini, ino)?;
            if !quedan {
                self.liberar_bloque(raiz)?; ino.bloque[11 + nivel] = 0;
                ino.bloques512 = ino.bloques512.saturating_sub(spb);
            }
        }
        Ok(())
    }
}
