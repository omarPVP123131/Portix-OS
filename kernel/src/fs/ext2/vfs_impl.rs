//! El contrato `SistemaDeFicheros` de ext2.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

impl SistemaDeFicheros for Ext2 {
    fn metadatos_concurrentes(&self) -> bool { true }
    fn solo_lectura(&self) -> bool { self.solo_lectura }
    fn tipo(&self) -> &'static str { "ext2" }
    fn generacion(&self) -> Option<u64> { Some(GENERACION.load(core::sync::atomic::Ordering::SeqCst)) }
    fn montado_en(&self) -> &str { &self.prefijo }
    fn fijar_montaje(&mut self, prefijo: &str) { self.prefijo = String::from(limpiar(prefijo)); self.olvidar_rutas(); }

    fn metadatos(&self, ruta: &str) -> Resultado<Metadatos> {
        let (num, ino) = self.resolver(ruta)?;
        Ok(self.metadatos_de(num, &ino))
    }

    fn leer(&mut self, ruta: &str, desplazamiento: u64, buf: &mut [u8]) -> Resultado<usize> {
        self.leer_compartido(ruta, desplazamiento, buf).unwrap_or(Err(errno::EIO))
    }

    /// [2.2.0] La lectura no modifica el volumen (sólo las cachés, con sus
    /// cerrojos): con el VFS compartido, varias CPU leen a la vez.
    fn leer_compartido(&self, ruta: &str, desplazamiento: u64, buf: &mut [u8]) -> Option<Resultado<usize>> {
        let t0 = p_tsc();
        let r = self.leer_medido(ruta, desplazamiento, buf);
        p_sumar(&perfil::LECTURAS, 1);
        p_sumar(&perfil::CICLOS_LECTURA, p_tsc().wrapping_sub(t0));
        Some(r)
    }

    fn escribir(&mut self, ruta: &str, desplazamiento: u64, datos: &[u8]) -> Resultado<usize> {
        let t0 = p_tsc();
        let r = self.en_lote(|s| s.escribir_lote(ruta, desplazamiento, datos));
        p_sumar(&perfil::ESCRITURAS, 1);
        p_sumar(&perfil::CICLOS_ESCRITURA, p_tsc().wrapping_sub(t0));
        r
    }

    fn crear(&mut self, ruta: &str, modo: u32) -> Resultado<()> { self.en_lote(|s| s.crear_lote(ruta, modo)) }

    fn truncar(&mut self, ruta: &str, longitud: u64) -> Resultado<()> {
        let t0 = p_tsc();
        let r = self.en_lote(|s| s.truncar_lote(ruta, longitud));
        p_sumar(&perfil::CICLOS_TRUNCAR, p_tsc().wrapping_sub(t0));
        r
    }

    fn eliminar(&mut self, ruta: &str) -> Resultado<()> { self.en_lote(|s| s.eliminar_lote(ruta)) }

    fn crear_directorio(&mut self, ruta: &str, modo: u32) -> Resultado<()> { self.en_lote(|s| s.crear_directorio_lote(ruta, modo)) }

    /// [D-Bus] Nodo S_IFSOCK real: sin el, un cliente no puede descubrir el
    /// socket por su ruta y `ls /tmp` no muestra nada aunque haya bind().
    fn crear_nodo_socket(&mut self, ruta: &str, modo: u32) -> Resultado<bool> { self.en_lote(|s| s.crear_nodo_socket_lote(ruta, modo)) }

    fn eliminar_directorio(&mut self, ruta: &str) -> Resultado<()> { self.en_lote(|s| s.eliminar_directorio_lote(ruta)) }

    fn listar(&self, ruta: &str) -> Resultado<Vec<EntradaDir>> {
        let (_num, dir) = self.resolver(ruta)?;
        if !dir.es_dir() { return Err(errno::ENOTDIR); }
        let mut crudas: Vec<(u32, String)> = Vec::new();
        self.recorrer_dir(&dir, &mut |ino, _t, n| {
            if n != b"." && n != b".." {
                if let Ok(s) = core::str::from_utf8(n) { crudas.push((ino, String::from(s))); }
            }
            true
        })?;
        let mut salida = Vec::with_capacity(crudas.len());
        for (ino, nombre) in crudas {
            let i = self.leer_inodo(ino)?;
            salida.push(EntradaDir { nombre, modo: i.modo as u32, tam: i.tamano(), ino: ino as u64 });
        }
        Ok(salida)
    }

    fn renombrar(&mut self, origen: &str, destino: &str) -> Resultado<()> { self.en_lote(|s| s.renombrar_lote(origen, destino)) }

    fn enlace_simbolico(&mut self, destino: &str, ruta: &str) -> Resultado<()> { self.en_lote(|s| s.enlace_simbolico_lote(destino, ruta)) }

    fn leer_enlace(&self, ruta: &str) -> Resultado<String> {
        let (_num, ino) = self.resolver_con(ruta, false)?;
        if !ino.es_lnk() { return Err(errno::EINVAL); }
        self.destino_enlace(&ino)
    }

