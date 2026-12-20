//! E/S de bajo nivel de ext2: leer y escribir bloques, tramos y lotes de escrituras.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

// ─── E/S de bajo nivel ─────────────────────────────────────────────────────

impl Ext2 {
    fn spb(&self) -> u64 { (self.bs / 512) as u64 }

    pub(super) fn read_block(&self, b: u32, buf: &mut [u8]) -> FsResult<()> {
        if b >= self.blocks_total || buf.len() < self.bs as usize {
            crate::drivers::serial::log("EXT2", "leer_bloque: bloque fuera de rango o buffer corto");
            return Err(errno::EIO);
        }
        let bs = self.bs as usize;
        if let Some(m) = self.batch.lock().as_ref() {
            if let Some(d) = m.get(&b) { buf[..bs].copy_from_slice(&d[..bs]); return Ok(()); }
        }
        if self.cache.lock().lookup(b, bs, buf) { return Ok(()); }
        // [2.2.0] Sin el cerrojo grande no se va al disco: el intento se repite con él.
        if crate::arch::bkl::attempt_active() { crate::arch::bkl::abort_attempt(); return Err(errno::EIO); }
        let lba = self.lba_base + b as u64 * self.spb();
        let r = registry::with_device(self.device_id, |d| match d {
            Some(d) => d.read_sectors(lba, self.spb() as usize, &mut buf[..bs]).map_err(|_| errno::EIO),
            None => Err(errno::EIO),
        });
        if r.is_ok() { self.cache.lock().insert(b, bs, buf); }
        if r.is_err() {
            { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                crate::drivers::serial::write_str("[EXT2] fallo de lectura en bloque ");
                crate::drivers::serial::write_usize(b as usize);
                crate::drivers::serial::write_str("\n");
            }
        }
        r
    }

    /// [2.2.0] Un `u32` del bloque `b` (un puntero de un bloque indirecto) sin
    /// copiar el bloque entero: del lote, de la caché o, si falta, del disco.
    pub(super) fn read_u32(&self, b: u32, off: usize) -> FsResult<u32> {
        if b >= self.blocks_total || off + 4 > self.bs as usize { return Err(errno::EIO); }
        if let Some(m) = self.batch.lock().as_ref() {
            if let Some(d) = m.get(&b) { return Ok(rd32(d, off)); }
        }
        let mut x = [0u8; 4];
        if self.cache.lock().find_chunk(b, self.bs as usize, off, &mut x) { return Ok(u32::from_le_bytes(x)); }
        let mut buf = alloc::vec![0u8; self.bs as usize];
        self.read_block(b, &mut buf)?;
        Ok(rd32(&buf, off))
    }

    /// [2.2.0] `f` sobre el bloque `b` sin copiarlo si está en memoria (en el
    /// lote o en la caché); si no, se lee del disco a un búfer. `f` puede
    /// correr con el cerrojo del lote o de la caché tomado: no debe volver al
    /// ext2.
    pub(super) fn with_block_ro<R>(&self, b: u32, f: impl FnOnce(&[u8]) -> R) -> FsResult<R> {
        if b >= self.blocks_total { return Err(errno::EIO); }
        let bs = self.bs as usize;
        let mut f = Some(f);
        // Cada cerrojo en su propia sentencia (el temporal de un `match` vive
        // hasta su final y `read_block` vuelve a tomarlos).
        let in_batch = match self.batch.lock().as_ref() {
            Some(m) => m.get(&b).map(|d| (f.take().unwrap())(&d[..bs])),
            None => None,
        };
        if let Some(r) = in_batch { return Ok(r); }
        let cached = self.cache.lock().with_block(b, bs, |d| (f.take().unwrap())(d));
        if let Some(r) = cached { return Ok(r); }
        let mut buf = alloc::vec![0u8; bs];
        self.read_block(b, &mut buf)?;
        Ok((f.take().unwrap())(&buf))
    }

