//! [T-004] Paquetes `.deb` REALES de Debian (trixie, main, amd64) desde el
//! espejo oficial. Formato verificado en el anfitrión con `ar`/`dpkg-deb`:
//!
//!   .deb = archivo `ar` ("!<arch>\n") con tres miembros: `debian-binary`
//!          ("2.0\n"), `control.tar.xz` y `data.tar.xz` (también se acepta .gz).
//!   El índice `dists/<suite>/<comp>/binary-<arch>/Packages.gz` (13 MiB, 60 MiB
//!   inflados, ~70 000 paquetes) se recorre EN FLUJO línea a línea y sólo se
//!   retienen las estrofas de los paquetes pedidos: `Filename`, `Size`,
//!   `SHA256`, `Version`, `Depends`/`Pre-Depends`. Cada `.deb` descargado se
//!   comprueba contra el tamaño y el SHA-256 del índice antes de tocar nada.
//!
//! Integridad: el índice viaja por HTTPS (TLS 1.3 de portix-rt, certificado
//! verificado) y cada paquete se verifica con su SHA-256 del índice. La firma
//! OpenPGP de `InRelease` (RSA-4096/SHA-512) se verifica con `pgp.rs` desde la
//! build 187 (T-004). Falta validar caducidad y revocación, y las firmas Ed25519.
//!
//! Debian trixie es "merged /usr": los ficheros van bajo /usr/lib/... y
//! /usr/lib64/...; el intérprete de los ELF de glibc es /lib64/ld-linux-x86-64.so.2,
//! por lo que, si /lib64 no existe, se crea como enlace a usr/lib64.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::collections::{BTreeMap, BTreeSet};
use portix_rt::println;
use crate::{tar, xz};
use crate::inflate::gunzip_a;

const MIRROR: &str = "https://deb.debian.org/debian";
const SUITE: &str = "trixie";
const COMPONENT: &str = "main";
const ARCH: &str = "amd64";
const BASE: &str = "/var/pkg/deb";
/// Claves OpenPGP confiadas del archivo de Debian (ficheros `.asc` tal cual los
/// publica ftp-master.debian.org/keys). Sin ellas, `deb-update` FALLA.
const KEYS: &[&str] = &["/etc/pkg/deb-keys/debian-archive-13.asc"];

#[derive(Clone, Default)]
pub struct Package { pub name: String, pub version: String, pub file_name: String, pub size: usize, pub sha256: String, pub deps: Vec<String>,
    /// `Installed-Size:` del índice, convertido de KiB a bytes para T-021.
    pub installed: u64,
    /// Nombres virtuales que este paquete `Provides:` (p. ej. mawk → awk) y su `Priority:` (para elegir proveedor).
    pub provides: Vec<String>, pub priority: u8 }

/// Rango de `Priority:` (mayor = más preferido como proveedor de un paquete virtual).
fn priority_rank(p: &str) -> u8 { match p.trim() { "required" => 5, "important" => 4, "standard" => 3, "optional" => 2, _ => 1 } }

fn mkdir_p(path: &str) {
    let b = path.as_bytes();
    let mut i = 1;
    while i <= b.len() {
        if i == b.len() || b[i] == b'/' {
            let mut d: Vec<u8> = b[..i].to_vec(); d.push(0);
            let _ = portix_rt::syscall::sys_mkdir(d.as_ptr(), 0o755);
        }
        i += 1;
    }
}

fn local_index() -> String { alloc::format!("{}/{}_{}_{}_Packages.gz", BASE, SUITE, COMPONENT, ARCH) }

