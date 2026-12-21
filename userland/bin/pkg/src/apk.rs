//! [T-002] Paquetes `.apk` REALES de Alpine Linux, descargados del espejo
//! oficial por HTTPS, con la cadena de verificación completa de `apk-tools`:
//!
//!   APKINDEX.tar.gz = gzip(firma) ‖ gzip(índice)
//!       firma `.SIGN.RSA.<clave>` = RSA PKCS#1 v1.5 / SHA-1 sobre los bytes
//!       COMPRIMIDOS del segundo miembro, con la clave de /etc/apk/keys/.
//!   paquete.apk     = gzip(firma) ‖ gzip(control) ‖ gzip(datos)
//!       firma sobre el segmento de control comprimido;
//!       identidad `C:Q1<base64(sha1(control))>` debe coincidir con el índice;
//!       `.PKGINFO` del control lleva `datahash = sha256(datos comprimidos)`.
//!
//! Nada se instala si falla cualquiera de los tres eslabones.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::collections::BTreeMap;
use portix_rt::println;

use crate::inflate::{gunzip_member, gunzip_a};
use crate::tar;
use crate::sha1::{sha1, base64, DIGESTINFO_SHA1};

const REPOS_CONF: &str = "/etc/apk/repositories";
const KEYS_DIR: &str = "/etc/apk/keys";
const BASE: &str = "/var/pkg/apk";
const ARCH: &str = "x86_64";

#[derive(Clone)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub checksum: String, // "Q1...."
    pub size: usize,
    /// `I:` del APKINDEX: tamaño instalado en bytes (T-021).
    pub installed: u64,
    pub deps: Vec<String>,
    pub provides: Vec<String>,
    pub repo: String,
}

pub struct Index { pub packages: BTreeMap<String, Package>, pub provides: BTreeMap<String, String> }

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

fn repos() -> Vec<String> {
    match portix_rt::fs::read(REPOS_CONF) {
        Ok(t) => String::from_utf8_lossy(&t).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect(),
        Err(_) => Vec::new(),
    }
}

fn repo_name(url: &str) -> String {
    url.trim_end_matches('/').rsplit('/').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("-")
}

/// Separa los miembros gzip concatenados: devuelve los rangos comprimidos.
fn members(d: &[u8]) -> Result<Vec<(usize, usize, Vec<u8>)>, &'static str> {
    let mut out = Vec::new();
    let mut p = 0;
    while p < d.len() {
        let (data, end) = gunzip_member(d, p)?;
        out.push((p, end, data));
        p = end;
    }
    Ok(out)
}

/// Verifica la firma `.SIGN.RSA.<clave>` (tar del primer miembro) sobre `firmado`.
fn verify_signature(tar_signature: &[u8], signed: &[u8]) -> Result<String, String> {
    let ents = tar::entries(tar_signature).map_err(|e| e.to_string())?;
    let e = ents.iter().find(|e| e.name.starts_with(".SIGN.RSA.")).ok_or("sin entrada .SIGN.RSA.* (paquete sin firmar)")?;
    let key = &e.name[".SIGN.RSA.".len()..];
    if key.contains('/') || key.contains("..") { return Err("nombre de clave sospechoso".into()); }
    let pem = portix_rt::fs::read(&alloc::format!("{}/{}", KEYS_DIR, key)).map_err(|_| alloc::format!("clave '{}' no esta en {} (no confiada)", key, KEYS_DIR))?;
    let pem = core::str::from_utf8(&pem).map_err(|_| "clave PEM ilegible")?;
    let pk = portix_rt::tls13::x509::parse_rsa_public_key_pem(pem).ok_or("clave PEM no es RSA SPKI")?;
    if !pk.verify_pkcs1_digestinfo(&DIGESTINFO_SHA1, &sha1(signed), e.data) {
        return Err(alloc::format!("firma RSA de '{}' NO verifica", key));
    }
    Ok(key.to_string())
}

fn download(url: &str, dest: &str) -> Result<Vec<u8>, String> {
    let rc = crate::download(url, dest);
    if rc != 0 { return Err(alloc::format!("curl rc={} para {}", rc, url)); }
    portix_rt::fs::read(dest).map_err(|e| alloc::format!("no se pudo leer {} (errno {})", dest, e))
}