    /// [2.2.0] Modifica el bloque `b` en sitio. Si ya está sucio en el lote se
    /// cambia allí mismo; si no, se lee una vez y entra en el lote. Antes, cada
    /// bit de un mapa o puntero de un indirecto costaba leer el bloque entero a
    /// un búfer nuevo y volver a copiarlo al lote (unos 20 KiB copiados y 3
    /// reservas por cada bloque de datos asignado).
    pub(super) fn modify_block<R>(&self, b: u32, f: impl FnOnce(&mut [u8]) -> R) -> FsResult<R> {
        GENERATION.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
        if b >= self.blocks_total || b < self.first_data_block { return Err(errno::EIO); }
        let bs = self.bs as usize;
        let has_batch = {
            let mut l = self.batch.lock();
            match l.as_mut() {
                Some(m) => {
                    if let Some(d) = m.get_mut(&b) { return Ok(f(&mut d[..bs])); }
                    true
                }
                None => false,
            }
        };
        let mut d = alloc::vec![0u8; bs];
        self.read_block(b, &mut d)?;
        let r = f(&mut d[..bs]);
        if !has_batch {
            self.write_block(b, &d)?;
            return Ok(r);
        }
        let full = {
            let mut l = self.batch.lock();
            match l.as_mut() {
                Some(m) => {
                    if m.insert(b, d).is_none() {
                        DIRTY_BYTES.fetch_add(bs as u64, core::sync::atomic::Ordering::Relaxed);
                    }
                    m.len() * bs >= BATCH_MAX_BYTES
                }
                None => false,
            }
        };
        if full { self.flush_full_batch()?; }
        Ok(r)
    }

    /// [2.1.1] Si el bloque físico `b` (lógico `lb`) falta en caché, lee de una
    /// vez los bloques físicamente contiguos que le siguen en el fichero, hasta
    /// TRAMO_BYTES o el primero ya cacheado, y los deja en la caché. Hace a la
    /// vez de lectura adelantada para lecturas secuenciales con `read()` corto.
    /// Si el tramo falla, no pasa nada: `read_block` reintenta bloque a bloque.
    pub(super) fn read_span(&self, ino: &Inode, lb: u32, b: u32, ult_lb: u32,
                  cache_ind: &mut CacheInd, span: &mut Vec<u8>) {
        if self.cache.lock().contains(b) { return; }
        if crate::arch::bkl::attempt_active() { return; } // [2.2.0] sin disco (ver `read_block`)
        let bs = self.bs as usize;
        let mut max = (SPAN_BYTES / bs).max(1) as u32;
        // [2.2.0] Un bloque sucio (aún no volcado) no puede leerse del disco:
        // el tramo se corta antes del primero. Antes, con un lote abierto,
        // no se adelantaba nada (el lote sólo vivía dentro de una operación).
        if let Some(m) = self.batch.lock().as_ref() {
            if let Some((&dirty, _)) = m.range(b..b.saturating_add(max)).next() {
                max = dirty - b;
                if max < 2 { return; }
            }
        }
        let mut n = 1u32;
        while n < max && lb + n <= ult_lb {
            let b2 = match self.map_block_cached(ino, lb + n, cache_ind) { Ok(x) => x, Err(_) => break };
            if b2 != b + n || b2 >= self.blocks_total || self.cache.lock().contains(b2) { break; }
            n += 1;
        }
        if n < 2 || b + n > self.blocks_total { return; }
        let bytes = n as usize * bs;
        if span.len() < bytes { span.resize(bytes, 0); }
        let lba = self.lba_base + b as u64 * self.spb();
        let sectors = n as usize * self.spb() as usize;
        let r = registry::with_device(self.device_id, |d| match d {
            Some(d) => d.read_sectors(lba, sectors, &mut span[..bytes]).is_ok(),
            None => false,
        });
        if !r { return; }
        let mut c = self.cache.lock();
        for i in 0..n as usize { c.insert(b + i as u32, bs, &span[i * bs..(i + 1) * bs]); }
    }

    /// [2.1.1] Resolución para `leer` con la caché ruta -> inodo.
    pub(super) fn resolve_read(&self, path: &str) -> FsResult<(u32, Inode)> {
        // [2.2.0] Con chroot los enlaces absolutos se resuelven distinto según
        // la raíz del proceso: la caché (compartida) no se usa ni se llena.
        // [2.2.0] La caché ruta -> inodo la usa ya `resolve` para todos.
        self.resolve(path)
    }

    /// [2.1.1] Ejecuta una operación que modifica el volumen con las escrituras
    /// de bloques aplazadas: cada bloque (mapa de bits, indirecto, tabla de
    /// inodos, directorio, datos) se escribe UNA vez, ordenado y en tramos
    /// contiguos de hasta TRAMO_BYTES, en vez de una vez por cada cambio.
    /// [2.2.0] Ya no al final de cada operación: los bloques quedan sucios en
    /// memoria y se vuelcan juntos (ver `DEFERRED_FLUSH_TICKS`); un error de
    /// disco sale en el volcado (`fsync`, `sync`), como en Linux.
    pub(super) fn in_batch<T>(&mut self, f: impl FnOnce(&mut Ext2) -> FsResult<T>) -> FsResult<T> {
        // [T-090] Toda operación que cambia el volumen pasa por aquí.
        if self.read_only { return Err(errno::EROFS); }
        self.in_operation += 1;
        let r = f(self);
        self.in_operation -= 1;
        if self.in_operation == 0 { self.arm_flush(); }
        r
    }

