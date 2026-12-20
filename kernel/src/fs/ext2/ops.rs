//! Operaciones de ext2 que modifican el volumen, dentro de un lote de escrituras.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

// ─── Contrato ──────────────────────────────────────────────────────────────


/// [2.1.1] Operaciones que modifican el volumen. El contrato las llama a
/// través de envolturas que abren un lote de escrituras (ver `en_lote`).
impl Ext2 {
    pub(super) fn escribir_lote(&mut self, ruta: &str, desplazamiento: u64, datos: &[u8]) -> Resultado<usize> {
        let (num, mut ino) = self.resolver(ruta)?;
        if ino.es_dir() { return Err(errno::EISDIR); }
        if !ino.es_reg() { return Err(errno::EINVAL); }
        let mut hecho = 0usize;
        let mut bloque = alloc::vec![0u8; self.bs as usize];
        let resultado: Resultado<()> = (|| {
            while hecho < datos.len() {
                let pos = desplazamiento + hecho as u64;
                if pos >= (u32::MAX as u64) << 1 { return Err(errno::EFBIG); }
                let lb = (pos / self.bs as u64) as u32;
                let o = (pos % self.bs as u64) as usize;
                let n = (self.bs as usize - o).min(datos.len() - hecho);
                let ta = p_tsc();
                let b = self.mapear_o_asignar(num, &mut ino, lb);
                p_sumar(&perfil::CICLOS_ASIGNAR, p_tsc().wrapping_sub(ta));
                let b = b?;
                if n == self.bs as usize {
                    // [2.2.0] Bloque entero: directo de los datos, sin pasar por `bloque`.
                    self.escribir_bloque(b, &datos[hecho..hecho + n])?;
                } else {
                    self.leer_bloque(b, &mut bloque)?;
                    bloque[o..o + n].copy_from_slice(&datos[hecho..hecho + n]);
                    self.escribir_bloque(b, &bloque)?;
                }
                hecho += n;
            }
            Ok(())
        })();
        let fin = desplazamiento + hecho as u64;
        if fin > ino.tamano() { ino.tam = fin as u32; ino.tam_alto = (fin >> 32) as u32; }
        ino.mtime = ahora(); ino.ctime = ino.mtime;
        self.escribir_inodo(num, &ino)?;
        self.confirmar()?;
        match resultado { Ok(()) => Ok(hecho), Err(e) if hecho > 0 => { let _ = e; Ok(hecho) } Err(e) => Err(e) }
    }
    pub(super) fn crear_lote(&mut self, ruta: &str, modo: u32) -> Resultado<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        let perm = if modo & 0o7777 == 0 { 0o644 } else { (modo & 0o7777) as u16 };
        // [T-001] El contrato admite el tipo en `modo`: sin tipo (open O_CREAT) o
        // S_IFREG -> fichero regular; S_IFIFO -> tubería con nombre persistente
        // (inodo sin bloques, d_type FIFO; `open` la enruta a la tubería).
        // Dispositivos (char/block) requieren rdev y no se admiten: EPERM.
        let tipo = match (modo & 0o170000) as u16 {
            0 | S_IFREG => S_IFREG,
            S_IFIFO => S_IFIFO,
            _ => return Err(errno::EPERM),
        };
        self.crear_nodo(ruta, tipo | perm)?;
        self.confirmar()
    }
    pub(super) fn truncar_lote(&mut self, ruta: &str, longitud: u64) -> Resultado<()> {
        let (num, mut ino) = self.resolver(ruta)?;
        if ino.es_dir() { return Err(errno::EISDIR); }
        if !ino.es_reg() { return Err(errno::EINVAL); }
        if longitud >= (u32::MAX as u64) << 1 { return Err(errno::EFBIG); }
        let actual = ino.tamano();
        if longitud < actual {
            let desde = ((longitud + self.bs as u64 - 1) / self.bs as u64) as u32;
            self.liberar_desde(&mut ino, desde)?;
            // Cero en la cola del último bloque parcial (lo que `read` devolvería).
            let o = (longitud % self.bs as u64) as usize;
            if o != 0 {
                let b = self.mapear(&ino, (longitud / self.bs as u64) as u32)?;
                if b != 0 {
                    let mut bloque = alloc::vec![0u8; self.bs as usize];
                    self.leer_bloque(b, &mut bloque)?;
                    for x in bloque[o..].iter_mut() { *x = 0; }
                    self.escribir_bloque(b, &bloque)?;
                }
            }
        }
        ino.tam = longitud as u32; ino.tam_alto = (longitud >> 32) as u32;
        ino.mtime = ahora(); ino.ctime = ino.mtime;
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
    pub(super) fn eliminar_lote(&mut self, ruta: &str) -> Resultado<()> {
        let (pnum, mut padre, nombre) = self.resolver_padre(ruta)?;
        let num = self.buscar(&padre, nombre)?.ok_or(errno::ENOENT)?;
        let mut ino = self.leer_inodo(num)?;
        if ino.es_dir() { return Err(errno::EISDIR); }
        // [2.2.0] Sólo las rutas que llevan a este inodo, no la caché entera:
        // un fichero que no es directorio no está en medio de ninguna otra.
        self.rutas.lock().forget_inode(num);
        self.quitar_entrada(pnum, &mut padre, nombre)?;
        ino.enlaces = ino.enlaces.saturating_sub(1);
        if ino.enlaces == 0 { self.destruir_inodo(num, &mut ino)?; } else { ino.ctime = ahora(); self.escribir_inodo(num, &ino)?; }
        self.confirmar()
    }
    pub(super) fn crear_directorio_lote(&mut self, ruta: &str, modo: u32) -> Resultado<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        if self.relativa(ruta)? == "/" { return Err(errno::EEXIST); }
        let perm = if modo & 0o7777 == 0 { 0o755 } else { (modo & 0o7777) as u16 };
        let nombre = String::from(self.resolver_padre(ruta)?.2);
        let (num, mut ino, pnum, mut padre) = self.crear_nodo(ruta, S_IFDIR | perm)?;
        // Bloque inicial con "." y "..".
        let b = match self.mapear_o_asignar(num, &mut ino, 0) {
            Ok(b) => b,
            Err(e) => { let _ = self.quitar_entrada(pnum, &mut padre, &nombre); let _ = self.liberar_inodo(num, true); let _ = self.confirmar(); return Err(e); }
        };
        let mut buf = alloc::vec![0u8; self.bs as usize];
        wr32(&mut buf, 0, num); wr16(&mut buf, 4, 12); buf[6] = 1; buf[7] = if self.con_filetype { TIPO_DIR } else { 0 }; buf[8] = b'.';
        wr32(&mut buf, 12, pnum); wr16(&mut buf, 16, (self.bs - 12) as u16); buf[18] = 2; buf[19] = buf[7]; buf[20] = b'.'; buf[21] = b'.';
        self.escribir_bloque(b, &buf)?;
        ino.tam = self.bs; ino.enlaces = 2;
        self.escribir_inodo(num, &ino)?;
        padre.enlaces += 1; padre.ctime = ahora();
        self.escribir_inodo(pnum, &padre)?;
        self.confirmar()
    }
    pub(super) fn crear_nodo_socket_lote(&mut self, ruta: &str, modo: u32) -> Resultado<bool> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        // [T-223] Los permisos llegan con la umask ya aplicada (antes, 0777 fijo).
        match self.crear_nodo(ruta, S_IFSOCK | (modo & 0o7777) as u16) {
            Ok(_) => Ok(true),
            Err(e) if e == errno::EEXIST => Ok(false),
            Err(e) => Err(e),
        }
    }
    pub(super) fn eliminar_directorio_lote(&mut self, ruta: &str) -> Resultado<()> {
        self.olvidar_rutas();
        if self.relativa(ruta)? == "/" { return Err(errno::EPERM); }
        let (pnum, mut padre, nombre) = self.resolver_padre(ruta)?;
        let num = self.buscar(&padre, nombre)?.ok_or(errno::ENOENT)?;
        let mut ino = self.leer_inodo(num)?;
        if !ino.es_dir() { return Err(errno::ENOTDIR); }
        if !self.dir_vacio(&ino)? { return Err(errno::ENOTEMPTY); }
        self.quitar_entrada(pnum, &mut padre, nombre)?;
        padre.enlaces = padre.enlaces.saturating_sub(1);
        self.escribir_inodo(pnum, &padre)?;
        self.destruir_inodo(num, &mut ino)?;
        self.confirmar()
    }
    pub(super) fn renombrar_lote(&mut self, origen: &str, destino: &str) -> Resultado<()> {
        self.olvidar_rutas();
        let (po, mut padre_o, nombre_o) = self.resolver_padre(origen)?;
        let num = self.buscar(&padre_o, nombre_o)?.ok_or(errno::ENOENT)?;
        let ino = self.leer_inodo(num)?;
        let (pd, mut padre_d, nombre_d) = self.resolver_padre(destino)?;
        if ino.es_dir() {
            // No se puede mover un directorio dentro de sí mismo.
            let ro = self.relativa(origen)?; let rd = self.relativa(destino)?;
            if rd.starts_with(ro) && rd[ro.len()..].starts_with('/') { return Err(errno::EINVAL); }
        }
        if let Some(existente) = self.buscar(&padre_d, nombre_d)? {
            if existente == num { return Ok(()); }
            let mut ex = self.leer_inodo(existente)?;
            if ex.es_dir() {
                if !ino.es_dir() { return Err(errno::EISDIR); }
                if !self.dir_vacio(&ex)? { return Err(errno::ENOTEMPTY); }
                self.quitar_entrada(pd, &mut padre_d, nombre_d)?;
                padre_d.enlaces = padre_d.enlaces.saturating_sub(1);
                self.destruir_inodo(existente, &mut ex)?;
            } else {
                if ino.es_dir() { return Err(errno::ENOTDIR); }
                self.quitar_entrada(pd, &mut padre_d, nombre_d)?;
                ex.enlaces = ex.enlaces.saturating_sub(1);
                if ex.enlaces == 0 { self.destruir_inodo(existente, &mut ex)?; } else { self.escribir_inodo(existente, &ex)?; }
            }
        }
        let tipo = self.tipo_entrada(ino.modo);
        self.anadir_entrada(pd, &mut padre_d, nombre_d, num, tipo)?;
        if po == pd { padre_o = self.leer_inodo(po)?; }
        self.quitar_entrada(po, &mut padre_o, nombre_o)?;
        if ino.es_dir() && po != pd {
            self.fijar_padre(&ino, pd)?;
            padre_o.enlaces = padre_o.enlaces.saturating_sub(1);
            self.escribir_inodo(po, &padre_o)?;
            let mut pdn = self.leer_inodo(pd)?;
            pdn.enlaces += 1;
            self.escribir_inodo(pd, &pdn)?;
        } else if po == pd {
            // `quitar_entrada` ya escribió `padre_o`; nada más.
        } else {
            self.escribir_inodo(po, &padre_o)?;
        }
        self.confirmar()
    }
    pub(super) fn enlace_simbolico_lote(&mut self, destino: &str, ruta: &str) -> Resultado<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        if destino.is_empty() || destino.len() > self.bs as usize { return Err(errno::ENAMETOOLONG); }
        let (num, mut ino, _p, _pi) = self.crear_nodo(ruta, S_IFLNK | 0o777)?;
        if destino.len() < 60 {
            let mut crudo = [0u8; 60];
            crudo[..destino.len()].copy_from_slice(destino.as_bytes());
            for i in 0..15 { ino.bloque[i] = rd32(&crudo, i * 4); }
        } else {
            let b = self.mapear_o_asignar(num, &mut ino, 0)?;
            let mut buf = alloc::vec![0u8; self.bs as usize];
            buf[..destino.len()].copy_from_slice(destino.as_bytes());
            self.escribir_bloque(b, &buf)?;
        }
        ino.tam = destino.len() as u32;
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
    pub(super) fn cambiar_modo_lote(&mut self, ruta: &str, modo: u32) -> Resultado<()> {
        let (num, mut ino) = self.resolver(ruta)?;
        ino.modo = (ino.modo & S_IFMT) | (modo as u16 & 0o7777);
        ino.ctime = ahora();
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
    pub(super) fn cambiar_propietario_lote(&mut self, ruta: &str, uid: u32, gid: u32) -> Resultado<()> {
        let (num, mut ino) = self.resolver(ruta)?;
        // ext2 rev1 guarda 16 bits (los altos viven en osd2; no los usamos).
        if uid != u32::MAX { if uid > 0xFFFF { return Err(errno::EINVAL); } ino.uid = uid as u16; }
        if gid != u32::MAX { if gid > 0xFFFF { return Err(errno::EINVAL); } ino.gid = gid as u16; }
        // POSIX: chown borra setuid/setgid de ficheros regulares.
        if ino.es_reg() { ino.modo &= !0o6000; }
        ino.ctime = ahora();
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
    /// [T-172] utimensat(2): el inodo guarda segundos de 32 bits sin signo
    /// (ext2 rev1, hasta 2106); fuera de rango, EINVAL sin tocar nada.
    pub(super) fn fijar_tiempos_lote(&mut self, ruta: &str, atime: Option<u64>, mtime: Option<u64>, seguir: bool) -> Resultado<()> {
        let (num, mut ino) = self.resolver_con(ruta, seguir)?;
        if atime.map_or(false, |t| t > u32::MAX as u64) || mtime.map_or(false, |t| t > u32::MAX as u64) {
            return Err(errno::EINVAL);
        }
        if let Some(t) = atime { ino.atime = t as u32; }
        if let Some(t) = mtime { ino.mtime = t as u32; }
        ino.ctime = ahora();
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
    pub(super) fn enlazar_lote(&mut self, existente: &str, nuevo: &str) -> Resultado<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        let (num, mut ino) = self.resolver_con(existente, false)?; // link(2) no sigue el enlace final
        if ino.es_dir() { return Err(errno::EPERM); }
        if ino.enlaces == u16::MAX { return Err(errno::EMLINK); }
        let (pnum, mut padre, nombre) = self.resolver_padre(nuevo)?;
        if self.buscar(&padre, nombre)?.is_some() { return Err(errno::EEXIST); }
        let nombre = String::from(nombre);
        let tipo = if ino.es_lnk() { TIPO_LNK } else { TIPO_REG };
        self.anadir_entrada(pnum, &mut padre, &nombre, num, tipo)?;
        ino.enlaces += 1;
        ino.ctime = ahora();
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
}

// [2.2.0] `metadatos_concurrentes`: Ext2 debe ser `Sync` (cachés de bloques
// y rutas con cerrojo propio); si deja de serlo, esto no compila.
const _: () = { const fn es_sync<T: Sync>() {} es_sync::<Ext2>() };