/// Descarga y verifica el APKINDEX de cada repositorio; guarda el texto
/// verificado en /var/pkg/apk/<repo>.APKINDEX.
pub fn update() -> Result<usize, String> {
    let rs = repos();
    if rs.is_empty() { return Err(alloc::format!("{} vacio o ausente", REPOS_CONF)); }
    mkdir_p(BASE);
    let mut total = 0;
    for r in rs {
        let url = alloc::format!("{}/{}/APKINDEX.tar.gz", r, ARCH);
        let tgz = alloc::format!("{}/{}.tar.gz", BASE, repo_name(&r));
        println!("[APK] descargando {}", url);
        let bytes = download(&url, &tgz)?;
        let ms = members(&bytes).map_err(|e| alloc::format!("{}: {}", url, e))?;
        if ms.len() != 2 { return Err(alloc::format!("{}: se esperaban 2 miembros gzip, hay {}", url, ms.len())); }
        let key = verify_signature(&ms[0].2, &bytes[ms[1].0..ms[1].1])?;
        let ents = tar::entries(&ms[1].2).map_err(|e| e.to_string())?;
        let idx = ents.iter().find(|e| e.name == "APKINDEX").ok_or("sin APKINDEX en el tar")?;
        let n = idx.data.split(|&c| c == b'\n').filter(|l| l.starts_with(b"P:")).count();
        portix_rt::fs::write(&alloc::format!("{}/{}.APKINDEX", BASE, repo_name(&r)), idx.data).map_err(|e| alloc::format!("escritura del indice: errno {}", e))?;
        let _ = portix_rt::fs::unlink(&tgz);
        println!("[APK] indice {}: firma RSA de '{}' verificada sobre {} bytes comprimidos; {} paquetes", repo_name(&r), key, ms[1].1 - ms[1].0, n);
        total += n;
    }
    Ok(total)
}

pub fn load_index() -> Result<Index, String> {
    let mut ind = Index { packages: BTreeMap::new(), provides: BTreeMap::new() };
    for r in repos() {
        let path = alloc::format!("{}/{}.APKINDEX", BASE, repo_name(&r));
        let text = match portix_rt::fs::read(&path) { Ok(t) => t, Err(_) => continue };
        let mut cur: Option<Package> = None;
        for line in text.split(|&c| c == b'\n') {
            if line.is_empty() {
                if let Some(p) = cur.take() { registrar(&mut ind, p); }
                continue;
            }
            if line.len() < 2 || line[1] != b':' { continue; }
            let val = String::from_utf8_lossy(&line[2..]).into_owned();
            let p = cur.get_or_insert_with(|| Package { name: String::new(), version: String::new(), checksum: String::new(), size: 0, installed: 0, deps: Vec::new(), provides: Vec::new(), repo: r.clone() });
            match line[0] {
                b'P' => p.name = val,
                b'V' => p.version = val,
                b'C' => p.checksum = val,
                b'S' => p.size = val.parse().unwrap_or(0),
                b'I' => p.installed = val.parse().unwrap_or(0),
                b'D' => p.deps = val.split_whitespace().map(|s| s.to_string()).collect(),
                b'p' => p.provides = val.split_whitespace().map(|s| s.to_string()).collect(),
                _ => {}
            }
        }
        if let Some(p) = cur.take() { registrar(&mut ind, p); }
    }
    if ind.packages.is_empty() { return Err("no hay indices verificados: ejecute 'pkg update'".into()); }
    Ok(ind)
}

fn registrar(ind: &mut Index, p: Package) {
    if p.name.is_empty() { return; }
    for pr in &p.provides {
        let k = without_version(pr);
        ind.provides.entry(k.to_string()).or_insert_with(|| p.name.clone());
    }
    ind.packages.entry(p.name.clone()).or_insert(p);
}

fn without_version(dep: &str) -> &str {
    let end = dep.find(|c| c == '=' || c == '<' || c == '>' || c == '~').unwrap_or(dep.len());
    &dep[..end]
}