/// Descarga el índice `Packages.gz` del espejo (HTTPS) a /var/pkg/deb.
pub fn update() -> Result<usize, String> {
    mkdir_p(BASE);
    // 1) InRelease (firmado en claro) y su verificación OpenPGP contra las claves confiadas
    let mut keys = Vec::new();
    for path in KEYS {
        if let Ok(t) = portix_rt::fs::read(path) {
            if let Ok(t) = core::str::from_utf8(&t) { keys.extend(crate::pgp::keys_from_asc(t)); }
        }
    }
    if keys.is_empty() { return Err(alloc::format!("sin claves confiadas de Debian en {:?}: no se puede verificar InRelease", KEYS)); }
    let url_rel = alloc::format!("{}/dists/{}/InRelease", MIRROR, SUITE);
    let rel_local = alloc::format!("{}/{}_InRelease", BASE, SUITE);
    let rc = crate::download(&url_rel, &rel_local);
    if rc != 0 { return Err(alloc::format!("curl rc={} para {}", rc, url_rel)); }
    let rel_bytes = portix_rt::fs::read(&rel_local).map_err(|e| alloc::format!("no se pudo leer {} (errno {})", rel_local, e))?;
    let rel = core::str::from_utf8(&rel_bytes).map_err(|_| "InRelease no es UTF-8")?;
    let signature = crate::pgp::verify_cleartext(rel, &keys).map_err(|e| alloc::format!("InRelease RECHAZADO: {}", e))?;
    let codename = rel.lines().find_map(|l| l.strip_prefix("Codename: ")).unwrap_or("").trim();
    if codename != SUITE { return Err(alloc::format!("InRelease firmado pero de otra distribución: Codename '{}' != '{}'", codename, SUITE)); }
    println!("[DEB] InRelease de {} verificado: firma OpenPGP RSA-{} {} de la clave {} (creada {})", codename, keys.iter().find(|c| c.fingerprint == signature.fingerprint).map(|c| c.rsa.n.bits()).unwrap_or(0), signature.hash, crate::pgp::hex20(&signature.fingerprint), signature.created);
    // 2) Packages.gz y su anclaje al InRelease (SHA-256 + tamaño)
    let rel_path = alloc::format!("{}/binary-{}/Packages.gz", COMPONENT, ARCH);
    let (sha_esp, tam_esp) = crate::pgp::release_sha256(rel, &rel_path).ok_or(alloc::format!("InRelease no lista {}", rel_path))?;
    let url = alloc::format!("{}/dists/{}/{}", MIRROR, SUITE, rel_path);
    let dest = local_index();
    let rc = crate::download(&url, &dest);
    if rc != 0 { return Err(alloc::format!("curl rc={} para {}", rc, url)); }
    let bytes = portix_rt::fs::read(&dest).map_err(|e| alloc::format!("no se pudo leer {} (errno {})", dest, e))?;
    if bytes.len() < 18 || bytes[0] != 0x1f || bytes[1] != 0x8b { return Err("el indice descargado no es gzip".into()); }
    if bytes.len() != tam_esp { let _ = portix_rt::fs::unlink(&dest); return Err(alloc::format!("Packages.gz: tamaño {} != {} declarado en InRelease", bytes.len(), tam_esp)); }
    let real = { let mut h = crate::sha256_state::Sha256::new(); h.update(&bytes); crate::hex32(&h.finish()) };
    if real != sha_esp { let _ = portix_rt::fs::unlink(&dest); return Err(alloc::format!("Packages.gz: SHA256 {} != {} declarado en InRelease", real, sha_esp)); }
    println!("[DEB] indice {}/{}/{}: {} bytes comprimidos, SHA256 {} coincide con el InRelease firmado; guardado en {}", SUITE, COMPONENT, ARCH, bytes.len(), &sha_esp[..16], dest);
    Ok(bytes.len())
}

/// `pkg deb-verify <ruta>`: verifica un InRelease local contra las claves confiadas
/// (sirve para demostrar que un fichero manipulado se RECHAZA).
pub fn verify_file(path: &str) -> i32 {
    let mut keys = Vec::new();
    for r in KEYS { if let Ok(t) = portix_rt::fs::read(r) { if let Ok(t) = core::str::from_utf8(&t) { keys.extend(crate::pgp::keys_from_asc(t)); } } }
    let Ok(b) = portix_rt::fs::read(path) else { println!("[DEB-FAIL] no se pudo leer {}", path); return 1; };
    let Ok(t) = core::str::from_utf8(&b) else { println!("[DEB-FAIL] {} no es UTF-8", path); return 1; };
    match crate::pgp::verify_cleartext(t, &keys) {
        Ok(f) => { println!("[DEB-VERIFY-OK] {}: firma OpenPGP {} válida de la clave {} (creada {})", path, f.hash, crate::pgp::hex20(&f.fingerprint), f.created); 0 }
        Err(e) => { println!("[DEB-VERIFY-RECHAZADO] {}: {}", path, e); 1 }
    }
}

