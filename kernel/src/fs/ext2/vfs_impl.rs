//! El contrato `FileSystem` de ext2.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

impl FileSystem for Ext2 {
    fn concurrent_metadata(&self) -> bool { true }
    fn read_only(&self) -> bool { self.read_only }
    fn kind(&self) -> &'static str { "ext2" }
    fn generation(&self) -> Option<u64> { Some(GENERATION.load(core::sync::atomic::Ordering::SeqCst)) }
    fn mount_point(&self) -> &str { &self.prefix }
    fn set_mount_point(&mut self, prefix: &str) { self.prefix = String::from(trim_path(prefix)); self.forget_paths(); }

    fn metadata(&self, path: &str) -> FsResult<Metadata> {
        let (num, ino) = self.resolve(path)?;
        Ok(self.metadata_of(num, &ino))
    }

    fn read(&mut self, path: &str, offset: u64, buf: &mut [u8]) -> FsResult<usize> {
        self.read_shared(path, offset, buf).unwrap_or(Err(errno::EIO))
    }

    /// [2.2.0] La lectura no modifica el volumen (sólo las cachés, con sus
    /// cerrojos): con el VFS compartido, varias CPU leen a la vez.
    fn read_shared(&self, path: &str, offset: u64, buf: &mut [u8]) -> Option<FsResult<usize>> {
        let t0 = p_tsc();
        let r = self.read_timed(path, offset, buf);
        p_add(&profile::READS, 1);
        p_add(&profile::READ_CYCLES, p_tsc().wrapping_sub(t0));
        Some(r)
    }

    /// [T-073] Por inodo (descriptores con la identidad guardada al abrir):
    /// sin resolver ninguna ruta; lectura simultánea como `read_shared`.
    fn read_by_ino(&self, ino: u64, offset: u64, buf: &mut [u8]) -> Option<FsResult<usize>> {
        self.read_ino(ino, offset, buf)
    }

    fn write_by_ino(&mut self, ino: u64, offset: u64, data: &[u8]) -> Option<FsResult<usize>> {
        self.write_ino(ino, offset, data)
    }

    fn metadata_by_ino(&self, ino: u64) -> Option<FsResult<Metadata>> {
        self.metadata_ino(ino)
    }

    fn write(&mut self, path: &str, offset: u64, data: &[u8]) -> FsResult<usize> {
        let t0 = p_tsc();
        let r = self.in_batch(|s| s.write_batch(path, offset, data));
        p_add(&profile::WRITES, 1);
        p_add(&profile::WRITE_CYCLES, p_tsc().wrapping_sub(t0));
        r
    }

    fn create(&mut self, path: &str, mode: u32) -> FsResult<()> { self.in_batch(|s| s.create_batch(path, mode)) }

    fn truncate(&mut self, path: &str, length: u64) -> FsResult<()> {
        let t0 = p_tsc();
        let r = self.in_batch(|s| s.truncate_batch(path, length));
        p_add(&profile::TRUNCATE_CYCLES, p_tsc().wrapping_sub(t0));
        r
    }

    fn unlink(&mut self, path: &str) -> FsResult<()> { self.in_batch(|s| s.unlink_batch(path)) }

    fn mkdir(&mut self, path: &str, mode: u32) -> FsResult<()> { self.in_batch(|s| s.mkdir_batch(path, mode)) }

    /// [D-Bus] Nodo S_IFSOCK real: sin el, un cliente no puede descubrir el
    /// socket por su ruta y `ls /tmp` no muestra nada aunque haya bind().
    fn create_socket_node(&mut self, path: &str, mode: u32) -> FsResult<bool> { self.in_batch(|s| s.create_socket_node_batch(path, mode)) }

    fn rmdir(&mut self, path: &str) -> FsResult<()> { self.in_batch(|s| s.rmdir_batch(path)) }

    fn read_dir(&self, path: &str) -> FsResult<Vec<DirEntry>> {
        let (_num, dir) = self.resolve(path)?;
        if !dir.is_dir() { return Err(errno::ENOTDIR); }
        let mut raw_entries: Vec<(u32, String)> = Vec::new();
        self.walk_dir(&dir, &mut |ino, _t, n| {
            if n != b"." && n != b".." {
                if let Ok(s) = core::str::from_utf8(n) { raw_entries.push((ino, String::from(s))); }
            }
            true
        })?;
        let mut output = Vec::with_capacity(raw_entries.len());
        for (ino, name) in raw_entries {
            let i = self.read_inode(ino)?;
            output.push(DirEntry { name, mode: i.mode as u32, size: i.size(), ino: ino as u64 });
        }
        Ok(output)
    }

    fn rename(&mut self, source: &str, dest: &str) -> FsResult<()> { self.in_batch(|s| s.rename_batch(source, dest)) }