fn installed_list() -> Vec<(String, String)> {
    match portix_rt::fs::read(&alloc::format!("{}/installed", BASE)) {
        Ok(t) => String::from_utf8_lossy(&t).lines().filter_map(|l| { let mut it = l.split_whitespace(); Some((it.next()?.to_string(), it.next()?.to_string())) }).collect(),
        Err(_) => Vec::new(),
    }
}

pub fn is_installed(name: &str) -> bool { installed_list().iter().any(|(n, _)| n == name) }

/// Cierre transitivo de dependencias en orden de instalación (deps primero).
pub fn resolve(ind: &Index, targets: &[String]) -> Result<Vec<String>, String> {
    let mut order: Vec<String> = Vec::new();
    let mut visiting: Vec<String> = Vec::new();
    fn visit(ind: &Index, name: &str, order: &mut Vec<String>, visiting: &mut Vec<String>) -> Result<(), String> {
        if order.iter().any(|n| n == name) || visiting.iter().any(|n| n == name) { return Ok(()); }
        let p = ind.packages.get(name).ok_or_else(|| alloc::format!("'{}' no existe en los indices", name))?;
        visiting.push(name.to_string());
        for d in &p.deps {
            if d.starts_with('!') { continue; } // conflicto: no se instala nada por él
            let base = without_version(d);
            let real = if ind.packages.contains_key(base) { base.to_string() } else if let Some(pr) = ind.provides.get(base) { pr.clone() } else {
                return Err(alloc::format!("dependencia '{}' de '{}' sin proveedor en los indices", d, name));
            };
            if is_installed(&real) { continue; }
            visit(ind, &real, order, visiting)?;
        }
        visiting.pop();
        order.push(name.to_string());
        Ok(())
    }
    for o in targets {
        let real = if ind.packages.contains_key(o) { o.clone() } else if let Some(pr) = ind.provides.get(o.as_str()) { pr.clone() } else { return Err(alloc::format!("'{}' no existe en los indices", o)); };
        if is_installed(&real) { println!("[APK] {} ya instalado", real); continue; }
        visit(ind, &real, &mut order, &mut visiting)?;
    }
    Ok(order)
}

fn pkginfo_field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| { let (k, v) = l.split_once('=')?; if k.trim() == key { Some(v.trim()) } else { None } })
}