    fn metadatos_sin_seguir(&self, ruta: &str) -> Resultado<Metadatos> {
        let (num, ino) = self.resolver_con(ruta, false)?;
        Ok(self.metadatos_de(num, &ino))
    }

    fn cambiar_modo(&mut self, ruta: &str, modo: u32) -> Resultado<()> { self.en_lote(|s| s.cambiar_modo_lote(ruta, modo)) }

    fn cambiar_propietario(&mut self, ruta: &str, uid: u32, gid: u32) -> Resultado<()> { self.en_lote(|s| s.cambiar_propietario_lote(ruta, uid, gid)) }
    fn fijar_tiempos(&mut self, ruta: &str, atime: Option<u64>, mtime: Option<u64>, seguir: bool) -> Resultado<()> { self.en_lote(|s| s.fijar_tiempos_lote(ruta, atime, mtime, seguir)) }

    fn enlazar(&mut self, existente: &str, nuevo: &str) -> Resultado<()> { self.en_lote(|s| s.enlazar_lote(existente, nuevo)) }

    fn sincronizar(&mut self) -> Resultado<()> {
        self.volcar_ahora()
    }

    fn sincronizar_fichero(&mut self) -> Resultado<()> {
        self.volcar_con(false)
    }

    fn volcar_vencido(&mut self, ahora: u64) -> Option<u64> {
        if self.sucio_desde == 0 { return None; }
        let vence = self.sucio_desde + plazo();
        if ahora < vence { return Some(vence); }
        VOLCADOS_DIFERIDOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        match self.volcar_ahora() {
            Ok(()) => None,
            Err(_) => {
                // Se reintenta con el siguiente plazo; el error ya salió por la serie.
                self.sucio_desde = ahora.max(1);
                Some(ahora + plazo())
            }
        }
    }

    fn pendiente_de_volcar(&self) -> bool { self.sucio_desde != 0 }

    fn descartar_cache_bloques(&mut self) { self.cache.lock().descartar_todo(); self.olvidar_rutas(); }

    fn cache_bloques(&self) -> Option<(u64, u64, usize)> {
        let (a, f, _, bytes) = self.estadisticas_cache();
        Some((a, f, bytes))
    }