    fn symlink(&mut self, dest: &str, path: &str) -> FsResult<()> { self.in_batch(|s| s.symlink_batch(dest, path)) }

    fn readlink(&self, path: &str) -> FsResult<String> {
        let (_num, ino) = self.resolve_with(path, false)?;
        if !ino.is_lnk() { return Err(errno::EINVAL); }
        self.link_target(&ino)
    }

    fn symlink_metadata(&self, path: &str) -> FsResult<Metadata> {
        let (num, ino) = self.resolve_with(path, false)?;
        Ok(self.metadata_of(num, &ino))
    }

    fn chmod(&mut self, path: &str, mode: u32) -> FsResult<()> { self.in_batch(|s| s.chmod_batch(path, mode)) }

    fn chown(&mut self, path: &str, uid: u32, gid: u32) -> FsResult<()> { self.in_batch(|s| s.chown_batch(path, uid, gid)) }
    fn set_times(&mut self, path: &str, atime: Option<u64>, mtime: Option<u64>, follow: bool) -> FsResult<()> { self.in_batch(|s| s.set_times_batch(path, atime, mtime, follow)) }

    fn link(&mut self, existing: &str, new_path: &str) -> FsResult<()> { self.in_batch(|s| s.link_batch(existing, new_path)) }

    fn sync(&mut self) -> FsResult<()> {
        self.flush_now()
    }

    fn sync_file(&mut self) -> FsResult<()> {
        self.flush_with(false)
    }

    fn flush_due(&mut self, now: u64) -> Option<u64> {
        if self.dirty_since == 0 { return None; }
        let due = self.dirty_since + deadline();
        if now < due { return Some(due); }
        DEFERRED_FLUSHES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        match self.flush_now() {
            Ok(()) => None,
            Err(_) => {
                // Se reintenta con el siguiente plazo; el error ya salió por la serie.
                self.dirty_since = now.max(1);
                Some(now + deadline())
            }
        }
    }

    fn flush_pending(&self) -> bool { self.dirty_since != 0 }

    fn drop_block_cache(&mut self) { self.cache.lock().drop_all(); self.forget_paths(); }

    fn block_cache(&self) -> Option<(u64, u64, usize)> {
        let (a, f, _, bytes) = self.cache_stats();
        Some((a, f, bytes))
    }

