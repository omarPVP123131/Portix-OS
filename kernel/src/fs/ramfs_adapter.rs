// kernel/src/fs/ramfs_adaptador.rs — [CICLO 51 / lote 1] ramfs bajo el contrato
// `FileSystem`. No cambia el comportamiento de ramfs: traduce su API
// (bool / Result<_, ()> / errno negativo) a errno POSIX positivo y exacto,
// distinguiendo ENOENT, EEXIST, ENOTDIR, EISDIR, ENOTEMPTY y ENOSPC.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use alloc::string::String;
use alloc::vec::Vec;
use super::{errno, DirEntry, VerifyReport, Metadata, FsResult, FileSystem};
use crate::drivers::storage::ramfs::{RamFs, RAMFS_MAX_FILE};

fn trim_path(path: &str) -> &str {
    let c = path.trim_end_matches('/');
    if c.is_empty() { "/" } else { c }
}

fn parent(path: &str) -> &str {
    let c = trim_path(path);
    match c.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &c[..i],
    }
}

impl RamFs {
    fn classify(&self, path: &str) -> Option<(bool, bool)> {
        let idx = self.find(path)?;
        let f = &self.files[idx];
        Some((f.is_dir, f.is_symlink))
    }

    /// [T-180] El errno de una ruta sin nodo, como Linux: ENOTDIR si un
    /// componente intermedio existe y no es directorio (`/tmp/f/sub` con `f`
    /// un fichero), ENOENT si no (antes, ENOENT siempre).
    fn missing_node_errno(&self, path: &str) -> i32 {
        let b = path.as_bytes();
        let mount_info = self.mount_point().len();
        for i in 1..b.len() {
            if b[i] != b'/' || i <= mount_info { continue; }
            match self.classify(&path[..i]) {
                Some((false, false)) => return errno::ENOTDIR,
                Some(_) => {}
                None => return errno::ENOENT,
            }
        }
        errno::ENOENT
    }

    /// ENOENT si falta el padre, ENOTDIR si el padre no es directorio.
    fn check_parent(&self, path: &str) -> FsResult<()> {
        let p = parent(path);
        // La raíz de ramfs y los puntos de montaje ("/tmp") existen aunque no
        // estén registrados como nodo propio.
        if p == "/" || p == self.mount_point() { return Ok(()); }
        match self.classify(p) {
            None => Err(errno::ENOENT),
            Some((true, _)) => Ok(()),
            Some((false, _)) => Err(errno::ENOTDIR),
        }
    }
}

impl RamFs {
    /// [T-073] Nodo por número de inodo (T-170: estable, no se reutiliza).
    fn find_ino(&self, ino: u64) -> Option<usize> {
        self.files.iter().position(|f| f.ino == ino)
    }

    /// [T-073] Lectura por inodo, sin resolver ninguna ruta. `None`: el inodo
    /// no está (el llamante cae al camino por ruta). Un inodo no registrado
    /// (p. ej. borrado) da `ENOENT`.
    pub fn read_ino(&self, ino: u64, offset: u64, buf: &mut [u8]) -> Option<FsResult<usize>> {
        let idx = self.find_ino(ino)?;
        if self.files[idx].is_dir { return Some(Err(errno::EISDIR)); }
        let data = &self.files[idx].data;
        let start = offset as usize;
        if start >= data.len() { return Some(Ok(0)); }
        let n = buf.len().min(data.len() - start);
        buf[..n].copy_from_slice(&data[start..start + n]);
        Some(Ok(n))
    }