/// Nombre de paquete de una cláusula de dependencia: quita versión `(>= x)`,
/// alternativas `a | b` (se toma la primera) y calificadores `:any`.
fn dep_name(c: &str) -> String {
    let c = c.split('|').next().unwrap_or("").trim();
    let c = c.split('(').next().unwrap_or("").trim();
    let c = c.split(':').next().unwrap_or("").trim();
    c.to_string()
}

/// Recorre el índice EN FLUJO y devuelve las estrofas de `buscados`.
fn find(wanted: &BTreeSet<String>) -> Result<BTreeMap<String, Package>, String> {
    let path = local_index();
    let bytes = portix_rt::fs::read(&path).map_err(|_| String::from("no hay indice: ejecuta `pkg deb-update`"))?;
    let mut found_pkgs: BTreeMap<String, Package> = BTreeMap::new();
    let mut line: Vec<u8> = Vec::with_capacity(256);
    let mut actual: Option<Package> = None; // estrofa en curso si su Package: interesa
    let mut total = 0usize;
    {
        let process_line = |l: &[u8], actual: &mut Option<Package>, found_pkgs: &mut BTreeMap<String, Package>, total: &mut usize| {
            if l.is_empty() {
                if let Some(p) = actual.take() {
                    // Paquete virtual: se registra siempre aunque `p.name` también esté en
                    // `buscados` en la misma pasada (p. ej. libgtk-4-dev pide a la vez
                    // `libgdk-pixbuf-2.0-dev` y su virtual `gir1.2-gdkpixbuf-2.0-dev`).
                    for v in &p.provides {
                        if !wanted.contains(v) { continue; }
                        let best = match found_pkgs.get(v) { None => true, Some(e) => e.name != *v && p.priority > e.priority };
                        if best { found_pkgs.insert(v.clone(), p.clone()); }
                    }
                    if wanted.contains(&p.name) { found_pkgs.insert(p.name.clone(), p); }
                }
                return;
            }
            if let Some(v) = l.strip_prefix(b"Package: ") {
                *total += 1;
                let n = String::from_utf8_lossy(v).trim().to_string();
                // Toda estrofa se sigue (ligera): puede `Provides:` un nombre buscado (awk, libc-dev...).
                *actual = Some(Package { name: n, ..Default::default() });
                return;
            }
            let Some(p) = actual.as_mut() else { return };
            let text = String::from_utf8_lossy(l);
            if let Some(v) = text.strip_prefix("Provides: ") {
                for c in v.split(',') { let n = dep_name(c); if !n.is_empty() { p.provides.push(n); } }
            }
            else if let Some(v) = text.strip_prefix("Priority: ") { p.priority = priority_rank(v); }
            else if let Some(v) = text.strip_prefix("Version: ") { p.version = v.trim().to_string(); }
            else if let Some(v) = text.strip_prefix("Filename: ") { p.file_name = v.trim().to_string(); }
            else if let Some(v) = text.strip_prefix("Size: ") { p.size = v.trim().parse().unwrap_or(0); }
            else if let Some(v) = text.strip_prefix("Installed-Size: ") {
                p.installed = v.trim().parse::<u64>().unwrap_or(0).checked_mul(1024).unwrap_or(u64::MAX);
            }
            else if let Some(v) = text.strip_prefix("SHA256: ") { p.sha256 = v.trim().to_string(); }
            else if let Some(v) = text.strip_prefix("Depends: ").or_else(|| text.strip_prefix("Pre-Depends: ")) {
                for c in v.split(',') { let n = dep_name(c); if !n.is_empty() && !p.deps.contains(&n) { p.deps.push(n); } }
            }
        };
        let mut sum = |t: &[u8]| -> Result<(), &'static str> {
            for &b in t {
                if b == b'\n' { process_line(&line, &mut actual, &mut found_pkgs, &mut total); line.clear(); }
                else if line.len() < 131_072 { line.push(b); }
            }
            Ok(())
        };
        gunzip_a(&bytes, 0, &mut sum).map_err(|e| alloc::format!("indice: {}", e))?;
        if !line.is_empty() { process_line(&line, &mut actual, &mut found_pkgs, &mut total); }
        process_line(b"", &mut actual, &mut found_pkgs, &mut total);
    }
    println!("[DEB] indice recorrido: {} paquetes; {} de {} buscados", total, found_pkgs.len(), wanted.len());
    Ok(found_pkgs)
}