/// Descarga, verifica (firma + C:Q1 + datahash) e instala un paquete.
pub fn install(p: &Package) -> Result<usize, String> {
    let file_name = alloc::format!("{}-{}.apk", p.name, p.version);
    let url = alloc::format!("{}/{}/{}", p.repo, ARCH, file_name);
    let cache = alloc::format!("{}/cache", BASE);
    mkdir_p(&cache);
    let dest = alloc::format!("{}/{}", cache, file_name);
    let rc = crate::download_package(&url, &dest);
    if rc != 0 { return Err(alloc::format!("curl rc={} para {}", rc, url)); }
    let bytes = portix_rt::fs::read(&dest).map_err(|e| alloc::format!("no se pudo leer {} (errno {})", dest, e))?;
    if bytes.len() != p.size { return Err(alloc::format!("{}: tamano {} != S:{} del indice", file_name, bytes.len(), p.size)); }
    // Miembros 0 (firma) y 1 (control) son pequenos y se inflan en memoria; el
    // 2 (datos) ocupa el resto del fichero y se procesa en flujo mas abajo.
    let (signature_tar, end0) = gunzip_member(&bytes, 0).map_err(|e| alloc::format!("{}: firma: {}", file_name, e))?;
    let (control_tar, end1) = gunzip_member(&bytes, end0).map_err(|e| alloc::format!("{}: control: {}", file_name, e))?;
    if end1 >= bytes.len() { return Err(alloc::format!("{}: sin segmento de datos", file_name)); }
    let ms: [(usize, usize, Vec<u8>); 2] = [(0, end0, signature_tar), (end0, end1, control_tar)];
    let control = &bytes[ms[1].0..ms[1].1];
    let data = &bytes[end1..];
    let ms2_start = end1;
    // 1) firma RSA sobre el control comprimido
    let key = verify_signature(&ms[0].2, control)?;
    // 2) identidad del indice
    let ident = alloc::format!("Q1{}", base64(&sha1(control)));
    if ident != p.checksum { return Err(alloc::format!("{}: identidad C:{} != indice C:{}", file_name, ident, p.checksum)); }
    // 3) .PKGINFO y datahash
    let ctl = tar::entries(&ms[1].2).map_err(|e| e.to_string())?;
    let info = ctl.iter().find(|e| e.name == ".PKGINFO").ok_or("sin .PKGINFO")?;
    let info = String::from_utf8_lossy(info.data).into_owned();
    let datahash = pkginfo_field(&info, "datahash").ok_or("sin datahash en .PKGINFO")?;
    let real = { let mut h = crate::sha256_state::Sha256::new(); h.update(data); crate::hex32(&h.finish()) }; // sin copiar `data` (tls::sha256 duplicaba el .apk entero)
    if real != datahash { return Err(alloc::format!("{}: datahash {} != {}", file_name, real, datahash)); }
    if pkginfo_field(&info, "pkgname") != Some(p.name.as_str()) { return Err("pkgname de .PKGINFO no coincide".into()); }
    let scripts: Vec<&str> = ctl.iter().filter(|e| e.name.starts_with(".pre-") || e.name.starts_with(".post-") || e.name.starts_with(".trigger")).map(|e| e.name.as_str()).collect();
    println!("[APK] {}: firma RSA '{}' OK, C:{} OK, datahash OK ({} bytes de datos)", file_name, key, ident, data.len());
    if !scripts.is_empty() { println!("[APK] {}: scripts de instalacion NO ejecutados ({:?}); Portix no corre scripts de paquete", p.name, scripts); }
    // 4) desplegar el tar de datos sobre la raiz ext2 EN FLUJO (gzip -> tar ->
    //    fichero), sin inflar el paquete entero en memoria (gcc: 140 MiB).
    let mut offset = Unpack { list: Vec::new(), n: 0, file_name: None, error: None };
    {
        let mut tarf = tar::TarStream::new(&mut offset);
        let mut sum = |t: &[u8]| -> Result<(), &'static str> { tarf.feed(t) };
        gunzip_a(&bytes, ms2_start, &mut sum).map_err(|e| alloc::format!("{}: datos: {}", file_name, e))?;
        tarf.finish().map_err(|e| e.to_string())?;
    }
    if let Some(e) = offset.error.take() { return Err(e); }
    let list = offset.list; let n = offset.n;
    mkdir_p(&alloc::format!("{}/files", BASE));
    // [T-177] Sin la lista de ficheros `pkg del` no puede borrarlo: es un fallo.
    let list_path = alloc::format!("{}/files/{}", BASE, p.name);
    portix_rt::fs::write(&list_path, list.join("\n").as_bytes()).map_err(|e| alloc::format!("{}: errno {}", list_path, -e))?;
    let mut inst = installed_list(); inst.retain(|(nm, _)| nm != &p.name); inst.push((p.name.clone(), p.version.clone()));
    let txt: String = inst.iter().map(|(a, b)| alloc::format!("{} {}\n", a, b)).collect();
    portix_rt::fs::write(&alloc::format!("{}/installed", BASE), txt.as_bytes()).map_err(|e| alloc::format!("base de datos: errno {}", e))?;
    let rc = portix_rt::fs::unlink(&dest);
    if rc != 0 { return Err(alloc::format!("instalado, pero no se pudo borrar {} de la cache: errno {}", dest, rc)); }
    Ok(n)
}

/// [T-003] Manejador del tar en flujo: crea directorios, escribe ficheros por
/// trozos, enlaces simbolicos y duros; guarda el error detallado.
pub struct Unpack { pub list: Vec<String>, pub n: usize, file_name: Option<(portix_rt::File, String, u32)>, pub error: Option<String> }

impl Unpack { pub fn new() -> Self { Unpack { list: Vec::new(), n: 0, file_name: None, error: None } } }

fn path_of(name: &str) -> Option<String> {
    let name = name.trim_start_matches("./").trim_end_matches('/');
    if name.is_empty() || name.starts_with('.') { return None; }
    Some(alloc::format!("/{}", name))
}