    /// [T-073] Escritura por inodo, sin resolver ninguna ruta.
    pub fn write_ino(&mut self, ino: u64, offset: u64, data: &[u8]) -> Option<FsResult<usize>> {
        let idx = self.find_ino(ino)?;
        if self.files[idx].is_dir { return Some(Err(errno::EISDIR)); }
        let file = &mut self.files[idx];
        let start = offset as usize;
        let Some(end) = start.checked_add(data.len()) else { return Some(Err(errno::ENOSPC)); };
        if end > file.data.len() {
            if end > RAMFS_MAX_FILE { return Some(Err(errno::ENOSPC)); }
            if end > file.data.capacity() {
                let extra = end - file.data.len();
                if file.data.try_reserve_exact(extra).is_err() { return Some(Err(errno::ENOSPC)); }
            }
            file.data.resize(end, 0);
        }
        file.data[start..end].copy_from_slice(data);
        file.mtime = crate::time::rtc::now_epoch() as u32;
        file.ctime = file.mtime;
        // [T-073] La escritura por inodo notifica IN_MODIFY igual que por
        // ruta: el nombre completo viaja en el propio nodo (la identidad no
        // lo pierde). Sin watchers, inotify_notify sale enseguida.
        let mut name_buf = [0u8; 260];
        let nl = file.name_len.min(name_buf.len());
        name_buf[..nl].copy_from_slice(&file.name[..nl]);
        if let Ok(name_str) = core::str::from_utf8(&name_buf[..nl]) {
            crate::process::inotify_notify(name_str, crate::process::IN_MODIFY);
        }
        Some(Ok(data.len()))
    }

    /// [T-073] Metadatos por inodo, sin resolver ninguna ruta.
    pub fn metadata_ino(&self, ino: u64) -> Option<FsResult<Metadata>> {
        let idx = self.find_ino(ino)?;
        let f = &self.files[idx];
        let size = if f.is_dir { 4096 } else { f.data.len() as u64 };
        Some(Ok(Metadata {
            mode: f.mode, uid: f.uid, gid: f.gid, size, ino: f.ino,
            nlink: if f.is_dir { 2 } else { 1 },
            mtime: f.mtime as u64, atime: f.atime as u64, ctime: f.ctime as u64,
            blocks: (size + 511) / 512,
        }))
    }
}

impl FileSystem for RamFs {
    fn kind(&self) -> &'static str { "ramfs" }
    fn mount_point(&self) -> &str { self.mount_prefix() }
    fn set_mount_point(&mut self, prefix: &str) { self.set_mount_prefix(prefix); }

    fn metadata(&self, path: &str) -> FsResult<Metadata> {
        let c = trim_path(path);
        // [T-189] 1777, como /tmp y /var/tmp de ext2: cualquiera crea y solo el
        // dueño borra lo suyo (bit sticky). Antes 0755 de root no importaba
        // porque nadie miraba los permisos del directorio.
        if c == "/" || c == self.mount_point() {
            return Ok(Metadata { mode: 0o041777, size: 4096, ino: 1, nlink: 2, blocks: 8, ..Default::default() });
        }
        let idx = self.find(c).ok_or_else(|| self.missing_node_errno(c))?; // [T-180]
        let f = &self.files[idx];
        let size = if f.is_dir { 4096 } else { f.data.len() as u64 };
        Ok(Metadata {
            mode: f.mode,
            uid: f.uid,
            gid: f.gid,
            size,
            ino: f.ino, // [T-170] estable (antes el índice + 2)
            nlink: if f.is_dir { 2 } else { 1 },
            mtime: f.mtime as u64,
            atime: f.atime as u64,
            ctime: f.ctime as u64,
            blocks: (size + 511) / 512,
        })
    }

    /// [T-073] Operaciones por inodo para los descriptores con identidad
    /// guardada al abrir: sin resolver ninguna ruta.
    fn read_by_ino(&self, ino: u64, offset: u64, buf: &mut [u8]) -> Option<FsResult<usize>> {
        self.read_ino(ino, offset, buf)
    }

    fn write_by_ino(&mut self, ino: u64, offset: u64, data: &[u8]) -> Option<FsResult<usize>> {
        self.write_ino(ino, offset, data)
    }

    fn metadata_by_ino(&self, ino: u64) -> Option<FsResult<Metadata>> {
        self.metadata_ino(ino)
    }

    fn read(&mut self, path: &str, offset: u64, buf: &mut [u8]) -> FsResult<usize> {
        match self.classify(path) {
            None => Err(errno::ENOENT),
            Some((true, _)) => Err(errno::EISDIR),
            Some((false, _)) => self.read(path, buf, offset).map_err(|_| errno::EIO),
        }
    }