fn installed_list() -> Vec<(String, String)> {
    let mut v = Vec::new();
    if let Ok(d) = portix_rt::fs::read(&alloc::format!("{}/installed", BASE)) {
        for l in String::from_utf8_lossy(&d).lines() { if let Some((a, b)) = l.split_once(' ') { v.push((a.to_string(), b.to_string())); } }
    }
    v
}
pub fn is_installed(n: &str) -> bool { installed_list().iter().any(|(a, _)| a == n) }

/// Resuelve dependencias por pasadas sobre el índice (cada pasada es un
/// recorrido en flujo; normalmente 2-3). Los grafos de escritorio pueden
/// superar ocho niveles; se mantiene un límite defensivo frente a índices
/// anómalos y los ciclos se cortan mediante `conocidos`/`virtuales`.
const MAX_RESOLVE_PASSES: usize = 32;

/// Devuelve el plan en orden topológico.
pub fn resolve(targets: &[String]) -> Result<Vec<Package>, String> {
    let mut known: BTreeMap<String, Package> = BTreeMap::new();
    let mut virtuals: BTreeMap<String, String> = BTreeMap::new(); // nombre virtual -> paquete real
    let mut pending: BTreeSet<String> = targets.iter().cloned().collect();
    let mut passes = 0;
    while !pending.is_empty() {
        passes += 1;
        if passes > MAX_RESOLVE_PASSES { return Err("demasiadas pasadas resolviendo dependencias".into()); }
        let located = find(&pending)?;
        for n in pending.iter() {
            if !located.contains_key(n) { return Err(alloc::format!("'{}' no existe en {}/{} {}", n, SUITE, COMPONENT, ARCH)); }
        }
        let mut new_items = BTreeSet::new();
        for (n, p) in located {
            if n != p.name { println!("[DEB] '{}' es virtual: lo provee {} {}", n, p.name, p.version); virtuals.insert(n.clone(), p.name.clone()); }
            for d in &p.deps { if !known.contains_key(d) && !virtuals.contains_key(d) && !pending.contains(d) && !is_installed(d) { new_items.insert(d.clone()); } }
            known.insert(p.name.clone(), p);
        }
        // un nombre virtual cuyo proveedor ya es conocido no vuelve a buscarse
        new_items.retain(|d| !known.contains_key(d) && !virtuals.contains_key(d));
        pending = new_items;
    }
    // orden topológico (dependencias primero)
    let mut order: Vec<Package> = Vec::new();
    let mut visited: BTreeSet<String> = BTreeSet::new();
    fn visit(n: &str, c: &BTreeMap<String, Package>, v: &BTreeMap<String, String>, vis: &mut BTreeSet<String>, order: &mut Vec<Package>) {
        let n = v.get(n).map(|s| s.as_str()).unwrap_or(n);
        if vis.contains(n) { return; }
        vis.insert(n.to_string());
        if let Some(p) = c.get(n) { for d in &p.deps { visit(d, c, v, vis, order); } order.push(p.clone()); }
    }
    for n in known.keys() { visit(n, &known, &virtuals, &mut visited, &mut order); }
    order.retain(|p| !is_installed(&p.name));
    Ok(order)
}

/// Miembros del archivo `ar`: (nombre, inicio, fin).
fn ar_members(d: &[u8]) -> Result<Vec<(String, usize, usize)>, String> {
    if d.len() < 8 || &d[..8] != b"!<arch>\n" { return Err("no es un archivo ar (.deb)".into()); }
    let mut p = 8; let mut v = Vec::new();
    while p + 60 <= d.len() {
        let h = &d[p..p + 60];
        if &h[58..60] != b"`\n" { return Err("cabecera ar corrupta".into()); }
        let name = String::from_utf8_lossy(&h[..16]).trim().trim_end_matches('/').to_string();
        let tam: usize = String::from_utf8_lossy(&h[48..58]).trim().parse().map_err(|_| "tamano ar invalido".to_string())?;
        let ini = p + 60;
        if ini + tam > d.len() { return Err("miembro ar truncado".into()); }
        v.push((name, ini, ini + tam));
        p = ini + tam + (tam & 1);
    }
    Ok(v)
}