/// [b187] Identidad de Portix frente a los paquetes de otra distro: un fichero de
/// configuración que YA existe bajo /etc (os-release, passwd, profile, hostname,
/// issue...) se conserva, como hace dpkg con un conffile modificado localmente.
/// base-files de Debian traía `/etc/os-release -> ../usr/lib/os-release` y
/// convertía a Portix en "Debian GNU/Linux 13" ante `cat /etc/os-release`.
fn keep_local(path: &str) -> bool {
    let protected = path.starts_with("/etc/") || path == "/usr/lib/os-release";
    if !protected { return false; }
    let mut st = portix_rt::fs::Stat::default();
    if portix_rt::fs::lstat(path, &mut st).is_err() { return false; }
    if (st.st_mode & 0o170000) == 0o040000 { return false; } // los directorios se reutilizan
    println!("[PKG] {} conservado: configuracion local de Portix (el paquete no la sustituye)", path);
    true
}

impl tar::Handler for Unpack {
    fn entry(&mut self, c: &tar::Header) -> Result<bool, &'static str> {
        let path = match path_of(&c.name) { Some(r) => r, None => return Ok(false) };
        if let Some(pos) = path.rfind('/') { if pos > 0 { mkdir_p(&path[..pos]); } }
        if matches!(c.kind, b'0' | 0 | b'7' | b'2' | b'1') && keep_local(&path) {
            return Ok(false); // `false`: el flujo tar descarta los datos de la entrada
        }
        match c.kind {
            b'5' => { mkdir_p(&path); Ok(false) }
            b'0' | 0 | b'7' => {
                let _ = portix_rt::fs::unlink(&path);
                match portix_rt::File::open(&path, portix_rt::O_WRONLY | portix_rt::O_CREAT | portix_rt::O_TRUNC) {
                    Ok(f) => { self.file_name = Some((f, path, c.mode & 0o7777)); Ok(true) }
                    Err(e) => { self.error = Some(alloc::format!("creando {}: errno {}", path, e)); Err("no se pudo crear el fichero") }
                }
            }
            b'2' => {
                // [T-004] Como dpkg: un enlace NUNCA sustituye a un directorio existente
                // (base-files trae ./bin -> usr/bin, ./lib -> usr/lib, ./sbin, ./lib64:
                // en Portix /bin y /lib son directorios reales con el sistema base).
                let mut st = portix_rt::fs::Stat::default();
                if portix_rt::fs::lstat(&path, &mut st).is_ok() && (st.st_mode & 0o170000) == 0o040000 {
                    println!("[APK] {} -> {} omitido: {} es un directorio real (como hace dpkg)", path, c.link, path);
                    return Ok(false);
                }
                let _ = portix_rt::fs::unlink(&path);
                if let Err(e) = portix_rt::fs::symlink(&c.link, &path) { self.error = Some(alloc::format!("symlink {} -> {}: errno {}", path, c.link, e)); return Err("symlink fallo"); }
                self.list.push(path); self.n += 1; Ok(false)
            }
            b'1' => {
                let source = alloc::format!("/{}", c.link.trim_start_matches("./"));
                let _ = portix_rt::fs::unlink(&path);
                if let Err(e) = portix_rt::fs::link(&source, &path) { self.error = Some(alloc::format!("link {} -> {}: errno {}", path, source, e)); return Err("link fallo"); }
                self.list.push(path); self.n += 1; Ok(false)
            }
            _ => { println!("[APK] {}: entrada de tipo '{}' ignorada", path, c.kind as char); Ok(false) }
        }
    }
    fn data(&mut self, mut d: &[u8]) -> Result<(), &'static str> {
        if let Some((f, path, _)) = &self.file_name {
            while !d.is_empty() {
                match f.write(d) {
                    Ok(0) => { self.error = Some(alloc::format!("escribiendo {}: escritura de 0 bytes", path)); return Err("escritura corta"); }
                    Ok(n) => d = &d[n..],
                    Err(e) => { self.error = Some(alloc::format!("escribiendo {}: errno {}", path, e)); return Err("escritura fallo"); }
                }
            }
        }
        Ok(())
    }
    fn end_entry(&mut self, _c: &tar::Header) -> Result<(), &'static str> {
        if let Some((f, path, mode)) = self.file_name.take() {
            drop(f);
            let _ = portix_rt::fs::chmod(&path, mode);
            self.list.push(path); self.n += 1;
        }
        Ok(())
    }
}

