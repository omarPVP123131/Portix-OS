//! Directorios y rutas de ext2: entradas, búsqueda, enlaces simbólicos y resolución.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

impl Ext2 {
    // ─── Directorios ───────────────────────────────────────────────────────

    /// Recorre las entradas válidas de un directorio: f(ino, tipo, nombre).
    /// [2.2.0] Cada bloque en su sitio (`with_block_ro`), sin reservar ni
    /// copiar 4 KiB por bloque: `f` corre con el cerrojo del lote o de la
    /// caché tomado, así que no debe volver al ext2 (los llamadores sólo
    /// apuntan en vectores propios).
    pub(super) fn walk_dir(&self, dir: &Inode, f: &mut dyn FnMut(u32, u8, &[u8]) -> bool) -> FsResult<()> {
        let bs = self.bs as usize;
        let nb = (dir.size as u64 + bs as u64 - 1) / bs as u64;
        for lb in 0..nb as u32 {
            let b = self.map_block(dir, lb)?;
            if b == 0 { continue; }
            // Some(true) = seguir, Some(false) = parar, None = entrada inválida.
            let follow = self.with_block_ro(b, |buf| {
                let mut o = 0usize;
                while o + 8 <= bs {
                    let ino = rd32(buf, o);
                    let rec = rd16(buf, o + 4) as usize;
                    let nl = buf[o + 6] as usize;
                    if rec < 8 || o + rec > bs { return None; }
                    if ino != 0 && nl > 0 && o + 8 + nl <= bs {
                        if !f(ino, buf[o + 7], &buf[o + 8..o + 8 + nl]) { return Some(false); }
                    }
                    o += rec;
                }
                Some(true)
            })?;
            match follow {
                Some(true) => {}
                Some(false) => return Ok(()),
                None => {
                    crate::drivers::serial::log("EXT2", "entrada de directorio con rec_len invalido");
                    return Err(errno::EIO);
                }
            }
        }
        Ok(())
    }

    /// [2.2.0] Busca `name` en cada bloque del directorio en su sitio (en el
    /// lote o en la caché), sin reservar, poner a cero ni copiar 4 KiB por
    /// bloque como `walk_dir`: dos veces por `stat` de `/root/x`. Si el
    /// bloque no está en memoria, se lee como siempre.
    pub(super) fn lookup(&self, dir: &Inode, name: &str) -> FsResult<Option<u32>> {
        let bs = self.bs as usize;
        let nb = (dir.size as u64 + bs as u64 - 1) / bs as u64;
        let name = name.as_bytes();
        for lb in 0..nb as u32 {
            let b = self.map_block(dir, lb)?;
            if b == 0 { continue; }
            match self.with_block_ro(b, |d| scan_dir_block(d, name))? {
                Ok(Some(ino)) => return Ok(Some(ino)),
                Ok(None) => {}
                Err(e) => {
                    crate::drivers::serial::log("EXT2", "entrada de directorio con rec_len invalido");
                    return Err(e);
                }
            }
        }
        Ok(None)
    }

    pub(super) fn dir_is_empty(&self, dir: &Inode) -> FsResult<bool> {
        let mut empty = true;
        self.walk_dir(dir, &mut |_i, _t, n| {
            if n != b"." && n != b".." { empty = false; false } else { true }
        })?;
        Ok(empty)
    }

    pub(super) fn entry_kind(&self, mode: u16) -> u8 {
        if !self.has_filetype { return 0; }
        match mode & S_IFMT { S_IFDIR => KIND_DIR, S_IFLNK => KIND_LNK, S_IFREG => KIND_REG, S_IFIFO => KIND_FIFO, S_IFSOCK => KIND_SOCK, _ => 0 }
    }