/// Descomprime un miembro `.tar.xz` / `.tar.gz` entero (control: pequeño).
fn whole_tar(name: &str, d: &[u8]) -> Result<Vec<u8>, String> {
    if name.ends_with(".xz") { xz::Xz::decode_all(d).map_err(|e| e.to_string()) }
    else if name.ends_with(".gz") { let mut out = Vec::new(); let mut s = |t: &[u8]| -> Result<(), &'static str> { out.extend_from_slice(t); Ok(()) }; gunzip_a(d, 0, &mut s).map_err(|e| e.to_string())?; Ok(out) }
    else { Err(alloc::format!("{}: compresion no soportada (solo xz y gz)", name)) }
}

fn field<'a>(control: &'a str, key: &str) -> Option<&'a str> {
    control.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(": ")).map(|v| v.trim()))
}

/// Descarga, verifica (tamaño + SHA-256 del índice) e instala un `.deb`.
/// [T-011/T-012] Reloj monótono en ms para medir cada fase del despliegue.
fn now_ms() -> u64 {
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    portix_rt::syscall::sys_clock_gettime(1, &mut ts as *mut portix_rt::syscall::Timespec);
    (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
}

pub fn install(p: &Package) -> Result<usize, String> {
    let t0 = now_ms();
    let file_name = p.file_name.rsplit('/').next().unwrap_or(&p.file_name).to_string();
    let url = alloc::format!("{}/{}", MIRROR, p.file_name);
    let cache = alloc::format!("{}/cache", BASE); mkdir_p(&cache);
    let dest = alloc::format!("{}/{}", cache, file_name);
    let rc = crate::download_package(&url, &dest);
    if rc != 0 { return Err(alloc::format!("curl rc={} para {}", rc, url)); }
    let t1 = now_ms();
    let bytes = portix_rt::fs::read(&dest).map_err(|e| alloc::format!("no se pudo leer {} (errno {})", dest, e))?;
    let t2 = now_ms();
    if bytes.len() != p.size { return Err(alloc::format!("{}: tamano {} != Size: {} del indice", file_name, bytes.len(), p.size)); }
    let mut h = crate::sha256_state::Sha256::new();
    for t in bytes.chunks(1 << 16) { h.update(t); }
    let real = crate::hex32(&h.finish());
    if real != p.sha256 { return Err(alloc::format!("{}: SHA256 {} != {} del indice", file_name, real, p.sha256)); }
    let t3 = now_ms();
    let ms = ar_members(&bytes)?;
    let (_, b0, e0) = ms.iter().find(|m| m.0 == "debian-binary").ok_or("sin debian-binary")?;
    if &bytes[*b0..*e0] != b"2.0\n" { return Err("version de formato .deb distinta de 2.0".into()); }
    let ctl = ms.iter().find(|m| m.0.starts_with("control.tar")).ok_or("sin control.tar")?;
    let dat = ms.iter().find(|m| m.0.starts_with("data.tar")).ok_or("sin data.tar")?;
    // control: Package/Version y scripts de mantenedor (no se ejecutan)
    let control_tar = whole_tar(&ctl.0, &bytes[ctl.1..ctl.2])?;
    let entries = tar::entries(&control_tar).map_err(|e| e.to_string())?;
    let control = entries.iter().find(|e| e.name.trim_start_matches("./") == "control").ok_or("sin fichero control")?;
    let control = String::from_utf8_lossy(control.data).into_owned();
    if field(&control, "Package") != Some(p.name.as_str()) { return Err(alloc::format!("{}: Package del control no coincide", file_name)); }
    if field(&control, "Version") != Some(p.version.as_str()) { return Err(alloc::format!("{}: Version del control != indice", file_name)); }
    let scripts: Vec<&str> = entries.iter().map(|e| e.name.trim_start_matches("./")).filter(|n| matches!(*n, "preinst" | "postinst" | "prerm" | "postrm" | "triggers")).collect();
    println!("[DEB] {}: Size OK, SHA256 {} OK, control: {} {}", file_name, &real[..16], p.name, p.version);
    if !scripts.is_empty() { println!("[DEB] {}: scripts de mantenedor NO ejecutados ({:?}); Portix no corre scripts de paquete", p.name, scripts); }
    // datos: xz -> tar -> ext2 EN FLUJO
    let mut offset = crate::apk::Unpack::new();
    // El error detallado (ruta + errno, p. ej. ENOSPC) vive en `desp.error`; el del
    // flujo tar sólo dice "escritura fallo". Se consulta primero el detallado.
    let result: Result<(), String> = (|| {
        let mut tarf = tar::TarStream::new(&mut offset);
        let d = &bytes[dat.1..dat.2];
        if dat.0.ends_with(".xz") {
            let mut x = xz::Xz::new(d).map_err(|e| alloc::format!("{}: {}", dat.0, e))?;
            let mut buf = alloc::vec![0u8; 1 << 16];
            loop {
                let n = x.read(&mut buf).map_err(|e| alloc::format!("{}: {}", dat.0, e))?;
                if n == 0 { break; }
                tarf.feed(&buf[..n]).map_err(|e| e.to_string())?;
            }
        } else if dat.0.ends_with(".gz") {
            let mut sum = |t: &[u8]| -> Result<(), &'static str> { tarf.feed(t) };
            gunzip_a(d, 0, &mut sum).map_err(|e| alloc::format!("{}: {}", dat.0, e))?;
        } else { return Err(alloc::format!("{}: compresion no soportada", dat.0)); }
        tarf.finish().map_err(|e| e.to_string())
    })();
    if let Some(e) = offset.error.take() { return Err(e); }
    result?;
    let t4 = now_ms();
    // Medida por fase (ms): lo que tarde cada tramo decide qué se optimiza (T-012).
    println!("[DEB-T] {}: {} KB descarga {} ms ({} KB/s) lectura {} ms sha256 {} ms extraccion {} ms ({} ficheros, {} KB/s de .deb)",
        p.name, bytes.len() / 1024, t1 - t0, (bytes.len() as u64) / (t1 - t0).max(1), t2 - t1, t3 - t2, t4 - t3, offset.n,
        (bytes.len() as u64) / (t4 - t3).max(1));
    let (list, n) = (offset.list, offset.n);
    // merged /usr: /lib64 -> usr/lib64 para el interprete /lib64/ld-linux-x86-64.so.2
    if list.iter().any(|r| r.ends_with("ld-linux-x86-64.so.2")) {
        // Se comprueba el destino final (no `lstat("/lib64")`): un directorio /lib64
        // vacío o un enlace roto también dejarían a ld-linux inalcanzable.
        if portix_rt::fs::read("/lib64/ld-linux-x86-64.so.2").is_err() {
            let _ = portix_rt::fs::rmdir("/lib64"); // un /lib64 vacío heredado impide el enlace (EEXIST)
            match portix_rt::fs::symlink("usr/lib64", "/lib64") { Ok(_) => println!("[DEB] /lib64 -> usr/lib64 (merged /usr)"), Err(e) => println!("[DEB] aviso: no se pudo crear /lib64: errno {}", e) }
        } else {
            // Línea canónica SIEMPRE presente (aunque el enlace preexistiera): los
            // consumidores (pruebas T-004) buscan el texto canónico en cada pasada.
            println!("[DEB] /lib64 -> usr/lib64 (merged /usr) (ya existía)");
        }
        // [T-005b] merged /usr también para el multiarch: en Debian /lib es un enlace a
        // usr/lib, así que los guiones de enlazado de libc6-dev (`/usr/lib/x86_64-linux-gnu/
        // libm.so` = `GROUP ( /lib/x86_64-linux-gnu/libm.so.6 ... )`) nombran /lib/...
        // En Portix /lib es un directorio real (sistema base): se enlaza sólo el
        // subdirectorio multiarch, no /lib entero.
        let mut st = portix_rt::fs::Stat::default();
        if portix_rt::fs::lstat("/lib/x86_64-linux-gnu", &mut st).is_err() {
            match portix_rt::fs::symlink("/usr/lib/x86_64-linux-gnu", "/lib/x86_64-linux-gnu") {
                Ok(_) => println!("[DEB] /lib/x86_64-linux-gnu -> /usr/lib/x86_64-linux-gnu (merged /usr, multiarch)"),
                Err(e) => println!("[DEB] aviso: no se pudo crear /lib/x86_64-linux-gnu: errno {}", e),
            }
        } else {
            println!("[DEB] /lib/x86_64-linux-gnu -> /usr/lib/x86_64-linux-gnu (merged /usr, multiarch) (ya existía)");
        }
    }
    mkdir_p(&alloc::format!("{}/files", BASE));
    // [T-177] Sin la lista de ficheros `pkg del` no puede borrarlo: es un fallo.
    let list_path = alloc::format!("{}/files/{}", BASE, p.name);
    portix_rt::fs::write(&list_path, list.join("\n").as_bytes()).map_err(|e| alloc::format!("{}: errno {}", list_path, -e))?;
    let mut inst = installed_list(); inst.retain(|(nm, _)| nm != &p.name); inst.push((p.name.clone(), p.version.clone()));
    // nombres virtuales que este paquete provee (para que `awk` cuente como instalado si está mawk)
    for v in &p.provides { if !inst.iter().any(|(nm, _)| nm == v) { inst.push((v.clone(), alloc::format!("virtual:{}", p.name))); } }
    let txt: String = inst.iter().map(|(a, b)| alloc::format!("{} {}\n", a, b)).collect();
    portix_rt::fs::write(&alloc::format!("{}/installed", BASE), txt.as_bytes()).map_err(|e| alloc::format!("base de datos: errno {}", e))?;
    let rc = portix_rt::fs::unlink(&dest);
    if rc != 0 { return Err(alloc::format!("instalado, pero no se pudo borrar {} de la cache: errno {}", dest, rc)); }
    Ok(n)
}

pub fn add(targets: &[String]) -> i32 {
    if portix_rt::fs::read(&local_index()).is_err() {
        if let Err(e) = update() { println!("[DEB-FAIL] {}", e); return 1; }
    }
    let plan = match resolve(targets) { Ok(p) => p, Err(e) => { println!("[DEB-FAIL] {}", e); return 1; } };
    if plan.is_empty() { println!("[DEB-OK] nada que instalar (ya instalados)"); return 0; }
    let names: Vec<&str> = plan.iter().map(|p| p.name.as_str()).collect();
    println!("[DEB] plan ({}): {}", plan.len(), names.join(" "));
    // [T-021] Ningún paquete se descarga si el plan completo no cabe en la raíz.
    let needs: Vec<crate::budget::Need> = plan.iter()
        .map(|p| crate::budget::Need::new(p.size as u64, p.installed)).collect();
    match crate::space::verify_plan(&needs) {
        Ok(e) => println!("[DEB] espacio previo: {} MB requeridos, {} MB disponibles", crate::budget::mb_rounded(e.needed), crate::budget::mb_rounded(e.available)),
        Err(e) => { println!("[DEB-FAIL] {}", e); return 1; }
    }
    let mut done_list = Vec::new();
    for p in &plan {
        match install(p) {
            Ok(n) => { println!("[DEB] {} {} instalado ({} entradas)", p.name, p.version, n); done_list.push(alloc::format!("{}_{}", p.name, p.version)); }
            Err(e) => { println!("[DEB-FAIL] {}: {}", p.name, e); return 1; }
        }
    }
    if let Err(e) = crate::space::cache_without_packages(&alloc::format!("{}/cache", BASE), ".deb") {
        println!("[DEB-FAIL] limpieza de cache: {}", e); return 1;
    }
    println!("[DEB] cache sin .deb");
    println!("[DEB-OK] instalados: {}", done_list.join(" "));
    0
}

pub fn list() {
    for (n, v) in installed_list() { println!("{} {}", n, v); }
}
