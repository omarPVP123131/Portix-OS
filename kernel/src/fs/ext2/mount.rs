//! Montaje de ext2: superbloque, comprobaciones y volcado del superbloque y los descriptores.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

impl Ext2 {
    // ─── Montaje ───────────────────────────────────────────────────────────

    pub fn mount(lba_base: u64, sectors: u64) -> Result<Ext2, &'static str> {
        Self::mount_on(0, lba_base, sectors)
    }

    /// Montaje de lectura y escritura, estricto (la raíz y /usr/local): con
    /// características que no sabe mantener, no monta.
    pub fn mount_on(device_id: usize, lba_base: u64, sectors: u64) -> Result<Ext2, &'static str> {
        Self::mount_with(device_id, lba_base, sectors, false, false).map(|(fs, _)| fs).map_err(|r| match r {
            Rejection::Fixed(m) => m,
            Rejection::Incompat(_) => "caracteristicas incompat desconocidas (¿ext3/ext4?)",
            Rejection::RoCompat(_) => "caracteristicas ro_compat no mantenibles",
        })
    }

    /// [T-090] Montaje de `mount(2)`. `read_only`: `MS_RDONLY`, no se
    /// escribe nada (tampoco el contador de montajes del superbloque).
    /// `ro_auto`: con características `ro_compat` desconocidas monta de solo
    /// lectura en vez de fallar (se pueden leer, no mantener), y devuelve el
    /// motivo para `mountinfo`.
    pub fn mount_with(device_id: usize, lba_base: u64, sectors: u64, read_only: bool, ro_auto: bool)
        -> Result<(Ext2, Option<String>), Rejection> {
        let mut sb = alloc::vec![0u8; 1024];
        let ok = registry::with_device(device_id, |d| match d {
            Some(d) => d.read_sectors(lba_base + 2, 2, &mut sb).is_ok(),
            None => false,
        });
        use Rejection::Fixed;
        if !ok { return Err(Fixed("no se pudo leer el superbloque")); }
        if rd16(&sb, 56) != MAGIC { return Err(Fixed("no hay ext2: falta la firma 0xEF53 del superbloque")); }
        let rev = rd32(&sb, 76);
        let log_bs = rd32(&sb, 24);
        if log_bs > 2 { return Err(Fixed("tamaño de bloque no soportado")); }
        let bs = 1024u32 << log_bs;
        let (incompat, ro_compat) = if rev >= 1 { (rd32(&sb, 96), rd32(&sb, 100)) } else { (0, 0) };
        if incompat & !INCOMPAT_FILETYPE != 0 { return Err(Rejection::Incompat(incompat & !INCOMPAT_FILETYPE)); }
        let ro_unknown = ro_compat & !(ROCOMPAT_SPARSE_SUPER | ROCOMPAT_LARGE_FILE);
        let mut ro_reason = None;
        if ro_unknown != 0 && !read_only {
            if !ro_auto { return Err(Rejection::RoCompat(ro_unknown)); }
            ro_reason = Some(alloc::format!("ro_compat desconocidas: {}", name_flags(ro_unknown, &ROCOMPAT_NAMES)));
        }
        let read_only = read_only || ro_reason.is_some();
        let inode_size = if rev >= 1 { rd16(&sb, 88) as usize } else { 128 };
        if inode_size < 128 || inode_size as u32 > bs { return Err(Fixed("tamaño de inodo invalido")); }
        let blocks_total = rd32(&sb, 4);
        let bpg = rd32(&sb, 32);
        let ipg = rd32(&sb, 40);
        if bpg == 0 || ipg == 0 || blocks_total == 0 { return Err(Fixed("geometria invalida")); }
        if (blocks_total as u64) * (bs as u64) > sectors * 512 { return Err(Fixed("el volumen excede la particion")); }
        let first_data_block = rd32(&sb, 20);
        let groups = (blocks_total - first_data_block + bpg - 1) / bpg;
        let gdt_blocks = (groups * 32 + bs - 1) / bs;
        let mut fs = Ext2 {
            device_id,
            cache: crate::arch::spinlock::Spinlock::new(BlockCache::new(bs as usize)),
            prefix: String::new(), lba_base, sectors, bs, sb, gdt: alloc::vec![0u8; (gdt_blocks * bs) as usize],
            blocks_total, inodes_total: 0, bpg, ipg, first_data_block, inode_size, groups,
            first_ino: if rev >= 1 { 11 } else { 11 },
            has_filetype: incompat & INCOMPAT_FILETYPE != 0,
            sparse: ro_compat & ROCOMPAT_SPARSE_SUPER != 0,
            dirty: false,
            backups_pending: false,
            last_flush: 0,
            routes: crate::arch::spinlock::Spinlock::new(PathCache::new()),
            batch: crate::arch::spinlock::Spinlock::new(Some(alloc::collections::BTreeMap::new())),
            in_operation: 0,
            dirty_since: 0,
            hint: alloc::vec![0u32; groups as usize],
            read_only,
        };
        fs.inodes_total = rd32(&fs.sb, 0);
        if rev >= 1 { fs.first_ino = rd32(&fs.sb, 84).max(11); }
        let gdt_ini = first_data_block + 1;
        for i in 0..gdt_blocks {
            let o = (i * bs) as usize;
            let mut tmp = alloc::vec![0u8; bs as usize];
            fs.read_block(gdt_ini + i, &mut tmp).map_err(|_| Fixed("no se pudo leer la tabla de grupos"))?;
            fs.gdt[o..o + bs as usize].copy_from_slice(&tmp);
        }
        // [T-090] De solo lectura no se escribe nada, como Linux con `ro`.
        if fs.read_only { return Ok((fs, ro_reason)); }
        // Estado: montado (como hace Linux: mnt_count+1, mtime). `state` se
        // deja en 1 (limpio) porque toda operación confirma antes de volver.
        let mnt = rd16(&fs.sb, 52).wrapping_add(1);
        wr16(&mut fs.sb, 52, mnt);
        wr32(&mut fs.sb, 44, now());
        fs.dirty = true;
        fs.flush_now().map_err(|_| Fixed("no se pudo escribir el superbloque (¿disco de solo lectura?)"))?;
        Ok((fs, None))
    }

    fn has_superblock(&self, g: u32) -> bool {
        if !self.sparse || g <= 1 { return true; }
        let mut p = 3u32; while p < g { p *= 3; } if p == g { return true; }
        let mut p = 5u32; while p < g { p *= 5; } if p == g { return true; }
        let mut p = 7u32; while p < g { p *= 7; } p == g
    }

    /// Fin de una operación que cambió el volumen.
    ///
    /// [T-012, 89ª] Antes CADA `create`/`write`/`chmod` reescribía las 5 copias
    /// del superbloque y de la GDT y ordenaba un FLUSH CACHE: ~60 ms por fichero
    /// desplegado. Se difería 1 s. [2.2.0] Ahora el superbloque, la GDT y los
    /// bloques se vuelcan juntos, con el plazo del volcado diferido.
    pub(super) fn commit(&mut self) -> FsResult<()> {
        self.arm_flush();
        Ok(())
    }

    /// Vuelca lo pendiente: superbloque y GDT (primario y copias) si cambiaron
    /// los contadores, los bloques sucios y la caché de escritura del disco.
    pub(super) fn flush_now(&mut self) -> FsResult<()> { self.flush_with(true) }

    /// [2.2.0] `backups = false` (fsync) escribe sólo el superbloque y la
    /// GDT primarios: con bloques de 4 KiB en 2 GiB eran 6 superbloques (cada
    /// uno una lectura y una escritura al disco) y 6 GDT, 10,6 ms de los 11 de
    /// un `fsync` con KVM (run 47483081200). Linux tampoco actualiza las copias
    /// en marcha, y e2fsck no compara con ellas los contadores de libres ni la
    /// hora, que es lo único que cambia aquí. Las copias se ponen al día en el
    /// siguiente `sync`, volcado diferido, desmontaje o apagado.
    pub(super) fn flush_with(&mut self, backups: bool) -> FsResult<()> {
        let t0 = p_tsc();
        let r = self.flush_now_timed(backups);
        p_add(&profile::FLUSHES, 1);
        p_add(&profile::FLUSH_CYCLES, p_tsc().wrapping_sub(t0));
        r
    }

    fn flush_now_timed(&mut self, backups: bool) -> FsResult<()> {
        self.last_flush = crate::time::pit::ticks();
        // [T-090] De solo lectura no hay nada que volcar ni que pedir al disco.
        if self.read_only { self.dirty_since = 0; return Ok(()); }
        let with_backups = backups && (self.dirty || self.backups_pending);
        if !self.dirty && !with_backups {
            self.flush_batch()?;
            self.flush_disk_cache()?;
            self.dirty_since = 0;
            return Ok(());
        }
        if self.dirty { wr32(&mut self.sb, 48, now()); }
        let gdt_blocks = (self.gdt.len() as u32) / self.bs;
        for g in 0..self.groups {
            if !self.has_superblock(g) { continue; }
            if g == 0 && !self.dirty { continue; }      // el primario ya está al día
            if g != 0 && !with_backups { continue; }   // copia: en el próximo volcado completo
            let ini = self.first_data_block + g * self.bpg;
            if g == 0 {
                self.write_bytes(1024, &self.sb)?;
            } else {
                let mut sbg = self.sb.clone();
                wr16(&mut sbg, 90, g as u16); // s_block_group_nr
                self.write_bytes(ini as u64 * self.bs as u64, &sbg)?;
            }
            for i in 0..gdt_blocks {
                let o = (i * self.bs) as usize;
                self.write_block(ini + 1 + i, &self.gdt[o..o + self.bs as usize])?;
            }
        }
        self.flush_batch()?; // [2.1.1] antes del FLUSH CACHE del disco
        self.flush_disk_cache()?;
        self.backups_pending = !with_backups && (self.dirty || self.backups_pending);
        self.dirty = false;
        self.dirty_since = 0;
        Ok(())
    }
}