    /// [2.2.0] Si queda algo sin volcar, anota desde cuándo y avisa al VFS del
    /// plazo (`vfs::announce_flush`).
    pub(super) fn arm_flush(&mut self) {
        let has_blocks = self.batch.lock().as_ref().map_or(false, |m| !m.is_empty());
        if !has_blocks && !self.dirty { return; }
        if self.dirty_since == 0 { self.dirty_since = crate::time::pit::ticks().max(1); }
        crate::drivers::storage::vfs::announce_flush(self.dirty_since + deadline());
    }

    /// [2.1.1] Escribe los bloques pendientes del lote (sigue abierto).
    pub(super) fn flush_batch(&self) -> FsResult<()> {
        let pend = match self.batch.lock().as_mut() {
            Some(m) => core::mem::take(m),
            None => return Ok(()),
        };
        if pend.is_empty() { return Ok(()); }
        let t0 = p_tsc();
        p_add(&profile::BATCH_FLUSHES, 1);
        p_add(&profile::BLOCKS_FLUSHED, pend.len() as u64);
        let r = self.flush_pending_blocks(pend);
        p_add(&profile::BATCH_FLUSH_CYCLES, p_tsc().wrapping_sub(t0));
        r
    }

    /// [2.2.0] El lote llegó a `BATCH_MAX_BYTES` a mitad de una escritura: se
    /// vuelcan sólo los tramos largos (los datos, con sus indirectos), y los
    /// bloques sueltos (mapas de bits, tabla de inodos, descriptores, que la
    /// misma escritura vuelve a tocar enseguida) esperan al volcado de
    /// `fsync`/`sync`/plazo. Con KVM cada orden al disco son ~19 salidas de la
    /// VM (~400 µs en el runner): antes cada vaciado los reescribía, 3 o 4
    /// órdenes más por cada 4 MiB. Si lo que queda sigue llegando a la mitad
    /// del tope (escrituras dispersas), se vuelca todo, como antes.
    fn flush_full_batch(&self) -> FsResult<()> {
        const LONG_SPAN: usize = 16;
        let bs = self.bs as usize;
        let long_spans = {
            let mut l = self.batch.lock();
            let Some(m) = l.as_mut() else { return Ok(()) };
            let keys: Vec<u32> = m.keys().copied().collect();
            let mut evict: Vec<u32> = Vec::new();
            let mut i = 0;
            while i < keys.len() {
                let mut j = i + 1;
                while j < keys.len() && keys[j] == keys[j - 1] + 1 { j += 1; }
                if j - i >= LONG_SPAN { evict.extend_from_slice(&keys[i..j]); }
                i = j;
            }
            if evict.is_empty() || (keys.len() - evict.len()) * bs >= BATCH_MAX_BYTES / 2 {
                None
            } else {
                let mut p = alloc::collections::BTreeMap::new();
                for b in evict { if let Some(d) = m.remove(&b) { p.insert(b, d); } }
                Some(p)
            }
        };
        let Some(pend) = long_spans else { return self.flush_batch() };
        let t0 = p_tsc();
        p_add(&profile::BATCH_FLUSHES, 1);
        p_add(&profile::BLOCKS_FLUSHED, pend.len() as u64);
        let r = self.flush_pending_blocks(pend);
        p_add(&profile::BATCH_FLUSH_CYCLES, p_tsc().wrapping_sub(t0));
        r
    }