    /// Verificador real: (1) recuenta los mapas de bits de bloques e inodos y
    /// los contrasta con los contadores de cada grupo y del superbloque;
    /// (2) recorre el árbol desde la raíz y comprueba que el conjunto de inodos
    /// alcanzables coincide con el mapa de inodos, que los enlaces de cada
    /// directorio cuadran y que ningún bloque de datos está marcado libre.
    fn verificar(&mut self) -> Resultado<InformeVerificacion> {
        let mut inf = InformeVerificacion::default();
        let mut mapa_b = alloc::vec![0u8; self.bs as usize];
        let mut mapa_i = alloc::vec![0u8; self.bs as usize];
        let mut libres_b_total = 0u32;
        let mut libres_i_total = 0u32;
        let mut bits_bloques: Vec<u8> = Vec::new();
        let mut bits_inodos: Vec<u8> = Vec::new();
        for g in 0..self.grupos {
            self.leer_bloque(self.gd(g, 0), &mut mapa_b)?;
            self.leer_bloque(self.gd(g, 4), &mut mapa_i)?;
            let nb = self.bloques_en_grupo(g) as usize;
            let mut lb = 0u32;
            for i in 0..nb { if mapa_b[i / 8] & (1 << (i % 8)) == 0 { lb += 1; } }
            let mut li = 0u32;
            for i in 0..self.ipg as usize { if mapa_i[i / 8] & (1 << (i % 8)) == 0 { li += 1; } }
            if lb != self.gd(g, 12) { inf.incoherencias.push(alloc::format!("grupo {}: bloques libres mapa={} descriptor={}", g, lb, self.gd(g, 12))); }
            if li != self.gd(g, 14) { inf.incoherencias.push(alloc::format!("grupo {}: inodos libres mapa={} descriptor={}", g, li, self.gd(g, 14))); }
            libres_b_total += lb; libres_i_total += li;
            bits_bloques.extend_from_slice(&mapa_b[..(self.bpg as usize + 7) / 8]);
            bits_inodos.extend_from_slice(&mapa_i[..(self.ipg as usize + 7) / 8]);
            inf.bloques_revisados += nb as u64;
        }
        if libres_b_total != self.sb_libres_bloques() { inf.incoherencias.push(alloc::format!("superbloque: bloques libres {} frente a {} contados", self.sb_libres_bloques(), libres_b_total)); }
        if libres_i_total != self.sb_libres_inodos() { inf.incoherencias.push(alloc::format!("superbloque: inodos libres {} frente a {} contados", self.sb_libres_inodos(), libres_i_total)); }
        let bit_bloque = |b: u32| -> bool {
            let r = b - self.primer_dato; let g = r / self.bpg; let i = (r % self.bpg) as usize;
            let base = (g as usize) * ((self.bpg as usize + 7) / 8);
            bits_bloques.get(base + i / 8).map(|x| x & (1 << (i % 8)) != 0).unwrap_or(false)
        };
        let bit_inodo = |n: u32| -> bool {
            let g = (n - 1) / self.ipg; let i = ((n - 1) % self.ipg) as usize;
            let base = (g as usize) * ((self.ipg as usize + 7) / 8);
            bits_inodos.get(base + i / 8).map(|x| x & (1 << (i % 8)) != 0).unwrap_or(false)
        };
        // Recorrido del árbol.
        let mut alcanzados: Vec<u32> = Vec::new();
        let mut enlaces: Vec<(u32, u32)> = Vec::new(); // (ino, referencias vistas)
        let mut pila: Vec<u32> = alloc::vec![RAIZ];
        let cuenta = |v: &mut Vec<(u32, u32)>, n: u32| { if let Some(e) = v.iter_mut().find(|e| e.0 == n) { e.1 += 1; } else { v.push((n, 1)); } };
        cuenta(&mut enlaces, RAIZ); // ".." de la raíz apunta a sí misma: se cuenta abajo
        while let Some(d) = pila.pop() {
            if alcanzados.contains(&d) { continue; }
            alcanzados.push(d);
            let ino = self.leer_inodo(d)?;
            inf.inodos_revisados += 1;
            if !bit_inodo(d) { inf.incoherencias.push(alloc::format!("inodo {} en uso pero libre en el mapa", d)); }
            // bloques del inodo marcados en uso
            let nb = ((ino.tamano() + self.bs as u64 - 1) / self.bs as u64) as u32;
            if !ino.enlace_rapido() {
                for lb in 0..nb {
                    let b = self.mapear(&ino, lb)?;
                    if b != 0 && !bit_bloque(b) { inf.incoherencias.push(alloc::format!("inodo {}: bloque {} en uso pero libre en el mapa", d, b)); }
                }
            }
            if ino.es_dir() {
                let mut hijos: Vec<(u32, bool)> = Vec::new();
                let mut vistos_punto = 0;
                self.recorrer_dir(&ino, &mut |n, _t, nombre| {
                    if nombre == b"." { vistos_punto += 1; if n != d { hijos.push((0, false)); } }
                    else if nombre == b".." { vistos_punto += 1; hijos.push((n, true)); }
                    else { hijos.push((n, false)); }
                    true
                })?;
                if vistos_punto != 2 { inf.incoherencias.push(alloc::format!("directorio {}: faltan '.' o '..'", d)); }
                for (n, es_pp) in hijos {
                    if n == 0 { inf.incoherencias.push(alloc::format!("directorio {}: '.' no apunta a si mismo", d)); continue; }
                    if es_pp { if d != RAIZ { cuenta(&mut enlaces, n); } continue; }
                    cuenta(&mut enlaces, n);
                    let h = self.leer_inodo(n)?;
                    if h.es_dir() { pila.push(n); } else if !alcanzados.contains(&n) {
                        alcanzados.push(n);
                        inf.inodos_revisados += 1;
                        if !bit_inodo(n) { inf.incoherencias.push(alloc::format!("inodo {} en uso pero libre en el mapa", n)); }
                        if !h.enlace_rapido() {
                            let nbh = ((h.tamano() + self.bs as u64 - 1) / self.bs as u64) as u32;
                            for lb in 0..nbh.min(12 + self.punteros_por_bloque() * 2) {
                                let b = self.mapear(&h, lb)?;
                                if b != 0 && !bit_bloque(b) { inf.incoherencias.push(alloc::format!("inodo {}: bloque {} en uso pero libre en el mapa", n, b)); }
                            }
                        }
                    }
                }
            }
        }
        // Contadores de enlaces (directorios: 1 por entrada + 1 por "." + 1 por cada hijo "..").
        for (n, refs) in &enlaces {
            let i = self.leer_inodo(*n)?;
            let esperado = if i.es_dir() { refs + 1 } else { *refs };
            if esperado != i.enlaces as u32 { inf.incoherencias.push(alloc::format!("inodo {}: enlaces {} pero {} referencias", n, i.enlaces, esperado)); }
        }
        // Inodos marcados en uso que nadie alcanza (salvo los reservados < primer_inodo).
        let mut huerfanos = 0u32;
        for n in self.primer_inodo..=self.inodos_total {
            if bit_inodo(n) && !alcanzados.contains(&n) { huerfanos += 1; }
        }
        if huerfanos > 0 { inf.incoherencias.push(alloc::format!("{} inodos marcados en uso sin entrada de directorio", huerfanos)); }
        Ok(inf)
    }

    fn espacio(&self) -> (u64, u64, u32) {
        (self.sb_libres_bloques() as u64, self.bloques_total as u64, self.bs)
    }
}