    pub(super) fn add_entry(&mut self, dnum: u32, dir: &mut Inode, name: &str, ino: u32, kind: u8) -> FsResult<()> {
        let nl = name.len();
        if nl == 0 || nl > NAME_MAX { return Err(errno::ENAMETOOLONG); }
        let needed = (8 + nl + 3) & !3;
        let nb = (dir.size as u64 + self.bs as u64 - 1) / self.bs as u64;
        // [2.2.0] Cada bloque se examina en sitio y sólo el que tiene hueco
        // se modifica (en el lote, ver `modify_block`): antes, reservar,
        // poner a cero, leer y copiar 4 KiB por bloque y otra copia al escribir.
        for lb in 0..nb as u32 {
            let b = self.map_block(dir, lb)?;
            if b == 0 { continue; }
            match self.with_block_ro(b, |d| dir_room(d, needed))? {
                Err(e) => return Err(e),
                Ok(None) => continue,
                Ok(Some(_)) => {}
            }
            let set_bit = self.modify_block(b, |buf| match dir_room(buf, needed) {
                Ok(Some(o)) => {
                    let e_ino = rd32(buf, o);
                    let rec = rd16(buf, o + 4) as usize;
                    let used = if e_ino == 0 { 0 } else { (8 + buf[o + 6] as usize + 3) & !3 };
                    let pos = if e_ino == 0 { o } else { wr16(buf, o + 4, used as u16); o + used };
                    let rec_new = if e_ino == 0 { rec } else { rec - used };
                    wr32(buf, pos, ino);
                    wr16(buf, pos + 4, rec_new as u16);
                    buf[pos + 6] = nl as u8;
                    buf[pos + 7] = kind;
                    buf[pos + 8..pos + 8 + nl].copy_from_slice(name.as_bytes());
                    true
                }
                _ => false,
            })?;
            if set_bit {
                dir.mtime = now(); dir.ctime = dir.mtime;
                return self.write_inode(dnum, dir);
            }
        }
        // Sin hueco: bloque nuevo al final del directorio.
        let lb = nb as u32;
        let b = self.map_or_alloc(dnum, dir, lb)?;
        let mut buf = alloc::vec![0u8; self.bs as usize];
        wr32(&mut buf, 0, ino);
        wr16(&mut buf, 4, self.bs as u16);
        buf[6] = nl as u8; buf[7] = kind;
        buf[8..8 + nl].copy_from_slice(name.as_bytes());
        self.write_block(b, &buf)?;
        dir.size += self.bs;
        dir.mtime = now(); dir.ctime = dir.mtime;
        self.write_inode(dnum, dir)
    }

    pub(super) fn remove_entry(&mut self, dnum: u32, dir: &mut Inode, name: &str) -> FsResult<()> {
        let nb = (dir.size as u64 + self.bs as u64 - 1) / self.bs as u64;
        let name = name.as_bytes();
        // [2.2.0] En sitio, como `add_entry`.
        for lb in 0..nb as u32 {
            let b = self.map_block(dir, lb)?;
            if b == 0 { continue; }
            match self.with_block_ro(b, |d| dir_entry_pos(d, name))? {
                Err(e) => return Err(e),
                Ok(None) => continue,
                Ok(Some(_)) => {}
            }
            let removed = self.modify_block(b, |buf| match dir_entry_pos(buf, name) {
                Ok(Some((o, prev))) => {
                    let rec = rd16(buf, o + 4) as usize;
                    match prev {
                        Some(p) => { let pr = rd16(buf, p + 4) as usize; wr16(buf, p + 4, (pr + rec) as u16); }
                        None => { wr32(buf, o, 0); }
                    }
                    true
                }
                _ => false,
            })?;
            if removed {
                dir.mtime = now(); dir.ctime = dir.mtime;
                return self.write_inode(dnum, dir);
            }
        }
        Err(errno::ENOENT)
    }

    /// Reescribe la entrada ".." de un directorio (al moverlo de padre).
    pub(super) fn set_parent(&mut self, dir: &Inode, new_parent: u32) -> FsResult<()> {
        let b = self.map_block(dir, 0)?;
        if b == 0 { return Err(errno::EIO); }
        // [2.2.0] En sitio, en el lote (antes: reservar, leer y copiar 4 KiB).
        let bs = self.bs as usize;
        self.modify_block(b, |buf| {
            let rec0 = rd16(buf, 4) as usize;
            if rec0 < 12 || rec0 + 10 > bs || &buf[rec0 + 8..rec0 + 10] != b".." { return Err(errno::EIO); }
            wr32(buf, rec0, new_parent);
            Ok(())
        })?
    }

    // ─── Rutas ─────────────────────────────────────────────────────────────