    fn write(&mut self, path: &str, offset: u64, data: &[u8]) -> FsResult<usize> {
        match self.classify(path) {
            None => Err(errno::ENOENT),
            Some((true, _)) => Err(errno::EISDIR),
            Some((false, _)) => self.write(path, data, offset).map_err(|_| errno::EFBIG),
        }
    }

    fn create(&mut self, path: &str, mode: u32) -> FsResult<()> {
        if self.find(trim_path(path)).is_some() { return Err(errno::EEXIST); }
        self.check_parent(path)?;
        if !self.create(path) { return Err(errno::ENOSPC); }
        if mode & 0o7777 != 0 { let _ = self.chmod(path, mode & 0o7777); }
        Ok(())
    }

    /// [D-Bus] Nodo S_IFSOCK en ramfs: /tmp es ramfs, no ext2, asi que sin
    /// esto el bind de /tmp/wayland-0 no dejaba nada visible en el arbol.
    fn create_socket_node(&mut self, path: &str, mode: u32) -> FsResult<bool> {
        if self.find(trim_path(path)).is_some() { return Ok(false); }
        self.check_parent(path)?;
        if !self.create(path) { return Err(errno::ENOSPC); }
        // Se marca como socket para que `ls -l`/stat lo distingan de un
        // fichero, con los permisos pedidos (umask aplicada; T-223: antes 0777).
        let idx = self.find(trim_path(path)).ok_or(errno::ENOENT)?;
        self.files[idx].mode = (mode & 0o7777) | 0o140000;
        Ok(true)
    }

    fn truncate(&mut self, path: &str, length: u64) -> FsResult<()> {
        match self.classify(path) {
            None => Err(errno::ENOENT),
            Some((true, _)) => Err(errno::EISDIR),
            Some((false, _)) => if self.truncate_to(path, length as usize) { Ok(()) } else { Err(errno::EIO) },
        }
    }

    fn unlink(&mut self, path: &str) -> FsResult<()> {
        match self.classify(path) {
            None => Err(errno::ENOENT),
            Some((true, _)) => Err(errno::EISDIR),
            Some((false, _)) => if self.unlink(path) { Ok(()) } else { Err(errno::EIO) },
        }
    }

    fn mkdir(&mut self, path: &str, mode: u32) -> FsResult<()> {
        let c = trim_path(path);
        if c == "/" || c == self.mount_point() || self.find(c).is_some() { return Err(errno::EEXIST); }
        self.check_parent(path)?;
        if !self.mkdir(path) { return Err(errno::ENOSPC); }
        if mode != 0 { let _ = self.chmod(c, mode); }
        Ok(())
    }

    fn rmdir(&mut self, path: &str) -> FsResult<()> {
        let c = trim_path(path);
        if c == "/" || c == self.mount_point() { return Err(errno::EPERM); }
        match self.classify(c) {
            None => Err(errno::ENOENT),
            Some((false, _)) => Err(errno::ENOTDIR),
            Some((true, _)) => if self.rmdir(c) { Ok(()) } else { Err(errno::ENOTEMPTY) },
        }
    }

    fn read_dir(&self, path: &str) -> FsResult<Vec<DirEntry>> {
        let c = trim_path(path);
        if c != "/" && c != self.mount_point() {
            match self.classify(c) {
                None => return Err(errno::ENOENT),
                Some((false, _)) => return Err(errno::ENOTDIR),
                _ => {}
            }
        }
        let mut output = Vec::new();
        let pref = if c == "/" { String::from("/") } else { alloc::format!("{}/", c) };
        for f in self.files.iter() {
            let name = match core::str::from_utf8(&f.name[..f.name_len]) { Ok(s) => s.trim_end_matches('/'), Err(_) => continue };
            if !name.starts_with(pref.as_str()) || name.len() == pref.len() { continue; }
            let rest = &name[pref.len()..];
            if rest.is_empty() { continue; }
            if let Some(cut) = rest.find('/') {
                // Subdirectorio implícito (nodo hijo sin nodo propio): se lista una vez.
                let child = &rest[..cut];
                if output.iter().any(|e: &DirEntry| e.name == child) { continue; }
                output.push(DirEntry { name: String::from(child), mode: 0o040755, size: 4096, ino: 0 });
                continue;
            }
            if output.iter().any(|e: &DirEntry| e.name == rest) { continue; }
            let size = if f.is_dir { 4096 } else { f.data.len() as u64 };
            output.push(DirEntry { name: String::from(rest), mode: f.mode, size, ino: f.ino });
        }
        Ok(output)
    }