    /// Verificador real: (1) recuenta los mapas de bits de bloques e inodos y
    /// los contrasta con los contadores de cada grupo y del superbloque;
    /// (2) recorre el árbol desde la raíz y comprueba que el conjunto de inodos
    /// alcanzables coincide con el mapa de inodos, que los enlaces de cada
    /// directorio cuadran y que ningún bloque de datos está marcado libre.
    fn verify(&mut self) -> FsResult<VerifyReport> {
        let mut inf = VerifyReport::default();
        let mut block_bitmap = alloc::vec![0u8; self.bs as usize];
        let mut inode_bitmap = alloc::vec![0u8; self.bs as usize];
        let mut free_blocks_total = 0u32;
        let mut free_inodes_total = 0u32;
        let mut block_bits: Vec<u8> = Vec::new();
        let mut inode_bits: Vec<u8> = Vec::new();
        for g in 0..self.groups {
            self.read_block(self.gd(g, 0), &mut block_bitmap)?;
            self.read_block(self.gd(g, 4), &mut inode_bitmap)?;
            let nb = self.blocks_per_group(g) as usize;
            let mut lb = 0u32;
            for i in 0..nb { if block_bitmap[i / 8] & (1 << (i % 8)) == 0 { lb += 1; } }
            let mut li = 0u32;
            for i in 0..self.ipg as usize { if inode_bitmap[i / 8] & (1 << (i % 8)) == 0 { li += 1; } }
            if lb != self.gd(g, 12) { inf.inconsistencies.push(alloc::format!("grupo {}: bloques libres mapa={} descriptor={}", g, lb, self.gd(g, 12))); }
            if li != self.gd(g, 14) { inf.inconsistencies.push(alloc::format!("grupo {}: inodos libres mapa={} descriptor={}", g, li, self.gd(g, 14))); }
            free_blocks_total += lb; free_inodes_total += li;
            block_bits.extend_from_slice(&block_bitmap[..(self.bpg as usize + 7) / 8]);
            inode_bits.extend_from_slice(&inode_bitmap[..(self.ipg as usize + 7) / 8]);
            inf.blocks_checked += nb as u64;
        }
        if free_blocks_total != self.sb_free_blocks() { inf.inconsistencies.push(alloc::format!("superbloque: bloques libres {} frente a {} contados", self.sb_free_blocks(), free_blocks_total)); }
        if free_inodes_total != self.sb_free_inodes() { inf.inconsistencies.push(alloc::format!("superbloque: inodos libres {} frente a {} contados", self.sb_free_inodes(), free_inodes_total)); }
        let block_bit = |b: u32| -> bool {
            let r = b - self.first_data_block; let g = r / self.bpg; let i = (r % self.bpg) as usize;
            let base = (g as usize) * ((self.bpg as usize + 7) / 8);
            block_bits.get(base + i / 8).map(|x| x & (1 << (i % 8)) != 0).unwrap_or(false)
        };
        let inode_bit = |n: u32| -> bool {
            let g = (n - 1) / self.ipg; let i = ((n - 1) % self.ipg) as usize;
            let base = (g as usize) * ((self.ipg as usize + 7) / 8);
            inode_bits.get(base + i / 8).map(|x| x & (1 << (i % 8)) != 0).unwrap_or(false)
        };
        // Recorrido del árbol.
        let mut reached: Vec<u32> = Vec::new();
        let mut links_count: Vec<(u32, u32)> = Vec::new(); // (ino, referencias vistas)
        let mut stack: Vec<u32> = alloc::vec![ROOT_INO];
        let count = |v: &mut Vec<(u32, u32)>, n: u32| { if let Some(e) = v.iter_mut().find(|e| e.0 == n) { e.1 += 1; } else { v.push((n, 1)); } };
        count(&mut links_count, ROOT_INO); // ".." de la raíz apunta a sí misma: se cuenta abajo
        while let Some(d) = stack.pop() {
            if reached.contains(&d) { continue; }
            reached.push(d);
            let ino = self.read_inode(d)?;
            inf.inodes_checked += 1;
            if !inode_bit(d) { inf.inconsistencies.push(alloc::format!("inodo {} en uso pero libre en el mapa", d)); }
            // bloques del inodo marcados en uso
            let nb = ((ino.size() + self.bs as u64 - 1) / self.bs as u64) as u32;
            if !ino.fast_symlink() {
                for lb in 0..nb {
                    let b = self.map_block(&ino, lb)?;
                    if b != 0 && !block_bit(b) { inf.inconsistencies.push(alloc::format!("inodo {}: bloque {} en uso pero libre en el mapa", d, b)); }
                }
            }
            if ino.is_dir() {
                let mut children: Vec<(u32, bool)> = Vec::new();
                let mut seen_dot = 0;
                self.walk_dir(&ino, &mut |n, _t, name| {
                    if name == b"." { seen_dot += 1; if n != d { children.push((0, false)); } }
                    else if name == b".." { seen_dot += 1; children.push((n, true)); }
                    else { children.push((n, false)); }
                    true
                })?;
                if seen_dot != 2 { inf.inconsistencies.push(alloc::format!("directorio {}: faltan '.' o '..'", d)); }
                for (n, is_pp) in children {
                    if n == 0 { inf.inconsistencies.push(alloc::format!("directorio {}: '.' no apunta a si mismo", d)); continue; }
                    if is_pp { if d != ROOT_INO { count(&mut links_count, n); } continue; }
                    count(&mut links_count, n);
                    let h = self.read_inode(n)?;
                    if h.is_dir() { stack.push(n); } else if !reached.contains(&n) {
                        reached.push(n);
                        inf.inodes_checked += 1;
                        if !inode_bit(n) { inf.inconsistencies.push(alloc::format!("inodo {} en uso pero libre en el mapa", n)); }
                        if !h.fast_symlink() {
                            let nbh = ((h.size() + self.bs as u64 - 1) / self.bs as u64) as u32;
                            for lb in 0..nbh.min(12 + self.pointers_per_block() * 2) {
                                let b = self.map_block(&h, lb)?;
                                if b != 0 && !block_bit(b) { inf.inconsistencies.push(alloc::format!("inodo {}: bloque {} en uso pero libre en el mapa", n, b)); }
                            }
                        }
                    }
                }
            }
        }
        // Contadores de enlaces (directorios: 1 por entrada + 1 por "." + 1 por cada hijo "..").
        for (n, refs) in &links_count {
            let i = self.read_inode(*n)?;
            let expected = if i.is_dir() { refs + 1 } else { *refs };
            if expected != i.links_count as u32 { inf.inconsistencies.push(alloc::format!("inodo {}: enlaces {} pero {} referencias", n, i.links_count, expected)); }
        }
        // Inodos marcados en uso que nadie alcanza (salvo los reservados < primer_inodo).
        let mut orphans = 0u32;
        for n in self.first_ino..=self.inodes_total {
            if inode_bit(n) && !reached.contains(&n) { orphans += 1; }
        }
        if orphans > 0 { inf.inconsistencies.push(alloc::format!("{} inodos marcados en uso sin entrada de directorio", orphans)); }
        Ok(inf)
    }

    fn space_usage(&self) -> (u64, u64, u32) {
        (self.sb_free_blocks() as u64, self.blocks_total as u64, self.bs)
    }
}
