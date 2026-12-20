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
    pub(super) fn recorrer_dir(&self, dir: &Inodo, f: &mut dyn FnMut(u32, u8, &[u8]) -> bool) -> Resultado<()> {
        let bs = self.bs as usize;
        let nb = (dir.tam as u64 + bs as u64 - 1) / bs as u64;
        for lb in 0..nb as u32 {
            let b = self.mapear(dir, lb)?;
            if b == 0 { continue; }
            // Some(true) = seguir, Some(false) = parar, None = entrada inválida.
            let seguir = self.with_block_ro(b, |buf| {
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
            match seguir {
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

    /// [2.2.0] Busca `nombre` en cada bloque del directorio en su sitio (en el
    /// lote o en la caché), sin reservar, poner a cero ni copiar 4 KiB por
    /// bloque como `recorrer_dir`: dos veces por `stat` de `/root/x`. Si el
    /// bloque no está en memoria, se lee como siempre.
    pub(super) fn buscar(&self, dir: &Inodo, nombre: &str) -> Resultado<Option<u32>> {
        let bs = self.bs as usize;
        let nb = (dir.tam as u64 + bs as u64 - 1) / bs as u64;
        let nombre = nombre.as_bytes();
        for lb in 0..nb as u32 {
            let b = self.mapear(dir, lb)?;
            if b == 0 { continue; }
            match self.with_block_ro(b, |d| scan_dir_block(d, nombre))? {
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

    pub(super) fn dir_vacio(&self, dir: &Inodo) -> Resultado<bool> {
        let mut vacio = true;
        self.recorrer_dir(dir, &mut |_i, _t, n| {
            if n != b"." && n != b".." { vacio = false; false } else { true }
        })?;
        Ok(vacio)
    }

    pub(super) fn tipo_entrada(&self, modo: u16) -> u8 {
        if !self.con_filetype { return 0; }
        match modo & S_IFMT { S_IFDIR => TIPO_DIR, S_IFLNK => TIPO_LNK, S_IFREG => TIPO_REG, S_IFIFO => TIPO_FIFO, S_IFSOCK => TIPO_SOCK, _ => 0 }
    }

    pub(super) fn anadir_entrada(&mut self, dnum: u32, dir: &mut Inodo, nombre: &str, ino: u32, tipo: u8) -> Resultado<()> {
        let nl = nombre.len();
        if nl == 0 || nl > NOMBRE_MAX { return Err(errno::ENAMETOOLONG); }
        let necesario = (8 + nl + 3) & !3;
        let nb = (dir.tam as u64 + self.bs as u64 - 1) / self.bs as u64;
        // [2.2.0] Cada bloque se examina en sitio y sólo el que tiene hueco
        // se modifica (en el lote, ver `modificar_bloque`): antes, reservar,
        // poner a cero, leer y copiar 4 KiB por bloque y otra copia al escribir.
        for lb in 0..nb as u32 {
            let b = self.mapear(dir, lb)?;
            if b == 0 { continue; }
            match self.with_block_ro(b, |d| dir_room(d, necesario))? {
                Err(e) => return Err(e),
                Ok(None) => continue,
                Ok(Some(_)) => {}
            }
            let puesto = self.modificar_bloque(b, |buf| match dir_room(buf, necesario) {
                Ok(Some(o)) => {
                    let e_ino = rd32(buf, o);
                    let rec = rd16(buf, o + 4) as usize;
                    let usado = if e_ino == 0 { 0 } else { (8 + buf[o + 6] as usize + 3) & !3 };
                    let pos = if e_ino == 0 { o } else { wr16(buf, o + 4, usado as u16); o + usado };
                    let rec_nuevo = if e_ino == 0 { rec } else { rec - usado };
                    wr32(buf, pos, ino);
                    wr16(buf, pos + 4, rec_nuevo as u16);
                    buf[pos + 6] = nl as u8;
                    buf[pos + 7] = tipo;
                    buf[pos + 8..pos + 8 + nl].copy_from_slice(nombre.as_bytes());
                    true
                }
                _ => false,
            })?;
            if puesto {
                dir.mtime = ahora(); dir.ctime = dir.mtime;
                return self.escribir_inodo(dnum, dir);
            }
        }
        // Sin hueco: bloque nuevo al final del directorio.
        let lb = nb as u32;
        let b = self.mapear_o_asignar(dnum, dir, lb)?;
        let mut buf = alloc::vec![0u8; self.bs as usize];
        wr32(&mut buf, 0, ino);
        wr16(&mut buf, 4, self.bs as u16);
        buf[6] = nl as u8; buf[7] = tipo;
        buf[8..8 + nl].copy_from_slice(nombre.as_bytes());
        self.escribir_bloque(b, &buf)?;
        dir.tam += self.bs;
        dir.mtime = ahora(); dir.ctime = dir.mtime;
        self.escribir_inodo(dnum, dir)
    }

    pub(super) fn quitar_entrada(&mut self, dnum: u32, dir: &mut Inodo, nombre: &str) -> Resultado<()> {
        let nb = (dir.tam as u64 + self.bs as u64 - 1) / self.bs as u64;
        let nombre = nombre.as_bytes();
        // [2.2.0] En sitio, como `anadir_entrada`.
        for lb in 0..nb as u32 {
            let b = self.mapear(dir, lb)?;
            if b == 0 { continue; }
            match self.with_block_ro(b, |d| dir_entry_pos(d, nombre))? {
                Err(e) => return Err(e),
                Ok(None) => continue,
                Ok(Some(_)) => {}
            }
            let quitado = self.modificar_bloque(b, |buf| match dir_entry_pos(buf, nombre) {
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
            if quitado {
                dir.mtime = ahora(); dir.ctime = dir.mtime;
                return self.escribir_inodo(dnum, dir);
            }
        }
        Err(errno::ENOENT)
    }

    /// Reescribe la entrada ".." de un directorio (al moverlo de padre).
    pub(super) fn fijar_padre(&mut self, dir: &Inodo, nuevo_padre: u32) -> Resultado<()> {
        let b = self.mapear(dir, 0)?;
        if b == 0 { return Err(errno::EIO); }
        // [2.2.0] En sitio, en el lote (antes: reservar, leer y copiar 4 KiB).
        let bs = self.bs as usize;
        self.modificar_bloque(b, |buf| {
            let rec0 = rd16(buf, 4) as usize;
            if rec0 < 12 || rec0 + 10 > bs || &buf[rec0 + 8..rec0 + 10] != b".." { return Err(errno::EIO); }
            wr32(buf, rec0, nuevo_padre);
            Ok(())
        })?
    }

    // ─── Rutas ─────────────────────────────────────────────────────────────

    /// Ruta relativa al montaje, sin barras sobrantes.
    pub(super) fn relativa<'a>(&self, ruta: &'a str) -> Resultado<&'a str> {
        let c = limpiar(ruta);
        let p = self.prefijo.as_str();
        if p.is_empty() || p == "/" { return Ok(c); }
        if c == p { return Ok("/"); }
        if let Some(resto) = c.strip_prefix(p) {
            if resto.starts_with('/') { return Ok(resto); }
        }
        Err(errno::ENOENT)
    }

    /// [T-002] Destino de un enlace simbólico (rápido en `i_block` o en su bloque 0).
    pub(super) fn destino_enlace(&self, ino: &Inodo) -> Resultado<String> {
        let n = (ino.tam as usize).min(self.bs as usize);
        let mut bytes = alloc::vec![0u8; n];
        if ino.enlace_rapido() {
            let mut crudo = [0u8; 60];
            for i in 0..15 { wr32(&mut crudo, i * 4, ino.bloque[i]); }
            bytes.copy_from_slice(&crudo[..n.min(60)]);
        } else {
            let b = self.mapear(ino, 0)?;
            if b == 0 { return Err(errno::EIO); }
            let mut buf = alloc::vec![0u8; self.bs as usize];
            self.leer_bloque(b, &mut buf)?;
            bytes.copy_from_slice(&buf[..n]);
        }
        String::from_utf8(bytes).map_err(|_| errno::EIO)
    }

    /// [T-002] Recorrido de ruta que SIGUE los enlaces simbólicos (los
    /// intermedios siempre; el último sólo si `seguir_ultimo`), como hace el
    /// VFS de Linux: destinos relativos se resuelven desde el directorio del
    /// enlace, absolutos desde la raíz de este montaje; más de 40 saltos →
    /// ELOOP. Antes `/usr/lib/libc.so -> ../../lib/ld-musl-x86_64.so.1` (musl-dev
    /// de Alpine) se "leía" como fichero regular y salían bloques basura.
    ///
    /// [2.2.0] Si el proceso tiene raíz propia (chroot) dentro de este montaje,
    /// un destino absoluto se cuelga de ella y «..» no sube por encima, como
    /// `follow_dotdot`/`nd_jump_root` de Linux. Sin raíz propia, como antes.
    /// [2.2.0] `resolver_con` sin reservar nada: recorre los componentes sobre
    /// la propia ruta. None si hay que seguir un enlace simbólico (entonces lo
    /// hace `resolver_con` entero). Mismos errores y en el mismo orden.
    fn resolve_no_links(&self, rel: &str, seguir_ultimo: bool) -> Resultado<Option<(u32, Inodo)>> {
        let mut num = RAIZ;
        let mut ino = self.leer_inodo(num)?;
        let mut comps = rel.split('/').filter(|c| !c.is_empty() && *c != ".").peekable();
        while let Some(comp) = comps.next() {
            if !ino.es_dir() { return Err(errno::ENOTDIR); }
            if comp.len() > NOMBRE_MAX { return Err(errno::ENAMETOOLONG); }
            num = self.buscar(&ino, comp)?.ok_or(errno::ENOENT)?;
            ino = self.leer_inodo(num)?;
            let ultimo = comps.peek().is_none();
            if ino.es_lnk() && (!ultimo || seguir_ultimo) { return Ok(None); }
        }
        Ok(Some((num, ino)))
    }

    pub(super) fn resolver_con(&self, ruta: &str, seguir_ultimo: bool) -> Resultado<(u32, Inodo)> {
        let rel0 = self.relativa(ruta)?;
        let jaula: Option<String> = crate::syscall::root::root_relative_to(self.prefijo.as_str());
        if jaula.is_none() {
            if let Some(r) = self.resolve_no_links(rel0, seguir_ultimo)? { return Ok(r); }
        }
        let mut rel = String::from(rel0);
        for _salto in 0..40 {
            let comps: Vec<String> = rel.split('/').filter(|c| !c.is_empty() && *c != ".").map(String::from).collect();
            let mut num = RAIZ;
            let mut ino = self.leer_inodo(num)?;
            let mut recorrido = String::new();
            let mut reinicio: Option<String> = None;
            for (i, comp) in comps.iter().enumerate() {
                if !ino.es_dir() { return Err(errno::ENOTDIR); }
                if comp.len() > NOMBRE_MAX { return Err(errno::ENAMETOOLONG); }
                if let Some(j) = &jaula {
                    if comp == ".." && recorrido == *j { continue; } // tope: la raíz
                }
                num = self.buscar(&ino, comp)?.ok_or(errno::ENOENT)?;
                ino = self.leer_inodo(num)?;
                let ultimo = i + 1 == comps.len();
                if ino.es_lnk() && (!ultimo || seguir_ultimo) {
                    let destino = self.destino_enlace(&ino)?;
                    let resto = comps[i + 1..].join("/");
                    let mut nueva = if destino.starts_with('/') {
                        match &jaula {
                            Some(j) => {
                                let d = crate::drivers::storage::vfs::normalize_path(&destino);
                                if d == "/" && !j.is_empty() { j.clone() } else { alloc::format!("{}{}", j, d) }
                            }
                            None => String::from(self.relativa(&destino)?),
                        }
                    } else {
                        alloc::format!("{}/{}", recorrido, destino)
                    };
                    if !resto.is_empty() { nueva.push('/'); nueva.push_str(&resto); }
                    reinicio = Some(nueva);
                    break;
                }
                if jaula.is_some() && comp == ".." {
                    // En la jaula el recorrido va normalizado para poder
                    // compararlo con la raíz.
                    match recorrido.rfind('/') { Some(k) => recorrido.truncate(k), None => recorrido.clear() }
                } else {
                    recorrido.push('/');
                    recorrido.push_str(comp);
                }
            }
            match reinicio {
                Some(n) => rel = n,
                None => return Ok((num, ino)),
            }
        }
        Err(errno::ELOOP)
    }

    /// [2.2.0] Con la caché ruta -> inodo (ver `PathCache`). Con chroot los
    /// enlaces absolutos se resuelven distinto según la raíz del proceso: la
    /// caché (compartida) ni se usa ni se llena.
    pub(super) fn resolver(&self, ruta: &str) -> Resultado<(u32, Inodo)> {
        if crate::syscall::root::root_relative_to(self.prefijo.as_str()).is_some() {
            return self.resolver_con(ruta, true);
        }
        let cached = self.rutas.lock().get(ruta);
        if let Some(num) = cached {
            if let Ok(ino) = self.leer_inodo(num) {
                // Defensa: un inodo liberado (enlaces 0 / modo 0) no se sirve.
                if ino.enlaces > 0 && ino.modo != 0 && !ino.es_lnk() { return Ok((num, ino)); }
            }
            self.rutas.lock().remove(ruta);
        }
        let (num, ino) = self.resolver_con(ruta, true)?;
        self.rutas.lock().put(ruta, num);
        Ok((num, ino))
    }

    /// (número del padre, inodo del padre, nombre final). ENOTDIR si algún
    /// componente intermedio no es directorio; ENOENT si no existe.
    pub(super) fn resolver_padre<'a>(&self, ruta: &'a str) -> Resultado<(u32, Inodo, &'a str)> {
        let rel = self.relativa(ruta)?;
        if rel == "/" { return Err(errno::EEXIST); }
        let (padre, nombre) = match rel.rfind('/') { Some(i) => (&rel[..i], &rel[i + 1..]), None => ("/", rel) };
        if nombre.is_empty() || nombre == "." || nombre == ".." { return Err(errno::EINVAL); }
        if nombre.len() > NOMBRE_MAX { return Err(errno::ENAMETOOLONG); }
        let padre_abs = if padre.is_empty() { "/" } else { padre };
        // [T-002] el directorio padre se resuelve siguiendo enlaces simbólicos
        // (p. ej. `/usr/lib64 -> lib`), el nombre final nunca.
        let abs = if self.prefijo.is_empty() || self.prefijo == "/" { String::from(padre_abs) } else if padre_abs == "/" { self.prefijo.clone() } else { alloc::format!("{}{}", self.prefijo, padre_abs) };
        let (num, ino) = self.resolver_con(&abs, true)?;
        if !ino.es_dir() { return Err(errno::ENOTDIR); }
        Ok((num, ino, nombre))
    }

    pub(super) fn metadatos_de(&self, num: u32, ino: &Inodo) -> Metadatos {
        Metadatos {
            modo: ino.modo as u32, uid: ino.uid as u32, gid: ino.gid as u32, tam: ino.tamano(),
            ino: num as u64, nlink: ino.enlaces as u32, mtime: ino.mtime as u64, bloques: ino.bloques512 as u64,
            atime: ino.atime as u64, ctime: ino.ctime as u64,
        }
    }

    /// Libera el contenido y el inodo (cuando el contador de enlaces llega a 0).
    pub(super) fn destruir_inodo(&mut self, num: u32, ino: &mut Inodo) -> Resultado<()> {
        let es_dir = ino.es_dir();
        if !ino.enlace_rapido() { self.liberar_desde(ino, 0)?; }
        ino.dtime = ahora(); ino.enlaces = 0; ino.tam = 0; ino.tam_alto = 0;
        if ino.enlace_rapido() { ino.bloque = [0; 15]; }
        self.escribir_inodo(num, ino)?;
        self.liberar_inodo(num, es_dir)
    }

    pub(super) fn crear_nodo(&mut self, ruta: &str, modo: u16) -> Resultado<(u32, Inodo, u32, Inodo)> {
        let (pnum, mut padre, nombre) = self.resolver_padre(ruta)?;
        if self.buscar(&padre, nombre)?.is_some() { return Err(errno::EEXIST); }
        let num = self.asignar_inodo(self.grupo_de_inodo(pnum), modo & S_IFMT == S_IFDIR)?;
        let ino = Inodo::nuevo(modo, self.tam_inodo);
        self.escribir_inodo(num, &ino)?;
        let tipo = self.tipo_entrada(modo);
        if let Err(e) = self.anadir_entrada(pnum, &mut padre, nombre, num, tipo) {
            let _ = self.liberar_inodo(num, modo & S_IFMT == S_IFDIR);
            return Err(e);
        }
        Ok((num, ino, pnum, padre))
    }

    pub fn resumen(&self) -> (u32, u32, u32, u32, u32) {
        (self.bs, self.bloques_total, self.sb_libres_bloques(), self.inodos_total, self.sb_libres_inodos())
    }
}