    fn flush_pending_blocks(&self, pend: alloc::collections::BTreeMap<u32, Vec<u8>>) -> FsResult<()> {
        let bs = self.bs as usize;
        DIRTY_BYTES.fetch_sub((pend.len() * bs) as u64, core::sync::atomic::Ordering::Relaxed);
        let max = (WRITE_SPAN_BYTES / bs).max(1) as u32;
        let mut it = pend.into_iter().peekable();
        // [2.2.0] Los bloques del tramo se pasan al disco tal cual
        // (`write_sectors_chunks`), sin juntarlos antes en un búfer: con DMA van
        // directos al búfer del IDE (16 MiB copiados de menos por cada 16 MiB).
        let mut span: Vec<Vec<u8>> = Vec::new();
        let mut error = false;
        while let Some((b0, d0)) = it.next() {
            span.clear();
            span.push(d0);
            let mut n = 1u32;
            while n < max {
                match it.peek() {
                    Some((b, _)) if *b == b0 + n => {
                        let (_, d) = it.next().unwrap();
                        span.push(d);
                        n += 1;
                    }
                    _ => break,
                }
            }
            let lba = self.lba_base + b0 as u64 * self.spb();
            let td = p_tsc();
            let chunks: Vec<&[u8]> = span.iter().map(|d| &d[..bs]).collect();
            let r = registry::with_device(self.device_id, |d| match d {
                Some(d) => d.write_sectors_chunks(lba, n as usize * self.spb() as usize, &chunks).is_ok(),
                None => false,
            });
            drop(chunks);
            p_add(&profile::SPANS, 1);
            p_add(&profile::DISK_SPAN_CYCLES, p_tsc().wrapping_sub(td));
            let mut c = self.cache.lock();
            for i in 0..n as usize {
                // Misma regla que la escritura inmediata: la caché refleja el disco.
                if r { c.insert(b0 + i as u32, bs, &span[i][..bs]); } else { c.invalidate(b0 + i as u32); }
            }
            if !r {
                error = true;
                { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                    crate::drivers::serial::write_str("[EXT2] fallo al volcar el lote en el bloque ");
                    crate::drivers::serial::write_usize(b0 as usize);
                    crate::drivers::serial::write_str("\n");
                }
            }
        }
        if error { Err(errno::EIO) } else { Ok(()) }
    }

    /// [2.1.1] El árbol cambia: la caché de rutas deja de valer.
    #[inline] pub(super) fn forget_paths(&mut self) { self.routes.lock().clear(); }

    pub(super) fn write_block(&self, b: u32, buf: &[u8]) -> FsResult<()> {
        if b >= self.blocks_total || b < self.first_data_block { return Err(errno::EIO); }
        GENERATION.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
        let bs = self.bs as usize;
        let full = {
            let mut l = self.batch.lock();
            match l.as_mut() {
                Some(m) => {
                    match m.get_mut(&b) {
                        Some(d) => d[..bs].copy_from_slice(&buf[..bs]),
                        None => {
                            m.insert(b, buf[..bs].to_vec());
                            DIRTY_BYTES.fetch_add(bs as u64, core::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    Some(m.len() * bs >= BATCH_MAX_BYTES)
                }
                None => None,
            }
        };
        if let Some(full) = full {
            if full { self.flush_full_batch()?; }
            return Ok(());
        }
        let lba = self.lba_base + b as u64 * self.spb();
        let r = registry::with_device(self.device_id, |d| match d {
            Some(d) => d.write_sectors(lba, self.spb() as usize, &buf[..self.bs as usize]).map_err(|_| errno::EIO),
            None => Err(errno::EIO),
        });
        // Escritura inmediata: la ranura refleja el disco; si el disco fallo,
        // se invalida para no servir un bloque que no esta escrito.
        let mut c = self.cache.lock();
        if r.is_ok() { c.insert(b, self.bs as usize, buf); } else { c.invalidate(b); }
        r
    }

    /// [T-001] (aciertos, fallos, ranuras, bytes) de la caché de bloques.
    pub fn cache_stats(&self) -> (u64, u64, usize, usize) {
        let c = self.cache.lock();
        (c.hits, c.misses, c.slots, c.slots * self.bs as usize)
    }

    /// Escritura de bytes a un desplazamiento arbitrario de la partición
    /// (sólo para el superbloque, que vive a 1024 bytes).
    /// Escribe `data` en el byte `off` del sistema de ficheros, dentro de un
    /// solo bloque (el superbloque y sus copias). [2.2.0] A través del lote,
    /// como el resto de metadatos: antes vaciaba el lote, leía los sectores y
    /// los escribía aparte (3 órdenes al disco), y ahora el bloque 0 sale en el
    /// mismo tramo que la tabla de grupos que le sigue.
    pub(super) fn write_bytes(&self, off: u64, data: &[u8]) -> FsResult<()> {
        let t0 = p_tsc();
        let bs = self.bs as u64;
        let (b, o) = ((off / bs) as u32, (off % bs) as usize);
        let r = if o + data.len() <= bs as usize {
            self.modify_block(b, |d| d[o..o + data.len()].copy_from_slice(data))
        } else {
            Err(errno::EIO)
        };
        p_add(&profile::SUPERBLOQUES, 1);
        p_add(&profile::SUPERBLOCK_CYCLES, p_tsc().wrapping_sub(t0));
        r
    }

    pub(super) fn flush_disk_cache(&self) -> FsResult<()> {
        registry::with_device(self.device_id, |d| match d {
            Some(d) => d.flush_cache().map_err(|_| errno::EIO),
            None => Err(errno::EIO),
        })
    }
}
