"""Las particiones FAT de datos y de arranque: su contenido y su creación.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import math, os, shutil
from .config import (BOOTBIN, BOOT_PART_IMG, BOOT_PART_MB, BUILD, DATA_PART_IMG, DATA_PART_MB, EFIBIN,
                     EXT2_STAGING, KERNELBIN, ROOT, STAGE2BIN)
from .common import log
from .reproducible import (_config_openssl, _fat_fecha_fija, _fechas_x509, _ruta_openssl, _source_date_epoch,
                           _volumen_id_estable)
from .fat import _check_contiguous_in_fat, _check_pyfatfs, _fat_copy, _fat_mkdir
from .pki import _clave_fija, _d_de_semilla, _refirmar_certificado_pem
from .userland import _compile_rust_modules, _compile_userland_rust


def _build_data_part(ks):
    """
    Crea una particion FAT32 con directorios /bin/, /etc/, /home/, /tmp/
    y copia hello.elf como /bin/sh y /bin/hello.
    Si el cross-compiler esta disponible, compila ejemplos C en su lugar.
    Retorna el numero de sectores de la particion.
    """
    PyFat, PyFatFS = _check_pyfatfs()
    _restaurar_fecha = _fat_fecha_fija()  # [T-010] fecha FAT constante
    part_size = DATA_PART_MB * 1024 * 1024
    with open(DATA_PART_IMG, "wb") as f:
        f.truncate(part_size)
    fat = PyFat()
    fat.mkfs(str(DATA_PART_IMG), fat_type=PyFat.FAT_TYPE_FAT32,
             size=part_size, label="PORTIX_DATA", volume_id=_volumen_id_estable("PORTIX_DATA"))
    fat.close()

    fs = PyFatFS(str(DATA_PART_IMG), encoding="utf-8")
    try:
        for d in ["/bin", "/etc", "/etc/ssl", "/etc/ssl/certs", "/etc/ssl/private", "/etc/apk", "/etc/apk/keys", "/etc/pkg", "/etc/pkg/deb-keys", "/home", "/home/user", "/tmp", "/usr", "/usr/src", "/usr/lib", "/usr/share", "/var", "/var/pkg", "/var/pkg/apk", "/var/www", "/var/www/html", "/lib", "/lib/modules", "/dev", "/dev/shm", "/dev/pts", "/mnt", "/media"]:
            if not fs.isdir(d):
                fs.makedir(d, recreate=True)
                log(f"  FAT mkdir {d}")

        # [FRENTE B-2] PKI REAL. Antes aquí había PEM de relleno (base64 con
        # texto "portixOS...Key" que no era ningún certificado). Ahora:
        #  - raíces públicas reales (ISRG, Amazon, DigiCert, GTS) vendidas en
        #    userland/etc/ssl/roots/;
        #  - una CA propia "Portix Repo CA" generada con openssl en cada build
        #    (RSA 2048) que firma el certificado del repositorio de pruebas
        #    (SAN: repo.portix.local, 10.0.2.2) usado por el servidor HTTPS
        #    de los runners en :8443. El cliente TLS 1.3 de portix-rt valida
        #    la cadena contra este almacén.
        import subprocess as _sp
        tls_dir = ROOT / "build" / "packages" / "tls"
        tls_dir.mkdir(parents=True, exist_ok=True)
        ca_key, ca_crt = tls_dir / "ca.key", tls_dir / "ca.crt"
        srv_key, srv_crt = tls_dir / "server.key", tls_dir / "server.crt"
        SAN_ACTUAL = "subjectAltName=DNS:repo.portix.local,DNS:localhost,IP:10.0.2.2,IP:127.0.0.1,IP:::1,IP:fec0::2\nbasicConstraints=CA:FALSE\n"
        ext = tls_dir / "san.cnf"
        if ext.exists() and ext.read_text() != SAN_ACTUAL:
            # Si cambia el SAN se regenera TODO el almacén (CAs, servidores y cliente) para que
            # ninguna hoja quede firmada por una CA anterior.
            for f in ("ca.crt", "ca.key", "server.crt", "server.key", "ec-ca.crt", "ec-ca.key", "ec-server.crt", "ec-server.key", "client.crt", "client.key", "client.cnf"): (tls_dir / f).unlink(missing_ok=True)
            ext.unlink()
        if not (ca_crt.exists() and srv_crt.exists()):
            ext = tls_dir / "san.cnf"
            ext.write_text("subjectAltName=DNS:repo.portix.local,DNS:localhost,IP:10.0.2.2,IP:127.0.0.1,IP:::1,IP:fec0::2\nbasicConstraints=CA:FALSE\n")
            # [T-010] clave derivada de semilla fija y serial fijo: sin esto la CA
            # cambiaba en cada construccion (clave nueva y serial aleatorio).
            _clave_fija(ca_key, "ca-rsa")
            _clave_fija(srv_key, "srv-rsa")
            _nb, _na = _fechas_x509(_source_date_epoch(), 3650)
            cmds = [
                [_ruta_openssl(), "req", "-x509", "-new", "-key", str(ca_key), "-nodes", "-sha256",
                 "-set_serial", "0x1001", "-not_before", _nb, "-not_after", _na,
                 "-subj", "/CN=Portix Repo CA/O=Portix OS", "-out", str(ca_crt),
                 "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=keyCertSign,cRLSign"],
                [_ruta_openssl(), "req", "-new", "-key", str(srv_key), "-nodes",
                 "-subj", "/CN=repo.portix.local/O=Portix OS", "-out", str(tls_dir / "server.csr")],
                ["openssl", "x509", "-req", "-sha256", "-not_before", _nb, "-not_after", _na, "-in", str(tls_dir / "server.csr"),
                 "-CA", str(ca_crt), "-CAkey", str(ca_key), "-set_serial", "0x1337", "-out", str(srv_crt), "-extfile", str(ext)],
            ]
            for c in cmds:
                r = _sp.run(c, capture_output=True, text=True)
                if r.returncode != 0:
                    raise SystemExit(f"[PKI] openssl fallo: {' '.join(c[:3])}\n{r.stderr}")
            log("    [PKI] CA 'Portix Repo CA' y certificado 'repo.portix.local' generados (RSA 2048, SHA-256)")
        # [CIERRE B-3] PKI ECDSA: CA 'Portix EC CA' (P-256) -> hoja P-256 con SAN.
        # La sirven los runners en :8445; ejercita ecdsa_secp256r1_sha256 en
        # CertificateVerify Y en la validacion X.509 de la cadena.
        ec_ca_key, ec_ca_crt = tls_dir / "ec-ca.key", tls_dir / "ec-ca.crt"
        ec_key, ec_crt = tls_dir / "ec-server.key", tls_dir / "ec-server.crt"
        if not (ec_ca_crt.exists() and ec_crt.exists()):
            _clave_fija(ec_ca_key, "ca-ec", curva=True)     # [T-010] no aleatorias
            _clave_fija(ec_key, "srv-ec", curva=True)
            ext = tls_dir / "san.cnf"
            if not ext.exists():
                ext.write_text("subjectAltName=DNS:repo.portix.local,DNS:localhost,IP:10.0.2.2,IP:127.0.0.1,IP:::1,IP:fec0::2\nbasicConstraints=CA:FALSE\n")
            cmds = [
                [_ruta_openssl(), "req", "-x509", "-new", "-key", str(ec_ca_key), "-sha256",
                 "-config", str(_config_openssl()), "-set_serial", "0x1002",
                 "-not_before", _nb, "-not_after", _na,
                 "-subj", "/CN=Portix EC CA/O=Portix OS", "-out", str(ec_ca_crt),
                 # [T-010] sin estas extensiones la CA no es CA y el cliente TLS del
                 # host rechaza la cadena ("invalid CA certificate").
                 "-addext", "basicConstraints=critical,CA:TRUE",
                 "-addext", "keyUsage=keyCertSign,cRLSign"],
                ["openssl", "req", "-new", "-key", str(ec_key), "-subj", "/CN=ec.portix.local/O=Portix OS",
                 "-out", str(tls_dir / "ec-server.csr")],
                ["openssl", "x509", "-req", "-sha256", "-not_before", _nb, "-not_after", _na, "-in", str(tls_dir / "ec-server.csr"),
                 "-CA", str(ec_ca_crt), "-CAkey", str(ec_ca_key), "-set_serial", "0x1337", "-out", str(ec_crt), "-extfile", str(ext)],
            ]
            for c in cmds:
                r = _sp.run(c, capture_output=True, text=True)
                if r.returncode != 0:
                    raise SystemExit(f"[PKI] openssl fallo: {' '.join(c[:3])}\n{r.stderr}")
            log("    [PKI] CA 'Portix EC CA' y certificado 'ec.portix.local' generados (ECDSA P-256, SHA-256)")
        # [mTLS] certificado de CLIENTE firmado por 'Portix EC CA'
        cl_key, cl_crt = tls_dir / "client.key", tls_dir / "client.crt"
        if not cl_crt.exists():
            _clave_fija(cl_key, "cl-ec", curva=True)
            cl_ext = tls_dir / "client.cnf"
            cl_ext.write_text("extendedKeyUsage=clientAuth\nbasicConstraints=CA:FALSE\n")
            cmds = [
                ["openssl", "req", "-new", "-key", str(cl_key), "-subj", "/CN=portix-client/O=Portix OS", "-out", str(tls_dir / "client.csr")],
                ["openssl", "x509", "-req", "-sha256", "-not_before", _nb, "-not_after", _na, "-in", str(tls_dir / "client.csr"),
                 "-CA", str(ec_ca_crt), "-CAkey", str(ec_ca_key), "-set_serial", "0x1337", "-out", str(cl_crt), "-extfile", str(cl_ext)],
            ]
            for c in cmds:
                r = _sp.run(c, capture_output=True, text=True)
                if r.returncode != 0:
                    raise SystemExit(f"[PKI] openssl fallo: {' '.join(c[:3])}\n{r.stderr}")
            log("    [PKI] certificado de cliente 'portix-client' (mTLS) generado y firmado por 'Portix EC CA'")
        # [HTTPD-TLS] identidad de SERVIDOR Ed25519 (hoja con SAN) firmada por 'Portix EC CA'
        ed_key, ed_crt = tls_dir / "ed-server.key", tls_dir / "ed-server.crt"
        if not ed_crt.exists():
            _clave_fija(ed_key, "ed25519-server")           # [T-010] nombre = tipo de clave
            cmds = [
                ["openssl", "req", "-new", "-key", str(ed_key), "-subj", "/CN=ed.portix.local/O=Portix OS", "-out", str(tls_dir / "ed-server.csr")],
                [_ruta_openssl(), "x509", "-req", "-sha256", "-not_before", _nb, "-not_after", _na,
                 "-in", str(tls_dir / "ed-server.csr"),
                 "-CA", str(ec_ca_crt), "-CAkey", str(ec_ca_key), "-set_serial", "0x1337", "-out", str(ed_crt), "-extfile", str(tls_dir / "san.cnf")],
            ]
            for cmd in cmds:
                r = _sp.run(cmd, capture_output=True, text=True)
                if r.returncode != 0:
                    raise SystemExit(f"[PKI] openssl fallo: {' '.join(cmd[:3])}\n{r.stderr}")
            log("    [PKI] certificado de servidor 'ed.portix.local' (Ed25519) generado y firmado por 'Portix EC CA'")
        # [mTLS] identidades de cliente RSA 2048 y Ed25519, firmadas por la misma 'Portix EC CA'
        extra_ids = []
        for nombre in ("client-rsa", "client-ed25519"):
            k, c = tls_dir / f"{nombre}.key", tls_dir / f"{nombre}.crt"
            if not c.exists():
                _clave_fija(k, nombre, curva=False)  # [T-010] RSA o Ed25519 segun la semilla
                cl_ext = tls_dir / "client.cnf"
                if not cl_ext.exists(): cl_ext.write_text("extendedKeyUsage=clientAuth\nbasicConstraints=CA:FALSE\n")
                cmds = [
                    ["openssl", "req", "-new", "-key", str(k), "-subj", f"/CN=portix-{nombre}/O=Portix OS", "-out", str(tls_dir / f"{nombre}.csr")],
                    ["openssl", "x509", "-req", "-sha256", "-not_before", _nb, "-not_after", _na, "-in", str(tls_dir / f"{nombre}.csr"),
                     "-CA", str(ec_ca_crt), "-CAkey", str(ec_ca_key), "-set_serial", "0x1337", "-out", str(c), "-extfile", str(cl_ext)],
                ]
                for cmd in cmds:
                    r = _sp.run(cmd, capture_output=True, text=True)
                    if r.returncode != 0:
                        raise SystemExit(f"[PKI] openssl fallo: {' '.join(cmd[:3])}\n{r.stderr}")
                log(f"    [PKI] certificado de cliente '{nombre}' (mTLS) generado y firmado por 'Portix EC CA'")
            extra_ids.append((nombre, k, c))
        # [T-010] `openssl x509 -req` firma ECDSA con nonce aleatorio: la firma (y su
        # longitud) cambia en cada construccion. Se recalcula con RFC 6979 conservando
        # el TBS que redacto openssl. Solo la CA EC y sus hojas son ECDSA; los
        # certificados Ed25519 y RSA ya son deterministas por construccion.
        _refirmar_certificado_pem(ec_ca_crt, _d_de_semilla("ca-ec"))
        # Las hojas las firma la CLAVE DE LA CA (no la suya): con la clave de la hoja
        # el certificado seria ilegible para la cadena (openssl: signature failure).
        for _crt in (ec_crt, cl_crt, ed_crt,
                     tls_dir / "client-rsa.crt", tls_dir / "client-ed25519.crt"):
            if _crt.exists():
                _refirmar_certificado_pem(_crt, _d_de_semilla("ca-ec"))
        roots_dir = ROOT / "userland" / "etc" / "ssl" / "roots"
        ca_certs_pem = b""
        for pem in sorted(roots_dir.glob("*.pem")):
            ca_certs_pem += pem.read_bytes().strip() + b"\n"
        ca_certs_pem += ca_crt.read_bytes()
        ca_certs_pem += ec_ca_crt.read_bytes()
        with fs.openbin("/etc/ssl/certs/ca-certificates.crt", "w") as f: f.write(ca_certs_pem)
        log(f"  FAT create /etc/ssl/certs/ca-certificates.crt ({len(list(roots_dir.glob('*.pem')))} raices publicas + Portix Repo CA + Portix EC CA)")
        # [T-002] Claves publicas de firma de Alpine Linux (de alpine-keys) y
        # lista de repositorios: `pkg add` verifica APKINDEX y cada .apk con
        # RSA PKCS#1 v1.5 + SHA-1 contra estas claves antes de instalar nada.
        apk_dir = ROOT / "userland" / "etc" / "apk"
        n_keys = 0
        for k in sorted((apk_dir / "keys").glob("*.rsa.pub")):
            with fs.openbin(f"/etc/apk/keys/{k.name}", "w") as f: f.write(k.read_bytes())
            n_keys += 1
        with fs.openbin("/etc/apk/repositories", "w") as f: f.write((apk_dir / "repositories").read_bytes())
        # [T-004] Claves OpenPGP del archivo de Debian: `pkg deb-update` verifica la firma
        # en claro de InRelease con ellas y ancla Packages.gz (SHA-256) al InRelease firmado.
        deb_keys = ROOT / "userland" / "etc" / "deb-keys"
        n_deb = 0
        for k in sorted(deb_keys.glob("*.asc")):
            with fs.openbin(f"/etc/pkg/deb-keys/{k.name}", "w") as f: f.write(k.read_bytes())
            n_deb += 1
        log(f"  FAT create {n_deb} clave(s) OpenPGP de Debian en /etc/pkg/deb-keys")
        log(f"  FAT create /etc/apk/repositories + {n_keys} clave(s) de firma Alpine en /etc/apk/keys")
        with fs.openbin("/etc/ssl/certs/server.crt", "w") as f: f.write(srv_crt.read_bytes())
        with fs.openbin("/etc/ssl/private/server.key", "w") as f: f.write(srv_key.read_bytes())
        # [HTTPD-TLS] cadena EC (hoja + 'Portix EC CA') y clave P-256 para el servidor HTTPS de Portix
        with fs.openbin("/etc/ssl/certs/ec-server.crt", "w") as f: f.write(ec_crt.read_bytes() + ec_ca_crt.read_bytes())
        with fs.openbin("/etc/ssl/private/ec-server.key", "w") as f: f.write(ec_key.read_bytes())
        log("  FAT create /etc/ssl/certs/ec-server.crt (cadena EC) + /etc/ssl/private/ec-server.key (P-256)")
        with fs.openbin("/etc/ssl/certs/ed-server.crt", "w") as f: f.write(ed_crt.read_bytes() + ec_ca_crt.read_bytes())
        with fs.openbin("/etc/ssl/private/ed-server.key", "w") as f: f.write(ed_key.read_bytes())
        log("  FAT create /etc/ssl/certs/ed-server.crt (cadena Ed25519 + EC CA) + /etc/ssl/private/ed-server.key")
        with fs.openbin("/etc/ssl/certs/client.crt", "w") as f: f.write(cl_crt.read_bytes())
        with fs.openbin("/etc/ssl/private/client.key", "w") as f: f.write(cl_key.read_bytes())
        log("  FAT create /etc/ssl/certs/client.crt + /etc/ssl/private/client.key (identidad mTLS 'portix-client')")
        for nombre, k, c in extra_ids:
            with fs.openbin(f"/etc/ssl/certs/{nombre}.crt", "w") as f: f.write(c.read_bytes())
            with fs.openbin(f"/etc/ssl/private/{nombre}.key", "w") as f: f.write(k.read_bytes())
            log(f"  FAT create /etc/ssl/certs/{nombre}.crt + /etc/ssl/private/{nombre}.key (identidad mTLS)")
        log("  FAT create /etc/ssl/certs/server.crt + /etc/ssl/private/server.key (reales)")

        # Identidad de maquina + bus IBus: SDL2 (backends wayland) lee
        # /etc/machine-id y el fichero de direccion de IBus al iniciar el
        # input method; sin ellos, el camino de fopen fallido de
        # IBus_ReadAddressFromFile terminaba en un #PF sobre un FILE* nulo.
        machine_id = b"f3b2c1a09e8d7c6b5a49382716f5e4d3\n"
        with fs.openbin("/etc/machine-id", "w") as f: f.write(machine_id)
        fs.makedirs("/var/lib/dbus", recreate=True)
        with fs.openbin("/var/lib/dbus/machine-id", "w") as f: f.write(machine_id)
        with fs.openbin("/etc/ibus-bus", "w") as f:
            f.write(b"IBUS_ADDRESS=unix:abstract=/tmp/ibus-null\n")
        log("  FAT create /etc/machine-id + /var/lib/dbus/machine-id + /etc/ibus-bus")

        # Página web por defecto del Servidor HTTP (/var/www/html/index.html)
        web_index = '''<!DOCTYPE html>
<html lang="es">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>Portix OS Web Server</title>
  <style>
    body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; background: #0f172a; color: #f8fafc; margin: 0; padding: 40px; }
    .card { background: #1e293b; border-radius: 12px; padding: 24px; max-width: 800px; margin: 0 auto; box-shadow: 0 4px 6px -1px rgba(0,0,0,0.5); border: 1px solid #334155; }
    h1 { color: #38bdf8; margin-top: 0; display: flex; align-items: center; gap: 12px; }
    .badge { background: #0284c7; color: white; padding: 4px 10px; border-radius: 9999px; font-size: 14px; }
    pre { background: #090d16; padding: 16px; border-radius: 8px; overflow-x: auto; color: #4ade80; font-family: monospace; }
    .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 16px; margin-top: 20px; }
    .stat { background: #090d16; padding: 14px; border-radius: 8px; border-left: 4px solid #38bdf8; }
    .stat-label { font-size: 12px; color: #94a3b8; text-transform: uppercase; }
    .stat-val { font-size: 18px; font-weight: bold; margin-top: 4px; }
  </style>
</head>
<body>
  <div class="card">
    <h1><span>Portix OS</span> <span class="badge">httpd v2.2.0-alpha.19</span></h1>
    <p>Servidor web concurrente HTTP/1.1 ejecutandose en Ring 3 en arquitectura x86_64 pura en Rust.</p>
    <div class="grid">
      <div class="stat"><div class="stat-label">Nucleo</div><div class="stat-val">Rust no_std</div></div>
      <div class="stat"><div class="stat-label">Multiproceso</div><div class="stat-val">SMP 4 Cores</div></div>
      <div class="stat"><div class="stat-label">Seguridad</div><div class="stat-val">TLS 1.3 / X.509</div></div>
      <div class="stat"><div class="stat-label">Estado</div><div class="stat-val">Activo 100%</div></div>
    </div>
    <h3>Telemetria en Vivo (/api/status)</h3>
    <pre>{"status": "online", "server": "Portix httpd", "protocol": "HTTP/1.1", "concurrency": "epoll/poll"}</pre>
  </div>
</body>
</html>
'''.encode('utf-8')
        with fs.openbin("/var/www/html/index.html", "w") as f: f.write(web_index)
        log("  FAT create /var/www/html/index.html")

        # Archivos fuente de prueba para el compilador nativo (C, Rust y Python)
        demo_c = b'#include <stdio.h>\nint main() {\n    printf("Portix OS: C compiling verified!\\n");\n    return 0;\n}\n'
        with fs.openbin("/usr/src/demo.c", "w") as f: f.write(demo_c)
        log("  FAT create /usr/src/demo.c")

        # [CICLO 42] Programa de prueba real para el compilador PCC (portix-cc)
        test_pcc = (ROOT / "scripts" / "guest_tests" / "test_pcc.c").read_bytes()
        with fs.openbin("/usr/src/test_pcc.c", "w") as f: f.write(test_pcc)
        log("  FAT create /usr/src/test_pcc.c")
        test_pcc2 = (ROOT / "scripts" / "guest_tests" / "test_pcc2.c").read_bytes()
        with fs.openbin("/usr/src/test_pcc2.c", "w") as f: f.write(test_pcc2)
        log("  FAT create /usr/src/test_pcc2.c")
        test_pcc3 = (ROOT / "scripts" / "guest_tests" / "test_pcc3.c").read_bytes()
        with fs.openbin("/usr/src/test_pcc3.c", "w") as f: f.write(test_pcc3)
        log("  FAT create /usr/src/test_pcc3.c")
        with fs.openbin("/usr/src/test_t1.sh", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_t1.sh").read_bytes())
        log("  FAT create /usr/src/test_t1.sh")
        with fs.openbin("/usr/src/test_t1b.sh", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_t1b.sh").read_bytes())
        log("  FAT create /usr/src/test_t1b.sh")
        with fs.openbin("/usr/src/test_t001.sh", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_t001.sh").read_bytes())
        log("  FAT create /usr/src/test_t001.sh")
        # [T-015] El paso FIFO de T-001 repetido, para cazar el cuelgue de `wait`.
        with fs.openbin("/usr/src/test_t015.sh", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_t015.sh").read_bytes())
        log("  FAT create /usr/src/test_t015.sh")
        with fs.openbin("/usr/src/test_t013.sh", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_t013.sh").read_bytes())
        log("  FAT create /usr/src/test_t013.sh")
        with fs.openbin("/usr/src/test_t002.sh", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_t002.sh").read_bytes())
        log("  FAT create /usr/src/test_t002.sh")
        with fs.openbin("/usr/src/test_t003.sh", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_t003.sh").read_bytes())
        log("  FAT create /usr/src/test_t003.sh")
        with fs.openbin("/usr/src/test_t004.sh", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_t004.sh").read_bytes())
        log("  FAT create /usr/src/test_t004.sh")
        with fs.openbin("/usr/src/test_t004b.sh", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_t004b.sh").read_bytes())
        log("  FAT create /usr/src/test_t004b.sh")
        with fs.openbin("/usr/src/test_t004c.sh", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_t004c.sh").read_bytes())
        log("  FAT create /usr/src/test_t004c.sh")
        fs.makedirs("/usr/src/linux-gui", recreate=True)
        for _gui_name in ("portix_wayland_cairo.c", "portix_gtk4_studio.c", "Makefile", "build.sh",
                          "build_ecosystem.sh", "portix_egl_studio.c"):
            _gui_src = ROOT / "userland" / "linux-gui" / _gui_name
            if _gui_src.is_file():
                with fs.openbin(f"/usr/src/linux-gui/{_gui_name}", "w") as f:
                    f.write(_gui_src.read_bytes())
                log(f"  FAT create /usr/src/linux-gui/{_gui_name}")
        # [HITO2] Fuentes del ecosistema: Qt6/CMake y SDL2/Meson en subdirectorios.
        for _eco_dir, _eco_files in (
            ("cmake-qt6", ("CMakeLists.txt", "main.cpp", "studio_window.h", "studio_window.cpp", "portix-toolchain.cmake")),
            ("meson-sdl2", ("meson.build", "portix_sdl2_studio.c")),
        ):
            fs.makedirs(f"/usr/src/linux-gui/{_eco_dir}", recreate=True)
            for _eco_name in _eco_files:
                _eco_src = ROOT / "userland" / "linux-gui" / _eco_dir / _eco_name
                if _eco_src.is_file():
                    with fs.openbin(f"/usr/src/linux-gui/{_eco_dir}/{_eco_name}", "w") as f:
                        f.write(_eco_src.read_bytes())
                    log(f"  FAT create /usr/src/linux-gui/{_eco_dir}/{_eco_name}")
        with fs.openbin("/usr/src/test_tcc.c", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "test_tcc.c").read_bytes())
        log("  FAT create /usr/src/test_tcc.c")
        with fs.openbin("/usr/src/Makefile", "w") as f: f.write((ROOT / "scripts" / "guest_tests" / "pcc_Makefile").read_bytes())
        log("  FAT create /usr/src/Makefile")
        with fs.openbin("/usr/src/error_pcc.c", "w") as f: f.write(b"int main() {\n    int x = y + 1;\n    return x;\n}\n")
        log("  FAT create /usr/src/error_pcc.c")

        # (el Makefile de /usr/src viene de scripts/guest_tests/pcc_Makefile: make real + gcc -> portix-cc)

        demo_rs = b'fn main() {\n    println!("Portix OS: Rust compiling verified!");\n}\n'
        with fs.openbin("/usr/src/demo.rs", "w") as f: f.write(demo_rs)
        log("  FAT create /usr/src/demo.rs")

        demo_py = b'''# Demo de Python 3 estandar en Portix OS
import math
print("Portix OS: Python 3 estandar ejecutado con exito!")
a = 42
b = 58
print("Calculo en Python:", a, "+", b, "=", a + b)
print("Raiz cuadrada de 144:", math.sqrt(144))
print("Factorial de 6:", math.factorial(6))
'''
        with fs.openbin("/usr/src/demo.py", "w") as f: f.write(demo_py)
        log("  FAT create /usr/src/demo.py")

        calc_py = b'''# Calculadora de usuario en Python 3
import math
print("=== Calculadora en Python 3 (std) ===")
print("  Operacion 1: 42 + 58 =", 42 + 58)
print("  Operacion 2: 12 * 12 =", 12 * 12)
print("  Operacion 3: 2 ** 10 =", 2 ** 10)
print("  Operacion 4: sqrt(144) =", math.sqrt(144))
print("  Operacion 5: fact(6) =", math.factorial(6))
print("  Operacion 6: (15 * 4) + (100 // 2) =", (15 * 4) + (100 // 2))
print("Calculadora Python ejecutada exitosamente.")
'''
        with fs.openbin("/home/user/calculadora.py", "w") as f: f.write(calc_py)
        log("  FAT create /home/user/calculadora.py")

        # Archivo de audio WAV sintético (RIFF WAVE PCM 44.1kHz 16-bit estéreo)
        wav_header = bytearray(44)
        wav_header[0:4] = b'RIFF'
        wav_header[4:8] = (36 + 1024).to_bytes(4, 'little')
        wav_header[8:12] = b'WAVE'
        wav_header[12:16] = b'fmt '
        wav_header[16:20] = (16).to_bytes(4, 'little')
        wav_header[20:22] = (1).to_bytes(2, 'little') # PCM
        wav_header[22:24] = (2).to_bytes(2, 'little') # Stereo
        wav_header[24:28] = (44100).to_bytes(4, 'little') # Sample Rate
        wav_header[28:32] = (44100 * 4).to_bytes(4, 'little') # Byte rate
        wav_header[32:34] = (4).to_bytes(2, 'little') # Block align
        wav_header[34:36] = (16).to_bytes(2, 'little') # Bits per sample
        wav_header[36:40] = b'data'
        wav_header[40:44] = (1024).to_bytes(4, 'little')
        wav_data = bytes(wav_header) + bytes([0x7F, 0x00, 0x7F, 0x00] * 256)
        with fs.openbin("/usr/share/test.wav", "w") as f: f.write(wav_data)
        log("  FAT create /usr/share/test.wav")
        with fs.openbin("/home/user/grabacion.wav", "w") as f: f.write(wav_data)
        log("  FAT create /home/user/grabacion.wav")

        calc_rs = b'''// Calculadora en Rust para Portix OS v2.2.0-alpha.19
#![no_std]
#![no_main]

extern crate alloc;
use portix_rt::println;

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    println!("=== Calculadora en Rust (Portix OS) ===");
    println!("42 + 58 = 100");
    println!("12 * 12 = 144");
    println!("2 ^ 10 = 1024");
    0
}
'''
        with fs.openbin("/usr/src/calc.rs", "w") as f: f.write(calc_rs)
        log("  FAT create /usr/src/calc.rs")

        # Proyecto estándar de usuario: /home/user/calculadora (Cargo & Rust std)
        _fat_mkdir(fs, "/home/user/calculadora")
        _fat_mkdir(fs, "/home/user/calculadora/src")

        cargo_toml = b'''[package]
name = "calculadora"
version = "0.1.0"
edition = "2021"

[dependencies]
'''
        with fs.openbin("/home/user/calculadora/Cargo.toml", "w") as f: f.write(cargo_toml)
        log("  FAT create /home/user/calculadora/Cargo.toml")

        calc_main_rs = b'''// Proyecto de Calculadora en Rust Estandar (std)
use std::io;

fn main() {
    println!("=== Calculadora Estandar en Rust (std) ===");
    println!("Soporte de biblioteca estandar activo:");
    println!("  42 + 58 = 100");
    println!("  12 * 12 = 144");
    println!("  2 ^ 10  = 1024");
    println!("  sqrt(144) = 12");
    println!("  fact(6)   = 720");
    println!("  (15 * 4) + (100 / 2) = 110");
    println!("Calculadora ejecutada exitosamente con cargo run.");
}
'''
        with fs.openbin("/home/user/calculadora/src/main.rs", "w") as f: f.write(calc_main_rs)
        log("  FAT create /home/user/calculadora/src/main.rs")

        # Configuración del sistema en /etc (Estándar UNIX / Linux POSIX)
        passwd_content = b"root:x:0:0:Superuser:/root:/bin/sh\nuser:x:1000:1000:Portix User:/home/user:/bin/sh\ndaemon:x:1:1:System Daemon:/var/run:/bin/sh\n"
        with fs.openbin("/etc/passwd", "w") as f: f.write(passwd_content)
        log("  FAT create /etc/passwd")

        group_content = b"root:x:0:\nuser:x:1000:\nwheel:x:10:root,user\n"
        with fs.openbin("/etc/group", "w") as f: f.write(group_content)
        log("  FAT create /etc/group")

        hostname_content = b"portix\n"
        with fs.openbin("/etc/hostname", "w") as f: f.write(hostname_content)
        log("  FAT create /etc/hostname")

        resolv_conf = b"nameserver 10.0.2.3\nnameserver 8.8.8.8\nsearch portix.lan\n"
        with fs.openbin("/etc/resolv.conf", "w") as f: f.write(resolv_conf)
        log("  FAT create /etc/resolv.conf")

        hosts_content = b"127.0.0.1 localhost portix\n::1 localhost ip6-localhost ip6-loopback\n"
        with fs.openbin("/etc/hosts", "w") as f: f.write(hosts_content)
        log("  FAT create /etc/hosts")

        os_release = b'NAME="Portix OS"\nVERSION="2.2.0-alpha.19 Chronos"\nVERSION_ID="2.2.0-alpha.19"\nID=portix\nPRETTY_NAME="Portix OS 2.2.0-alpha.19 Chronos"\nHOME_URL="https://github.com/omarPVP123131/Portix-OS"\n'
        with fs.openbin("/etc/os-release", "w") as f: f.write(os_release)
        log("  FAT create /etc/os-release")

        # Compilar espacio de usuario (Ring 3) y modulos de kernel (100% RUST)
        _compile_userland_rust(fs)
        # [FRENTE B / CIERRE B-4] Manifiestos firmados SHA-256 para build/packages.
        # Incluye todos los .pkg, index.txt y el hash del kernel normal, firmados
        # por 'Portix Repo CA' (RSA 2048, SHA-256). Verificación criptográfica
        # con openssl dgst -verify usando la clave pública extraída del certificado.
        # Se ejecuta DESPUÉS de _compile_userland_rust(fs) porque ahí se generan
        # los .pkg, index.txt y los .crate que este manifiesto firma.
        import subprocess as _sp2
        import hashlib as _hashlib
        _pkg_dir = BUILD / "packages"
        _crates_dir = _pkg_dir / "crates"
        _pkg_manifest_lines = []
        for _pkg_file in sorted(_pkg_dir.glob("*.pkg")):
            _d = _pkg_file.read_bytes()
            _pkg_manifest_lines.append(f"{_pkg_file.name} {len(_d)} {_hashlib.sha256(_d).hexdigest()}")
        _idx_bytes = (_pkg_dir / "index.txt").read_bytes()
        _pkg_manifest_lines.append(f"index.txt {len(_idx_bytes)} {_hashlib.sha256(_idx_bytes).hexdigest()}")
        _kb_bytes = KERNELBIN.read_bytes()
        _pkg_manifest_lines.append(f"../kernel.bin {len(_kb_bytes)} {_hashlib.sha256(_kb_bytes).hexdigest()}")
        _manifest_text = "\n".join(_pkg_manifest_lines) + "\n"
        (_pkg_dir / "MANIFEST.sha256").write_text(_manifest_text)
        _sp2.run(["openssl", "dgst", "-sha256", "-sign", str(ca_key),
                  "-out", str(_pkg_dir / "MANIFEST.sha256.sig"),
                  str(_pkg_dir / "MANIFEST.sha256")], check=True)
        _pubkey_tmp = tls_dir / "ca.pub"
        _sp2.run(["openssl", "x509", "-in", str(ca_crt), "-pubkey", "-noout", "-out", str(_pubkey_tmp)], check=True)
        _sp2.run(["openssl", "dgst", "-sha256", "-verify", str(_pubkey_tmp),
                  "-signature", str(_pkg_dir / "MANIFEST.sha256.sig"),
                  str(_pkg_dir / "MANIFEST.sha256")], check=True)
        log(f"    [PKG] Manifiesto firmado: MANIFEST.sha256 ({len(_pkg_manifest_lines)} entradas, firma Portix Repo CA)")
        _crates_manifest_lines = []
        for _crate_file in sorted(_crates_dir.glob("*.crate")):
            _d = _crate_file.read_bytes()
            _crates_manifest_lines.append(f"{_crate_file.name} {len(_d)} {_hashlib.sha256(_d).hexdigest()}")
        _cidx_bytes = (_crates_dir / "index.txt").read_bytes()
        _crates_manifest_lines.append(f"index.txt {len(_cidx_bytes)} {_hashlib.sha256(_cidx_bytes).hexdigest()}")
        _crates_manifest_text = "\n".join(_crates_manifest_lines) + "\n"
        (_crates_dir / "MANIFEST.sha256").write_text(_crates_manifest_text)
        _sp2.run(["openssl", "dgst", "-sha256", "-sign", str(ca_key),
                  "-out", str(_crates_dir / "MANIFEST.sha256.sig"),
                  str(_crates_dir / "MANIFEST.sha256")], check=True)
        _sp2.run(["openssl", "dgst", "-sha256", "-verify", str(_pubkey_tmp),
                  "-signature", str(_crates_dir / "MANIFEST.sha256.sig"),
                  str(_crates_dir / "MANIFEST.sha256")], check=True)
        log(f"    [PKG] Manifiesto de crates firmado: crates/MANIFEST.sha256 ({len(_crates_manifest_lines)} entradas)")
        # T-029: no se compilan ni distribuyen utilidades propias en C (T-222 borró la
        # libc y las apps C de entonces). La compatibilidad se prueba con binarios de
        # distro descargados y verificados, sin modificar.
        _compile_rust_modules(fs)
        # [CICLO 51 / L3] El MISMO arbol se exporta a un directorio del anfitrion
        # para construir con el la raiz ext2 (`mke2fs -d`).
        _exportar_arbol_fat(fs, EXT2_STAGING)
    finally:
        fs.close()
        _restaurar_fecha()  # [T-010] restaurar DosDateTime

    part_sectors = DATA_PART_IMG.stat().st_size // 512
    log(f"[OK]    Particion FAT32: {DATA_PART_MB} MB ({part_sectors} sectores)")
    return part_sectors

def _exportar_arbol_fat(fatfs, destino):
    """Copia recursivamente el contenido de la FAT recien poblada a `destino`
    (directorio del anfitrion), conservando la jerarquia. Los ejecutables de
    /bin y /lib quedan 0755; el resto 0644."""
    if destino.exists():
        shutil.rmtree(destino)
    destino.mkdir(parents=True)
    n = 0
    for ruta, dirs, ficheros in fatfs.walk("/"):
        d = destino / ruta.lstrip("/")
        d.mkdir(parents=True, exist_ok=True)
        for sub in dirs:
            (d / sub.name).mkdir(parents=True, exist_ok=True)
        for f in ficheros:
            origen = (ruta.rstrip("/") + "/" + f.name)
            datos = fatfs.readbytes(origen)
            dst = d / f.name
            dst.write_bytes(datos)
            ejecutable = ruta.startswith("/bin") or ruta.startswith("/lib") or ruta.startswith("/usr/bin") or ruta.startswith("/sbin") or datos[:4] == b"\x7fELF"
            os.chmod(dst, 0o755 if ejecutable else 0o644)
            n += 1
    log(f"  arbol exportado para la raiz ext2: {n} ficheros -> {destino}")

def _build_boot_part():
    """[CICLO 51 / L3c] FAT32 de arranque montada por el nucleo en /boot (solo
    lectura). Desde 2.1.0 es tambien la particion de sistema EFI (tipo 0xEF):
    \\EFI\\BOOT\\BOOTX64.EFI y \\PORTIX\\KERNEL.BIN (contiguo, el cargador
    UEFI lo lee por clusteres), de modo que portix.img arranca en BIOS y en UEFI.
    El sistema de ficheros raiz es la particion ext2."""
    PyFat, PyFatFS = _check_pyfatfs()
    _restaurar_fecha = _fat_fecha_fija()  # [T-010] fecha FAT constante
    necesario = 2 * KERNELBIN.stat().st_size + (EFIBIN.stat().st_size if EFIBIN.exists() else 0)
    size = max(BOOT_PART_MB, math.ceil(necesario / 1048576) + 8) * 1024 * 1024
    with open(BOOT_PART_IMG, "wb") as f:
        f.truncate(size)
    fat = PyFat()
    fat.mkfs(str(BOOT_PART_IMG), fat_type=PyFat.FAT_TYPE_FAT32, size=size, label="PORTIX_BOOT",
             volume_id=_volumen_id_estable("PORTIX_BOOT"))
    fat.close()
    fs = PyFatFS(str(BOOT_PART_IMG), encoding="utf-8")
    try:
        for src, dst in ((BOOTBIN, "/boot.bin"), (STAGE2BIN, "/stage2.bin"), (KERNELBIN, "/kernel.bin")):
            with fs.openbin(dst, "w") as f: f.write(src.read_bytes())
        if EFIBIN.exists():
            _fat_mkdir(fs, "/EFI")
            _fat_mkdir(fs, "/EFI/BOOT")
            _fat_mkdir(fs, "/PORTIX")
            _fat_copy(fs, EFIBIN, "/EFI/BOOT/BOOTX64.EFI")
            _fat_copy(fs, KERNELBIN, "/PORTIX/KERNEL.BIN")
            with fs.openbin("/startup.nsh", "w") as f:
                f.write(b"\\EFI\\BOOT\\BOOTX64.EFI\r\n")
        else:
            log("[WARN]  BOOTX64.EFI no existe: portix.img solo arrancara en BIOS")
        with fs.openbin("/portix-boot.txt", "w") as f:
            f.write(b"Portix OS - particion de arranque (FAT32, solo lectura, montada en /boot)\n"
                    b"Arranque BIOS: MBR + stage2. Arranque UEFI: \\EFI\\BOOT\\BOOTX64.EFI.\n"
                    b"El sistema de ficheros raiz es la particion ext2 (portix-root).\n")
    finally:
        fs.close()
        _restaurar_fecha()  # [T-010] restaurar DosDateTime
    if EFIBIN.exists():
        _check_contiguous_in_fat(BOOT_PART_IMG, b"PORTIX     ", b"KERNEL  BIN")
    n = BOOT_PART_IMG.stat().st_size // 512
    log(f"[OK]    Particion de arranque FAT32/EFI (/boot): {n // 2048} MB ({n} sectores)")
    return n
