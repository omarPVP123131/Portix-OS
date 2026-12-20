//! Montaje de ext2: superbloque, comprobaciones y volcado del superbloque y los descriptores.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

impl Ext2 {
    // ─── Montaje ───────────────────────────────────────────────────────────

    pub fn montar(lba_base: u64, sectores: u64) -> Result<Ext2, &'static str> {
        Self::montar_en(0, lba_base, sectores)
    }

    /// Montaje de lectura y escritura, estricto (la raíz y /usr/local): con
    /// características que no sabe mantener, no monta.
    pub fn montar_en(device_id: usize, lba_base: u64, sectores: u64) -> Result<Ext2, &'static str> {
        Self::montar_con(device_id, lba_base, sectores, false, false).map(|(fs, _)| fs).map_err(|r| match r {
            Rechazo::Fijo(m) => m,
            Rechazo::Incompat(_) => "caracteristicas incompat desconocidas (¿ext3/ext4?)",
            Rechazo::RoCompat(_) => "caracteristicas ro_compat no mantenibles",
        })
    }

    /// [T-090] Montaje de `mount(2)`. `solo_lectura`: `MS_RDONLY`, no se
    /// escribe nada (tampoco el contador de montajes del superbloque).
    /// `ro_auto`: con características `ro_compat` desconocidas monta de solo
    /// lectura en vez de fallar (se pueden leer, no mantener), y devuelve el
    /// motivo para `mountinfo`.
    pub fn montar_con(device_id: usize, lba_base: u64, sectores: u64, solo_lectura: bool, ro_auto: bool)
        -> Result<(Ext2, Option<String>), Rechazo> {
        let mut sb = alloc::vec![0u8; 1024];
        let ok = registry::with_device(device_id, |d| match d {
            Some(d) => d.read_sectors(lba_base + 2, 2, &mut sb).is_ok(),
            None => false,
        });
        use Rechazo::Fijo;
        if !ok { return Err(Fijo("no se pudo leer el superbloque")); }
        if rd16(&sb, 56) != MAGIA { return Err(Fijo("no hay ext2: falta la firma 0xEF53 del superbloque")); }
        let rev = rd32(&sb, 76);
        let log_bs = rd32(&sb, 24);
        if log_bs > 2 { return Err(Fijo("tamaño de bloque no soportado")); }
        let bs = 1024u32 << log_bs;
        let (incompat, ro_compat) = if rev >= 1 { (rd32(&sb, 96), rd32(&sb, 100)) } else { (0, 0) };
        if incompat & !INCOMPAT_FILETYPE != 0 { return Err(Rechazo::Incompat(incompat & !INCOMPAT_FILETYPE)); }
        let ro_desconocidas = ro_compat & !(ROCOMPAT_SPARSE_SUPER | ROCOMPAT_LARGE_FILE);
        let mut motivo_ro = None;
        if ro_desconocidas != 0 && !solo_lectura {
            if !ro_auto { return Err(Rechazo::RoCompat(ro_desconocidas)); }
            motivo_ro = Some(alloc::format!("ro_compat desconocidas: {}", nombrar(ro_desconocidas, &NOMBRES_ROCOMPAT)));
        }
        let solo_lectura = solo_lectura || motivo_ro.is_some();
        let tam_inodo = if rev >= 1 { rd16(&sb, 88) as usize } else { 128 };
        if tam_inodo < 128 || tam_inodo as u32 > bs { return Err(Fijo("tamaño de inodo invalido")); }
        let bloques_total = rd32(&sb, 4);
        let bpg = rd32(&sb, 32);
        let ipg = rd32(&sb, 40);
        if bpg == 0 || ipg == 0 || bloques_total == 0 { return Err(Fijo("geometria invalida")); }
        if (bloques_total as u64) * (bs as u64) > sectores * 512 { return Err(Fijo("el volumen excede la particion")); }
        let primer_dato = rd32(&sb, 20);
        let grupos = (bloques_total - primer_dato + bpg - 1) / bpg;
        let gdt_bloques = (grupos * 32 + bs - 1) / bs;
        let mut fs = Ext2 {
            device_id,
            cache: crate::arch::spinlock::Spinlock::new(CacheBloques::nueva(bs as usize)),
            prefijo: String::new(), lba_base, sectores, bs, sb, gdt: alloc::vec![0u8; (gdt_bloques * bs) as usize],
            bloques_total, inodos_total: 0, bpg, ipg, primer_dato, tam_inodo, grupos,
            primer_inodo: if rev >= 1 { 11 } else { 11 },
            con_filetype: incompat & INCOMPAT_FILETYPE != 0,
            sparse: ro_compat & ROCOMPAT_SPARSE_SUPER != 0,
            sucio: false,
            respaldos_pendientes: false,
            ultimo_volcado: 0,
            rutas: crate::arch::spinlock::Spinlock::new(PathCache::new()),
            lote: crate::arch::spinlock::Spinlock::new(Some(alloc::collections::BTreeMap::new())),
            en_operacion: 0,
            sucio_desde: 0,
            pista: alloc::vec![0u32; grupos as usize],
            solo_lectura,
        };
        fs.inodos_total = rd32(&fs.sb, 0);
        if rev >= 1 { fs.primer_inodo = rd32(&fs.sb, 84).max(11); }
        let gdt_ini = primer_dato + 1;
        for i in 0..gdt_bloques {
            let o = (i * bs) as usize;
            let mut tmp = alloc::vec![0u8; bs as usize];
            fs.leer_bloque(gdt_ini + i, &mut tmp).map_err(|_| Fijo("no se pudo leer la tabla de grupos"))?;
            fs.gdt[o..o + bs as usize].copy_from_slice(&tmp);
        }
        // [T-090] De solo lectura no se escribe nada, como Linux con `ro`.
        if fs.solo_lectura { return Ok((fs, motivo_ro)); }
        // Estado: montado (como hace Linux: mnt_count+1, mtime). `state` se
        // deja en 1 (limpio) porque toda operación confirma antes de volver.
        let mnt = rd16(&fs.sb, 52).wrapping_add(1);
        wr16(&mut fs.sb, 52, mnt);
        wr32(&mut fs.sb, 44, ahora());
        fs.sucio = true;
        fs.volcar_ahora().map_err(|_| Fijo("no se pudo escribir el superbloque (¿disco de solo lectura?)"))?;
        Ok((fs, None))
    }

    fn tiene_super(&self, g: u32) -> bool {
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
    pub(super) fn confirmar(&mut self) -> Resultado<()> {
        self.armar_volcado();
        Ok(())
    }

    /// Vuelca lo pendiente: superbloque y GDT (primario y copias) si cambiaron
    /// los contadores, los bloques sucios y la caché de escritura del disco.
    pub(super) fn volcar_ahora(&mut self) -> Resultado<()> { self.volcar_con(true) }

    /// [2.2.0] `respaldos = false` (fsync) escribe sólo el superbloque y la
    /// GDT primarios: con bloques de 4 KiB en 2 GiB eran 6 superbloques (cada
    /// uno una lectura y una escritura al disco) y 6 GDT, 10,6 ms de los 11 de
    /// un `fsync` con KVM (run 47483081200). Linux tampoco actualiza las copias
    /// en marcha, y e2fsck no compara con ellas los contadores de libres ni la
    /// hora, que es lo único que cambia aquí. Las copias se ponen al día en el
    /// siguiente `sync`, volcado diferido, desmontaje o apagado.
    pub(super) fn volcar_con(&mut self, respaldos: bool) -> Resultado<()> {
        let t0 = p_tsc();
        let r = self.volcar_ahora_medido(respaldos);
        p_sumar(&perfil::VOLCADOS, 1);
        p_sumar(&perfil::CICLOS_VOLCADO, p_tsc().wrapping_sub(t0));
        r
    }

    fn volcar_ahora_medido(&mut self, respaldos: bool) -> Resultado<()> {
        self.ultimo_volcado = crate::time::pit::ticks();
        // [T-090] De solo lectura no hay nada que volcar ni que pedir al disco.
        if self.solo_lectura { self.sucio_desde = 0; return Ok(()); }
        let con_respaldos = respaldos && (self.sucio || self.respaldos_pendientes);
        if !self.sucio && !con_respaldos {
            self.vaciar_lote()?;
            self.vaciar_cache_disco()?;
            self.sucio_desde = 0;
            return Ok(());
        }
        if self.sucio { wr32(&mut self.sb, 48, ahora()); }
        let gdt_bloques = (self.gdt.len() as u32) / self.bs;
        for g in 0..self.grupos {
            if !self.tiene_super(g) { continue; }
            if g == 0 && !self.sucio { continue; }      // el primario ya está al día
            if g != 0 && !con_respaldos { continue; }   // copia: en el próximo volcado completo
            let ini = self.primer_dato + g * self.bpg;
            if g == 0 {
                self.escribir_bytes(1024, &self.sb)?;
            } else {
                let mut sbg = self.sb.clone();
                wr16(&mut sbg, 90, g as u16); // s_block_group_nr
                self.escribir_bytes(ini as u64 * self.bs as u64, &sbg)?;
            }
            for i in 0..gdt_bloques {
                let o = (i * self.bs) as usize;
                self.escribir_bloque(ini + 1 + i, &self.gdt[o..o + self.bs as usize])?;
            }
        }
        self.vaciar_lote()?; // [2.1.1] antes del FLUSH CACHE del disco
        self.vaciar_cache_disco()?;
        self.respaldos_pendientes = !con_respaldos && (self.sucio || self.respaldos_pendientes);
        self.sucio = false;
        self.sucio_desde = 0;
        Ok(())
    }
}