pub fn add(targets: &[String]) -> i32 {
    let ind = match load_index() {
        Ok(i) => i,
        Err(_) => {
            if let Err(e) = update() { println!("[APK-FAIL] {}", e); return 1; }
            match load_index() { Ok(i) => i, Err(e) => { println!("[APK-FAIL] {}", e); return 1; } }
        }
    };
    let order = match resolve(&ind, targets) { Ok(o) => o, Err(e) => { println!("[APK-FAIL] {}", e); return 1; } };
    if order.is_empty() { println!("[APK-OK] nada que instalar"); return 0; }
    println!("[APK] plan ({}): {}", order.len(), order.join(" "));
    // [T-021] La comprobación cubre todo el plan antes de la primera descarga.
    let needs: Vec<crate::budget::Need> = order.iter().map(|name| {
        let p = &ind.packages[name];
        crate::budget::Need::new(p.size as u64, p.installed)
    }).collect();
    match crate::space::verify_plan(&needs) {
        Ok(e) => println!("[APK] espacio previo: {} MB requeridos, {} MB disponibles", crate::budget::mb_rounded(e.needed), crate::budget::mb_rounded(e.available)),
        Err(e) => { println!("[APK-FAIL] {}", e); return 1; }
    }
    let mut summary: Vec<String> = Vec::new();
    for name in &order {
        let p = &ind.packages[name];
        match install(p) {
            Ok(n) => { println!("[APK] {}-{} instalado ({} entradas)", p.name, p.version, n); summary.push(alloc::format!("{}-{}", p.name, p.version)); }
            Err(e) => { println!("[APK-FAIL] {}: {}", name, e); return 1; }
        }
    }
    if let Err(e) = crate::space::cache_without_packages(&alloc::format!("{}/cache", BASE), ".apk") {
        println!("[APK-FAIL] limpieza de cache: {}", e); return 1;
    }
    println!("[APK] cache sin .apk");
    println!("[APK-OK] instalados: {}", summary.join(" "));
    0
}

/// [T-177] Si no puede reescribir la base de datos o borrar la lista de
/// ficheros, lo dice con [APK-FAIL] y rc 1 (antes ignoraba los dos errores y
/// daba [APK-OK]). La lista se borra la ultima: si la base de datos falla,
/// sigue ahi y `pkg del` puede repetirse.
pub fn remove(name: &str) -> i32 {
    let list_path = alloc::format!("{}/files/{}", BASE, name);
    let list = match portix_rt::fs::read(&list_path) { Ok(t) => t, Err(_) => { println!("[APK-FAIL] '{}' no esta instalado", name); return 1; } };
    let mut n = 0;
    for l in String::from_utf8_lossy(&list).lines().rev() { if portix_rt::fs::unlink(l) == 0 { n += 1; } }
    let inst: Vec<(String, String)> = installed_list().into_iter().filter(|(nm, _)| nm != name).collect();
    let txt: String = inst.iter().map(|(a, b)| alloc::format!("{} {}\n", a, b)).collect();
    let database = alloc::format!("{}/installed", BASE);
    if let Err(e) = portix_rt::fs::write(&database, txt.as_bytes()) {
        println!("[APK-FAIL] {}: {} ficheros borrados, pero no se pudo reescribir {}: errno {}", name, n, database, -e);
        return 1;
    }
    let rc = portix_rt::fs::unlink(&list_path);
    if rc != 0 {
        println!("[APK-FAIL] {}: no se pudo borrar {}: errno {}", name, list_path, -rc);
        return 1;
    }
    println!("[APK-OK] {} eliminado ({} ficheros)", name, n);
    0
}

pub fn list() {
    for (n, v) in installed_list() { println!("{} {}", n, v); }
}