    fn rename(&mut self, source: &str, dest: &str) -> FsResult<()> {
        RamFs::rename(self, source, dest).map_err(|e| if e < 0 { -e } else { e })
    }

    fn symlink(&mut self, dest: &str, path: &str) -> FsResult<()> {
        if self.find(trim_path(path)).is_some() { return Err(errno::EEXIST); }
        self.check_parent(path)?;
        if self.create_symlink(dest, path) { Ok(()) } else { Err(errno::ENOSPC) }
    }

    fn readlink(&self, path: &str) -> FsResult<String> {
        match self.classify(path) {
            None => Err(errno::ENOENT),
            Some((_, false)) => Err(errno::EINVAL),
            Some((_, true)) => {
                let d = self.readlink(path).ok_or(errno::EINVAL)?;
                Ok(String::from(core::str::from_utf8(d).map_err(|_| errno::EIO)?))
            }
        }
    }

    fn chmod(&mut self, path: &str, mode: u32) -> FsResult<()> {
        RamFs::chmod(self, path, mode).map_err(|e| if e < 0 { -e } else { e })
    }

    fn chown(&mut self, path: &str, uid: u32, gid: u32) -> FsResult<()> {
        RamFs::chown(self, path, uid, gid).map_err(|e| if e < 0 { -e } else { e })
    }

    /// [T-172] ramfs no sigue enlaces en sus metadatos: `seguir` no cambia nada.
    fn set_times(&mut self, path: &str, atime: Option<u64>, mtime: Option<u64>, _follow: bool) -> FsResult<()> {
        RamFs::set_times(self, path, atime, mtime).map_err(|e| if e < 0 { -e } else { e })
    }

    fn link(&mut self, existing: &str, new_path: &str) -> FsResult<()> {
        RamFs::link(self, existing, new_path).map_err(|e| if e < 0 { -e } else { e })
    }

    fn sync(&mut self) -> FsResult<()> { Ok(()) }

    /// Invariantes de ramfs: nombres únicos, ningún fichero con padre que sea
    /// fichero regular, enlaces con destino no vacío, raíz presente.
    fn verify(&mut self) -> FsResult<VerifyReport> {
        let mut inf = VerifyReport::default();
        let mut bytes = 0u64;
        for (i, f) in self.files.iter().enumerate() {
            inf.inodes_checked += 1;
            bytes += f.data.len() as u64;
            let name = core::str::from_utf8(&f.name[..f.name_len]).unwrap_or("");
            if name.is_empty() { inf.inconsistencies.push(alloc::format!("nodo {} sin nombre", i)); continue; }
            for (j, g) in self.files.iter().enumerate() {
                if j > i && g.name_len == f.name_len && g.name[..g.name_len] == f.name[..f.name_len] {
                    inf.inconsistencies.push(alloc::format!("nombre duplicado '{}' (nodos {} y {})", name, i, j));
                }
            }
            if f.is_symlink && f.data.is_empty() {
                inf.inconsistencies.push(alloc::format!("enlace '{}' con destino vacío", name));
            }
            let p = parent(name);
            if p != "/" && p != self.mount_point() {
                if let Some(pi) = self.find(p) {
                    if !self.files[pi].is_dir {
                        inf.inconsistencies.push(alloc::format!("'{}' cuelga de '{}', que no es directorio", name, p));
                    }
                }
            }
        }
        if self.files.is_empty() || !self.files[0].is_dir {
            inf.inconsistencies.push(String::from("raíz ausente o no es directorio"));
        }
        inf.blocks_checked = (bytes + 4095) / 4096;
        Ok(inf)
    }

    fn space_usage(&self) -> (u64, u64, u32) {
        let used_count: u64 = self.files.iter().map(|f| ((f.data.len() as u64) + 4095) / 4096).sum();
        let total: u64 = 16 * 1024; // 64 MiB nominales en bloques de 4 KiB
        (total.saturating_sub(used_count), total, 4096)
    }
}