    /// Ruta relativa al montaje, sin barras sobrantes.
    pub(super) fn relative<'a>(&self, path: &'a str) -> FsResult<&'a str> {
        let c = trim_path(path);
        let p = self.prefix.as_str();
        if p.is_empty() || p == "/" { return Ok(c); }
        if c == p { return Ok("/"); }
        if let Some(rest) = c.strip_prefix(p) {
            if rest.starts_with('/') { return Ok(rest); }
        }
        Err(errno::ENOENT)
    }

    /// [T-002] Destino de un enlace simbólico (rápido en `i_block` o en su bloque 0).
    pub(super) fn link_target(&self, ino: &Inode) -> FsResult<String> {
        let n = (ino.size as usize).min(self.bs as usize);
        let mut bytes = alloc::vec![0u8; n];
        if ino.fast_symlink() {
            let mut raw = [0u8; 60];
            for i in 0..15 { wr32(&mut raw, i * 4, ino.block[i]); }
            bytes.copy_from_slice(&raw[..n.min(60)]);
        } else {
            let b = self.map_block(ino, 0)?;
            if b == 0 { return Err(errno::EIO); }
            let mut buf = alloc::vec![0u8; self.bs as usize];
            self.read_block(b, &mut buf)?;
            bytes.copy_from_slice(&buf[..n]);
        }
        String::from_utf8(bytes).map_err(|_| errno::EIO)
    }

    /// [T-002] Recorrido de ruta que SIGUE los enlaces simbólicos (los
    /// intermedios siempre; el último sólo si `follow_last`), como hace el
    /// VFS de Linux: destinos relativos se resuelven desde el directorio del
    /// enlace, absolutos desde la raíz de este montaje; más de 40 saltos →
    /// ELOOP. Antes `/usr/lib/libc.so -> ../../lib/ld-musl-x86_64.so.1` (musl-dev
    /// de Alpine) se "leía" como fichero regular y salían bloques basura.
    ///
    /// [2.2.0] Si el proceso tiene raíz propia (chroot) dentro de este montaje,
    /// un destino absoluto se cuelga de ella y «..» no sube por encima, como
    /// `follow_dotdot`/`nd_jump_root` de Linux. Sin raíz propia, como antes.
    /// [2.2.0] `resolve_with` sin reservar nada: recorre los componentes sobre
    /// la propia ruta. None si hay que seguir un enlace simbólico (entonces lo
    /// hace `resolve_with` entero). Mismos errores y en el mismo orden.
    fn resolve_no_links(&self, rel: &str, follow_last: bool) -> FsResult<Option<(u32, Inode)>> {
        let mut num = ROOT_INO;
        let mut ino = self.read_inode(num)?;
        let mut comps = rel.split('/').filter(|c| !c.is_empty() && *c != ".").peekable();
        while let Some(comp) = comps.next() {
            if !ino.is_dir() { return Err(errno::ENOTDIR); }
            if comp.len() > NAME_MAX { return Err(errno::ENAMETOOLONG); }
            num = self.lookup(&ino, comp)?.ok_or(errno::ENOENT)?;
            ino = self.read_inode(num)?;
            let last = comps.peek().is_none();
            if ino.is_lnk() && (!last || follow_last) { return Ok(None); }
        }
        Ok(Some((num, ino)))
    }

    pub(super) fn resolve_with(&self, path: &str, follow_last: bool) -> FsResult<(u32, Inode)> {
        let rel0 = self.relative(path)?;
        let jail: Option<String> = crate::syscall::root::root_relative_to(self.prefix.as_str());
        if jail.is_none() {
            if let Some(r) = self.resolve_no_links(rel0, follow_last)? { return Ok(r); }
        }
        let mut rel = String::from(rel0);
        for _skip in 0..40 {
            let comps: Vec<String> = rel.split('/').filter(|c| !c.is_empty() && *c != ".").map(String::from).collect();
            let mut num = ROOT_INO;
            let mut ino = self.read_inode(num)?;
            let mut walked = String::new();
            let mut restart: Option<String> = None;
            for (i, comp) in comps.iter().enumerate() {
                if !ino.is_dir() { return Err(errno::ENOTDIR); }
                if comp.len() > NAME_MAX { return Err(errno::ENAMETOOLONG); }
                if let Some(j) = &jail {
                    if comp == ".." && walked == *j { continue; } // tope: la raíz
                }
                num = self.lookup(&ino, comp)?.ok_or(errno::ENOENT)?;
                ino = self.read_inode(num)?;
                let last = i + 1 == comps.len();
                if ino.is_lnk() && (!last || follow_last) {
                    let dest = self.link_target(&ino)?;
                    let rest = comps[i + 1..].join("/");
                    let mut new_path = if dest.starts_with('/') {
                        match &jail {
                            Some(j) => {
                                let d = crate::drivers::storage::vfs::normalize_path(&dest);
                                if d == "/" && !j.is_empty() { j.clone() } else { alloc::format!("{}{}", j, d) }
                            }
                            None => String::from(self.relative(&dest)?),
                        }
                    } else {
                        alloc::format!("{}/{}", walked, dest)
                    };
                    if !rest.is_empty() { new_path.push('/'); new_path.push_str(&rest); }
                    restart = Some(new_path);
                    break;
                }
                if jail.is_some() && comp == ".." {
                    // En la jaula el recorrido va normalizado para poder
                    // compararlo con la raíz.
                    match walked.rfind('/') { Some(k) => walked.truncate(k), None => walked.clear() }
                } else {
                    walked.push('/');
                    walked.push_str(comp);
                }
            }
            match restart {
                Some(n) => rel = n,
                None => return Ok((num, ino)),
            }
        }
        Err(errno::ELOOP)
    }

    /// [2.2.0] Con la caché ruta -> inodo (ver `PathCache`). Con chroot los
    /// enlaces absolutos se resuelven distinto según la raíz del proceso: la
    /// caché (compartida) ni se usa ni se llena.
    pub(super) fn resolve(&self, path: &str) -> FsResult<(u32, Inode)> {
        if crate::syscall::root::root_relative_to(self.prefix.as_str()).is_some() {
            return self.resolve_with(path, true);
        }
        let cached = self.routes.lock().get(path);
        if let Some(num) = cached {
            if let Ok(ino) = self.read_inode(num) {
                // Defensa: un inodo liberado (enlaces 0 / modo 0) no se sirve.
                if ino.links_count > 0 && ino.mode != 0 && !ino.is_lnk() { return Ok((num, ino)); }
            }
            self.routes.lock().remove(path);
        }
        let (num, ino) = self.resolve_with(path, true)?;
        self.routes.lock().put(path, num);
        Ok((num, ino))
    }

    /// (número del padre, inodo del padre, nombre final). ENOTDIR si algún
    /// componente intermedio no es directorio; ENOENT si no existe.
    pub(super) fn resolve_parent<'a>(&self, path: &'a str) -> FsResult<(u32, Inode, &'a str)> {
        let rel = self.relative(path)?;
        if rel == "/" { return Err(errno::EEXIST); }
        let (parent, name) = match rel.rfind('/') { Some(i) => (&rel[..i], &rel[i + 1..]), None => ("/", rel) };
        if name.is_empty() || name == "." || name == ".." { return Err(errno::EINVAL); }
        if name.len() > NAME_MAX { return Err(errno::ENAMETOOLONG); }
        let parent_abs = if parent.is_empty() { "/" } else { parent };
        // [T-002] el directorio padre se resuelve siguiendo enlaces simbólicos
        // (p. ej. `/usr/lib64 -> lib`), el nombre final nunca.
        let abs = if self.prefix.is_empty() || self.prefix == "/" { String::from(parent_abs) } else if parent_abs == "/" { self.prefix.clone() } else { alloc::format!("{}{}", self.prefix, parent_abs) };
        let (num, ino) = self.resolve_with(&abs, true)?;
        if !ino.is_dir() { return Err(errno::ENOTDIR); }
        Ok((num, ino, name))
    }

    pub(super) fn metadata_of(&self, num: u32, ino: &Inode) -> Metadata {
        Metadata {
            mode: ino.mode as u32, uid: ino.uid as u32, gid: ino.gid as u32, size: ino.size(),
            ino: num as u64, nlink: ino.links_count as u32, mtime: ino.mtime as u64, blocks: ino.blocks512 as u64,
            atime: ino.atime as u64, ctime: ino.ctime as u64,
        }
    }

    /// [T-073] Metadatos por número de inodo, sin resolver ninguna ruta (los
    /// descriptores con identidad guardada al abrir). `None`: el número no
    /// cabe en ext2. Un inodo liberado da `ENOENT` (defensa de `resolve`).
    pub fn metadata_ino(&self, ino_num: u64) -> Option<FsResult<Metadata>> {
        if ino_num == 0 || ino_num > u32::MAX as u64 { return None; }
        match self.read_inode(ino_num as u32) {
            Ok(ino) if ino.links_count > 0 && ino.mode != 0 =>
                Some(Ok(self.metadata_of(ino_num as u32, &ino))),
            Ok(_) => Some(Err(errno::ENOENT)),
            Err(e) => Some(Err(e)),
        }
    }

    /// Libera el contenido y el inodo (cuando el contador de enlaces llega a 0).
    pub(super) fn destroy_inode(&mut self, num: u32, ino: &mut Inode) -> FsResult<()> {
        let is_dir = ino.is_dir();
        if !ino.fast_symlink() { self.free_from(ino, 0)?; }
        ino.dtime = now(); ino.links_count = 0; ino.size = 0; ino.size_high = 0;
        if ino.fast_symlink() { ino.block = [0; 15]; }
        self.write_inode(num, ino)?;
        self.free_inode(num, is_dir)
    }

    pub(super) fn create_node(&mut self, path: &str, mode: u16) -> FsResult<(u32, Inode, u32, Inode)> {
        let (pnum, mut parent, name) = self.resolve_parent(path)?;
        if self.lookup(&parent, name)?.is_some() { return Err(errno::EEXIST); }
        let num = self.alloc_inode(self.inode_group(pnum), mode & S_IFMT == S_IFDIR)?;
        let ino = Inode::new(mode, self.inode_size);
        self.write_inode(num, &ino)?;
        let kind = self.entry_kind(mode);
        if let Err(e) = self.add_entry(pnum, &mut parent, name, num, kind) {
            let _ = self.free_inode(num, mode & S_IFMT == S_IFDIR);
            return Err(e);
        }
        Ok((num, ino, pnum, parent))
    }

    pub fn summary(&self) -> (u32, u32, u32, u32, u32) {
        (self.bs, self.blocks_total, self.sb_free_blocks(), self.inodes_total, self.sb_free_inodes())
    }
}
