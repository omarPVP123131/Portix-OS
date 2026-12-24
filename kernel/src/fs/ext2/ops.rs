//! Operaciones de ext2 que modifican el volumen, dentro de un lote de escrituras.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

// ─── Contrato ──────────────────────────────────────────────────────────────


/// [2.1.1] Operaciones que modifican el volumen. El contrato las llama a
/// través de envolturas que abren un lote de escrituras (ver `in_batch`).
impl Ext2 {
    pub(super) fn write_batch(&mut self, path: &str, offset: u64, data: &[u8]) -> FsResult<usize> {
        let (num, ino) = self.resolve(path)?;
        self.write_ino_batch(num, ino, offset, data)
    }

    /// [T-073, RFC-0008] Escritura POR NÚMERO DE INODO, sin resolver ninguna
    /// ruta: la identidad la guardó el descriptor al abrir. `None`: el número
    /// no cabe en ext2 (el llamante cae al camino por ruta). Un inodo
    /// liberado (borrado mientras estaba abierto) da `ENOENT`.
    pub fn write_ino(&mut self, ino_num: u64, offset: u64, data: &[u8]) -> Option<FsResult<usize>> {
        if ino_num == 0 || ino_num > u32::MAX as u64 { return None; }
        if self.read_only { return Some(Err(errno::EROFS)); }
        Some(self.in_batch(|s| {
            let ino = s.read_inode(ino_num as u32)?;
            if ino.links_count == 0 || ino.mode == 0 { return Err(errno::ENOENT); }
            s.write_ino_batch(ino_num as u32, ino, offset, data)
        }))
    }

    /// [T-073] El cuerpo de la escritura con el inodo ya resuelto.
    pub(super) fn write_ino_batch(&mut self, num: u32, mut ino: Inode, offset: u64, data: &[u8]) -> FsResult<usize> {
        if ino.is_dir() { return Err(errno::EISDIR); }
        if !ino.is_reg() { return Err(errno::EINVAL); }
        let mut done = 0usize;
        let mut block = alloc::vec![0u8; self.bs as usize];
        let result: FsResult<()> = (|| {
            while done < data.len() {
                let pos = offset + done as u64;
                if pos >= (u32::MAX as u64) << 1 { return Err(errno::EFBIG); }
                let lb = (pos / self.bs as u64) as u32;
                let o = (pos % self.bs as u64) as usize;
                let n = (self.bs as usize - o).min(data.len() - done);
                let ta = p_tsc();
                let b = self.map_or_alloc(num, &mut ino, lb);
                p_add(&profile::ALLOC_CYCLES, p_tsc().wrapping_sub(ta));
                let b = b?;
                if n == self.bs as usize {
                    // [2.2.0] Bloque entero: directo de los datos, sin pasar por `bloque`.
                    self.write_block(b, &data[done..done + n])?;
                } else {
                    self.read_block(b, &mut block)?;
                    block[o..o + n].copy_from_slice(&data[done..done + n]);
                    self.write_block(b, &block)?;
                }
                done += n;
            }
            Ok(())
        })();
        let end = offset + done as u64;
        if end > ino.size() { ino.size = end as u32; ino.size_high = (end >> 32) as u32; }
        ino.mtime = now(); ino.ctime = ino.mtime;
        self.write_inode(num, &ino)?;
        self.commit()?;
        match result { Ok(()) => Ok(done), Err(e) if done > 0 => { let _ = e; Ok(done) } Err(e) => Err(e) }
    }
    pub(super) fn create_batch(&mut self, path: &str, mode: u32) -> FsResult<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        let perm = if mode & 0o7777 == 0 { 0o644 } else { (mode & 0o7777) as u16 };
        // [T-001] El contrato admite el tipo en `mode`: sin tipo (open O_CREAT) o
        // S_IFREG -> fichero regular; S_IFIFO -> tubería con nombre persistente
        // (inodo sin bloques, d_type FIFO; `open` la enruta a la tubería).
        // Dispositivos (char/block) requieren rdev y no se admiten: EPERM.
        let kind = match (mode & 0o170000) as u16 {
            0 | S_IFREG => S_IFREG,
            S_IFIFO => S_IFIFO,
            _ => return Err(errno::EPERM),
        };
        self.create_node(path, kind | perm)?;
        self.commit()
    }
    pub(super) fn truncate_batch(&mut self, path: &str, length: u64) -> FsResult<()> {
        let (num, mut ino) = self.resolve(path)?;
        if ino.is_dir() { return Err(errno::EISDIR); }
        if !ino.is_reg() { return Err(errno::EINVAL); }
        if length >= (u32::MAX as u64) << 1 { return Err(errno::EFBIG); }
        let actual = ino.size();
        if length < actual {
            let from = ((length + self.bs as u64 - 1) / self.bs as u64) as u32;
            self.free_from(&mut ino, from)?;
            // Cero en la cola del último bloque parcial (lo que `read` devolvería).
            let o = (length % self.bs as u64) as usize;
            if o != 0 {
                let b = self.map_block(&ino, (length / self.bs as u64) as u32)?;
                if b != 0 {
                    let mut block = alloc::vec![0u8; self.bs as usize];
                    self.read_block(b, &mut block)?;
                    for x in block[o..].iter_mut() { *x = 0; }
                    self.write_block(b, &block)?;
                }
            }
        }
        ino.size = length as u32; ino.size_high = (length >> 32) as u32;
        ino.mtime = now(); ino.ctime = ino.mtime;
        self.write_inode(num, &ino)?;
        self.commit()
    }
    pub(super) fn unlink_batch(&mut self, path: &str) -> FsResult<()> {
        let (pnum, mut parent, name) = self.resolve_parent(path)?;
        let num = self.lookup(&parent, name)?.ok_or(errno::ENOENT)?;
        let mut ino = self.read_inode(num)?;
        if ino.is_dir() { return Err(errno::EISDIR); }
        // [2.2.0] Sólo las rutas que llevan a este inodo, no la caché entera:
        // un fichero que no es directorio no está en medio de ninguna otra.
        self.routes.lock().forget_inode(num);
        self.remove_entry(pnum, &mut parent, name)?;
        ino.links_count = ino.links_count.saturating_sub(1);
        if ino.links_count == 0 { self.destroy_inode(num, &mut ino)?; } else { ino.ctime = now(); self.write_inode(num, &ino)?; }
        self.commit()
    }
    pub(super) fn mkdir_batch(&mut self, path: &str, mode: u32) -> FsResult<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        if self.relative(path)? == "/" { return Err(errno::EEXIST); }
        let perm = if mode & 0o7777 == 0 { 0o755 } else { (mode & 0o7777) as u16 };
        let name = String::from(self.resolve_parent(path)?.2);
        let (num, mut ino, pnum, mut parent) = self.create_node(path, S_IFDIR | perm)?;
        // Bloque inicial con "." y "..".
        let b = match self.map_or_alloc(num, &mut ino, 0) {
            Ok(b) => b,
            Err(e) => { let _ = self.remove_entry(pnum, &mut parent, &name); let _ = self.free_inode(num, true); let _ = self.commit(); return Err(e); }
        };
        let mut buf = alloc::vec![0u8; self.bs as usize];
        wr32(&mut buf, 0, num); wr16(&mut buf, 4, 12); buf[6] = 1; buf[7] = if self.has_filetype { KIND_DIR } else { 0 }; buf[8] = b'.';
        wr32(&mut buf, 12, pnum); wr16(&mut buf, 16, (self.bs - 12) as u16); buf[18] = 2; buf[19] = buf[7]; buf[20] = b'.'; buf[21] = b'.';
        self.write_block(b, &buf)?;
        ino.size = self.bs; ino.links_count = 2;
        self.write_inode(num, &ino)?;
        parent.links_count += 1; parent.ctime = now();
        self.write_inode(pnum, &parent)?;
        self.commit()
    }
    pub(super) fn create_socket_node_batch(&mut self, path: &str, mode: u32) -> FsResult<bool> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        // [T-223] Los permisos llegan con la umask ya aplicada (antes, 0777 fijo).
        match self.create_node(path, S_IFSOCK | (mode & 0o7777) as u16) {
            Ok(_) => Ok(true),
            Err(e) if e == errno::EEXIST => Ok(false),
            Err(e) => Err(e),
        }
    }
    pub(super) fn rmdir_batch(&mut self, path: &str) -> FsResult<()> {
        self.forget_paths();
        if self.relative(path)? == "/" { return Err(errno::EPERM); }
        let (pnum, mut parent, name) = self.resolve_parent(path)?;
        let num = self.lookup(&parent, name)?.ok_or(errno::ENOENT)?;
        let mut ino = self.read_inode(num)?;
        if !ino.is_dir() { return Err(errno::ENOTDIR); }
        if !self.dir_is_empty(&ino)? { return Err(errno::ENOTEMPTY); }
        self.remove_entry(pnum, &mut parent, name)?;
        parent.links_count = parent.links_count.saturating_sub(1);
        self.write_inode(pnum, &parent)?;
        self.destroy_inode(num, &mut ino)?;
        self.commit()
    }
    pub(super) fn rename_batch(&mut self, source: &str, dest: &str) -> FsResult<()> {
        self.forget_paths();
        let (po, mut parent_o, name_o) = self.resolve_parent(source)?;
        let num = self.lookup(&parent_o, name_o)?.ok_or(errno::ENOENT)?;
        let ino = self.read_inode(num)?;
        let (pd, mut parent_d, name_d) = self.resolve_parent(dest)?;
        if ino.is_dir() {
            // No se puede mover un directorio dentro de sí mismo.
            let ro = self.relative(source)?; let rd = self.relative(dest)?;
            if rd.starts_with(ro) && rd[ro.len()..].starts_with('/') { return Err(errno::EINVAL); }
        }
        if let Some(existing) = self.lookup(&parent_d, name_d)? {
            if existing == num { return Ok(()); }
            let mut ex = self.read_inode(existing)?;
            if ex.is_dir() {
                if !ino.is_dir() { return Err(errno::EISDIR); }
                if !self.dir_is_empty(&ex)? { return Err(errno::ENOTEMPTY); }
                self.remove_entry(pd, &mut parent_d, name_d)?;
                parent_d.links_count = parent_d.links_count.saturating_sub(1);
                self.destroy_inode(existing, &mut ex)?;
            } else {
                if ino.is_dir() { return Err(errno::ENOTDIR); }
                self.remove_entry(pd, &mut parent_d, name_d)?;
                ex.links_count = ex.links_count.saturating_sub(1);
                if ex.links_count == 0 { self.destroy_inode(existing, &mut ex)?; } else { self.write_inode(existing, &ex)?; }
            }
        }
        let kind = self.entry_kind(ino.mode);
        self.add_entry(pd, &mut parent_d, name_d, num, kind)?;
        if po == pd { parent_o = self.read_inode(po)?; }
        self.remove_entry(po, &mut parent_o, name_o)?;
        if ino.is_dir() && po != pd {
            self.set_parent(&ino, pd)?;
            parent_o.links_count = parent_o.links_count.saturating_sub(1);
            self.write_inode(po, &parent_o)?;
            let mut pdn = self.read_inode(pd)?;
            pdn.links_count += 1;
            self.write_inode(pd, &pdn)?;
        } else if po == pd {
            // `remove_entry` ya escribió `parent_o`; nada más.
        } else {
            self.write_inode(po, &parent_o)?;
        }
        self.commit()
    }
    pub(super) fn symlink_batch(&mut self, dest: &str, path: &str) -> FsResult<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        if dest.is_empty() || dest.len() > self.bs as usize { return Err(errno::ENAMETOOLONG); }
        let (num, mut ino, _p, _pi) = self.create_node(path, S_IFLNK | 0o777)?;
        if dest.len() < 60 {
            let mut raw = [0u8; 60];
            raw[..dest.len()].copy_from_slice(dest.as_bytes());
            for i in 0..15 { ino.block[i] = rd32(&raw, i * 4); }
        } else {
            let b = self.map_or_alloc(num, &mut ino, 0)?;
            let mut buf = alloc::vec![0u8; self.bs as usize];
            buf[..dest.len()].copy_from_slice(dest.as_bytes());
            self.write_block(b, &buf)?;
        }
        ino.size = dest.len() as u32;
        self.write_inode(num, &ino)?;
        self.commit()
    }
    pub(super) fn chmod_batch(&mut self, path: &str, mode: u32) -> FsResult<()> {
        let (num, mut ino) = self.resolve(path)?;
        ino.mode = (ino.mode & S_IFMT) | (mode as u16 & 0o7777);
        ino.ctime = now();
        self.write_inode(num, &ino)?;
        self.commit()
    }
    pub(super) fn chown_batch(&mut self, path: &str, uid: u32, gid: u32) -> FsResult<()> {
        let (num, mut ino) = self.resolve(path)?;
        // ext2 rev1 guarda 16 bits (los altos viven en osd2; no los usamos).
        if uid != u32::MAX { if uid > 0xFFFF { return Err(errno::EINVAL); } ino.uid = uid as u16; }
        if gid != u32::MAX { if gid > 0xFFFF { return Err(errno::EINVAL); } ino.gid = gid as u16; }
        // POSIX: chown borra setuid/setgid de ficheros regulares.
        if ino.is_reg() { ino.mode &= !0o6000; }
        ino.ctime = now();
        self.write_inode(num, &ino)?;
        self.commit()
    }
    /// [T-172] utimensat(2): el inodo guarda segundos de 32 bits sin signo
    /// (ext2 rev1, hasta 2106); fuera de rango, EINVAL sin tocar nada.
    pub(super) fn set_times_batch(&mut self, path: &str, atime: Option<u64>, mtime: Option<u64>, follow: bool) -> FsResult<()> {
        let (num, mut ino) = self.resolve_with(path, follow)?;
        if atime.map_or(false, |t| t > u32::MAX as u64) || mtime.map_or(false, |t| t > u32::MAX as u64) {
            return Err(errno::EINVAL);
        }
        if let Some(t) = atime { ino.atime = t as u32; }
        if let Some(t) = mtime { ino.mtime = t as u32; }
        ino.ctime = now();
        self.write_inode(num, &ino)?;
        self.commit()
    }
    pub(super) fn link_batch(&mut self, existing: &str, new_path: &str) -> FsResult<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        let (num, mut ino) = self.resolve_with(existing, false)?; // link(2) no sigue el enlace final
        if ino.is_dir() { return Err(errno::EPERM); }
        if ino.links_count == u16::MAX { return Err(errno::EMLINK); }
        let (pnum, mut parent, name) = self.resolve_parent(new_path)?;
        if self.lookup(&parent, name)?.is_some() { return Err(errno::EEXIST); }
        let name = String::from(name);
        let kind = if ino.is_lnk() { KIND_LNK } else { KIND_REG };
        self.add_entry(pnum, &mut parent, &name, num, kind)?;
        ino.links_count += 1;
        ino.ctime = now();
        self.write_inode(num, &ino)?;
        self.commit()
    }
}

// [2.2.0] `concurrent_metadata`: Ext2 debe ser `Sync` (cachés de bloques
// y rutas con cerrojo propio); si deja de serlo, esto no compila.
const _: () = { const fn is_sync<T: Sync>() {} is_sync::<Ext2>() };
